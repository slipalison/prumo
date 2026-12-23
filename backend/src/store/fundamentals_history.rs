//! O histórico ano a ano e o desconto de holding no Postgres (migração 0039):
//! o ano de cada FII (patrimônio e cotas do fim do ano, vacância do último
//! trimestre), e, do Formulário de Referência e do Cadastral, as
//! participações declaradas, as posições nas investidas, o capital por classe
//! e os códigos de negociação.
//!
//! Como no resto dos fundamentos: cada escrita é uma transação curta sob
//! `pg_advisory_xact_lock` do arquivo, e um formulário só troca o gravado por
//! uma versão igual ou mais nova (`Data_Referencia`, `Versao`).

use std::collections::{BTreeSet, HashMap, HashSet};

use rust_decimal::Decimal;
use sqlx::FromRow;
use time::{Date, OffsetDateTime};

use super::fundamentals::{lock, mark_checked, set_reader_version, FundVacancy};
use super::{decode_error, Store, StoreError};
use crate::domain::fund_issuer::cnpj_digits;
use crate::domain::fundamentals::{
    Figure, Filing, FundYearReport, Gap, Position, Registration, ShareCapital, ShareKind,
    StakeInput, Ticker,
};
use crate::fundamentals::cvm::FundMonthly;
use crate::fundamentals::download::Validators;
use crate::fundamentals::reference::{ReferenceForm, TickerRow};

/// O que a conta do histórico de uma companhia lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyInputs {
    pub cvm_code: i32,
    pub total_shares: Option<Decimal>,
    pub filings: Vec<Filing>,
    pub registration: Option<Registration>,
}

/// O que a conta do desconto de uma holding lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldingInputs {
    pub capital: Option<ShareCapital>,
    pub tickers: Vec<Ticker>,
    pub stakes: Vec<StakeInput>,
    /// A versão do Formulário de Referência da holding (as participações).
    pub stakes_reference: Option<Date>,
}

#[derive(FromRow)]
struct FundYearRow {
    year: i32,
    nav_reference_date: Option<Date>,
    net_assets: Option<Decimal>,
    shares: Option<Decimal>,
    vacancy_reference_date: Option<Date>,
    vacancy: Option<Decimal>,
    vacancy_gap: Option<String>,
}

#[derive(FromRow)]
struct RegistrationRow {
    cnpj: String,
    name: String,
    status: String,
    issuer_status: Option<String>,
    sector: Option<String>,
    constituted_on: Option<Date>,
    share_control: Option<String>,
    category: Option<String>,
    market: Option<String>,
}

#[derive(FromRow)]
struct TickerDbRow {
    cnpj: String,
    ticker: String,
    kind: String,
    preferred_class: String,
}

#[derive(FromRow)]
struct StakeRow {
    investee_cnpj: String,
    investee_name: String,
    percent: Option<Decimal>,
    reference_date: Date,
}

#[derive(FromRow)]
struct PositionRow {
    investee_cnpj: String,
    common: Decimal,
    preferred: Decimal,
    via: Vec<String>,
    changed_on: Option<Date>,
}

fn ticker_of(row: TickerDbRow) -> Result<(String, Ticker), StoreError> {
    let kind = ShareKind::parse(&row.kind).ok_or_else(|| decode_error(&row.kind))?;
    Ok((
        row.cnpj,
        Ticker {
            code: row.ticker,
            kind,
            preferred_class: row.preferred_class,
        },
    ))
}

