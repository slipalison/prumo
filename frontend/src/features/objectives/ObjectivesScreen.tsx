import { useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useBenchmarkObjectives } from "../../api/benchmarkQueries";
import type { BenchmarkListResponse, BenchmarkObjective } from "../../api/benchmarkTypes";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective, ObjectivesDefaults, ObjectivesResponse } from "../../api/objectivesTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { IconPlus, IconTrophy } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Reveal } from "../../components/Reveal";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { objectiveName, targetText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { orderKey, sortRows } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useAddressJump } from "../../lib/useAddressJump";
import { useSort } from "../../lib/useSort";
import { BenchmarkBand, BenchmarkConquestCard } from "./BenchmarkBand";
import { BenchmarkSheet } from "./BenchmarkSheet";
import { benchmarkStep, orderedBenchmarks, todayIso } from "./benchmarkStory";
import { ObjectiveActions, ObjectiveBand, ObjectiveProgress } from "./ObjectiveBand";
import { ObjectiveScoreboard } from "./ObjectiveScoreboard";
import { useScoreboard } from "./scoreboardSort";
import { sharedWindowsSpec } from "./windowSort";
import { ObjectiveSheet } from "./ObjectiveSheet";
import { CONQUESTS_ID } from "./objectiveLinks";
import { bandAnchor } from "./scoreboardStory";
import { CONQUEST_SORT, conquestList } from "./conquestSort";
import { conquestRows, orderedActive, orderedConquests, stepLabel } from "./steps";
import { useFirstSight } from "./useFirstSight";

const FALLBACK_DEFAULTS: ObjectivesDefaults = {
  monthly_contribution: 0,
  real_return_percent: 0,
  return_source: "fallback",
  inflation_percent: 0,
  inflation_source: "target",
  inflation_years: null,
  cdi_year: null,
  reinvest_income: true,
  income_growth_percent: 0,
  income_yield_percent: 0,
  scenario_spread_percent: 2,
  focus: null,
};

/** A seção que um link de fora pede ("Ver as conquistas", no Início). */
const sectionId = (wanted: string) => (wanted === "conquistas" ? CONQUESTS_ID : null);

/**
 * Planejar › Objetivos: patrimônio, valor numa classe e renda mensal. No alto,
 * o placar: uma linha por objetivo em andamento ("como estou em cada um?").
 * Embaixo, cada objetivo em andamento é uma faixa de largura inteira com
 * quanto falta, quando chega (três cenários), o aporte para o prazo e o "e
 * se". Vários do mesmo tipo são degraus, do menor valor para o maior; os que
 * chegaram ficam em "Conquistas", no fim, até a pessoa apagar.
 */
