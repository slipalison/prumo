// Ligações de corretora (docs/api.md § "Ligações de corretora", resposta 3 do
// dono): `GET`/`PUT /api/v1/imports/b3/institutions`, rotas da pessoa (o
// extrato da B3 é do CPF inteiro). Corretora sem ligação pergunta na prévia.

export type B3InstitutionLink = {
  /**
   * A chave da corretora: o nome da coluna "Instituição" sem acento, caixa nem
   * espaço a mais (o `PUT` aceita o nome como vem e grava a chave).
   */
  institution: string;
  /** A carteira que recebe as linhas dela; `null` = pergunta na prévia. */
  portfolio_id: string | null;
};

export type B3InstitutionsResponse = { institutions: B3InstitutionLink[] };

/** Liga (ou troca; com `portfolio_id: null`, desliga) uma corretora. */
export type B3InstitutionRequest = B3InstitutionLink;
