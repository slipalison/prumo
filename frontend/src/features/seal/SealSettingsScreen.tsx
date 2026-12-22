import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../api/client";
import { sealKeys, useSealSettings } from "../../api/sealQueries";
import { SEAL_GRADES, type Seal, type SealGrade, type SealSettings } from "../../api/sealTypes";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { jumpToSection } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { PageIndex } from "../market/PageIndex";
import { AssetGrades, ASSET_GRADES_ID } from "./AssetGrades";
import { GradeRows } from "./GradeRows";
import { LevelRules } from "./LevelRules";
import { LimitBlockView } from "./LimitBlocks";
import { limitRow, pickerIdOf } from "./sealRowIds";
import {
  coverageText,
  fundRows,
  gradeIndex,
  gradeStep,
  missingRows,
  ownAssets,
  rowId,
  sectorRows,
  splitRows,
  taskFromGrades,
  taskSubtitle,
  taskTitle,
  type GradeRow,
  type OwnAsset,
  type SegmentTask,
} from "./sealGrades";
import { defaultChange, limitBlocks, type LimitChange } from "./sealLimits";
import { SealLineText } from "./SealLineText";
import { SealLive } from "./SealLive";
import { GRADE_MEANING, GRADE_OPINION, GRADE_TEXT } from "./sealText";
import { useOwnSeals } from "./useOwnSeals";
import { useSealFlow } from "./useSealFlow";
import "./seal.css";
import "./sealSettings.css";

const GRADES_ID = "notas-de-segmento";
const LIMITS_ID = "limites-do-selo";
const LEVELS_ID = "como-sai-o-nivel";

/** `?secao=`: as seções a que um link de fora leva direto. */
const ARRIVALS: Readonly<Record<string, string>> = { notas: GRADES_ID, limites: LIMITS_ID };

const INDEX = [
  { id: GRADES_ID, label: "Notas de segmento" },
  { id: ASSET_GRADES_ID, label: "Só um ativo" },
  { id: LIMITS_ID, label: "Limites" },
  { id: LEVELS_ID, label: "Como sai o nível" },
];

const ALL_LIMITS_ROW = limitRow("all");

/**
 * Ajustes › Selo Prumo: as notas de segmento e os limites da pessoa. O que é
 * dela (setores e segmentos da carteira e dos seguidos) vem primeiro, com o
 * tamanho da tarefa no título: completar os próprios selos é um toque por
 * linha, sem procurar o próximo. Tudo grava no toque ou ao sair do campo, com
 * Desfazer na linha; não há barra de salvar nem botão principal.
 */
export function SealSettingsScreen() {
  const settings = useSealSettings();
  const graded = useMemo(() => (settings.data?.grades ?? []).filter((g) => g.scope === "asset").map((g) => g.key), [settings.data]);
  const own = useOwnSeals(graded, settings.data !== undefined);
  const ready = settings.data !== undefined && !own.isPending;

  return (
    <Page className="seal-settings">
      <PageHeader
        title="Os seus limites e as suas notas do Selo Prumo"
        infoLabel="Sobre o Selo Prumo"
        info="O selo resume quatro critérios de uma ação ou de um FII da B3: três saem de dado público e o quarto é a sua nota para o segmento. Os limites também são seus. Tudo aqui grava no toque e vale em todas as carteiras."
      />
      <PageIndex items={INDEX} />
      {settings.isError && !settings.data && (
        <Panel title="Não consegui ler os seus ajustes do selo agora" className="seal-settings__error">
          <p className="form-error" role="alert">
            {errorMessage(settings.error)}
          </p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void settings.refetch()}>
            Tentar de novo
          </MagneticButton>
        </Panel>
      )}
      {!settings.isError && !ready && <SettingsSkeleton />}
      {ready && settings.data && <SettingsBody settings={settings.data} seals={own.seals} symbols={own.isError ? NOTHING : own.symbols} unread={own.isError} />}
    </Page>
  );
}

/** O painel do topo e os dois de notas, na altura de costume. */
function SettingsSkeleton() {
  return (
    <>
      <Panel aria-label="Carregando os ajustes do selo">
        <Skeleton height={180} radius={16} />
      </Panel>
      <Grid cols={2}>
        <Panel title="Empresas, por setor">
          <Skeleton height={420} radius={16} />
        </Panel>
        <Panel title="FIIs, por segmento">
          <Skeleton height={420} radius={16} />
        </Panel>
      </Grid>
    </>
  );
}

/** Sem a leitura dos ativos da pessoa: a mesma lista vazia a cada desenho. */
const NOTHING: readonly string[] = [];

type SettingsBodyProps = {
  settings: SealSettings;
  seals: Readonly<Record<string, Seal>>;
  symbols: readonly string[];
  /** Não deu para ler os ativos da pessoa: a página segue com um grupo só. */
  unread: boolean;
};

/** Só os selos dos ativos da pessoa (a mesma leitura traz os que têm nota própria e ela não segue). */
function ownOf(seals: Readonly<Record<string, Seal>>, symbols: readonly string[]): OwnAsset[] {
  const mine = new Set(symbols);
  return ownAssets(Object.fromEntries(Object.entries(seals).filter(([symbol]) => mine.has(symbol))));
}

/** O setor pedido no endereço (`?setor=Financeiro`), se ele existe. */
function wantedSector(rows: readonly GradeRow[]): string | null {
  const name = hashQuery(window.location.hash).get("setor");
  return rows.find((row) => row.name === name)?.id ?? null;
}

