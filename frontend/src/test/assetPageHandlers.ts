import { http, HttpResponse } from "msw";
import type { CompanyProfile, FundProfile, MarketProfile, ProfileSource, SourceStatus, UsCompanyProfile, UsProfile } from "../api/assetProfileTypes";
import type { Ceiling, CeilingMethod, FundComposition, FundType, TargetYield } from "../api/ceilingTypes";
import type { MarketRow } from "../api/marketTypes";
import type {
  BazinDetail,
  CombinedDetail,
  DividendWindow,
  GrahamDetail,
  MarketReferences,
  PageReferenceGap,
  PageRefValue,
  UsReferences,
} from "../api/priceReferencesTypes";
import { ALL_PORTFOLIOS } from "../api/scope";
import { analysisState } from "./analysisHandlers";
import { fakeCeilingOf, heldAssetId, marketRowOf } from "./marketHandlers";
import { defaultMarket } from "./referencesFixtures";
import { portfolioOf } from "./scope";

/*
 * A Página do ativo falsa (docs/api.md § Página do ativo: cadastro e
 * referências de preço): o cadastro ("A empresa", "O fundo") e as referências
 * de preço de cada papel do universo fictício do mercado (test/marketHandlers.ts)
 * e de XMPL, XREIT, XOFF e XPEND nos EUA. Serve os testes e o modo de
 * demonstração. Tickers, empresas, CNPJs, sites e números são inventados.
 *
 * Os casos: FORT3 com tudo; ALFA4 nas duas abaixo do preço; BETA3 com prejuízo
 * (sem Graham); DELT3 listada há 3 anos (duas janelas sem histórico); GAMA11
 * unit (Graham não vale); RECU3 em recuperação judicial, sem dividendos e com
 * patrimônio negativo; NOVA3 com tudo em leitura. FIIs de cada tipo; NOVO11 sem
 * informe lido.
 *
 * O cadastro sem leitura: BETA3 com a B3 que falhou e a CVM lida; HOLD4 com a B3
 * ainda não lida e a CVM lida; NOVA3 com as duas por ler; NOVO11 com o informe
 * da CVM por ler. Nos EUA, com o Yahoo lido: XOFF com a SEC desligada e XPEND
 * com a SEC por ler.
 */

const round2 = (n: number) => Math.round(n * 100) / 100;

/** O fim de cada janela de 12 meses (o pregão do universo falso), da mais nova para a mais velha. */
const WINDOW_ENDS = ["2026-11-27", "2025-11-27", "2024-11-27", "2023-11-27", "2022-11-27", "2021-11-27"];

function windows(amounts: ReadonlyArray<number | null>): DividendWindow[] {
  return amounts.map((amount, i) => ({ from: WINDOW_ENDS[i + 1] ?? "", to: WINDOW_ENDS[i] ?? "", amount }));
}

/** O Bazin das janelas: média das que entraram ÷ alvo; "pending" = histórico ainda não lido. */
export function bazinOf(amounts: ReadonlyArray<number | null> | "pending", target: number): BazinDetail {
  if (amounts === "pending") {
    return { value: null, gap: "dividends_pending", annual_average: null, years: null, target_yield: target, windows: windows([null, null, null, null, null]) };
  }
  const used = amounts.filter((a): a is number => a !== null);
  const sum = used.reduce((total, a) => total + a, 0);
  if (used.length === 0 || sum === 0) {
    return { value: null, gap: "no_dividends", annual_average: used.length ? 0 : null, years: used.length || null, target_yield: target, windows: windows(amounts) };
  }
  const average = round2(sum / used.length);
  return { value: round2(average / (target / 100)), gap: null, annual_average: average, years: used.length, target_yield: target, windows: windows(amounts) };
}

type GrahamInput = { eps: number | null; bvps: number | null; gap?: PageReferenceGap; shares?: number | null };

function grahamGap({ eps, bvps, gap }: GrahamInput): PageReferenceGap | null {
  if (gap) return gap;
  if (eps === null || bvps === null) return "no_fundamentals";
  if (bvps <= 0) return "negative_equity";
  if (eps <= 0) return "loss";
  return null;
}

