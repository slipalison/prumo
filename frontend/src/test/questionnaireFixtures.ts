import type {
  AssetClass,
  AssetQuestionnaire,
  ChecklistQuestion,
  Checklists,
  EtfChecklistKind,
  EtfEvidence,
  EtfType,
  EtfVenue,
  QuestionnaireKind,
} from "../api/types";

/*
 * O questionário de ETF no servidor falso (testes e demonstração), como o de
 * verdade resolve (docs/questionario-etf.md § "Qual questionário"): a escolha
 * da pessoa vence; o ETF com resposta no de empresas fica nele (congelado),
 * com o aviso; o ETF sem resposta nasce no de ETF; o resto, o da classe.
 */

/** O que o servidor falso sabe do ETF (a lista da B3, o Yahoo). */
export type StoredEtf = {
  venue: EtfVenue;
  evidence: EtfEvidence;
  fund_name?: string;
  suggested: EtfType;
  /** O emprestado da carteira da CVM (só ETF da B3). */
  lending?: { share: number; reference: string };
};

const q = (id: string, position: number, prompt: string, auto_rule: string | null = null): ChecklistQuestion => ({
  id,
  position,
  prompt,
  auto_rule,
});

/** As perguntas padrão de ETF (os textos do servidor, `domain/defaults.rs`). */
export function defaultEtfChecklists(): Record<EtfChecklistKind, ChecklistQuestion[]> {
  return {
    etf_core: [
      q("e1", 1, "A taxa total é de no máximo 0,50% ao ano?", "etf_fee_max"),
      q("e2", 2, "Nos últimos 12 meses, o ETF ficou no máximo 1 p.p. atrás do índice?", "etf_tracking_12m"),
      q("e3", 3, "O patrimônio passa de R$ 100 milhões (no ETF dos EUA, US$ 100 milhões)?", "etf_net_assets_min"),
      q("e4", 4, "Negocia há pelo menos 3 anos?", "etf_age_min"),
      q("e5", 5, "O volume médio dos últimos 30 pregões passa de R$ 1 milhão?", "etf_volume_30d_min"),
      q("e6", 6, "A forma de tratar os proventos (acumular ou distribuir) é a que você quer?"),
    ],
    etf_broad: [
      q("ea1", 1, "A carteira tem pelo menos 50 ativos?", "etf_holdings_min"),
      q("ea2", 2, "O maior ativo pesa no máximo 20%?", "etf_top_weight_max"),
      q("ea3", 3, "Os 10 maiores somam no máximo 50%?", "etf_top10_max"),
    ],
    etf_sector: [
      q("eb1", 1, "Você sabe explicar em uma frase por que esse recorte deve render mais ou proteger mais que o índice amplo?"),
      q("eb2", 2, "O índice tem pelo menos 5 anos de vida real, desde o lançamento (sem contar simulação)?"),
      q("eb3", 3, "O maior ativo pesa no máximo 20%?", "etf_top_weight_max"),
      q("eb4", 4, "O giro da carteira foi de no máximo 50% no último ano?", "etf_turnover_max"),
    ],
    etf_fixed_income: [
      q("ec1", 1, "A carteira é só de títulos públicos federais?", "etf_government_only"),
      q("ec2", 2, "O prazo médio da carteira (duration) cabe no seu horizonte?"),
      q("ec3", 3, "O prazo médio de repactuação passa de 720 dias (IR de 15%)?"),
      q("ec4", 4, "O indexador (Selic, IPCA+ ou prefixado) é o que você quer?"),
    ],
    etf_crypto: [
      q("ed1", 1, "Carrega o criptoativo à vista (não contratos futuros)?"),
      q("ed2", 2, "O custodiante dos ativos é nomeado no regulamento?"),
      q("ed3", 3, "Carregar um ativo só ou uma cesta é o que você quer?"),
    ],
    etf_foreign: [q("ex2", 1, "A exposição ao dólar (com ou sem proteção cambial, o hedge) é a que você quer?")],
    etf_feeder: [q("ex1", 1, "Somando a taxa do ETF daqui e a do ETF de fora que ele compra, o custo fica em até 0,60% ao ano?")],
  };
}

const ETF_TYPES: readonly EtfType[] = ["etf_broad", "etf_sector", "etf_fixed_income", "etf_crypto"];

function classKind(assetClass: AssetClass): "stocks" | "real_estate" | null {
  if (assetClass === "br_reits" || assetClass === "us_reits") return "real_estate";
  if (assetClass === "br_stocks" || assetClass === "intl_stocks") return "stocks";
  return null;
}

const abroad = (assetClass: AssetClass) =>
  assetClass === "intl_stocks" || assetClass === "us_reits" || assetClass === "intl_fixed_income";

/** As partes de um questionário, na ordem da tela. */
function partsOf(kind: QuestionnaireKind | null, assetClass: AssetClass, venue: EtfVenue): AssetQuestionnaire["checklists"] {
  if (kind === null) return [];
  if (kind === "stocks" || kind === "real_estate") return [kind];
  const parts: AssetQuestionnaire["checklists"] = ["etf_core", kind];
  if (abroad(assetClass)) {
    parts.push("etf_foreign");
    if (venue !== "us") parts.push("etf_feeder");
  }
  return parts;
}

type Resolvable = {
  asset_class: AssetClass;
  answers: Record<string, boolean>;
  listed_on_b3?: boolean;
  etf?: StoredEtf;
  questionnaire_choice?: QuestionnaireKind;
};

/** O questionário do ativo, como o servidor resolve. */
export function resolveQuestionnaire(stored: Resolvable, checklists: Checklists): AssetQuestionnaire {
  const own = classKind(stored.asset_class);
  const venue: EtfVenue = stored.etf?.venue ?? (stored.listed_on_b3 === false && abroad(stored.asset_class) ? "us" : "b3");
  const classIds = new Set((own ? checklists[own] : []).map((x) => x.id));
  const answeredClass = Object.keys(stored.answers).some((id) => classIds.has(id));
  const choice = stored.questionnaire_choice;
  let kind: QuestionnaireKind | null;
  let why: AssetQuestionnaire["why"];
  if (choice && (ETF_TYPES as readonly string[]).includes(choice)) {
    kind = choice;
    why = "chosen";
  } else if (choice && own) {
    kind = own;
    why = "chosen";
  } else if (!stored.etf) {
    kind = own;
    why = "class";
  } else if (answeredClass && own) {
    kind = own;
    why = "frozen";
  } else {
    kind = stored.etf.suggested;
    why = "etf";
  }
  return {
    kind,
    checklists: partsOf(kind, stored.asset_class, venue),
    why,
    chosen: choice ?? null,
    etf: stored.etf
      ? { venue: stored.etf.venue, evidence: stored.etf.evidence, fund_name: stored.etf.fund_name ?? null, suggested: stored.etf.suggested }
      : null,
    venue,
    options: [...(own ? [own] : []), ...ETF_TYPES],
    offer: why === "frozen",
    lending: stored.etf?.lending ?? null,
  };
}

/** As perguntas do questionário. */
export function questionsIn(questionnaire: AssetQuestionnaire, checklists: Checklists): ChecklistQuestion[] {
  return questionnaire.checklists.flatMap((c) => checklists[c] ?? []);
}

/** O mesmo ativo com outro questionário escolhido (a prévia da troca). */
export function withChoice<T extends Resolvable>(stored: T, kind: QuestionnaireKind): T {
  return { ...stored, questionnaire_choice: kind };
}
