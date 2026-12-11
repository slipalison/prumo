//! A B3 falsa do mercado: o texto de um pregão da COTAHIST no formato de
//! verdade (linhas de 245 caracteres) e as fontes de pregão e de emissor em
//! memória. Papéis, ISINs e números inventados.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use async_trait::async_trait;
use prumo::domain::income_auto::CashAnnouncement;
use prumo::market::b3::{IssuerSource, SessionSource};
use prumo::store::market::IssuerFacts;
use rust_decimal::Decimal;
use time::Date;

pub struct Paper<'a> {
    pub bdi: &'a str,
    pub symbol: &'a str,
    pub market: &'a str,
    pub close_cents: i64,
    pub volume_cents: i64,
    pub isin: &'a str,
}

/// Um papel do lote padrão (FII pelo ISIN `CTF`).
pub fn paper<'a>(symbol: &'a str, isin: &'a str, close_cents: i64, volume_cents: i64) -> Paper<'a> {
    let bdi = if isin.contains("CTF") { "12" } else { "02" };
    Paper {
        bdi,
        symbol,
        market: "010",
        close_cents,
        volume_cents,
        isin,
    }
}

pub fn line(date: Date, p: &Paper<'_>) -> String {
    let mut s = format!(
        "01{:04}{:02}{:02}{}{:<12}{}{:<12}{:<10}   R$  ",
        date.year(),
        u8::from(date.month()),
        date.day(),
        p.bdi,
        p.symbol,
        p.market,
        "FICTICIA",
        "ON",
    );
    for _ in 0..7 {
        s.push_str(&format!("{:013}", p.close_cents));
    }
    s.push_str(&format!("{:05}{:018}{:018}", 10, 1000, p.volume_cents));
    s.push_str(&format!(
        "{:013}0{}{:07}{:013}{:<12}100",
        0, "99991231", 1, 0, p.isin
    ));
    assert_eq!(s.len(), 245);
    s
}

/// O arquivo do pregão: cabeçalho, uma linha por papel e rodapé.
pub fn session(date: Date, papers: &[Paper<'_>]) -> Vec<u8> {
    let stamp = format!(
        "{:04}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    );
    let mut text = format!("{:<245}\r\n", format!("00COTAHIST.2026BOVESPA {stamp}"));
    for p in papers {
        text.push_str(&line(date, p));
        text.push_str("\r\n");
    }
    text.push_str(&format!(
        "{:<245}\r\n",
        format!("99COTAHIST.2026BOVESPA {stamp}")
    ));
    text.into_bytes()
}

/// Os pregões em memória; dia sem arquivo é 404 (ausente).
#[derive(Default)]
pub struct FakeSessions {
    pub files: Mutex<HashMap<Date, Result<Vec<u8>, String>>>,
    pub calls: AtomicUsize,
}

#[async_trait]
impl SessionSource for FakeSessions {
    async fn session(&self, date: Date) -> Result<Option<Vec<u8>>, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.files.lock().unwrap().get(&date) {
            None => Ok(None),
            Some(Ok(text)) => Ok(Some(text.clone())),
            Some(Err(e)) => Err(e.clone()),
        }
    }
}

/// As páginas dos emissores em memória; emissor desconhecido é a B3 fora do
/// ar.
#[derive(Default)]
pub struct FakeIssuers {
    pub facts: Mutex<HashMap<String, IssuerFacts>>,
    pub calls: AtomicUsize,
}

#[async_trait]
impl IssuerSource for FakeIssuers {
    async fn issuer(&self, issuer: &str, _venue: &'static str) -> Result<IssuerFacts, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.facts
            .lock()
            .unwrap()
            .get(issuer)
            .cloned()
            .ok_or_else(|| "B3 fora do ar".to_owned())
    }
}

/// Um dividendo da página do emissor.
pub fn cash(issuer: &str, isin: &str, record: Date, rate: Decimal) -> CashAnnouncement {
    CashAnnouncement {
        issuer: issuer.to_owned(),
        isin: isin.to_owned(),
        label: "DIVIDENDO".to_owned(),
        record_date: record,
        rate,
        pay_date: None,
        approved_on: None,
        related_to: None,
    }
}
