import type {
  CompanyProfile,
  CompanySituation,
  FundProfile,
  ListingSegmentCode,
  ProfileSource,
  ProfileSourceName,
  SourceStatus,
  UsCompanyProfile,
} from "../../api/assetProfileTypes";
import { FUND_TYPE_LABEL } from "../../lib/ceilingText";
import { isoDay, MONTH_NAMES } from "../../lib/dates";
import { joinNames } from "../../lib/format";

/*
 * Os textos de "A empresa" e "O fundo" (o desenho do designer, ativo/designer.md
 * § 1.3, 1.4 e 1.6): funções puras, testadas. Nenhuma frase julga a empresa:
 * dizem que regras valem e de onde veio cada fato. O painel só fala da empresa
 * quando a fonte foi lida; sem leitura, ele fala da leitura.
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

/* ---------- O que a fonte não diz e o que ainda não foi lido ---------- */

/** De quem é a página: a companhia da B3, o FII ou a empresa dos EUA. */
export type ProfileKind = "company" | "fund" | "us";

type NoticeInput = { symbol: string; kind: ProfileKind; sources: readonly ProfileSource[] };

type SourceWords = { subject: string; at: string; by: string; of: string };

const CVM_WORDS: SourceWords = { subject: "A CVM", at: "na CVM", by: "pela CVM", of: "da CVM" };

/** Como cada fonte entra nas frases. */
const SOURCE_WORDS: Record<ProfileSourceName, SourceWords> = {
  b3: { subject: "A B3", at: "na B3", by: "pela B3", of: "da B3" },
  cvm: CVM_WORDS,
  cvm_fund: CVM_WORDS,
  sec: { subject: "A SEC", at: "na SEC", by: "pela SEC", of: "da SEC" },
  yahoo: { subject: "O Yahoo Finance", at: "no Yahoo Finance", by: "pelo Yahoo Finance", of: "do Yahoo Finance" },
};

/** O estado de uma fonte; `undefined` se ela não veio na resposta. */
function statusOf(sources: readonly ProfileSource[], name: ProfileSourceName): SourceStatus | undefined {
  return sources.find((source) => source.name === name)?.status;
}

/** Só a fonte que respondeu autoriza falar da empresa; estado desconhecido ou fonte que não veio, não. */
export function sourceRead(sources: readonly ProfileSource[], name: ProfileSourceName): boolean {
  const status = statusOf(sources, name);
  return status === "found" || status === "missing";
}

/**
 * O texto do fato vazio, completo sozinho: "Não informado pela B3" só com a
 * fonte lida; sem leitura, "Não lido na B3" ou "Ainda não lido na B3". Com duas
 * fontes, vale a primeira que não foi lida. O porquê é do aviso (`noticeText`).
 */
export function emptyFactText(sources: readonly ProfileSource[], ...names: ProfileSourceName[]): string {
  const unread = names.find((name) => !sourceRead(sources, name));
  if (unread === undefined) return `Não informado ${names.map((name) => SOURCE_WORDS[name].by).join(" nem ")}`;
  const verb = statusOf(sources, unread) === "pending" ? "Ainda não lido" : "Não lido";
  return `${verb} ${SOURCE_WORDS[unread].at}`;
}

/** Sem outro código: só a B3 lida diz que não há nenhum. */
export function noOtherCodesText(sources: readonly ProfileSource[]): string {
  return statusOf(sources, "b3") === "found" ? "Nenhum outro código na B3" : emptyFactText(sources, "b3");
}

/** Sem descrição nos EUA: o Yahoo é a reserva da SEC, então só vale com as duas lidas. */
export function noDescriptionText(sources: readonly ProfileSource[]): string {
  return sourceRead(sources, "sec") && sourceRead(sources, "yahoo")
    ? "Sem descrição na SEC nem no Yahoo Finance"
    : emptyFactText(sources, "sec", "yahoo");
}

/** O informe não tem a coluna do gestor (a CVM o publica em outro cadastro, que o Prumo não lê). */
export const NO_MANAGER_TEXT = "O informe mensal da CVM não traz o gestor";

/**
 * A fonte da CVM que responde pelos fatos do FII. As duas são o mesmo
 * documento, e sem o informe achado o servidor não tem o CNPJ para procurar a
 * parte cadastral, que fica `pending` para sempre: aí quem diz é o informe.
 */
export function fundSource(sources: readonly ProfileSource[]): "cvm" | "cvm_fund" {
  return statusOf(sources, "cvm") === "found" ? "cvm_fund" : "cvm";
}

/** As fontes de cada página, na ordem do aviso. */
function noticeSources(kind: ProfileKind, sources: readonly ProfileSource[]): ProfileSourceName[] {
  if (kind === "us") return ["sec", "yahoo"];
  return ["b3", kind === "fund" ? fundSource(sources) : "cvm"];
}

/** As leituras que a própria página pede ao abrir; a CVM chega pela rodada diária. */
const ASKED: Record<ProfileKind, readonly ProfileSourceName[]> = { company: ["b3"], fund: [], us: ["sec", "yahoo"] };

/**
 * O ritmo da nova tentativa depois de uma falha: 1 hora na B3 e no Yahoo
 * (`RETRY_AFTER` em `backend/src/profiles/mod.rs`). A SEC e o informe da CVM
 * esperam outro tempo: sem ritmo no texto.
 */
