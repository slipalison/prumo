import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useMarketMovements } from "../../api/movement";
import type { MarketMovements, MovementGroup } from "../../api/movementTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { jumpToSection } from "../../lib/jumpTo";
import { useViewChoice } from "../../lib/viewChoice";
import { PageIndex } from "../market/PageIndex";
import { ComputingFirst } from "./ComputingFirst";
import { DayHistogram } from "./DayHistogram";
import { dayBins, dayStep } from "./movementDrawing";
import { NO_FILTERS } from "./movementFilter";
import { closureText } from "./movementStory";
import { pickerDay } from "./movementText";
import { MovementMethod } from "./MovementMethod";
import { MovementsList } from "./MovementsList";
import { inGroup, marketAnswer, pageMomentText, sectorsTitle, sessionsTitle, type GroupFilter } from "./pageStory";
import { SectorMoves } from "./SectorMoves";
import { SessionPicker } from "./SessionPicker";
import { SessionsBars } from "./SessionsBars";
import { usePageAddress } from "./usePageAddress";
import "../market/market.css";
import "./movements.css";

const GROUPS: ReadonlyArray<SegmentedOption<GroupFilter>> = [
  { id: "all", label: "Ações e FIIs" },
  { id: "stocks", label: "Ações" },
  { id: "funds", label: "FIIs" },
];
const GROUP_IDS = GROUPS.map((group) => group.id);

const SECTION = { day: "movimentos-dia", sessions: "movimentos-pregoes", sectors: "movimentos-setores", papers: "movimentos-papeis", method: "movimentos-leitura" } as const;

const INDEX = [
  { id: SECTION.day, label: "O dia" },
  { id: SECTION.sessions, label: "60 pregões" },
  { id: SECTION.sectors, label: "Por setor" },
  { id: SECTION.papers, label: "Os papéis" },
  { id: SECTION.method, label: "Como a leitura é feita" },
];

const DAY_TIP =
  "Quantos papéis em cada passo de variação. Em cinza, o dia comum e o que foi com o mercado; na cor, o que se mexeu fora do comum para o próprio papel. A barra é de 1 ponto; no dia em que muitos papéis passam de 10%, ela fica mais larga, igual nos dois desenhos.";
const SESSIONS_TIP =
  "Em cada pregão, as altas fora do comum para cima e as quedas para baixo. Na cor, a parte que é Euforia ou Pânico. O pregão comum é a metade dos 60: há dias com mais, há dias com menos. O dia muito acima dos outros tem a barra cortada, com o número escrito.";
const SECTORS_TIP =
  "A variação e o volume de cada setor são os do papel do meio, em filas separadas: metade ficou acima, metade abaixo. Contam só os papéis de 100 negócios ou mais num dia comum, quando há dez deles; senão, todos. Ações pelo setor da B3; FIIs pelo tipo, lido do balanço de cada fundo.";

type Loaded = MarketMovements & { session: string };
const isLoaded = (data: MarketMovements | undefined): data is Loaded => data !== undefined && data.session !== null;

/** O que cada cor quer dizer, à vista: a da mensagem e a do contexto; no fim, quanto vale uma barra. */
function SeriesKey({ focus, context, unit }: Readonly<{ focus: string; context: string; unit?: string }>) {
  return (
    <ul className="series-key">
      <li data-key="focus">{focus}</li>
      <li data-key="context">{context}</li>
      {unit && <li>{unit}</li>}
    </ul>
  );
}

/** Por que o pregão de hoje não está aqui, ou por que hoje não tem pregão. */
function Moment({ data, isLast }: Readonly<{ data: MarketMovements; isLast: boolean }>) {
  const state = data.session_state;
  const text = pageMomentText(state) ?? (isLast ? closureText(state) : null);
  if (text === null) return null;
  return (
    <p className="movements-moment">
      {text}
      {state.state === "open" && (
        <>
          {" "}
          <a href="#/carteira">Carteira</a>.
        </>
      )}
    </p>
  );
}

function LoadingBlocks() {
  return (
    <div className="movements-loading" aria-hidden="true">
      <div className="movements-context">
        <Skeleton height={460} radius={22} />
        <Skeleton height={460} radius={22} />
      </div>
      <Skeleton height={8 * 52 + 180} radius={22} />
    </div>
  );
}

type BlocksProps = Readonly<{ data: Loaded; group: GroupFilter; busy: boolean; onSession: (session: string) => void; onSector: (sector: string, group: MovementGroup) => void }>;

