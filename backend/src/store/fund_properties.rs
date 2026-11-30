//! Imóveis dos FIIs no Postgres (migração 0040): o informe trimestral de cada
//! fundo (`cvm_fund_quarters`) e os imóveis que ele declara
//! (`cvm_fund_properties`), trimestre a trimestre, de todos os fundos do
//! arquivo da CVM. Referência compartilhada entre as carteiras.
//!
//! Toda escrita é uma transação curta sob `pg_advisory_xact_lock` do arquivo
//! (`fund_properties:2026`), como a dos fundamentos: nenhuma conexão fica presa
//! durante o download. O estado de cada arquivo mora em `cvm_sources`.
//!
//! A vacância do fundo em cada trimestre e o estado de cada imóvel não são
//! gravados: saem da conta na leitura (`domain::fund_properties`), então mudar a
//! regra não pede baixar de novo.

use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use super::fundamentals::{lock, mark_checked};
use super::{decode_error, Store, StoreError};
use crate::domain::fund_properties::{
    vacancy_history, FundProperty, PropertyKind, Quarter, VacancyPoint,
};
use crate::fund_properties::cvm::QuarterFile;
use crate::fundamentals::download::Validators;

/// Quantos imóveis vão por comando ao gravar (o arquivo de 2026 tem 17 mil).
const CHUNK: usize = 4000;

/// O que um arquivo anual gravou.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Saved {
    /// Informes gravados ou trocados (versão igual ou mais nova que a guardada).
    pub quarters: usize,
    /// Imóveis gravados desses informes.
    pub properties: usize,
}

/// O que o banco guarda de um fundo: os informes (do mais velho ao mais novo) e
/// a data do informe mais novo de todo o banco, para dizer que o deste fundo
/// ficou para trás.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FundProperties {
    pub quarters: Vec<Quarter>,
    /// O trimestre mais novo que algum fundo entregou.
    pub newest_reference_date: Option<Date>,
    /// A última conferência de um arquivo de imóveis que deu certo.
    pub synced_at: Option<OffsetDateTime>,
}

type PropertyRow = (
    Date,
    String,
    String,
    String,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
    Option<Decimal>,
);

impl Store {
    /// Grava os informes lidos de um arquivo. Um informe só troca o guardado
    /// se a versão for igual ou maior (reapresentação vence; arquivo velho não
    /// desfaz reapresentação), e troca com os imóveis dele inteiros. Informe
    /// com data anterior a `keep_from` é apagado (a janela do que a tela mostra).
    pub async fn save_fund_properties(
        &self,
        key: &str,
        quarters: &[QuarterFile],
        validators: &Validators,
        keep_from: Date,
        now: OffsetDateTime,
    ) -> Result<Saved, StoreError> {
        let cnpjs: Vec<&str> = quarters.iter().map(|q| q.cnpj.as_str()).collect();
        let dates: Vec<Date> = quarters.iter().map(|q| q.reference_date).collect();
        let versions: Vec<i32> = quarters.iter().map(|q| q.version).collect();
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, key).await?;
        let written: Vec<(String, Date)> = sqlx::query_as(
            "insert into cvm_fund_quarters as f (cnpj, reference_date, version, updated_at)
             select cnpj, reference_date, version, $4
               from unnest($1::text[], $2::date[], $3::int[]) as q (cnpj, reference_date, version)
              where reference_date >= $5
             on conflict (cnpj, reference_date) do update set
                version = excluded.version, updated_at = excluded.updated_at
              where f.version <= excluded.version
             returning cnpj, reference_date",
        )
        .bind(&cnpjs)
        .bind(&dates)
        .bind(&versions)
        .bind(now)
        .bind(keep_from)
        .fetch_all(&mut *tx)
        .await?;
        let replaced: HashSet<(&str, Date)> =
            written.iter().map(|(c, d)| (c.as_str(), *d)).collect();
        let (clean_cnpjs, clean_dates): (Vec<&str>, Vec<Date>) = replaced.iter().copied().unzip();
        sqlx::query(
            "delete from cvm_fund_properties p
              using unnest($1::text[], $2::date[]) as r (cnpj, reference_date)
              where p.cnpj = r.cnpj and p.reference_date = r.reference_date",
        )
        .bind(&clean_cnpjs)
        .bind(&clean_dates)
        .execute(&mut *tx)
        .await?;
        let mut rows: Vec<(&str, Date, i32, &FundProperty)> = Vec::new();
        for quarter in quarters {
            if !replaced.contains(&(quarter.cnpj.as_str(), quarter.reference_date)) {
                continue;
            }
            for (position, property) in quarter.properties.iter().enumerate() {
                rows.push((
                    quarter.cnpj.as_str(),
                    quarter.reference_date,
                    i32::try_from(position).unwrap_or(i32::MAX),
                    property,
                ));
            }
        }
        for chunk in rows.chunks(CHUNK) {
            insert_properties(&mut tx, chunk).await?;
        }
        sqlx::query("delete from cvm_fund_quarters where reference_date < $1")
            .bind(keep_from)
            .execute(&mut *tx)
            .await?;
        mark_checked(
            &mut tx,
            key,
            validators,
            &std::collections::BTreeSet::new(),
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(Saved {
            quarters: written.len(),
            properties: rows.len(),
        })
    }

