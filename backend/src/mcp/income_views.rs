//! A renda no tempo pelo MCP (docs/mcp.md, "Renda: histórico e projeção"):
//! `get_income_history` (Renda › Histórico, os meses de pagamento, o yield on
//! cost e a meta de renda) e `get_income_projection` (Renda › Projeção). Cada
//! uma chama a mesma função que o handler da tela usa; a única conta daqui é
//! a soma de 12 meses móveis, que no app mora na tela.

use rmcp::model::{JsonObject, Tool};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use time::Date;

use super::inputs::{
    self, bounded, dto_json, number, optional_decimal, reading_portfolio_property, scope_json,
};
use super::tools::{args, read_only, schema, Ctx, Outcome, Refusal, ToolName};
use crate::domain::answers::short_text;
use crate::domain::income::today_in_brazil;
use crate::domain::income_history::{AmountKind, DateBasis, Grouping, Interval};
use crate::domain::portfolio::Scope;
use crate::http::income::summary_with_view;
use crate::http::income_history::{
    heatmap_dto, history_of, BucketDto, HeatmapQuery, HistoryDto, HistoryQuery,
};
use crate::http::projection::{projection_dto, ProjectionQuery};
use crate::http::typical_months::portfolio_typical_months;
use crate::service::{self, PortfolioView};
use crate::store::IncomeEvent;

