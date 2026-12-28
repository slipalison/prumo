import { useId, useState } from "react";
import type { AssetClass } from "../../api/types";
import type { Seal } from "../../api/sealTypes";
import { useSeals } from "../../api/sealQueries";
import { AssetIcon } from "../../components/AssetIcon";
import { errorMessage } from "../../api/client";
import { useFollows, useFollowToggle } from "../../api/market";
import type { Follow, MarketAsset } from "../../api/marketTypes";
import { usePortfolioMovement } from "../../api/movement";
import type { SessionState } from "../../api/movementTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Delta } from "../../components/Delta";
import { InfoTip } from "../../components/InfoTip";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { PriceFlash } from "../../components/PriceFlash";
import { Skeleton } from "../../components/Skeleton";
import { assetPath } from "../../lib/assetPage";
import { isoDay } from "../../lib/dates";
import { formatPercent, plural } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import type { SortSpec } from "../../lib/sort";
import { useSort, useStableOrder } from "../../lib/useSort";
import { QuestionnaireCell, QuestionnaireScoreCell } from "../answers/QuestionnaireCell";
import { answeredShare, listScoreValue, SCORE_COLUMN_INFO } from "../answers/answersStory";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { AssetSealHead } from "../seal/AssetSealHead";
import { sealHref } from "../seal/sealLinks";
import { SealLevel } from "../seal/SealLevel";
import { SealReadError } from "../seal/SealReadError";
import { priceLabel } from "./followDay";
import { IndicatorValue } from "./MarketParts";
import { followsSummary } from "./marketStory";
import { StudyListPanel } from "./StudyListPanel";
import { INDICATOR, KIND_LABEL, opensMarketPage } from "./marketText";
import "./market.css";

/** A variação do dia com o sentido escrito: "▲ 1,20% acima do fechamento de 27/11". */
export function FollowDayChange({ follow }: Readonly<{ follow: Follow }>) {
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

/** O múltiplo da coluna "P/L ou P/VP": P/VP no FII, P/L na ação. */
function ratioIndicator(asset: MarketAsset): "price_to_book" | "price_to_earnings" {
  return asset.kind === "fund" ? "price_to_book" : "price_to_earnings";
}

/** A classe do seguido, pelo tipo da linha do mercado; fora da tabela, o palpite pelo ticker. */
function followClass(f: Follow): AssetClass | undefined {
  if (!f.asset) return undefined;
  return f.asset.kind === "fund" ? "br_reits" : "br_stocks";
}

/**
 * A ordem dos seguidos (`mercado.seguidos`): padrão pelo ticker, como o
 * servidor manda. "P/L ou P/VP" ordena pelo número escrito na célula (os dois
 * múltiplos juntos, porque a célula também mistura).
 */
const FOLLOW_SORT: SortSpec<Follow> = {
  id: "mercado.seguidos",
  defaultIs: { by: "symbol", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (f) => f.symbol },
    { key: "price", label: "Preço", kind: "number", value: (f) => f.asset?.now.price },
    { key: "day", label: "No dia", kind: "number", value: (f) => f.asset?.now.day_change },
    { key: "dy", label: INDICATOR.dividend_yield.long, kind: "number", value: (f) => f.asset?.values.dividend_yield },
    {
      key: "ratio",
      label: "P/L ou P/VP",
      kind: "number",
      value: (f) => (f.asset ? f.asset.values[ratioIndicator(f.asset)] : null),
    },
    { key: "liquidity", label: INDICATOR.liquidity.long, kind: "number", value: (f) => f.asset?.values.liquidity },
    { key: "questionnaire", label: "Questionário", kind: "number", value: (f) => answeredShare(f.questionnaire) },
    { key: "score", label: "Nota", kind: "number", value: (f) => listScoreValue(f.questionnaire) },
  ],
};

/** O selo sob o nome, com o que falta; tocar leva à seção do selo na página do ativo. */
function FollowSeal({ symbol, seal }: Readonly<{ symbol: string; seal: Seal | undefined }>) {
  if (!seal) return <SealLevel seal={null} />;
  return (
    <a className="seal-link" href={sealHref(symbol)}>
      <span className="sr-only">{symbol}: ver o Selo Prumo. </span>
      <SealLevel seal={seal} withReason />
    </a>
  );
}

/** Sem selo lido ainda: a mesma lista vazia a cada desenho. */
const NO_SEALS: Readonly<Record<string, Seal>> = {};

