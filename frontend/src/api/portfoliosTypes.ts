// Espelho de `GET`/`POST /api/v1/portfolios` e `PATCH /api/v1/portfolios/{id}`
// (docs/api.md § Carteiras): listar, criar, renomear, reordenar, arquivar e o
// titular do IR. Rotas da pessoa, sem prefixo de carteira.

/** Uma carteira da pessoa, como `GET /portfolios` devolve. */
export type PortfolioSummary = {
  id: string;
  name: string;
  /** A ordem da pessoa (1, 2, …). */
  position: number;
  /** A carteira 1: a das rotas sem prefixo; nunca é arquivada. */
  first: boolean;
  /** O titular do IR; `null` = carteira fora do IR. */
  taxpayer_id: string | null;
  /** Arquivada sai de "Todas" e do seletor, mas continua respondendo pelo id. */
  archived: boolean;
};

export type PortfoliosResponse = {
  portfolios: PortfolioSummary[];
  /**
   * `true` quando a pessoa pode criar outra carteira (`POST /portfolios`; o
   * limite é 20). Ausente vale `false`: "Nova carteira" fica desligado com a
   * frase do porquê, sem fingir que funciona.
   */
  can_create?: boolean;
};

/** `POST /portfolios`: a carteira nova entra no fim da ordem e no IR do "Eu". */
export type CreatePortfolioRequest = { name: string };

/**
 * `PATCH /portfolios/{id}` (rota da pessoa, sem prefixo: o caminho sem resto
 * não é prefixo de carteira). Só o que veio muda; `archived` não vale para a
 * carteira 1 (`first_portfolio_not_archivable`); nome repetido dá
 * `portfolio_name_taken`.
 */
export type UpdatePortfolioRequest = {
  name?: string;
  /** A posição nova, a partir de 1 (acima do total, o fim); as outras andam uma casa. */
  position?: number;
  /** O titular do IR (`null` tira do IR); a tela usa `PUT /portfolios/{pid}/tax/taxpayer`, que faz o mesmo. */
  taxpayer_id?: string | null;
  archived?: boolean;
};
