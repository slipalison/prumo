import { http, HttpResponse, type HttpHandler } from "msw";
import type {
  AssetClass,
  ChecklistKind,
  Checklists,
  Contribution,
  ContributionRequest,
  CreateAssetRequest,
  GoalTargets,
  GoalsRequest,
  QuestionnaireKind,
  QuestionnairePreview,
  QuestionnaireSide,
  SymbolSuggestion,
  UpdateAssetRequest,
} from "../api/types";
import { ASSET_CLASSES } from "../api/types";
import { unitOf } from "../lib/assetClasses";
import type { AdoptRequest, AdoptResult } from "../api/autoAnswersTypes";
import { sampleAutoRules } from "./autoAnswersFixtures";
import type { AllocationSettings } from "../api/allocationTypes";
import type { CreateTransactionRequest, Transaction, UpdateTransactionRequest } from "../api/ledgerTypes";
import type { AssetPortfolioPart, Portfolio } from "../api/types";
import { ALL_PORTFOLIOS } from "../api/scope";
import type { TransferRequest } from "../api/transfersTypes";
import { FIRST_PORTFOLIO_ID, getScopeState, portfolioOf, scopeHandlers } from "./scope";
import { agendaHandlers } from "./agendaHandlers";
import { allocationHistoryHandlers } from "./allocationHistoryHandlers";
import { moversHandlers } from "./moversHandlers";
import { newsHandlers } from "./newsHandlers";
import { analysisHandlers, ceilingFor, recordCeiling } from "./analysisHandlers";
import { compareHandlers } from "./compareHandlers";
import { fundamentalsHandlers } from "./fundamentalsHandlers";
import { fundPropertiesHandlers } from "./fundPropertiesHandlers";
import { fundamentalsHistoryHandlers } from "./fundamentalsHistoryHandlers";
import { usFundamentalsHandlers } from "./usFundamentalsHandlers";
import { iconsHandlers } from "./iconsHandlers";
import { assetPageHandlers } from "./assetPageHandlers";
import { serverPlan } from "./basketWire";
import { basketHandlers } from "./basketHandlers";
import { marketHandlers, marketSymbolState } from "./marketHandlers";
import { movementHandlers } from "./movementHandlers";
import { answersHandlers } from "./answersHandlers";
import { copyStudyToPortfolio, setPortfolioSource } from "./answersFake";
import { assistantsHandlers } from "./assistantsHandlers";
import { sealHandlers } from "./sealHandlers";
import { studyListHandlers } from "./studyListHandlers";
import { defaultIncomeAutoHandlers } from "./incomeAutoHandlers";
import { incomeHandlers } from "./incomeHandlers";
import { incomeHistoryHandlers } from "./incomeHistoryHandlers";
import { defaultTypicalHandlers } from "./typicalMonthsHandlers";
import { defaultObjectivesResponse, objectivesHandlers } from "./objectivesHandlers";
import { strategyHandlers } from "./strategyHandlers";
import { defaultAlertsHandlers } from "./alertsHandlers";
import { benchmarkHandlers } from "./benchmarkHandlers";
import { contributionStrategyOf, incomeObjective, pathPlans, planAssetOf, planWithStrategy, type PathsBody, type PlanAsset } from "./strategyPlan";
import type { StrategyChoice } from "../api/strategyTypes";
import { panelHandlers } from "./panelHandlers";
import { orderedByRoute } from "./sortQuery";
import { resultsHandlers } from "./resultsHandlers";
import { riskHandlers } from "./riskHandlers";
import { performanceHandlers } from "./performanceHandlers";
import { contributionsHandlers } from "./contributionsHandlers";
import type { ContributionSources, LedgerSource } from "./contributionsFake";
import { projectionHandlers } from "./projectionHandlers";
import { taxAbroadHandlers } from "./taxAbroadHandlers";
import { taxHandlers } from "./taxHandlers";
import {
  defaultAssets,
  defaultChecklists,
  defaultGoals,
  defaultTransactions,
  samplePlan,
  scoreOf,
  sourceOf,
  toAsset,
  toPortfolio,
  TREASURY_AT,
  type StoredAsset,
} from "./fixtures";
import { questionsIn, resolveQuestionnaire, withChoice } from "./questionnaireFixtures";
import { answeredCount, scoreWeight } from "../lib/score";

/** Banco em memória que segue docs/api.md; cada teste começa do zero. */
export type FakeDb = {
  assets: StoredAsset[];
  /** `GET/PUT /settings/allocation`. */
  maxAssetPercent: number | null;
  goals: GoalTargets;
  checklists: Checklists;
  contributions: Contribution[];
  transactions: Transaction[];
  requests: Array<{ method: string; path: string; body: unknown }>;
  nextId: number;
};

function createDb(): FakeDb {
  return {
    assets: defaultAssets(),
    maxAssetPercent: null,
    goals: defaultGoals(),
    checklists: defaultChecklists(),
    contributions: [],
    transactions: defaultTransactions(),
    requests: [],
    nextId: 1,
  };
}

/**
 * Um banco por carteira (docs/api.md § Carteiras). A carteira 1 começa com a
 * carteira fictícia dos fixtures; outra carteira começa vazia (`seedDb` a
 * enche). As perguntas dos checklists são da pessoa: moram na carteira 1 e
 * valem para todas.
 */
const dbs = new Map<string, FakeDb>([[FIRST_PORTFOLIO_ID, createDb()]]);

export function emptyGoals(): GoalTargets {
  return Object.fromEntries(ASSET_CLASSES.map((c) => [c, 0])) as GoalTargets;
}

/** Carteira nova do banco falso: sem ativo, sem lançamento, sem meta. */
function emptyDb(): FakeDb {
  return { ...createDb(), assets: [], transactions: [], goals: emptyGoals() };
}

/** O banco de uma carteira (sem argumento, a carteira 1). */
export function getDb(portfolioId: string = FIRST_PORTFOLIO_ID): FakeDb {
  let found = dbs.get(portfolioId);
  if (!found) {
    found = emptyDb();
    dbs.set(portfolioId, found);
  }
  return found;
}

