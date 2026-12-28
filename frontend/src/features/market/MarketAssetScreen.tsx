import { useState } from "react";
import { useMarketProfile } from "../../api/assetProfile";
import { useAssetChanges } from "../../api/assistants";
import { errorMessage } from "../../api/client";
import { useIconIndex } from "../../api/iconsQueries";
import { useFollowToggle, useMarketAsset } from "../../api/market";
import { useMarketReferences } from "../../api/priceReferences";
import { useSeal } from "../../api/sealQueries";
import type { Indicator, MarketAsset } from "../../api/marketTypes";
import type { AssetClass } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { Delta } from "../../components/Delta";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { CriteriaSection } from "./CriteriaSection";
import { MagneticButton } from "../../components/MagneticButton";
import { NearViewport } from "../../components/NearViewport";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { TermById } from "../../components/TermText";
import { assetSheetHref } from "../../lib/assetPage";
import { isoDay } from "../../lib/dates";
import { jumpToSection } from "../../lib/jumpTo";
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
import { AssistantChangesNotice } from "../assistants/AssistantChangesNotice";
import { MOVEMENT_SECTION_ID } from "../movement/movementLinks";
import { MovementSection } from "../movement/MovementSection";
import { movementStat } from "../movement/MovementStat";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { SEAL_SECTION_ID } from "../seal/sealLinks";
import { SealLevel } from "../seal/SealLevel";
import { SealSection } from "../seal/SealSection";
import { HeldNotice } from "./HeldNotice";
import { IndicatorValue, MarketSearch } from "./MarketParts";
import { assetSummary } from "./marketStory";
import { gapText, INDICATOR, INDICATORS, KIND_LABEL, marked } from "./marketText";
import { PageIndex, type IndexItem } from "./PageIndex";
import { COMPANY_SECTION_ID, FUND_SECTION_ID, MarketProfilePanel } from "./ProfilePanel";
import { MarketReferencesPanel } from "./ReferencesPanel";
import { REFERENCES_SECTION_ID } from "./referencesText";
import { useSectionArrival } from "./useSectionArrival";
import "./assetPage.css";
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
  const items: Stat[] = [{ id: "price", label: "Preço", value: <PriceStat asset={asset} />, detail: source }, movementStat(asset)];
  const picked: Indicator[] = universe === "funds" ? ["dividend_yield", "price_to_book", "liquidity"] : ["dividend_yield", "price_to_earnings", "price_to_book", "liquidity"];
  for (const indicator of picked) {
    items.push({
      id: indicator,
      label: INDICATOR[indicator].long,
      value: <IndicatorValue row={asset} indicator={indicator} />,
      detail: indicator === "liquidity" ? `média de ${asset.sessions} pregões` : undefined,
    });
  }
  // O nível do selo na primeira dobra, por último: é palavra, não número.
  items.push({ id: "seal", label: "Selo Prumo", value: <SealStat symbol={asset.symbol} />, detail: <SealStatDetail symbol={asset.symbol} /> });
  return items;
}

/** O nível do Selo Prumo na faixa de números. */
function SealStat({ symbol }: Readonly<{ symbol: string }>) {
  const seal = useSeal(symbol);
  if (seal.isPending) return <Skeleton width={96} height={22} />;
  return seal.data ? <SealLevel seal={seal.data} size="title" /> : <>—</>;
}

/** O caminho para a conta aberta, na mesma página; na falha, o porquê do "—". */
function SealStatDetail({ symbol }: Readonly<{ symbol: string }>) {
  const seal = useSeal(symbol);
  if (seal.isError && !seal.data) return <>não consegui ler agora</>;
  return (
    <button type="button" className="link-btn seal-stat__jump" onClick={() => jumpToSection(SEAL_SECTION_ID)}>
      ver os critérios
    </button>
  );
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
    </dl>
  );
}

type MarketAssetScreenProps = { symbol: string };

/** As âncoras dos blocos de baixo (o índice "Nesta página" e os lugares reservados). */
const SECTION = {
  criteria: "seus-criterios",
  indicators: "indicadores",
  yearly: "historico-anual",
  income: "proventos",
  news: "noticias",
  properties: "imoveis",
  returns: "rentabilidade",
} as const;

