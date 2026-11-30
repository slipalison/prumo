//! As regras de saúde que a pessoa ligou, desligou ou ajustou em cada carteira.

use uuid::Uuid;

use super::{Store, StoreError};
use crate::domain::health::{HealthConfig, IncomeHistory, RuleId, RuleSetting};
use crate::domain::income::Entry;
use crate::domain::portfolio::{PortfolioId, Scope};
use time::Date;

impl Store {
    /// As sete regras originais da carteira (as da Saúde). A configuração é a
    /// mesma da Análise: as regras novas ficam de fora.
    pub async fn health_config(&self, portfolio: PortfolioId) -> Result<HealthConfig, StoreError> {
        Ok(self.analysis_config(portfolio).await?.health())
    }

    /// Os proventos do alcance como as regras de renda os leem: o livro todo,
    /// do mais velho ao mais novo, com `today` para separar o recebido.
    pub async fn income_history(
        &self,
        scope: &Scope,
        today: Date,
    ) -> Result<IncomeHistory, StoreError> {
        let entries = self
            .income_ledger(scope)
            .await?
            .iter()
            .map(|event| Entry {
                pay_date: event.pay_date,
                net: event.net,
                payer_key: event.payer_key(),
                payer_label: event.payer_label(),
            })
            .collect();
        Ok(IncomeHistory { today, entries })
    }

    /// Grava as regras dadas na carteira (as outras ficam como estão), tudo ou
    /// nada.
    pub async fn save_health_rules(
        &self,
        user: Uuid,
        portfolio: PortfolioId,
        rules: &[(RuleId, RuleSetting)],
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for (rule, setting) in rules {
            sqlx::query(
                "insert into health_rules (user_id, portfolio_id, rule, enabled, threshold)
                 values ($1, $2, $3, $4, $5)
                 on conflict (portfolio_id, rule) do update set
                    enabled = excluded.enabled, threshold = excluded.threshold",
            )
            .bind(user)
            .bind(portfolio.as_uuid())
            .bind(rule.as_str())
            .bind(setting.enabled)
            .bind(setting.threshold)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
