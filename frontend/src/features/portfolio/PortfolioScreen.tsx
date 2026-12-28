import { motion } from "motion/react";
import { useEffect, useEffectEvent, useMemo, useRef, useState, type ReactNode } from "react";
import { useSeals } from "../../api/sealQueries";
import type { Seal } from "../../api/sealTypes";
import type { Asset, AssetClass, ClassSummary, Portfolio } from "../../api/types";
import { AssetIcon } from "../../components/AssetIcon";
import { ClassBar } from "../../components/ClassBar";
import { GlassCard } from "../../components/GlassCard";
import { IconAlert, IconArrowDown, IconArrowRight, IconPlus } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { PriceFlash } from "../../components/PriceFlash";
import { ScoreBadge } from "../../components/ScoreBadge";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { Term } from "../../components/Term";
import { assetPage, sameTicker } from "../../lib/assetPage";
import { acceptsB3Listing, CLASS_META, classColor, isUsTreasury, nounOf, unitOf, type UnitKind } from "../../lib/assetClasses";
import { cx } from "../../lib/cx";
import { formatPercent, formatSignedPercent, PART_BREAK, plural } from "../../lib/format";
import { readIdeal, type IdealReading } from "../../lib/ideal";
import type { Money } from "../../lib/money";
import { listItem } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { assetName, isAboveCeiling, isCeilingUnavailable, needsRating, ratingIntro } from "../../lib/rating";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery, hashSegments } from "../../lib/route";
import { hasNegativeScore, isUnrated, receivesByScore } from "../../lib/score";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, useStableOrder, type SortControl } from "../../lib/useSort";
import "../ledger/ledger.css";
import { useIsAllScope } from "../../app/portfolioScope";
import { AutoChangesNotice } from "../autoAnswers/AutoChangesNotice";
import { EtfOfferNotice } from "../etf/EtfOfferNotice";
import { countingAutomatics } from "../autoAnswers/autoAnswersStory";
import { AllScopeNote } from "../portfolios/AllScope";
import { HoldingsSheet } from "../portfolios/HoldingsSheet";
import { AssetSealHead } from "../seal/AssetSealHead";
import { SealLevel } from "../seal/SealLevel";
import { SealNotice } from "../seal/SealNotice";
import { SealReadError } from "../seal/SealReadError";
import { sealable } from "../seal/useOwnSeals";
import { AddAssetSheet } from "./AddAssetSheet";
import { AssetRowPage } from "./AssetPageLink";
import { assetSortSpec, dayReadings, type DayReading } from "./assetSort";
import { ASSET_TAB_LABEL, parseAssetTab, type AssetTab } from "./assetTabs";
import { ClassGoalPanel } from "./ClassGoalPanel";
import { DayChange } from "./DayChange";
import { EditAssetSheet } from "./EditAssetSheet";
import { classOrder, classShares, gapPhrase, hasTargets, isOnTarget } from "./portfolioStory";
import { PortfolioStrip } from "./PortfolioStrip";
import { ShareCardAction } from "./share/ShareCardAction";
import { TodayPanel } from "./TodayPanel";
import { classHeadingId } from "./useClassTrace";
import { usePortfolioDay } from "./usePortfolioDay";

type PortfolioScreenProps = { portfolio: Portfolio };

/** A folha aberta no endereço (`#/carteira?ativo=KNRI11&aba=fundamentos`): o mapa de "Tudo" e um link guardado abrem nela. */
function sheetAddress(asset: Asset | null, tab: AssetTab | null): string {
  const params = new URLSearchParams();
  if (asset) params.set("ativo", asset.symbol ?? asset.id);
  if (tab) params.set("aba", tab);
  const query = params.toString();
  return `#/carteira${query ? `?${query}` : ""}`;
}

/** O ativo que o endereço pede, pelo ticker (sem caixa) ou pelo id. */
function assetFromAddress(assets: readonly Asset[], wanted: string | null): Asset | null {
  if (!wanted) return null;
  return assets.find((a) => a.id === wanted || sameTicker(a.symbol, wanted)) ?? null;
}

