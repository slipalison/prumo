// Espelho do JSON de docs/api.md § Página do ativo: cadastro e referências de
// preço (`GET /market/assets/{symbol}/profile` e `GET /market/us/{symbol}/profile`).

/** `pending`: a primeira leitura foi pedida agora; `ready`: alguma fonte achou; `unavailable`: nenhuma tem nada. */
export type ProfileStatus = "ready" | "pending" | "unavailable";

/** O estado de cada fonte do cadastro. */
export type SourceStatus = "found" | "missing" | "pending" | "failed" | "disabled";

export type ProfileSourceName = "b3" | "cvm" | "cvm_fund" | "sec" | "yahoo";

export type ProfileSource = {
  name: ProfileSourceName;
  status: SourceStatus;
  /** Quando o dado que veio foi lido (instante); `null` sem dado. */
  as_of: string | null;
};

export type ListingSegmentCode = "novo_mercado" | "level_2" | "level_1" | "bovespa_mais" | "bovespa_mais_level_2" | "basic" | "other";

/** O resumo da situação na CVM (`SIT` + `SIT_EMISSOR`). */
export type CompanySituation =
  | "operational"
  | "pre_operational"
  | "judicial_recovery"
  | "extrajudicial_recovery"
  | "liquidation"
  | "bankrupt"
  | "suspended"
  | "cancelled"
  | "other";

export type ShareControlKind = "state" | "private" | "foreign";

/** A ação e a unit da B3: o cadastro da B3 (`GetDetail`) e o da CVM. Campo sem dado vem `null`. */
export type CompanyProfile = {
  legal_name: string | null;
  trading_name: string | null;
  cnpj: string | null;
  cvm_code: number | null;
  /** A atividade principal, já em frase e com as vírgulas e os acentos consertados no servidor. */
  activity: string | null;
  classification: { sector: string | null; subsector: string | null; segment: string | null } | null;
  listing_segment: { code: ListingSegmentCode; label: string; source_text: string } | null;
  /** O escriturador das ações ON e PN; `same` quando é a mesma instituição. */
  registrar: { common: string | null; preferred: string | null; same: boolean } | null;
  trading_since: string | null;
  constituted_on: string | null;
  share_control: { kind: ShareControlKind; holding: boolean; source_text: string } | null;
  cvm_status: string | null;
  issuer_status: string | null;
  situation: CompanySituation | null;
  /** Só `https://` com domínio válido. */
  website: string | null;
  /** Os outros códigos do emissor na B3, sem o da página. */
  other_codes: Array<{ ticker: string; isin: string | null }>;
};

export type FundTypeByBalance = "brick" | "paper" | "hybrid" | "fund_of_funds";

/** O FII: a lista de fundos da B3 e o informe mensal da CVM. */
export type FundProfile = {
  name: string | null;
  trading_name: string | null;
  cnpj: string | null;
  type_by_balance: FundTypeByBalance | null;
  declared_segment: string | null;
  mandate: string | null;
  management: { code: "active" | "passive" | "defined" | "other"; source_text: string } | null;
  administrator: { name: string; cnpj: string | null } | null;
  /** O gestor: `null` nesta versão (o informe mensal não traz). */
  manager: { name: string; cnpj: string | null } | null;
  shares: { count: number; as_of: string } | null;
  audience: { code: "general" | "qualified" | "professional" | "other"; source_text: string } | null;
  operating_since: string | null;
  duration: { indefinite: boolean; until: string | null } | null;
  website: string | null;
};

export type MarketProfile = {
  symbol: string;
  kind: "company" | "fund";
  status: ProfileStatus;
  company: CompanyProfile | null;
  fund: FundProfile | null;
  sources: ProfileSource[];
};

/** De onde veio um dado dos EUA: a SEC (oficial) ou o Yahoo (reserva). */
export type UsSource = "sec" | "yahoo";

export type UsCompanyProfile = {
  cik: string | null;
  legal_name: string | null;
  sic: string | null;
  sic_description: string | null;
  exchanges: string[];
  state_of_incorporation: string | null;
  business_location: { city: string | null; state: string | null } | null;
  /** `MMDD` (o dia em que o ano fiscal fecha). */
  fiscal_year_end: string | null;
  filer_category: string | null;
  former_names: Array<{ name: string; until: string | null }>;
  website: { url: string; source: UsSource } | null;
  employees: { count: number; source: UsSource; as_of: string | null } | null;
  latest_annual: { form: string; filed: string } | null;
  description: { text: string; source: UsSource; language: "en" | "pt"; as_of: string | null } | null;
};

export type UsProfile = {
  symbol: string;
  status: ProfileStatus;
  sec_disabled: boolean;
  company: UsCompanyProfile | null;
  sources: ProfileSource[];
};
