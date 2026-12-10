import { useId, useState } from "react";
import type { AssetClass } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { errorMessage } from "../../api/client";
import { useFollows, useFollowToggle } from "../../api/market";
import type { Follow } from "../../api/marketTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Delta } from "../../components/Delta";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { isoDay } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { QuestionnaireCell } from "../answers/QuestionnaireCell";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { IndicatorValue } from "./MarketParts";
import { followsSummary } from "./marketStory";
import { StudyListPanel } from "./StudyListPanel";
import { assetPath, INDICATOR, KIND_LABEL, opensMarketPage } from "./marketText";
import "./market.css";

/** A variação do dia com o sentido escrito: "▲ 1,20% acima do fechamento de 27/11". */
export function DayChange({ follow }: Readonly<{ follow: Follow }>) {
  const now = follow.asset?.now;
  if (now?.day_change == null) return <span title="sem fechamento anterior">—</span>;
  const reference = now.previous_date ? `do fechamento de ${isoDay(now.previous_date)}` : "do fechamento anterior";
  return <Delta value={now.day_change * 100} format={(m) => formatPercent(m, 2)} reference={reference} better="none" />;
}

/** O título do painel da tabela: quantos ativos estão seguidos. */
function followedTitle(count: number): string {
  if (count === 0) return "Seguidos";
  return `${count} ${plural(count, ["ativo seguido", "ativos seguidos"])}`;
}

function FollowSearch() {
  const id = useId();
  const [text, setText] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const toggle = useFollowToggle();
  return (
    <div className="market-search">
      <SymbolCombobox
        id={id}
        label="Seguir um ativo da B3"
        placeholder="PETR4, KNRI11…"
        value={text}
        onChange={(next) => {
          setText(next);
          setNotice(null);
        }}
        onSelect={(suggestion) => {
          setText("");
          if (!opensMarketPage(suggestion)) {
            setNotice("Dá para seguir ações e FIIs da B3.");
            return;
          }
          toggle.mutate(
            { symbol: suggestion.symbol, follow: true },
            {
              onSuccess: () => setNotice(`${suggestion.symbol} entrou nos seguidos.`),
              onError: (error) => setNotice(errorMessage(error)),
            },
          );
        }}
      />
      {notice && <output className="field__hint market-search__notice">{notice}</output>}
    </div>
  );
}

/** A classe do seguido, pelo tipo da linha do mercado; fora da tabela, o palpite pelo ticker. */
function followClass(f: Follow): AssetClass | undefined {
  if (!f.asset) return undefined;
  return f.asset.kind === "fund" ? "br_reits" : "br_stocks";
}

/** As colunas da tabela de seguidos; `onUnfollow` deixa de seguir o ativo da linha. */
function followColumns(money: Money, onUnfollow: (symbol: string) => void): DataColumn<Follow>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      cell: (f) => (
        <span className="market-asset market-asset--icon">
          <AssetIcon symbol={f.symbol} name={f.asset?.name ?? f.symbol} assetClass={followClass(f)} size="sm" />
          <a className="market-asset__symbol" href={`#/${assetPath(f.symbol)}`}>
            {f.symbol}
          </a>
          <span className="market-asset__name">
            {f.asset ? `${f.asset.name} · ${KIND_LABEL[f.asset.kind]}` : "fora da tabela do mercado agora"}
            {f.asset?.in_portfolio && " · na carteira"}
          </span>
        </span>
      ),
    },
    {
      key: "price",
      label: "Preço",
      align: "end",
      cell: (f) =>
        f.asset ? (
          <span className="market-price">
            {/* O preço que muda (ao vivo, a cada 30 s) pisca na cor do sentido, com a seta; com o olho fechado, não. */}
            <PriceFlash value={f.asset.now.price}>{money.brl(f.asset.now.price)}</PriceFlash>
            <span className="market-price__source">{f.asset.now.source === "live" ? "ao vivo" : `fech. ${isoDay(f.asset.price_date)}`}</span>
          </span>
        ) : (
          "—"
        ),
    },
    { key: "day", label: "No dia", align: "end", cell: (f) => <DayChange follow={f} /> },
    {
      key: "dy",
      label: INDICATOR.dividend_yield.label,
      align: "end",
      cell: (f) => (f.asset ? <IndicatorValue row={f.asset} indicator="dividend_yield" /> : "—"),
    },
    {
      key: "ratio",
      label: "P/L ou P/VP",
      align: "end",
      cell: (f) => {
        if (!f.asset) return "—";
        const indicator = f.asset.kind === "fund" ? "price_to_book" : "price_to_earnings";
        return (
          <span>
            <span className="market-ratio-label">{INDICATOR[indicator].label} </span>
            <IndicatorValue row={f.asset} indicator={indicator} />
          </span>
        );
      },
    },
    {
      key: "liquidity",
      label: "Liquidez",
      align: "end",
      wideOnly: true,
      cell: (f) => (f.asset ? <IndicatorValue row={f.asset} indicator="liquidity" /> : "—"),
    },
    {
      key: "questionnaire",
      label: "Questionário",
      cell: (f) => <QuestionnaireCell symbol={f.symbol} progress={f.questionnaire} inPortfolio={f.asset?.in_portfolio === true} />,
    },
    {
      key: "unfollow",
      label: "Ação",
      align: "end",
      cell: (f) => (
        <button type="button" className="link-btn market-unfollow" onClick={() => onUnfollow(f.symbol)}>
          Deixar de seguir<span className="sr-only"> {f.symbol}</span>
        </button>
      ),
    },
  ];
}

/**
 * Ativos seguidos fora da carteira (`#/mercado/seguidos`): preço de agora,
 * variação do dia, DY de 12 meses e P/L (ação) ou P/VP (FII), com o link para
 * a página do ativo. Embaixo, a lista de estudo dos EUA (até 100 papéis com
 * a régua e a renda por cota). Não entram no aporte nem no patrimônio.
 */
export function FollowsScreen() {
  const follows = useFollows();
  const toggle = useFollowToggle();
  const money = useMoney();
  const list = follows.data?.follows ?? [];

  return (
    <Page className="market">
      <PageHeader
        title="Como estão os ativos que você segue?"
        summary={follows.data ? followsSummary(list) : undefined}
        info="Ativos que você acompanha sem ter na carteira: não entram no aporte nem no patrimônio. O preço segue o ao vivo do Prumo (com o atraso do dado gratuito); fora do pregão, vale o fechamento da B3."
        infoLabel="Sobre os seguidos"
      />
      <Panel title="Seguir" compact>
        <FollowSearch />
      </Panel>
      <Panel
        title={followedTitle(list.length)}
        subtitle="Preço de agora, variação sobre o fechamento anterior, DY de 12 meses e P/L (ações) ou P/VP (FIIs)."
      >
        {follows.isPending && <Skeleton height={120} />}
        {follows.isError && (
          <p className="form-error" role="alert">
            {errorMessage(follows.error)}
          </p>
        )}
        {follows.data && (
          <DataTable
            caption="Ativos seguidos"
            columns={followColumns(money, (symbol) => toggle.mutate({ symbol, follow: false }))}
            rows={list}
            rowKey={(f) => f.symbol}
            cozy
            empty="Nenhum ativo seguido. Busque acima, ou siga pela página de um ativo ou pelo rastreador."
          />
        )}
        {toggle.isError && (
          <p className="form-error" role="alert">
            {errorMessage(toggle.error)}
          </p>
        )}
      </Panel>
      <StudyListPanel />
    </Page>
  );
}