const RETRY_RHYTHM: Partial<Record<ProfileSourceName, string>> = { b3: ", de hora em hora", yahoo: ", de hora em hora" };

/** O que se lê de cada fonte ("o cadastro de FORT3 na B3") e o nome da leitura ("da B3"). */
type Reading = { article: "o" | "a"; what: string; of: string };

function readingOf(name: ProfileSourceName, symbol: string, kind: ProfileKind): Reading {
  if (name === "cvm_fund") {
    return { article: "a", what: "parte cadastral do informe mensal da CVM", of: "da parte cadastral do informe mensal da CVM" };
  }
  if (name === "cvm" && kind === "fund") {
    return { article: "o", what: `informe mensal da CVM de ${symbol}`, of: "do informe mensal da CVM" };
  }
  const { at, of } = SOURCE_WORDS[name];
  return { article: "o", what: `cadastro de ${symbol} ${at}`, of };
}

/** O porquê de uma fonte sem leitura e o que acontece em seguida. */
function unreadText(name: ProfileSourceName, { symbol, kind, sources }: NoticeInput): string {
  const { article, what, of } = readingOf(name, symbol, kind);
  switch (statusOf(sources, name)) {
    case "disabled":
      return `A leitura ${of} está desligada neste servidor.`;
    case "failed":
      return `A leitura d${article} ${what} falhou. O Prumo tenta de novo sozinho${RETRY_RHYTHM[name] ?? ""}.`;
    default:
      return `${article.toUpperCase()} ${what} ainda não foi lid${article}.`;
  }
}

const isSearching = (name: ProfileSourceName, { kind, sources }: NoticeInput) => ASKED[kind].includes(name) && statusOf(sources, name) === "pending";

/**
 * A espera das leituras que a página pediu, só com as fontes que faltam. "Até
 * dois minutos" vale no dia normal e no lento da B3; a página espera um pouco
 * mais (`PROFILE_POLLS`), para a fila.
 */
export function searchingText(input: NoticeInput): string {
  const places = ASKED[input.kind].filter((name) => isSearching(name, input)).map((name) => SOURCE_WORDS[name].at);
  return `Buscando o cadastro de ${input.symbol} ${joinNames(places)}; costuma aparecer em até dois minutos.`;
}

/** O aviso de uma fonte que respondeu; `null` quando o texto dos fatos basta. */
function readText(name: ProfileSourceName, { symbol, sources }: NoticeInput, secDisabled: boolean): string | null {
  const status = statusOf(sources, name);
  if (name === "b3" && status === "missing" && statusOf(sources, "cvm") === "found") {
    return `A B3 não tem o cadastro de ${symbol}; os dados abaixo vêm da CVM.`;
  }
  if (name === "sec" && status === "found" && secDisabled) {
    return "A leitura da SEC está desligada neste servidor: o cadastro abaixo é o da última leitura.";
  }
  return null;
}

/**
 * O aviso do topo do painel com os fatos à vista: uma frase por fonte sem
 * leitura, o porquê dito uma vez. `waiting` enquanto a página espera a leitura
 * que pediu. `null` sem nada a dizer.
 */
export function noticeText(input: NoticeInput & { waiting: boolean; secDisabled?: boolean }): string | null {
  const phrases = noticeSources(input.kind, input.sources).map((name) => {
    if (sourceRead(input.sources, name)) return readText(name, input, input.secDisabled ?? false);
    return input.waiting && isSearching(name, input) ? searchingText(input) : unreadText(name, input);
  });
  // A SEC e o Yahoo pendentes dão a mesma frase, que já cita as duas: uma vez só.
  const once = new Set(phrases.filter((phrase): phrase is string => phrase !== null));
  return once.size > 0 ? [...once].join(" ") : null;
}

/** Nenhuma fonte achada: "Sem cadastro" só se todas responderam; senão, o que se sabe e o que falta ler. */
export function unavailableText(input: NoticeInput): string {
  const names = noticeSources(input.kind, input.sources);
  const missing = names.filter((name) => statusOf(input.sources, name) === "missing");
  if (missing.length === names.length) {
    return `Sem cadastro de ${input.symbol} ${names.map((name) => SOURCE_WORDS[name].at).join(" nem ")}.`;
  }
  const unread = names.filter((name) => !sourceRead(input.sources, name));
  return [
    ...missing.map((name) => `${SOURCE_WORDS[name].subject} não tem o cadastro de ${input.symbol}.`),
    ...unread.map((name) => unreadText(name, input)),
  ].join(" ");
}

export const loadingText = (symbol: string) => `Carregando o cadastro de ${symbol}`;
export const errorText = (symbol: string) => `Não consegui ler o cadastro de ${symbol} agora.`;

/* ---------- As fontes, no rodapé ---------- */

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

/** A linha acima da descrição: de onde ela veio e em que língua; da SEC, só o que uma leitura dela mostrou. */
export function descriptionSourceText(description: NonNullable<UsCompanyProfile["description"]>, secRead: boolean): string | null {
  if (description.source === "sec") return null;
  const language = description.language === "en" ? ", em inglês" : "";
  const absent = secRead ? " (a SEC não traz descrição)" : "";
  return `Descrição do Yahoo Finance${language}${absent}.`;
}
