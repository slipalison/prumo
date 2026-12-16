//! O Treasury americano no Postgres: os dados de cada título, as curvas par
//! diárias, o CPI de referência dos TIPS, os validadores do download
//! condicional e o cupom gerado na Renda. Título, curva e CPI são
//! compartilhados entre as carteiras, como `quotes` (dado público, não da
//! pessoa); o cupom é da carteira.
//!
//! Toda escrita é uma instrução ou uma transação curta: nenhuma conexão fica
//! presa enquanto a rodada fala com as fontes.

use std::collections::{BTreeMap, HashMap, HashSet};

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::assistant_changes::{record_change, NewChange};
use super::income_auto::income_auto_lock;
use super::{decode_error, Asset, NewAsset, Store, StoreError};
use crate::domain::assistant_changes::added_value;
use crate::domain::income::IncomeKind;
use crate::domain::portfolio::PortfolioId;
use crate::domain::us_treasury::income::CouponIncome;
use crate::domain::us_treasury::ref_cpi::RefCpiOrigin;
use crate::domain::us_treasury::{Curve, CurveKind, Security, SecurityKind};
use crate::store::ledger::{insert_row, rebuild, NewTransaction, TransactionFields};

#[derive(FromRow)]
struct SecurityRow {
    cusip: String,
    kind: String,
    coupon_rate: Decimal,
    issue_date: Date,
    dated_date: Date,
    first_coupon: Option<Date>,
    maturity: Date,
    ref_cpi_base: Option<Decimal>,
    term: String,
}

impl TryFrom<SecurityRow> for Security {
    type Error = sqlx::Error;

    fn try_from(row: SecurityRow) -> Result<Self, Self::Error> {
        Ok(Security {
            kind: SecurityKind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?,
            cusip: row.cusip,
            coupon_rate: row.coupon_rate.normalize(),
            issue_date: row.issue_date,
            dated_date: row.dated_date,
            first_coupon: row.first_coupon,
            maturity: row.maturity,
            ref_cpi_base: row.ref_cpi_base.map(|r| r.normalize()),
            term: row.term,
        })
    }
}

/// Um Treasury guardado por alguma carteira: o CUSIP e o primeiro lançamento
/// (de qualquer carteira) — de onde a série de preço precisa começar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsTreasuryHolding {
    pub cusip: String,
    pub first_trade: Option<Date>,
}

/// Os validadores de um arquivo baixado e quando foi conferido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DownloadMark {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub fetched_at: Option<OffsetDateTime>,
}

/// O que a regravação dos cupons de uma carteira fez.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CouponOutcome {
    pub inserted: usize,
    pub updated: usize,
    pub deleted: usize,
    /// Cupons que a pessoa já tinha lançado à mão ou importado.
    pub covered: usize,
}

/// Um cupom pronto para a carteira: o ativo e o cupom calculado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetCoupon {
    pub asset_id: Uuid,
    pub symbol: String,
    pub display_name: String,
    pub coupon: CouponIncome,
}

/// Os juros acumulados e o custo de uma compra, já em lotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    pub trade_date: Date,
    /// Lotes de US$ 100 de face.
    pub lots: Decimal,
    /// Preço sujo por lote, em dólares (× index ratio no TIPS).
    pub unit_price_usd: Option<Decimal>,
    /// Reais por dólar no dia; `None` sem preço.
    pub fx_rate: Option<Decimal>,
}

/// Quantos dias para trás o câmbio guardado ainda vale para uma data (o fim
/// de semana e o feriado não têm fechamento).
const FX_LOOKBACK_DAYS: i32 = 7;