export function grahamOf(input: GrahamInput): GrahamDetail {
  const gap = grahamGap(input);
  const value = gap === null && input.eps !== null && input.bvps !== null ? round2(Math.sqrt(22.5 * input.eps * input.bvps)) : null;
  return { value, gap, factor: 22.5, eps: input.eps, bvps: input.bvps, period_end: input.eps === null ? null : "2026-09-30", shares: input.shares ?? null };
}

/** "Pelas duas": o menor dos que têm valor, e quem é. */
function combinedOf(first: [CombinedDetail["source"], PageRefValue], second: [CombinedDetail["source"], PageRefValue]): CombinedDetail {
  const known = [first, second].filter(([, ref]) => ref.value !== null).sort(([, a], [, b]) => (a.value ?? 0) - (b.value ?? 0));
  const [lowest] = known;
  return lowest ? { value: lowest[1].value, gap: null, source: lowest[0] } : { value: null, gap: "no_reference", source: null };
}

type StockScenario = { dividends: ReadonlyArray<number | null> | "pending" } & GrahamInput;

const STOCKS: Record<string, StockScenario> = {
  FORT3: { dividends: [2.4, 2.2, 2.1, 2.05, 1.9], eps: 3.5, bvps: 25.4, shares: 1_200_000_000 },
  ALFA4: { dividends: [1.1, 1.05, 0.98, 0.92, 0.88], eps: 1.89, bvps: 10.45, shares: 2_000_000_000 },
  BETA3: { dividends: [0.09, 0.12, 0.15, 0.1, 0.08], eps: -0.42, bvps: 8.67, shares: 400_000_000 },
  DELT3: { dividends: [2.36, 2.2, 2.05, null, null], eps: 3.82, bvps: 21.6, shares: 9_600_000_000 },
  GAMA11: { dividends: [3.7, 3.55, 3.4, 3.2, 3.05], eps: null, bvps: null, gap: "unit" },
  HOLD4: { dividends: [0.7, 0.66, 0.62, 0.58, 0.55], eps: 1.37, bvps: 7.6, shares: 9_900_000_000 },
  RECU3: { dividends: [0, 0, 0, 0, 0], eps: -0.31, bvps: -1.1, shares: 214_000_000 },
  NOVA3: { dividends: "pending", eps: null, bvps: null, gap: "fundamentals_pending" },
};

const TYPE_BY_SECTOR: Record<string, FundType> = { Tijolo: "brick", Papel: "paper", Híbrido: "hybrid", "Fundo de fundos": "fund_of_funds" };

const COMPOSITION: FundComposition = { brick: 0.5, paper: 0.3, funds: 0.2 };

function targetOf(type: FundType | null): TargetYield | null {
  const market = defaultMarket();
  const brick = market.brick_target ?? 0;
  const paper = market.paper_target ?? 0;
  switch (type) {
    case "brick":
      return { percent: brick, brick, paper: null, brick_weight: 1, paper_weight: 0 };
    case "paper":
      return { percent: paper, brick: null, paper, brick_weight: 0, paper_weight: 1 };
    case "hybrid": {
      // As cotas de FII contam metade para cada lado: 60% tijolo e 40% papel.
      const brickWeight = COMPOSITION.brick + COMPOSITION.funds / 2;
      return { percent: round2(brickWeight * brick + (1 - brickWeight) * paper), brick, paper, brick_weight: brickWeight, paper_weight: 1 - brickWeight };
    }
    case "fund_of_funds":
      return { percent: round2((brick + paper) / 2), brick, paper, brick_weight: 0.5, paper_weight: 0.5 };
    default:
      return null;
  }
}

function inAll(request: Request): boolean {
  return portfolioOf(request) === ALL_PORTFOLIOS;
}

/**
 * O teto escolhido (pelo teste, pela demonstração ou pelo Desfazer do
 * assistente), com o valor de hoje do método; sem escolha, o de exemplo.
 */
