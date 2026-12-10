import type { QuestionnaireProgress } from "./answersTypes";
import type { ServerMark } from "./strategyServer";

/** O estado da leitura de um papel da lista (docs/api.md § Lista de estudo). */
export type StudyStatus = "pending" | "ready" | "sec_disabled" | "no_sec_data";

/** O tipo do papel: o ETF pelo tipo do Yahoo; o resto pela classe escolhida. */
export type StudyKind = "stock" | "reit" | "etf";

/** A classe que a pessoa escolhe ao pôr na lista, como no cadastro. */
export type StudyClass = "intl_stocks" | "us_reits";

export type StudyPrice = {
  price: number;
  currency: string;
  /** Em reais pelo câmbio do dia; `null` sem câmbio. */
  price_brl: number | null;
  as_of: string;
};

/** A régua: as perguntas da pessoa ligadas a uma regra automática, e o que o dado público respondeu. */
export type StudyAnswers = {
  checklists: string[];
  rules: number;
  yes: number;
  no: number;
  no_data: number;
  computed_at: string;
};

/** A renda por cota (a mesma conta da carteira, líquida dos 30% retidos nos EUA). */
export type StudyIncome = {
  /** % ao ano pela média de até 5 anos; `null` sem preço em reais. */
  yield_percent: number | null;
  yield_12m_percent: number | null;
  unit_net: number;
  recent_net: number;
  /** As cinco janelas brutas por cota, em reais, da mais nova para a mais velha. */
  windows: Array<number | null>;
  years: number;
  marks: ServerMark[];
  computed_at: string;
};

export type StudyItem = {
  symbol: string;
  asset_class: StudyClass;
  kind: StudyKind;
  name: string | null;
  added_at: string;
  status: StudyStatus;
  in_portfolio: boolean;
  asset_id: string | null;
  /** Fora da carteira: estudar e responder o questionário antes. */
  needs_study: boolean;
  price: StudyPrice | null;
  /** `null`: ainda sem resposta, ou fora da régua. */
  answers: StudyAnswers | null;
  /** `null`: o histórico de proventos ainda não foi lido. */
  income: StudyIncome | null;
  /** O andamento do questionário (o de Seguidos); `null` na carteira; ausente em servidor de antes. */
  questionnaire?: QuestionnaireProgress | null;
};

/** A resposta de pôr na lista: 201 entrou agora; 200 já estava (com a classe trocada se veio outra). */
export type StudyAdded = { symbol: string; asset_class: StudyClass; created: boolean };

export type StudyList = {
  limit: number;
  count: number;
  /** A leitura da SEC está desligada no servidor. */
  sec_disabled: boolean;
  items: StudyItem[];
};