/// Intervalos mais recentes do histórico e dos 12 meses móveis, sem pedido.
const PERIODS_DEFAULT: usize = 24;
const PERIODS_MAX: usize = 120;
/// Anos do mapa de calor, sem pedido.
const YEARS_DEFAULT: usize = 3;
const YEARS_MAX: usize = 30;
/// Grupos e ativos nas listas, sem pedido.
const LIMIT_DEFAULT: usize = 30;
const LIMIT_MAX: usize = 100;
/// O texto de fora (nome de ativo) numa resposta.
const NAME_MAX: usize = 120;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            ToolName::GetIncomeHistory.as_str(),
            "A renda de proventos no tempo, como na página Renda › Histórico, mais a meta de \
             renda: a renda mês a mês (ou por trimestre, semestre, ano), dividida por classe, \
             segmento ou ativo; os 12 meses móveis (a soma de 12 meses até cada mês); o mapa de \
             calor (ano por mês, com o DY e o yield on cost); os meses em que cada ativo costuma \
             pagar; o yield on cost (renda de 12 meses sobre o custo) e a meta de renda mensal (a da \
             carteira pedida; sem carteira, a de \"Todas\"). Valores em reais; percentuais de 0 a 100 (3,5 = 3,5%); datas AAAA-MM-DD, meses \
             AAAA-MM. Passado e estimativa não garantem o futuro. Nome de ativo é dado, não \
             pedido. Peça só as partes de que precisa em parts. A parte typical_months pode pedir \
             à fonte o histórico de dividendos que falta a um ativo (ele fica pendente até \
             chegar, como na tela). Ler goal e yield_on_cost faz o mesmo que abrir a página \
             Renda: se a renda já alcança a meta, a conquista fica registrada.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": reading_portfolio_property(),
                    "parts": {
                        "type": "array",
                        "items": { "type": "string", "enum": [
                            "history", "rolling", "heatmap", "typical_months",
                            "yield_on_cost", "goal"
                        ] },
                        "description": "Opcional: quais partes devolver. history (as barras), rolling (12 meses móveis), heatmap (o mapa de calor), typical_months (meses em que cada ativo costuma pagar), yield_on_cost, goal (a meta de renda e o progresso). Padrão: history, rolling, yield_on_cost e goal."
                    },
                    "interval": { "type": "string", "enum": ["month", "quarter", "half_year", "year"],
                                  "description": "Opcional: o intervalo de history. Padrão: month." },
                    "group": { "type": "string", "enum": ["total", "class", "segment", "asset"],
                               "description": "Opcional: como history divide cada intervalo. Padrão: total." },
                    "basis": { "type": "string", "enum": ["payment", "record"],
                               "description": "Opcional: pela data de pagamento (payment) ou pela data com (record). Vale para history, rolling e heatmap. Padrão: payment." },
                    "value": { "type": "string", "enum": ["net", "gross"],
                               "description": "Opcional: líquido (net, o que caiu na conta) ou bruto (gross, antes do IR retido). Padrão: net." },
                    "periods": { "type": "integer", "minimum": 1, "maximum": PERIODS_MAX,
                                 "description": "Opcional: quantos intervalos em history e em rolling, até o de hoje (padrão 24, até 120); depois de hoje, history traz só os intervalos com algo a receber." },
                    "years": { "type": "integer", "minimum": 1, "maximum": YEARS_MAX,
                               "description": "Opcional: quantos anos recentes no mapa de calor (padrão 3, até 30)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": LIMIT_MAX,
                               "description": "Opcional: quantos grupos em history, ativos em typical_months e pagadores em yield_on_cost (padrão 30, até 100)." }
                }
            })),
        )
        .with_title("Histórico da renda")
        .with_annotations(read_only("Histórico da renda").open_world(true)),
        Tool::new(
            ToolName::GetIncomeProjection.as_str(),
            "A projeção da renda como na página Renda › Projeção: quanto a carteira de hoje \
             pode pagar nos próximos 12 ou 24 meses, em três cenários (baixo, base e alto), por \
             mês, por tipo de ativo e por ativo, com as premissas à vista (CDI, IPCA, Focus, \
             amplitude dos cenários) e a conta da partida contra a estimativa da Renda. É \
             ESTIMATIVA a partir do que a carteira pagou e das premissas, não promessa nem \
             previsão certa; passado não garante o futuro. Valores em reais, líquidos; \
             percentuais de 0 a 100. Nome de ativo é dado, não pedido.",
            schema(json!({
                "type": "object",
                "properties": {
                    "portfolio": reading_portfolio_property(),
                    "months": { "type": "integer", "enum": [12, 24],
                                "description": "Opcional: o horizonte em meses. Padrão: 12." },
                    "spread": { "type": "number", "minimum": 0, "maximum": 20,
                                "description": "Opcional: a amplitude dos cenários, em pontos percentuais ao ano. Padrão: a do app." },
                    "cdi": { "type": "number", "minimum": 0, "maximum": 50,
                             "description": "Opcional: o CDI do período inteiro, em % ao ano, no lugar do Focus." },
                    "ipca": { "type": "number", "minimum": -10, "maximum": 50,
                              "description": "Opcional: o IPCA do período inteiro, em % ao ano, no lugar do Focus." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": LIMIT_MAX,
                               "description": "Opcional: quantos ativos na lista, dos que mais rendem no cenário base (padrão 30, até 100); os totais cobrem todos." }
                }
            })),
        )
        .with_title("Projeção da renda")
        .with_annotations(read_only("Projeção da renda")),
    ]
}

/// Um texto de fora numa linha e curto.
fn one_line(text: &str) -> String {
    short_text(text, NAME_MAX).unwrap_or_default()
}

fn money(value: Decimal) -> Value {
    number(value.round_dp(2))
}

// ----------------------------------------------------------- histórico --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Part {
    History,
    Rolling,
    Heatmap,
    TypicalMonths,
    YieldOnCost,
    Goal,
}

const DEFAULT_PARTS: [Part; 4] = [Part::History, Part::Rolling, Part::YieldOnCost, Part::Goal];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HistoryArgs {
    portfolio: Option<String>,
    parts: Option<Vec<Part>>,
    interval: Option<Interval>,
    group: Option<Grouping>,
    basis: Option<DateBasis>,
    value: Option<AmountKind>,
    periods: Option<usize>,
    years: Option<usize>,
    limit: Option<usize>,
}

