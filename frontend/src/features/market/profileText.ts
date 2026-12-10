import type {
  CompanyProfile,
  CompanySituation,
  FundProfile,
  ListingSegmentCode,
  ProfileSource,
  ProfileSourceName,
  UsCompanyProfile,
} from "../../api/assetProfileTypes";
import { FUND_TYPE_LABEL } from "../../lib/ceilingText";
import { isoDay, MONTH_NAMES } from "../../lib/dates";
import { joinNames } from "../../lib/format";

/*
 * Os textos de "A empresa" e "O fundo" (o desenho do designer, ativo/designer.md
 * § 1.3, 1.4 e 1.6): funções puras, testadas. Nenhuma frase julga a empresa:
 * dizem que regras valem e de onde veio cada fato.
 */

/** `2026-12-09` ou `2026-12-09T12:00:00Z` → `09/12/2026`, sem fuso (o dia como o servidor manda). */
export const dayText = (iso: string) => isoDay(iso.slice(0, 10), true);

/** A frase à vista sob o nome do segmento (D1.11). */
const LISTING_SENTENCE: Record<ListingSegmentCode, string> = {
  novo_mercado: "Só ações com direito a voto (ON) e tag along de 100%: quem compra o controle paga a todos o mesmo preço por ação.",
  level_2: "Regras parecidas com as do Novo Mercado, mas a empresa pode ter ações preferenciais (PN), que também têm tag along de 100%.",
  level_1: "Compromissos extras de transparência com a B3, como manter ao menos 25% das ações em circulação; pode ter ações sem voto.",
  bovespa_mais: "Segmento de entrada para empresas menores, com regras parecidas com as do Novo Mercado.",
  bovespa_mais_level_2: "Como o Bovespa Mais, mas a empresa pode ter ações preferenciais (PN).",
  basic: "Sem compromisso extra de governança com a B3: valem a lei e as regras da CVM.",
  other: "Segmento informado pela B3.",
};

export function listingSentence(code: ListingSegmentCode): string {
  return LISTING_SENTENCE[code];
}

const CONTROL: Record<NonNullable<CompanyProfile["share_control"]>["kind"], string> = {
  state: "Estatal",
  private: "Privado",
  foreign: "Estrangeiro",
};

/** "Privado", "Estatal, por holding". */
export function controlText(control: NonNullable<CompanyProfile["share_control"]>): string {
  return control.holding ? `${CONTROL[control.kind]}, por holding` : CONTROL[control.kind];
}

/** Texto da CVM em maiúsculas → frase ("EM SITUAÇÃO ESPECIAL" → "Em situação especial"). */
export function sentenceCase(text: string): string {
  const lower = text.trim().toLocaleLowerCase("pt-BR");
  return lower.charAt(0).toLocaleUpperCase("pt-BR") + lower.slice(1);
}

const SITUATION: Partial<Record<CompanySituation, string>> = {
  operational: "Ativa, em fase operacional",
  pre_operational: "Ativa, em fase pré-operacional",
  judicial_recovery: "Ativa, em recuperação judicial",
  extrajudicial_recovery: "Ativa, em recuperação extrajudicial",
  liquidation: "Em liquidação",
  bankrupt: "Falida",
  suspended: "Registro suspenso pela CVM",
  cancelled: "Registro cancelado",
};

/** A situação na CVM em uma frase; fora do mapa, o texto da CVM em frase. `null` sem cadastro na CVM. */
export function situationText(company: Pick<CompanyProfile, "situation" | "cvm_status" | "issuer_status">): string | null {
  if (company.situation === null) return null;
  const known = SITUATION[company.situation];
  if (known) return known;
  const raw = company.issuer_status ?? company.cvm_status;
  return raw ? sentenceCase(raw) : null;
}

/** "Banco Fictício S.A." ou "Ações ON: Banco A · Ações PN: Banco B". `null` sem nenhum. */
export function registrarText(registrar: CompanyProfile["registrar"]): string | null {
  if (!registrar) return null;
  const { common, preferred, same } = registrar;
  if (same || !preferred) return common ?? preferred;
  if (!common) return `Ações PN: ${preferred}`;
  return `Ações ON: ${common} · Ações PN: ${preferred}`;
}

/** Os três níveis da B3 que existem, na ordem. */
export function classificationLevels(classification: CompanyProfile["classification"]): string[] {
  if (!classification) return [];
  const levels = [classification.sector, classification.subsector, classification.segment].filter((level): level is string => !!level);
  // A B3 repete o nível quando o subsetor e o segmento têm o mesmo nome: uma vez só.
  return levels.filter((level, i) => levels.indexOf(level) === i);
}

/** `https://www.forteindustria.com.br/` → `forteindustria.com.br`: o endereço que se lê. */
export function siteLabel(url: string): string {
  try {
    const parsed = new URL(url);
    const host = parsed.hostname.replace(/^www\./, "");
    const path = parsed.pathname === "/" ? "" : parsed.pathname.replace(/\/$/, "");
    return `${host}${path}`;
  } catch {
    return url;
  }
}

