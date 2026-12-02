import type { AbroadNotice, AbroadSkipReason, UsIncome } from "../../api/taxAbroadTypes";

/** Os textos do exterior (Lei 14.754/2023, docs/ir.md § 10), com acento. */

export const INCOME_LABEL: Record<UsIncome, string> = {
  stock_dividend: "Dividendo",
  reit_distribution: "Distribuição de REIT",
  treasury_interest: "Juro de Treasury",
};

export const ABROAD_SKIP_TEXT: Record<AbroadSkipReason, string> = {
  missing_ptax: "Falta a PTAX do Banco Central do dia de um negócio: sem ela não há custo em reais. Entra quando a série chegar.",
  unknown_cost: "Saldo inicial sem preço: sem custo não há ganho.",
  ledger_inconsistent: "O livro do ativo não fecha (uma venda passa da posição).",
  transfer_between_taxpayers: "Foi transferido entre carteiras de titulares diferentes: pendente, sem imposto calculado.",
  value_only: "Renda fixa internacional lançada por valor: o Prumo não tem o valor em dólar de cada aplicação e resgate.",
  unclassified_payment: "Provento de amortização ou “outro” de ação ou REIT: o Prumo não sabe se é rendimento.",
};

export const ABROAD_NOTICE_TEXT: Record<AbroadNotice, string> = {
  payment_in_reais:
    "Os proventos estão em reais como você lançou. A lei converte o valor em dólar pela PTAX de venda do dia do pagamento (e o imposto retido, pela de compra): a PTAX do dia vai ao lado de cada um para conferir.",
  opening_at_recorded_rate:
    "O saldo inicial entrou com o câmbio gravado nele (a data dele é a do cadastro, não a da compra): confira o custo em reais com a declaração do ano anterior.",
  adjustment_keeps_cost: "Um ajuste manual mudou a quantidade sem mexer no custo.",
  refundable_withholding:
    "Houve imposto retido sobre juro de Treasury, que é isento nos EUA: ele seria restituível lá e não deduz aqui (Lei 14.754/2023, art. 4º, § 3º). A dedução fica pendente.",
};