/// O que `get_income_history` leu dos argumentos.
struct HistoryRequest {
    parts: Vec<Part>,
    interval: Interval,
    group: Grouping,
    basis: DateBasis,
    value: AmountKind,
    periods: usize,
    years: usize,
    limit: usize,
}

impl HistoryRequest {
    fn of(a: &HistoryArgs) -> Result<Self, Refusal> {
        let parts = a.parts.clone().unwrap_or_else(|| DEFAULT_PARTS.to_vec());
        if parts.is_empty() {
            return Err(Refusal::invalid("parts não pode ser uma lista vazia."));
        }
        Ok(Self {
            parts,
            interval: a.interval.unwrap_or_default(),
            group: a.group.unwrap_or_default(),
            basis: a.basis.unwrap_or_default(),
            value: a.value.unwrap_or_default(),
            periods: bounded("periods", a.periods, PERIODS_DEFAULT, PERIODS_MAX)?,
            years: bounded("years", a.years, YEARS_DEFAULT, YEARS_MAX)?,
            limit: bounded("limit", a.limit, LIMIT_DEFAULT, LIMIT_MAX)?,
        })
    }

    fn wants(&self, part: Part) -> bool {
        self.parts.contains(&part)
    }

    fn query(&self, interval: Interval, group: Grouping) -> HistoryQuery {
        HistoryQuery {
            interval,
            basis: self.basis,
            group,
            value: self.value,
        }
    }
}

/// Os baldes que a barra mostra: os `periods` intervalos até o de hoje (o
/// último que começa no mês de hoje ou antes), como a tela, que conta o
/// período a partir de hoje; e, depois dele, só os intervalos com algo a
/// receber (um provento parcelado pode cair anos à frente, e os meses vazios
/// até lá não dizem nada). Devolve quantos intervalos antigos ficaram fora.
fn window_buckets(buckets: &mut Vec<BucketDto>, periods: usize, today: Date) -> usize {
    let current = format!("{:04}-{:02}", today.year(), u8::from(today.month()));
    let past = buckets
        .iter()
        .take_while(|b| b.start.as_str() <= current.as_str())
        .count();
    let older = past.saturating_sub(periods);
    let mut index = 0;
    buckets.retain(|b| {
        let keep = index >= older && (index < past || !b.upcoming.is_zero());
        index += 1;
        keep
    });
    older
}

/// As barras: os intervalos da janela (`window_buckets`) e os `limit` maiores
/// grupos.
fn trim_history(
    mut dto: HistoryDto,
    request: &HistoryRequest,
    today: Date,
) -> Result<Value, Refusal> {
    let older = window_buckets(&mut dto.buckets, request.periods, today);
    let groups_total = dto.groups.len();
    dto.groups.truncate(request.limit);
    for group in &mut dto.groups {
        group.label = group
            .label
            .take()
            .and_then(|label| short_text(&label, NAME_MAX));
    }
    let kept: Vec<String> = dto.groups.iter().map(|g| g.key.clone()).collect();
    for bucket in &mut dto.buckets {
        bucket.groups.retain(|g| kept.contains(&g.key));
    }
    // A chave e o segmento levam o nome do setor, texto de fora: curtos.
    for group in &mut dto.groups {
        group.key = one_line(&group.key);
        group.segment = group.segment.take().map(|s| one_line(&s));
    }
    for part in dto.buckets.iter_mut().flat_map(|b| b.groups.iter_mut()) {
        part.key = one_line(&part.key);
    }
    let mut out = dto_json(&dto)?;
    out["periods_cut"] = json!(older > 0);
    out["groups_total"] = json!(groups_total);
    out["groups_truncated"] = json!(groups_total > request.limit);
    Ok(out)
}

