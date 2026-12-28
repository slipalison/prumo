import { useId, useState } from "react";
import type { Indicator, MarketRow } from "../../api/marketTypes";
import { assetPath } from "../../lib/assetPage";
import { navigate } from "../../lib/route";
import { useMoney } from "../../lib/privacy";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { formatIndicator, gapText, opensAssetPage } from "./marketText";

/**
 * O valor de um indicador numa célula: o número (R$ pelo olho) ou "—" com o
 * motivo no `title` e para o leitor de tela. Nunca um zero no lugar.
 */
export function IndicatorValue({ row, indicator }: Readonly<{ row: Pick<MarketRow, "values" | "gaps">; indicator: Indicator }>) {
  const money = useMoney();
  const value = row.values[indicator];
  if (value !== undefined) return <>{formatIndicator(indicator, value, money)}</>;
  const text = gapText(row.gaps[indicator], indicator);
  return (
    <>
      <span aria-hidden="true" title={text}>
        —
      </span>
      <span className="sr-only">{text}</span>
    </>
  );
}

/**
 * A busca de ticker (a mesma do cadastro) que abre a página do ativo. Fora de
 * ações e FIIs da B3, diz que a página não cobre.
 */
export function MarketSearch({ label = "Abrir um ativo da B3 ou dos EUA" }: Readonly<{ label?: string }>) {
  const id = useId();
  const [text, setText] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  return (
    <div className="market-search">
      <SymbolCombobox
        id={id}
        label={label}
        placeholder="PETR4, KNRI11, AAPL…"
        value={text}
        onChange={(next) => {
          setText(next);
          setNotice(null);
        }}
        onSelect={(suggestion) => {
          setText("");
          if (!opensAssetPage(suggestion)) {
            setNotice("A página cobre ações e FIIs da B3 e ações e REITs dos EUA.");
            return;
          }
          navigate(assetPath(suggestion.symbol));
        }}
      />
      {notice && (
        <output className="field__hint market-search__notice">{notice}</output>
      )}
    </div>
  );
}
