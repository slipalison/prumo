import type { AutoAnswer } from "../../api/autoAnswersTypes";
import type {
  Asset,
  AssetQuestionnaire,
  ChecklistKind,
  ChecklistQuestion,
  Checklists,
  EtfEvidence,
  EtfType,
  EtfVenue,
  QuestionnaireKind,
} from "../../api/types";
import { CLASS_META } from "../../lib/assetClasses";
import { effectiveAnswer, type Answer, type AutoAnswers } from "../../lib/score";

/*
 * O questionário de ETF na tela (docs/questionario-etf.md): o nome de cada
 * tipo e de cada parte, por que o ativo recebe aquele questionário, onde achar
 * cada número e o que a regra do ETF garante. O Prumo informa, não recomenda:
 * nada de "bom", "ruim" ou "compre".
 */

export const ETF_TYPES: readonly EtfType[] = ["etf_broad", "etf_sector", "etf_fixed_income", "etf_crypto"];

export const QUESTIONNAIRE_LABEL: Record<QuestionnaireKind, string> = {
  stocks: "Empresas",
  real_estate: "Imóveis",
  etf_broad: "ETF de índice amplo",
  etf_sector: "ETF setorial, de fator ou temático",
  etf_fixed_income: "ETF de renda fixa",
  etf_crypto: "ETF de cripto",
};

/** Uma frase do que cada tipo cobre (a escolha em "Trocar tipo"). */
export const QUESTIONNAIRE_HINT: Record<QuestionnaireKind, string> = {
  stocks: "O checklist de empresas: lucro, dívida, controle, proventos.",
  real_estate: "O checklist de imóveis: vacância, P/VP, imóveis, renda.",
  etf_broad: "Ibovespa, S&P 500, mercado total: o núcleo e a concentração da carteira.",
  etf_sector: "Um setor, um fator (dividendos, small caps, valor) ou um tema: o núcleo e o porquê do recorte.",
  etf_fixed_income: "Títulos públicos ou crédito: o núcleo, o prazo e o imposto pela repactuação.",
  etf_crypto: "Bitcoin ou uma cesta de criptoativos: o núcleo, a custódia e o que ele carrega.",
};

/** O nome de cada checklist (Ajustes › Critérios). */
export const CHECKLIST_PART_LABEL: Record<ChecklistKind, string> = {
  stocks: "Ações",
  real_estate: "Imobiliário",
  etf_core: "Núcleo: todo ETF",
  etf_broad: "Bloco A: índice amplo",
  etf_sector: "Bloco B: setorial, fator ou tema",
  etf_fixed_income: "Bloco C: renda fixa",
  etf_crypto: "Bloco D: cripto",
  etf_foreign: "Complemento internacional: o câmbio",
  etf_feeder: "Complemento internacional: o custo em cascata",
};

/** Em que ETF cada parte entra (Ajustes › Critérios). */
export const CHECKLIST_PART_SCOPE: Partial<Record<ChecklistKind, string>> = {
  etf_core: "Entra em todo ETF, de qualquer tipo.",
  etf_broad: "Soma ao núcleo no ETF de índice amplo.",
  etf_sector: "Soma ao núcleo no ETF setorial, de fator ou temático.",
  etf_fixed_income: "Soma ao núcleo no ETF de renda fixa.",
  etf_crypto: "Soma ao núcleo no ETF de cripto.",
  etf_foreign: "Soma em todo ETF de exposição de fora (Ações Internacionais, REITs, Renda Fixa Internacional).",
  etf_feeder: "Soma no ETF da B3 de índice de fora e no BDR de ETF, que compram um ETF de fora.",
};

export const ETF_CHECKLISTS: readonly ChecklistKind[] = [
  "etf_core",
  "etf_broad",
  "etf_sector",
  "etf_fixed_income",
  "etf_crypto",
  "etf_foreign",
  "etf_feeder",
];

export const VENUE_LABEL: Record<EtfVenue, string> = {
  b3: "ETF da B3",
  bdr: "BDR de ETF",
  us: "ETF dos EUA",
};

const EVIDENCE_TEXT: Record<EtfEvidence, string> = {
  b3_list: "está na lista de ETFs da B3",
  b3_list_fixed_income: "está na lista de ETFs de renda fixa da B3",
  tax_instrument: "o instrumento do imposto dele é ETF",
  index_fund_name: "o nome diz fundo de índice ou ETF",
  listed_outside_stocks: "é renda fixa negociada na B3, o que só um ETF é",
  bdr_code: "é BDR com código 39, o BDR de ETF",
  yahoo_etf: "o Yahoo Finance diz que é ETF",
};

