import { useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { placeLabels, scaleMax, type Placement } from "../lib/refScale";
import { staggerIndex } from "../lib/motion";

/** Uma referência na régua: o nome, o valor e o texto do valor (já mascarado com o olho fechado). */
export type ScaleMark = { id: string; label: string; value: number; text: string };

type PriceRefScaleProps = {
  /** O preço de hoje; `null` sem preço (a régua fica sem a barra e sem "Hoje"). */
  price: number | null;
  /** "R$ 42,00" (ou a máscara). */
  priceText: string;
  marks: readonly ScaleMark[];
  /** O resumo inteiro para o leitor de tela (preço, cada referência, a distância e a escala). */
  ariaLabel: string;
  /** A frase no lugar de "Hoje" quando não há preço. */
  noPriceText?: string;
  /** A referência sob o ponteiro (aqui ou na lista ao lado): as outras apagam. */
  pointed?: string | null;
  onPoint?: (id: string | null) => void;
};

type Measured = Placement & { width: number; today: { left: number; tick: number } | null };

const pct = (value: number, max: number) => `${Math.min(Math.max((value / max) * 100, 0), 100)}%`;

/**
 * A régua do preço (o `PriceToBook` generalizado, ativo/design-engineer.md
 * § 5.2): uma barra desde o zero até o preço de hoje, em dourado (é o dinheiro
 * de hoje), e um traço tracejado por referência, com o nome e o valor acima.
 * Desde o zero, a distância desenhada é a distância real; só posição, nada de
 * verde ou vermelho. Os rótulos que se encostam sobem para uma segunda faixa,
 * medida antes de pintar (sem salto). Tudo o que está aqui também está escrito
 * na lista ao lado: o ponteiro só reforça.
 */
export function PriceRefScale({ price, priceText, marks, ariaLabel, noPriceText, pointed = null, onPoint }: Readonly<PriceRefScaleProps>) {
  const ref = useRef<HTMLDivElement>(null);
  const [measured, setMeasured] = useState<Measured | null>(null);
  const max = scaleMax(
    price,
    marks.map((mark) => mark.value),
  );
  const markKey = marks.map((mark) => `${mark.id}:${mark.value}:${mark.text}`).join("|");

  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const measure = () => {
      const width = node.clientWidth;
      if (width <= 0) return;
      const labels = [...node.querySelectorAll<HTMLElement>("[data-label-for]")];
      const boxes = labels.map((label) => ({
        id: label.dataset.labelFor ?? "",
        x: (Number(label.dataset.x) / 100) * width,
        width: label.offsetWidth,
      }));
      const placement = placeLabels(width, boxes);
      const todayNode = node.querySelector<HTMLElement>("[data-today]");
      let today: Measured["today"] = null;
      if (todayNode) {
        const x = (Number(todayNode.dataset.x) / 100) * width;
        const left = Math.min(Math.max(x - todayNode.offsetWidth / 2, 0), Math.max(width - todayNode.offsetWidth, 0));
        today = { left, tick: x - left };
      }
      setMeasured({ ...placement, width, today });
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, [markKey, price, priceText, max]);

  const pointing = pointed !== null && marks.some((mark) => mark.id === pointed);
  const point = (id: string | null) => onPoint?.(id);
  const priceX = price === null ? null : Number.parseFloat(pct(price, max));

  return (
    <div
      ref={ref}
      className="price-ref-scale"
      role="img"
      aria-label={ariaLabel}
      data-lanes={measured?.lanes ?? 1}
      data-pointing={pointing || undefined}
      onPointerLeave={() => point(null)}
    >
      {marks.map((mark, index) => {
        const x = Number.parseFloat(pct(mark.value, max));
        const place = measured?.left[mark.id];
        const style = (place ? { left: place.left, translate: "0 0" } : { left: `${x}%` }) as CSSProperties;
        return (
          <span
            key={mark.id}
            className="price-ref-scale__label chart-fade"
            data-label-for={mark.id}
            data-x={x}
            data-lane={place?.lane ?? 0}
            data-ref={mark.id}
            data-pointed={pointed === mark.id || undefined}
            style={{ ...style, ...staggerIndex(index + 1) }}
            aria-hidden="true"
            onPointerEnter={() => point(mark.id)}
          >
            {mark.label} <b>{mark.text}</b>
          </span>
        );
      })}
      <div className="price-ref-scale__track class-bar__track" aria-hidden="true">
        {priceX !== null && <span className="price-ref-scale__fill chart-grow-x" style={{ width: `${priceX}%` }} />}
        {marks.map((mark, index) => (
          <span
            key={mark.id}
            className="price-ref-scale__marker chart-fade"
            data-ref={mark.id}
            data-pointed={pointed === mark.id || undefined}
            style={{ left: pct(mark.value, max), ...staggerIndex(index + 1) }}
            onPointerEnter={() => point(mark.id)}
          />
        ))}
      </div>
      {priceX === null ? (
        noPriceText && (
          <span className="price-ref-scale__none" aria-hidden="true">
            {noPriceText}
          </span>
        )
      ) : (
        <span
          className="price-ref-scale__today chart-fade"
          data-today
          data-x={priceX}
          aria-hidden="true"
          style={
            {
              ...(measured?.today ? { left: measured.today.left, translate: "0 0", "--tick": `${measured.today.tick}px` } : { left: `${priceX}%` }),
              ...staggerIndex(marks.length + 1),
            }
          }
        >
          Hoje {priceText}
        </span>
      )}
    </div>
  );
}