/**
 * O que fica sob "A carteira está na meta?". Com metas, nada: a resposta é o
 * título do primeiro painel, logo abaixo (a distância da meta), e repeti-la no
 * cabeçalho era a mesma frase duas vezes seguidas (como no Desempenho, em que o
 * título dos sinais vitais responde e o cabeçalho cala). Sem metas, o cabeçalho
 * diz o que fazer.
 */
function goalAnswer(classes: readonly ClassSummary[]): ReactNode {
  if (hasTargets(classShares(classes))) return undefined;
  return (
    <>
      Sem metas por classe ainda: <a href="#/ajustes/metas">defina em Metas</a> para ver o que está fora delas.
    </>
  );
}

/** Em "Todas" não há meta (cada carteira tem as suas): a pergunta vira a da distribuição. */
function AllAnswer({ assets }: Readonly<{ assets: Asset[] }>) {
  const spread = assets.filter((a) => (a.portfolios?.length ?? 0) > 1).length;
  return (
    <>
      A soma das carteiras, sem meta: cada carteira tem as suas.
      {spread > 0 && ` ${spread} ${spread === 1 ? "ativo está" : "ativos estão"} em mais de uma.`}
    </>
  );
}

/** Sem selo lido ainda: a mesma lista vazia a cada desenho. */
const NO_SEALS: Readonly<Record<string, Seal>> = {};

/** O que o endereço de agora pede: o ativo da folha aberta, a aba dela e, se ele não está aqui, qual era. */
function readAddress(assets: readonly Asset[]): { id: string | null; tab: AssetTab | null; missing: string | null } {
  const query = hashQuery(window.location.hash);
  const wanted = query.get("ativo");
  const id = assetFromAddress(assets, wanted)?.id ?? null;
  return { id, tab: parseAssetTab(query.get("aba")), missing: id === null ? wanted : null };
}

/** O ativo que o endereço pediu e não está aqui (vendido, ou de outra carteira): sem a frase, o link parecia não fazer nada. */
function MissingAsset({ wanted, all }: Readonly<{ wanted: string; all: boolean }>) {
  const name = /^[A-Z0-9.-]{1,12}$/i.test(wanted) ? wanted.toUpperCase() : "Esse ativo";
  return <output className="portfolio__tab-hint">{`${name} não está ${all ? "em nenhuma das suas carteiras" : "nesta carteira"}.`}</output>;
}

/**
 * Avisa quando o endereço muda com a Carteira já aberta: um link de "Altas e
 * baixas de hoje" para a folha de um ativo, ou o voltar do navegador. As trocas
 * que a própria tela faz (`replaceHash`) não passam por aqui.
 */
function useAddressChange(onChange: () => void): void {
  const changed = useEffectEvent(() => {
    // O endereço de outra tela também chega aqui, um instante antes de esta sair.
    const [area, page] = hashSegments(window.location.hash);
    if (area === "carteira" && page === undefined) onChange();
  });
  useEffect(() => {
    const listener = () => changed();
    window.addEventListener("hashchange", listener);
    return () => window.removeEventListener("hashchange", listener);
  }, []);
}