/** O questionário do ativo; de servidor de antes do ETF, o da classe. */
export function questionnaireOf(asset: Asset): AssetQuestionnaire {
  if (asset.questionnaire) return asset.questionnaire;
  const checklist = CLASS_META[asset.asset_class].checklist;
  return {
    kind: checklist,
    checklists: checklist ? [checklist] : [],
    why: "class",
    chosen: null,
    etf: null,
    venue: "b3",
    options: checklist ? [checklist] : [],
    offer: false,
    lending: null,
  };
}

export function isEtfKind(kind: QuestionnaireKind | null): kind is EtfType {
  return kind !== null && (ETF_TYPES as readonly string[]).includes(kind);
}

/** As perguntas do questionário do ativo, na ordem das partes. */
export function questionsOf(q: AssetQuestionnaire, checklists: Checklists): ChecklistQuestion[] {
  return q.checklists.flatMap((c) => checklists[c] ?? []);
}

/** "Escolhido porque…": o tipo e o motivo, em uma frase. */
export function whyText(q: AssetQuestionnaire): string {
  const kind = q.kind ? QUESTIONNAIRE_LABEL[q.kind] : "sem questionário";
  switch (q.why) {
    case "chosen":
      return `${kind}: você escolheu este tipo.`;
    case "frozen":
      return `${kind}: o Prumo reconhece este ativo como ETF (${EVIDENCE_TEXT[q.etf?.evidence ?? "index_fund_name"]}), mas ele fica no de empresas porque você já respondeu lá.`;
    case "etf":
      return `${kind}: ${EVIDENCE_TEXT[q.etf?.evidence ?? "index_fund_name"]}.`;
    default:
      return `${kind}: o questionário da classe.`;
  }
}

/** As duas camadas da tela: o veículo e o custo (núcleo e custo em cascata) e o que ele carrega (bloco e câmbio). */
export function layersOf(q: AssetQuestionnaire): { vehicle: ChecklistKind[]; holdings: ChecklistKind[] } {
  const vehicle = q.checklists.filter((c) => c === "etf_core" || c === "etf_feeder");
  const holdings = q.checklists.filter((c) => c !== "etf_core" && c !== "etf_feeder");
  return { vehicle, holdings };
}

/** O que a pergunta mede e como ler a resposta ("Como ler"), pela regra. */
type Reading = { measures: string; read: string; where: string };

const BY_RULE: Record<string, Reading> = {
  etf_fee_max: {
    measures: "Quanto o fundo cobra por ano, tudo somado, em porcentagem do patrimônio.",
    read: "0,50% ao ano tira R$ 5 de cada R$ 1.000 por ano, direto do preço da cota.",
    where: "Na B3, a lâmina e o regulamento do fundo no site da gestora; nos EUA, o prospecto (expense ratio).",
  },
  etf_tracking_12m: {
    measures: "Quanto o ETF rendeu a menos que o índice que ele copia, em 12 meses.",
    read: "Até 1 p.p. atrás: o índice subiu 10% e o ETF pelo menos 9%; a taxa é a maior parte dessa diferença.",
    where: "O relatório mensal da gestora compara o ETF com o índice; nos EUA, o prospecto (performance).",
  },
  etf_net_assets_min: {
    measures: "O tamanho do fundo: tudo o que ele tem, menos o que deve.",
    read: "Acima de R$ 100 milhões: fundo pequeno pode ser encerrado pelo gestor e devolver o dinheiro numa hora ruim.",
    where: "Na B3, o informe diário do fundo na CVM ou a lâmina; nos EUA, a página do ETF (net assets).",
  },
  etf_age_min: {
    measures: "Há quanto tempo o ETF negocia na bolsa.",
    read: "3 anos ou mais: há histórico para ver como ele acompanhou o índice em altas e quedas.",
    where: "Na B3, a data de início na lâmina; nos EUA, o primeiro pregão (inception date) na página do ETF.",
  },
  etf_volume_30d_min: {
    measures: "Quanto se negocia por dia, em média, nos últimos 30 pregões.",
    read: "Acima de R$ 1 milhão por dia: comprar e vender sai perto do valor da cota, com pouca diferença de preço.",
    where: "O volume diário da B3 (o Prumo lê o arquivo de cada pregão); nos EUA, o volume no Yahoo Finance vezes o dólar.",
  },
  etf_holdings_min: {
    measures: "Quantos ativos diferentes o ETF tem na carteira.",
    read: "50 ou mais: o resultado de uma empresa só pesa pouco no todo.",
    where: "A carteira do dia no site da gestora (a CVM obriga a divulgar) ou a composição mensal (CDA) na CVM.",
  },
  etf_top_weight_max: {
    measures: "Quanto pesa o maior ativo da carteira.",
    read: "Até 20%: uma empresa só não decide sozinha o resultado do ETF.",
    where: "A carteira do dia no site da gestora; nos EUA, a página do ETF (holdings) ou o relatório da carteira à SEC.",
  },
  etf_top10_max: {
    measures: "Quanto os 10 maiores ativos somam.",
    read: "Até 50%: o ETF não depende de poucas empresas.",
    where: "A carteira do dia no site da gestora; nos EUA, a página do ETF (top 10 holdings).",
  },
  etf_turnover_max: {
    measures: "Quanto da carteira foi trocado no último ano.",
    read: "Até 50%: o índice muda pouco, e trocar menos custa menos em corretagem e imposto dentro do fundo.",
    where: "Nos EUA, o prospecto ou o relatório anual (turnover); na B3, compare a carteira de hoje com a de um ano atrás.",
  },
  etf_government_only: {
    measures: "Se a carteira tem só títulos do Tesouro Nacional.",
    read: "Sim: o risco de calote é o do governo federal, sem crédito privado.",
    where: "O regulamento (a política de investimento) e a carteira do dia no site da gestora.",
  },
};

