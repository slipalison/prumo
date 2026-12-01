/*
 * "O que mede" e "Como ler" de cada análise do Risco (docs/design.md, "Como
 * ler"): o que a medida é e como se lê a escala dela, em linguagem comum. O
 * número da pessoa ("O seu número") sai das regras de `riskStory.ts`.
 *
 * Nunca conselho: nenhuma destas frases diz se o número é muito ou pouco, nem
 * o que fazer com o dinheiro. Faixa, só a da própria medida (a correlação vai
 * de −1 a 1, e as palavras "fortemente", "moderadamente" e "fracamente" são as
 * que a tela escreve ao lado de cada par). O teste varre todas contra palavras
 * de conselho (`riskReading.test.ts`).
 */

/** As duas linhas fixas de um "como ler". */
export type HowTo = { measures: string; scale: string };

export const VOLATILITY_HOW: HowTo = {
  measures: "O tamanho do sobe e desce do valor da carteira de um pregão para o outro, levado para o ano.",
  scale:
    "Quanto maior o número, mais o valor balança no caminho, subindo e descendo. Mede o tamanho da oscilação, não o sentido: não diz se a carteira ganhou ou perdeu. O Ibovespa ao lado é a régua: a bolsa, na média, no mesmo período.",
};

export const DRAWDOWN_HOW: HowTo = {
  measures: "Em cada pregão, quanto o valor da carteira está abaixo do maior valor que já teve desde o começo da janela.",
  scale:
    "0% é estar no pico; quanto mais a linha desce, mais longe dele. A maior queda vai do pico (1) ao fundo (2); a volta (3) é o dia em que o valor alcançou o pico de novo. É o que aconteceu na janela, não previsão.",
};

/** A volatilidade móvel, com os pregões da janela móvel (63, uns três meses). */
export function rollingHow(days: number): HowTo {
  return {
    measures: `A mesma volatilidade do topo da página, calculada só com os ${days} pregões que terminam em cada data: mostra como a oscilação mudou no caminho.`,
    scale: `Linha subindo: os meses mais recentes balançaram mais que os anteriores; descendo, menos. A ponta da linha é a volatilidade dos últimos ${days} pregões, e o número do topo é a da janela inteira: por isso os dois não são iguais. Não diz o que vem depois.`,
  };
}

export const AVERAGE_HOW: HowTo = {
  measures:
    "A média da correlação de todos os pares de ativos da carteira: o quanto, no conjunto, eles sobem e caem nos mesmos pregões.",
  scale:
    "Vai de −1 a 1. Perto de 1, quase tudo sobe e cai junto; perto de 0, cada ativo anda por conta própria; abaixo de 0, uns sobem quando outros caem. É média simples, sem o peso de cada ativo, e cada janela só conta os ativos que já existiam nela.",
};

export const PAIRS_HOW: HowTo = {
  measures: "Os pares de ativos com a maior correlação da janela: os que mais subiram e caíram nos mesmos pregões.",
  scale:
    "A palavra ao lado do número diz a força: de 0,7 para cima, fortemente; de 0,4 a 0,7, moderadamente; de 0,2 a 0,4, fracamente; abaixo de 0,2, quase sem relação. A correlação diz se os dois andam juntos, não quanto cada um rende.",
};

export const OPPOSITE_HOW: HowTo = {
  measures: "Os pares de ativos com a menor correlação da janela: os que menos subiram e caíram juntos.",
  scale:
    "Abaixo de zero, um tende a subir quando o outro cai; quanto mais perto de −1, mais firme esse sentido oposto. Entre −0,2 e 0,2 não há relação clara. É o que aconteceu na janela, não garantia de que um compense o outro.",
};

export const MATRIX_HOW: HowTo = {
  measures:
    "A correlação de cada par de ativos. Ache um ativo na linha e outro na coluna: o número no cruzamento diz o quanto os dois sobem e caem nos mesmos pregões.",
  scale:
    "A tinta fica mais forte quanto mais perto de 1 ou de −1: lisa quando os dois andam juntos, listrada quando andam em sentidos opostos. A diagonal é sempre 1 (o ativo com ele mesmo), o contorno marca os pares que mais andam juntos e o traço (—) é par com poucos pregões em comum.",
};

export const RISK_RETURN_HOW: HowTo = {
  measures:
    "Dois números de cada ativo na janela: o quanto oscilou e o quanto rendeu, com os proventos e em reais. A área do círculo é o peso do ativo na carteira.",
  scale:
    "Mais à direita, mais o ativo oscilou; mais acima, mais rendeu. O losango é a carteira inteira e o quadrado, o Ibovespa, para comparar. É o retrato da janela escolhida: em outra janela, cada um muda de lugar.",
};

export const SHARES_HOW: HowTo = {
  measures:
    "De toda a oscilação que a carteira teria com os pesos de hoje, a fatia que vem de cada ativo. As partes de todos somam 100%.",
  scale:
    "Compare as duas barras de cada ativo. A primeira (parte do risco) maior que a segunda (peso): ele pesa mais na oscilação do que no valor da carteira, porque oscila muito ou anda junto com o resto. Menor: pesa menos. Parte negativa é de ativo que andou contra o resto e tirou oscilação.",
};

export const ASSETS_HOW: HowTo = {
  measures:
    "Os números de cada ativo na janela: parte do risco, peso, volatilidade, retorno e maior queda. A carteira e o Ibovespa vêm nas duas primeiras linhas, para comparar.",
  scale:
    "Leia cada linha contra as duas primeiras: volatilidade maior que a da carteira é ativo que balança mais que o conjunto. A maior queda traz as datas do pico ao fundo e se o valor já voltou. Ativo sem número diz o motivo na própria linha.",
};