export function PortfolioScreen({ portfolio }: Readonly<PortfolioScreenProps>) {
  const all = useIsAllScope();
  const [adding, setAdding] = useState<{ open: boolean; initialClass?: AssetClass }>({ open: false });
  // O endereço pode pedir um ativo e uma aba da folha dele (`?ativo=`, `?aba=`), ao abrir a tela e depois.
  const [address] = useState(() => readAddress(portfolio.assets));
  // O ativo da folha aberta: a dele, ou a quebra por carteira em "Todas".
  const [openId, setOpenId] = useState<string | null>(address.id);
  const [wantedTab, setWantedTab] = useState<AssetTab | null>(address.tab);
  const [missing, setMissing] = useState(address.missing);
  const [justCreated, setJustCreated] = useState<Asset | null>(null);
  // O recém-criado abre antes de a lista nova chegar do servidor.
  const created = justCreated !== null && justCreated.id === openId ? justCreated : null;
  const opened = portfolio.assets.find((a) => a.id === openId) ?? created;
  const editing = all ? null : opened;
  useAddressChange(() => {
    // O endereço já é o da folha aberta: nada a trocar.
    if (window.location.hash === sheetAddress(opened, wantedTab)) return;
    const next = readAddress(portfolio.assets);
    setMissing(next.missing);
    setOpenId(next.id);
    setWantedTab(next.tab);
    setJustCreated(null);
  });

  // O dia de cada ativo, calculado uma vez: o mesmo número em "Altas e baixas" e na coluna "No dia".
  const day = usePortfolioDay(portfolio.assets);
  const { movers } = day;
  const dayState = dayStateOf(day);
  const days = useMemo(() => (dayState === "ready" ? dayReadings(portfolio.assets, movers) : undefined), [dayState, portfolio.assets, movers]);
  // O selo de todos os ativos da B3 num pedido só; a linha guarda o lugar enquanto ele não chega.
  const sealsQuery = useSeals(portfolio.assets.filter(sealable).map((a) => a.symbol));
  const seals = sealsQuery.data?.seals ?? NO_SEALS;
  // Uma ordem para todas as classes: o "Ordenar por" fica acima da primeira, e o cabeçalho de qualquer uma muda a mesma.
  const sort = useSort(assetSortSpec({ assets: portfolio.assets, withIdeal: !all, days }), { count: portfolio.assets.length });

  const shown = classOrder(portfolio.classes);
  const others = portfolio.classes.filter((c) => c.asset_count === 0 && c.target_percent === 0);

  const openAdd = (initialClass?: AssetClass) => setAdding({ open: true, initialClass });
  const openAsset = (asset: Asset, tab: AssetTab | null = wantedTab) => {
    setWantedTab(tab);
    setMissing(null);
    setOpenId(asset.id);
    replaceHash(sheetAddress(asset, tab));
  };
  const closeAsset = () => {
    setOpenId(null);
    setJustCreated(null);
    setWantedTab(null);
    replaceHash(sheetAddress(null, null));
  };

  return (
    <Page className="portfolio">
      <PageHeader
        title={all ? "Como está a soma das carteiras?" : "A carteira está na meta?"}
        summary={all ? <AllAnswer assets={portfolio.assets} /> : goalAnswer(portfolio.classes)}
        infoLabel="Sobre a Carteira"
        info="Cada classe tem a meta que você definiu e a fatia que ocupa hoje; os painéis vêm da classe mais longe da meta para a mais perto, e até 0,5 p.p. conta como na meta. Toque num ativo para abrir a folha dele, com as abas Posição, Nota, Lançamentos e, quando há fonte, Movimento, Selo, Fundamentos, Proventos, Notícias e Imóveis. A seta em Página, no fim da linha, abre a página do ativo em Mercado; ETF, BDR, Fiagro, cripto e renda fixa não têm página. Setores, concentração, lucro × prejuízo e a composição estão em Carteira › Composição."
        actions={
          <>
            {portfolio.total_value > 0 && <ShareCardAction portfolio={portfolio} />}
            {!all && (
              <MagneticButton onClick={() => openAdd()}>
                <IconPlus width={18} height={18} /> Adicionar ativo
              </MagneticButton>
            )}
          </>
        }
      />
      {all && <AllScopeNote action="adicionar, editar ou lançar num ativo" />}
      <AutoChangesNotice assets={portfolio.assets} />
      <SealNotice seals={seals} />
      {!all && (
        <EtfOfferNotice assets={portfolio.assets} onOpen={(asset) => openAsset(asset, "nota")} />
      )}
      {missing !== null && <MissingAsset wanted={missing} all={all} />}
      {!all && wantedTab && !editing && (
        <p className="portfolio__tab-hint" role="status">
          Toque num ativo para abrir a folha dele em {ASSET_TAB_LABEL[wantedTab]}.
        </p>
      )}

      {/* A resposta primeiro (a distância da meta), o resumo dos números ao lado; embaixo, as classes com os ativos
          e, na coluna da direita, o dia (os aportes moram em Carteira › Aportes). No celular, a mesma ordem do DOM. */}
      <Grid cols="main-aside" alignStart className="portfolio__layout">
        <div className="portfolio__goal">
          <ClassGoalPanel classes={portfolio.classes} assetCount={portfolio.assets.length} withGoals={!all} />
        </div>

        <div className="portfolio__summary">
          <PortfolioStrip portfolio={portfolio} />
        </div>

        <div className="portfolio__classes">
          <SortBar sort={sort} className="portfolio__sort" />
          {sealsQuery.isError && !sealsQuery.data && <SealReadError onRetry={() => void sealsQuery.refetch()} />}
          {shown.map((summary, index) => (
            <ClassSection
              key={summary.asset_class}
              index={index}
              summary={summary}
              assets={portfolio.assets.filter((a) => a.asset_class === summary.asset_class)}
              sort={sort}
              days={days}
              dayState={dayState}
              seals={seals}
              onEdit={(asset) => openAsset(asset)}
              onAdd={all ? undefined : () => openAdd(summary.asset_class)}
            />
          ))}
          {!all && others.length > 0 && (
            <GlassCard as="section" className="more-classes" aria-label="Outras classes">
              <p className="more-classes__label">Sem meta e sem ativo:</p>
              <div className="chips">
                {others.map((c) => (
                  <button
                    key={c.asset_class}
                    type="button"
                    className="chip"
                    style={{ ["--chip-color" as string]: classColor(c.asset_class) }}
                    onClick={() => openAdd(c.asset_class)}
                  >
                    <IconPlus width={16} height={16} />
                    {CLASS_META[c.asset_class].label}
                  </button>
                ))}
              </div>
            </GlassCard>
          )}
        </div>

        <div className="portfolio__aside">
          {/* O dia (altas e baixas) muda de um pregão para o outro. */}
          <TodayPanel assets={portfolio.assets} day={day} />
        </div>
      </Grid>

      <HoldingsSheet asset={all ? opened : null} onClose={closeAsset} />
      <AddAssetSheet
        open={adding.open}
        initialClass={adding.initialClass}
        onClose={() => setAdding({ open: false })}
        onCreated={(asset) => {
          setAdding({ open: false });
          // Ativo de Ações/FIIs nasce sem nota e não receberia aporte: a folha
          // de edição já abre no checklist, com a dica no topo.
          if (needsRating(asset)) {
            setJustCreated(asset);
            openAsset(asset, "nota");
          }
        }}
      />
      <EditAssetSheet
        asset={editing}
        portfolio={portfolio}
        intro={created ? ratingIntro(created) : undefined}
        initialTab={wantedTab}
        onTabChange={(tab) => {
          setWantedTab(tab);
          replaceHash(sheetAddress(editing, tab));
        }}
        onClose={closeAsset}
      />
    </Page>
  );
}