/** "Onde achar" das perguntas sem regra, pelo texto padrão. */
const BY_PROMPT: Record<string, string> = {
  "A forma de tratar os proventos (acumular ou distribuir) é a que você quer?":
    "O regulamento diz se o ETF reinveste os proventos na cota ou distribui; na B3, distribuir paga 15% de IR na fonte.",
  "Você sabe explicar em uma frase por que esse recorte deve render mais ou proteger mais que o índice amplo?":
    "A metodologia do índice, no site do provedor dele (B3, S&P, MSCI): diz o que entra, o que sai e por quê.",
  "O índice tem pelo menos 5 anos de vida real, desde o lançamento (sem contar simulação)?":
    "A data de lançamento na metodologia do índice; o histórico simulado antes dela (backtest) não conta.",
  "O prazo médio da carteira (duration) cabe no seu horizonte?":
    "A lâmina ou o relatório mensal traz a duration; compare com quando você vai precisar do dinheiro.",
  "O prazo médio de repactuação passa de 720 dias (IR de 15%)?":
    "O regulamento diz a meta de prazo; o administrador informa o prazo médio, que define o IR na venda.",
  "O indexador (Selic, IPCA+ ou prefixado) é o que você quer?": "O nome do índice diz: IMA-B é IPCA+, IRF-M é prefixado, LFT é Selic.",
  "Carrega o criptoativo à vista (não contratos futuros)?":
    "O regulamento, na política de investimento: à vista é o próprio criptoativo; futuros rolam contratos e custam a rolagem.",
  "O custodiante dos ativos é nomeado no regulamento?": "O regulamento nomeia o custodiante das chaves; a lâmina às vezes também.",
  "Carregar um ativo só ou uma cesta é o que você quer?": "A metodologia do índice: um criptoativo só ou uma cesta com pesos e rebalanceamento.",
  "A exposição ao dólar (com ou sem proteção cambial, o hedge) é a que você quer?":
    "O nome e o regulamento dizem se há hedge cambial; sem ele, a cota sobe e desce também com o dólar.",
  "Somando a taxa do ETF daqui e a do ETF de fora que ele compra, o custo fica em até 0,60% ao ano?":
    "O regulamento daqui diz qual ETF de fora ele compra; some a taxa dele (no prospecto lá fora) à daqui.",
};

/** O que a pergunta mede, como ler e onde achar; `null` para pergunta própria da pessoa. */
export function readingOf(q: ChecklistQuestion): Reading | null {
  const byRule = q.auto_rule ? BY_RULE[q.auto_rule] : undefined;
  if (byRule) return byRule;
  const where = BY_PROMPT[q.prompt];
  return where ? { measures: "", read: "", where } : null;
}

/** "Seu número": o fato principal da automática, já formatado por quem chama; `null` sem número. */
export function keyFact(auto: AutoAnswer | undefined) {
  return auto?.evidence.facts.find((f) => f.key) ?? null;
}

/** Uma garantia da regra, com a fonte. */
export type Guarantee = { text: string; source: string; url?: string };

const CVM_175_V = "https://conteudo.cvm.gov.br/export/sites/cvm/legislacao/resolucoes/anexos/100/resol175consolid_Anexo05.pdf";
const IRS_ESTATE =
  "https://www.irs.gov/businesses/small-businesses-self-employed/estate-tax-for-nonresidents-not-citizens-of-the-united-states";
const IRS_WITHHOLDING = "https://www.irs.gov/individuals/international-taxpayers/tax-treaty-tables";

/**
 * O que a regra garante (fora da nota): na B3, o Anexo V da Resolução CVM 175;
 * o imposto de cada tipo; nos EUA, o domicílio, a retenção e a herança.
 */
