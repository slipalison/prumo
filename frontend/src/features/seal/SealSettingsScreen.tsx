import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { flushSync } from "react-dom";
import { errorMessage } from "../../api/client";
import { sealKeys, useSealSettings } from "../../api/sealQueries";
import type { SealGrade, SealScope, SealSettings } from "../../api/sealTypes";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { jumpToSection } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { isReturning } from "../../lib/historyEntry";
import { useViewChoice } from "../../lib/viewChoice";
import { PageIndex } from "../market/PageIndex";
import { GradeGuide, GradeMeanings } from "./GradeGuide";
import { GradeMethod } from "./GradeMethod";
import { GradeRows } from "./GradeRows";
import { LevelRules } from "./LevelRules";
import { LimitBlockView } from "./LimitBlocks";
import { OwnGradesTable } from "./OwnGradesTable";
import { goToPills } from "./pickerFocus";
import { limitRow } from "./sealRowIds";
import {
  beforeText,
  fundRows,
  gradeAt,
  gradeIndex,
  gradeStep,
  gradesLeft,
  hasCalculated,
  inheritedGrade,
  keptText,
  missingRows,
  ownAssets,
  rowId,
  scopeName,
  scopesOf,
  sectorRows,
  splitRows,
  taskFromGrades,
  taskTitle,
  type GradeRow,
  type OwnAsset,
  type ValidGrade,
} from "./sealGrades";
import { defaultChange, limitBlocks, type LimitChange } from "./sealLimits";
import { SealLineText } from "./SealLineText";
import { SealLive } from "./SealLive";
import { GRADE_TEXT } from "./sealText";
import { StockGrades } from "./StockGrades";
import { STOCK_VIEWS, type StockView } from "./stockView";
import { TaskPanel } from "./TaskPanel";
import { useOwnSeals, type OwnSeals } from "./useOwnSeals";
import { useSealFlow } from "./useSealFlow";
import "./seal.css";
import "./sealSettings.css";

const GRADES_ID = "notas-de-estabilidade";
const ASSETS_ID = "os-seus-ativos";
const FUNDS_ID = "fiis-por-segmento";
const STOCKS_ID = "acoes-por-setor";
const METHOD_ID = "como-a-nota-e-calculada";
const LIMITS_ID = "limites-do-selo";
const LEVELS_ID = "como-sai-o-nivel";

/** `?secao=`: as seções a que um link de fora leva direto. */
const ARRIVALS: Readonly<Record<string, string>> = {
  notas: GRADES_ID,
  ativos: ASSETS_ID,
  fiis: FUNDS_ID,
  acoes: STOCKS_ID,
  comparar: STOCKS_ID,
  calculo: METHOD_ID,
  limites: LIMITS_ID,
};

const INDEX = [
  { id: GRADES_ID, label: "Notas" },
  { id: ASSETS_ID, label: "Os seus ativos" },
  { id: FUNDS_ID, label: "FIIs" },
  { id: STOCKS_ID, label: "Ações" },
  { id: METHOD_ID, label: "Como a nota é calculada" },
  { id: LIMITS_ID, label: "Limites" },
  { id: LEVELS_ID, label: "Níveis" },
];

const FUNDS_SUBTITLE = "A nota do FII é sua: os dados públicos não bastam para uma calculada.";

const ALL_LIMITS_ROW = limitRow("all");

/**
 * Ajustes › Selo Prumo: as notas de estabilidade e os limites da pessoa. As das
 * ações já vêm calculadas; o que só ela pode dar (os FIIs e as ações sem
 * classificação) vem primeiro, com o tamanho no título e o botão que leva até
 * lá. Tudo grava no toque ou ao sair do campo, com Desfazer na linha; não há
 * barra de salvar.
 */