/** Começa do zero: só a carteira 1, com o que o teste pedir por cima. */
export function resetDb(overrides: Partial<FakeDb> = {}): FakeDb {
  dbs.clear();
  const first = { ...createDb(), ...overrides };
  dbs.set(FIRST_PORTFOLIO_ID, first);
  return first;
}

/** Enche outra carteira (vazia por padrão) com o que o teste pedir. */
export function seedDb(portfolioId: string, overrides: Partial<FakeDb> = {}): FakeDb {
  const seeded = { ...emptyDb(), ...overrides };
  dbs.set(portfolioId, seeded);
  return seeded;
}

/** O banco da carteira do pedido; em "Todas" (só leitura, ver `allPortfolio`), o da carteira 1. */
/** Os ativos do banco falso como o plano direcionado os usa (o da demonstração também). */
export function planAssetsOf(db: FakeDb): PlanAsset[] {
  return db.assets.map((a) => planAssetOf(toAsset(a, checklists(), 0)));
}

function dbOf(request: Request): FakeDb {
  const pid = portfolioOf(request);
  return getDb(pid === ALL_PORTFOLIOS ? FIRST_PORTFOLIO_ID : pid);
}

/** Todos os checklists, como no servidor. */
const CHECKLIST_KINDS: readonly ChecklistKind[] = [
  "stocks",
  "real_estate",
  "etf_core",
  "etf_broad",
  "etf_sector",
  "etf_fixed_income",
  "etf_crypto",
  "etf_foreign",
  "etf_feeder",
];

/** As perguntas dos checklists, da pessoa. */
const checklists = () => getDb().checklists;

/** Ids únicos entre carteiras: o contador mora na carteira 1. */
const nextId = () => getDb().nextId++;

/** A carteira como o servidor a monta, com quem ela é. */
export function portfolioView(pid: string): Portfolio {
  const db = getDb(pid);
  const summary = getScopeState().portfolios.find((p) => p.id === pid);
  const view = toPortfolio(db.assets, db.goals, checklists());
  return {
    ...view,
    scope: { id: pid, name: summary?.name ?? "Minha carteira" },
    assets: view.assets.map((a) => ({ ...a, portfolios: [partOf(pid, a)] })),
  };
}

/** A parte de uma carteira na posição, como o servidor manda em cada ativo. */
function partOf(pid: string, asset: Portfolio["assets"][number]): AssetPortfolioPart {
  return {
    portfolio_id: pid,
    asset_id: asset.id,
    quantity: asset.quantity,
    current_value: asset.current_value,
    cost_basis: asset.cost_basis,
    average_price: asset.average_price,
  };
}

/** As carteiras de "Todas": as não arquivadas, na ordem da pessoa. */
function activePortfolios() {
  return getScopeState()
    .portfolios.filter((p) => !p.archived)
    .sort((a, b) => a.position - b.position);
}

const positionKey = (a: Pick<StoredAsset, "asset_class" | "symbol" | "id">) => `${a.asset_class}:${a.symbol ?? a.id}`;

/**
 * "Todas": as posições do mesmo símbolo juntadas, com a parte de cada
 * carteira; sem meta (cada carteira tem as suas), só a distribuição real.
 */
export function allPortfolio(): Portfolio {
  const merged: StoredAsset[] = [];
  const holdings = new Map<string, AssetPortfolioPart[]>();
  for (const portfolio of activePortfolios()) {
    const { assets } = getDb(portfolio.id);
    const view = toPortfolio(assets, emptyGoals(), checklists());
    for (const stored of assets) {
      const key = positionKey(stored);
      const asset = view.assets.find((a) => a.id === stored.id);
      if (!asset) continue;
      const same = merged.find((m) => positionKey(m) === key);
      if (same) {
        same.quantity += stored.quantity;
        same.cost_basis = same.cost_basis == null || stored.cost_basis == null ? null : same.cost_basis + stored.cost_basis;
      } else merged.push({ ...stored, answers: { ...stored.answers } });
      holdings.set(key, [...(holdings.get(key) ?? []), partOf(portfolio.id, asset)]);
    }
  }
  // Com uma carteira só, "Todas" é a carteira 1, metas inclusive.
  const active = activePortfolios();
  const goals = active.length < 2 && active[0] ? getDb(active[0].id).goals : emptyGoals();
  const view = toPortfolio(merged, goals, checklists());
  return {
    ...view,
    scope: ALL_PORTFOLIOS,
    assets: view.assets.map((a) => ({ ...a, portfolios: holdings.get(positionKey(a)) ?? [] })),
  };
}

/** O livro de uma carteira para Carteira › Aportes. */
function ledgerOf(pid: string): LedgerSource {
  const db = getDb(pid);
  return { portfolioId: pid, transactions: db.transactions, assets: db.assets, registrations: db.contributions };
}

/** Carteira › Aportes: a carteira do pedido, ou as ativas em "Todas". */
function contributionSources(request: Request): ContributionSources {
  const pid = portfolioOf(request);
  const all = pid === ALL_PORTFOLIOS;
  const everyone = activePortfolios().map((p) => ledgerOf(p.id));
  const own = everyone.find((l) => l.portfolioId === pid) ?? ledgerOf(pid);
  return {
    all,
    ledgers: all ? everyone : [own],
    everyone,
    names: new Map(getScopeState().portfolios.map((p) => [p.id, p.name])),
  };
}

/** Lançamentos e aportes de "Todas": os de cada carteira, com o id dela. */
function fromAll<T extends object>(pick: (db: FakeDb) => T[]): Array<T & { portfolio_id: string }> {
  return activePortfolios().flatMap((p) => pick(getDb(p.id)).map((item) => ({ ...item, portfolio_id: p.id })));
}

