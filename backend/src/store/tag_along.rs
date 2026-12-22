//! O tag along de PN e unit no Postgres (migração 0091): o percentual declarado
//! no Formulário de Referência, a resposta do informe de governança e a carteira
//! do dia do ITAG. Quem lê é a tarefa do Selo Prumo (`crate::seal`).

use std::collections::{BTreeSet, HashMap};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::fundamentals::{lock, mark_checked};
use super::{Store, StoreError};
use crate::domain::seal::facts::ShareType;
use crate::domain::seal::tag_along::{DeclaredLine, FilesRead, GovernanceReport, PracticeAnswer};
use crate::fundamentals::download::Validators;
use crate::fundamentals::tag_along::{DeclaredRow, ReportRow};

/// O maior motivo de falha guardado.
const MAX_ERROR: usize = 300;

/// A última carteira do dia de um índice da B3 e a última tentativa de lê-la.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexPortfolioState {
    /// A data que a B3 dá à carteira; `None`: nunca lida.
    pub listed_on: Option<Date>,
    pub symbols: BTreeSet<String>,
    pub fetched_at: Option<OffsetDateTime>,
    pub attempted_at: Option<OffsetDateTime>,
    pub last_error: Option<String>,
}

type IndexRow = (
    Option<Date>,
    Vec<String>,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
    Option<String>,
);

fn index_state(
    (listed_on, symbols, fetched_at, attempted_at, last_error): IndexRow,
) -> IndexPortfolioState {
    IndexPortfolioState {
        listed_on,
        symbols: symbols.into_iter().collect(),
        fetched_at,
        attempted_at,
        last_error,
    }
}