function chosenCeiling(symbol: string, values: Partial<Record<CeilingMethod, PageRefValue>>, fallback: Ceiling | null): Ceiling | null {
  const choice = fakeCeilingOf(symbol);
  if (choice === undefined) return fallback;
  if (choice === null || choice.method === "none") return null;
  if (choice.method === "manual") return { method: "manual", value: choice.value, unavailable_reason: null };
  const value = values[choice.method]?.value ?? null;
  return { method: choice.method, value, unavailable_reason: value === null ? "no_reference" : null };
}

function stockReferences(row: MarketRow, request: Request): MarketReferences {
  const scenario = STOCKS[row.symbol] ?? { dividends: [0.5, 0.48, 0.45, 0.42, 0.4], eps: 1, bvps: 9, shares: 1_000_000_000 };
  const bazinYield = analysisState().analysis.references.bazin_yield;
  const bazin = bazinOf(scenario.dividends, bazinYield);
  const graham = grahamOf(scenario);
  const combined = combinedOf(["bazin", bazin], ["graham", graham]);
  const assetId = heldAssetId(row.symbol);
  return {
    symbol: row.symbol,
    kind: row.kind,
    family: "stock",
    currency: "BRL",
    price: row.price,
    price_as_of: "2026-11-27T20:00:00Z",
    bazin_yield: bazinYield,
    in_portfolio: assetId !== null,
    asset_id: assetId,
    ceiling: assetId && !inAll(request) ? chosenCeiling(row.symbol, { bazin, graham, combined }, null) : null,
    stock: { bazin, graham, combined },
    fund: null,
    market: defaultMarket(),
  };
}

/** Sem VP, o teto pelo VP fica sem valor: o motivo que a Análise usa. */
const navCeilingReason = (gap: PageReferenceGap | null) => (gap === null ? null : ("no_fundamentals" as const));

/** O VP do FII pelo P/VP da linha; sem P/VP, o informe ainda não foi lido. */
function navOf(row: MarketRow) {
  const pvp = row.values.price_to_book;
  const netAssets = row.values.net_assets ?? null;
  if (!pvp) return { value: null, gap: "fundamentals_pending" as const, net_assets: null, shares: null, as_of: null, price_to_book: null };
  const vp = round2(row.price / pvp);
  return { value: vp, gap: null, net_assets: netAssets, shares: netAssets ? Math.round(netAssets / vp) : null, as_of: "2026-10-31", price_to_book: pvp };
}

/** O Rendimento do FII: os proventos de 12 meses pelo alvo do tipo. */
function fundYieldOf(row: MarketRow, type: FundType | null) {
  const target = targetOf(type);
  const dividends = row.values.dividend_yield ? round2(row.values.dividend_yield * row.price) : null;
  let gap: PageReferenceGap | null = null;
  if (!target) gap = "unknown_fund_type";
  else if (!dividends) gap = "no_dividends";
  const value = target && dividends ? round2(dividends / (target.percent / 100)) : null;
  return { value, gap, dividends_12m: dividends, target };
}

function fundReferences(row: MarketRow, request: Request): MarketReferences {
  const type = row.sector ? (TYPE_BY_SECTOR[row.sector] ?? null) : null;
  const nav = navOf(row);
  const fundYield = fundYieldOf(row, type);
  const combined = combinedOf(["nav", nav], ["fund_yield", fundYield]);
  const assetId = heldAssetId(row.symbol);
  return {
    symbol: row.symbol,
    kind: "fund",
    family: "fund",
    currency: "BRL",
    price: row.price,
    price_as_of: "2026-11-27T20:00:00Z",
    bazin_yield: analysisState().analysis.references.bazin_yield,
    in_portfolio: assetId !== null,
    asset_id: assetId,
    // O FII da carteira falsa tem teto pelo VP (em "Todas", o teto é de cada carteira: nenhum).
    ceiling:
      assetId && !inAll(request)
        ? chosenCeiling(row.symbol, { nav, fund_yield: fundYield, combined }, { method: "nav", value: nav.value, unavailable_reason: navCeilingReason(nav.gap) })
        : null,
    stock: null,
    fund: {
      fund_type: type,
      composition: type === "hybrid" ? COMPOSITION : null,
      nav,
      fund_yield: fundYield,
      combined,
    },
    market: defaultMarket(),
  };
}