export function SealSettingsScreen() {
  const settings = useSealSettings();
  // Os da busca e os que perderam a nota nesta visita: lidos junto com os da pessoa, ficam na tabela até sair da página.
  const [visited, setVisited] = useState<readonly string[]>([]);
  const graded = useMemo(() => (settings.data?.grades ?? []).filter((g) => g.scope === "asset").map((g) => g.key), [settings.data]);
  const extra = useMemo(() => [...graded, ...visited], [graded, visited]);
  const own = useOwnSeals(extra, settings.data !== undefined);
  const ready = settings.data !== undefined && !own.isPending;
  const visit = (symbol: string) => setVisited((current) => (current.includes(symbol) ? current : [...current, symbol]));

  return (
    <Page className="seal-settings">
      <PageHeader
        title="Os seus limites e as notas do Selo Prumo"
        infoLabel="Sobre o Selo Prumo"
        info="O selo resume quatro critérios de uma ação ou de um FII da B3, todos de dado público; nos FIIs, a estabilidade é a sua nota. Os limites também são seus. Tudo aqui grava no toque e vale em todas as carteiras."
      />
      <PageIndex items={INDEX} />
      {settings.isError && !settings.data && (
        <>
          <Panel title="Não consegui ler os seus ajustes do selo agora" className="seal-settings__error">
            <p className="form-error" role="alert">
              {errorMessage(settings.error)}
            </p>
            <MagneticButton variant="ghost" magnetic={false} onClick={() => void settings.refetch()}>
              Tentar de novo
            </MagneticButton>
          </Panel>
          {/* O método é texto fixo: não depende da leitura que falhou. */}
          <GradeMethod id={METHOD_ID} assetsId={null} market={null} />
        </>
      )}
      {!settings.isError && !ready && <SettingsSkeleton />}
      {ready && settings.data && <SettingsBody settings={settings.data} own={own} visited={visited} onVisit={visit} />}
    </Page>
  );
}

/** Os painéis na altura de costume, com o que é texto fixo já escrito: os títulos, os significados, as perguntas e o método. */
function SettingsSkeleton() {
  return (
    <>
      <Panel aria-label="Carregando os ajustes do selo" className="seal-task">
        <div className="seal-task__cols">
          <Skeleton height={132} radius={16} />
          <GradeMeanings />
        </div>
      </Panel>
      <div className="seal-settings__pair">
        <Panel title="Os seus ativos">
          <Skeleton height={420} radius={16} />
        </Panel>
        <Panel title="FIIs, por segmento" subtitle={FUNDS_SUBTITLE}>
          <GradeGuide density="questions" />
          <Skeleton height={320} radius={16} />
        </Panel>
      </div>
      <Panel title="Ações, por setor e segmento">
        <Skeleton height={420} radius={16} />
      </Panel>
      <GradeMethod id={METHOD_ID} assetsId={null} market={null} />
    </>
  );
}

type SettingsBodyProps = {
  settings: SealSettings;
  own: OwnSeals;
  visited: readonly string[];
  onVisit: (symbol: string) => void;
};

/** Só os selos dos ativos da pessoa (a mesma leitura traz os da busca e os que têm nota própria sem ser dela). */
function ownOf({ seals, symbols }: Pick<OwnSeals, "seals" | "symbols">): OwnAsset[] {
  const mine = new Set(symbols);
  return ownAssets(Object.fromEntries(Object.entries(seals).filter(([symbol]) => mine.has(symbol))));
}

/** O que o endereço pede: um setor (`?setor=Financeiro`, se ele existe) ou uma seção (`?secao=comparar`). */
function arrivalOf(rows: readonly GradeRow[]): { sector: string | null; section: string | null; view: StockView | null } {
  const query = hashQuery(window.location.hash);
  const sector = rows.find((row) => row.name === query.get("setor"))?.id ?? null;
  const section = query.get("secao");
  if (sector) return { sector, section: null, view: "sectors" };
  return { sector: null, section: ARRIVALS[section ?? ""] ?? null, view: section === "comparar" ? "compare" : null };
}

/** Uma nota que muda: onde ela vale, o que vale sem ela e se há calculada para voltar. */
type GradeTarget = { scope: SealScope; key: string; from: ValidGrade | null; calculated: boolean };

