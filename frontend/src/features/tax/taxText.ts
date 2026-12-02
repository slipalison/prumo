import type { Doubt, Instrument, Pool, SkipReason, TaxInstrument } from "../../api/taxTypes";
import { MONTH_NAMES } from "../../lib/dates";

/**
 * O aviso de docs/ir.md, sempre à vista e em uma linha: o que ele é e de quem é
 * a responsabilidade. O resto vai no ⓘ ao lado.
 */
export const DISCLAIMER =
  "É uma estimativa: não substitui o contador nem o informe da corretora. A responsabilidade é de quem declara.";

export const DISCLAIMER_MORE =
  "O Prumo calcula a partir do que você lançou. Não é orientação tributária e não substitui o programa da Receita. Confira cada DARF e cada linha da declaração antes de pagar ou entregar: erro de imposto gera multa e juros.";

export const INSTRUMENT_LABEL: Record<TaxInstrument, string> = {
  stock: "Ação ou unit",
  etf: "ETF de renda variável",
  bdr: "BDR",
  real_estate_fund: "Fundo imobiliário (FII)",
  agribusiness_fund: "Fiagro",
  crypto: "Criptoativo no Brasil",
  unsupported: "Fora do IR do Prumo",
};

/** O que cada escolha muda na conta (sem valor em reais: é regra, não dado). */
export const INSTRUMENT_HINT: Record<TaxInstrument, string> = {
  stock: "15% sobre o lucro; isento no mês em que as vendas de ações somam até 20 mil reais.",
  etf: "15% sobre o lucro, sem a isenção das ações. Vale para o ETF de bitcoin da B3.",
  bdr: "15% sobre o lucro, sem a isenção das ações; o dividendo é rendimento do exterior.",
  real_estate_fund: "20% sobre o lucro da venda; o rendimento mensal é isento.",
  agribusiness_fund: "20% sobre o lucro da venda; prejuízo só compensa com Fiagro.",
  crypto: "Ganho de capital de 15% a 22,5%; isento no mês com vendas até 35 mil reais.",
  unsupported: "Renda fixa, Tesouro, ETF de renda fixa e exterior fora de BDR: o Prumo não calcula.",
};

export const SHORT_INSTRUMENT: Record<Instrument, string> = {
  stock: "Ações",
  etf: "ETF",
  bdr: "BDR",
  real_estate_fund: "FII",
  agribusiness_fund: "Fiagro",
  crypto: "Cripto",
};

export const POOL_LABEL: Record<Pool, string> = {
  common: "Ações, ETF e BDR",
  day_trade: "Day trade",
  real_estate_fund: "FII",
  agribusiness_fund: "Fiagro",
};

export const SKIP_TEXT: Record<SkipReason, string> = {
  unsupported_instrument: "Fora do IR do Prumo (renda fixa, Tesouro, exterior ou ETF de renda fixa): nada deste ativo entra na conta.",
  unknown_opening_cost: "O saldo inicial está sem preço. Sem o custo não há preço médio: informe o preço do saldo inicial em Lançamentos.",
  redemption: "Resgate é regra de renda fixa, que o Prumo não calcula: o ativo ficou fora da conta.",
  amortization: "Amortização não abate do custo no IR do Prumo: o custo (e o lucro de vendas depois) sai maior que o real.",
  adjustment: "Ajuste manual de quantidade: entrou como no livro (o custo total fica). Se foi compra ou venda, lance com preço.",
  adjustment_closes_position: "Um ajuste manual zerou a posição. Se foi uma venda, lance a venda com preço: sem ela, o ativo ficou fora da conta.",
  event_without_position: "Um desdobramento, grupamento, bonificação ou ajuste não fecha com a posição do dia: o ativo ficou fora da conta.",
  conflicting_instruments: "O mesmo ticker está com dois instrumentos fiscais diferentes: escolha um só na folha do ativo.",
  income_amortization: "Amortização é devolução de capital, não rendimento: não entra na declaração como provento.",
  income_other: "Provento do tipo “outro”: o Prumo não sabe em que ficha ele entra.",
  income_from_abroad: "Dividendo de BDR é rendimento do exterior (Lei 14.754/2023), que o Prumo não calcula.",
  income_out_of_scope: "Provento de ETF, cripto ou ativo fora do IR do Prumo: fica fora da declaração.",
  transfer_between_taxpayers:
    "Foi transferido entre carteiras de titulares diferentes (ou para uma fora do IR): o ticker saiu da conta, sem imposto calculado.",
};