/** As referências de um papel do universo falso, pelo tipo da linha. */
export function sampleMarketReferences(symbol: string, request: Request = new Request("http://test")): MarketReferences | null {
  const row = marketRowOf(symbol);
  if (!row) return null;
  return row.kind === "fund" ? fundReferences(row, request) : stockReferences(row, request);
}

/** XMPL (ação) e XREIT (REIT) em dólar, com o Bazin dos EUA da pessoa. */
export function sampleUsReferences(symbol: string): UsReferences {
  const reit = symbol === "XREIT";
  const target = analysisState().bazinYieldUs;
  const bazin = bazinOf(reit ? [3.1, 3.05, 2.98, 2.9, 2.85] : [1, 0.96, 0.92, 0.88, 0.82], target);
  const graham: UsReferences["graham"] = reit
    ? { ...grahamOf({ eps: 1.12, bvps: 27.4, shares: 870_000_000 }), value: null, gap: "not_for_reit", eps_basis: "ttm" }
    : { ...grahamOf({ eps: 6.5, bvps: 4.4, shares: 1_000_000_000 }), eps_basis: "ttm" };
  return {
    symbol,
    class: reit ? "us_reits" : "intl_stocks",
    currency: "USD",
    price: reit ? 54 : 400,
    price_as_of: "2026-12-01T20:00:00Z",
    usd_brl: { rate: 5.5, as_of: "2026-12-01T20:00:00Z" },
    bazin_yield_us: target,
    in_portfolio: false,
    asset_id: null,
    ceiling: null,
    sec_reason: null,
    bazin,
    graham,
    combined: combinedOf(["bazin", bazin], ["graham", graham]),
  };
}

const FORT3: CompanyProfile = {
  legal_name: "Forte Indústria S.A.",
  trading_name: "FORTE IND",
  cnpj: "12.345.678/0001-90",
  cvm_code: 99901,
  activity:
    "Fabricação de motores elétricos, compressores e equipamentos de transmissão; prestação de serviços de manutenção e assistência técnica; participação em outras sociedades como sócia ou acionista; importação e exportação de matérias-primas e componentes ligados às atividades acima.",
  classification: { sector: "Bens Industriais", subsector: "Máquinas e Equipamentos", segment: "Motores, Compressores e Outros" },
  listing_segment: { code: "novo_mercado", label: "Novo Mercado", source_text: "NOVO MERCADO" },
  registrar: { common: "Banco Fictício S.A.", preferred: null, same: false },
  trading_since: "2006-04-20",
  constituted_on: "1953-10-03",
  share_control: { kind: "private", holding: false, source_text: "PRIVADO" },
  cvm_status: "ATIVO",
  issuer_status: "FASE OPERACIONAL",
  situation: "operational",
  website: "https://forteindustria.example",
  other_codes: [{ ticker: "FORT4", isin: "BRFORTACNPR8" }],
};

/** O que muda de uma companhia fictícia para outra, por cima de uma genérica montada da linha. */
const COMPANIES: Record<string, Partial<CompanyProfile>> = {
  FORT3,
  ALFA4: {
    listing_segment: { code: "level_1", label: "Nível 1", source_text: "NIVEL 1" },
    registrar: { common: "Banco Exemplo S.A.", preferred: "Banco Modelo S.A.", same: false },
    share_control: { kind: "state", holding: true, source_text: "ESTATAL HOLDING" },
    other_codes: [{ ticker: "ALFA3", isin: "BRALFAACNOR4" }],
  },
  DELT3: { listing_segment: { code: "level_2", label: "Nível 2", source_text: "NIVEL 2" }, trading_since: "2023-08-14" },
  GAMA11: {
    listing_segment: { code: "level_2", label: "Nível 2", source_text: "NIVEL 2" },
    registrar: { common: "Banco Exemplo S.A.", preferred: "Banco Exemplo S.A.", same: true },
    other_codes: [
      { ticker: "GAMA3", isin: "BRGAMAACNOR1" },
      { ticker: "GAMA4", isin: "BRGAMAACNPR8" },
    ],
  },
  RECU3: {
    listing_segment: { code: "basic", label: "Tradicional", source_text: "TRADICIONAL" },
    issuer_status: "EM RECUPERAÇÃO JUDICIAL OU EQUIVALENTE",
    situation: "judicial_recovery",
    website: null,
  },
};

