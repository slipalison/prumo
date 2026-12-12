/*
 * As linhas fixas do "Como ler" de Carteira › Aportes (proposta § 8). "O seu
 * número" sai de `contributionsStory.ts` (`sizesReading`, `rollingReading`).
 */

export const SIZES_HOW_TO = {
  measures: "Quantos aportes caíram em cada faixa de valor no período.",
  scale:
    "Um aporte fora do comum aparece sozinho, longe dos outros. Quando a média e a mediana se afastam, poucos aportes grandes pesam na média.",
} as const;

export const ROLLING_HOW_TO = {
  measures: "Quanto foi aportado nos 12 meses que terminam em cada mês.",
  scale:
    "A linha sobe quando o mês que entra tem mais aporte que o mesmo mês um ano antes; ela mostra o ritmo do ano, não um mês sozinho.",
} as const;