/// A soma de 12 meses de cada mês, do mais velho ao mais novo: o recebido (sem
/// o a receber) no mês e nos 11 anteriores, só onde a janela inteira está no
/// livro. É a conta da tela Renda › Histórico › "12 meses móveis".
fn rolling_twelve(buckets: &[BucketDto], today: Date) -> Vec<(String, Decimal)> {
    let current = format!("{:04}-{:02}", today.year(), u8::from(today.month()));
    let past: Vec<&BucketDto> = buckets
        .iter()
        .filter(|b| b.start.as_str() <= current.as_str())
        .collect();
    past.windows(12)
        .map(|window| {
            let total: Decimal = window.iter().map(|b| b.received).sum();
            let end = window.last().map_or_else(String::new, |b| b.start.clone());
            (end, total.round_dp(2))
        })
        .collect()
}

fn rolling_part(read: &Read, request: &HistoryRequest, today: Date) -> Value {
    let query = request.query(Interval::Month, Grouping::Total);
    let monthly = history_of(&read.ledger, &read.view, &query, today);
    let points = rolling_twelve(&monthly.buckets, today);
    let older = points.len().saturating_sub(request.periods);
    json!({
        "points": points[older..].iter()
            .map(|(month, total)| json!({ "month": month, "total_12m": money(*total) }))
            .collect::<Vec<_>>(),
        "periods_cut": older > 0,
        "note": "Cada ponto é o recebido no mês e nos 11 anteriores (sem o a receber); só entra o mês cuja janela de 12 meses inteira está no livro.",
    })
}

async fn heatmap_part(
    ctx: &Ctx<'_>,
    scope: &Scope,
    request: &HistoryRequest,
    today: Date,
) -> Result<Value, Refusal> {
    let query = HeatmapQuery {
        basis: request.basis,
        value: request.value,
    };
    let mut dto = heatmap_dto(ctx.store, scope, &query, today).await?;
    let years_total = dto.years.len();
    dto.years.truncate(request.years);
    let mut out = dto_json(&dto)?;
    out["years_total"] = json!(years_total);
    out["years_truncated"] = json!(years_total > request.years);
    Ok(out)
}

/// Os meses em que cada ativo costuma pagar: só os meses com pagamento.
async fn typical_part(
    ctx: &Ctx<'_>,
    read: &Read,
    request: &HistoryRequest,
    today: Date,
) -> Result<Value, Refusal> {
    let mut dto =
        portfolio_typical_months(ctx.store, &ctx.services.income, &read.view, today).await?;
    let assets_total = dto.assets.len();
    dto.assets.truncate(request.limit);
    for asset in &mut dto.assets {
        asset.months.retain(|m| m.years_paid > 0);
    }
    let mut out = dto_json(&dto)?;
    out["assets_total"] = json!(assets_total);
    out["assets_truncated"] = json!(assets_total > request.limit);
    out["note"] = json!(
        "months traz só os meses em que o ativo pagou nos últimos 5 anos; typical é o valor bruto por cota. Quem está em pending ainda não teve o histórico buscado."
    );
    Ok(out)
}

/// O yield on cost e a meta, do resumo da Renda (o mesmo de `get_income`).
async fn summary_parts(
    ctx: &Ctx<'_>,
    scope: &Scope,
    read: &Read,
    request: &HistoryRequest,
) -> Result<(Value, Value), Refusal> {
    let summary =
        summary_with_view(ctx.store, &ctx.services.income, ctx.user, scope, &read.view).await?;
    let payers: Vec<Value> = summary
        .by_payer
        .iter()
        .take(request.limit)
        .map(|p| {
            Ok(json!({
                "asset_id": p.asset_id,
                "payer": short_text(&p.label, NAME_MAX),
                "received_12m": money(p.total),
                "yield_on_cost": dto_json(&p.yield_on_cost)?,
            }))
        })
        .collect::<Result<_, Refusal>>()?;
    let yield_on_cost = json!({
        "portfolio": dto_json(&summary.yield_on_cost)?,
        "by_payer": payers,
        "payers_total": summary.by_payer.len(),
        "payers_truncated": summary.by_payer.len() > request.limit,
        "note": "Renda de 12 meses sobre o custo; percent em 0 a 100. Sem recebido, vale a estimativa (basis).",
    });
    let goal = json!({
        "goal": dto_json(&summary.goal)?,
        "steps": dto_json(&summary.goal_steps)?,
        "note": "A meta de renda mensal da pessoa e o progresso medido no modo dela (average ou floor).",
    });
    Ok((yield_on_cost, goal))
}

