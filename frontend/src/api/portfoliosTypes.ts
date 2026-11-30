// Espelho de `GET /api/v1/portfolios` (docs/api.md § Carteiras) e do que a
// tela de carteiras grava. O que ainda não está no contrato vem marcado como
// SUPOSIÇÃO: é o desenho do plano (onda5-carteiras-plano.md), e quem integra
// acerta o nome se a rota sair diferente.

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
   * SUPOSIÇÃO: `true` quando `POST /portfolios` existe. Hoje o servidor não manda
   * o campo (criar a segunda carteira entra na versão de contração do banco), e
   * a ausência vale `false`: o botão "Nova carteira" diz que a criação chega em
   * seguida, sem fingir que funciona.
   */
  can_create?: boolean;
};

/** SUPOSIÇÃO: `POST /portfolios` (versão de contração). */
export type CreatePortfolioRequest = { name: string };

/**
 * SUPOSIÇÃO: `PATCH /portfolios/{id}` (rota da pessoa, sem prefixo: o caminho
 * sem resto não é prefixo de carteira). Só o que veio muda; `taxpayer_id: null`
 * tira a carteira do IR; `archived` não vale para a carteira 1.
 */
export type UpdatePortfolioRequest = {
  name?: string;
  position?: number;
  taxpayer_id?: string | null;
  archived?: boolean;
};