/** As dúvidas de docs/ir.md § 5, como "ponto a confirmar com o contador". */
export const DOUBT_TEXT: Record<Doubt, string> = {
  day_trade_in_stock_exemption:
    "As vendas em day trade entraram no total das vendas de ações. É a leitura conservadora; em outra leitura, o mês poderia ser isento.",
  agribusiness_separate_from_real_estate:
    "O prejuízo de Fiagro só compensa com lucro de Fiagro, separado do FII (a leitura conservadora de “fundo da mesma espécie”).",
  irpf_codes:
    "Os códigos de Bens e Direitos e de rendimentos vieram de informes de corretoras, não da Receita: confira no programa do IRPF.",
  crypto_per_sale:
    "Cripto foi apurada por venda: o prejuízo de uma não abateu o lucro de outra no mesmo mês.",
  year_end: "O Prumo trata 31/12 como dia sem expediente bancário: confira a Agenda Tributária de dezembro.",
  withholding_leftover: "Sobrou IR retido na fonte no fim do ano: confirme onde informar na declaração.",
  dividend_withholding:
    "Dividendo com retenção de 10% (desde 2026): confirme a ficha do dividendo e do imposto retido na declaração.",
  interest_on_equity_net: "O JCP foi levado pelo valor líquido: confirme no programa do IRPF.",
  spot_stocks_line:
    "O resultado de ETF e BDR foi somado ao das ações em “Mercado à vista – ações”, o único campo de mercado à vista do demonstrativo além do ouro: confirme no programa do IRPF.",
  fund_day_trade_withholding:
    "Houve day trade de FII ou Fiagro: o 1% retido foi posto no campo do day trade da ficha das ações, porque a ficha de FII não tem esse campo. Confirme com o contador.",
  darf_paid_sheet:
    "Um DARF 6015 só paga as operações comuns, o day trade e os FII do mês, e o programa tem o campo “Imposto pago” nas duas fichas. O Prumo mostra o DARF uma vez, no mês de apuração (o que juntou meses abaixo de 10 reais, no último deles): confirme como repartir.",
  abroad_codes:
    "Grupo e código dos bens no exterior (ação e REIT 03/01, ETF 07/09, Treasury 04/02) e o país 249 vieram de guias de corretoras, não da Receita; há guia que põe o REIT em 07/99. Confira no programa do IRPF.",
  abroad_ptax_previous_day:
    "Um negócio ou provento caiu em dia sem PTAX (fim de semana ou feriado). A lei manda a cotação “da data do fato gerador” e não diz o que fazer sem ela: o Prumo usou a do último dia útil antes, que aparece ao lado do valor.",
  abroad_cost_quote:
    "O custo foi convertido pela PTAX de venda do dia da compra, como mandam a IN RFB 2.180/2024 (art. 57) e a P&R 474. O Perguntas e Respostas da Fazenda sobre a Lei 14.754 (item 21) fala na cotação de compra para o custo. Confirme com o contador.",
  abroad_average_cost:
    "O custo de cada venda é o custo médio ponderado em reais. A lei não diz o método para aplicação financeira no exterior (para participação em controlada, fala em custo médio): confirme com o contador.",
  abroad_credit_with_loss:
    "A perda do ano comeu parte dos rendimentos que pagaram imposto lá fora. A lei limita a dedução à diferença entre o imposto com e sem cada rendimento, e a ordem muda o resultado: a dedução e o imposto ficam pendentes. Confirme com o contador.",
  abroad_foreign_tax_field:
    "O campo “Imposto pago no Exterior” leva o imposto pago “passível de ser deduzido”. O Prumo mostra o retido nos EUA (30%) e, ao lado, quanto dele deduz (até 15% de cada rendimento). Confirme qual dos dois o programa espera.",
  abroad_accrued_interest:
    "Na compra de um Treasury entre dois cupons, os juros acumulados vão junto no preço (o preço sujo). O Prumo os somou ao custo de aquisição e tratou o cupom inteiro como juro (15%); a diferença volta como menor ganho na venda ou no vencimento. A lei e a IN não dizem se essa parte abate o primeiro cupom. Confirme com o contador.",
  transfer_between_taxpayers:
    "Ações que vão para a carteira de outro CPF (ou para uma fora do IR) podem ser doação (com ITCMD e, acima do valor declarado, ganho de capital de quem doa), venda fora da bolsa (ganho de capital no GCAP) ou só um acerto de cadastro. O livro não diz qual: o Prumo não calcula imposto sobre o ticker transferido. Confirme com o contador.",
};