function companyOf(row: MarketRow): CompanyProfile {
  const name = row.name.charAt(0) + row.name.slice(1).toLowerCase();
  return {
    legal_name: `${name} S.A.`,
    trading_name: row.name.slice(0, 12),
    cnpj: "98.765.432/0001-10",
    cvm_code: 99900,
    activity: "Atividade fictícia de exemplo, escrita para a demonstração.",
    classification: { sector: row.sector, subsector: row.segment, segment: row.segment },
    listing_segment: { code: "novo_mercado", label: "Novo Mercado", source_text: "NOVO MERCADO" },
    registrar: { common: "Banco Exemplo S.A.", preferred: null, same: false },
    trading_since: "2010-05-03",
    constituted_on: "1998-02-11",
    share_control: { kind: "private", holding: false, source_text: "PRIVADO" },
    cvm_status: "ATIVO",
    issuer_status: "FASE OPERACIONAL",
    situation: "operational",
    website: null,
    other_codes: [],
    ...COMPANIES[row.symbol],
  };
}

/** O que sobra sem o cadastro da B3: a CVM e as outras leituras da B3 (o nome de pregão e a classificação). */
export function withoutB3(company: CompanyProfile): CompanyProfile {
  return {
    ...company,
    activity: null,
    listing_segment: null,
    // O servidor manda o bloco mesmo sem nenhum escriturador.
    registrar: { common: null, preferred: null, same: false },
    trading_since: null,
    website: null,
    other_codes: [],
  };
}

/** O que sobra sem o informe mensal da CVM: só o nome de pregão, da lista de fundos da B3. */
function withoutReport(fund: FundProfile): FundProfile {
  return {
    name: null,
    trading_name: fund.trading_name,
    cnpj: null,
    type_by_balance: null,
    declared_segment: null,
    mandate: null,
    management: null,
    administrator: null,
    manager: null,
    shares: null,
    audience: null,
    operating_since: null,
    duration: null,
    website: null,
  };
}

function fundOf(row: MarketRow): FundProfile {
  const type = row.sector ? (TYPE_BY_SECTOR[row.sector] ?? null) : null;
  const vp = row.values.price_to_book ? row.price / row.values.price_to_book : null;
  const shares = vp && row.values.net_assets ? Math.round(row.values.net_assets / vp) : null;
  return {
    name: row.name,
    trading_name: row.name.replace(/^FII /, ""),
    cnpj: "11.222.333/0001-44",
    type_by_balance: type,
    declared_segment: row.segment,
    mandate: null,
    management: { code: "active", source_text: "Ativa" },
    administrator: { name: "Fictícia DTVM S.A.", cnpj: "00.000.000/0001-91" },
    manager: null,
    shares: shares ? { count: shares, as_of: "2026-10-31" } : null,
    audience: { code: "general", source_text: "INVESTIDORES EM GERAL" },
    operating_since: "2012-03-15",
    duration: { indefinite: true, until: null },
    website: row.symbol === "TIJO11" ? "https://tijolo-lajes.example" : null,
  };
}

/** Uma fonte no estado dado: só a que achou o papel tem data. */
const sourceIn = (name: ProfileSource["name"], status: SourceStatus, asOf: string): ProfileSource => ({ name, status, as_of: status === "found" ? asOf : null });

