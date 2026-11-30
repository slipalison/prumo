import type { TypicalAsset } from "../../api/typicalMonthsTypes";
import { noteOf } from "../../lib/typicalMonths";

/**
 * As notas dos ativos, uma linha cada, com o símbolo na frente ("NOVA3: o histórico
 * tem 8 meses..."). Ativo sem nota não aparece; sem nenhuma, a lista some.
 */
export function TypicalMonthsNotes({ assets }: Readonly<{ assets: readonly TypicalAsset[] }>) {
  const lines = assets.flatMap((asset) => noteOf(asset).map((text) => ({ key: `${asset.symbol}-${text}`, symbol: asset.symbol, text })));
  if (lines.length === 0) return null;
  return (
    <ul className="typical__notes" aria-label="Notas sobre o histórico">
      {lines.map((line) => (
        <li key={line.key}>
          <strong>{line.symbol}</strong>: {line.text}
        </li>
      ))}
    </ul>
  );
}