export function ObjectivesScreen() {
  const objectives = useObjectives();
  const benchmarks = useBenchmarkObjectives();
  const [sheet, setSheet] = useState<{ objective: Objective | null } | null>(null);
  const [benchmarkSheet, setBenchmarkSheet] = useState<BenchmarkObjective | null>(null);
  // Chegando do Início pelo nome de um objetivo, ou pelas conquistas, com as faixas já montadas.
  const ready = objectives.isSuccess && !benchmarks.isPending;
  useAddressJump("objetivo", bandAnchor, ready);
  useAddressJump("secao", sectionId, ready);
  const hasIncomeGoal = objectives.data?.objectives.some((o) => o.kind === "monthly_income") ?? false;

  return (
    <Page className="objectives">
      <PageHeader
        title="Para onde a carteira vai?"
        summary={
          // A conclusão (quantos chegam a tempo, os índices) é o título do placar: aqui, sem a mesma frase duas vezes.
          <>
            Cenários com premissas à vista, não promessa: com um prazo, cada objetivo mostra quanto aportar por mês para chegar lá. A meta de renda
            também aparece em <a href="#/renda">Renda</a>.
          </>
        }
        infoLabel="Como a data de cada objetivo é estimada"
        info="Uma conta mês a mês, em reais de hoje, com as premissas de cada objetivo sempre à vista: aporte, rentabilidade acima da inflação, inflação (Focus do Banco Central), proventos reinvestidos ou não, crescimento e rendimento dos proventos. O pessimista e o otimista tiram e somam a amplitude por ano. A data sai de duas leituras da meta: com o poder de compra de hoje (a do título) e o número como você digitou, que a inflação come (reais da época, ao lado). Com um prazo, a mesma conta diz o menor aporte por mês que chega até ele. É um cenário, não uma promessa."
        actions={
          <>
            <HowToReadToggle />
            <MagneticButton onClick={() => setSheet({ objective: null })}>
              <IconPlus /> Novo objetivo
            </MagneticButton>
          </>
        }
      />

      {objectives.isPending && (
        // Guarda o lugar das faixas (largura inteira, altura próxima): a tela não pula quando elas chegam.
        <output className="objective-bands" aria-label="Carregando os objetivos">
          <Skeleton height={520} radius={22} />
          <Skeleton height={520} radius={22} />
        </output>
      )}
      {objectives.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar os objetivos</h2>
          <p className="state-card__text">{errorMessage(objectives.error)}</p>
          <MagneticButton onClick={() => void objectives.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {objectives.data && (
        <Loaded
          data={objectives.data}
          benchmarks={benchmarks.data ?? null}
          onEdit={(objective) => setSheet({ objective })}
          onEditBenchmark={setBenchmarkSheet}
        />
      )}

      <ObjectiveSheet
        open={sheet !== null}
        onClose={() => setSheet(null)}
        objective={sheet?.objective ?? null}
        defaults={objectives.data?.defaults ?? FALLBACK_DEFAULTS}
        hasIncomeGoal={hasIncomeGoal}
      />
      <BenchmarkSheet objective={benchmarkSheet} onClose={() => setBenchmarkSheet(null)} />
    </Page>
  );
}

type LoadedProps = {
  data: ObjectivesResponse;
  /** Os objetivos de índice; `null` enquanto carregam ou se a rota falhar (a seção só não aparece). */
  benchmarks: BenchmarkListResponse | null;
  onEdit: (objective: Objective) => void;
  onEditBenchmark: (objective: BenchmarkObjective) => void;
};

function Loaded({ data, benchmarks, onEdit, onEditBenchmark }: Readonly<LoadedProps>) {
  const active = orderedActive(data.objectives);
  const achieved = orderedConquests(data.objectives);
  const indexes = orderedBenchmarks(benchmarks?.objectives ?? []);
  const indexActive = indexes.filter((o) => o.status === "active");
  const indexAchieved = indexes.filter((o) => o.status === "achieved");
  const today = todayIso();
  const cdi12m = benchmarks?.forward.cdi_12m_percent ?? null;
  // O placar e as faixas "Em andamento" dividem a ordem (padrão: a das faixas, degraus juntos).
  const board = useScoreboard(
    active.map((objective) => ({ objective, step: stepLabel(objective, data.objectives) })),
    indexActive.map((objective) => ({ objective, step: benchmarkStep(objective, indexes) })),
  );
  // As seis janelas de todas as faixas de índice dividem uma ordem e um "Ordenar por", na primeira delas (§ 2.10).
  const windowsSort = useSort(sharedWindowsSpec(indexActive), { count: indexActive[0]?.windows.length ?? 0 });
  const firstIndex = board.rows.find((row) => row.kind === "index")?.objective.id;

  if (data.objectives.length === 0 && indexes.length === 0) {
    return (
      <GlassCard as="section" className="state-card">
        <h2 className="state-card__title">Nenhum objetivo ainda</h2>
        <p className="state-card__text">
          Defina quanto quer ter ou receber por mês e, se quiser, até quando. Cada objetivo mostra quanto falta, quando chega
          em três cenários e quanto aportar por mês para chegar no prazo.
        </p>
      </GlassCard>
    );
  }

  return (
    <>
      <ObjectiveScoreboard
        board={board}
        all={data.objectives}
        allIndexes={indexes}
        conquests={achieved.length + indexAchieved.length}
      />
      {active.length + indexActive.length > 0 && (
        <section aria-labelledby="objectives-active">
          <h2 id="objectives-active" className="section-title">
            Em andamento
          </h2>
          <ul className="objective-bands objective-list">
            {board.rows.map((row, index) =>
              row.kind === "goal" ? (
                <ObjectiveBand key={row.objective.id} objective={row.objective} defaults={data.defaults} onEdit={onEdit} index={index} step={row.step} />
              ) : (
                <BenchmarkBand
                  key={row.objective.id}
                  objective={row.objective}
                  onEdit={onEditBenchmark}
                  index={index}
                  step={row.step}
                  today={today}
                  cdi12m={cdi12m}
                  windowsSort={windowsSort}
                  windowsBar={row.objective.id === firstIndex}
                />
              ),
            )}
          </ul>
          {/* Um "como ler" por tipo de desenho, embaixo da lista: é o mesmo em toda faixa, e repetir o texto em cada uma seria ruído. */}
          <HowToRead
            className="objectives-how"
            measures="Cada curva mostra como o valor do objetivo cresce mês a mês, com o aporte, a rentabilidade e os proventos das premissas da linha."
            scale="A linha é o cenário base e a faixa vai do pessimista ao otimista; o ponto marca o mês em que o base cruza a meta e o traço em pé, o seu prazo. Em reais de hoje, a curva desconta a inflação."
          />
          <HowToRead
            className="objectives-how"
            measures="Quanto aportar por mês para chegar no prazo, e quando a meta chega com o aporte de hoje, se a rentabilidade ou o aporte forem outros."
            scale="Cada linha muda uma premissa e mantém as outras; a sua está marcada. Mais rentabilidade ou mais aporte trazem a data para perto; a tabela não diz qual taxa vai acontecer."
          />
          {indexActive.length > 0 && (
            <HowToRead
              className="objectives-how"
              measures="Quanto a carteira rendeu a mais ou a menos que a régua, em cada janela, e quanto isso dá em reais com os seus aportes."
              scale="Acima de zero, rendeu mais que a régua na janela; abaixo, menos. Cada janela conta outra história; nenhuma diz o que vem depois."
            />
          )}
        </section>
      )}
      {achieved.length + indexAchieved.length > 0 && (
        <Conquests
          goals={achieved}
          indexes={indexAchieved}
          all={data.objectives}
          allIndexes={indexes}
          onEdit={onEdit}
          onEditBenchmark={onEditBenchmark}
          offset={active.length}
          today={today}
        />
      )}
    </>
  );
}

type ConquestsProps = {
  goals: readonly Objective[];
  indexes: readonly BenchmarkObjective[];
  all: readonly Objective[];
  allIndexes: readonly BenchmarkObjective[];
  onEdit: (objective: Objective) => void;
  onEditBenchmark: (objective: BenchmarkObjective) => void;
  /** Quantas faixas vêm antes, na cascata de entrada. */
  offset: number;
  today: string;
};

/**
 * Conquistas: as de valor e as de índice numa grade só, da mais recente para a
 * mais antiga, ou na ordem escolhida no "Ordenar por" (docs/design.md,
 * "Ordenar tabelas e listas").
 */
function Conquests({ goals, indexes, all, allIndexes, onEdit, onEditBenchmark, offset, today }: Readonly<ConquestsProps>) {
  const conquests = conquestList(goals, indexes);
  const sort = useSort(CONQUEST_SORT, { count: conquests.length });
  const ordered = sortRows(conquests, CONQUEST_SORT, sort.state);
  const grid = useRef<HTMLElement>(null);
  useReorderGlide(grid, sort.enabled ? CONQUEST_SORT.id : "", `${orderKey(sort.state)}#${ordered.map((c) => c.key).join(",")}`);
  return (
    <section aria-labelledby={CONQUESTS_ID}>
      <h2 id={CONQUESTS_ID} className="section-title" tabIndex={-1}>
        Conquistas
      </h2>
      <SortBar sort={sort} className="objectives__sort" />
      <Grid ref={grid} as="ul" cols="auto" minWidth="340px" alignStart className="objective-list">
        {ordered.map((conquest, position) =>
          conquest.kind === "goal" ? (
            <ConquestCard key={conquest.key} objective={conquest.objective} all={all} onEdit={onEdit} index={offset + position} />
          ) : (
            <BenchmarkConquestCard
              key={conquest.key}
              objective={conquest.objective}
              all={allIndexes}
              onEdit={onEditBenchmark}
              index={offset + position}
              today={today}
            />
          ),
        )}
      </Grid>
    </section>
  );
}

type CardProps = { objective: Objective; all: readonly Objective[]; onEdit: (objective: Objective) => void; index: number };

/**
 * Uma conquista: o selo, a meta, a data, quanto tempo levou, o recebido do dia
 * (na renda) e o próximo degrau do mesmo tipo. Nunca some sozinha; a pessoa
 * apaga pelo menu do cartão.
 */
function ConquestCard({ objective, all, onEdit, index }: Readonly<CardProps>) {
  const money = useMoney();
  const name = objectiveName(objective);
  const target = targetText(objective, money);
  const fresh = useFirstSight(objective.id);
  const rows = conquestRows(objective, all, money);
  return (
    <Reveal as="li" index={index} data-key={objective.id}>
      <GlassCard as="article" className={fresh ? "objective-card conquest conquest--fresh" : "objective-card conquest"} aria-label={`Conquista: ${name}`}>
        <header className="objective-card__head">
          <div className="conquest__title">
            <span className="conquest__badge" aria-hidden="true">
              <IconTrophy width={22} height={22} />
            </span>
            <div>
              <h3 className="objective-card__name">{name}</h3>
              <p className="conquest__target">
                Meta de <strong>{target}</strong> conquistada
              </p>
            </div>
          </div>
          <ObjectiveActions objective={objective} onEdit={onEdit} />
        </header>
        <ObjectiveProgress objective={objective} index={index} />
        {rows.length > 0 && (
          <dl className="objective-premises conquest__rows" aria-label={`Sobre a conquista: ${name}`}>
            {rows.map((row) => (
              <div key={row.id} className="objective-premises__row">
                <dt>{row.label}</dt>
                <dd>{row.value}</dd>
              </div>
            ))}
          </dl>
        )}
      </GlassCard>
    </Reveal>
  );
}