/** As referências do dia: carregando (célula vazia, com a largura guardada), com erro ("—" em todas) ou prontas. */
type DayState = "loading" | "error" | "ready";

/** O estado das referências do dia, pela consulta delas. */
function dayStateOf(query: { isPending: boolean; isError: boolean }): DayState {
  if (query.isPending) return "loading";
  return query.isError ? "error" : "ready";
}

/** O que a célula "No dia" recebe: a leitura do ativo, ou o estado das referências. */
type DayCellState = DayReading | Exclude<DayState, "ready"> | undefined;

type ClassSectionProps = {
  index: number;
  summary: ClassSummary;
  assets: Asset[];
  /** A ordem única da lista (`carteira.ativos`): vale dentro de cada classe. */
  sort: SortControl<Asset>;
  days: ReadonlyMap<string, DayReading> | undefined;
  dayState: DayState;
  seals: Readonly<Record<string, Seal>>;
  onEdit: (asset: Asset) => void;
  /** Sem ele ("Todas"), a classe não tem meta nem botão de adicionar. */
  onAdd?: () => void;
};

function ClassSection({ index, summary, assets, sort, days, dayState, seals, onEdit, onAdd }: Readonly<ClassSectionProps>) {
  const meta = CLASS_META[summary.asset_class];
  const headingId = classHeadingId(summary.asset_class);
  const gap = summary.current_percent - summary.target_percent;
  // A classe fica no lugar dela (a distância da meta); a ordem vale dentro dela, e o preço ao vivo não move a linha.
  // Enquanto as referências do dia carregam, "No dia" espera: a ordem se refaz uma vez quando chegam.
  const ordered = useStableOrder(assets, (asset) => asset.id, sort.spec, sort.state, { isLoading: (_, by) => by === "day" && dayState === "loading" });
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? sort.spec.id : "", `${orderKey(sort.state)}#${ordered.map((asset) => asset.id).join(",")}`);

  return (
    // A entrada de lista do app: sobe 6 px em cascata, com teto (do nono painel em diante, juntos).
    <motion.div {...listItem(index)}>
      <GlassCard
        as="section"
        className="panel panel--flush class-panel"
        aria-labelledby={headingId}
        style={{ ["--class-color" as string]: classColor(summary.asset_class) }}
      >
        <header className="class-panel__head">
          {/* O quadro da meta, no alto, traz até aqui e deixa o foco no título. */}
          <h2 id={headingId} tabIndex={-1} className="class-panel__title jump-target">
            <span className="class-card__dot" aria-hidden="true" />
            {meta.label}
          </h2>
          <div className="class-panel__bar">
            <ClassBar assetClass={summary.asset_class} current={summary.current_percent} target={summary.target_percent} />
          </div>
          <span className="class-panel__numbers">
            {formatPercent(summary.current_percent)}
            {onAdd && <span className="muted"> · meta {formatPercent(summary.target_percent)}</span>}
          </span>
          {onAdd && <span className={cx("class-panel__gap", isOnTarget(gap) && "is-on-target")}>{gapPhrase(gap)}</span>}
        </header>
        {assets.length === 0 ? (
          <div className="class-card__empty">
            <span className="field__hint">
              {summary.target_percent > 0 ? "Tem meta e nenhum ativo." : "Nenhum ativo."}
              {summary.target_percent > 0 && (
                <InfoTip label="Sobre classe com meta e sem ativo" align="start">
                  Cadastre os ativos que você quer ter, mesmo sem ter comprado, e o aporte chega aqui.
                </InfoTip>
              )}
            </span>
            {onAdd && (
              <button type="button" className="link-btn" onClick={onAdd}>
                <IconPlus width={16} height={16} /> Adicionar
              </button>
            )}
          </div>
        ) : (
          <>
            <AssetListHead
              withIdeal={onAdd !== undefined}
              withSeal={assets.some(sealable)}
              withPage={assets.some((asset) => assetPage(asset) !== null)}
              sort={sort}
            />
            <ul className="asset-list" ref={list}>
              {ordered.map((asset) => (
                <li key={asset.id} data-key={asset.id}>
                  <AssetRow
                    asset={asset}
                    classAssets={assets}
                    withIdeal={onAdd !== undefined}
                    day={dayState === "ready" ? days?.get(asset.id) : dayState}
                    seal={sealable(asset) ? (seals[asset.symbol?.toUpperCase() ?? ""] ?? null) : undefined}
                    onClick={() => onEdit(asset)}
                  />
                  <AssetRowPage asset={asset} />
                </li>
              ))}
            </ul>
          </>
        )}
      </GlassCard>
    </motion.div>
  );
}

