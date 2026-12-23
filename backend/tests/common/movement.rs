//! Uma bolsa inventada para o movimento dos papéis (docs/movimento.md): treze
//! ações de vários emissores, uma unit, seis FIIs e três tipos sem leitura,
//! que sobem e descem perto de 1% por pregão até o último, em que cada um dos
//! roteirizados ([`SCRIPT`]) faz uma coisa.

use prumo::domain::tax::calendar::is_trading_day;
use sqlx::PgPool;
use time::{Date, Duration, OffsetDateTime};

/// (ticker, tipo no histórico, especificação).
pub const PAPERS: [(&str, &str, &str); 23] = [
    ("FORT3", "stock", "ON      NM"),
    ("BETA3", "stock", "ON"),
    ("BETA4", "stock", "PN"),
    ("DLTA3", "stock", "ON      NM"),
    ("OMGA3", "stock", "ON"),
    ("ZETA3", "stock", "ON"),
    ("QUIE3", "stock", "ON"),
    ("FICT5", "stock", "PNA"),
    ("XMPL3", "stock", "ON"),
    ("TEST3", "stock", "ON"),
    ("NADA3", "stock", "ON"),
    ("INVE3", "stock", "ON"),
    ("RETA3", "stock", "ON"),
    ("FORT11", "unit", "UNT     N2"),
    ("GAMA11", "fii", "CI"),
    ("FAKE11", "fii", "CI"),
    ("FUND11", "fii", "CI"),
    ("IMOB11", "fii", "CI"),
    ("PRED11", "fii", "CI"),
    ("TIJO11", "fii", "CI"),
    ("FIAG11", "fiagro", "CI"),
    ("INDX11", "etf", "CI"),
    ("PAPL34", "bdr", "DRN"),
];

/// Quantos papéis têm leitura.
pub const COVERED: usize = 20;

pub const INDUSTRY: &str = "Bens Industriais";
/// Os emissores do setor: cinco papéis além do que se lê.
pub const INDUSTRIALS: [&str; 6] = ["FORT", "BETA", "DLTA", "OMGA", "ZETA", "XMPL"];

/// O que o papel fez num pregão.
#[derive(Debug, Clone, Copy)]
pub struct Act {
    /// A variação do fechamento e a do preço médio, em fração.
    pub change: f64,
    pub average: f64,
    pub trades: i32,
    /// O volume, em vezes o de todo dia.
    pub volume: f64,
}

const fn act(change: f64, average: f64, trades: i32, volume: f64) -> Act {
    Act {
        change,
        average,
        trades,
        volume,
    }
}

/// O último pregão: euforia, pânico, com lastro, poucos negócios e frágil
/// pelos dois motivos. `None`: não negociou.
pub const SCRIPT: [(&str, Option<Act>); 6] = [
    ("FORT3", Some(act(0.09, 0.07, 900, 4.0))),
    ("DLTA3", Some(act(-0.09, -0.08, 800, 5.0))),
    ("OMGA3", Some(act(0.07, 0.06, 500, 2.0))),
    ("ZETA3", Some(act(0.06, 0.05, 50, 1.0))),
    ("BETA3", Some(act(-0.08, -0.01, 14, 0.6))),
    ("QUIE3", None),
];

pub struct Exchange {
    pub pool: PgPool,
    pub sessions: Vec<Date>,
}

pub fn isin(symbol: &str) -> String {
    let class = match symbol.get(4..) {
        Some("3") => "ACNOR",
        Some("4") => "ACNPR",
        Some("5") => "ACNPA",
        _ => "CTF00",
    };
    format!("BR{}{class}1", &symbol[..4])
}

/// Os `count` pregões até `last`, do mais velho ao mais novo.
pub fn sessions_until(last: Date, count: usize) -> Vec<Date> {
    let mut out: Vec<Date> = std::iter::successors(Some(last), |day| day.previous_day())
        .filter(|day| is_trading_day(*day).unwrap())
        .take(count)
        .collect();
    out.reverse();
    out
}

pub fn next_session(day: Date) -> Date {
    let mut next = day + Duration::DAY;
    while !is_trading_day(next).unwrap() {
        next += Duration::DAY;
    }
    next
}

/// O fechamento de um pregão comum: metade dos papéis sobe no dia par, metade
/// no ímpar, cada um com a oscilação dele.
fn everyday(paper: usize, session: usize) -> f64 {
    let base = 20.0 + paper as f64;
    let swing = 0.01 + 0.0005 * paper as f64;
    if (paper + session).is_multiple_of(2) {
        base
    } else {
        base * (1.0 + swing)
    }
}

const TRADES: i32 = 300;
const QUANTITY: i64 = 100_000;

impl Exchange {
    /// `count` pregões até `last`, o último com o roteiro [`SCRIPT`].
    pub async fn open(url: &str, last: Date, count: usize) -> Self {
        let exchange = Self {
            pool: PgPool::connect(url).await.unwrap(),
            sessions: sessions_until(last, count),
        };
        exchange.list().await;
        let (last, everyday) = exchange.sessions.split_last().unwrap();
        for day in everyday {
            exchange.trade(*day, &[]).await;
        }
        exchange.trade(*last, &SCRIPT).await;
        exchange
    }

