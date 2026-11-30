// Espelho de `GET /api/v1/portfolios` (docs/api.md § Carteiras). Criar,
// renomear, reordenar e arquivar entram com a versão de contração do banco
// (0046): o que vem marcado como SUPOSIÇÃO é o desenho do plano
// (onda5-carteiras-plano.md), e quem fizer a contração acerta o nome se sair
// diferente. O titular do IR de uma carteira não passa por aqui: é
// `PUT /portfolios/{pid}/tax/taxpayer` (`taxpayersTypes.ts`).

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
   * SUPOSIÇÃO: `true` quando `POST /portfolios` e `PATCH /portfolios/{id}`
   * existem (os dois entram com a contração). Hoje o servidor não manda o campo,
   * e a ausência vale `false`: "Nova carteira", renomear, reordenar e arquivar
   * dizem que chegam em seguida, sem fingir que funcionam.
   */
  can_create?: boolean;
};

/** SUPOSIÇÃO: `POST /portfolios` (versão de contração). */
export type CreatePortfolioRequest = { name: string };

/**
 * SUPOSIÇÃO: `PATCH /portfolios/{id}` (rota da pessoa, sem prefixo: o caminho
 * sem resto não é prefixo de carteira). Só o que veio muda; `archived` não
 * vale para a carteira 1.
 */
export type UpdatePortfolioRequest = {
  name?: string;
  position?: number;
  archived?: boolean;
};