type AssetListHeadProps = { withIdeal: boolean; withSeal: boolean; withPage: boolean; sort: SortControl<Asset> };

/**
 * O cabeçalho das colunas da lista de ativos, uma vez por classe: é onde as
 * siglas da linha (PM, ideal, nota, no dia) ganham a explicação, em vez de uma
 * marca em cada linha, e onde se ordena (a mesma ordem em todas as classes).
 * Não é tabela, então sem `aria-sort`: a ordem está escrita no "Ordenar por".
 * No painel estreito as colunas empilham e o cabeçalho vira uma linha só de
 * rótulos (portfolio.css). O Selo Prumo fica sob o nome do ativo, então o
 * cabeçalho o cita ali; no estreito, em que o rótulo do nome some, ele entra
 * sozinho na linha de rótulos. Não ordena. "Página" também não: nomeia a coluna
 * da seta que abre a página do ativo e, no estreito, leva a mesma seta, de
 * legenda; classe em que ninguém tem página não ganha o rótulo.
 */
function AssetListHead({ withIdeal, withSeal, withPage, sort }: Readonly<AssetListHeadProps>) {
  return (
    <div className="asset-list__head">
      <div className="asset-list__cols">
        <SortHeader
          sort={sort}
          by="name"
          label="Ativo"
          markTerms={false}
          info={withSeal ? <AssetSealHead /> : undefined}
          className="asset-list__label asset-list__label--id"
        />
        {withSeal && (
          <span className="asset-list__label--seal">
            <Term id="selo-prumo">Selo</Term>
          </span>
        )}
        <SortHeader
          sort={sort}
          by="quantity"
          label="Quantidade"
          name={
            <>
              Quantidade · preço · <Term id="pm">PM</Term>
            </>
          }
          className="asset-list__label asset-list__label--qty"
        />
        <SortHeader sort={sort} by="value" label="Valor" markTerms={false} align="end" className="asset-list__label asset-list__label--value" />
        <SortHeader
          sort={sort}
          by="day"
          label="No dia"
          name={<Term id="no-dia" align="end">No dia</Term>}
          align="end"
          className="asset-list__label asset-list__label--day"
        />
        <SortHeader
          sort={sort}
          by="return"
          label="Rentabilidade"
          markTerms={false}
          align="end"
          className="asset-list__label asset-list__label--return"
        />
        <SortHeader
          sort={sort}
          by="share"
          label="Fatia da classe"
          markTerms={false}
          name={
            withIdeal ? (
              <>
                Fatia da classe · <Term id="ideal">ideal</Term>
              </>
            ) : undefined
          }
          className="asset-list__label asset-list__label--ideal"
        />
        <SortHeader
          sort={sort}
          by="score"
          label="Nota"
          name={<Term id="nota" align="end">Nota</Term>}
          align="end"
          className="asset-list__label asset-list__label--score"
        />
      </div>
      {withPage && (
        <span className="asset-list__label--page">
          Página
          <IconArrowRight aria-hidden="true" width={12} height={12} />
        </span>
      )}
    </div>
  );
}

