import type { CandidateOrigin, CriteriaScale } from "../api/basketTypes";
import type { BasketClassMembers, YieldMark } from "../api/strategyTypes";
import type { AssetClass } from "../api/types";
import { basketMembersOf, type CandidateSeed } from "../test/basketFake";
import { basketSeeds, basketSettings, emptyStudyList, onlyPortfolioSeeds, setBasketSeeds } from "../test/basketHandlers";

/*
 * A cesta pelos critérios na demonstração (telas-f2-h § 5): as sementes de
 * test/basketFake.ts e os estados de borda pelo endereço, como o cenário da
 * meta atingida (`?cenario=…`, antes do `#`):
 *
 * - `cesta-vazia`: nenhum ativo passa nas regras (as classes ficam sem membro);
 * - `cesta-carteira`: só ativos que já estão na carteira (nada para estudar);
 * - `sem-lista`: a lista de estudo dos EUA vazia (só os ETFs da B3 ficam);
 * - `sec-desligada`: a leitura da SEC desligada (os dos EUA ficam sem régua).
 *
 * Além das sementes dos testes, a demonstração ganha um universo maior, gerado
 * (`universeSeeds`), para a página Cesta mostrar a paginação de 50 e os
 * filtros com contagens de verdade. Os tickers gerados têm dígito na raiz
 * (`X07A3`, `F12B11`), o que nenhum ticker real da B3 tem.
 *
 * Tudo FICTÍCIO.
 */

export const BASKET_SCENARIOS = ["cesta-vazia", "cesta-carteira", "sem-lista", "sec-desligada"] as const;
export type BasketScenario = (typeof BASKET_SCENARIOS)[number];

export function basketScenario(search: string = globalThis.location?.search ?? ""): BasketScenario | null {
  const asked = new URLSearchParams(search).get("cenario");
  return BASKET_SCENARIOS.find((s) => s === asked) ?? null;
}

const CLASSES: AssetClass[] = ["br_stocks", "br_reits", "intl_stocks", "us_reits"];

/** Ninguém passa: cada semente vira "sem parte calculável" (nenhuma pergunta respondida). */
function noneEligible(seed: CandidateSeed): CandidateSeed {
  return { ...seed, yes: 0, no: 0, noData: 0, out: (seed.out ?? 0) + seed.yes + seed.no + seed.noData, canYes: 0, canNo: 0 };
}

function secDisabled(seed: CandidateSeed): CandidateSeed {
  return seed.origin.startsWith("us_") ? { ...seed, reading: "sec_disabled", yes: 0, no: 0, noData: 0, canYes: 0, canNo: 0 } : seed;
}

/** Um sorteio determinístico (o mesmo a cada carga): `n` vira um número de 0 a 1. */
function draw(n: number): number {
  const x = Math.sin(n * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

type Family = { assetClass: AssetClass; origin: CandidateOrigin; scale: CriteriaScale; root: string; suffix: string; noun: string; rules: number; questions: number; segments: string[] };

const FAMILIES: Family[] = [
  {
    assetClass: "br_stocks", origin: "b3_stock", scale: "stocks", root: "X", suffix: "A3", noun: "EMPRESA FICTÍCIA", rules: 9, questions: 20,
    segments: ["Bancos", "Energia Elétrica", "Saneamento", "Seguros", "Varejo", "Mineração", "Construção Civil", "Telecomunicações"],
  },
  {
    assetClass: "br_reits", origin: "b3_fund", scale: "real_estate", root: "F", suffix: "B11", noun: "FII FICTÍCIO", rules: 7, questions: 18,
    segments: ["Tijolo · Logística", "Tijolo · Lajes Corporativas", "Papel · Recebíveis", "Tijolo · Shoppings", "Híbrido · Multicategoria"],
  },
  {
    assetClass: "intl_stocks", origin: "us_stock", scale: "us_stocks", root: "Z", suffix: "C", noun: "FICTITIOUS CORP (EUA)", rules: 9, questions: 20,
    segments: ["SIC 35", "SIC 36", "SIC 73", "SIC 28"],
  },
];

/** Quantos papéis gerados por classe (somados às sementes dos testes). */
const UNIVERSE: Partial<Record<AssetClass, number>> = { br_stocks: 96, br_reits: 64, intl_stocks: 18 };

/** Um papel gerado: respostas, liquidez e rendimento sorteados; um em cada sete parou de pagar. */
function generated(family: Family, n: number): CandidateSeed {
  const seed = n * 7 + family.rules;
  // Ao menos uma sem dado: a régua gerada não passa de ~89% e as sementes dos testes seguem à frente.
  const answered = 3 + Math.floor(draw(seed) * (family.rules - 4));
  const no = draw(seed + 1) < 0.55 ? Math.floor(draw(seed + 2) * 3) : 0;
  const yes = Math.max(0, answered - no);
  const stopped = n % 7 === 3;
  const neverPaid = family.assetClass === "intl_stocks" && n % 5 === 1;
  const marks: YieldMark[] = [];
  if (stopped) marks.push({ code: "stopped" });
  if (neverPaid) marks.push({ code: "never_paid" });
  const pays = !stopped && !neverPaid;
  const base = family.assetClass === "br_reits" ? 8 : 3;
  const yieldValue = pays ? Math.round((base + draw(seed + 3) * 5) * 10) / 10 : 0;
  const number = String(n + 1).padStart(2, "0");
  return {
    symbol: `${family.root}${number}${family.suffix}`,
    name: `${family.noun} ${number}`,
    asset_class: family.assetClass,
    origin: family.origin,
    scale: family.scale,
    yes,
    no,
    noData: family.rules - yes - no,
    canYes: family.rules,
    canNo: family.rules,
    questions: family.questions,
    liquidity: Math.round(draw(seed + 4) ** 2 * 400_000_000),
    price: Math.round((5 + draw(seed + 5) * 95) * 100) / 100,
    yield: yieldValue,
    yield12: pays ? Math.round(yieldValue * (0.8 + draw(seed + 6) * 0.4) * 10) / 10 : 0,
    windows: 5,
    marks,
    segment: family.segments[n % family.segments.length] ?? "Sem tipo",
    issuer: family.origin.startsWith("us_") ? `9${number}` : undefined,
  };
}

/** O universo gerado de cada classe. */
export function universeSeeds(assetClass: AssetClass): CandidateSeed[] {
  const family = FAMILIES.find((f) => f.assetClass === assetClass);
  if (!family) return [];
  return Array.from({ length: UNIVERSE[assetClass] ?? 0 }, (_, n) => generated(family, n));
}

let applied = false;

/** Aplica o cenário do endereço uma vez (os estados da cesta são do banco falso, que vive na página). */
export function applyBasketScenario(): void {
  if (applied) return;
  applied = true;
  for (const c of CLASSES) setBasketSeeds(c, [...basketSeeds(c), ...universeSeeds(c)]);
  const scenario = basketScenario();
  if (scenario === "cesta-carteira") onlyPortfolioSeeds();
  if (scenario === "sem-lista") emptyStudyList();
  for (const c of CLASSES) {
    if (scenario === "cesta-vazia") setBasketSeeds(c, basketSeeds(c).map(noneEligible));
    if (scenario === "sec-desligada") setBasketSeeds(c, basketSeeds(c).map(secDisabled));
  }
}

/** Os membros da cesta das classes de um objetivo (a célula do quadro em Estratégias); no de renda, só quem paga entra. */
export function demoBasketMembers(classes: readonly AssetClass[], income = false): BasketClassMembers[] {
  applyBasketScenario();
  return classes.map((c) => basketMembersOf(c, basketSeeds(c), basketSettings(), income));
}