impl Store {
    /// Troca o tag along declarado pelo do arquivo lido, inteiro.
    pub async fn save_declared_tag_along(
        &self,
        key: &str,
        rows: &[DeclaredRow],
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let cnpjs: Vec<&str> = rows.iter().map(|r| r.cnpj.as_str()).collect();
        let shares: Vec<&str> = rows.iter().map(|r| r.line.share.as_str()).collect();
        let classes: Vec<&str> = rows
            .iter()
            .map(|r| r.line.class.as_deref().unwrap_or_default())
            .collect();
        let percents: Vec<Option<Decimal>> = rows.iter().map(|r| r.line.percent).collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.form.0).collect();
        let versions: Vec<i32> = rows.iter().map(|r| r.form.1).collect();
        let delivered: Vec<Option<Date>> = rows.iter().map(|r| r.line.delivered_on).collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        sqlx::query("delete from cvm_declared_tag_along")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into cvm_declared_tag_along
                    (cnpj, share_type, share_class, percent, reference_date, version,
                     delivered_on, updated_at)
             select cnpj, share_type, share_class, percent, reference_date, version,
                    delivered_on, $8
               from unnest($1::text[], $2::text[], $3::text[], $4::numeric[], $5::date[],
                           $6::int[], $7::date[])
                    as r (cnpj, share_type, share_class, percent, reference_date, version,
                          delivered_on)",
        )
        .bind(&cnpjs)
        .bind(&shares)
        .bind(&classes)
        .bind(&percents)
        .bind(&dates)
        .bind(&versions)
        .bind(&delivered)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Grava as respostas do informe de governança de `year`. A de uma versão
    /// mais velha que a gravada não entra.
    pub async fn save_governance_answers(
        &self,
        key: &str,
        year: i32,
        rows: &[ReportRow],
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let cnpjs: Vec<&str> = rows.iter().map(|r| r.cnpj.as_str()).collect();
        let answers: Vec<Option<&str>> = rows
            .iter()
            .map(|r| r.report.answer.map(PracticeAnswer::as_str))
            .collect();
        let dates: Vec<Date> = rows.iter().map(|r| r.form.0).collect();
        let versions: Vec<i32> = rows.iter().map(|r| r.form.1).collect();
        let delivered: Vec<Option<Date>> = rows.iter().map(|r| r.report.delivered_on).collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        sqlx::query(
            "insert into cvm_governance_answers as a
                    (cnpj, file_year, answer, reference_date, version, delivered_on, updated_at)
             select cnpj, $2, answer, reference_date, version, delivered_on, $7
               from unnest($1::text[], $3::text[], $4::date[], $5::int[], $6::date[])
                    as r (cnpj, answer, reference_date, version, delivered_on)
             on conflict (cnpj, file_year) do update set
                answer = excluded.answer, reference_date = excluded.reference_date,
                version = excluded.version, delivered_on = excluded.delivered_on,
                updated_at = excluded.updated_at
              where (a.reference_date, a.version) <= (excluded.reference_date, excluded.version)",
        )
        .bind(&cnpjs)
        .bind(year)
        .bind(&answers)
        .bind(&dates)
        .bind(&versions)
        .bind(&delivered)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Quais arquivos já foram lidos com sucesso: o formulário, e o informe de
    /// governança de `year`. Pelo que está gravado, não pelo estado do arquivo:
    /// uma falha (ou um 404) depois da leitura não apaga nada, e o que se leu
    /// continua valendo. Os dois sempre trazem companhia: sem linha, não houve
    /// leitura.
    pub async fn tag_along_files_read(&self, year: i32) -> Result<FilesRead, StoreError> {
        let (declared, reports): (bool, bool) = sqlx::query_as(
            "select exists (select 1 from cvm_declared_tag_along),
                    exists (select 1 from cvm_governance_answers where file_year = $1)",
        )
        .bind(year)
        .fetch_one(&self.pool)
        .await?;
        Ok(FilesRead { declared, reports })
    }

    /// As linhas do tag along declarado de cada companhia (CNPJ só com dígitos).
    pub async fn declared_tag_along(
        &self,
        cnpjs: &[String],
    ) -> Result<HashMap<String, Vec<DeclaredLine>>, StoreError> {
        type Row = (String, String, String, Option<Decimal>, Option<Date>);
        let rows: Vec<Row> = sqlx::query_as(
            "select cnpj, share_type, share_class, percent, delivered_on
               from cvm_declared_tag_along where cnpj = any($1)
              order by cnpj, share_type, share_class",
        )
        .bind(cnpjs)
        .fetch_all(&self.pool)
        .await?;
        let mut out: HashMap<String, Vec<DeclaredLine>> = HashMap::new();
        for (cnpj, share, class, percent, delivered_on) in rows {
            let Some(share) = ShareType::parse(&share) else {
                continue;
            };
            out.entry(cnpj).or_default().push(DeclaredLine {
                share,
                class: Some(class).filter(|c| !c.is_empty()),
                percent,
                delivered_on,
            });
        }
        Ok(out)
    }

    /// O informe de governança mais novo de cada companhia entre os arquivos de
    /// `from_year` em diante.
    pub async fn governance_reports(
        &self,
        cnpjs: &[String],
        from_year: i32,
    ) -> Result<HashMap<String, GovernanceReport>, StoreError> {
        let rows: Vec<(String, Option<String>, Option<Date>)> = sqlx::query_as(
            "select distinct on (cnpj) cnpj, answer, delivered_on
               from cvm_governance_answers where cnpj = any($1) and file_year >= $2
              order by cnpj, reference_date desc, version desc, file_year desc",
        )
        .bind(cnpjs)
        .bind(from_year)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(cnpj, answer, delivered_on)| {
                let answer = answer.as_deref().and_then(PracticeAnswer::parse);
                (
                    cnpj,
                    GovernanceReport {
                        answer,
                        delivered_on,
                    },
                )
            })
            .collect())
    }

    /// A última carteira do dia lida de um índice da B3.
    pub async fn index_portfolio(&self, index: &str) -> Result<IndexPortfolioState, StoreError> {
        let row: Option<IndexRow> = sqlx::query_as(
            "select listed_on, symbols, fetched_at, attempted_at, last_error
               from b3_index_portfolios where index_code = $1",
        )
        .bind(index)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(index_state).unwrap_or_default())
    }

    /// Reserva a leitura da carteira para esta réplica até `now + claim_for`, e
    /// a devolve como estava ao reservar. `None`: outra réplica está lendo.
    pub async fn claim_index_portfolio(
        &self,
        index: &str,
        now: OffsetDateTime,
        claim_for: time::Duration,
    ) -> Result<Option<IndexPortfolioState>, StoreError> {
        let row: Option<IndexRow> = sqlx::query_as(
            "insert into b3_index_portfolios as p (index_code, claimed_until) values ($1, $3)
             on conflict (index_code) do update set claimed_until = excluded.claimed_until
              where p.claimed_until is null or p.claimed_until <= $2
             returning listed_on, symbols, fetched_at, attempted_at, last_error",
        )
        .bind(index)
        .bind(now)
        .bind(now + claim_for)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(index_state))
    }

    /// Solta a reserva sem ler (outra réplica já tinha lido).
    pub async fn release_index_portfolio(&self, index: &str) -> Result<(), StoreError> {
        sqlx::query("update b3_index_portfolios set claimed_until = null where index_code = $1")
            .bind(index)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Troca a carteira guardada pela lida e solta a reserva.
    pub async fn save_index_portfolio(
        &self,
        index: &str,
        listed_on: Date,
        symbols: &BTreeSet<String>,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let symbols: Vec<&str> = symbols.iter().map(String::as_str).collect();
        sqlx::query(
            "update b3_index_portfolios
                set listed_on = $2, symbols = $3, fetched_at = $4, attempted_at = $4,
                    last_error = null, claimed_until = null
              where index_code = $1",
        )
        .bind(index)
        .bind(listed_on)
        .bind(&symbols)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Grava só a tentativa que falhou e solta a reserva: a carteira de antes
    /// fica.
    pub async fn record_index_portfolio_failure(
        &self,
        index: &str,
        error: &str,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let error: String = error.chars().take(MAX_ERROR).collect();
        sqlx::query(
            "update b3_index_portfolios
                set attempted_at = $2, last_error = $3, claimed_until = null
              where index_code = $1",
        )
        .bind(index)
        .bind(now)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