impl Store {
    /// Grava o informe mensal de um ano: o patrimônio e as cotas do mês mais
    /// novo de cada fundo em `cvm_fund_years`, e, nos dois anos que a tela de
    /// hoje usa (`recent`), também o informe mais novo e a série de meses. Os
    /// anos antigos não tocam `cvm_fund_months` (a escolha do fundo de um
    /// emissor disputado olha a série dos dois anos, ver `fund_issuer`).
    pub async fn save_fund_monthly_years(
        &self,
        key: &str,
        monthly: &FundMonthly,
        recent: bool,
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        if recent {
            Self::write_fund_monthly(&mut tx, &monthly.reports, &monthly.months, now).await?;
        }
        let year_end = monthly.year_end();
        let cnpjs: Vec<&str> = year_end.iter().map(|m| m.cnpj.as_str()).collect();
        let years: Vec<i32> = year_end.iter().map(|m| m.reference_date.year()).collect();
        let dates: Vec<Date> = year_end.iter().map(|m| m.reference_date).collect();
        let versions: Vec<i32> = year_end.iter().map(|m| m.version).collect();
        let assets: Vec<Option<Decimal>> = year_end.iter().map(|m| m.net_assets).collect();
        let shares: Vec<Option<Decimal>> = year_end.iter().map(|m| m.shares).collect();
        sqlx::query(
            "insert into cvm_fund_years as y
                (cnpj, year, nav_reference_date, nav_version, net_assets, shares, updated_at)
             select cnpj, year, reference_date, version, net_assets, shares, $7
               from unnest($1::text[], $2::int[], $3::date[], $4::int[], $5::numeric[],
                           $6::numeric[])
                    as r (cnpj, year, reference_date, version, net_assets, shares)
             on conflict (cnpj, year) do update set
                nav_reference_date = excluded.nav_reference_date,
                nav_version = excluded.nav_version, net_assets = excluded.net_assets,
                shares = excluded.shares, updated_at = excluded.updated_at
              where y.nav_reference_date is null
                 or (y.nav_reference_date, y.nav_version)
                    <= (excluded.nav_reference_date, excluded.nav_version)",
        )
        .bind(&cnpjs)
        .bind(&years)
        .bind(&dates)
        .bind(&versions)
        .bind(&assets)
        .bind(&shares)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Grava o informe trimestral de um ano: a vacância do trimestre mais novo
    /// de cada fundo em `cvm_fund_years` e, nos anos recentes, também a de hoje
    /// (`cvm_fund_vacancy`).
    pub async fn save_fund_quarterly_years(
        &self,
        key: &str,
        rows: &[FundVacancy],
        recent: bool,
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        if recent {
            Self::write_fund_vacancy(&mut tx, rows, now).await?;
        }
        let cnpjs: Vec<&str> = rows.iter().map(|r| r.cnpj.as_str()).collect();
        let years: Vec<i32> = rows
            .iter()
            .map(|r| r.vacancy.reference_date.year())
            .collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.vacancy.reference_date).collect();
        let values: Vec<Option<Decimal>> = rows.iter().map(|r| r.vacancy.value.value()).collect();
        let gaps: Vec<Option<&str>> = rows
            .iter()
            .map(|r| r.vacancy.value.gap().map(Gap::as_str))
            .collect();
        let counts: Vec<i32> = rows
            .iter()
            .map(|r| i32::try_from(r.vacancy.properties).unwrap_or(i32::MAX))
            .collect();
        sqlx::query(
            "insert into cvm_fund_years as y
                (cnpj, year, vacancy_reference_date, vacancy, vacancy_gap, properties, updated_at)
             select cnpj, year, reference_date, vacancy, vacancy_gap, properties, $7
               from unnest($1::text[], $2::int[], $3::date[], $4::numeric[], $5::text[],
                           $6::int[])
                    as r (cnpj, year, reference_date, vacancy, vacancy_gap, properties)
             on conflict (cnpj, year) do update set
                vacancy_reference_date = excluded.vacancy_reference_date,
                vacancy = excluded.vacancy, vacancy_gap = excluded.vacancy_gap,
                properties = excluded.properties, updated_at = excluded.updated_at
              where y.vacancy_reference_date is null
                 or y.vacancy_reference_date <= excluded.vacancy_reference_date",
        )
        .bind(&cnpjs)
        .bind(&years)
        .bind(&dates)
        .bind(&values)
        .bind(&gaps)
        .bind(&counts)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Os anos de um fundo guardados, do mais velho ao mais novo.
    pub async fn fund_year_reports(&self, cnpj: &str) -> Result<Vec<FundYearReport>, StoreError> {
        let rows: Vec<FundYearRow> = sqlx::query_as(
            "select year, nav_reference_date, net_assets, shares, vacancy_reference_date,
                    vacancy, vacancy_gap
               from cvm_fund_years where cnpj = $1 order by year",
        )
        .bind(cnpj)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                let vacancy = match (r.vacancy, r.vacancy_gap.as_deref()) {
                    (Some(v), _) => Some(Figure::known(v.normalize())),
                    (None, Some(gap)) => Some(Figure::missing(
                        Gap::parse(gap).ok_or_else(|| decode_error(gap))?,
                    )),
                    (None, None) => None,
                };
                Ok(FundYearReport {
                    year: r.year,
                    nav_reference_date: r.nav_reference_date,
                    net_assets: r.net_assets.map(|d| d.normalize()),
                    shares: r.shares.map(|d| d.normalize()),
                    vacancy_reference_date: r.vacancy_reference_date,
                    vacancy,
                })
            })
            .collect()
    }

    /// O nome do fundo como o informe mensal escreve.
    pub async fn fund_name(&self, cnpj: &str) -> Result<Option<String>, StoreError> {
        let row: Option<(String,)> = sqlx::query_as("select name from cvm_funds where cnpj = $1")
            .bind(cnpj)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|(name,)| name))
    }

    /// O CNPJ (só os dígitos) de cada companhia pelo código CVM, do cadastro.
    pub async fn holder_cnpjs(&self, codes: &[i32]) -> Result<HashMap<i32, String>, StoreError> {
        let rows: Vec<(i32, String)> =
            sqlx::query_as("select cvm_code, cnpj from cvm_companies where cvm_code = any($1)")
                .bind(codes)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(code, cnpj)| (code, cnpj_digits(&cnpj)))
            .collect())
    }

    /// As investidas já guardadas das holdings dadas.
    pub async fn known_investees(&self, holders: &[String]) -> Result<HashSet<String>, StoreError> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "select distinct investee_cnpj from cvm_holding_stakes where holder_cnpj = any($1)",
        )
        .bind(holders)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|(c,)| c).collect())
    }

    /// Grava o que o Formulário de Referência de um ano deu: as participações
    /// de cada holding (a versão mais nova troca a lista inteira), as posições
    /// nas investidas lidas (a versão mais nova da investida troca as dela) e o
    /// capital emitido.
    pub async fn save_reference_form(
        &self,
        key: &str,
        form: &ReferenceForm,
        validators: &Validators,
        scanned: &BTreeSet<i32>,
        reader_version: i32,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        // Participações: por holding, a versão deste arquivo troca a lista
        // gravada se não for mais velha que ela.
        let holders: Vec<&str> = form.stakes.iter().map(|s| s.holder_cnpj.as_str()).collect();
        let investees: Vec<&str> = form
            .stakes
            .iter()
            .map(|s| s.investee_cnpj.as_str())
            .collect();
        let names: Vec<&str> = form
            .stakes
            .iter()
            .map(|s| s.investee_name.as_str())
            .collect();
        let percents: Vec<Option<Decimal>> = form.stakes.iter().map(|s| s.percent).collect();
        let dates: Vec<Date> = form.stakes.iter().map(|s| s.form.0).collect();
        let versions: Vec<i32> = form.stakes.iter().map(|s| s.form.1).collect();
        sqlx::query(
            "delete from cvm_holding_stakes s
              using (select distinct holder, reference_date, version
                       from unnest($1::text[], $2::date[], $3::int[])
                            as r (holder, reference_date, version)) f
              where s.holder_cnpj = f.holder
                and (s.reference_date, s.version) <= (f.reference_date, f.version)",
        )
        .bind(&holders)
        .bind(&dates)
        .bind(&versions)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into cvm_holding_stakes as s
                (holder_cnpj, investee_cnpj, investee_name, percent, reference_date, version,
                 updated_at)
             select r.holder, r.investee, r.name, r.percent, r.reference_date, r.version, $7
               from unnest($1::text[], $2::text[], $3::text[], $4::numeric[], $5::date[],
                           $6::int[])
                    as r (holder, investee, name, percent, reference_date, version)
              where not exists (select 1 from cvm_holding_stakes o
                                 where o.holder_cnpj = r.holder
                                   and (o.reference_date, o.version)
                                       > (r.reference_date, r.version))
             on conflict (holder_cnpj, investee_cnpj) do nothing",
        )
        .bind(&holders)
        .bind(&investees)
        .bind(&names)
        .bind(&percents)
        .bind(&dates)
        .bind(&versions)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        // Posições: a versão mais nova do formulário de cada investida lida
        // troca as posições gravadas dela (quem vendeu sai).
        let read: Vec<&str> = form.investees.iter().map(|(c, _)| c.as_str()).collect();
        let read_dates: Vec<Date> = form.investees.iter().map(|(_, k)| k.0).collect();
        let read_versions: Vec<i32> = form.investees.iter().map(|(_, k)| k.1).collect();
        sqlx::query(
            "delete from cvm_holding_positions p
              using unnest($1::text[], $2::date[], $3::int[]) as f (investee, reference_date, version)
              where p.investee_cnpj = f.investee
                and (p.reference_date, p.version) <= (f.reference_date, f.version)",
        )
        .bind(&read)
        .bind(&read_dates)
        .bind(&read_versions)
        .execute(&mut *tx)
        .await?;
        for p in &form.positions {
            sqlx::query(
                "insert into cvm_holding_positions as p
                    (holder_cnpj, investee_cnpj, common, preferred, via, changed_on,
                     reference_date, version, updated_at)
                 select $1, $2, $3, $4, $5, $6, $7, $8, $9
                  where not exists (select 1 from cvm_holding_positions o
                                     where o.investee_cnpj = $2
                                       and (o.reference_date, o.version) > ($7, $8))
                 on conflict (holder_cnpj, investee_cnpj) do update set
                    common = excluded.common, preferred = excluded.preferred,
                    via = excluded.via, changed_on = excluded.changed_on,
                    reference_date = excluded.reference_date, version = excluded.version,
                    updated_at = excluded.updated_at
                  where (p.reference_date, p.version) <= (excluded.reference_date, excluded.version)",
            )
            .bind(&p.holder_cnpj)
            .bind(&p.investee_cnpj)
            .bind(p.position.common)
            .bind(p.position.preferred)
            .bind(&p.position.via)
            .bind(p.position.changed_on)
            .bind(p.form.0)
            .bind(p.form.1)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        let cnpjs: Vec<&str> = form.capital.iter().map(|c| c.cnpj.as_str()).collect();
        let common: Vec<Decimal> = form.capital.iter().map(|c| c.common).collect();
        let preferred: Vec<Decimal> = form.capital.iter().map(|c| c.preferred).collect();
        let approved: Vec<Option<Date>> = form.capital.iter().map(|c| c.approved_on).collect();
        let dates: Vec<Date> = form.capital.iter().map(|c| c.form.0).collect();
        let versions: Vec<i32> = form.capital.iter().map(|c| c.form.1).collect();
        sqlx::query(
            "insert into cvm_share_capital as c
                (cnpj, common, preferred, approved_on, reference_date, version, updated_at)
             select cnpj, common, preferred, approved_on, reference_date, version, $7
               from unnest($1::text[], $2::numeric[], $3::numeric[], $4::date[], $5::date[],
                           $6::int[])
                    as r (cnpj, common, preferred, approved_on, reference_date, version)
             on conflict (cnpj) do update set
                common = excluded.common, preferred = excluded.preferred,
                approved_on = excluded.approved_on, reference_date = excluded.reference_date,
                version = excluded.version, updated_at = excluded.updated_at
              where (c.reference_date, c.version) <= (excluded.reference_date, excluded.version)",
        )
        .bind(&cnpjs)
        .bind(&common)
        .bind(&preferred)
        .bind(&approved)
        .bind(&dates)
        .bind(&versions)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, scanned, now).await?;
        set_reader_version(&mut tx, key, reader_version).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Grava os códigos de negociação do Formulário Cadastral: por companhia,
    /// a versão deste arquivo troca a lista gravada se não for mais velha (a
    /// linha de código vazio só marca a versão de quem não tem código).
    pub async fn save_registration_form(
        &self,
        key: &str,
        rows: &[TickerRow],
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let cnpjs: Vec<&str> = rows.iter().map(|r| r.cnpj.as_str()).collect();
        let tickers: Vec<&str> = rows.iter().map(|r| r.ticker.as_str()).collect();
        let kinds: Vec<&str> = rows.iter().map(|r| r.kind.as_str()).collect();
        let classes: Vec<&str> = rows.iter().map(|r| r.preferred_class.as_str()).collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.form.0).collect();
        let versions: Vec<i32> = rows.iter().map(|r| r.form.1).collect();
        let trading: Vec<Option<Date>> = rows.iter().map(|r| r.trading_since).collect();
        let listed: Vec<Option<Date>> = rows.iter().map(|r| r.listed_since).collect();
        let years: Vec<i32> = dates
            .iter()
            .map(|d| d.year())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        sqlx::query(
            "delete from cvm_tickers t
              using (select distinct cnpj, reference_date, version
                       from unnest($1::text[], $2::date[], $3::int[])
                            as r (cnpj, reference_date, version)) f
              where t.cnpj = f.cnpj
                and (t.reference_date, t.version) <= (f.reference_date, f.version)",
        )
        .bind(&cnpjs)
        .bind(&dates)
        .bind(&versions)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into cvm_tickers
                (cnpj, ticker, kind, preferred_class, reference_date, version, trading_since,
                 listed_since, dates_read, updated_at)
             select r.cnpj, r.ticker, r.kind, r.class, r.reference_date, r.version,
                    r.trading_since, r.listed_since, true, $7
               from unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::date[], $6::int[],
                           $8::date[], $9::date[])
                    as r (cnpj, ticker, kind, class, reference_date, version, trading_since,
                          listed_since)
              where r.ticker <> ''
                and not exists (select 1 from cvm_tickers o
                                 where o.cnpj = r.cnpj
                                   and (o.reference_date, o.version)
                                       > (r.reference_date, r.version))
             on conflict (cnpj, ticker) do nothing",
        )
        .bind(&cnpjs)
        .bind(&tickers)
        .bind(&kinds)
        .bind(&classes)
        .bind(&dates)
        .bind(&versions)
        .bind(now)
        .bind(&trading)
        .bind(&listed)
        .execute(&mut *tx)
        .await?;
        // O código guardado de uma companhia que saiu do arquivo do ano: fica
        // sem as datas, mas lido. Sem a marca, o arquivo seria baixado de novo
        // a cada rodada.
        sqlx::query(
            "update cvm_tickers set dates_read = true
              where not dates_read and extract(year from reference_date)::int = any($1)",
        )
        .bind(&years)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Se algum código de negociação do formulário de `year` foi gravado sem o
    /// começo da negociação e da listagem (por um código de antes da migração
    /// 0090, ou por um pod antigo durante o canário): o arquivo do ano é lido
    /// de novo, inteiro.
    pub async fn ticker_dates_missing(&self, year: i32) -> Result<bool, StoreError> {
        let (missing,): (bool,) = sqlx::query_as(
            "select exists (select 1 from cvm_tickers
                             where not dates_read
                               and reference_date >= make_date($1, 1, 1)
                               and reference_date < make_date($1 + 1, 1, 1))",
        )
        .bind(year)
        .fetch_one(&self.pool)
        .await?;
        Ok(missing)
    }

    /// O que a conta do histórico lê de uma companhia pelo emissor da B3
    /// (`WEGE`). `None`: o emissor ainda não foi buscado ou a B3 não deu
    /// código CVM.
    pub async fn company_inputs(&self, issuer: &str) -> Result<Option<CompanyInputs>, StoreError> {
        let codes = self.issuer_codes(&[issuer.to_owned()]).await?;
        let Some(code) = codes.get(issuer) else {
            return Ok(None);
        };
        let Some(cvm_code) = code.cvm_code else {
            return Ok(None);
        };
        let filings = self
            .company_filings(&[cvm_code])
            .await?
            .remove(&cvm_code)
            .unwrap_or_default();
        let registration: Option<RegistrationRow> = sqlx::query_as(
            "select cnpj, name, status, issuer_status, sector, constituted_on, share_control,
                    category, market
               from cvm_companies where cvm_code = $1",
        )
        .bind(cvm_code)
        .fetch_optional(&self.pool)
        .await?;
        Ok(Some(CompanyInputs {
            cvm_code,
            total_shares: code.total_shares,
            filings,
            registration: registration.map(|r| Registration {
                cvm_code,
                cnpj: r.cnpj,
                name: r.name,
                status: r.status,
                issuer_status: r.issuer_status,
                sector: r.sector,
                constituted_on: r.constituted_on,
                share_control: r.share_control,
                category: r.category,
                market: r.market,
            }),
        }))
    }

    /// O que a conta do desconto lê de uma holding (CNPJ só com os dígitos):
    /// o capital e os códigos dela, e cada participação declarada com os
    /// códigos, a posição e o capital da investida.
    pub async fn holding_inputs(&self, holder: &str) -> Result<HoldingInputs, StoreError> {
        let stakes: Vec<StakeRow> = sqlx::query_as(
            "select investee_cnpj, investee_name, percent, reference_date
               from cvm_holding_stakes where holder_cnpj = $1
              order by percent desc nulls last, investee_name",
        )
        .bind(holder)
        .fetch_all(&self.pool)
        .await?;
        let mut companies: Vec<String> = stakes.iter().map(|s| s.investee_cnpj.clone()).collect();
        companies.push(holder.to_owned());
        let ticker_rows: Vec<TickerDbRow> = sqlx::query_as(
            "select cnpj, ticker, kind, preferred_class from cvm_tickers
              where cnpj = any($1) order by cnpj, ticker",
        )
        .bind(&companies)
        .fetch_all(&self.pool)
        .await?;
        let mut tickers: HashMap<String, Vec<Ticker>> = HashMap::new();
        for row in ticker_rows {
            let (cnpj, ticker) = ticker_of(row)?;
            tickers.entry(cnpj).or_default().push(ticker);
        }
        let capital: HashMap<String, ShareCapital> =
            sqlx::query_as::<_, (String, Decimal, Decimal)>(
                "select cnpj, common, preferred from cvm_share_capital where cnpj = any($1)",
            )
            .bind(&companies)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|(cnpj, common, preferred)| {
                (
                    cnpj,
                    ShareCapital {
                        common: common.normalize(),
                        preferred: preferred.normalize(),
                    },
                )
            })
            .collect();
        let positions: HashMap<String, Position> = sqlx::query_as::<_, PositionRow>(
            "select investee_cnpj, common, preferred, via, changed_on
               from cvm_holding_positions where holder_cnpj = $1",
        )
        .bind(holder)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|p| {
            (
                p.investee_cnpj,
                Position {
                    common: p.common.normalize(),
                    preferred: p.preferred.normalize(),
                    via: p.via,
                    changed_on: p.changed_on,
                },
            )
        })
        .collect();
        let stakes_reference = stakes.iter().map(|s| s.reference_date).max();
        Ok(HoldingInputs {
            capital: capital.get(holder).copied(),
            tickers: tickers.remove(holder).unwrap_or_default(),
            stakes: stakes
                .into_iter()
                .map(|s| StakeInput {
                    tickers: tickers.get(&s.investee_cnpj).cloned().unwrap_or_default(),
                    position: positions.get(&s.investee_cnpj).cloned(),
                    capital: capital.get(&s.investee_cnpj).copied(),
                    investee_cnpj: s.investee_cnpj,
                    name: s.investee_name,
                    declared_percent: s.percent.map(|p| p.normalize()),
                })
                .collect(),
            stakes_reference,
        })
    }
}
