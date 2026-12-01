import { Page, PageHeader, Panel } from "../../components/Layout";
import { hashSegments, useHash } from "../../lib/route";
import { MarketAssetScreen } from "./MarketAssetScreen";
import { MarketSearch } from "./MarketParts";
import "./market.css";

/**
 * Mercado › Página do ativo (`#/mercado/ativo/<SÍMBOLO>`). Sem símbolo no
 * endereço (quem chega pela navegação), a página pede o ticker: a mesma busca
 * que já existia no rastreador, agora com nome e lugar próprios.
 */
export function MarketAssetRoute() {
  const symbol = hashSegments(useHash())[2] ?? "";
  if (symbol !== "") return <MarketAssetScreen key={symbol} symbol={symbol} />;
  return (
    <Page className="market">
      <PageHeader
        title="Qual ativo você quer ver?"
        summary="Qualquer ação ou fundo imobiliário da B3, mesmo fora da sua carteira: preço, indicadores, fundamentos, proventos e notícias."
      />
      <Panel title="Abrir a página de um ativo" compact>
        <MarketSearch label="Ticker ou nome" />
      </Panel>
    </Page>
  );
}