const SYMBOLS: SymbolSuggestion[] = [
  { symbol: "KNRI11", display_name: "Kinea Renda Imobiliária", exchange: "SAO", suggested_class: "br_reits", listed_on_b3: true, treasury: false },
  { symbol: "KNCR11", display_name: "Kinea Rendimentos Imobiliários", exchange: "SAO", suggested_class: "br_reits", listed_on_b3: true, treasury: false },
  { symbol: "ITSA4", display_name: "Itaúsa", exchange: "SAO", suggested_class: "br_stocks", listed_on_b3: true, treasury: false },
  { symbol: "VOO", display_name: "Vanguard S&P 500 ETF", exchange: "PCX", suggested_class: "intl_stocks", listed_on_b3: false, treasury: false },
  { symbol: "ETH", display_name: "Ethereum", exchange: "CCC", suggested_class: "crypto", listed_on_b3: false, treasury: false },
  { symbol: "QBTC11", display_name: "QR CME CF Bitcoin Reference Rate", exchange: "SAO", suggested_class: "crypto", listed_on_b3: true, treasury: false },
];

/** Os títulos do Tesouro que a busca devolve (nome e preço de resgate de 19/11/2026). */
const BONDS = [
  { symbol: "TD-SELIC-20290301", display_name: "Tesouro Selic 2029", price: 20305.65 },
  { symbol: "TD-IPCA-20350515", display_name: "Tesouro IPCA+ 2035", price: 2500.95 },
];

const BOND_SUGGESTIONS: SymbolSuggestion[] = BONDS.map((b) => ({
  symbol: b.symbol,
  display_name: b.display_name,
  exchange: "Tesouro Direto",
  suggested_class: "fixed_income",
  listed_on_b3: false,
  treasury: true,
}));

const problem = (status: number, code: string, title: string, detail?: string) =>
  HttpResponse.json(
    { type: `urn:prumo:error:${code}`, title, status, code, ...(detail ? { detail } : {}) },
    { status, headers: { "Content-Type": "application/problem+json" } },
  );

/**
 * A troca de questionário do PATCH, como o servidor: `null` volta ao do
 * Prumo; fora das opções da classe, 422 (a resposta de recusa).
 */
function chooseQuestionnaire(stored: StoredAsset, choice: QuestionnaireKind | null | undefined): Response | null {
  if (choice === undefined) return null;
  if (choice === null) {
    delete stored.questionnaire_choice;
    return null;
  }
  if (!resolveQuestionnaire(stored, checklists()).options.includes(choice)) {
    return problem(422, "validation", "Questionario desconhecido para essa classe.");
  }
  stored.questionnaire_choice = choice;
  return null;
}

/** O ativo como o servidor o devolve: com a carteira inteira em volta (% da classe, ideal). */
const assetView = (db: FakeDb, stored: StoredAsset) =>
  toPortfolio(db.assets, db.goals, checklists()).assets.find((a) => a.id === stored.id);

async function record(request: Request) {
  const url = new URL(request.url);
  let body: unknown = undefined;
  if (request.method !== "GET" && request.method !== "DELETE") {
    try {
      body = await request.clone().json();
    } catch {
      body = undefined;
    }
  }
  dbOf(request).requests.push({ method: request.method, path: url.pathname + url.search, body });
}

const isValueClass = (c: AssetClass) => c === "fixed_income" || c === "intl_fixed_income";

/** Ordem crescente da data do negócio (`AAAA-MM-DD` compara como texto). */
function byTradeDate(a: Transaction, b: Transaction): number {
  if (a.trade_date === b.trade_date) return 0;
  return a.trade_date < b.trade_date ? -1 : 1;
}

type Position = { quantity: number; cost: number | null; realized: number | null };

/** Abertura, compra e bonificação somam cotas e custo; abertura sem preço deixa o custo desconhecido. */
function addShares(position: Position, t: Transaction, gross: number, fx: number): Position {
  const quantity = position.quantity + t.quantity;
  if (position.cost === null || (t.kind === "opening" && t.unit_price === null)) return { ...position, quantity, cost: null };
  return { ...position, quantity, cost: position.cost + gross + t.fees * fx };
}

/** O custo que fica depois de tirar `removed`: zero sem cotas, desconhecido se já era. */
function remainingCost(left: number, cost: number | null, removed: number | null): number | null {
  if (left === 0) return 0;
  return cost === null || removed === null ? null : cost - removed;
}

/** Venda e resgate saem pelo custo médio; `null` se passam da posição. */
function removeShares(position: Position, t: Transaction, gross: number, fx: number): Position | null {
  const { quantity, cost, realized } = position;
  if (t.quantity > quantity) return null;
  const removed: number | null = cost === null ? null : (cost * t.quantity) / quantity;
  const left = quantity - t.quantity;
  return {
    quantity: left,
    cost: remainingCost(left, cost, removed),
    realized: realized === null || removed === null ? null : realized + gross - t.fees * fx - removed,
  };
}

/** Um lançamento aplicado à posição; `null` se a posição ficaria negativa. */
function applyTransaction(position: Position, t: Transaction): Position | null {
  const { quantity, cost } = position;
  const fx = t.fx_rate ?? 1;
  const gross = t.quantity * (t.unit_price ?? 0) * fx;
  switch (t.kind) {
    case "opening":
    case "buy":
    case "bonus":
    case "transfer_in":
      return addShares(position, t, gross, fx);
    case "transfer_out": {
      // Sai pelo custo médio, sem lucro realizado: não é venda.
      if (t.quantity > quantity) return null;
      const left = quantity - t.quantity;
      const removed = cost === null ? null : (cost * t.quantity) / quantity;
      return { ...position, quantity: left, cost: remainingCost(left, cost, removed) };
    }
    case "split":
      return { ...position, quantity: quantity + t.quantity };
    case "reverse_split":
      return t.quantity >= quantity ? null : { ...position, quantity: quantity - t.quantity };
    case "sell":
    case "redemption":
      return removeShares(position, t, gross, fx);
    case "amortization":
      if (t.quantity > quantity) return null;
      return { ...position, cost: cost === null ? null : Math.max(0, cost - gross) };
    case "adjustment": {
      if (quantity + t.quantity < 0) return null;
      const next = quantity + t.quantity;
      return { ...position, quantity: next, cost: next === 0 ? 0 : cost };
    }
  }
}