/** O índice da página, na ordem dos blocos (D1.1 e D1.3). */
function indexItems(fund: boolean): IndexItem[] {
  return [
    { id: fund ? FUND_SECTION_ID : COMPANY_SECTION_ID, label: fund ? "O fundo" : "A empresa" },
    { id: REFERENCES_SECTION_ID, label: "Referências de preço" },
    { id: MOVEMENT_SECTION_ID, label: "Movimento do preço" },
    { id: SEAL_SECTION_ID, label: "Selo Prumo" },
    { id: SECTION.criteria, label: "Seus critérios" },
    { id: SECTION.indicators, label: "Indicadores" },
    { id: SECTION.yearly, label: "Histórico anual" },
    { id: SECTION.income, label: "Proventos" },
    { id: SECTION.news, label: "Notícias", within: SECTION.income },
    ...(fund ? [{ id: SECTION.properties, label: "Imóveis", within: SECTION.income }] : []),
    { id: SECTION.returns, label: "Rentabilidade" },
  ];
}

/** O papel que não abriu: não está na B3 (404) ou o servidor falhou. */
function AssetNotFound({ symbol, error }: Readonly<{ symbol: string; error: Error | null }>) {
  const notFound = error !== null && "status" in error && error.status === 404;
  return (
    <Page className="market">
      <PageHeader title={symbol} />
      <Panel title={notFound ? `Não encontrei ${symbol} entre as ações e FIIs da B3` : "Não consegui abrir o ativo agora"}>
        {notFound && <HeldNotice symbol={symbol} />}
        <p className="field__hint">
          {notFound
            ? "A página cobre os papéis negociados nos últimos pregões (ações, units e FIIs). Confira o ticker ou busque de novo."
            : errorMessage(error)}
        </p>
        <MarketSearch />
      </Panel>
    </Page>
  );
}

type AssetActionsProps = { asset: MarketAsset; following: boolean; onFollow: () => void; onAdd: () => void };

/** Seguir, Adicionar à carteira (ou, se já está, a folha do ativo nela) e Comparar. */
function AssetActions({ asset, following, onFollow, onAdd }: Readonly<AssetActionsProps>) {
  return (
    <>
      <MagneticButton variant={asset.followed ? "ghost" : "soft"} magnetic={false} loading={following} aria-pressed={asset.followed} onClick={onFollow}>
        {asset.followed ? "Seguindo" : "Seguir"}
      </MagneticButton>
      {asset.asset_id ? (
        <a className="link-btn" href={assetSheetHref({ id: asset.asset_id, symbol: asset.symbol })}>
          Na sua carteira
        </a>
      ) : (
        <button type="button" className="link-btn" onClick={onAdd}>
          Adicionar à carteira
        </button>
      )}
      <a className="link-btn" href={`#/mercado/comparar?ativos=${asset.symbol}`}>
        Comparar
      </a>
    </>
  );
}

type AssetSectionsProps = {
  asset: MarketAsset;
  assetClass: AssetClass;
  fund: boolean;
  ready: boolean;
};

/** Os blocos de baixo da página, cada um montando perto da tela. */
function AssetSections({ asset, assetClass, fund, ready }: Readonly<AssetSectionsProps>) {
  return (
    <>
      {/* As seções do ativo na mesma ordem da folha do ativo (docs/design.md,
        "Página do ativo e seções da folha"): indicadores e fundamentos,
        histórico anual (e o desconto de holding), proventos (os meses e, no
        FII, o número mágico), notícias e, no FII, os imóveis. A
        rentabilidade, que a folha não tem, fecha a página. Cada bloco monta
        perto da tela, com o lugar reservado na altura de costume. */}
      <NearViewport id={SECTION.indicators} height={460} ready={ready}>
        <Grid cols={2}>
          <Panel title="Indicadores" subtitle="Razões em %, múltiplos em ×; o ⓘ de um “—” diz por que falta o número.">
            <IndicatorGrid asset={asset} />
          </Panel>
          <Panel className="market-fundamentals">
            <FundamentalsSection symbol={asset.symbol} assetClass={assetClass} price={asset.now.price} />
          </Panel>
        </Grid>
      </NearViewport>
      <NearViewport id={SECTION.yearly} height={fund ? 520 : 1100} ready={ready}>
        <FundamentalsYearly symbol={asset.symbol} assetClass={assetClass} />
      </NearViewport>
      {/* Os meses (a mais alta) à esquerda; o número mágico e as notícias,
        curtos, empilhados à direita, na mesma altura; os imóveis, uma tabela
        larga, na linha inteira (já vêm num painel próprio). */}
      <NearViewport id={SECTION.income} height={fund ? 760 : 300} ready={ready}>
        <Grid cols={2} className="market-sections">
          <Panel className="market-section">
            <TypicalMonthsSection symbol={asset.symbol} assetClass={assetClass} listedOnB3 />
          </Panel>
          <div className="market-stack">
            {fund && (
              <Panel className="market-section">
                <MagicNumberSection symbol={asset.symbol} assetClass={assetClass} />
              </Panel>
            )}
            <Panel id={SECTION.news} tabIndex={-1} className="market-section">
              <NewsSection symbol={asset.symbol} />
            </Panel>
          </div>
          {fund && (
            <div id={SECTION.properties} tabIndex={-1} className="span-full market-properties">
              <FundPropertiesSection symbol={asset.symbol} assetClass={assetClass} />
            </div>
          )}
        </Grid>
      </NearViewport>
      <NearViewport id={SECTION.returns} height={420} ready={ready}>
        <ReturnsPanel keys={[`${asset.symbol}:${assetClass}`]} />
      </NearViewport>
    </>
  );
}

