/*
 * "O que mede" e "Como ler" das duas análises do Desempenho que pedem leitura
 * (docs/design.md, "Como ler"): a contribuição para a rentabilidade e os 12
 * meses móveis. O número da pessoa ("O seu número") sai das regras de
 * `performanceStory.ts`. Nunca conselho: dizem o que a medida é e como se lê,
 * não o que fazer com o dinheiro.
 */

/** As duas linhas fixas de um "como ler". */
export type HowTo = { measures: string; scale: string };

export const ATTRIBUTION_HOW: HowTo = {
  measures:
    "Quanto cada classe (ou ativo) somou ou tirou da rentabilidade da carteira no período: junta o peso que tinha em cada dia com o que rendeu naquele dia.",
  scale:
    "Em pontos percentuais: as linhas somadas dão a rentabilidade da carteira, que é a última linha. Barra para a direita do zero somou; para a esquerda, tirou. Peso grande com rentabilidade pequena pode contribuir mais do que peso pequeno com rentabilidade grande. É o que aconteceu no período.",
};

export const ROLLING_HOW: HowTo = {
  measures:
    "A rentabilidade da carteira em cada período de 12 meses seguidos (um terminando em cada fim de mês), contra o CDI do mesmo período.",
  scale:
    "A linha tracejada do zero é o CDI. Ponto acima dela: naqueles 12 meses a carteira rendeu mais que o CDI; ponto abaixo dela, menos. A linha que fica do mesmo lado por muitos meses mostra um resultado que se repete; a que cruza o zero, um resultado que depende de quando se olha. “Móvel” porque a janela anda um mês por vez.",
};