/**
 * O livro de um ativo, refeito como o servidor faz (docs/api.md § Lançamentos):
 * custo médio, venda pelo custo médio, eventos que preservam o custo. Devolve
 * `null` se alguma data ficaria com posição negativa.
 */
function replay(list: Transaction[]): Position | null {
  let position: Position = { quantity: 0, cost: 0, realized: 0 };
  for (const t of [...list].sort(byTradeDate)) {
    const next = applyTransaction(position, t);
    if (next === null) return null;
    position = next;
  }
  return position;
}

/** Grava o livro do ativo se ele fecha; senão, nada muda e responde 422. */
function commitLedger(db: FakeDb, assetId: string, next: Transaction[]) {
  const stored = db.assets.find((a) => a.id === assetId);
  const position = replay(next.filter((t) => t.asset_id === assetId));
  if (!stored || !position) {
    return problem(422, "exceeds_position", "O lancamento passa da posicao", "A venda passa da posicao naquela data.");
  }
  db.transactions = next;
  stored.quantity = position.quantity;
  stored.cost_basis = position.cost;
  stored.realized_gain = position.realized;
  return null;
}
const isNativeB3 = (c: AssetClass) => c === "br_stocks" || c === "br_reits";

/** A cotação do ativo novo: a do título do Tesouro; renda fixa por valor vale 1; o resto, 100. */
function initialQuote(bond: { price: number } | undefined, valueBased: boolean): number {
  if (bond) return bond.price;
  return valueBased ? 1 : 100;
}

/** Marca e desmarca as respostas do checklist (`null` desmarca). */
function applyAnswers(stored: StoredAsset, answers: Record<string, boolean | null>): void {
  for (const [id, answer] of Object.entries(answers)) {
    if (answer === null) delete stored.answers[id];
    else stored.answers[id] = answer;
  }
}

/** As duas pernas de uma transferência, cada uma com o banco da carteira dela. */
function transferLegs(transferId: string): Array<{ db: FakeDb; leg: Transaction }> {
  return getScopeState().portfolios.flatMap((p) => {
    const db = getDb(p.id);
    return db.transactions.filter((t) => t.transfer_id === transferId).map((leg) => ({ db, leg }));
  });
}

/** Mexe na posição do ativo da perna: a saída tira, a entrada soma (pelo custo da perna). */
function moveLeg(db: FakeDb, leg: Transaction, sign: 1 | -1): void {
  const asset = db.assets.find((a) => a.id === leg.asset_id);
  if (!asset) return;
  const delta = (leg.kind === "transfer_out" ? -leg.quantity : leg.quantity) * sign;
  asset.quantity += delta;
  if (asset.cost_basis != null && leg.unit_price !== null) asset.cost_basis += delta * leg.unit_price;
}

/** Numa perna, só data e quantidade mudam, e nas duas (docs/api.md § Lançamentos). */
function editTransfer(current: Transaction, body: UpdateTransactionRequest) {
  if (Object.keys(body).some((key) => key !== "trade_date" && key !== "quantity")) {
    return problem(422, "validation_failed", "Dado invalido", "Numa transferencia so a data e a quantidade mudam.");
  }
  const legs = transferLegs(current.transfer_id ?? "");
  for (const { db, leg } of legs) moveLeg(db, leg, -1);
  for (const { db, leg } of legs) {
    Object.assign(leg, body);
    moveLeg(db, leg, 1);
  }
  return HttpResponse.json(legs.find(({ leg }) => leg.id === current.id)?.leg);
}

/** Apagar uma perna apaga as duas. */
function removeTransfer(transferId: string) {
  for (const { db, leg } of transferLegs(transferId)) {
    moveLeg(db, leg, -1);
    db.transactions = db.transactions.filter((t) => t.id !== leg.id);
  }
  return new HttpResponse(null, { status: 204 });
}