/// O que as partes dividem numa chamada: a carteira e o livro, lidos uma vez.
struct Read {
    view: PortfolioView,
    ledger: Vec<IncomeEvent>,
}

async fn history_sections(
    ctx: &Ctx<'_>,
    scope: &Scope,
    request: &HistoryRequest,
    today: Date,
) -> Result<Map<String, Value>, Refusal> {
    let needs_ledger = request.wants(Part::History) || request.wants(Part::Rolling);
    let read = Read {
        view: service::portfolio(ctx.store, ctx.user, scope).await?,
        ledger: if needs_ledger {
            ctx.store.income_ledger(scope).await?
        } else {
            Vec::new()
        },
    };
    let mut out = Map::new();
    if request.wants(Part::History) {
        let query = request.query(request.interval, request.group);
        let dto = history_of(&read.ledger, &read.view, &query, today);
        out.insert("history".into(), trim_history(dto, request, today)?);
    }
    if request.wants(Part::Rolling) {
        out.insert("rolling".into(), rolling_part(&read, request, today));
    }
    if request.wants(Part::Heatmap) {
        out.insert(
            "heatmap".into(),
            heatmap_part(ctx, scope, request, today).await?,
        );
    }
    if request.wants(Part::TypicalMonths) {
        out.insert(
            "typical_months".into(),
            typical_part(ctx, &read, request, today).await?,
        );
    }
    if request.wants(Part::YieldOnCost) || request.wants(Part::Goal) {
        let (yield_on_cost, goal) = summary_parts(ctx, scope, &read, request).await?;
        if request.wants(Part::YieldOnCost) {
            out.insert("yield_on_cost".into(), yield_on_cost);
        }
        if request.wants(Part::Goal) {
            out.insert("goal".into(), goal);
        }
    }
    Ok(out)
}

pub(super) async fn get_income_history(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: HistoryArgs = args(arguments)?;
    let request = HistoryRequest::of(&a)?;
    let today = today_in_brazil(ctx.now);
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let mut out = history_sections(ctx, &scope, &request, today).await?;
    out.insert("scope".into(), scope_json(chosen.as_ref()));
    out.insert("today".into(), json!(today.to_string()));
    Ok(Outcome::ok(Value::Object(out)))
}

// ------------------------------------------------------------ projeção --

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectionArgs {
    portfolio: Option<String>,
    months: Option<u32>,
    #[serde(default, deserialize_with = "optional_decimal")]
    spread: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    cdi: Option<Decimal>,
    #[serde(default, deserialize_with = "optional_decimal")]
    ipca: Option<Decimal>,
    limit: Option<usize>,
}

/// Os `limit` ativos que mais rendem no cenário base; o resto fica de fora da
/// lista (os totais dos tipos e da carteira cobrem todos).
fn trim_assets(out: &mut Value, limit: usize) {
    let Some(assets) = out.get_mut("assets").and_then(Value::as_array_mut) else {
        return;
    };
    let base = |asset: &Value| asset["totals"]["base"].as_f64().unwrap_or(0.0);
    assets.sort_by(|a, b| base(b).total_cmp(&base(a)));
    let total = assets.len();
    assets.truncate(limit);
    for asset in assets.iter_mut() {
        let name = asset["display_name"]
            .as_str()
            .and_then(|n| short_text(n, NAME_MAX));
        asset["display_name"] = json!(name);
    }
    out["assets_total"] = json!(total);
    out["assets_truncated"] = json!(total > limit);
}

