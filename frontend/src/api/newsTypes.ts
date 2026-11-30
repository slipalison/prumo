// Espelho do JSON de `/news` e `/fii/magic-number` (docs/api.md § Notícias e número mágico).

/** Uma manchete: só título, veículo, data e link (nunca o texto da matéria). */
export type NewsItem = {
  published_at: string;
  /** A manchete, sem o nome do veículo. */
  title: string;
  outlet: string | null;
  /** A matéria, em outro site. */
  url: string;
  /** Os tickers da consulta que a manchete cita. */
  symbols: string[];
};

export type News = {
  /** Quantos dias para trás a resposta olha. */
  days: number;
  /** A busca mais velha entre os tickers; `null` se a fonte nunca foi conferida. */
  updated: string | null;
  items: NewsItem[];
};

/** O que a conta do número mágico de um FII precisa do servidor. */
export type MagicNumberInputs = {
  symbol: string;
  /** A última cotação guardada, em reais. */
  price: number | null;
  price_at: string | null;
  /** O último rendimento por cota do histórico de proventos (bruto, em reais). */
  last_yield: number | null;
  last_yield_ex_date: string | null;
  /** Quantas cotas a pessoa tem; `null` se o ativo não está na carteira dela. */
  owned: number | null;
};