/** Quem diz que o fato falta: "Não informado pela B3". */
export function missingText(source: "B3" | "CVM" | "SEC"): string {
  return `Não informado pela ${source}`;
}

const SOURCE_LABEL: Record<ProfileSourceName, string> = {
  b3: "cadastro de companhias da B3",
  cvm: "cadastro de companhias abertas da CVM",
  cvm_fund: "informe mensal da CVM",
  sec: "cadastro da SEC",
  yahoo: "Yahoo Finance",
};

const FUND_SOURCE_LABEL: Partial<Record<ProfileSourceName, string>> = {
  b3: "cadastro de fundos da B3",
  cvm: "informe mensal da CVM",
};

function sourcePiece(source: ProfileSource, fund: boolean): string {
  const label = (fund ? FUND_SOURCE_LABEL[source.name] : undefined) ?? SOURCE_LABEL[source.name];
  if (!source.as_of) return label;
  // O que o Prumo lê ("lido em") e o que a fonte publica com data ("de").
  const when = source.name === "b3" || source.name === "sec" || source.name === "yahoo" ? "lido em" : "de";
  return `${label} (${when} ${dayText(source.as_of)})`;
}

/**
 * O rodapé "Fontes: …" com as fontes que acharam o papel. No FII, o informe
 * mensal aparece uma vez (a parte cadastral e a de números são o mesmo
 * documento). `null` sem nenhuma.
 */
export function sourcesText(sources: readonly ProfileSource[], fund = false): string | null {
  const found = sources.filter((source) => source.status === "found" && !(fund && source.name === "cvm_fund"));
  if (found.length === 0) return null;
  const order: ProfileSourceName[] = fund ? ["cvm", "b3"] : ["b3", "cvm", "sec", "yahoo"];
  const sorted = [...found].sort((a, b) => order.indexOf(a.name) - order.indexOf(b.name));
  return `Fontes: ${joinNames(sorted.map((source) => sourcePiece(source, fund)))}.`;
}

/** Nos EUA, o rodapé diz o que veio de cada fonte (o Yahoo é reserva, sempre rotulado). */
export function usSourcesText(profile: { sources: readonly ProfileSource[]; company: UsCompanyProfile | null }): string | null {
  const sec = profile.sources.find((source) => source.name === "sec" && source.status === "found");
  const yahoo = profile.sources.find((source) => source.name === "yahoo" && source.status === "found");
  const company = profile.company;
  const fromYahoo = company
    ? [company.description?.source === "yahoo" && "descrição", company.employees?.source === "yahoo" && "funcionários", company.website?.source === "yahoo" && "site"].filter(
        (piece): piece is string => typeof piece === "string",
      )
    : [];
  const pieces: string[] = [];
  if (sec) pieces.push(sec.as_of ? `cadastro da SEC (lido em ${dayText(sec.as_of)})` : "cadastro da SEC");
  if (yahoo && fromYahoo.length > 0) {
    const when = yahoo.as_of ? ` (${dayText(yahoo.as_of)})` : "";
    pieces.push(`${joinNames(fromYahoo)} do Yahoo Finance${when}`);
  }
  return pieces.length > 0 ? `Fontes: ${pieces.join("; ")}.` : null;
}

/** O estado da página do cadastro na B3 ou na CVM, quando falta alguma fonte. */
export function b3MissingText(symbol: string, sources: readonly ProfileSource[]): string | null {
  const b3 = sources.find((source) => source.name === "b3");
  const cvm = sources.find((source) => source.name === "cvm");
  if (b3?.status === "missing" && cvm?.status === "found") return `A B3 não tem o cadastro de ${symbol}; os dados abaixo vêm da CVM.`;
  return null;
}

export const pendingText = (symbol: string) => `Buscando o cadastro de ${symbol} na B3 e na CVM; aparece em alguns segundos.`;
export const usPendingText = (symbol: string) => `Buscando o cadastro de ${symbol} na SEC; aparece em até um minuto.`;
export const unavailableText = (symbol: string) => `Sem cadastro de ${symbol} na B3 nem na CVM.`;
export const usUnavailableText = (symbol: string) => `Sem cadastro de ${symbol} na SEC nem no Yahoo Finance.`;
export const errorText = (symbol: string) => `Não consegui ler o cadastro de ${symbol} agora.`;
export const SEC_DISABLED_TEXT = "A leitura da SEC está desligada neste servidor: sem o cadastro oficial. A descrição abaixo é do Yahoo.";

/* ---------- O fundo ---------- */

/** "Tijolo pelo balanço · Segmento declarado: Lajes Corporativas". `null` sem nenhum dos dois. */
export function fundTypeText(fund: Pick<FundProfile, "type_by_balance" | "declared_segment">): string | null {
  const parts = [
    fund.type_by_balance && `${FUND_TYPE_LABEL[fund.type_by_balance]} pelo balanço`,
    fund.declared_segment && `Segmento declarado: ${fund.declared_segment}`,
  ].filter((part): part is string => !!part);
  return parts.length > 0 ? parts.join(" · ") : null;
}