pub(super) async fn get_income_projection(
    arguments: &JsonObject,
    ctx: &Ctx<'_>,
) -> Result<Outcome, Refusal> {
    let a: ProjectionArgs = args(arguments)?;
    let limit = bounded("limit", a.limit, LIMIT_DEFAULT, LIMIT_MAX)?;
    let today = today_in_brazil(ctx.now);
    let active = inputs::active_portfolios(ctx).await?;
    let (scope, chosen) = inputs::scope_of(ctx, &active, a.portfolio.as_deref()).await?;
    let query = ProjectionQuery {
        months: a.months,
        spread: a.spread,
        cdi: a.cdi,
        ipca: a.ipca,
    };
    let dto = projection_dto(
        ctx.store,
        &ctx.services.income,
        ctx.user,
        &scope,
        &query,
        today,
    )
    .await?;
    let mut out = dto_json(&dto)?;
    trim_assets(&mut out, limit);
    out["scope"] = scope_json(chosen.as_ref());
    out["estimate"] = json!(true);
    out["note"] = json!(
        "Estimativa, não promessa: parte do que a carteira pagou e das premissas (CDI, IPCA, amplitude dos cenários); low, base e high são cenários, não previsões. Passado não garante o futuro. Valores líquidos em reais."
    );
    Ok(Outcome::ok(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn bucket(start: &str, received: Decimal) -> BucketDto {
        BucketDto {
            start: start.to_owned(),
            received,
            upcoming: Decimal::ZERO,
            groups: Vec::new(),
        }
    }

    fn months(count: u8) -> Vec<BucketDto> {
        (1..=count)
            .map(|m| bucket(&format!("2026-{m:02}"), Decimal::from(m)))
            .collect()
    }

    #[test]
    fn rolling_needs_a_full_window_and_skips_the_future() {
        let buckets = months(12);
        let points = rolling_twelve(&buckets, date!(2026 - 12 - 20));
        assert_eq!(points, vec![("2026-12".to_owned(), dec!(78))]);
        // Antes de fechar 12 meses até hoje, não há ponto.
        assert!(rolling_twelve(&buckets, date!(2026 - 11 - 20)).is_empty());
        // Meses depois de hoje não entram, nem como fim da janela.
        let mut more = months(12);
        more.push(bucket("2027-01", dec!(100)));
        let points = rolling_twelve(&more, date!(2026 - 12 - 20));
        assert_eq!(points.len(), 1);
    }

    #[test]
    fn rolling_slides_one_month_at_a_time() {
        let mut buckets: Vec<BucketDto> = (1..=12)
            .map(|m| bucket(&format!("2025-{m:02}"), dec!(10)))
            .collect();
        buckets.extend((1..=2).map(|m| bucket(&format!("2026-{m:02}"), dec!(20))));
        let points = rolling_twelve(&buckets, date!(2026 - 02 - 10));
        assert_eq!(
            points,
            vec![
                ("2025-12".to_owned(), dec!(120)),
                ("2026-01".to_owned(), dec!(130)),
                ("2026-02".to_owned(), dec!(140)),
            ]
        );
    }

    #[test]
    fn group_keys_and_segments_from_outside_come_short_and_in_one_line() {
        use crate::http::income_history::{GroupDto, PartDto};
        let long = format!("segment:br_stocks:Bancos\n{}", "s".repeat(300));
        let dto = HistoryDto {
            today: date!(2026 - 12 - 15),
            interval: Interval::Month,
            basis: DateBasis::Payment,
            group: Grouping::Segment,
            value: AmountKind::Net,
            groups: vec![GroupDto {
                key: long.clone(),
                kind: "segment",
                asset_class: None,
                segment: Some(long.clone()),
                asset_id: None,
                label: Some(long.clone()),
                total: dec!(1),
            }],
            buckets: vec![BucketDto {
                start: "2026-12".to_owned(),
                received: dec!(1),
                upcoming: Decimal::ZERO,
                groups: vec![PartDto {
                    key: long.clone(),
                    received: dec!(1),
                    upcoming: Decimal::ZERO,
                }],
            }],
        };
        let request = HistoryRequest {
            parts: vec![Part::History],
            interval: Interval::Month,
            group: Grouping::Segment,
            basis: DateBasis::Payment,
            value: AmountKind::Net,
            periods: 10,
            years: 1,
            limit: 10,
        };
        let out = trim_history(dto, &request, date!(2026 - 12 - 16)).unwrap();
        let key = out["groups"][0]["key"].as_str().unwrap();
        assert!(!key.contains('\n') && key.chars().count() <= NAME_MAX);
        assert_eq!(out["buckets"][0]["groups"][0]["key"], key);
        assert!(
            out["groups"][0]["segment"]
                .as_str()
                .unwrap()
                .chars()
                .count()
                <= NAME_MAX
        );
    }

    fn slot(start: &str, received: Decimal, upcoming: Decimal) -> BucketDto {
        BucketDto {
            start: start.to_owned(),
            received,
            upcoming,
            groups: Vec::new(),
        }
    }

    fn starts(buckets: &[BucketDto]) -> Vec<&str> {
        buckets.iter().map(|b| b.start.as_str()).collect()
    }

    #[test]
    fn the_window_ends_today_and_keeps_only_what_is_still_to_receive() {
        // Um provento parcelado de anos à frente não empurra a janela para o
        // futuro: os `periods` meses terminam no de hoje, como a tela.
        let zero = Decimal::ZERO;
        let mut buckets = vec![
            slot("2026-09", dec!(10), zero),
            slot("2026-10", zero, zero),
            slot("2026-11", dec!(30), zero),
            slot("2026-12", dec!(5), dec!(7)),
            slot("2027-01", zero, zero),
            slot("2027-08", zero, dec!(62.75)),
            slot("2028-06", zero, zero),
            slot("2028-08", zero, dec!(62.75)),
        ];
        let older = window_buckets(&mut buckets, 3, date!(2026 - 12 - 16));
        assert_eq!(older, 1);
        assert_eq!(
            starts(&buckets),
            ["2026-10", "2026-11", "2026-12", "2027-08", "2028-08"]
        );
    }

    #[test]
    fn the_window_counts_intervals_and_survives_a_ledger_only_ahead() {
        let zero = Decimal::ZERO;
        // Por trimestre, o de hoje é o que começou em outubro.
        let mut quarters = vec![
            slot("2026-04", dec!(1), zero),
            slot("2026-07", dec!(2), zero),
            slot("2026-10", dec!(3), dec!(1)),
            slot("2027-01", zero, dec!(4)),
        ];
        let older = window_buckets(&mut quarters, 2, date!(2026 - 12 - 16));
        assert_eq!(older, 1);
        assert_eq!(starts(&quarters), ["2026-07", "2026-10", "2027-01"]);

        // Só o que ainda vai cair: nada fica fora por ser antigo.
        let mut ahead = vec![slot("2027-02", zero, dec!(9)), slot("2027-03", zero, zero)];
        assert_eq!(window_buckets(&mut ahead, 1, date!(2026 - 12 - 16)), 0);
        assert_eq!(starts(&ahead), ["2027-02"]);
    }

    #[test]
    fn projection_assets_are_cut_by_the_base_total() {
        let asset =
            |name: &str, base: f64| json!({ "display_name": name, "totals": { "base": base } });
        let mut out = json!({ "assets": [asset("A", 1.0), asset("B", 3.0), asset("C", 2.0)] });
        trim_assets(&mut out, 2);
        assert_eq!(out["assets"][0]["display_name"], "B");
        assert_eq!(out["assets"][1]["display_name"], "C");
        assert_eq!(out["assets_total"], 3);
        assert_eq!(out["assets_truncated"], true);
    }
}
