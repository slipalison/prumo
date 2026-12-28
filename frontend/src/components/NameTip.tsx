import { useEffect, useRef, useState, type FocusEvent, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import "../styles/nameTip.css";

/** Quanto tempo o nome fica à vista depois de um toque (o toque não tem "passar o ponteiro"). */
const FLASH_MS = 2200;

/** O que o botão recebe para abrir o nome: espalhe `props` nele e chame `flash` ao tocar. */
export type NameTipHandle = {
  props: {
    onPointerEnter: (event: PointerEvent) => void;
    onPointerLeave: (event: PointerEvent) => void;
    onFocus: (event: FocusEvent) => void;
    onBlur: () => void;
    onKeyDown: (event: KeyboardEvent) => void;
  };
  flash: () => void;
};

type NameTipProps = {
  /** O nome do controle e o estado de agora ("Ocultar valores", "Tema escuro · trocar"). */
  text: string;
  /**
   * `nav`: a navegação (embaixo no celular, ao lado no trilho estreito, e some
   * onde o nome já está escrito). `above`: um ícone dentro de uma lista; o nome
   * abre em cima, alinhado à direita, em toda largura, para não sair do painel.
   */
  place?: "nav" | "above";
  /** O botão: o nome acessível dele continua o dele, o balão é só para quem vê. */
  children: (tip: NameTipHandle) => ReactNode;
};

/** Teclado (e só ele): o foco por clique do mouse não abre o nome, para não saltar a cada clique. */
function keyboardFocus(target: EventTarget): boolean {
  try {
    return (target as HTMLElement).matches(":focus-visible");
  } catch {
    return true;
  }
}

/**
 * O nome à vista de um controle que é só ícone (o olho e o tema no trilho
 * estreito e no celular), no lugar do `title`, que não existe no toque:
 * aparece ao passar o ponteiro, ao chegar com o teclado e, no toque, por um
 * instante depois de tocar (já com o estado novo, que é a confirmação). Esc
 * fecha. Não tem papel de leitor de tela: o botão já tem o nome dele (o balão
 * repetiria), por isso é `aria-hidden`. Onde o trilho é largo e o nome já está
 * escrito ao lado do ícone, o balão não existe (CSS). Fora da navegação, `place`
 * diz para que lado ele abre.
 */
export function NameTip({ text, place = "nav", children }: Readonly<NameTipProps>) {
  const [shown, setShown] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => () => clearTimeout(timer.current), []);

  const hide = () => {
    clearTimeout(timer.current);
    setShown(false);
  };
  const flash = () => {
    clearTimeout(timer.current);
    setShown(true);
    timer.current = setTimeout(() => setShown(false), FLASH_MS);
  };

  const tip: NameTipHandle = {
    props: {
      onPointerEnter: (event) => event.pointerType === "mouse" && setShown(true),
      onPointerLeave: (event) => event.pointerType === "mouse" && hide(),
      onFocus: (event) => keyboardFocus(event.target) && setShown(true),
      onBlur: hide,
      onKeyDown: (event) => event.key === "Escape" && hide(),
    },
    flash,
  };

  return (
    <span className={`name-tip name-tip--${place}`}>
      {children(tip)}
      <span className="name-tip__bubble" aria-hidden="true" data-shown={shown ? "" : undefined}>
        {text}
      </span>
    </span>
  );
}
