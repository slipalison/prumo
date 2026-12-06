import { formatMonth } from "../../lib/objectives";
/*
 * Os textos fixos de Planejar › Estratégias e do caminho no Aportar
 * (telas-f1.md §§ 2 e 3): o "Como ler" de cada visão, os ⓘ e os estados. Num
 * lugar só para o teste de palavras banidas varrer tudo (proposta § 1.4).
 */

export const COPY = {
  pageInfo:
    "Para um objetivo, quanto cada caminho de aporte pede de capital, prazo e aporte por mês, e o que ele faz com a meta da carteira. Os números saem do que cada ativo pagou por cota em até 5 anos (os 12 meses ao lado), do preço de hoje e das premissas do objetivo. São cenários para estudar.",
  board: {
    measures: "Para cada caminho, o capital que paga a meta, o prazo com o aporte de hoje, o aporte para o prazo e o que acontece com a meta da carteira.",
    scale:
      "Em cima, a média de até 5 anos do que cada ativo pagou; embaixo, os 12 meses. A média atrasa quem passou a pagar mais e esconde quem cortou; os 12 meses carregam o que foi extraordinário.",
    info: "Média do que cada ativo pagou por cota nas janelas de 12 meses dos últimos 5 anos, líquida pelo imposto do ano, sobre o preço do dia. O prazo usa o aporte por mês da premissa do objetivo; o aporte por mês é o que faz a meta chegar no prazo, no cenário base, em reais de hoje.",
    chosenNote: "Vem escolhida no Aportar",
  },
  mix: {
    title: "Montar um direcionado com mais de uma classe",
    hint: "Marque as classes e a parte de cada uma; o padrão divide pela proporção das metas.",
  },
  goal: {
    measures: "Quanto da carteira teria de mudar de lugar para cada classe ficar na meta, antes e depois de cada caminho.",
    scale:
      "Zero é a carteira na meta; quanto maior, mais longe. Passar da meta numa classe é escolha sua; o aporte de volta diz quanto aporte nas outras classes traz a carteira de volta, sem vender.",
    noTargets: "Sem metas por classe, não há distância para medir.",
  },
  yields: {
    measures: "O que cada ativo pagou por cota em cada um dos últimos 5 anos, a média desses anos e o que isso dá sobre o preço de hoje, já sem o imposto do ano.",
    scale:
      "Anos parecidos deixam a média e os 12 meses perto um do outro; quando se afastam, a marca diz para que lado e quanto. A amortização fica fora quando a B3 a separa; nos anos antigos, o Yahoo não separa.",
    noData: "antes do primeiro provento",
  },
  months: {
    measures: "Quanto a carteira paga em cada mês do ano, hoje e depois do capital de cada caminho, contra a meta.",
    scale: "Barra abaixo do traço é mês que não chega à meta. Na renda pela média, conta a soma do ano; na renda todo mês, conta o menor mês.",
  },
  time: {
    measures: "Como a renda do objetivo cresce mês a mês em cada caminho, com o aporte e as premissas do objetivo.",
    scale: "Cada linha é o cenário base de um caminho; o ponto marca quando cruza a meta e o P, o seu prazo.",
  },
  sensitivity: {
    measuresIncome: "O capital e o aporte por mês para a meta com outros rendimentos do dinheiro novo; o de cada caminho está marcado.",
    measuresValue: "O aporte por mês para o prazo e quando a meta chega com o aporte de hoje, se a rentabilidade acima da inflação for outra.",
    scaleIncome: "Rendimento maior pede menos capital; a tabela não diz qual rendimento vai acontecer.",
    scaleValue: "Cada linha muda a rentabilidade e mantém o resto; a sua está marcada. A tabela não diz qual taxa vai acontecer.",
  },
  states: {
    noObjective: "Estratégias comparam caminhos de aporte para um objetivo. Crie um em Objetivos.",
    error: "Não consegui calcular os caminhos agora.",
    noDeadline: "Sem prazo escolhido: o aporte por mês aparece quando houver um mês no campo Prazo.",
    deadlinePassed: (month: string) =>
      `O prazo guardado, ${formatMonth(month)}, já passou: o aporte por mês aparece quando houver um mês depois de hoje no campo Prazo.`,
  },
  picker: {
    info: "Pela meta da carteira: o Prumo divide o valor como sempre, pelas classes mais longe da meta e pela nota. Direcionado: o valor vai só para as classes que você escolher, pela nota dentro delas, e pode passar da meta da classe; o painel ao lado mostra a distância antes e depois. Cesta pelos seus critérios: o valor vai para as classes que você escolher e, dentro delas, só para os membros da cesta que já estão na carteira e têm nota sua, pela nota. Os membros de fora não recebem: ficam em Para estudar.",
    noTargets: "Sem metas por classe: defina em Ajustes › Metas por classe",
    fromStrategies: "Vem da estratégia escolhida em Estratégias.",
    marksCleared: "As marcas de Comprei foram limpas: valem para o plano em que foram feitas.",
  },
} as const;

/** Todos os textos fixos, para o teste de palavras banidas. */
export function allCopy(): string[] {
  const out: string[] = [];
  const walk = (value: unknown) => {
    if (typeof value === "string") out.push(value);
    else if (value && typeof value === "object") Object.values(value).forEach(walk);
  };
  walk(COPY);
  return out;
}
