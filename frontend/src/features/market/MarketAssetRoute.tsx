import { useLayoutEffect, useRef } from "react";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { isB3Ticker } from "../../lib/assetClasses";
import { hashSegments, useHash } from "../../lib/route";
import { MarketAssetScreen } from "./MarketAssetScreen";
import { MarketSearch } from "./MarketParts";
import { UsAssetScreen } from "./UsAssetScreen";
import "./market.css";

/**
 * De um ativo para outro (FORT3 → FORT4 pelos outros códigos, uma busca), a
 * página nova abre do topo, como a troca de tela: o Shell só vê a mesma
 * página. Nunca na abertura, onde a rolagem é a que o navegador restaurou.
 */
function useTopOnSymbolChange(symbol: string): void {
  const previous = useRef(symbol);
  useLayoutEffect(() => {
    if (previous.current === symbol) return;
    previous.current = symbol;
    window.scrollTo({ top: 0, left: 0, behavior: "instant" });
  }, [symbol]);
}

/**
 * Mercado › Página do ativo (`#/mercado/ativo/<SÍMBOLO>`). Sem símbolo no
 * endereço (quem chega pela navegação), a página pede o ticker: a mesma busca
 * que já existia no rastreador, agora com nome e lugar próprios.
 *
 * A `key` pelo símbolo remonta a página inteira na troca de ativo: nenhuma
 * seção precisa da sua.
 */
export function MarketAssetRoute() {
  const symbol = hashSegments(useHash())[2] ?? "";
  useTopOnSymbolChange(symbol);
  if (symbol !== "" && isB3Ticker(symbol)) return <MarketAssetScreen key={symbol} symbol={symbol} />;
  if (symbol !== "") return <UsAssetScreen key={symbol} symbol={symbol} />;
  return (
    <Page className="market">
      <PageHeader
        title="Qual ativo você quer ver?"
        summary="Qualquer ação ou fundo imobiliário da B3, ou ação e REIT dos EUA, mesmo fora da sua carteira: preço, indicadores, fundamentos, proventos e notícias."
      />
      <Panel title="Abrir a página de um ativo" compact>
        <MarketSearch label="Ticker ou nome" />
      </Panel>
    </Page>
  );
}