const handlers = [
  http.all("/api/v1/*", async ({ request }) => {
    await record(request);
    return undefined;
  }),
  http.get("/api/v1/info", () => HttpResponse.json({ version: "0.1.0", commit: "abc1234" })),
  http.get("/api/v1/me", () => HttpResponse.json({ email: "pessoa@exemplo.com" })),
  http.get("/api/v1/portfolio", ({ request }) => {
    const pid = portfolioOf(request);
    return HttpResponse.json(pid === ALL_PORTFOLIOS ? allPortfolio() : portfolioView(pid));
  }),

  http.put("/api/v1/goals", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as GoalsRequest;
    const targets = Object.fromEntries(ASSET_CLASSES.map((c) => [c, body.targets[c] ?? 0])) as GoalTargets;
    const sum = Object.values(targets).reduce((acc, v) => acc + v, 0);
    if (Math.abs(sum - 100) > 0.001) {
      return problem(422, "targets_must_sum_100", "As metas precisam somar 100%", `A soma enviada foi ${sum}%.`);
    }
    db.goals = targets;
    return HttpResponse.json({ targets });
  }),

  http.post("/api/v1/assets", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as CreateAssetRequest;
    const symbol = body.symbol?.toUpperCase() ?? null;
    if (symbol && db.assets.some((a) => a.asset_class === body.asset_class && a.symbol === symbol)) {
      return problem(409, "asset_already_exists", "Ativo já existe");
    }
    const listed = isNativeB3(body.asset_class) || body.listed_on_b3 === true;
    const bond = body.treasury === true ? BONDS.find((b) => b.symbol === symbol) : undefined;
    const valueBased = isValueClass(body.asset_class) && !listed && body.treasury !== true;
    const stored: StoredAsset = {
      id: `new-${nextId()}`,
      asset_class: body.asset_class,
      symbol: valueBased ? null : symbol,
      display_name: bond?.display_name ?? body.display_name ?? symbol ?? "Ativo",
      quantity: valueBased ? (body.amount ?? 0) : (body.quantity ?? 0),
      quote_price: initialQuote(bond, valueBased),
      manual_price: valueBased ? 1 : (body.manual_price ?? null),
      currency: "BRL",
      score_override: body.score_override ?? null,
      answers: {},
      listed_on_b3: listed,
      ...(body.treasury === true ? { treasury: true, quote_at: TREASURY_AT } : {}),
      ceiling: null,
    };
    stored.ceiling = ceilingFor(stored.id, body.ceiling);
    db.assets.push(stored);
    // As respostas de estudo do símbolo vão junto quando a pessoa deixa o interruptor ligado.
    const market = isNativeB3(body.asset_class) ? "b3" : "us";
    const copied = body.bring_study_answers === true && symbol ? copyStudyToPortfolio(market, symbol, stored.id) : 0;
    return HttpResponse.json({ ...assetView(db, stored), answers_copied: copied }, { status: 201 });
  }),

  http.patch("/api/v1/assets/:id", async ({ request, params }) => {
    const db = dbOf(request);
    const stored = db.assets.find((a) => a.id === params.id);
    if (!stored) return problem(404, "not_found", "Não encontrado");
    const body = (await request.json()) as UpdateAssetRequest;
    if (body.quantity !== undefined) stored.quantity = body.quantity;
    if (body.amount !== undefined) stored.quantity = body.amount;
    if (body.display_name !== undefined) stored.display_name = body.display_name;
    if (body.manual_price !== undefined) stored.manual_price = body.manual_price;
    if (body.score_override !== undefined) stored.score_override = body.score_override;
    if (body.ceiling !== undefined) {
      stored.ceiling = ceilingFor(stored.id, body.ceiling);
      recordCeiling(stored.id, body.ceiling);
    }
    if (body.tax_instrument === null) delete stored.tax_instrument;
    else if (body.tax_instrument !== undefined) stored.tax_instrument = body.tax_instrument;
    if (body.listed_on_b3 !== undefined) {
      stored.listed_on_b3 = body.listed_on_b3;
      // Na B3 o ativo tem cotação; fora dela, um ticker da B3 fica sem preço.
      stored.quote_price = body.listed_on_b3 ? 52 : null;
    }
    const refused = chooseQuestionnaire(stored, body.questionnaire);
    if (refused) return refused;
    if (body.answers) applyAnswers(stored, body.answers);
    return HttpResponse.json(assetView(db, stored));
  }),

  // "Ver como fica": a nota e o peso hoje e no questionário escolhido, sem gravar.
  http.get("/api/v1/assets/:id/questionnaire-preview", ({ request, params }) => {
    const db = dbOf(request);
    const stored = db.assets.find((a) => a.id === params.id);
    if (!stored) return problem(404, "not_found", "Não encontrado");
    const kind = new URL(request.url).searchParams.get("kind") as QuestionnaireKind | null;
    if (!kind || !resolveQuestionnaire(stored, checklists()).options.includes(kind)) {
      return problem(422, "validation", "Questionario desconhecido para essa classe.");
    }
    const others = db.assets.filter((a) => a.id !== stored.id && a.asset_class === stored.asset_class);
    const othersWeight = others.reduce(
      (acc, a) => acc + scoreWeight({ score: scoreOf(a, checklists()), score_source: sourceOf(a, checklists()) }),
      0,
    );
    const side = (asset: typeof stored): QuestionnaireSide => {
      const q = resolveQuestionnaire(asset, checklists());
      const questions = questionsIn(q, checklists());
      const score = scoreOf(asset, checklists());
      const score_source = sourceOf(asset, checklists());
      const weight = scoreWeight({ score, score_source });
      return {
        kind: q.kind,
        checklists: q.checklists,
        score,
        score_source,
        weight,
        class_share: weight + othersWeight > 0 ? Math.round((weight / (weight + othersWeight)) * 10000) / 10000 : null,
        questions: questions.length,
        answered: answeredCount(asset.answers, questions, asset.auto_answers),
      };
    };
    return HttpResponse.json({
      asset_id: stored.id,
      from: side(stored),
      to: side(withChoice(stored, kind)),
      manual: stored.score_override !== null,
    } satisfies QuestionnairePreview);
  }),

  http.delete("/api/v1/assets/:id", ({ request, params }) => {
    const db = dbOf(request);
    const before = db.assets.length;
    db.assets = db.assets.filter((a) => a.id !== params.id);
    if (db.assets.length === before) return problem(404, "not_found", "Não encontrado");
    return new HttpResponse(null, { status: 204 });
  }),

  http.post("/api/v1/checklists/:kind/questions", async ({ request, params }) => {
    const kind = params.kind as ChecklistKind;
    const { prompt } = (await request.json()) as { prompt: string };
    const list = (checklists()[kind] ??= []);
    const question = { id: `q-${nextId()}`, position: list.length + 1, prompt, auto_rule: null };
    list.push(question);
    return HttpResponse.json(question, { status: 201 });
  }),

  http.patch("/api/v1/checklist-questions/:id", async ({ request, params }) => {
    const body = (await request.json()) as { prompt?: string; auto_rule?: string | null };
    for (const kind of CHECKLIST_KINDS) {
      const question = checklists()[kind]?.find((q) => q.id === params.id);
      if (question) {
        if (body.prompt !== undefined) question.prompt = body.prompt;
        if (body.auto_rule !== undefined) question.auto_rule = body.auto_rule;
        return HttpResponse.json(question);
      }
    }
    return problem(404, "not_found", "Não encontrado");
  }),

  http.delete("/api/v1/checklist-questions/:id", ({ params }) => {
    for (const kind of CHECKLIST_KINDS) {
      checklists()[kind] = (checklists()[kind] ?? []).filter((q) => q.id !== params.id);
    }
    return new HttpResponse(null, { status: 204 });
  }),

  http.post("/api/v1/checklists/:kind/reset", ({ params }) => {
    const kind = params.kind as ChecklistKind;
    const fresh = defaultChecklists()[kind] ?? [];
    checklists()[kind] = fresh;
    return HttpResponse.json(fresh);
  }),

  http.get("/api/v1/auto-rules", () => HttpResponse.json(sampleAutoRules)),

  // "Usar o dado" em lote, como o servidor: as respostas da pessoa nas
  // perguntas que o dado responde (Sim ou Não) saem; a prévia não grava.
  http.post("/api/v1/auto-answers/adopt", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as AdoptRequest;
    if (body.asset_ids?.some((id) => !db.assets.some((a) => a.id === id))) {
      return problem(404, "not_found", "Não encontrado");
    }
    const assets: AdoptResult["assets"] = [];
    for (const stored of db.assets) {
      if (body.asset_ids && !body.asset_ids.includes(stored.id)) continue;
      const questions = questionsIn(resolveQuestionnaire(stored, checklists()), checklists());
      if (questions.length === 0) continue;
      const handovers = questions.flatMap((q) => {
        const to = q.auto_rule === null ? undefined : stored.auto_answers?.[q.id]?.answer;
        const from = stored.answers[q.id];
        return typeof to === "boolean" && typeof from === "boolean" ? [{ question_id: q.id, prompt: q.prompt, from, to }] : [];
      });
      if (handovers.length === 0) continue;
      const before = toAsset(stored, checklists(), 0);
      const remaining = { ...stored.answers };
      for (const h of handovers) delete remaining[h.question_id];
      const after = toAsset({ ...stored, answers: remaining }, checklists(), 0);
      if (body.apply) stored.answers = remaining;
      assets.push({
        asset_id: stored.id,
        label: stored.symbol ?? stored.display_name,
        score_before: before.score,
        score_source_before: before.score_source,
        score_after: after.score,
        score_source_after: after.score_source,
        changed: handovers.filter((h) => h.from !== h.to).length,
        handovers,
      });
    }
    return HttpResponse.json({
      applied: body.apply,
      handed_over: assets.reduce((acc, a) => acc + a.handovers.length, 0),
      changed: assets.reduce((acc, a) => acc + a.changed, 0),
      scores_changed: assets.filter((a) => a.score_before !== a.score_after || a.score_source_before !== a.score_source_after).length,
      assets,
    } satisfies AdoptResult);
  }),

  // Com `strategy`, o caminho pedido, a distância da meta e o efeito nos
  // objetivos (strategyPlan.ts); sem, o plano de sempre com a distância.
  http.post("/api/v1/plans", async ({ request }) => {
    const { amount, strategy } = (await request.json()) as { amount: number; strategy?: StrategyChoice };
    const plan = planWithStrategy(samplePlan(amount), strategy, planAssetsOf(dbOf(request)), strategy ? defaultObjectivesResponse.objectives : []);
    return HttpResponse.json(serverPlan(strategy ? plan : { ...plan, strategy: undefined, objective_effects: undefined }));
  }),

  // O mesmo valor em cada caminho (o painel do fim do plano no Aportar).
  http.post("/api/v1/plans/paths", async ({ request }) => {
    const { amount, mix, basket, objective_id } = (await request.json()) as PathsBody;
    const income = incomeObjective(objective_id, defaultObjectivesResponse.objectives);
    return HttpResponse.json(pathPlans(samplePlan(amount), mix ?? null, planAssetsOf(dbOf(request)), basket ?? null, income));
  }),

  http.post("/api/v1/contributions", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as ContributionRequest;
    // A carteira de antes das compras, para a distância e o objetivo.
    const invested = body.items.reduce((sum, i) => sum + i.quantity * i.unit_price, 0);
    const before = body.strategy
      ? planWithStrategy(samplePlan(invested), body.strategy, planAssetsOf(db), defaultObjectivesResponse.objectives)
      : null;
    const items = body.items.map((item) => {
      const stored = db.assets.find((a) => a.id === item.asset_id);
      if (stored) stored.quantity += item.quantity;
      return {
        asset_id: item.asset_id,
        symbol: stored?.symbol ?? null,
        display_name: stored?.display_name ?? "",
        quantity: item.quantity,
        unit_price: item.unit_price,
        value: Math.round(item.quantity * item.unit_price * 100) / 100,
      };
    });
    const contribution: Contribution = {
      id: `c-${nextId()}`,
      created_at: "2026-11-25T12:00:00Z",
      amount: body.amount,
      cash_used: body.cash_used ?? 0,
      invested: items.reduce((acc, i) => acc + i.value, 0),
      items,
      ...(before
        ? contributionStrategyOf(
            body.strategy,
            before,
            items.map((i) => ({ asset_class: db.assets.find((a) => a.id === i.asset_id)?.asset_class ?? "fixed_income", value: i.value })),
          )
        : {}),
    };
    db.contributions.unshift(contribution);
    // Como o servidor: cada compra entra no livro do ativo, do Aportar e com o registro (renda fixa por valor: o valor a preço 1).
    for (const item of items) {
      const stored = db.assets.find((a) => a.id === item.asset_id);
      if (!stored) continue;
      const byValue = unitOf(stored.asset_class, stored.listed_on_b3 ?? false, stored.treasury ?? false) === "value";
      db.transactions.push({
        id: `t-${contribution.id}-${item.asset_id}`,
        asset_id: stored.id,
        symbol: stored.symbol,
        display_name: stored.display_name,
        asset_class: stored.asset_class,
        kind: "buy",
        trade_date: contribution.created_at.slice(0, 10),
        quantity: byValue ? item.value : item.quantity,
        unit_price: byValue ? 1 : item.unit_price,
        fees: 0,
        currency: "BRL",
        fx_rate: null,
        source: "plan",
        external_ref: null,
        contribution_id: contribution.id,
        created_at: contribution.created_at,
      });
    }
    return HttpResponse.json(contribution, { status: 201 });
  }),

  // Como o servidor (spec de ordenação, R2): do mais recente para o mais antigo; com `sort`, ordenado sobre todos antes do teto de 200.
  http.get("/api/v1/contributions", ({ request }) => {
    const all = portfolioOf(request) === ALL_PORTFOLIOS;
    const list: Contribution[] = (all ? fromAll((db) => db.contributions) : dbOf(request).contributions).toSorted((a, b) =>
      b.created_at.localeCompare(a.created_at),
    );
    const names = new Map(getScopeState().portfolios.map((p) => [p.id, p.name]));
    const ordered = orderedByRoute(new URL(request.url), list, {
      created_at: { first: "desc", value: (c) => c.created_at },
      invested: { first: "desc", value: (c) => c.invested },
      portfolio: { first: "asc", value: (c) => names.get(c.portfolio_id ?? portfolioOf(request)) ?? null },
    });
    return ordered instanceof Response ? ordered : HttpResponse.json(ordered.slice(0, 200));
  }),

  // As cotas do livro na data com: na carteira falsa, as de hoje (o fake não guarda datas).
  http.get("/api/v1/income/entitlement", ({ request }) => {
    const db = dbOf(request);
    const asset = new URL(request.url).searchParams.get("asset");
    const stored = db.assets.find((a) => a.id === asset);
    if (!stored) return HttpResponse.json({ code: "not_found", status: 404 }, { status: 404 });
    return HttpResponse.json({ quantity: stored.quantity, record_date: "2026-11-24" });
  }),

  http.get("/api/v1/transactions", ({ request }) => {
    const assetId = new URL(request.url).searchParams.get("asset_id");
    const all = portfolioOf(request) === ALL_PORTFOLIOS;
    const list = (all ? fromAll((db) => db.transactions) : dbOf(request).transactions)
      .filter((t) => !assetId || t.asset_id === assetId)
      .sort((a, b) => byTradeDate(b, a));
    return HttpResponse.json(list);
  }),

  http.post("/api/v1/transactions", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as CreateTransactionRequest;
    const asset = db.assets.find((a) => a.id === body.asset_id);
    if (!asset) return problem(404, "not_found", "Não encontrado");
    const transaction: Transaction = {
      id: `t-${nextId()}`,
      asset_id: asset.id,
      symbol: asset.symbol,
      display_name: asset.display_name,
      asset_class: asset.asset_class,
      kind: body.kind,
      trade_date: body.trade_date,
      quantity: body.quantity,
      unit_price: body.unit_price ?? (isValueClass(asset.asset_class) && body.kind !== "opening" ? 1 : null),
      fees: body.fees ?? 0,
      currency: body.currency ?? "BRL",
      fx_rate: body.fx_rate ?? null,
      source: "manual",
      external_ref: null,
      contribution_id: null,
      created_at: "2026-11-25T12:00:00Z",
    };
    const refused = commitLedger(db, asset.id, [...db.transactions, transaction]);
    return refused ?? HttpResponse.json(transaction, { status: 201 });
  }),

  http.patch("/api/v1/transactions/:id", async ({ request, params }) => {
    const db = dbOf(request);
    const current = db.transactions.find((t) => t.id === params.id);
    if (!current?.asset_id) return problem(404, "not_found", "Não encontrado");
    const body = (await request.json()) as UpdateTransactionRequest;
    if (current.transfer_id) return editTransfer(current, body);
    const updated: Transaction = { ...current, ...body };
    const refused = commitLedger(
      db,
      current.asset_id,
      db.transactions.map((t) => (t.id === current.id ? updated : t)),
    );
    return refused ?? HttpResponse.json(updated);
  }),

  http.delete("/api/v1/transactions/:id", ({ request, params }) => {
    const db = dbOf(request);
    const current = db.transactions.find((t) => t.id === params.id);
    if (!current?.asset_id) return problem(404, "not_found", "Não encontrado");
    if (current.transfer_id) return removeTransfer(current.transfer_id);
    const refused = commitLedger(
      db,
      current.asset_id,
      db.transactions.filter((t) => t.id !== current.id),
    );
    return refused ?? new HttpResponse(null, { status: 204 });
  }),

  // Transferência entre carteiras (docs/api.md § `POST /transfers`): as duas
  // pernas pelo custo médio; o ativo nasce no destino se não existia.
  http.post("/api/v1/transfers", async ({ request }) => {
    const origin = dbOf(request);
    const body = (await request.json()) as TransferRequest;
    const asset = origin.assets.find((a) => a.id === body.asset_id);
    if (!asset) return problem(404, "not_found", "Não encontrado");
    const destinationId = body.to_portfolio_id;
    if (destinationId === portfolioOf(request) || !getScopeState().portfolios.some((p) => p.id === destinationId)) {
      return problem(422, "validation_failed", "Dado invalido", "Escolha outra carteira de destino.");
    }
    const view = assetView(origin, asset);
    const unitCost = view?.average_price ?? null;
    const transferId = `tr-${nextId()}`;
    const leg = (kind: "transfer_out" | "transfer_in", assetId: string): Transaction => ({
      id: `t-${nextId()}`,
      asset_id: assetId,
      symbol: asset.symbol,
      display_name: asset.display_name,
      asset_class: asset.asset_class,
      kind,
      trade_date: body.trade_date,
      quantity: body.quantity,
      unit_price: unitCost,
      fees: 0,
      currency: "BRL",
      fx_rate: null,
      source: "manual",
      external_ref: null,
      contribution_id: null,
      created_at: "2026-11-25T12:00:00Z",
      transfer_id: transferId,
    });
    if (body.quantity <= 0 || body.quantity > asset.quantity) {
      return problem(422, "exceeds_position", "O lancamento passa da posicao", "A transferencia passa da posicao.");
    }
    // A posição anda pelo custo médio dos dois lados (o fixture nem sempre tem o livro inteiro).
    const moved = unitCost === null ? null : unitCost * body.quantity;
    const destination = getDb(destinationId);
    let target = destination.assets.find((a) => positionKey(a) === positionKey(asset));
    const created = !target;
    if (!target) {
      target = { ...asset, id: `new-${nextId()}`, quantity: 0, answers: { ...asset.answers }, cost_basis: 0, realized_gain: 0 };
      destination.assets.push(target);
    }
    asset.quantity -= body.quantity;
    asset.cost_basis = moved === null || asset.cost_basis == null ? null : asset.cost_basis - moved;
    target.quantity += body.quantity;
    target.cost_basis = moved === null || target.cost_basis == null ? null : target.cost_basis + moved;
    const out = leg("transfer_out", asset.id);
    const entry = leg("transfer_in", target.id);
    origin.transactions.push(out);
    destination.transactions.push(entry);
    return HttpResponse.json(
      { transfer_id: transferId, out, in: entry, to_asset_id: target.id, created_asset: created },
      { status: 201 },
    );
  }),

  http.get("/api/v1/symbols", ({ request }) => {
    const query = (new URL(request.url).searchParams.get("query") ?? "").toUpperCase();
    return HttpResponse.json(
      [...BOND_SUGGESTIONS, ...SYMBOLS].filter(
        (s) => s.symbol.includes(query) || s.display_name.toUpperCase().includes(query),
      ),
    );
  }),

  http.get("/api/v1/settings/allocation", ({ request }) =>
    HttpResponse.json({ max_asset_percent: dbOf(request).maxAssetPercent }),
  ),

  http.put("/api/v1/settings/allocation", async ({ request }) => {
    const db = dbOf(request);
    const body = (await request.json()) as AllocationSettings;
    const percent = body.max_asset_percent;
    if (percent !== null && (percent <= 0 || percent > 100)) {
      return problem(422, "validation_failed", "Dado inválido", "O limite por ativo vai de 0,01% a 100%.");
    }
    db.maxAssetPercent = percent;
    return HttpResponse.json({ max_asset_percent: percent });
  }),

  http.post("/api/v1/quotes/refresh", () =>
    HttpResponse.json({
      refreshed: activePortfolios().flatMap((p) => getDb(p.id).assets).filter((a) => a.symbol).length,
      failed: [],
    }),
  ),
];

