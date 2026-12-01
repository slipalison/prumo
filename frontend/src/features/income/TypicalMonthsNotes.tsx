import { useId } from "react";
import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { noteOf } from "../../lib/typicalMonths";

/**
 * As notas dos ativos, uma linha cada, com o símbolo na frente ("NOVA3: o histórico
 * tem 8 meses..."), sob um título que diz o que são (antes era uma lista solta
 * no pé). Ativo sem nota não aparece; sem nenhuma, o bloco some.
 */
export function TypicalMonthsNotes({ assets }: Readonly<{ assets: readonly TypicalAsset[] }>) {
  const headingId = useId();
  const lines = assets.flatMap((asset) => noteOf(asset).map((text) => ({ key: `${asset.symbol}-${text}`, symbol: asset.symbol, text })));
  if (lines.length === 0) return null;
  return (
    <section className="typical__notes-block" aria-labelledby={headingId}>
      <h3 id={headingId} className="section-title">
        Notas sobre o histórico
      </h3>
      <ul className="typical__notes">
        {lines.map((line) => (
          <li key={line.key}>
            <strong>{line.symbol}</strong>: {line.text}
          </li>
        ))}
      </ul>
    </section>
  );
}
