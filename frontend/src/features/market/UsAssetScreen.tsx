import { useState } from "react";
import { useUsProfile } from "../../api/assetProfile";
import { useAssetChanges } from "../../api/assistants";
import { errorMessage } from "../../api/client";
import { useIconIndex } from "../../api/iconsQueries";
import { useUsReferences } from "../../api/priceReferences";
import { useUsAsset } from "../../api/usFundamentals";
import type { UsAsset } from "../../api/usFundamentalsTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { Delta } from "../../components/Delta";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { CriteriaSection } from "./CriteriaSection";
import { NearViewport } from "../../components/NearViewport";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { assetSheetHref } from "../../lib/assetPage";
import { moneyIn } from "../../lib/currency";
import { isoDay } from "../../lib/dates";
import { formatDateTime, formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { navigate } from "../../lib/route";
import { ReturnsPanel } from "../compare/ReturnsPanel";
import { FundamentalsYearly } from "../fundamentals/FundamentalsHistory";
import { FundamentalsSection } from "../fundamentals/FundamentalsSection";
import { TypicalMonthsSection } from "../income/TypicalMonthsSection";
import { AssistantChangesNotice } from "../assistants/AssistantChangesNotice";
import { MOVEMENT_SECTION_ID } from "../movement/movementLinks";
import { COVERAGE_TEXT } from "../movement/movementText";
import "../movement/movement.css";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { HeldNotice } from "./HeldNotice";
import { MarketSearch } from "./MarketParts";
import { PageIndex, type IndexItem } from "./PageIndex";
import { COMPANY_SECTION_ID, UsProfilePanel } from "./ProfilePanel";
import { UsReferencesPanel } from "./ReferencesPanel";
import { REFERENCES_SECTION_ID } from "./referencesText";
import { useSectionArrival } from "./useSectionArrival";
import { StudyListAction } from "./StudyListAction";
import { usAssetSummary } from "./usAssetStory";
import "./assetPage.css";
import "./market.css";

/** O preço de agora em dólar, a variação sobre o fechamento anterior e o valor em reais. */
function PriceStat({ asset }: Readonly<{ asset: UsAsset }>) {
  const money = useMoney();
  const now = asset.now;
  if (!now) return <>—</>;
  const cash = moneyIn(money, now.currency);
  const reference = now.previous_date ? `do fechamento de ${isoDay(now.previous_date, true)}` : "do fechamento anterior";
  return (
    <>
      <PriceFlash value={now.price}>{cash.perShare(now.price)}</PriceFlash>
      {now.day_change !== null && (
        <span className="market-stat__delta">
          <Delta value={now.day_change * 100} format={(m) => formatPercent(m, 2)} reference={reference} better="none" />
        </span>
      )}
    </>
  );
}

function stats(asset: UsAsset, brl: string | null): Stat[] {
  const now = asset.now;
  const detail = now ? `cotação do Yahoo, ${formatDateTime(now.as_of)}` : "sem cotação agora";
  const items: Stat[] = [{ id: "price", label: "Preço", value: <PriceStat asset={asset} />, detail }];
  if (brl && asset.usd_brl) {
    items.push({
      id: "brl",
      label: "Em reais",
      value: brl,
      detail: `câmbio de ${asset.usd_brl.rate.toLocaleString("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 4 })} (${formatDateTime(asset.usd_brl.as_of)})`,
    });
  }
  return items;
}

/** As âncoras dos blocos de baixo. */
const SECTION = { criteria: "seus-criterios", fundamentals: "fundamentos", income: "proventos", yearly: "historico-anual", returns: "rentabilidade" } as const;

/** O índice da página dos EUA, na ordem dos blocos (ativo/designer.md § 1.1). */
const INDEX: IndexItem[] = [
  { id: COMPANY_SECTION_ID, label: "A empresa" },
  { id: REFERENCES_SECTION_ID, label: "Referências de preço" },
  { id: MOVEMENT_SECTION_ID, label: "Movimento do preço" },
  { id: SECTION.criteria, label: "Seus critérios" },
  { id: SECTION.fundamentals, label: "Fundamentos" },
  { id: SECTION.income, label: "Proventos", within: SECTION.fundamentals },
  { id: SECTION.yearly, label: "Histórico anual" },
  { id: SECTION.returns, label: "Rentabilidade" },
];

/** O papel que não abriu: não está na B3 nem nos EUA (404) ou o servidor falhou. */
function UsAssetNotFound({ symbol, error }: Readonly<{ symbol: string; error: Error | null }>) {
  const notFound = error !== null && "status" in error && error.status === 404;
  return (
    <Page className="market">
      <PageHeader title={symbol} />
      <Panel title={notFound ? `Não encontrei ${symbol} na B3 nem nos EUA` : "Não consegui abrir o ativo agora"}>
        {notFound && <HeldNotice symbol={symbol} />}
        <p className="field__hint">
          {notFound ? "A página cobre ações e FIIs da B3 e ações e REITs dos EUA. Confira o ticker ou busque de novo." : errorMessage(error)}
        </p>
        <MarketSearch />
      </Panel>
    </Page>
  );
}

/** Adicionar à carteira (ou, se já está, a folha do ativo nela) e Comparar. */
function UsAssetActions({ asset, onAdd }: Readonly<{ asset: UsAsset; onAdd: () => void }>) {
  return (
    <>
      {asset.asset_id ? (
        <a className="link-btn" href={assetSheetHref({ id: asset.asset_id, symbol: asset.symbol })}>
          Na sua carteira
        </a>
      ) : (
        <button type="button" className="link-btn" onClick={onAdd}>
          Adicionar à carteira
        </button>
      )}
      <a className="link-btn" href={`#/mercado/comparar?ativos=${asset.symbol}:${asset.class}`}>
        Comparar
      </a>
    </>
  );
}

/** Os blocos de baixo da página, cada um montando perto da tela. */
function UsAssetSections({ asset, ready }: Readonly<{ asset: UsAsset; ready: boolean }>) {
  const assetClass = asset.class;
  return (
    <>
      <NearViewport id={SECTION.fundamentals} height={620} ready={ready}>
        <Grid cols={2}>
          <Panel className="market-fundamentals">
            <FundamentalsSection symbol={asset.symbol} assetClass={assetClass} price={asset.now?.price ?? null} />
          </Panel>
          <Panel id={SECTION.income} tabIndex={-1} className="market-section">
            <TypicalMonthsSection symbol={asset.symbol} assetClass={assetClass} listedOnB3={false} />
          </Panel>
        </Grid>
      </NearViewport>
      <NearViewport id={SECTION.yearly} height={900} ready={ready}>
        <FundamentalsYearly symbol={asset.symbol} assetClass={assetClass} />
      </NearViewport>
      <NearViewport id={SECTION.returns} height={420} ready={ready}>
        <ReturnsPanel keys={[`${asset.symbol}:${assetClass}`]} />
      </NearViewport>
    </>
  );
}

/**
 * A página de um papel dos EUA (`#/mercado/ativo/AAPL`): o preço em dólar (e
 * em reais), o que a empresa é e as referências de preço (Bazin e Graham em
 * dólar), os seus critérios, os fundamentos da SEC, os meses em que costuma
 * pagar, o histórico ano a ano e a rentabilidade. Abrir a página pede a
 * leitura da SEC (em até um minuto). O teto nos EUA é por valor próprio, só na
 * carteira; "comprar", nunca.
 */
export function UsAssetScreen({ symbol }: Readonly<{ symbol: string }>) {
  const upper = symbol.toUpperCase();
  const query = useUsAsset(upper);
  // Saem junto com o papel: só precisam do símbolo.
  const profile = useUsProfile(upper);
  const references = useUsReferences(upper);
  // O que o assistente mudou aqui (a faixa e o rastro do teto leem da mesma chave).
  useAssetChanges("us", upper);
  useIconIndex();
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
  if (!asset) return <UsAssetNotFound symbol={upper} error={query.error} />;

  const assetClass = asset.class;
  const brlValue = asset.now && asset.usd_brl && asset.now.currency === "USD" ? money.brl(asset.now.price * asset.usd_brl.rate) : null;
  const eyebrow = [assetClass === "us_reits" ? "REIT dos EUA" : "Ação dos EUA", asset.sic_description].filter(Boolean).join(" · ");
  return (
    <Page className="market asset-page">
      <PageHeader
        eyebrow={eyebrow}
        icon={<AssetIcon symbol={asset.symbol} name={asset.name} assetClass={assetClass} size="xl" priority />}
        title={asset.name ? `${asset.symbol} · ${asset.name}` : asset.symbol}
        summary={usAssetSummary(asset, money)}
        info="Os números vêm do que o Prumo guarda: a cotação do Yahoo, o câmbio do dia e os balanços que a empresa entrega à SEC (10-K e 10-Q, em XBRL). Nada aqui é recomendação."
        infoLabel="De onde vêm os números"
        actions={<UsAssetActions asset={asset} onAdd={() => setAdding(true)} />}
      />
      {/* O que o assistente mudou aqui, antes do painel Lista de estudo que mostra o estado. */}
      <AssistantChangesNotice market="us" symbol={asset.symbol} />
      <StatStrip items={stats(asset, brlValue)} />
      {!asset.asset_id && <StudyListAction symbol={asset.symbol} assetClass={assetClass === "us_reits" ? "us_reits" : "intl_stocks"} />}
      <PageIndex items={INDEX} />
      <Grid cols={2} className="asset-page__top">
        <UsProfilePanel symbol={asset.symbol} />
        <UsReferencesPanel symbol={asset.symbol} livePrice={asset.now?.currency === "USD" ? asset.now.price : null} />
      </Grid>
      {/* Quem procura o movimento de um papel dos EUA acha o porquê de não haver, não um bloco que falta. */}
      <Panel id={MOVEMENT_SECTION_ID} tabIndex={-1} title="Movimento do preço">
        <p className="movement-section__out">{COVERAGE_TEXT.us}</p>
      </Panel>
      <CriteriaSection
        symbol={asset.symbol}
        market="us"
        usClass={assetClass === "us_reits" ? "us_reits" : "intl_stocks"}
        onAdd={() => setAdding(true)}
      />
      <UsAssetSections asset={asset} ready={firstScreen} />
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
