import { delay, http, type HttpHandler } from "msw";
import { gradeEveryFundSegment, gradeEverySector, gradeEverything, setSealGrade, setSealScenario, setTagAlong, TAG_ALONG_CASES } from "../test/sealFake";
import { failSeal, resetSeal } from "../test/sealHandlers";

/** As leituras do tag along de HOLD4 em cada caso, e só elas: o resto do papel é o de sempre. */
const TAG_ALONG_SCENARIOS = Object.fromEntries(Object.entries(TAG_ALONG_CASES).map(([n, readings]) => [`tag-along-${n}`, () => setTagAlong("HOLD4", readings)]));

/**
 * O Selo Prumo na demonstração. Sem nada no endereço, é o primeiro uso: nenhuma
 * nota da pessoa, com as das ações calculadas e as dos FIIs faltando; dar uma
 * nota ou mudar um limite muda os selos de verdade, em memória. Os outros estados pelo endereço, em
 * qualquer tela (`#/ajustes/selo?selo=com-notas`), e ficam até outro ser
 * pedido ou a página recarregar. Papéis e números inventados.
 */
const SCENARIOS: Readonly<Record<string, () => void>> = {
  /** O primeiro uso: nenhuma nota da pessoa (as ações já vêm com a calculada). */
  "primeiro-uso": () => undefined,
  /** Os setores e os segmentos todos com nota: há papel em cada um dos níveis. */
  "com-notas": gradeEverything,
  /** Metade do caminho: um setor, um segmento de FII e um ativo com nota só dele. */
  "no-meio": () => {
    setSealGrade("sector", "Financeiro", "perennial");
    setSealGrade("fund_segment", "Logística", "perennial");
    setSealGrade("asset", "ALFA4", "intermediate");
  },
  /** A pessoa não aceitou a calculada de FORT3 (Estável): a dela, só para ele, vale no lugar. */
  "nota-minha-diferente": () => setSealGrade("asset", "FORT3", "unstable"),
  /** A nota da pessoa para FORT3 é a mesma da calculada. */
  "nota-minha-igual": () => setSealGrade("asset", "FORT3", "perennial"),
  /** Nota de setor com um segmento de fora: o que ela cobre e para onde cada volta leva. */
  "nota-do-setor": () => {
    setSealGrade("sector", "Financeiro", "intermediate");
    setSealGrade("segment", "Financeiro|Intermediários Financeiros|Bancos", "perennial");
  },
  /** Quem deu nota a todos os setores antes de haver calculada: todas elas cobertas. */
  "todos-os-setores": gradeEverySector,
  /** Nada falta: os FIIs e a empresa sem classificação com a nota da pessoa. */
  "fiis-com-nota": () => {
    gradeEveryFundSegment();
    setSealGrade("asset", "SOLO3", "intermediate");
  },
  /** Os balanços de todos os anos ainda não chegaram: nenhuma ação tem a calculada. */
  "estabilidade-nao-lida": () => setSealScenario("stability-not-read"),
  /** O servidor ainda não calculou nenhum selo. */
  calculo: () => setSealScenario("pending"),
  /** Nenhum dado público chegou: os critérios ficam sem dado. */
  "sem-dado": () => setSealScenario("no-data"),
  /** Os selos e os ajustes não chegam nunca (os esqueletos). */
  carregando: () => undefined,
  /** A leitura dos selos e a dos ajustes falham. */
  erro: () => failSeal({ read: true, settings: true }),
  /** Só a leitura dos selos falha: os ajustes abrem sem os ativos da pessoa. */
  "erro-nos-ativos": () => failSeal({ read: true }),
  /** A gravação demora e falha: "Gravando…", a volta do controle e "Tentar de novo". */
  "erro-ao-gravar": () => failSeal({ save: true }),
  /** O tag along declarado, um caso por endereço (`tag-along-7`), sempre em HOLD4. */
  ...TAG_ALONG_SCENARIOS,
};

let scenario: string | null = null;

/** O estado pedido no endereço (`?selo=…` depois da rota), se existe. */
export function sealScenarioOf(hash: string): string | null {
  const at = hash.indexOf("?");
  const wanted = at === -1 ? null : new URLSearchParams(hash.slice(at)).get("selo");
  return wanted !== null && wanted in SCENARIOS ? wanted : null;
}

/** Troca o estado quando o endereço pede outro; sem pedido, o de agora fica (as notas dadas também). Devolve se trocou. */
export function syncSealScenario(hash: string): boolean {
  const wanted = sealScenarioOf(hash);
  if (wanted === null || wanted === scenario) return false;
  scenario = wanted;
  resetSeal();
  SCENARIOS[wanted]?.();
  return true;
}

/** Confere o endereço e deixa o pedido seguir para o banco falso; em "carregando", ele não volta. */
async function follow(): Promise<undefined> {
  syncSealScenario(window.location.hash);
  if (scenario === "carregando") await delay("infinite");
  return undefined;
}

export const demoSealHandlers: HttpHandler[] = [
  http.get("/api/v1/seal/settings", follow),
  http.get("/api/v1/seals/:symbol", follow),
  http.post("/api/v1/seals", follow),
  http.patch("/api/v1/seal/settings", async () => {
    syncSealScenario(window.location.hash);
    if (scenario === "erro-ao-gravar") await delay(900);
    return undefined;
  }),
  // O Rastreador traz o selo na linha: o mesmo cenário vale para ele.
  http.post("/api/v1/market/screen", () => {
    syncSealScenario(window.location.hash);
    return undefined;
  }),
];