    /// A vacância física de cada trimestre guardado, de cada fundo (pelo CNPJ
    /// como a CVM escreve), do mais velho ao mais novo: a mesma conta da linha de
    /// vacância da seção Imóveis, para o card Fundamentos nunca divergir dela. Lê
    /// só a área e a vacância dos imóveis para renda acabados. Fundo sem informe
    /// guardado não entra.
    pub async fn fund_vacancy_histories(
        &self,
        cnpjs: &[&str],
    ) -> Result<HashMap<String, Vec<VacancyPoint>>, StoreError> {
        if cnpjs.is_empty() {
            return Ok(HashMap::new());
        }
        let quarters: Vec<(String, Date, i32)> = sqlx::query_as(
            "select cnpj, reference_date, version from cvm_fund_quarters
              where cnpj = any($1) order by cnpj, reference_date",
        )
        .bind(cnpjs)
        .fetch_all(&self.pool)
        .await?;
        let rows: Vec<(String, Date, Option<Decimal>, Option<Decimal>)> = sqlx::query_as(
            "select cnpj, reference_date, area, vacancy from cvm_fund_properties
              where cnpj = any($1) and kind = 'rental'
              order by cnpj, reference_date, position",
        )
        .bind(cnpjs)
        .fetch_all(&self.pool)
        .await?;
        let mut rentals: HashMap<(String, Date), Vec<FundProperty>> = HashMap::new();
        for (cnpj, reference_date, area, vacancy) in rows {
            rentals
                .entry((cnpj, reference_date))
                .or_default()
                .push(FundProperty {
                    kind: PropertyKind::Rental,
                    name: String::new(),
                    address: String::new(),
                    area: area.map(|d| d.normalize()),
                    vacancy: vacancy.map(|d| d.normalize()),
                    delinquency: None,
                    revenue_share: None,
                });
        }
        let mut by_fund: HashMap<String, Vec<Quarter>> = HashMap::new();
        for (cnpj, reference_date, version) in quarters {
            let properties = rentals
                .remove(&(cnpj.clone(), reference_date))
                .unwrap_or_default();
            by_fund.entry(cnpj).or_default().push(Quarter {
                reference_date,
                version,
                properties,
            });
        }
        Ok(by_fund
            .into_iter()
            .map(|(cnpj, quarters)| (cnpj, vacancy_history(&quarters)))
            .collect())
    }

    /// Os informes guardados de um fundo (pelo CNPJ como a CVM escreve), com os
    /// imóveis de cada um, do mais velho ao mais novo.
    pub async fn fund_properties(&self, cnpj: &str) -> Result<FundProperties, StoreError> {
        let quarters: Vec<(Date, i32)> = sqlx::query_as(
            "select reference_date, version from cvm_fund_quarters
              where cnpj = $1 order by reference_date",
        )
        .bind(cnpj)
        .fetch_all(&self.pool)
        .await?;
        let rows: Vec<PropertyRow> = sqlx::query_as(
            "select reference_date, kind, name, address, area, vacancy, delinquency, revenue_share
               from cvm_fund_properties
              where cnpj = $1 order by reference_date, position",
        )
        .bind(cnpj)
        .fetch_all(&self.pool)
        .await?;
        let mut by_date: HashMap<Date, Vec<FundProperty>> = HashMap::new();
        for (reference_date, kind, name, address, area, vacancy, delinquency, revenue_share) in rows
        {
            by_date
                .entry(reference_date)
                .or_default()
                .push(FundProperty {
                    kind: PropertyKind::parse(&kind).ok_or_else(|| decode_error(&kind))?,
                    name,
                    address,
                    area: area.map(|d| d.normalize()),
                    vacancy: vacancy.map(|d| d.normalize()),
                    delinquency: delinquency.map(|d| d.normalize()),
                    revenue_share: revenue_share.map(|d| d.normalize()),
                });
        }
        let quarters = quarters
            .into_iter()
            .map(|(reference_date, version)| Quarter {
                reference_date,
                version,
                properties: by_date.remove(&reference_date).unwrap_or_default(),
            })
            .collect();
        let (newest,): (Option<Date>,) =
            sqlx::query_as("select max(reference_date) from cvm_fund_quarters")
                .fetch_one(&self.pool)
                .await?;
        let (synced_at,): (Option<OffsetDateTime>,) = sqlx::query_as(
            "select max(checked_at) from cvm_sources where source like 'fund_properties:%'",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(FundProperties {
            quarters,
            newest_reference_date: newest,
            synced_at,
        })
    }
}

async fn insert_properties(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    rows: &[(&str, Date, i32, &FundProperty)],
) -> Result<(), StoreError> {
    let cnpjs: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let dates: Vec<Date> = rows.iter().map(|r| r.1).collect();
    let positions: Vec<i32> = rows.iter().map(|r| r.2).collect();
    let kinds: Vec<&str> = rows.iter().map(|r| r.3.kind.as_str()).collect();
    let names: Vec<&str> = rows.iter().map(|r| r.3.name.as_str()).collect();
    let addresses: Vec<&str> = rows.iter().map(|r| r.3.address.as_str()).collect();
    let areas: Vec<Option<Decimal>> = rows.iter().map(|r| r.3.area).collect();
    let vacancies: Vec<Option<Decimal>> = rows.iter().map(|r| r.3.vacancy).collect();
    let delinquencies: Vec<Option<Decimal>> = rows.iter().map(|r| r.3.delinquency).collect();
    let shares: Vec<Option<Decimal>> = rows.iter().map(|r| r.3.revenue_share).collect();
    sqlx::query(
        "insert into cvm_fund_properties
            (cnpj, reference_date, position, kind, name, address, area, vacancy, delinquency,
             revenue_share)
         select * from unnest($1::text[], $2::date[], $3::int[], $4::text[], $5::text[],
                              $6::text[], $7::numeric[], $8::numeric[], $9::numeric[],
                              $10::numeric[])",
    )
    .bind(&cnpjs)
    .bind(&dates)
    .bind(&positions)
    .bind(&kinds)
    .bind(&names)
    .bind(&addresses)
    .bind(&areas)
    .bind(&vacancies)
    .bind(&delinquencies)
    .bind(&shares)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
