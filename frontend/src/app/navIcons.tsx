import type { SVGProps } from "react";
import { Svg } from "../components/icons";

type IconProps = Readonly<SVGProps<SVGSVGElement>>;

/** Mercado: uma bússola (o que existe fora da carteira). */
export function IconMarket(props: IconProps) {
  return (
    <Svg {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="m15.5 8.5-2 5-5 2 2-5 5-2Z" />
    </Svg>
  );
}

/** Impostos: um recibo com o sinal de porcentagem. */
export function IconTax(props: IconProps) {
  return (
    <Svg {...props}>
      <path d="M6 3h12v18l-3-2-3 2-3-2-3 2V3Z" />
      <path d="m9.5 13.5 5-5" />
      <path d="M9.75 8.75v.01M14.25 13.25v.01" />
    </Svg>
  );
}

/** Tudo: a grade com todas as funções. */
export function IconAll(props: IconProps) {
  return (
    <Svg {...props}>
      <rect x="4" y="4" width="6.5" height="6.5" rx="1.5" />
      <rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5" />
      <rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5" />
      <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5" />
    </Svg>
  );
}
