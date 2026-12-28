import type { ReactNode } from "react";
import type { ClassSummary } from "../../api/types";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { plural } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import { GoalBands } from "./GoalBands";
import { GoalRings } from "./GoalRings";
import { classGaps, classShares, goalTitle, hasTargets, SHARE_SUBTITLE, shareTitle } from "./portfolioStory";
import "./goal.css";

const TAP = "Toque na classe para ver os ativos.";

type GoalView = "bands" | "rings";

const VIEWS: readonly SegmentedOption<GoalView>[] = [
  { id: "bands", label: "Faixas" },
  { id: "rings", label: "Anéis" },
];

const HOW: Readonly<Record<GoalView, string>> = {
  bands:
    "A faixa de cima é a carteira de hoje; a de baixo, em contorno, é a divisão que você definiu. A fita liga cada classe a ela mesma: quando afina, a classe está acima da meta; quando abre, está abaixo. O que sobra de um lado é o que falta do outro. A inclinação da fita não quer dizer nada: ela só acompanha o lugar da classe nas duas faixas.",
  rings:
    "O anel de fora é a carteira de hoje; o de dentro, em contorno, é a divisão que você definiu. A distância da meta, no centro, é quanto da carteira teria de mudar de classe para ela ficar na meta: a metade da soma das distâncias.",
};

/**
 * O que o desenho mostra e o que o toque faz, sob o título. "p.p." ganha a
 * explicação aqui, uma vez, e não em cada distância escrita; o número vai na
 * mesma linha dele.
 */
function subtitleOf(view: GoalView, goals: boolean, assetCount: number): ReactNode {
  if (!goals) return `${SHARE_SUBTITLE}. ${TAP}`;
  const count = `${assetCount} ${plural(assetCount, ["ativo", "ativos"])}`;
  return (
    <>
      {view === "bands" ? "Até " : `${count}; hoje por fora, meta por dentro; até `}
      <span className="term-glue">
        0,5 <Term id="pp">p.p.</Term>
      </span>{" "}
      é na meta. {TAP}
    </>
  );
}

type ClassGoalPanelProps = {
  classes: ClassSummary[];
  assetCount: number;
  /** `false` em "Todas": cada carteira tem as suas metas, e aqui só há a divisão de hoje. */
  withGoals?: boolean;
};

/**
 * "A carteira está na meta?": a carteira de hoje contra a divisão que a pessoa
 * definiu, e o índice das classes embaixo. O título é a conclusão, a mesma do
 * Início; o desenho mostra as classes na cor delas (cheio é hoje, contorno é a
 * meta); as células dizem tudo em palavras e levam aos ativos de cada uma.
 *
 * Duas visões do mesmo dado, com a escolha lembrada: enquanto houver desenho, as
 * duas valem. Com uma classe só não há o que comparar: sai o desenho, e o
 * seletor com ele.
 */
export function ClassGoalPanel({ classes, assetCount, withGoals = true }: Readonly<ClassGoalPanelProps>) {
  // A chave não é a do quadro antigo ("carteira.classes"): quem tinha Barras ou Rosca guardado abre em Faixas.
  const [chosen, setView] = useViewChoice<GoalView>("carteira.metas", ["bands", "rings"], "bands");
  const read = classShares(classes);
  const shares = withGoals ? read : read.map((share) => ({ ...share, target: 0 }));
  const goals = hasTargets(shares);
  const drawn = classGaps(shares).length > 1;
  const view = drawn ? chosen : "bands";
  const share = shareTitle(shares.map((one) => ({ assetClass: one.assetClass, share: one.current })));

  return (
    <Panel
      className="class-goal"
      title={(goals ? goalTitle(shares) : share) ?? "Carteira por classe"}
      subtitle={subtitleOf(view, goals, assetCount)}
      info={goals && drawn ? HOW[view] : undefined}
      infoLabel="Como ler o desenho"
      actions={drawn ? <Segmented label="Ver a carteira por classe como" options={VIEWS} value={view} onChange={setView} /> : undefined}
    >
      {view === "bands" ? <GoalBands shares={shares} canSetGoals={withGoals} /> : <GoalRings shares={shares} assetCount={assetCount} canSetGoals={withGoals} />}
    </Panel>
  );
}