/**
 * A página de qualquer ação ou FII da B3 (`#/mercado/ativo/<SÍMBOLO>`), na
 * ordem do resumo para o detalhe (ativo/designer.md § 1.1): o preço de agora,
 * o que a empresa ou o fundo é e as referências de preço lado a lado, o
 * movimento do preço, o Selo Prumo, os seus critérios, os indicadores e fundamentos, o histórico anual, os proventos, as
 * notícias (e os imóveis do FII) e a rentabilidade. Referência é pública (vale
 * dentro e fora da carteira); o teto continua só da carteira; "comprar", nunca.
 *
 * A primeira tela pede tudo de uma vez (o papel, o cadastro, as referências e
 * o índice dos logos); os blocos de baixo montam perto da tela.
 */
export function MarketAssetScreen({ symbol }: Readonly<MarketAssetScreenProps>) {
  const upper = symbol.toUpperCase();
  const query = useMarketAsset(upper);
  // Saem junto com o papel, não depois: só precisam do símbolo.
  const profile = useMarketProfile(upper);
  const references = useMarketReferences(upper);
  // O que o assistente mudou aqui (a faixa e o rastro do teto leem da mesma chave).
  useAssetChanges("b3", upper);
  useIconIndex();
  const toggle = useFollowToggle();
  const money = useMoney();
  const [adding, setAdding] = useState(false);
  const asset = query.data;
  const firstScreen = asset !== undefined && !profile.query.isPending && !references.isPending;
  useSectionArrival(asset !== undefined);

  if (query.isPending) {
    return (
      <Page className="market">
        <PageHeader title={upper} />
        <Skeleton height={160} />
      </Page>
    );
  }
  if (!asset) return <AssetNotFound symbol={upper} error={query.error} />;

  const assetClass = classOf(asset);
  const fund = asset.kind === "fund";
  const eyebrow = [KIND_LABEL[asset.kind], asset.sector, asset.segment].filter(Boolean).join(" · ");
  return (
    <Page className="market asset-page">
      <PageHeader
        eyebrow={eyebrow}
        icon={<AssetIcon symbol={asset.symbol} name={asset.name} assetClass={assetClass} size="xl" priority />}
        title={`${asset.symbol} · ${asset.name}`}
        summary={assetSummary(asset, money)}
        info="Os números vêm do que o Prumo guarda: o fechamento de cada pregão da B3, o preço ao vivo, os balanços da CVM e os proventos que a B3 lista. Nada aqui é recomendação."
        infoLabel="De onde vêm os números"
        actions={
          <AssetActions
            asset={asset}
            following={toggle.isPending}
            onFollow={() => toggle.mutate({ symbol: asset.symbol, follow: !asset.followed })}
            onAdd={() => setAdding(true)}
          />
        }
      />
      {toggle.isError && (
        <p className="form-error" role="alert">
          {errorMessage(toggle.error)}
        </p>
      )}
      {/* O que o assistente mudou aqui, colado aos botões do cabeçalho que a faixa explica. */}
      <AssistantChangesNotice market="b3" symbol={asset.symbol} />
      {asset.judicial_recovery && <p className="inline-notice">Em recuperação judicial, segundo o cadastro da CVM.</p>}
      <StatStrip items={stats(asset)} />
      <PageIndex items={indexItems(fund)} />
      <Grid cols={2} className="asset-page__top">
        <MarketProfilePanel symbol={asset.symbol} fund={fund} />
        <MarketReferencesPanel symbol={asset.symbol} livePrice={asset.now.price} />
      </Grid>
      <NearViewport id={MOVEMENT_SECTION_ID} height={1500} ready={firstScreen}>
        <MovementSection symbol={asset.symbol} />
      </NearViewport>
      <SealSection symbol={asset.symbol} />
      <CriteriaSection symbol={asset.symbol} market="b3" onAdd={() => setAdding(true)} />
      <AssetSections asset={asset} assetClass={assetClass} fund={fund} ready={firstScreen} />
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