const AUDIENCE: Record<NonNullable<FundProfile["audience"]>["code"], string> = {
  general: "Investidores em geral",
  qualified: "Investidores qualificados",
  professional: "Investidores profissionais",
  other: "",
};

export function audienceText(audience: NonNullable<FundProfile["audience"]>): string {
  return AUDIENCE[audience.code] || sentenceCase(audience.source_text);
}

const MANAGEMENT: Record<NonNullable<FundProfile["management"]>["code"], string> = {
  active: "Ativa",
  passive: "Passiva",
  defined: "Definida",
  other: "",
};

export function managementText(management: NonNullable<FundProfile["management"]>): string {
  return MANAGEMENT[management.code] || sentenceCase(management.source_text);
}

/** "Indeterminado" ou "Até 31/12/2030". */
export function durationText(duration: NonNullable<FundProfile["duration"]>): string | null {
  if (duration.indefinite) return "Indeterminado";
  return duration.until ? `Até ${dayText(duration.until)}` : null;
}

/* ---------- A empresa dos EUA ---------- */

/** `0928` → "setembro" (o mês em que o ano fiscal termina). */
export function fiscalYearText(mmdd: string): string | null {
  const month = Number(mmdd.slice(0, 2));
  return MONTH_NAMES[month - 1] ?? null;
}

const FILER: Array<[RegExp, string]> = [
  [/^large accelerated/i, "Grande emissor"],
  [/^accelerated/i, "Emissor médio"],
  [/^non-accelerated/i, "Emissor menor"],
];

/** "Grande emissor (large accelerated filer)"; outra categoria, o texto da SEC. */
export function filerText(category: string): string {
  const found = FILER.find(([pattern]) => pattern.test(category.trim()));
  return found ? `${found[1]} (${category.trim().toLocaleLowerCase("en-US")})` : category;
}

/** "Exemplo Computer, Inc. (até 2007)". */
export function formerNameText(former: { name: string; until: string | null }): string {
  return former.until ? `${former.name} (até ${former.until.slice(0, 4)})` : former.name;
}

/** "Springfield, IL". */
/** Os estados dos EUA pelo código da SEC (`DE` → Delaware); o que não está aqui sai como veio. */
const US_STATES: Record<string, string> = {
  AL: "Alabama", AK: "Alasca", AZ: "Arizona", AR: "Arkansas", CA: "Califórnia", CO: "Colorado", CT: "Connecticut",
  DE: "Delaware", DC: "Distrito de Colúmbia", FL: "Flórida", GA: "Geórgia", HI: "Havaí", ID: "Idaho", IL: "Illinois",
  IN: "Indiana", IA: "Iowa", KS: "Kansas", KY: "Kentucky", LA: "Luisiana", ME: "Maine", MD: "Maryland",
  MA: "Massachusetts", MI: "Michigan", MN: "Minnesota", MS: "Mississippi", MO: "Missouri", MT: "Montana",
  NE: "Nebraska", NV: "Nevada", NH: "Nova Hampshire", NJ: "Nova Jersey", NM: "Novo México", NY: "Nova York",
  NC: "Carolina do Norte", ND: "Dakota do Norte", OH: "Ohio", OK: "Oklahoma", OR: "Oregon", PA: "Pensilvânia",
  RI: "Rhode Island", SC: "Carolina do Sul", SD: "Dakota do Sul", TN: "Tennessee", TX: "Texas", UT: "Utah",
  VT: "Vermont", VA: "Virgínia", WA: "Washington", WV: "Virgínia Ocidental", WI: "Wisconsin", WY: "Wyoming",
};

/** Onde a empresa foi constituída: o nome do estado pelo código da SEC (`DE` → Delaware). */
export function incorporationText(state: string | null): string | null {
  if (!state) return null;
  return US_STATES[state.toUpperCase()] ?? state;
}

/** A cidade como se lê: a SEC escreve em maiúsculas ("SAN JOSE" → "San Jose"). */
function cityText(city: string): string {
  if (city !== city.toUpperCase()) return city;
  return city.toLowerCase().replace(/(^|[\s-])(\p{L})/gu, (_, before: string, letter: string) => before + letter.toUpperCase());
}

/** A sede: a cidade como se lê e o código do estado ("San Jose, CA"). */
export function locationText(location: UsCompanyProfile["business_location"]): string | null {
  if (!location) return null;
  const parts = [location.city ? cityText(location.city) : null, location.state].filter((part): part is string => !!part);
  return parts.length > 0 ? parts.join(", ") : null;
}

/** A linha acima da descrição: de onde ela veio e em que língua. */
export function descriptionSourceText(description: NonNullable<UsCompanyProfile["description"]>): string | null {
  if (description.source === "sec") return null;
  return description.language === "en"
    ? "Descrição do Yahoo Finance, em inglês (a SEC não traz descrição)."
    : "Descrição do Yahoo Finance (a SEC não traz descrição).";
}