    async fn list(&self) {
        for (symbol, kind, specification) in PAPERS {
            let issuer = &symbol[..4];
            sqlx::query(
                "insert into b3_history_assets
                    (isin, issuer, kind, symbol, short_name, specification, bdi, first_date,
                     last_date)
                 values ($1, $2, $3, $4, $2, $5, 2, '2010-01-04', $6)",
            )
            .bind(isin(symbol))
            .bind(issuer)
            .bind(kind)
            .bind(symbol)
            .bind(specification)
            .bind(self.sessions.last())
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "insert into b3_history_symbols (symbol, isin, first_date, last_date)
                 values ($1, $2, '2010-01-04', $3)",
            )
            .bind(symbol)
            .bind(isin(symbol))
            .bind(self.sessions.last())
            .execute(&self.pool)
            .await
            .unwrap();
        }
        for issuer in INDUSTRIALS {
            sqlx::query(
                "insert into sector_reference (source, code, sector)
                 values ('b3_stocks', $1, $2)",
            )
            .bind(issuer)
            .bind(INDUSTRY)
            .execute(&self.pool)
            .await
            .unwrap();
        }
    }

    /// Os títulos emitidos: 1 milhão de cotas do GAMA11 e 4 milhões de ações
    /// da BETA, das quais a CVM diz que 1 em 4 é ordinária.
    pub async fn issue(&self) {
        for sql in [
            "insert into market_issuers (issuer, venue, total_shares, fetched_at)
             values ('GAMA', 'fund', 1000000, now()), ('BETA', 'company', 4000000, now())",
            "insert into cvm_companies (cvm_code, cnpj, name, status, updated_at)
             values (1, '11.111.111/0001-11', 'BETA SA', 'ATIVO', now())",
            "insert into b3_issuer_cvm (issuer, cvm_code) values ('BETA', 1)",
            "insert into cvm_share_capital (cnpj, common, preferred, reference_date, version,
                                            updated_at)
             values ('11111111000111', 100, 300, '2025-12-31', 1, now())",
        ] {
            sqlx::query(sql).execute(&self.pool).await.unwrap();
        }
    }

    /// Um pregão: todo papel no de sempre, menos os de `acts`. O da janela
    /// segue a ordem dela; o seguinte ao último repete o dia par.
    pub async fn trade(&self, day: Date, acts: &[(&str, Option<Act>)]) {
        let at = self.sessions.partition_point(|s| *s < day);
        for (i, (symbol, _, _)) in PAPERS.into_iter().enumerate() {
            let (before, usual) = (everyday(i, at.saturating_sub(1)), everyday(i, at));
            let scripted = acts.iter().find(|(s, _)| *s == symbol).map(|(_, act)| act);
            match scripted {
                Some(None) => {}
                Some(Some(act)) => {
                    let (close, average) =
                        (before * (1.0 + act.change), before * (1.0 + act.average));
                    let quantity = (QUANTITY as f64 * act.volume) as i64;
                    self.quote(symbol, day, close, average, act.trades, quantity)
                        .await;
                }
                None => {
                    self.quote(symbol, day, usual, usual, TRADES, QUANTITY)
                        .await;
                }
            }
        }
        sqlx::query(
            "insert into b3_history_sessions (trade_date, source, rows, loaded_at)
             values ($1, 'daily', $2, $3)",
        )
        .bind(day)
        .bind(i32::try_from(PAPERS.len()).unwrap())
        .bind(OffsetDateTime::UNIX_EPOCH)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn quote(
        &self,
        symbol: &str,
        day: Date,
        close: f64,
        average: f64,
        trades: i32,
        quantity: i64,
    ) {
        sqlx::query(
            "insert into b3_history_quotes
                (isin, trade_date, symbol, bdi, quote_factor, open_price, high_price, low_price,
                 avg_price, close_price, trades, quantity, traded_cents)
             values ($1, $2, $3, 2, 1, $5, $5, $5, round($4::numeric, 2), round($5::numeric, 2),
                     $6, $7, $8)
             on conflict (isin, trade_date) do update set
                avg_price = excluded.avg_price, close_price = excluded.close_price,
                trades = excluded.trades, quantity = excluded.quantity,
                traded_cents = excluded.traded_cents",
        )
        .bind(isin(symbol))
        .bind(day)
        .bind(symbol)
        .bind(average)
        .bind(close)
        .bind(trades)
        .bind(quantity)
        .bind((average * quantity as f64 * 100.0).round() as i64)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Divide por `factor` o preço do papel de `day` em diante, como o
    /// desdobramento de 1 para `factor` que ninguém registrou.
    pub async fn split_prices(&self, symbol: &str, day: Date, factor: i32) {
        sqlx::query(
            "update b3_history_quotes
                set close_price = round(close_price / $3, 2), avg_price = round(avg_price / $3, 2),
                    quantity = quantity * $3
              where isin = $1 and trade_date >= $2",
        )
        .bind(isin(symbol))
        .bind(day)
        .bind(factor)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// O desdobramento de 1 para 2 com data com em `record`, na página do
    /// emissor.
    pub async fn record_split(&self, symbol: &str, record: Date) {
        sqlx::query(
            "insert into b3_history_stock_events (issuer, isin, record_date, label, factor, seq)
             values ($1, $2, $3, 'DESDOBRAMENTO', 100, 0)",
        )
        .bind(&symbol[..4])
        .bind(isin(symbol))
        .bind(record)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into b3_history_issuers (issuer, status, fetched_at, attempted_at)
             values ($1, 'read', now(), now()) on conflict do nothing",
        )
        .bind(&symbol[..4])
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// O provento da ação com data com em `record`.
    pub async fn record_cash(&self, symbol: &str, record: Date, rate: f64) {
        sqlx::query(
            "insert into market_issuers (issuer, venue, fetched_at) values ($1, 'fund', now())
             on conflict do nothing",
        )
        .bind(&symbol[..4])
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "insert into market_dividends (issuer, isin, record_date, label, rate)
             values ($1, $2, $3, 'RENDIMENTO', $4)",
        )
        .bind(&symbol[..4])
        .bind(isin(symbol))
        .bind(record)
        .bind(rate)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    pub async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("select count(*) from {table}")))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}
