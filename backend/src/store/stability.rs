//! O que a nota de estabilidade do Selo Prumo lê do banco (docs/selo.md, "A nota
//! calculada"): o resultado da operação de cada companhia por exercício e o
//! cadastro da CVM.

use std::collections::BTreeSet;

use rust_decimal::Decimal;

use super::{Store, StoreError};
use crate::domain::stability::{OperatingYear, RegisteredCompany};

impl Store {
    /// O resultado da operação de todas as companhias, por exercício.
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

    /// Os anos de arquivo da DFP que têm resultado gravado.
    pub async fn operating_file_years(&self) -> Result<BTreeSet<i32>, StoreError> {
        let rows: Vec<(i32,)> =
            sqlx::query_as("select distinct file_year from cvm_operating_results")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|(year,)| year).collect())
    }

    /// As companhias do cadastro da CVM, com a atividade e o registro.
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