/**
 * O ativo da carteira que tem o papel, para as respostas pelo símbolo: na B3,
 * o mercado falso diz quem está na carteira (o mesmo `a-<símbolo>` da página do
 * ativo); nos EUA, a carteira 1.
 */
function heldOf(market: "b3" | "us", symbol: string): string | null {
  const us = (a: StoredAsset) => (a.asset_class === "intl_stocks" || a.asset_class === "us_reits") && !a.listed_on_b3;
  const found = [...dbs.values()].flatMap((db) => db.assets).find((a) => a.symbol === symbol && (market === "us") === us(a));
  if (found) return found.id;
  if (market === "b3") return marketSymbolState(symbol).held ? `a-${symbol.toLowerCase()}` : null;
  return null;
}

function storedAsset(assetId: string): StoredAsset | undefined {
  return [...dbs.values()].flatMap((db) => db.assets).find((a) => a.id === assetId);
}

// As respostas pelo símbolo de um ativo da carteira são as do banco da carteira (as da aba Nota).
setPortfolioSource({
  questions: (assetId) => {
    const stored = storedAsset(assetId);
    if (!stored) return null;
    const questionnaire = resolveQuestionnaire(stored, checklists());
    return questionsIn(questionnaire, checklists()).map((q) => {
      const auto = q.auto_rule ? stored.auto_answers?.[q.id] : undefined;
      return {
        question_id: q.id,
        checklist: questionnaire.kind ?? "",
        order: q.position,
        prompt: q.prompt,
        rule: q.auto_rule,
        rule_label: q.auto_rule,
        auto: auto ? { answer: auto.answer, reason: auto.evidence.reason, evidence: auto.evidence, computed_at: auto.computed_at } : null,
      };
    });
  },
  answers: (assetId) => storedAsset(assetId)?.answers ?? null,
  setAnswer: (assetId, questionId, answer) => {
    const stored = storedAsset(assetId);
    if (!stored) return;
    const rest = Object.fromEntries(Object.entries(stored.answers).filter(([id]) => id !== questionId));
    stored.answers = answer === null ? rest : { ...rest, [questionId]: answer };
  },
});