function SettingsBody({ settings, own, visited, onVisit }: Readonly<SettingsBodyProps>) {
  const client = useQueryClient();
  const flow = useSealFlow();
  const { seals, symbols, isError: unread } = own;
  // Com uma leitura pela metade, a contagem diria que faltam menos notas do que faltam: melhor nenhuma.
  const assets = useMemo(() => (unread ? [] : ownOf({ seals, symbols })), [seals, symbols, unread]);
  const index = useMemo(() => gradeIndex(settings.grades), [settings.grades]);
  const sectors = useMemo(() => sectorRows(settings.catalog.sectors, assets), [settings.catalog, assets]);
  const funds = useMemo(() => fundRows(settings.catalog.fund_segments, assets), [settings.catalog, assets]);
  const read = useMemo(() => ownAssets(seals), [seals]);
  // Os grupos se decidem ao abrir: nenhuma linha muda de lugar enquanto a pessoa toca.
  const [mine] = useState(() => new Set([...splitRows(sectors).mine, ...splitRows(funds).mine].map((row) => row.id)));
  const [arrival] = useState(() => arrivalOf(sectors));
  const [open, toggleSector] = useOpenSet(arrival.sector ? [arrival.sector] : []);
  const [openAssets, toggleAsset, openAsset] = useOpenSet([]);
  const [view, chooseView] = useStockView(arrival.view);
  const task = taskFromGrades(assets, index);
  const market = settings.catalog.market_loss_percent;

  useEffect(() => {
    // O Voltar devolve o ponto em que a pessoa estava, e não o da linha pedida.
    if (isReturning()) return;
    if (arrival.sector) goToPills(arrival.sector);
    else if (arrival.section) jumpToSection(arrival.section);
  }, [arrival]);

  /** O que se ouve depois de gravar: a nota de agora e, quando ela era uma das que faltavam, quanto ainda falta. */
  const announce = ({ scope, key }: GradeTarget, grade: SealGrade | null, undone: boolean) => {
    const lead = undone ? "Desfeito." : "Gravado.";
    const current = client.getQueryData<SealSettings>(sealKeys.settings);
    const next = current ? taskFromGrades(assets, gradeIndex(current.grades)) : task;
    if (gradesLeft(next) !== gradesLeft(task)) return `${lead} ${taskTitle(next)}.`;
    if (undone) return lead;
    const now = grade ? `${GRADE_TEXT[grade]}, sua nota` : "sem a sua nota";
    return `${lead} ${scopeName(scope, key)}: ${now}.`;
  };

  const saveGrade = (target: GradeTarget, grade: SealGrade | null) => {
    const { scope, key, from, calculated } = target;
    const step = gradeStep(index, scope, key, grade, beforeText(from, scope, calculated));
    flow.save({
      row: rowId(scope, key),
      patch: { grades: [step.patch] },
      undo: { grades: [step.undo] },
      before: step.before,
      kept: keptText(gradeAt(index, scope, key), from, calculated),
      announce: (undone) => announce(target, grade, undone),
    });
  };
  const onGrade = (row: GradeRow, grade: SealGrade | null) =>
    saveGrade({ scope: row.scope, key: row.key, from: aboveRow(row, sectors, index), calculated: row.scope !== "fund_segment" && hasCalculated(settings) }, grade);
  const onAssetGrade = ({ symbol, criterion, kind }: OwnAsset, grade: SealGrade | null) => {
    // A linha que perde a nota continua na tabela até sair da página: é nela que está o Desfazer.
    if (!symbols.includes(symbol)) onVisit(symbol);
    const from = inheritedGrade(scopesOf(symbol, criterion, kind), "asset", index, criterion.calculated);
    saveGrade({ scope: "asset", key: symbol, from, calculated: Boolean(criterion.calculated) }, grade);
  };
  const onLimit = (row: string, change: LimitChange) => flow.save({ row, ...change, announce: (undone) => (undone ? "Desfeito." : "Gravado.") });

  /** A primeira nota que falta, na ordem da tela: o segmento de FII ou a ação sem classificação, que abre na tabela. */
  const goToMissing = () => {
    const missing = missingRows(task);
    const fund = [...funds.filter((row) => mine.has(row.id)), ...funds].find((row) => missing.has(row.id));
    if (fund) {
      goToPills(fund.id);
      return;
    }
    const [symbol] = task.unclassified;
    if (!symbol) return;
    flushSync(() => openAsset(symbol));
    goToPills(rowId("asset", symbol));
  };

  const shared = { mine, missing: missingRows(task), index, flow, onGrade, alone: read };

  return (
    <>
      <TaskPanel id={GRADES_ID} task={task} settings={settings} onGo={goToMissing} onRetry={unread ? own.refetch : null} />
      <div className="seal-settings__pair">
        <OwnGradesTable
          id={ASSETS_ID}
          settings={settings}
          seals={seals}
          assets={assets}
          names={own.names}
          visited={visited}
          onPick={(symbol) => {
            openAsset(symbol);
            onVisit(symbol);
          }}
          index={index}
          flow={flow}
          onGrade={onAssetGrade}
          open={openAssets}
          onToggle={toggleAsset}
          failed={unread ? <AssetsError onRetry={own.refetch} /> : null}
        />
        <Panel id={FUNDS_ID} tabIndex={-1} title="FIIs, por segmento" subtitle={FUNDS_SUBTITLE} className="seal-settings__grades">
          <GradeGuide density="questions" />
          <GradeRows rows={funds} others="Os outros segmentos" all={unread ? "Todos os segmentos" : undefined} {...shared} market={null} />
        </Panel>
      </div>
      <StockGrades
        id={STOCKS_ID}
        grades={settings.grades}
        seals={seals}
        view={view}
        onView={chooseView}
        rows={sectors}
        all={unread ? "Todos os setores" : undefined}
        open={open}
        onToggle={(row) => toggleSector(row.id)}
        market={market}
        {...shared}
      />
      <GradeMethod id={METHOD_ID} assetsId={ASSETS_ID} market={market} />
      <Limits settings={settings} flow={flow} onLimit={onLimit} />
      <Panel id={LEVELS_ID} tabIndex={-1} title="Como sai o nível">
        <LevelRules />
        <p className="seal-settings__note">
          O selo não olha o preço, não entra na nota do ativo, no aporte nem na cesta, e não ordena lista nenhuma.
        </p>
      </Panel>
      <SealLive live={flow.live} />
    </>
  );
}

