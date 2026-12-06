import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useFollowToggle, useMarketAsset } from "../../api/market";
import type { Indicator, MarketAsset } from "../../api/marketTypes";
import type { AssetClass } from "../../api/types";
import { Delta } from "../../components/Delta";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { CriteriaSection } from "./CriteriaSection";
import { MagneticButton } from "../../components/MagneticButton";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { TermById } from "../../components/TermText";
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
import { IndicatorValue, MarketSearch } from "./MarketParts";
import { assetSummary } from "./marketStory";
import { gapText, INDICATOR, INDICATORS, KIND_LABEL, marked } from "./marketText";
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
      <PriceFlash value={asset.now.price}>{money.brl(asset.now.price)}</PriceFlash>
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

/**
 * Todos os indicadores da tabela do mercado para o papel, número ou motivo.
 * Cada nome leva o termo do glossário (uma vez por termo no bloco); o
 * indicador sem número diz o porquê no ⓘ dele, ao toque e no teclado, em vez
 * de uma nota no subtítulo.
 */
function IndicatorGrid({ asset }: Readonly<{ asset: MarketAsset }>) {
  const universe = asset.kind === "fund" ? "funds" : "stocks";
  const withTerm = marked(INDICATORS[universe]);
  return (
    <dl className="market-indicators">
      {INDICATORS[universe].map((indicator) => {
        const meta = INDICATOR[indicator];
        const missing = asset.values[indicator] === undefined;
        return (
          <div key={indicator}>
            <dt>
              <TermById id={withTerm.has(indicator) ? meta.term : undefined}>{meta.long}</TermById>
            </dt>
            <dd>
              <IndicatorValue row={asset} indicator={indicator} />
              {missing && (
                <InfoTip label={`Por que ${meta.long} está sem número`} align="start">
                  Sem número: {gapText(asset.gaps[indicator])}.
                </InfoTip>
              )}
            </dd>
          </div>
        );
      })}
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
 * A página de qualquer ação ou FII da B3 (`#/mercado/ativo/<SÍMBOLO>`): o preço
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
        <PageHeader title={upper} />
        <Skeleton height={160} />
      </Page>
    );
  }
  if (!asset) {
    const notFound = query.error && "status" in query.error && query.error.status === 404;
    return (
      <Page className="market">
        <PageHeader title={upper} />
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
            <a className="link-btn" href={`#/mercado/comparar?ativos=${asset.symbol}`}>
              Comparar
            </a>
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
      <CriteriaSection symbol={asset.symbol} market="b3" onAdd={() => setAdding(true)} />
      {/* As seções do ativo na mesma ordem da folha do ativo (docs/design.md,
          "Página do ativo e seções da folha"): indicadores e fundamentos,
          histórico anual (e o desconto de holding), proventos (os meses e, no
          FII, o número mágico), notícias e, no FII, os imóveis. A
          rentabilidade, que a folha não tem, fecha a página. */}
      <Grid cols={2}>
        <Panel title="Indicadores" subtitle="Razões em %, múltiplos em ×; o ⓘ de um “—” diz por que falta o número.">
          <IndicatorGrid asset={asset} />
        </Panel>
        <Panel className="market-fundamentals">
          <FundamentalsSection symbol={asset.symbol} assetClass={assetClass} price={asset.now.price} />
        </Panel>
      </Grid>
      <FundamentalsYearly symbol={asset.symbol} assetClass={assetClass} />
      {/* Os meses (a mais alta) à esquerda; o número mágico e as notícias,
          curtos, empilhados à direita, na mesma altura; os imóveis, uma tabela
          larga, na linha inteira (já vêm num painel próprio). */}
      <Grid cols={2} className="market-sections">
        <Panel className="market-section">
          <TypicalMonthsSection symbol={asset.symbol} assetClass={assetClass} listedOnB3 />
        </Panel>
        <div className="market-stack">
          {assetClass === "br_reits" && (
            <Panel className="market-section">
              <MagicNumberSection symbol={asset.symbol} assetClass={assetClass} />
            </Panel>
          )}
          <Panel className="market-section">
            <NewsSection symbol={asset.symbol} />
          </Panel>
        </div>
        {assetClass === "br_reits" && (
          <div className="span-full market-properties">
            <FundPropertiesSection symbol={asset.symbol} assetClass={assetClass} />
          </div>
        )}
      </Grid>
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
