import { useId, useState } from "react";
import type { Indicator, MarketRow } from "../../api/marketTypes";
import { navigate } from "../../lib/route";
import { useMoney } from "../../lib/privacy";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { assetPath, formatIndicator, gapText, opensMarketPage } from "./marketText";

/**
 * O valor de um indicador numa célula: o número (R$ pelo olho) ou "—" com o
 * motivo no `title` e para o leitor de tela. Nunca um zero no lugar.
 */
export function IndicatorValue({ row, indicator }: Readonly<{ row: Pick<MarketRow, "values" | "gaps">; indicator: Indicator }>) {
  const money = useMoney();
  const value = row.values[indicator];
  if (value !== undefined) return <>{formatIndicator(indicator, value, money)}</>;
  const text = gapText(row.gaps[indicator]);
  return (
    <>
      <span aria-hidden="true" title={text}>
        —
      </span>
      <span className="sr-only">{text}</span>
    </>
  );
}

/** As subtelas do mercado, nas ações do cabeçalho (a tela atual fica de fora). */
export function MarketLinks({ current }: Readonly<{ current: "rastreador" | "seguidos" | "ativo" }>) {
  return (
    <>
      {current !== "rastreador" && (
        <a className="link-btn" href="#/analise/rastreador">
          Rastreador
        </a>
      )}
      {current !== "seguidos" && (
        <a className="link-btn" href="#/analise/seguidos">
          Seguidos
        </a>
      )}
      <a className="link-btn" href="#/analise">
        Voltar à análise
      </a>
    </>
  );
}

/**
 * A busca de ticker (a mesma do cadastro) que abre a página do ativo. Fora de
 * ações e FIIs da B3, diz que a página não cobre.
 */
export function MarketSearch({ label = "Abrir um ativo da B3" }: Readonly<{ label?: string }>) {
  const id = useId();
  const [text, setText] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  return (
    <div className="market-search">
      <SymbolCombobox
        id={id}
        label={label}
        placeholder="PETR4, KNRI11…"
        value={text}
        onChange={(next) => {
          setText(next);
          setNotice(null);
        }}
        onSelect={(suggestion) => {
          setText("");
          if (!opensMarketPage(suggestion)) {
            setNotice("A página cobre ações e FIIs da B3.");
            return;
          }
          navigate(assetPath(suggestion.symbol));
        }}
      />
      {notice && (
        <p className="field__hint" role="status">
          {notice}
        </p>
      )}
    </div>
  );
}