/** A nota que vale na linha sem a própria: no segmento de ações, a do setor ou a calculada; no setor e no FII, nenhuma. */
function aboveRow(row: GradeRow, sectors: readonly GradeRow[], index: ReturnType<typeof gradeIndex>): ValidGrade | null {
  if (row.scope !== "segment") return null;
  const sector = sectors.find((s) => s.segments.some((segment) => segment.id === row.id));
  const broad = sector ? gradeAt(index, "sector", sector.key) : null;
  if (sector && broad) return { scope: "sector", key: sector.key, grade: broad };
  return row.calculated ? { scope: "calculated", grade: row.calculated.grade } : null;
}

/** Um conjunto de linhas abertas: alternar uma e abrir uma (sem fechar a que já está). */
function useOpenSet(initial: readonly string[]) {
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set(initial));
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const show = (id: string) => setOpen((current) => new Set([...current, id]));
  return [open, toggle, show] as const;
}

/** A visão das ações, lembrada neste aparelho; a que o endereço pede vale nesta visita, sem mudar a lembrada. */
function useStockView(asked: StockView | null) {
  const [kept, keep] = useViewChoice("selo.segmentos", STOCK_VIEWS, "sectors");
  const [forced, setForced] = useState(asked);
  const choose = (view: StockView) => {
    setForced(null);
    keep(view);
  };
  return [forced ?? kept, choose] as const;
}

function AssetsError({ onRetry }: Readonly<{ onRetry: () => void }>) {
  return (
    <p className="seal-read-error">
      <span>Não deu para carregar os seus ativos.</span>
      <button type="button" className="link-btn" onClick={onRetry}>
        Tentar de novo
      </button>
    </p>
  );
}

type LimitsProps = { settings: SealSettings; flow: ReturnType<typeof useSealFlow>; onLimit: (row: string, change: LimitChange) => void };

function Limits({ settings, flow, onLimit }: Readonly<LimitsProps>) {
  const company = limitBlocks(settings, "company");
  const fund = limitBlocks(settings, "fund");
  const allDefault = defaultChange([...company, ...fund]);
  return (
    <>
      <Grid cols={2} alignStart id={LIMITS_ID} tabIndex={-1} className="seal-settings__limits">
        <Panel title="Limites das empresas">
          <ul className="limit-blocks">
            {company.map((block) => (
              <LimitBlockView key={block.criterion} block={block} flow={flow} onChange={onLimit} />
            ))}
          </ul>
        </Panel>
        <Panel title="Limites dos FIIs">
          <ul className="limit-blocks">
            {fund.map((block) => (
              <LimitBlockView key={block.criterion} block={block} flow={flow} onChange={onLimit} />
            ))}
          </ul>
        </Panel>
      </Grid>
      {(allDefault || flow.lines[ALL_LIMITS_ROW]) && (
        <div className="seal-settings__all">
          {allDefault && (
            <button type="button" className="link-btn" onClick={() => onLimit(ALL_LIMITS_ROW, allDefault)}>
              Voltar todos os limites ao padrão
            </button>
          )}
          <SealLineText line={flow.lines[ALL_LIMITS_ROW]} />
        </div>
      )}
    </>
  );
}