/**
 * A variação do dia na linha: a mesma de "Altas e baixas" (seta, sentido e
 * percentual), "—" sem dado (com o motivo para o leitor de tela) e vazia, com a
 * largura guardada, enquanto as referências carregam. No estreito ela fica sob
 * o valor, com "no dia" no lugar do rótulo da coluna (de que dia, quem diz é
 * "Altas e baixas").
 */
function DayCell({ day }: Readonly<{ day: DayCellState }>) {
  if (day === "loading" || day === undefined) return <span className="asset-row__day" />;
  if (day === "error" || day.percent === null) {
    return (
      <span className="asset-row__day is-empty">
        <span aria-hidden="true">—</span>
        <span className="sr-only">{day === "error" ? "sem variação do dia" : day.reason}</span>
      </span>
    );
  }
  return (
    <span className="asset-row__day">
      <DayChange percent={day.percent} />
      <span className="asset-row__day-word"> no dia</span>
    </span>
  );
}

/**
 * A linha da quantidade: "Ainda não tem", "Valor informado" ou "10 cotas · R$
 * 9,50 · PM R$ 9,00". Onde não cabe numa linha, quebra entre as partes: o "PM"
 * não se separa do preço dele, nem o ponto do que vem antes.
 */
function quantityText(asset: Asset, unit: UnitKind, price: string, money: Money): string {
  const notOwned = asset.quantity === 0;
  if (unit === "value") return notOwned ? "Ainda não tem" : "Valor informado";
  if (notOwned) return `Ainda não tem${PART_BREAK}${price}`;
  const noun =
    unit === "fraction" && !asset.treasury
      ? (asset.symbol ?? "")
      : plural(asset.quantity, nounOf(asset.asset_class, asset.listed_on_b3, asset.treasury));
  const averagePrice = asset.average_price === null ? "" : `${PART_BREAK}PM\u00a0${money.brl(asset.average_price)}`;
  return `${money.quantity(asset.quantity, unit === "fraction")} ${noun}${PART_BREAK}${price}${averagePrice}`;
}

/** A linha sob o nome: o Tesouro (com o CUSIP no Treasury), o nome do ativo com ticker ou, sem ticker, a quantidade. */
function subtitleOf(asset: Asset, quantityLine: string): string {
  if (isUsTreasury(asset)) return `Treasury americano · ${asset.symbol ?? ""}`;
  if (asset.treasury) return "Tesouro Direto";
  return asset.symbol ? asset.display_name : quantityLine;
}