impl Store {
    /// O título guardado, se já foi buscado.
    pub async fn us_treasury_security(&self, cusip: &str) -> Result<Option<Security>, StoreError> {
        let row: Option<SecurityRow> = sqlx::query_as(
            "select cusip, kind, coupon_rate, issue_date, dated_date, first_coupon, maturity,
                    ref_cpi_base, term
               from us_treasury_securities where cusip = $1",
        )
        .bind(cusip)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Security::try_from).transpose()?)
    }

    /// Os títulos guardados dos CUSIPs pedidos.
    pub async fn us_treasury_securities(
        &self,
        cusips: &[String],
    ) -> Result<HashMap<String, Security>, StoreError> {
        if cusips.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<SecurityRow> = sqlx::query_as(
            "select cusip, kind, coupon_rate, issue_date, dated_date, first_coupon, maturity,
                    ref_cpi_base, term
               from us_treasury_securities where cusip = any($1)",
        )
        .bind(cusips)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let security = Security::try_from(row)?;
                Ok((security.cusip.clone(), security))
            })
            .collect()
    }

    /// Grava (ou atualiza) os dados de um título.
    pub async fn save_us_treasury_security(
        &self,
        security: &Security,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into us_treasury_securities
                (cusip, kind, coupon_rate, issue_date, dated_date, first_coupon, maturity,
                 ref_cpi_base, term, fetched_at)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             on conflict (cusip) do update set
                kind = excluded.kind, coupon_rate = excluded.coupon_rate,
                issue_date = excluded.issue_date, dated_date = excluded.dated_date,
                first_coupon = excluded.first_coupon, maturity = excluded.maturity,
                ref_cpi_base = excluded.ref_cpi_base, term = excluded.term,
                fetched_at = excluded.fetched_at",
        )
        .bind(&security.cusip)
        .bind(security.kind.as_str())
        .bind(security.coupon_rate)
        .bind(security.issue_date)
        .bind(security.dated_date)
        .bind(security.first_coupon)
        .bind(security.maturity)
        .bind(security.ref_cpi_base)
        .bind(security.term.chars().take(40).collect::<String>())
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Os Treasuries que alguma carteira guarda, com o primeiro lançamento.
    pub async fn us_treasury_holdings(&self) -> Result<Vec<UsTreasuryHolding>, StoreError> {
        let rows: Vec<(String, Option<Date>)> = sqlx::query_as(
            "select a.symbol, min(t.trade_date)
               from assets a left join transactions t on t.asset_id = a.id
              where a.treasury and a.asset_class = 'intl_fixed_income' and a.symbol is not null
              group by a.symbol
              order by a.symbol",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(cusip, first_trade)| UsTreasuryHolding { cusip, first_trade })
            .collect())
    }

    /// As carteiras com Treasury ou com cupom gerado (o do ativo que saiu
    /// fica para trás e a rodada limpa o que ainda ia cair), com a dona.
    pub async fn us_treasury_portfolios(&self) -> Result<Vec<(Uuid, PortfolioId)>, StoreError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "select user_id, portfolio_id from assets
              where treasury and asset_class = 'intl_fixed_income'
             union
             select user_id, portfolio_id from income_events where source = 'us_treasury'
             order by 1, 2",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(user, portfolio)| (user, PortfolioId(portfolio)))
            .collect())
    }

    // ---------------------------------------------------------------- curvas --

    /// Grava as curvas de um arquivo: cada dia é trocado inteiro (o Tesouro
    /// pode corrigir um vértice).
    pub async fn save_us_treasury_curves(&self, curves: &[Curve]) -> Result<usize, StoreError> {
        if curves.is_empty() {
            return Ok(0);
        }
        let mut tx = self.pool.begin().await?;
        let mut kinds = Vec::new();
        let mut dates = Vec::new();
        let mut tenors = Vec::new();
        let mut rates = Vec::new();
        for curve in curves {
            sqlx::query("delete from us_treasury_curves where kind = $1 and date = $2")
                .bind(curve.kind.as_str())
                .bind(curve.date)
                .execute(&mut *tx)
                .await?;
            for (tenor, rate) in &curve.points {
                let (Some(tenor), Some(rate)) = (
                    Decimal::from_f64_retain(*tenor).map(|t| t.round_dp(6)),
                    Decimal::from_f64_retain(*rate).map(|r| r.round_dp(4)),
                ) else {
                    continue;
                };
                kinds.push(curve.kind.as_str().to_owned());
                dates.push(curve.date);
                tenors.push(tenor);
                rates.push(rate);
            }
        }
        sqlx::query(
            "insert into us_treasury_curves (kind, date, tenor_years, rate)
             select * from unnest($1::text[], $2::date[], $3::numeric[], $4::numeric[])
             on conflict (kind, date, tenor_years) do update set rate = excluded.rate",
        )
        .bind(&kinds)
        .bind(&dates)
        .bind(&tenors)
        .bind(&rates)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(curves.len())
    }

    /// As curvas de um tipo de `from` a `to`, do dia mais velho ao mais novo.
    pub async fn us_treasury_curves(
        &self,
        kind: CurveKind,
        from: Date,
        to: Date,
    ) -> Result<Vec<Curve>, StoreError> {
        let rows: Vec<(Date, Decimal, Decimal)> = sqlx::query_as(
            "select date, tenor_years, rate from us_treasury_curves
              where kind = $1 and date between $2 and $3
              order by date, tenor_years",
        )
        .bind(kind.as_str())
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        let mut by_date: BTreeMap<Date, Vec<(f64, f64)>> = BTreeMap::new();
        for (date, tenor, rate) in rows {
            use rust_decimal::prelude::ToPrimitive;
            if let (Some(t), Some(r)) = (tenor.to_f64(), rate.to_f64()) {
                by_date.entry(date).or_default().push((t, r));
            }
        }
        Ok(by_date
            .into_iter()
            .map(|(date, points)| Curve { kind, date, points })
            .collect())
    }

    /// A curva mais nova de um tipo até `on` (inclusive).
    pub async fn latest_us_treasury_curve(
        &self,
        kind: CurveKind,
        on: Date,
    ) -> Result<Option<Curve>, StoreError> {
        let (date,): (Option<Date>,) = sqlx::query_as(
            "select max(date) from us_treasury_curves where kind = $1 and date <= $2",
        )
        .bind(kind.as_str())
        .bind(on)
        .fetch_one(&self.pool)
        .await?;
        let Some(date) = date else {
            return Ok(None);
        };
        Ok(self
            .us_treasury_curves(kind, date, date)
            .await?
            .into_iter()
            .next())
    }

    // ------------------------------------------------------------------- CPI --

    /// Grava o CPI de referência publicado pelo Tesouro de cada dia: o
    /// publicado vence o guardado, inclusive o calculado.
    pub async fn save_us_treasury_ref_cpi(
        &self,
        values: &[(Date, Decimal)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let days: Vec<Date> = values.iter().map(|(d, _)| *d).collect();
        let cpis: Vec<Decimal> = values.iter().map(|(_, c)| *c).collect();
        sqlx::query(
            "insert into us_treasury_ref_cpi (day, ref_cpi, fetched_at, source)
             select d, c, $3, 'official' from unnest($1::date[], $2::numeric[]) as v (d, c)
             on conflict (day) do update set ref_cpi = excluded.ref_cpi,
                 fetched_at = excluded.fetched_at, source = 'official'",
        )
        .bind(&days)
        .bind(&cpis)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava o CPI de referência calculado pela regra do Tesouro: só no dia
    /// sem o oficial (o oficial nunca é trocado pelo calculado).
    pub async fn save_computed_us_treasury_ref_cpi(
        &self,
        values: &[(Date, Decimal)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let days: Vec<Date> = values.iter().map(|(d, _)| *d).collect();
        let cpis: Vec<Decimal> = values.iter().map(|(_, c)| *c).collect();
        sqlx::query(
            "insert into us_treasury_ref_cpi (day, ref_cpi, fetched_at, source)
             select d, c, $3, 'computed' from unnest($1::date[], $2::numeric[]) as v (d, c)
             on conflict (day) do update set ref_cpi = excluded.ref_cpi, fetched_at = excluded.fetched_at
             where us_treasury_ref_cpi.source = 'computed'",
        )
        .bind(&days)
        .bind(&cpis)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// De onde veio o CPI de referência guardado do dia (oficial ou
    /// calculado); `None` sem ele.
    pub async fn us_treasury_ref_cpi_origin(
        &self,
        day: Date,
    ) -> Result<Option<RefCpiOrigin>, StoreError> {
        let row: Option<(String,)> =
            sqlx::query_as("select source from us_treasury_ref_cpi where day = $1")
                .bind(day)
                .fetch_optional(&self.pool)
                .await?;
        row.map(|(source,)| {
            RefCpiOrigin::parse(&source).ok_or_else(|| StoreError::from(decode_error(&source)))
        })
        .transpose()
    }

    /// O CPI de referência de cada dia guardado em `[from, to]`.
    pub async fn us_treasury_ref_cpi(
        &self,
        from: Date,
        to: Date,
    ) -> Result<BTreeMap<Date, Decimal>, StoreError> {
        let rows: Vec<(Date, Decimal)> = sqlx::query_as(
            "select day, ref_cpi from us_treasury_ref_cpi where day between $1 and $2 order by day",
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(d, c)| (d, c.normalize())).collect())
    }

    /// O dia mais novo com o CPI de referência **oficial** guardado (o
    /// calculado não conta: o Fiscal Data é consultado a partir daqui até
    /// publicar os dias que a fórmula tapou).
    pub async fn last_official_us_treasury_ref_cpi_day(&self) -> Result<Option<Date>, StoreError> {
        let (day,): (Option<Date>,) =
            sqlx::query_as("select max(day) from us_treasury_ref_cpi where source = 'official'")
                .fetch_one(&self.pool)
                .await?;
        Ok(day)
    }

    /// Grava o CPI-U mensal (a chave é o primeiro dia do mês).
    pub async fn save_us_cpi_u(
        &self,
        values: &[(Date, Decimal)],
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        if values.is_empty() {
            return Ok(());
        }
        let months: Vec<Date> = values.iter().map(|(m, _)| *m).collect();
        let cpis: Vec<Decimal> = values.iter().map(|(_, c)| *c).collect();
        sqlx::query(
            "insert into us_cpi_u (month, value, fetched_at)
             select m, c, $3 from unnest($1::date[], $2::numeric[]) as v (m, c)
             on conflict (month) do update set value = excluded.value, fetched_at = excluded.fetched_at",
        )
        .bind(&months)
        .bind(&cpis)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// O CPI-U de cada mês guardado em `[from, to]` (primeiros dias do mês).
    pub async fn us_cpi_u(
        &self,
        from: Date,
        to: Date,
    ) -> Result<BTreeMap<Date, Decimal>, StoreError> {
        let rows: Vec<(Date, Decimal)> = sqlx::query_as(
            "select month, value from us_cpi_u where month between $1 and $2 order by month",
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(m, c)| (m, c.normalize())).collect())
    }

    // ------------------------------------------------------------- download --

    /// Os validadores guardados de um arquivo.
    pub async fn us_treasury_download(&self, resource: &str) -> Result<DownloadMark, StoreError> {
        let row: Option<(Option<String>, Option<String>, OffsetDateTime)> = sqlx::query_as(
            "select etag, last_modified, fetched_at from us_treasury_downloads where resource = $1",
        )
        .bind(resource)
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            row.map_or_else(DownloadMark::default, |(etag, last_modified, at)| {
                DownloadMark {
                    etag,
                    last_modified,
                    fetched_at: Some(at),
                }
            }),
        )
    }

    /// Marca a conferência de um arquivo. Sem validador novo (o 304), fica o
    /// de antes.
    pub async fn save_us_treasury_download(
        &self,
        resource: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "insert into us_treasury_downloads (resource, etag, last_modified, fetched_at)
             values ($1, $2, $3, $4)
             on conflict (resource) do update set
                etag = coalesce(excluded.etag, us_treasury_downloads.etag),
                last_modified = coalesce(excluded.last_modified, us_treasury_downloads.last_modified),
                fetched_at = excluded.fetched_at",
        )
        .bind(resource)
        .bind(etag)
        .bind(last_modified)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // --------------------------------------------------------- preço e câmbio --

    /// O último dia com preço guardado de um símbolo.
    pub async fn last_price_day(&self, symbol: &str) -> Result<Option<Date>, StoreError> {
        let (day,): (Option<Date>,) =
            sqlx::query_as("select max(date) from price_history where symbol = $1")
                .bind(symbol)
                .fetch_one(&self.pool)
                .await?;
        Ok(day)
    }

    /// O fechamento guardado de `symbol` em cada dia de `[from, to]` que tiver,
    /// e o último de antes de `from` (o câmbio do fim de semana é o de sexta).
    pub async fn closes_between(
        &self,
        symbol: &str,
        from: Date,
        to: Date,
    ) -> Result<BTreeMap<Date, Decimal>, StoreError> {
        let rows: Vec<(Date, Decimal)> = sqlx::query_as(
            "select date, close from price_history
              where symbol = $1 and date between $2 - make_interval(days => $4) and $3
              order by date",
        )
        .bind(symbol)
        .bind(from)
        .bind(to)
        .bind(FX_LOOKBACK_DAYS)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    // ------------------------------------------------------------- cadastro --

    /// Cadastra o Treasury e, com lotes, a compra no livro (data, preço sujo
    /// em dólares e câmbio do dia), numa transação só: ou nasce com a compra,
    /// ou não nasce. Com `change` (o assistente), a adição entra no histórico
    /// na mesma transação, com o depois lido do que foi gravado e o retrato
    /// do ativo e do livro (a compra inclusive) que o desfazer confere.
    pub async fn insert_us_treasury(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        new: &NewAsset,
        purchase: Option<&Purchase>,
        change: Option<&NewChange<'_>>,
    ) -> Result<Asset, StoreError> {
        let mut tx = self.pool.begin().await?;
        let asset = super::insert_asset_row(&mut tx, user, portfolio, new).await?;
        let (asset, price) = match purchase.filter(|p| !p.lots.is_zero()) {
            None => (asset, None),
            Some(purchase) => {
                let (kind, currency) = match purchase.unit_price_usd {
                    Some(_) => (crate::domain::ledger::Kind::Buy, "USD"),
                    None => (crate::domain::ledger::Kind::Opening, "BRL"),
                };
                let fields = TransactionFields {
                    kind,
                    trade_date: purchase.trade_date,
                    quantity: purchase.lots,
                    unit_price: purchase.unit_price_usd,
                    fees: Decimal::ZERO,
                    currency: currency.to_owned(),
                    fx_rate: purchase.unit_price_usd.and(purchase.fx_rate),
                };
                let row = insert_row(
                    &mut tx,
                    user,
                    portfolio,
                    &asset,
                    &NewTransaction::manual(asset.id, fields),
                )
                .await?;
                let position = rebuild(&mut tx, asset.id).await?;
                let asset = Asset {
                    quantity: position.quantity,
                    ..asset
                };
                (asset, row.fields.unit_price)
            }
        };
        if let Some(change) = change {
            let change = NewChange {
                asset_class: Some(asset.asset_class),
                portfolio: Some(portfolio),
                asset_id: Some(asset.id),
                after: Some(added_value(asset.quantity, price, asset.ceiling, None)),
                ..change.clone()
            };
            record_change(&mut tx, &change).await?;
        }
        tx.commit().await?;
        Ok(asset)
    }

    // ----------------------------------------------------------------- renda --

    /// Regrava os cupons gerados de uma carteira: os que faltam entram, os que
    /// mudaram (quantidade, câmbio do que vai cair) são atualizados e os que
    /// não valem mais saem, numa transação sob o lock da carteira (o mesmo dos
    /// proventos automáticos e da importação). Com os automáticos desligados,
    /// só apaga. Não recria o que a pessoa apagou nem o que ela já lançou à mão
    /// ou importou (o mesmo ativo, juro, a até 7 dias do pagamento).
    pub async fn regenerate_us_treasury_income(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        wanted: &[AssetCoupon],
    ) -> Result<CouponOutcome, StoreError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(income_auto_lock(portfolio.as_uuid()))
            .execute(&mut *tx)
            .await?;
        let enabled: Option<(bool,)> =
            sqlx::query_as("select income_auto from users where id = $1")
                .bind(user)
                .fetch_optional(&mut *tx)
                .await?;
        let mut outcome = CouponOutcome::default();
        let existing: Vec<(Uuid, String, Decimal, Decimal, Decimal)> = sqlx::query_as(
            "select id, external_ref, amount_per_unit, quantity, gross from income_events
              where portfolio_id = $1 and source = 'us_treasury' and external_ref is not null",
        )
        .bind(portfolio.as_uuid())
        .fetch_all(&mut *tx)
        .await?;
        let wanted: Vec<&AssetCoupon> = if matches!(enabled, Some((true,))) {
            let dismissed: HashSet<String> = sqlx::query_as::<_, (String,)>(
                "select external_ref from income_auto_dismissed where portfolio_id = $1",
            )
            .bind(portfolio.as_uuid())
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(r,)| r)
            .collect();
            let others: Vec<(Option<Uuid>, Date)> = sqlx::query_as(
                "select asset_id, pay_date from income_events
                  where portfolio_id = $1 and source <> 'us_treasury' and kind = $2",
            )
            .bind(portfolio.as_uuid())
            .bind(IncomeKind::Interest.as_str())
            .fetch_all(&mut *tx)
            .await?;
            wanted
                .iter()
                .filter(|w| !dismissed.contains(&w.coupon.external_ref))
                .filter(|w| {
                    let covered = others.iter().any(|(asset, day)| {
                        *asset == Some(w.asset_id)
                            && (*day - w.coupon.pay_date).whole_days().abs() <= 7
                    });
                    outcome.covered += usize::from(covered);
                    !covered
                })
                .collect()
        } else {
            Vec::new()
        };
        let by_ref: HashMap<&str, &AssetCoupon> = wanted
            .iter()
            .map(|w| (w.coupon.external_ref.as_str(), *w))
            .collect();
        let gone: Vec<Uuid> = existing
            .iter()
            .filter(|(_, reference, ..)| !by_ref.contains_key(reference.as_str()))
            .map(|(id, ..)| *id)
            .collect();
        if !gone.is_empty() {
            let done = sqlx::query(
                "delete from income_events where portfolio_id = $1 and id = any($2) and source = 'us_treasury'",
            )
            .bind(portfolio.as_uuid())
            .bind(&gone)
            .execute(&mut *tx)
            .await?;
            outcome.deleted = usize::try_from(done.rows_affected()).unwrap_or(usize::MAX);
        }
        let known: HashMap<&str, (Uuid, Decimal, Decimal, Decimal)> = existing
            .iter()
            .map(|(id, reference, per_unit, quantity, gross)| {
                (reference.as_str(), (*id, *per_unit, *quantity, *gross))
            })
            .collect();
        for w in &wanted {
            let c = &w.coupon;
            let name: String = w.display_name.chars().take(120).collect();
            match known.get(c.external_ref.as_str()) {
                Some((_, per_unit, quantity, gross))
                    if *per_unit == c.per_unit
                        && *quantity == c.quantity
                        && *gross == c.amounts.gross => {}
                Some((id, ..)) => {
                    sqlx::query(
                        "update income_events set
                            asset_id = $3, symbol = $4, display_name = $5, pay_date = $6,
                            amount_per_unit = $7, quantity = $8, gross = $9, withholding = $10,
                            net = $11
                          where portfolio_id = $1 and id = $2 and source = 'us_treasury'",
                    )
                    .bind(portfolio.as_uuid())
                    .bind(id)
                    .bind(w.asset_id)
                    .bind(&w.symbol)
                    .bind(&name)
                    .bind(c.pay_date)
                    .bind(c.per_unit)
                    .bind(c.quantity)
                    .bind(c.amounts.gross)
                    .bind(c.amounts.withholding)
                    .bind(c.amounts.net)
                    .execute(&mut *tx)
                    .await?;
                    outcome.updated += 1;
                }
                None => {
                    let done = sqlx::query(
                        "insert into income_events
                            (id, user_id, asset_id, symbol, display_name, kind, ex_date, pay_date,
                             amount_per_unit, quantity, gross, withholding, net, source,
                             external_ref, portfolio_id)
                         values ($1, $2, $3, $4, $5, $6, null, $7, $8, $9, $10, $11, $12,
                                 'us_treasury', $13, $14)
                         on conflict (portfolio_id, external_ref) where external_ref is not null
                         do nothing",
                    )
                    .bind(Uuid::new_v4())
                    .bind(user)
                    .bind(w.asset_id)
                    .bind(&w.symbol)
                    .bind(&name)
                    .bind(IncomeKind::Interest.as_str())
                    .bind(c.pay_date)
                    .bind(c.per_unit)
                    .bind(c.quantity)
                    .bind(c.amounts.gross)
                    .bind(c.amounts.withholding)
                    .bind(c.amounts.net)
                    .bind(&c.external_ref)
                    .bind(portfolio.as_uuid())
                    .execute(&mut *tx)
                    .await?;
                    outcome.inserted += usize::try_from(done.rows_affected()).unwrap_or(0);
                }
            }
        }
        tx.commit().await?;
        Ok(outcome)
    }
}
