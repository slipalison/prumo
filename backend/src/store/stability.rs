//! O dado da nota de estabilidade calculada no Postgres (migração 0092): o
//! resultado da operação de todas as companhias da CVM e o que o cadastro diz de
//! cada uma. Quem lê é a tarefa do Selo Prumo (`crate::seal`).

use std::collections::BTreeSet;

use rust_decimal::Decimal;
use time::OffsetDateTime;

use super::fundamentals::{lock, mark_checked, set_reader_version};
use super::{Store, StoreError};
use crate::domain::stability::{OperatingYear, RegisteredCompany};
use crate::fundamentals::download::Validators;
use crate::fundamentals::OPERATING_READER_VERSION;

impl Store {
    /// Troca o que veio do arquivo da DFP de `file_year` pelo lido agora, e marca
    /// o arquivo como lido. A linha igual à gravada fica intacta: a CVM regera os
    /// arquivos com o mesmo conteúdo, e o selo recalcula tudo quando o
    /// `updated_at` anda (`Store::seal_fingerprint`). Exercício que já veio de um
    /// arquivo mais novo fica com ele.
    pub async fn save_operating_results(
        &self,
        key: &str,
        file_year: i32,
        rows: &[OperatingYear],
        validators: &Validators,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let codes: Vec<i32> = rows.iter().map(|r| r.cvm_code).collect();
        let years: Vec<i32> = rows.iter().map(|r| r.year).collect();
        let results: Vec<Decimal> = rows.iter().map(|r| r.result).collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        sqlx::query(
            "delete from cvm_operating_results
              where file_year = $1
                and (cvm_code, fiscal_year) not in (select * from unnest($2::int[], $3::int[]))",
        )
        .bind(file_year)
        .bind(&codes)
        .bind(&years)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "insert into cvm_operating_results as o
                    (cvm_code, fiscal_year, file_year, result, updated_at)
             select cvm_code, fiscal_year, $1, result, $5
               from unnest($2::int[], $3::int[], $4::numeric[])
                    as r (cvm_code, fiscal_year, result)
             on conflict (cvm_code, fiscal_year) do update set
                file_year = excluded.file_year, result = excluded.result,
                updated_at = excluded.updated_at
              where o.file_year <= excluded.file_year
                and (o.file_year, o.result) is distinct from (excluded.file_year, excluded.result)",
        )
        .bind(file_year)
        .bind(&codes)
        .bind(&years)
        .bind(&results)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        mark_checked(&mut tx, key, validators, &BTreeSet::new(), now).await?;
        set_reader_version(&mut tx, key, OPERATING_READER_VERSION).await?;
        tx.commit().await?;
        Ok(())
    }

    /// O resultado da operação de todas as companhias, em todos os exercícios
    /// lidos.
    pub async fn operating_results(&self) -> Result<Vec<OperatingYear>, StoreError> {
        let rows: Vec<(i32, i32, Decimal)> = sqlx::query_as(
            "select cvm_code, fiscal_year, result from cvm_operating_results
              order by cvm_code, fiscal_year",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(cvm_code, year, result)| OperatingYear {
                cvm_code,
                year,
                result: result.normalize(),
            })
            .collect())
    }

    /// Os anos de arquivo da DFP com linhas gravadas. Pelo que está gravado, não
    /// pelo estado do arquivo: uma falha (ou um 404) depois da leitura não apaga
    /// nada, e arquivo lido sempre traz companhia.
    pub async fn operating_file_years(&self) -> Result<BTreeSet<i32>, StoreError> {
        let years: Vec<(i32,)> =
            sqlx::query_as("select distinct file_year from cvm_operating_results")
                .fetch_all(&self.pool)
                .await?;
        Ok(years.into_iter().map(|(year,)| year).collect())
    }

    /// Todas as companhias do cadastro da CVM, estejam ou não na bolsa hoje.
    pub async fn registered_companies(&self) -> Result<Vec<RegisteredCompany>, StoreError> {
        type Row = (i32, Option<String>, Option<String>, Option<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "select cvm_code, sector, category, market from cvm_companies order by cvm_code",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(cvm_code, activity, category, market)| RegisteredCompany {
                cvm_code,
                activity,
                category,
                market,
            })
            .collect())
    }
}