const B3_READ = "2026-12-09T12:00:00Z";
const REGISTRY_READ = "2026-12-08T06:00:00Z";
const REPORT_READ = "2026-11-30T06:00:00Z";

/** A leitura da B3 das companhias que não têm o cadastro lido. */
const B3_UNREAD: Partial<Record<string, SourceStatus>> = { BETA3: "failed", HOLD4: "pending", NOVA3: "pending" };

function companyProfile(row: MarketRow): MarketProfile {
  const b3 = B3_UNREAD[row.symbol] ?? "found";
  // NOVA3 acabou de chegar à bolsa: a rodada diária da CVM também ainda não passou.
  const cvm = row.symbol === "NOVA3" ? "pending" : "found";
  const company = b3 === "found" ? companyOf(row) : withoutB3(companyOf(row));
  return {
    symbol: row.symbol,
    kind: "company",
    status: b3 === "pending" ? "pending" : "ready",
    company: cvm === "found" ? company : null,
    fund: null,
    sources: [sourceIn("b3", b3, B3_READ), sourceIn("cvm", cvm, REGISTRY_READ)],
  };
}

function fundProfile(row: MarketRow): MarketProfile {
  const report = row.symbol === "NOVO11" ? "pending" : "found";
  return {
    symbol: row.symbol,
    kind: "fund",
    status: "ready",
    company: null,
    fund: report === "found" ? fundOf(row) : withoutReport(fundOf(row)),
    sources: [sourceIn("b3", "found", B3_READ), sourceIn("cvm", report, REPORT_READ), sourceIn("cvm_fund", report, REPORT_READ)],
  };
}

/** O cadastro de um papel do universo falso. */
export function sampleMarketProfile(symbol: string): MarketProfile | null {
  const row = marketRowOf(symbol);
  if (!row) return null;
  return row.kind === "fund" ? fundProfile(row) : companyProfile(row);
}

/** A leitura da SEC de quem não tem o cadastro dela. */
const SEC_UNREAD: Partial<Record<string, SourceStatus>> = { XOFF: "disabled", XPEND: "pending" };

/** O que sobra sem a SEC: a descrição, os funcionários e o site, do Yahoo. */
function withoutSec(company: UsCompanyProfile): UsCompanyProfile {
  return {
    ...company,
    cik: null,
    legal_name: null,
    sic: null,
    sic_description: null,
    exchanges: [],
    state_of_incorporation: null,
    business_location: null,
    fiscal_year_end: null,
    filer_category: null,
    former_names: [],
    latest_annual: null,
  };
}

/** O cadastro da SEC, com a descrição e os funcionários do Yahoo (em inglês); em XOFF e XPEND, só o do Yahoo. */
export function sampleUsProfile(symbol: string): UsProfile {
  const profile = readUsProfile(symbol);
  const sec = SEC_UNREAD[symbol];
  if (sec === undefined || profile.company === null) return profile;
  return {
    ...profile,
    sec_disabled: sec === "disabled",
    company: withoutSec(profile.company),
    sources: profile.sources.map((source) => (source.name === "sec" ? { name: "sec", status: sec, as_of: null } : source)),
  };
}

