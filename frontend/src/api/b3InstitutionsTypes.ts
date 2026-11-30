// SUPOSIÇÃO (fatia A, importação da B3 pela corretora, resposta 3 do dono):
// `GET /api/v1/imports/b3/institutions` e `PUT /api/v1/imports/b3/institutions`,
// rotas da pessoa (a tabela `portfolio_b3_institutions` é por pessoa e o
// extrato da B3 é do CPF inteiro). Linha de corretora sem ligação pergunta na
// prévia da importação.

export type B3InstitutionLink = {
  /** O nome da corretora como vem na coluna "Instituição" da planilha. */
  institution: string;
  /** A carteira que recebe as linhas dela; `null` = pergunta na prévia. */
  portfolio_id: string | null;
};

export type B3InstitutionsResponse = { institutions: B3InstitutionLink[] };

/** Liga (ou, com `portfolio_id: null`, desliga) uma corretora. */
export type B3InstitutionRequest = B3InstitutionLink;
