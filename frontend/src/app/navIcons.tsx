import type { SVGProps } from "react";
import { Svg } from "../components/icons";

type IconProps = Readonly<SVGProps<SVGSVGElement>>;

/*
 * Os ícones das áreas novas, na família dos outros (components/icons.tsx):
 * grade de 24, traço de 1,8 com ponta e junta redondas, desenho entre 3 e 21,
 * cantos arredondados. Cada um com uma silhueta própria no trilho: Mercado
 * (prédio), Impostos (recibo comprido) e Tudo (grade) não repetem o círculo do
 * Planejar nem as linhas de Renda, Desempenho e Análise, os vizinhos dele.
 */

/** Início: a casa, com a porta. A única silhueta com telhado de duas águas sem frontão. */
export function IconHome(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M3.5 11.2 12 4l8.5 7.2" />
      <path d="M5.75 9.5V18a2 2 0 0 0 2 2h8.5a2 2 0 0 0 2-2V9.5" />
      <path d="M9.75 20v-4.75a1 1 0 0 1 1-1h2.5a1 1 0 0 1 1 1V20" />
    </Svg>
  );
}

/** Mercado: o prédio da bolsa, com o frontão e as colunas (o que existe na B3). */
export function IconMarket(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M3.5 9 12 4l8.5 5Z" />
      <path d="M7 12v5.5M12 12v5.5M17 12v5.5" />
      <path d="M3.5 20.5h17" />
    </Svg>
  );
}

/** Impostos: um recibo, com o sinal de porcentagem. */
export function IconTax(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M6 20.5V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v15.5l-2-1.5-2 1.5-2-1.5-2 1.5-2-1.5Z" />
      <path d="m9.5 14 5-5" />
      <circle cx="9.75" cy="9.25" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="14.25" cy="13.75" r="1.1" fill="currentColor" stroke="none" />
    </Svg>
  );
}

/** Tudo: a grade com todas as funções. */
export function IconAll(props: IconProps) {
  return (
    <Svg {...props}>
      <rect x="3.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="2" />
    </Svg>
  );
}