function readUsProfile(symbol: string): UsProfile {
  const reit = symbol === "XREIT";
  return {
    symbol,
    status: "ready",
    sec_disabled: false,
    company: {
      cik: reit ? "0000999902" : "0000999901",
      legal_name: reit ? "Exemplo Imoveis Trust" : "Exemplo Corp",
      sic: reit ? "6798" : "3571",
      sic_description: reit ? "Real Estate Investment Trusts" : "Electronic Computers",
      exchanges: reit ? ["NYSE"] : ["Nasdaq"],
      // Como a SEC manda: o código do estado e a cidade em maiúsculas.
      state_of_incorporation: reit ? "MD" : "CA",
      business_location: reit ? { city: "BALTIMORE", state: "MD" } : { city: "EXEMPLO CITY", state: "CA" },
      fiscal_year_end: reit ? "1231" : "0928",
      filer_category: "Large accelerated filer",
      former_names: reit ? [] : [{ name: "Exemplo Computer, Inc.", until: "2007-01-04" }],
      website: { url: reit ? "https://imoveis-trust.example" : "https://exemplo.example", source: "yahoo" },
      employees: { count: reit ? 420 : 164_000, source: "yahoo", as_of: "2026-12-09T12:00:00Z" },
      latest_annual: { form: "10-K", filed: reit ? "2026-02-20" : "2025-11-01" },
      description: {
        text: reit
          ? "Exemplo Imoveis Trust is a fictional real estate investment trust that owns and leases single-tenant retail properties under long-term net lease agreements."
          : "Exemplo Corp is a fictional company that designs, manufactures and sells personal computers, phones and accessories, and offers related software and services.",
        source: "yahoo",
        language: "en",
        as_of: "2026-12-09T12:00:00Z",
      },
    },
    sources: [
      { name: "sec", status: "found", as_of: "2026-12-09T11:00:00Z" },
      { name: "yahoo", status: "found", as_of: "2026-12-09T12:00:00Z" },
    ],
  };
}

type Override<T> = T | ((symbol: string) => Response);

type State = {
  profiles: Map<string, Override<MarketProfile>>;
  references: Map<string, Override<MarketReferences>>;
  usProfiles: Map<string, Override<UsProfile>>;
  usReferences: Map<string, Override<UsReferences>>;
  /** Os pedidos da página, na ordem (o teste da abertura conta quantos e quais). */
  requests: string[];
};

const fresh = (): State => ({ profiles: new Map(), references: new Map(), usProfiles: new Map(), usReferences: new Map(), requests: [] });

let state = fresh();

export function resetAssetPage() {
  state = fresh();
}

/** Troca o cadastro (ou a resposta inteira, para erro) de um papel no servidor falso. */
export function setMarketProfile(symbol: string, value: Override<MarketProfile>) {
  state.profiles.set(symbol, value);
}

export function setMarketReferences(symbol: string, value: Override<MarketReferences>) {
  state.references.set(symbol, value);
}

export function setUsProfile(symbol: string, value: Override<UsProfile>) {
  state.usProfiles.set(symbol, value);
}

export function setUsReferences(symbol: string, value: Override<UsReferences>) {
  state.usReferences.set(symbol, value);
}

export function assetPageRequests(): readonly string[] {
  return state.requests;
}

const notFound = () => HttpResponse.json({ code: "not_found", title: "Nao encontrado", status: 404 }, { status: 404 });

/** A resposta: a que o teste pôs, ou a de exemplo; `null` vira 404. */
function reply<T>(override: Override<T> | undefined, symbol: string, sample: () => T | null): Response {
  if (typeof override === "function") return (override as (s: string) => Response)(symbol);
  const body = override ?? sample();
  return body === null ? notFound() : HttpResponse.json(body);
}

const US = new Set(["XMPL", "XREIT", "XOFF", "XPEND"]);

export const assetPageHandlers = [
  http.get("/api/v1/market/assets/:symbol/profile", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    state.requests.push(`profile ${symbol}`);
    return reply(state.profiles.get(symbol), symbol, () => sampleMarketProfile(symbol));
  }),
  http.get("/api/v1/market/assets/:symbol/references", ({ params, request }) => {
    const symbol = String(params.symbol).toUpperCase();
    state.requests.push(`references ${symbol}`);
    return reply(state.references.get(symbol), symbol, () => sampleMarketReferences(symbol, request));
  }),
  http.get("/api/v1/market/us/:symbol/profile", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    state.requests.push(`us-profile ${symbol}`);
    return reply(state.usProfiles.get(symbol), symbol, () => (US.has(symbol) ? sampleUsProfile(symbol) : null));
  }),
  http.get("/api/v1/market/us/:symbol/references", ({ params }) => {
    const symbol = String(params.symbol).toUpperCase();
    state.requests.push(`us-references ${symbol}`);
    return reply(state.usReferences.get(symbol), symbol, () => (US.has(symbol) ? sampleUsReferences(symbol) : null));
  }),
];
