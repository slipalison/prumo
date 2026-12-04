import { useState } from "react";
import { errorMessage } from "../../api/client";
import { useObjectives } from "../../api/objectivesQueries";
import type { Objective, ObjectivesDefaults, ObjectivesResponse } from "../../api/objectivesTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { IconCheck, IconPlus } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Reveal } from "../../components/Reveal";
import { Skeleton } from "../../components/Skeleton";
import { formatDay } from "../../lib/format";
import { objectiveName, targetText } from "../../lib/objectives";
import { useMoney } from "../../lib/privacy";
import { pageSummary } from "./needStory";
import { ObjectiveActions, ObjectiveBand, ObjectiveProgress } from "./ObjectiveBand";
import { ObjectiveSheet } from "./ObjectiveSheet";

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

/**
 * Planejar › Objetivos: patrimônio, valor numa classe e renda mensal. Cada
 * objetivo em andamento é uma faixa de largura inteira com quanto falta,
 * quando chega (três cenários), o aporte para o prazo e o "e se"; os
 * concluídos ficam em cartões pequenos no fim.
 */
export function ObjectivesScreen() {
  const objectives = useObjectives();
  const [sheet, setSheet] = useState<{ objective: Objective | null } | null>(null);
  const hasIncomeGoal = objectives.data?.objectives.some((o) => o.kind === "monthly_income") ?? false;

  return (
    <Page className="objectives">
      <PageHeader
        title="Para onde a carteira vai?"
        summary={
          <>
            {pageSummary(objectives.data?.objectives ?? [])} A meta de renda também aparece em <a href="#/renda">Renda</a>.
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
        <div className="objective-bands" role="status" aria-label="Carregando os objetivos">
          <Skeleton height={520} radius={22} />
          <Skeleton height={520} radius={22} />
        </div>
      )}
      {objectives.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar os objetivos</h2>
          <p className="state-card__text">{errorMessage(objectives.error)}</p>
          <MagneticButton onClick={() => void objectives.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {objectives.data && <Loaded data={objectives.data} onEdit={(objective) => setSheet({ objective })} />}

      <ObjectiveSheet
        open={sheet !== null}
        onClose={() => setSheet(null)}
        objective={sheet?.objective ?? null}
        defaults={objectives.data?.defaults ?? FALLBACK_DEFAULTS}
        hasIncomeGoal={hasIncomeGoal}
      />
    </Page>
  );
}

function Loaded({ data, onEdit }: Readonly<{ data: ObjectivesResponse; onEdit: (objective: Objective) => void }>) {
  const active = data.objectives.filter((o) => o.status === "active");
  const achieved = data.objectives.filter((o) => o.status === "achieved");

  if (data.objectives.length === 0) {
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
      {active.length > 0 && (
        <section aria-labelledby="objectives-active">
          <h2 id="objectives-active" className="section-title">
            Em andamento
          </h2>
          <ul className="objective-bands objective-list">
            {active.map((objective, index) => (
              <ObjectiveBand key={objective.id} objective={objective} defaults={data.defaults} onEdit={onEdit} index={index} />
            ))}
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
        </section>
      )}
      {achieved.length > 0 && (
        <section aria-labelledby="objectives-achieved">
          <h2 id="objectives-achieved" className="section-title">
            Concluídos
          </h2>
          <Grid as="ul" cols="auto" minWidth="340px" alignStart className="objective-list">
            {achieved.map((objective, index) => (
              <AchievedCard key={objective.id} objective={objective} onEdit={onEdit} index={active.length + index} />
            ))}
          </Grid>
        </section>
      )}
    </>
  );
}

type CardProps = { objective: Objective; onEdit: (objective: Objective) => void; index: number };

/** Um objetivo concluído: o cartão pequeno, com a meta, a barra e a data. */
function AchievedCard({ objective, onEdit, index }: Readonly<CardProps>) {
  const money = useMoney();
  const name = objectiveName(objective);
  const target = targetText(objective, money);
  return (
    <Reveal as="li" index={index}>
      <GlassCard as="article" className="objective-card objective-card--achieved" aria-label={name}>
        <header className="objective-card__head">
          <div>
            <h3 className="objective-card__name">{name}</h3>
            <p className="objective-card__target">
              Meta de <strong>{target}</strong>
            </p>
          </div>
          <ObjectiveActions objective={objective} onEdit={onEdit} />
        </header>
        <ObjectiveProgress objective={objective} index={index} />
        <output className="objective-card__done">
          <IconCheck width={18} height={18} /> Concluído
          {objective.achieved_at ? ` em ${formatDay(objective.achieved_at)}` : ""}.
        </output>
      </GlassCard>
    </Reveal>
  );
}
