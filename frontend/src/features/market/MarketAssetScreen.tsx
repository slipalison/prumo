import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useFollowToggle, useMarketAsset } from "../../api/market";
import type { Indicator, MarketAsset } from "../../api/marketTypes";
import type { AssetClass } from "../../api/types";
import { Delta } from "../../components/Delta";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { isoDay } from "../../lib/dates";
import { formatDateTime, formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { navigate } from "../../lib/route";
import { ReturnsPanel } from "../compare/ReturnsPanel";
import { MagicNumberSection } from "../calculators/MagicNumberSection";
import { FundamentalsYearly } from "../fundamentals/FundamentalsHistory";
import { FundamentalsSection } from "../fundamentals/FundamentalsSection";
import { FundPropertiesSection } from "../fundProperties/FundPropertiesSection";
import { TypicalMonthsSection } from "../income/TypicalMonthsSection";
import { NewsSection } from "../news/NewsSection";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { IndicatorValue, MarketLinks, MarketSearch } from "./MarketParts";
import { assetSummary } from "./marketStory";
import { INDICATOR, INDICATORS, KIND_LABEL } from "./marketText";
import "./market.css";

function classOf(asset: MarketAsset): AssetClass {
  return asset.kind === "fund" ? "br_reits" : "br_stocks";
}

/** O preço de agora e a variação sobre o fechamento anterior, com o sentido escrito. */
function PriceStat({ asset }: Readonly<{ asset: MarketAsset }>) {
  const money = useMoney();
  const reference = asset.now.previous_date ? `do fechamento de ${isoDay(asset.now.previous_date, true)}` : "do fechamento anterior";
  return (
    <>
      {money.brl(asset.now.price)}
      {asset.now.day_change !== null && (
        <span className="market-stat__delta">
          <Delta value={asset.now.day_change * 100} format={(m) => formatPercent(m, 2)} reference={reference} better="none" />
        </span>
      )}
    </>
  );
}

function stats(asset: MarketAsset): Stat[] {
  const universe = asset.kind === "fund" ? "funds" : "stocks";
  const source =
    asset.now.source === "live" ? `ao vivo, ${formatDateTime(asset.now.as_of)}` : `fechamento da B3 de ${isoDay(asset.price_date, true)}`;
  const items: Stat[] = [{ id: "price", label: "Preço", value: <PriceStat asset={asset} />, detail: source }];
  const picked: Indicator[] = universe === "funds" ? ["dividend_yield", "price_to_book", "liquidity"] : ["dividend_yield", "price_to_earnings", "price_to_book", "liquidity"];
  for (const indicator of picked) {
    items.push({
      id: indicator,
      label: INDICATOR[indicator].long,
      value: <IndicatorValue row={asset} indicator={indicator} />,
      detail: indicator === "liquidity" ? `média de ${asset.sessions} pregões` : undefined,
    });
  }
  return items;
}

/** Todos os indicadores da tabela do mercado para o papel, número ou motivo. */
function IndicatorGrid({ asset }: Readonly<{ asset: MarketAsset }>) {
  const universe = asset.kind === "fund" ? "funds" : "stocks";
  return (
    <dl className="market-indicators">
      {INDICATORS[universe].map((indicator) => (
        <div key={indicator}>
          <dt>{INDICATOR[indicator].long}</dt>
          <dd>
            <IndicatorValue row={asset} indicator={indicator} />
          </dd>
        </div>
      ))}
      <div>
        <dt>{universe === "funds" ? "Tipo pelo balanço" : "Setor da B3"}</dt>
        <dd>{asset.sector ?? "—"}</dd>
      </div>
      <div>
        <dt>{universe === "funds" ? "Segmento declarado" : "Segmento da B3"}</dt>
        <dd>{asset.segment ?? "—"}</dd>
      </div>
    </dl>
  );
}

type MarketAssetScreenProps = { symbol: string };

/**
 * A página de qualquer ação ou FII da B3 (`#/analise/ativo/<SÍMBOLO>`): o preço
 * de agora, os indicadores, a rentabilidade e as mesmas seções da folha do
 * ativo, montadas pelo símbolo. Sem teto, sem referências de preço e sem
 * "comprar": dá para seguir e para adicionar à carteira pelo cadastro.
 */
export function MarketAssetScreen({ symbol }: Readonly<MarketAssetScreenProps>) {
  const upper = symbol.toUpperCase();
  const query = useMarketAsset(upper);
  const toggle = useFollowToggle();
  const money = useMoney();
  const [adding, setAdding] = useState(false);
  const asset = query.data;

  if (query.isPending) {
    return (
      <Page className="market">
        <PageHeader title={upper} actions={<MarketLinks current="ativo" />} />
        <Skeleton height={160} />
      </Page>
    );
  }
  if (!asset) {
    const notFound = query.error && "status" in query.error && query.error.status === 404;
    return (
      <Page className="market">
        <PageHeader title={upper} actions={<MarketLinks current="ativo" />} />
        <Panel title={notFound ? `Não encontrei ${upper} entre as ações e FIIs da B3` : "Não consegui abrir o ativo agora"}>
          <p className="field__hint">
            {notFound
              ? "A página cobre os papéis negociados nos últimos pregões (ações, units e FIIs). Confira o ticker ou busque de novo."
              : errorMessage(query.error)}
          </p>
          <MarketSearch />
        </Panel>
      </Page>
    );
  }

  const assetClass = classOf(asset);
  const eyebrow = [KIND_LABEL[asset.kind], asset.sector, asset.segment].filter(Boolean).join(" · ");
  return (
    <Page className="market">
      <PageHeader
        eyebrow={eyebrow}
        title={`${asset.symbol} · ${asset.name}`}
        summary={assetSummary(asset, money)}
        info="Os números vêm do que o Prumo guarda: o fechamento de cada pregão da B3, o preço ao vivo, os balanços da CVM e os proventos que a B3 lista. Nada aqui é recomendação."
        infoLabel="De onde vêm os números"
        actions={
          <>
            <MagneticButton
              variant={asset.followed ? "ghost" : "soft"}
              magnetic={false}
              loading={toggle.isPending}
              aria-pressed={asset.followed}
              onClick={() => toggle.mutate({ symbol: asset.symbol, follow: !asset.followed })}
            >
              {asset.followed ? "Seguindo" : "Seguir"}
            </MagneticButton>
            {asset.asset_id ? (
              <a className="link-btn" href="#/carteira">
                Na sua carteira
              </a>
            ) : (
              <button type="button" className="link-btn" onClick={() => setAdding(true)}>
                Adicionar à carteira
              </button>
            )}
            <a className="link-btn" href={`#/analise/comparar?ativos=${asset.symbol}`}>
              Comparar
            </a>
            <MarketLinks current="ativo" />
          </>
        }
      />
      {toggle.isError && (
        <p className="form-error" role="alert">
          {errorMessage(toggle.error)}
        </p>
      )}
      {asset.judicial_recovery && <p className="inline-notice">Em recuperação judicial, segundo o cadastro da CVM.</p>}
      <StatStrip items={stats(asset)} />
      <Grid cols={2}>
        <Panel title="Indicadores" subtitle="Razões em %, múltiplos em ×; “—” é número que não existe para o papel (o motivo fica no cursor e para o leitor de tela).">
          <IndicatorGrid asset={asset} />
        </Panel>
        <Panel className="market-fundamentals">
          <FundamentalsSection symbol={asset.symbol} assetClass={assetClass} price={asset.now.price} />
        </Panel>
      </Grid>
      {/* As seções da folha do ativo, na ordem da folha: os meses (a mais alta)
          à esquerda; as curtas (notícias e número mágico) empilhadas à direita,
          na mesma altura; os imóveis, uma tabela larga, na linha inteira (já
          vêm num painel próprio, sem moldura em volta). */}
      <Grid cols={2} className="market-sections">
        <Panel className="market-section">
          <TypicalMonthsSection symbol={asset.symbol} assetClass={assetClass} listedOnB3 />
        </Panel>
        <div className="market-stack">
          <Panel className="market-section">
            <NewsSection symbol={asset.symbol} />
          </Panel>
          {assetClass === "br_reits" && (
            <Panel className="market-section">
              <MagicNumberSection symbol={asset.symbol} assetClass={assetClass} />
            </Panel>
          )}
        </div>
        {assetClass === "br_reits" && (
          <div className="span-full market-properties">
            <FundPropertiesSection symbol={asset.symbol} assetClass={assetClass} />
          </div>
        )}
      </Grid>
      <FundamentalsYearly symbol={asset.symbol} assetClass={assetClass} />
      <ReturnsPanel keys={[`${asset.symbol}:${assetClass}`]} />
      <AddAssetSheet
        open={adding}
        initialClass={assetClass}
        initialSymbol={asset.symbol}
        onClose={() => setAdding(false)}
        onCreated={() => {
          setAdding(false);
          navigate("carteira");
        }}
      />
    </Page>
  );
}
