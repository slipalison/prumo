import { useId, useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useDeleteBenchmark } from "../../api/benchmarkQueries";
import type { BenchmarkObjective, BenchmarkVerdict, BenchmarkWindow } from "../../api/benchmarkTypes";
import { GlassCard } from "../../components/GlassCard";
import { InfoTip } from "../../components/InfoTip";
import { IconArrowRight, IconEdit, IconTrash, IconTrophy } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Reveal } from "../../components/Reveal";
import { SortBar } from "../../components/SortBar";
import { SortCaption } from "../../components/SortCaption";
import { SortTh } from "../../components/SortTh";
import { Term } from "../../components/Term";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { orderKey, sortRows, type SortField, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import {
  achievedGoal,
  BASE_TEXT,
  benchmarkName,
  breakEvenEquation,
  breakEvenGap,
  breakEvenText,
  catchUpText,
  conquestNow,
  conquestWhen,
  conquestThen,
  indexAsOfText,
  indexLabel,
  mainWindow,
  nextStep,
  objectiveTarget,
  rowStateText,
  scoreRows,
  shadowCell,
  shadowStory,
  verdictWord,
  windowLabel,
  windowLead,
  type ConquestColumn,
  type Lead,
  type Row,
} from "./benchmarkStory";
import { useFirstSight } from "./useFirstSight";
import { bandAnchor } from "./scoreboardStory";
import { windowField } from "./windowSort";
import "./benchmark.css";

/** O veredito escrito, com o tom na própria palavra (a cor nunca vai sozinha). */
export function Verdict({ verdict }: Readonly<{ verdict: BenchmarkVerdict }>) {
  return <span className={`benchmark-verdict benchmark-verdict--${verdict}`}>{verdictWord(verdict)}</span>;
}

/** Linhas de rótulo e valor, no desenho das premissas da faixa. */
function Rows({ rows, label }: Readonly<{ rows: readonly Row[]; label: string }>) {
  if (rows.length === 0) return null;
  return (
    <dl className="objective-premises" aria-label={label}>
      {rows.map((row) => (
        <div key={row.id} className="objective-premises__row">
          <dt>{row.label}</dt>
          <dd>{row.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** O ponto focal do placar: o começo, o número grande e o fim; sem placar, a frase do motivo. */
function LeadText({ lead }: Readonly<{ lead: Lead }>) {
  return (
    <p className="objective-band__lead">
      {lead.lead}
      {lead.amount && <strong className={cx("objective-band__amount", !lead.lead && "objective-band__amount--sentence")}>{lead.amount}</strong>}
      {lead.note && <span className="objective-band__note">{lead.note}</span>}
    </p>
  );
}

/** Editar e remover um objetivo de índice (com a confirmação no lugar). */
export function BenchmarkActions({ objective, onEdit }: Readonly<{ objective: BenchmarkObjective; onEdit: (objective: BenchmarkObjective) => void }>) {
  const toast = useToast();
  const remove = useDeleteBenchmark();
  const [asking, setAsking] = useState(false);
  const name = benchmarkName(objective);
  const confirmRemove = () =>
    remove.mutate(objective.id, {
      onSuccess: () => toast({ tone: "success", message: "Objetivo removido." }),
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  return (
    <div className="objective-card__actions-wrap">
      <div className="objective-card__actions">
        <button type="button" className="icon-btn icon-btn--sm" aria-label={`Editar objetivo: ${name}`} onClick={() => onEdit(objective)}>
          <IconEdit />
        </button>
        <button type="button" className="icon-btn icon-btn--sm icon-btn--danger" aria-label={`Remover objetivo: ${name}`} onClick={() => setAsking(true)}>
          <IconTrash />
        </button>
      </div>
      {asking && (
        <fieldset className="income-confirm" aria-label={`Confirmar remoção: ${name}`}>
          <span>Remover este objetivo?</span>
          <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={confirmRemove}>
            Remover
          </MagneticButton>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => setAsking(false)}>
            Manter
          </MagneticButton>
        </fieldset>
      )}
    </div>
  );
}

const dash = "—";
const pct = (value: number | null, digits = 2) => (value === null ? dash : formatSignedPercent(value, digits));

/** A janela tem placar: a linha de números (a outra é a frase do motivo, sem números). */
const scored = (w: BenchmarkWindow) => w.state === "scored" && w.verdict !== null;
/** O número de uma coluna, só na janela com placar. */
const ifScored = (pick: (w: BenchmarkWindow) => number | null) => (w: BenchmarkWindow) => (scored(w) ? pick(w) : null);

/**
 * A ordem das seis janelas (`objetivos.janelas`): todas as faixas de índice e
 * o Placar de Estratégias dividem a mesma. O padrão é a ordem do servidor, da
 * janela mais curta à mais longa. A coluna do índice e a do % do CDI só
 * existem em parte dos objetivos: onde faltam, a tabela abre no padrão e a
 * ordem fica lembrada para as outras.
 */
function windowsSpec(objective: BenchmarkObjective, showIndex: boolean): SortSpec<BenchmarkWindow> {
  const fields: SortField<BenchmarkWindow>[] = [
    windowField(objective),
    { key: "from", label: "Período", kind: "date", value: (w) => (scored(w) ? w.from : null) },
    { key: "portfolio", label: "Carteira", kind: "number", value: ifScored((w) => w.portfolio_return_percent) },
    { key: "target", label: objectiveTarget(objective), kind: "number", value: ifScored((w) => w.target_return_percent) },
  ];
  if (showIndex) fields.push({ key: "index", label: indexLabel(objective.index_code), kind: "number", value: ifScored((w) => w.index_return_percent) });
  fields.push(
    { key: "excess", label: "Excesso", kind: "number", value: ifScored((w) => w.excess_percent) },
    { key: "excess_annual", label: "Ao ano", kind: "number", value: ifScored((w) => w.excess_annual_percent) },
  );
  if (objective.index_code === "cdi") fields.push({ key: "percent_of_index", label: "% do CDI", kind: "number", value: ifScored((w) => w.percent_of_index) });
  fields.push(
    {
      key: "verdict",
      label: "Resultado",
      kind: "status",
      rank: ["below", "tie", "above"],
      phrases: ["Abaixo do alvo primeiro", "Acima do alvo primeiro"],
      value: (w) => (scored(w) ? w.verdict : null),
    },
    { key: "shadow", label: "Em reais", kind: "number", value: ifScored((w) => w.shadow?.difference ?? null) },
  );
  return { id: "objetivos.janelas", defaultIs: { by: "window", dir: "asc" }, fields };
}

/** Uma linha da tabela das seis janelas. */
function WindowRow({ objective, w, showIndex }: Readonly<{ objective: BenchmarkObjective; w: BenchmarkWindow; showIndex: boolean }>) {
  const money = useMoney();
  const main = w.window === objective.main_window;
  const cdi = objective.index_code === "cdi";
  const label = (
    <th scope="row">
      {windowLabel(w.window)}
      {main && <span className="benchmark-table__main"> (principal)</span>}
    </th>
  );
  if (!scored(w) || w.verdict === null) {
    return (
      <tr className={cx(main && "is-marked")} data-key={w.window}>
        {label}
        <td colSpan={showIndex ? 9 : 8} className="benchmark-table__state">
          {rowStateText(objective, w)}
        </td>
      </tr>
    );
  }
  const asOf = indexAsOfText(objective, w);
  return (
    <tr className={cx(main && "is-marked")} data-key={w.window}>
      {label}
      <td data-label="Período">
        {w.from && w.to ? `${isoDay(w.from, true)} a ${isoDay(w.to, true)}` : dash}
        {asOf && <span className="benchmark-table__asof"> {asOf}</span>}
      </td>
      <td className="is-end" data-label="Carteira">
        {pct(w.portfolio_return_percent)}
      </td>
      <td className="is-end" data-label={objectiveTarget(objective)}>
        {pct(w.target_return_percent)}
      </td>
      {showIndex && (
        <td className="is-end" data-label={indexLabel(objective.index_code)}>
          {pct(w.index_return_percent)}
        </td>
      )}
      <td className="is-end" data-label="Excesso">
        {pct(w.excess_percent)}
      </td>
      <td className="is-end" data-label="Ao ano">
        {pct(w.excess_annual_percent)}
      </td>
      {cdi && (
        <td className="is-end" data-label="% do CDI">
          {w.percent_of_index === null ? dash : formatPercent(w.percent_of_index, 0)}
        </td>
      )}
      <td data-label="Resultado">
        <Verdict verdict={w.verdict} />
      </td>
      <td className="is-end" data-label="Em reais">
        {shadowCell(w, money)}
      </td>
    </tr>
  );
}

/**
 * As seis janelas, sempre as seis e nunca recolhidas (telas-e § 2): a
 * principal marcada pelo nome, e ela se move com a ordem (não vai para o
 * topo). Qualquer coluna ordena; a janela sem placar (a frase do motivo) vai
 * para o fim nas colunas de número. No celular, cada linha vira um bloco com
 * o nome da coluna antes do valor, e o "Ordenar por" fica à vista.
 */
export function BenchmarkWindowsTable({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const body = useRef<HTMLTableSectionElement>(null);
  const target = objectiveTarget(objective);
  const showIndex = target !== indexLabel(objective.index_code);
  const cdi = objective.index_code === "cdi";
  const spec = windowsSpec(objective, showIndex);
  const sort = useSort(spec, { count: objective.windows.length });
  const rows = sortRows(objective.windows, spec, sort.state);
  useReorderGlide(body, sort.enabled ? spec.id : "", `${orderKey(sort.state)}#${rows.map((w) => w.window).join(",")}`);
  return (
    <div className="data-table-block">
      <SortBar sort={sort} />
      <div className="data-table data-table--stack benchmark-table__wrap">
        <table className="data-table__table benchmark-table">
          <SortCaption sort={sort} visible className="data-table__caption">
            As seis janelas
          </SortCaption>
          <thead>
            <tr>
              <SortTh sort={sort} by="window" label="Janela" />
              <SortTh sort={sort} by="from" label="Período" />
              <SortTh sort={sort} by="portfolio" label="Carteira" align="end" />
              <SortTh sort={sort} by="target" label={target} align="end" />
              {showIndex && <SortTh sort={sort} by="index" label={indexLabel(objective.index_code)} align="end" />}
              <SortTh sort={sort} by="excess" label="Excesso" align="end" name={<Term id="excesso">Excesso</Term>} />
              <SortTh sort={sort} by="excess_annual" label="Ao ano" align="end" />
              {cdi && <SortTh sort={sort} by="percent_of_index" label="% do CDI" align="end" name={<Term id="percent-cdi">% do CDI</Term>} />}
              <SortTh sort={sort} by="verdict" label="Resultado" />
              <SortTh sort={sort} by="shadow" label="Em reais" align="end" />
            </tr>
          </thead>
          <tbody ref={body}>
            {rows.map((w) => (
              <WindowRow key={w.window} objective={objective} w={w} showIndex={showIndex} />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

/** Bloco 1: o placar da janela principal; numa carteira nova, o "até agora" desde o começo. */
function ScoreBlock({ objective, today }: Readonly<{ objective: BenchmarkObjective; today: string }>) {
  const id = useId();
  const w = mainWindow(objective);
  if (!w) return null;
  const since = objective.windows.find((x) => x.window === "since_start");
  const early = w.state === "short" && since?.state === "scored" && w.window !== "since_start";
  const asOf = indexAsOfText(objective, w);
  return (
    <section className="objective-band__block" aria-labelledby={id}>
      <p id={id} className="objective-band__kicker">
        Placar · {windowLabel(w.window)}
      </p>
      <LeadText lead={windowLead(objective, w, today)} />
      {w.state === "no_series" && (
        <a className="benchmark-band__link" href="#/carteira/posicoes">
          Lançar operações <IconArrowRight width={14} height={14} aria-hidden="true" />
        </a>
      )}
      {asOf && <p className="objective-band__one-basis">{asOf}</p>}
      <Rows rows={scoreRows(objective, w)} label={`Placar: ${benchmarkName(objective)}`} />
      {early && since && (
        <div className="benchmark-band__early">
          <p className="objective-band__kicker">Até agora, desde o começo</p>
          <LeadText lead={windowLead(objective, since, today)} />
          <p className="objective-band__one-basis">Este placar ainda não vale para a conquista: ela pede a janela principal inteira.</p>
          <Rows rows={scoreRows(objective, since)} label={`Desde o começo: ${benchmarkName(objective)}`} />
        </div>
      )}
    </section>
  );
}

/** Bloco 2: a carteira-sombra da janela principal. */
function ShadowBlock({ objective }: Readonly<{ objective: BenchmarkObjective }>) {
  const id = useId();
  const money = useMoney();
  const w = mainWindow(objective);
  if (!w) return null;
  const story = shadowStory(objective, w, money);
  return (
    <section className="objective-band__block" aria-labelledby={id}>
      <p id={id} className="objective-band__kicker">
        Em reais · <Term id="carteira-sombra">carteira-sombra</Term>
      </p>
      <p className="objective-band__lead">
        <span className="objective-band__note">{story.sentence}</span>
        {story.amount && <strong className="objective-band__amount objective-band__amount--sentence">{story.amount}</strong>}
      </p>
      <Rows rows={story.rows} label={`Em reais: ${benchmarkName(objective)}`} />
    </section>
  );
}

/** Bloco 3: daqui para frente (só CDI e IPCA têm conta). */
function ForwardBlock({ objective, cdi12m }: Readonly<{ objective: BenchmarkObjective; cdi12m: number | null }>) {
  const id = useId();
  const w = mainWindow(objective);
  const b = objective.break_even;
  const gap = breakEvenGap(objective, b);
  const catchUp = w ? catchUpText(objective, w) : null;
  const equation = breakEvenEquation(objective, b);
  return (
    <section className="objective-band__block" aria-labelledby={id}>
      <p id={id} className="objective-band__kicker">
        Daqui para frente
      </p>
      {catchUp && (
        <p className="benchmark-band__forward">
          <Term id="retorno-empatar">Retorno para empatar</Term>: {catchUp}
          {b.target_12m_percent !== null && (
            <span className="objective-band__note">
              {" "}
              {objectiveTarget(objective)} pelo Focus: {formatSignedPercent(b.target_12m_percent, 2)}.
            </span>
          )}
        </p>
      )}
      <p className="benchmark-band__forward">
        {!gap && (
          <>
            <Term id="conta-empate">Conta de empate</Term>:{" "}
          </>
        )}
        {breakEvenText(objective, b, cdi12m)}
      </p>
      {equation && <p className="benchmark-equation">{equation}</p>}
      {!gap && (
        <a className="benchmark-band__link" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(objective.id)}`}>
          Trocar a taxa da Renda Fixa <IconArrowRight width={14} height={14} aria-hidden="true" />
        </a>
      )}
      <p className="objective-band__one-basis">É uma conta, não uma previsão da carteira.</p>
    </section>
  );
}

type BandProps = {
  objective: BenchmarkObjective;
  onEdit: (objective: BenchmarkObjective) => void;
  index: number;
  step: string | null;
  today: string;
  cdi12m: number | null;
};

/**
 * Um objetivo "ganhar de um índice" em andamento, na faixa de largura inteira
 * (telas-e § 2): o placar da janela principal (o ponto focal), a
 * carteira-sombra em reais e a conta para frente lado a lado; as seis janelas
 * inteiras; a base no pé.
 */
export function BenchmarkBand({ objective, onEdit, index, step, today, cdi12m }: Readonly<BandProps>) {
  const name = benchmarkName(objective);
  return (
    <Reveal as="li" index={index}>
      <GlassCard as="article" className="objective-band benchmark-band" aria-label={name} id={bandAnchor(objective.id)} tabIndex={-1}>
        <header className="objective-band__head">
          <div>
            <h3 className="objective-card__name">
              {name}
              {step && (
                <>
                  {" "}
                  <span className="objective-step">{step}</span>
                </>
              )}
            </h3>
            <p className="objective-card__target">
              Alvo de <strong>{objectiveTarget(objective)}</strong> · janela principal: {windowLabel(objective.main_window).toLowerCase()}
            </p>
          </div>
          <div className="objective-band__head-actions">
            <a className="btn btn--ghost objective-band__strategies" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(objective.id)}`}>
              Estratégias deste objetivo <IconArrowRight width={16} height={16} aria-hidden="true" />
            </a>
            <BenchmarkActions objective={objective} onEdit={onEdit} />
          </div>
        </header>
        <div className="objective-band__grid benchmark-band__grid">
          <ScoreBlock objective={objective} today={today} />
          <ShadowBlock objective={objective} />
          <ForwardBlock objective={objective} cdi12m={cdi12m} />
        </div>
        <BenchmarkWindowsTable objective={objective} />
        <footer className="objective-band__foot benchmark-band__foot">
          <span className="objective-premises__head">
            Base
            <InfoTip label={`Como o placar é medido: ${name}`} align="start">
              Excesso = (1 + carteira) ÷ (1 + alvo) − 1; ao ano só em janela de mais de 365 dias. Carteira-sombra: o patrimônio da base, com os
              mesmos aportes e retiradas da cota, rendendo o alvo dia a dia. Fontes: CDI e IPCA do Banco Central, Ibovespa do Yahoo, IFIX da B3,
              S&P 500 do Yahoo pelo dólar do dia; o Focus para os próximos 12 meses.
            </InfoTip>
          </span>
          <span className="objective-premises-line__text">{BASE_TEXT}</span>
        </footer>
      </GlassCard>
    </Reveal>
  );
}

function Column({ column }: Readonly<{ column: ConquestColumn }>) {
  return (
    <div className="benchmark-conquest__col">
      <p className="objective-band__kicker">{column.heading}</p>
      <p className="benchmark-conquest__period">{column.period}</p>
      <Rows rows={column.rows} label={column.heading} />
      <p className="benchmark-conquest__result">{column.result}</p>
    </div>
  );
}

type ConquestProps = {
  objective: BenchmarkObjective;
  all: readonly BenchmarkObjective[];
  onEdit: (objective: BenchmarkObjective) => void;
  index: number;
  today: string;
};

/** A conquista de um objetivo de índice: o dia em que a janela principal ficou acima, e o placar de hoje ao lado (telas-e § 3). */
export function BenchmarkConquestCard({ objective, all, onEdit, index, today }: Readonly<ConquestProps>) {
  const goal = achievedGoal(objective);
  const name = benchmarkName(goal);
  const fresh = useFirstSight(`benchmark:${objective.id}`);
  const then = conquestThen(objective);
  const next = nextStep(objective, all);
  return (
    <Reveal as="li" index={index} data-key={`benchmark:${objective.id}`}>
      <GlassCard as="article" className={cx("objective-card conquest benchmark-conquest", fresh && "conquest--fresh")} aria-label={`Conquista: ${name}`}>
        <header className="objective-card__head">
          <div className="conquest__title">
            <span className="conquest__badge" aria-hidden="true">
              <IconTrophy width={22} height={22} />
            </span>
            <div>
              <h3 className="objective-card__name">{name}</h3>
              <p className="conquest__target">
                Alvo de <strong>{objectiveTarget(goal)}</strong> conquistado
                {conquestWhen(objective)}
              </p>
            </div>
          </div>
          <BenchmarkActions objective={objective} onEdit={onEdit} />
        </header>
        <div className="benchmark-conquest__cols">
          {then && <Column column={then} />}
          <Column column={conquestNow(objective, today)} />
        </div>
        <p className="objective-band__one-basis">A conquista fica. O placar de hoje segue mudando, janela a janela.</p>
        <a className="benchmark-band__link" href={`#/planejar/estrategias?objetivo=${encodeURIComponent(objective.id)}`}>
          Ver as seis janelas <IconArrowRight width={14} height={14} aria-hidden="true" />
        </a>
        {next && (
          <dl className="objective-premises conquest__rows" aria-label={`Sobre a conquista: ${name}`}>
            <div className="objective-premises__row">
              <dt>Próximo degrau</dt>
              <dd>{next}</dd>
            </div>
          </dl>
        )}
      </GlassCard>
    </Reveal>
  );
}
