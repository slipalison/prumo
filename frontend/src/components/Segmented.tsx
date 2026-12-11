import type { ReactNode } from "react";
import { cx } from "../lib/cx";
import { useSlidingMark } from "../lib/useSlidingMark";
import { useViewSwapSignal } from "./viewSwap";

export type SegmentedOption<T extends string> = {
  id: T;
  label: ReactNode;
  /** A opção existe mas não vale agora: fica à vista, desligada, e quem a usa escreve o motivo ao lado. */
  disabled?: boolean;
  /**
   * O nome para o leitor de tela, quando o texto à vista repete o de outro
   * botão da mesma tela (a visão "Ano" e o cabeçalho "Ano", que ordena). Começa
   * pelo texto à vista: "Ano (visão)".
   */
  name?: string;
};

type SegmentedProps<T extends string> = {
  /** O nome do grupo para o leitor de tela ("Visão de quem pagou"). */
  label: string;
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  className?: string;
  /** O texto que completa o grupo (a janela de datas do período), por `aria-describedby`. */
  describedBy?: string;
};

/**
 * A escolha entre poucas opções (o segmentado do app, `.segmented`): um grupo
 * de botões com `aria-pressed`, e o botão (uma superfície um passo acima,
 * neutra) desliza até a escolhida (`useSlidingMark`: FLIP no compositor, o
 * mesmo deslize da placa da navegação e do traço das abas). Não é `layoutId`:
 * a projeção de layout do `motion` media a página a cada troca de tela e, com
 * a subnavegação aparecendo ou sumindo, animava o deslocamento do botão e
 * segurava a saída da tela por ~0,5 s.
 *
 * É também o seletor de visão: quando o mesmo dado tem mais de uma forma de
 * ver (barras e rosca, barras e mapa de calor), as opções ficam aqui, no canto
 * de ações do `Panel`, e a escolha é lembrada por `useViewChoice`
 * (docs/design.md, "Gráficos e números"). Dentro de um `Panel`, trocar a
 * escolha faz o corpo do painel reentrar com a transição de troca de visão
 * (`components/viewSwap.ts`).
 */
export function Segmented<T extends string>({ label, options, value, onChange, className, describedBy }: Readonly<SegmentedProps<T>>) {
  const knob = useSlidingMark(value);
  useViewSwapSignal(value);
  return (
    <fieldset className={cx("segmented", className)} aria-label={label} aria-describedby={describedBy}>
      {options.map((option) => (
        <button
          key={option.id}
          type="button"
          className={cx("segmented__option", value === option.id && "is-active")}
          aria-pressed={value === option.id}
          aria-label={option.name}
          disabled={option.disabled}
          onClick={() => onChange(option.id)}
        >
          {value === option.id && <span ref={knob} className="segmented__knob" />}
          <span className="segmented__label">{option.label}</span>
        </button>
      ))}
    </fieldset>
  );
}