/**
 * Todos os handlers do banco falso, na ordem em que valem. Os testes os servem
 * pelo `msw/node` (`server.ts`); o modo de demonstração (`src/demo/`), pelo
 * service worker do navegador.
 */
export const allHandlers: HttpHandler[] = [
  ...scopeHandlers,
  ...handlers,
  ...contributionsHandlers(contributionSources),
  ...agendaHandlers,
  ...allocationHistoryHandlers(
    (request) => {
      const pid = portfolioOf(request);
      return pid === ALL_PORTFOLIOS ? allPortfolio() : portfolioView(pid);
    },
    (request) => portfolioOf(request) !== ALL_PORTFOLIOS || activePortfolios().length < 2,
  ),
  ...newsHandlers,
  ...moversHandlers,
  ...analysisHandlers,
  ...compareHandlers,
  ...iconsHandlers,
  ...assetPageHandlers,
  ...fundamentalsHandlers,
  ...fundPropertiesHandlers,
  ...fundamentalsHistoryHandlers,
  ...usFundamentalsHandlers,
  ...resultsHandlers,
  ...incomeHandlers,
  ...incomeHistoryHandlers,
  ...defaultTypicalHandlers,
  ...defaultIncomeAutoHandlers,
  ...objectivesHandlers,
  ...strategyHandlers,
  ...benchmarkHandlers,
  ...defaultAlertsHandlers,
  ...panelHandlers,
  ...projectionHandlers,
  ...taxHandlers,
  ...taxAbroadHandlers,
  ...riskHandlers,
  ...performanceHandlers,
  // Antes do mercado: a folha "De onde vem" (`/market/assets/{s}/criteria`).
  ...basketHandlers,
  ...answersHandlers(heldOf),
  ...assistantsHandlers,
  ...movementHandlers,
  ...marketHandlers,
  ...sealHandlers,
  ...studyListHandlers,
];