export function guaranteesOf(venue: EtfVenue, kind: QuestionnaireKind | null): Guarantee[] {
  if (venue === "us") {
    return [
      {
        text: "É um fundo domiciliado nos EUA, regido pela lei americana (Investment Company Act) e fiscalizado pela SEC.",
        source: "SEC",
      },
      {
        text: "Os dividendos pagos a quem mora no Brasil têm 30% retidos nos EUA: não há tratado entre os dois países.",
        source: "IRS, tabelas de tratados",
        url: IRS_WITHHOLDING,
      },
      {
        text: "Acima de US$ 60 mil em ativos dos EUA, o espólio de quem não é residente lá paga imposto sobre herança americano.",
        source: "IRS, estate tax for nonresidents",
        url: IRS_ESTATE,
      },
      {
        text: "No Brasil, o ganho e os dividendos entram na declaração anual com 15% (Lei 14.754/2023).",
        source: "Lei 14.754/2023",
      },
    ];
  }
  const cvm = (text: string, article: string): Guarantee => ({ text, source: `Resolução CVM 175, Anexo V, ${article}`, url: CVM_175_V });
  const rules: Guarantee[] = [
    cvm("Acompanha um índice com metodologia pública, calculado por um provedor independente da gestora.", "art. 2º"),
    cvm("Não pode ser alavancado, inverso nem sintético: compra de fato os ativos do índice.", "art. 3º"),
    cvm("Pelo menos 95% do patrimônio fica nos ativos do índice (ou em derivativos que o reproduzam).", "art. 41"),
    cvm(
      kind === "etf_fixed_income"
        ? "Se a diferença para o índice passar de 1 p.p. por três meses seguidos (2 p.p. num mês), o gestor tem de explicar e corrigir."
        : "Se a diferença para o índice passar de 2 p.p. por três meses seguidos (4 p.p. num mês), o gestor tem de explicar e corrigir.",
      "art. 27",
    ),
    cvm("A carteira é publicada todo dia no site do fundo, e os fatos relevantes vão à bolsa.", "arts. 31 e 32"),
  ];
  if (venue === "bdr") {
    rules.splice(0, rules.length, {
      text: "É um recibo da B3 que representa cotas de um ETF de fora; as regras do fundo são as do país dele.",
      source: "B3, BDR de ETF",
    });
  }
  rules.push(taxOf(venue, kind));
  return rules;
}

function taxOf(venue: EtfVenue, kind: QuestionnaireKind | null): Guarantee {
  if (venue === "bdr") {
    return { text: "Na venda, 15% sobre o lucro, sem a isenção de R$ 20 mil por mês.", source: "Solução de Consulta Cosit 39/2022" };
  }
  if (kind === "etf_fixed_income") {
    return {
      text: "Na venda, o IR vai pelo prazo médio de repactuação: 25% até 180 dias, 20% até 720, 15% acima disso.",
      source: "Lei 13.043/2014, art. 2º",
    };
  }
  return {
    text: "Na venda, 15% sobre o lucro, sem a isenção de R$ 20 mil por mês; o provento distribuído tem 15% retidos na fonte.",
    source: "IN RFB 1.585/2015, art. 59; Lei 14.754/2023",
  };
}

/** O que o questionário de ETF mede e como ler a nota (o "Como ler" do fim da aba Nota). */
export const ETF_SCORE_HOW = {
  measures: "Quanto o ETF atende aos seus critérios de custo, veículo e cesta, não a qualidade das empresas dentro dele.",
  scale:
    "Cada Sim soma 1 e cada Não tira 1; a nota vira peso (nota + 1) ao lado dos outros ativos da classe, que podem responder outro questionário.",
} as const;

/**
 * "O seu número" do questionário de ETF: "5 Sim, 2 Não, 2 sem resposta: nota 3,
 * peso 4 entre os ativos de Ações Nacionais." Sem resposta nenhuma, sem nota (fora do
 * aporte); nota negativa, peso 0.
 */
export function etfScoreReading(
  answers: Record<string, Answer>,
  questions: readonly ChecklistQuestion[],
  auto: AutoAnswers,
  className: string,
): string {
  let yes = 0;
  let no = 0;
  for (const q of questions) {
    const answer = effectiveAnswer(q.id, answers, auto);
    if (answer === true) yes += 1;
    else if (answer === false) no += 1;
  }
  const blank = questions.length - yes - no;
  const counts = `${yes} Sim, ${no} Não, ${blank} sem resposta`;
  if (yes + no === 0) return `${counts}: sem nota, fora do aporte.`;
  const score = yes - no;
  const weight = Math.max(score + 1, 0);
  return `${counts}: nota ${formatSigned(score)}, peso ${weight} entre os ativos de ${className}.`;
}

function formatSigned(n: number): string {
  return n < 0 ? `−${Math.abs(n)}` : String(n);
}