/**
 * Uma linha por ativo, no desenho de uma tabela: ativo (com o Selo Prumo sob o
 * nome), quantidade · preço · PM, valor, no dia, rentabilidade, fatia da classe
 * × ideal e nota. É um botão que abre a folha; ao lado dele, no mesmo `<li>`,
 * fica o link da página do ativo (`AssetRowPage`). No celular as mesmas peças
 * empilham e, no mais estreito, o nome ganha uma linha só dele (container query
 * do painel, ver `portfolio.css`).
 */
type AssetRowProps = {
  asset: Asset;
  classAssets: Asset[];
  /** `false` em "Todas": o ideal vem da meta e das notas de cada carteira, e a soma não tem meta. */
  withIdeal: boolean;
  /** A variação do dia (coluna "No dia"), ou o estado das referências do dia. */
  day: DayCellState;
  /** O Selo Prumo: `null` guarda o lugar (lendo, ou a leitura falhou); `undefined`, classe que não tem selo. */
  seal: Seal | null | undefined;
  onClick: () => void;
};

function AssetRow({ asset, classAssets, withIdeal, day, seal, onClick }: Readonly<AssetRowProps>) {
  const money = useMoney();
  const ideal = readIdeal(asset, classAssets);
  const unit = unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury);
  const missingPrice = asset.price_source === "missing";
  const unrated = isUnrated(asset);
  // Nota negativa: fora do aporte, e o motivo fica escrito na linha.
  const negative = hasNegativeScore(asset);
  const price = missingPrice || asset.unit_price === null ? "sem preço" : money.brl(asset.unit_price);
  // Quantidade 0 é ativo da lista, ainda não comprado: recebe aporte pela nota.
  const notOwned = asset.quantity === 0;
  const quantityLine = quantityText(asset, unit, price, money);
  const b3Tag = asset.listed_on_b3 && acceptsB3Listing(asset.asset_class);
  // Respostas automáticas que contam na nota (o dado no lugar do branco).
  const automatics = countingAutomatics(asset);

  return (
    <button type="button" className={cx("asset-row", asset.symbol && "asset-row--ticker", notOwned && "asset-row--wish")} onClick={onClick}>
      <span className="asset-row__id">
        <AssetIcon
          symbol={asset.symbol}
          name={asset.display_name}
          assetClass={asset.asset_class}
          treasury={asset.treasury}
          size="sm"
        />
        <span className="asset-row__text">
          <span className="asset-row__symbol">
            {assetName(asset)}
            {b3Tag && (
              <span className="asset-row__tag" title="Negociado na B3">
                B3
              </span>
            )}
            {(asset.portfolios?.length ?? 0) > 1 && (
              <span className="asset-row__tag">em {asset.portfolios?.length} carteiras</span>
            )}
            {automatics > 0 && (
              <span className="asset-row__tag" title={`A nota usa ${automatics} ${plural(automatics, ["resposta automática", "respostas automáticas"])}`}>
                {automatics} {plural(automatics, ["automática", "automáticas"])}
              </span>
            )}
          </span>
          <span className="asset-row__name">
            {subtitleOf(asset, quantityLine)}
          </span>
          {seal !== undefined && <SealLevel seal={seal} />}
        </span>
      </span>
      <span className="asset-row__qty">{asset.symbol ? quantityLine : ""}</span>
      <span className="asset-row__value">
        <PriceFlash value={asset.current_value}>{money.brl(asset.current_value)}</PriceFlash>
      </span>
      <DayCell day={day} />
      <span className="asset-row__return-cell">{asset.return_percent !== null && <ReturnMark percent={asset.return_percent} />}</span>
      {withIdeal && ideal.counts ? (
        <IdealLine reading={ideal} ceiling={ceilingBlockOf(asset)} />
      ) : (
        <span className="asset-row__ideal">
          <span className="asset-row__share">{formatPercent(asset.class_percent)} da classe</span>
          {negative && (
            <span className="below-badge ceiling-badge">
              <IconAlert width={12} height={12} /> fora do aporte: nota negativa
            </span>
          )}
        </span>
      )}
      <span className="asset-row__score">
        {(missingPrice || unrated) && (
          <IconAlert // NOSONAR: ícone em SVG; role="img" com aria-label é o que o nomeia, não há tag nativa equivalente
            className="asset-row__warn"
            aria-hidden={false}
            aria-label={missingPrice ? "Sem cotação" : "Sem nota"}
            role="img"
          />
        )}
        <ScoreBadge score={asset.score} rated={!unrated} />
      </span>
    </button>
  );
}