/** O dia, contra os 60 pregões e por setor: o contexto antes da lista. */
function Context({ data, group, busy, onSession, onSector }: BlocksProps) {
  const today = data.session_state.today;
  const members = data.groups.filter((summary) => inGroup(group, summary.group)).map((summary) => ({ summary, rows: data.rows.filter((row) => row.group === summary.group) }));
  const step = dayStep(members.map(({ rows }) => rows));
  const groups = members.map((member) => ({ ...member, bins: dayBins(member.rows, step) }));
  const top = Math.max(1, ...groups.flatMap(({ bins }) => bins.map((bin) => bin.total)));
  // O termo do volume leva a marca uma vez por painel: no primeiro desenho que tem o número.
  const marked = groups.find(({ summary }) => summary.volume_ratio !== null)?.summary.group;
  return (
    <div className={cx("movements-context", busy && "is-refreshing")} aria-busy={busy || undefined}>
      <div className="movements-context__side">
        <Panel id={SECTION.day} tabIndex={-1} title="O dia" info={DAY_TIP} infoLabel="Como ler o desenho do dia" className="movements-day">
          <SeriesKey focus="Fora do comum" context="Dia comum ou com o mercado" unit={`Cada barra: ${step} ${plural(step, ["ponto", "pontos"])} de variação`} />
          {groups.map(({ summary, rows, bins }) => (
            <DayHistogram key={`${summary.group}-${data.session}`} summary={summary} rows={rows} bins={bins} step={step} top={top} marksVolume={summary.group === marked} />
          ))}
        </Panel>
        <Panel id={SECTION.sessions} tabIndex={-1} title={sessionsTitle(data.sessions, group, data.session)} info={SESSIONS_TIP} infoLabel="Como ler os 60 pregões" className="movements-sessions">
          <SeriesKey focus="Euforia ou Pânico" context="As outras leituras fora do comum" />
          <SessionsBars sessions={data.sessions} filter={group} selected={data.session} onSelect={onSession} today={today} />
        </Panel>
      </div>
      <Panel id={SECTION.sectors} tabIndex={-1} title={sectorsTitle(data.sectors.filter((sector) => inGroup(group, sector.group)))} info={SECTORS_TIP} infoLabel="Como se calcula o número do setor">
        <SectorMoves key={data.session} sectors={data.sectors} filter={group} onPick={onSector} busy={busy} />
      </Panel>
    </div>
  );
}

/**
 * Movimentos: euforia e pânico (`#/mercado/movimentos`): o que se mexeu fora do
 * comum no pregão, contra o que cada papel costuma, e o que o dia foi para o
 * mercado e para cada setor. Descreve o dia; não prevê nem recomenda.
 */
export function MovementsScreen() {
  const { address, change } = usePageAddress();
  const [stored, setStored] = useViewChoice<GroupFilter>("mercado.movimentos.grupo", GROUP_IDS, "all");
  const [announcement, setAnnouncement] = useState(false);
  const group = address.group ?? stored;
  const query = useMarketMovements(address.session);
  const data = query.data;
  const busy = query.isPlaceholderData;
  const loaded = isLoaded(data) ? data : undefined;
  const last = data?.session_state.last_session ?? null;
  const today = data?.session_state.today ?? "";
  const answer = loaded ? marketAnswer(loaded, group, today) : "";
  const pickSession = (session: string) => {
    setAnnouncement(true);
    change({ session: session === last ? null : session });
  };
  const pickSector = (sector: string, of: MovementGroup) => {
    // O setor leva a lista ao grupo dele: "Papel" é tipo de FII, não de ação.
    const other = group !== "all" && group !== of;
    change({ filters: { ...NO_FILTERS, everyone: true, mine: address.filters.mine, sectors: [sector] }, ...(other ? { group: of } : {}) });
    jumpToSection(SECTION.papers);
  };
  return (
    <Page className="market movements">
      <PageHeader
        title="O que se mexeu fora do comum na bolsa?"
        info="Cada ação, unit e FII da B3 contra o que o próprio papel costuma, nos 60 pregões anteriores. A leitura diz de quantos negócios saiu o preço. Descreve o dia; não prevê o que vem depois e não é recomendação."
        infoLabel="Sobre os movimentos"
        summary={answer ? <span className="movements-answer">{answer}</span> : undefined}
        actions={
          <>
            {loaded && (
              <SessionPicker
                options={loaded.sessions.map(({ session }) => ({ session, label: pickerDay(session) }))}
                value={address.session ?? loaded.session}
                onChange={pickSession}
                today={today}
              />
            )}
            <Segmented<GroupFilter>
              label="Ações, FIIs ou os dois"
              options={GROUPS}
              value={group}
              onChange={(next) => {
                setStored(next);
                change({ group: null });
              }}
            />
            <HowToReadToggle />
          </>
        }
      />
      <output className="sr-only">{announcement && !busy ? answer : ""}</output>
      {data && <Moment data={data} isLast={address.session === null} />}
      {loaded && <PageIndex items={INDEX} />}
      {query.isPending && <LoadingBlocks />}
      {query.isError && !data && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar os movimentos</h2>
          <p className="state-card__text">{errorMessage(query.error)}</p>
          <MagneticButton onClick={() => void query.refetch()}>Tentar de novo</MagneticButton>
          {address.session !== null && (
            <button type="button" className="link-btn" onClick={() => change({ session: null })}>
              Ver o último pregão
            </button>
          )}
        </GlassCard>
      )}
      {data && !loaded && (
        <Panel aria-label="A primeira leitura">
          {data.session_state.computing ? <ComputingFirst computing={data.session_state.computing} /> : <p>Nenhum pregão lido até agora. O primeiro sai à noite, quando a B3 publicar o arquivo do dia.</p>}
        </Panel>
      )}
      {loaded && (
        <>
          <Context data={loaded} group={group} busy={busy} onSession={pickSession} onSector={pickSector} />
          <MovementsList
            id={SECTION.papers}
            data={loaded}
            group={group}
            period={address.period}
            filters={address.filters}
            onPeriod={(period) => change({ period })}
            onFilters={(filters) => change({ filters })}
            busy={busy}
          />
        </>
      )}
      {data && <MovementMethod id={SECTION.method} />}
    </Page>
  );
}
