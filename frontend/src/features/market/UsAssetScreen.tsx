import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useUsAsset } from "../../api/usFundamentals";
import type { UsAsset } from "../../api/usFundamentalsTypes";
import { Delta } from "../../components/Delta";
import { Grid, Page, PageHeader, Panel, StatStrip, type Stat } from "../../components/Layout";
import { CriteriaSection } from "./CriteriaSection";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { moneyIn } from "../../lib/currency";
import { isoDay } from "../../lib/dates";
import { formatDateTime, formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { navigate } from "../../lib/route";
import { ReturnsPanel } from "../compare/ReturnsPanel";
import { FundamentalsYearly } from "../fundamentals/FundamentalsHistory";
import { FundamentalsSection } from "../fundamentals/FundamentalsSection";
import { TypicalMonthsSection } from "../income/TypicalMonthsSection";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { MarketSearch } from "./MarketParts";
import { StudyListAction } from "./StudyListAction";
import { usAssetSummary } from "./usAssetStory";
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

/**
 * A página de um papel dos EUA (`#/mercado/ativo/AAPL`): o preço em dólar (e
 * em reais), os fundamentos da SEC, o histórico ano a ano, os meses em que
 * costuma pagar e a rentabilidade. Abrir a página pede a leitura da SEC (em
 * até um minuto). Sem teto, sem "comprar".
 */
export function UsAssetScreen({ symbol }: Readonly<{ symbol: string }>) {
  const upper = symbol.toUpperCase();
  const query = useUsAsset(upper);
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
        <Panel title={notFound ? `Não encontrei ${upper} na B3 nem nos EUA` : "Não consegui abrir o ativo agora"}>
          <p className="field__hint">
            {notFound ? "A página cobre ações e FIIs da B3 e ações e REITs dos EUA. Confira o ticker ou busque de novo." : errorMessage(query.error)}
          </p>
          <MarketSearch />
        </Panel>
      </Page>
    );
  }

  const assetClass = asset.class;
  const brlValue = asset.now && asset.usd_brl && asset.now.currency === "USD" ? money.brl(asset.now.price * asset.usd_brl.rate) : null;
  const eyebrow = [assetClass === "us_reits" ? "REIT dos EUA" : "Ação dos EUA", asset.sic_description].filter(Boolean).join(" · ");
  return (
    <Page className="market">
      <PageHeader
        eyebrow={eyebrow}
        title={asset.name ? `${asset.symbol} · ${asset.name}` : asset.symbol}
        summary={usAssetSummary(asset, money)}
        info="Os números vêm do que o Prumo guarda: a cotação do Yahoo, o câmbio do dia e os balanços que a empresa entrega à SEC (10-K e 10-Q, em XBRL). Nada aqui é recomendação."
        infoLabel="De onde vêm os números"
        actions={
          <>
            {asset.asset_id ? (
              <a className="link-btn" href="#/carteira">
                Na sua carteira
              </a>
            ) : (
              <button type="button" className="link-btn" onClick={() => setAdding(true)}>
                Adicionar à carteira
              </button>
            )}
            <a className="link-btn" href={`#/mercado/comparar?ativos=${asset.symbol}:${assetClass}`}>
              Comparar
            </a>
          </>
        }
      />
      <StatStrip items={stats(asset, brlValue)} />
      {!asset.asset_id && <StudyListAction symbol={asset.symbol} assetClass={assetClass === "us_reits" ? "us_reits" : "intl_stocks"} />}
      <CriteriaSection
        symbol={asset.symbol}
        market="us"
        usClass={assetClass === "us_reits" ? "us_reits" : "intl_stocks"}
        onAdd={() => setAdding(true)}
      />
      <Grid cols={2}>
        <Panel className="market-fundamentals">
          <FundamentalsSection symbol={asset.symbol} assetClass={assetClass} price={asset.now?.price ?? null} />
        </Panel>
        <Panel className="market-section">
          <TypicalMonthsSection symbol={asset.symbol} assetClass={assetClass} listedOnB3={false} />
        </Panel>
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