/** O nome curto de cada dúvida: dá nome ao ⓘ (o texto inteiro abre nele). */
export const DOUBT_SHORT: Record<Doubt, string> = {
  day_trade_in_stock_exemption: "vendas em day trade no isentômetro",
  agribusiness_separate_from_real_estate: "prejuízo de Fiagro separado do FII",
  irpf_codes: "códigos de Bens e Direitos e de rendimentos",
  crypto_per_sale: "cripto apurada por venda",
  year_end: "31/12 sem expediente bancário",
  withholding_leftover: "IR retido que sobrou no fim do ano",
  dividend_withholding: "dividendo com retenção de 10%",
  interest_on_equity_net: "JCP levado pelo valor líquido",
  spot_stocks_line: "ETF e BDR em “Mercado à vista – ações”",
  fund_day_trade_withholding: "1% do day trade de FII",
  darf_paid_sheet: "DARF pago em qual ficha",
  transfer_between_taxpayers: "transferência entre titulares",
  abroad_codes: "códigos dos bens no exterior",
  abroad_ptax_previous_day: "dia sem PTAX",
  abroad_cost_quote: "PTAX de venda no custo",
  abroad_average_cost: "custo médio no exterior",
  abroad_credit_with_loss: "dedução com perda no ano",
  abroad_foreign_tax_field: "campo do imposto pago no exterior",
  abroad_accrued_interest: "juros acumulados na compra do Treasury",
};

export function monthName(month: number): string {
  return MONTH_NAMES[month - 1] ?? String(month);
}

/** `0.15` → `15%`; `0.175` → `17,5%`; `0.00005` → `0,005%`. */
export function rateText(rate: number): string {
  return `${(rate * 100).toLocaleString("pt-BR", { maximumFractionDigits: 3 })}%`;
}

/** `{ year: 2026, month: 6 }` → `junho de 2026`. */
export function periodName(year: number, month: number): string {
  return `${monthName(month)} de ${year}`;
}

/** Rótulo com acento de cada linha da declaração (o servidor manda sem acento). */
const IRPF_LABEL: Record<string, string> = {
  "03/01": "Ações (inclusive as listadas em bolsa)",
  "07/09": "Demais fundos de índice (ETF)",
  "04/04": "Ativos negociados em bolsa no Brasil (BDR, opções e outros)",
  "07/03": "Fundos de Investimento Imobiliário (FII)",
  "07/02": "Fundos de Investimento nas Cadeias Produtivas Agroindustriais (Fiagro)",
  "08/01": "Criptomoeda Bitcoin (BTC)",
  "08/02": "Outras criptomoedas (altcoins)",
  "08/03": "Stablecoins",
  "isentos/09": "Lucros e dividendos recebidos",
  "isentos/99": "Outros: rendimentos de FII e Fiagro",
  "isentos/20": "Ganhos líquidos em operações no mercado à vista de ações até 20 mil reais no mês",
  "isentos/05": "Ganho de capital em alienações de cripto até 35 mil reais no mês",
  "exclusiva/10": "Juros sobre capital próprio",
};

export function irpfLabel(group: string, code: string, fallback: string): string {
  return IRPF_LABEL[`${group}/${code}`] ?? fallback;
}