type FollowColumnsProps = {
  money: Money;
  /** O relógio do pregão no servidor; `undefined` a caminho ou fora do ar. */
  clock: SessionState | undefined;
  /** Os selos lidos; vazio enquanto não chegam (a linha guarda o lugar) e na falha. */
  seals: Readonly<Record<string, Seal>>;
  /** Deixa de seguir o ativo da linha. */
  onUnfollow: (symbol: string) => void;
};

/** As colunas da tabela de seguidos. */
function followColumns({ money, clock, seals, onUnfollow }: FollowColumnsProps): DataColumn<Follow>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      headerInfo: <AssetSealHead />,
      rowHeader: true,
      sortBy: "symbol",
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
          <FollowSeal symbol={f.symbol} seal={seals[f.symbol]} />
        </span>
      ),
    },
    {
      key: "price",
      label: "Preço",
      align: "end",
      sortBy: "price",
      cell: (f) =>
        f.asset ? (
          <span className="market-price">
            {/* O preço que muda (ao vivo, a cada 30 s) pisca na cor do sentido, com a seta; com o olho fechado, não. */}
            <PriceFlash value={f.asset.now.price}>{money.brl(f.asset.now.price)}</PriceFlash>
            <span className="market-price__source">{priceLabel(f.asset, clock)}</span>
          </span>
        ) : (
          "—"
        ),
    },
    { key: "day", label: "No dia", align: "end", cell: (f) => <FollowDayChange follow={f} />, sortBy: "day" },
    {
      key: "dy",
      label: INDICATOR.dividend_yield.label,
      align: "end",
      sortBy: "dy",
      cell: (f) => (f.asset ? <IndicatorValue row={f.asset} indicator="dividend_yield" /> : "—"),
    },
    {
      key: "ratio",
      label: "P/L ou P/VP",
      align: "end",
      sortBy: "ratio",
      cell: (f) => {
        if (!f.asset) return "—";
        const indicator = ratioIndicator(f.asset);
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
      sortBy: "liquidity",
      cell: (f) => (f.asset ? <IndicatorValue row={f.asset} indicator="liquidity" /> : "—"),
    },
    {
      key: "questionnaire",
      label: "Questionário",
      sortBy: "questionnaire",
      cell: (f) => <QuestionnaireCell symbol={f.symbol} progress={f.questionnaire} inPortfolio={f.asset?.in_portfolio === true} />,
    },
    {
      key: "score",
      label: "Nota",
      sortBy: "score",
      headerInfo: <InfoTip label="Sobre a nota do questionário">{SCORE_COLUMN_INFO}</InfoTip>,
      cell: (f) => <QuestionnaireScoreCell symbol={f.symbol} progress={f.questionnaire} inPortfolio={f.asset?.in_portfolio === true} />,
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
  // De quando são os preços: o mesmo relógio da Carteira.
  const movement = usePortfolioMovement();
  const clock = movement.data?.session_state;
  const toggle = useFollowToggle();
  const money = useMoney();
  const list = follows.data?.follows ?? [];
  const sort = useSort(FOLLOW_SORT, { count: list.length });
  const seals = useSeals(list.map((f) => f.symbol));
  const rows = useStableOrder(list, (f) => f.symbol, FOLLOW_SORT, sort.state);

  return (
    <Page className="market">
      <PageHeader
        title="Como estão os ativos que você segue?"
        summary={follows.data && !movement.isPending ? followsSummary(list, clock) : undefined}
        info="Ativos que você acompanha sem ter na carteira: não entram no aporte nem no patrimônio. O preço segue o ao vivo do Prumo (com o atraso do dado gratuito); fora do pregão, vale o fechamento da B3."
        infoLabel="Sobre os seguidos"
      />
      <Panel title="Seguir" compact>
        <FollowSearch />
      </Panel>
      <Panel
        title={followedTitle(list.length)}
        subtitle="Preço de agora, variação sobre o fechamento anterior, DY de 12 meses, P/L (ações) ou P/VP (FIIs) e o Selo Prumo."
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
            columns={followColumns({ money, clock, seals: seals.data?.seals ?? NO_SEALS, onUnfollow: (symbol) => toggle.mutate({ symbol, follow: false }) })}
            rows={rows}
            rowKey={(f) => f.symbol}
            sorting={sort}
            cozy
            empty="Nenhum ativo seguido. Busque acima, ou siga pela página de um ativo ou pelo rastreador."
          />
        )}
        {seals.isError && !seals.data && <SealReadError onRetry={() => void seals.refetch()} />}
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