/**
 * Atual × ideal do ativo dentro da classe: uma barra fina com um traço no
 * ideal, os dois números por extenso e, abaixo do ideal, o selo com seta e
 * texto (cor nunca é a única pista). Com o preço acima do teto da pessoa, o
 * selo "acima do teto" (ícone e texto) diz por que o ativo não recebe agora. A
 * barra é só desenho; quem lê o leitor de tela é o texto ao lado.
 */
/** Por que o teto tira o ativo do aporte agora: o preço passou dele, ou o método escolhido está sem valor. */
type CeilingBlock = "above" | "unavailable" | null;

/** O selo do teto só vale para quem recebe aporte pela nota (avaliado com nota ≥ 0). */
function ceilingBlockOf(asset: Asset): CeilingBlock {
  if (receivesByScore(asset)) {
    if (isCeilingUnavailable(asset)) return "unavailable";
    return isAboveCeiling(asset) ? "above" : null;
  }
  return null;
}

/** O único ativo da classe que recebe aporte: é sempre 100% dela e o ideal também, então não há o que comparar. */
const SOLE = 99.95;

function IdealLine({ reading, ceiling }: Readonly<{ reading: IdealReading; ceiling: CeilingBlock }>) {
  const scale = Math.min(Math.max(reading.idealShare, reading.currentShare, 1) * 1.15, 100);
  const at = (value: number) => `${Math.min((value / scale) * 100, 100)}%`;
  const sole = reading.idealShare >= SOLE && reading.currentShare >= SOLE;
  return (
    // O único da classe: no celular a linha sai (portfolio.css), para não gastar uma linha dizendo 100% de 100%.
    <span className={cx("asset-row__ideal", sole && !reading.below && !ceiling && "is-sole")}>
      <span className="asset-row__ideal-text">
        {formatPercent(reading.currentShare)} da classe&nbsp;·{" "}
        <span className="muted asset-row__ideal-target">ideal {formatPercent(reading.idealShare)}</span>
      </span>
      <span className="ideal-bar" aria-hidden="true">
        <span className="ideal-bar__fill" style={{ width: at(reading.currentShare) }} />
        <span className="ideal-bar__mark" style={{ left: at(reading.idealShare) }} />
      </span>
      {reading.below && (
        <span className="below-badge">
          <IconArrowDown width={12} height={12} /> abaixo do ideal
        </span>
      )}
      {/* O teto não muda o ideal (é a carteira que a pessoa quer ter); só
          explica por que, abaixo do ideal ou não, o ativo não recebe agora. */}
      {ceiling && (
        <span className="below-badge ceiling-badge">
          <IconAlert width={12} height={12} /> {ceiling === "above" ? "acima do teto" : "teto sem valor"}
        </span>
      )}
    </span>
  );
}

/**
 * Rentabilidade da posição sobre o preço médio. O sinal escrito diz o sentido
 * sem depender da cor (a seta ▲/▼ é do preço que acabou de andar, não disto);
 * o leitor de tela ouve "rentabilidade +12,0%". Percentual não revela
 * patrimônio: fica visível com o olho fechado, como o % da classe.
 */
function ReturnMark({ percent }: Readonly<{ percent: number }>) {
  const direction = returnDirection(percent);
  return (
    <span className={cx("asset-row__return", `asset-row__return--${direction}`)} title="Rentabilidade sobre o preço médio">
      <span className="sr-only">rentabilidade </span>
      {formatSignedPercent(percent)}
    </span>
  );
}

/** O sentido da rentabilidade, para a cor: alta, baixa ou no zero. */
function returnDirection(percent: number): "up" | "down" | "flat" {
  if (percent > 0) return "up";
  if (percent < 0) return "down";
  return "flat";
}