function SettingsBody({ settings, seals, symbols, unread }: Readonly<SettingsBodyProps>) {
  const client = useQueryClient();
  const flow = useSealFlow();
  const assets = useMemo(() => ownOf(seals, symbols), [seals, symbols]);
  const index = useMemo(() => gradeIndex(settings.grades), [settings.grades]);
  const sectors = useMemo(() => sectorRows(settings.catalog.sectors, assets), [settings.catalog, assets]);
  const funds = useMemo(() => fundRows(settings.catalog.fund_segments, assets), [settings.catalog, assets]);
  // Os grupos se decidem ao abrir: nenhuma linha muda de lugar enquanto a pessoa toca.
  const [mine] = useState(() => new Set([...splitRows(sectors).mine, ...splitRows(funds).mine].map((row) => row.id)));
  const [target] = useState(() => wantedSector(sectors));
  const [open, setOpen] = useState<ReadonlySet<string>>(() => new Set(target ? [target] : []));
  const task = taskFromGrades(assets, index);

  useEffect(() => {
    if (target) {
      const pill = document.getElementById(pickerIdOf(target))?.querySelector("button");
      pill?.scrollIntoView?.({ behavior: "auto", block: "center" });
      pill?.focus({ preventScroll: true });
      return;
    }
    const section = ARRIVALS[hashQuery(window.location.hash).get("secao") ?? ""];
    if (section) jumpToSection(section);
  }, [target]);

  /** O que se ouve depois de gravar: quanto falta, pelas notas de agora. */
  const progress = (undone: boolean) => {
    const current = client.getQueryData<SealSettings>(sealKeys.settings);
    const lead = undone ? "Desfeito." : "Gravado.";
    return current && assets.length > 0 ? `${lead} ${taskTitle(taskFromGrades(assets, gradeIndex(current.grades)))}.` : lead;
  };

  const saveGrade = (scope: GradeRow["scope"], key: string, grade: SealGrade | null) => {
    const step = gradeStep(index, scope, key, grade);
    flow.save({ row: rowId(scope, key), patch: { grades: [step.patch] }, undo: { grades: [step.undo] }, before: step.before, announce: progress });
  };
  const onGrade = (row: GradeRow, grade: SealGrade | null) => saveGrade(row.scope, row.key, grade);

  const onLimit = (row: string, change: LimitChange) => flow.save({ row, ...change, announce: (undone) => (undone ? "Desfeito." : "Gravado.") });

  const toggle = (row: GradeRow) =>
    setOpen((current) => {
      const next = new Set(current);
      if (!next.delete(row.id)) next.add(row.id);
      return next;
    });

  const company = limitBlocks(settings, "company");
  const fund = limitBlocks(settings, "fund");
  const allDefault = defaultChange([...company, ...fund]);
  const unclassified = assets.filter((a) => a.kind === "company" && !a.criterion.sector).map((a) => a.symbol);
  const shared = { mine, missing: missingRows(task), index, flow, onGrade };

  return (
    <>
      <TaskPanel task={task} settings={settings} />
      <Grid cols={2} alignStart>
        <Panel title="Empresas, por setor" className="seal-settings__grades">
          <GradeRows rows={sectors} others="Os outros setores" all={unread ? "Todos os setores" : undefined} open={open} onToggle={toggle} {...shared} />
        </Panel>
        <Panel title="FIIs, por segmento" className="seal-settings__grades">
          <GradeRows rows={funds} others="Os outros segmentos" all={unread ? "Todos os segmentos" : undefined} {...shared} />
        </Panel>
      </Grid>
      <AssetGrades settings={settings} seals={seals} unclassified={unclassified} flow={flow} onGrade={(symbol, grade) => saveGrade("asset", symbol, grade)} />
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

/** O tamanho da tarefa, o que falta, e o que cada nota quer dizer, antes da lista. */
function TaskPanel({ task, settings }: Readonly<{ task: SegmentTask; settings: SealSettings }>) {
  const { sectors, fund_segments: fundSegments } = settings.catalog;
  const share = task.assets > 0 ? task.graded / task.assets : 0;
  return (
    <Panel id={GRADES_ID} tabIndex={-1} title={taskTitle(task)} className="seal-task">
      <div className="seal-task__cols">
        <div className="seal-task__left">
          <p className="seal-task__subtitle">{taskSubtitle(task, sectors.length + fundSegments.length)}</p>
          {task.assets > 0 && (
            <div className="seal-task__progress">
              <span className="seal-task__track" aria-hidden="true">
                <span className="seal-task__fill" style={{ transform: `scaleX(${share})` }} />
              </span>
              <span className="seal-task__count">
                {task.graded} de {task.assets}
                <span className="sr-only"> ativos com nota de segmento</span>
              </span>
            </div>
          )}
          <p className="seal-task__coverage">{coverageText(settings)}</p>
        </div>
        <div className="seal-task__right">
          <dl className="grade-meanings">
            {SEAL_GRADES.map((grade) => (
              <div key={grade} className="grade-meanings__item">
                <dt>{GRADE_TEXT[grade]}</dt>
                <dd>{GRADE_MEANING[grade]}</dd>
              </div>
            ))}
          </dl>
          <p className="seal-task__opinion">{GRADE_OPINION}</p>
        </div>
      </div>
    </Panel>
  );
}
