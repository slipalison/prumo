import { useMemo } from "react";
import type { AllocationHistory } from "../../api/allocationHistoryTypes";
import type { IncomeHistory } from "../../api/incomeHistoryTypes";
import type { IncomeSummary } from "../../api/incomeTypes";
import type { Performance } from "../../api/performanceTypes";
import type { Risk } from "../../api/riskTypes";
import { Sparkline } from "../../components/chart/Sparkline";
import { Delta } from "../../components/Delta";
import { Panel, StatStrip, type Stat } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { rollingTwelve } from "../../lib/incomeRolling";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import {
  concentrationSign,
  drawdownSign,
  goalSign,
  incomeSign,
  NO_VALUE,
  returnSign,
  vitalHeadline,
  volatilitySign,
  type VitalId,
  type VitalLink,
  type VitalSign,
} from "./vitalSignsStory";
import "./performance.css";
import "./vitalSigns.css";

/** O que a faixa precisa de uma consulta: o dado e o estado dela (o `UseQueryResult` do TanStack serve). */
export type VitalSource<T> = {
  data: T | undefined;
  isPending: boolean;
  isError: boolean;
  refetch?: () => unknown;
};

type VitalSignsProps = {
  /** `GET /performance?period=12m`. */
  performance: VitalSource<Performance>;
  /** `GET /risk?window=12m`. */
  risk: VitalSource<Risk>;
  /** `GET /history/allocation?period=12m&step=month`. */
  allocation: VitalSource<AllocationHistory>;
  /** `GET /income/summary`. */
  income: VitalSource<IncomeSummary>;
  /** `GET /income/history` por mês, líquido, pela data de pagamento (a soma móvel). */
  incomeHistory: VitalSource<IncomeHistory>;
  /** Leva até um painel desta tela, pelo `id` dele (o que a Rentabilidade pede). */
  onJump: (panelId: string) => void;
};

/** De qual consulta cada número depende. */
const SOURCE: Record<VitalId, "performance" | "risk" | "allocation" | "income"> = {
  return: "performance",
  volatility: "risk",
  drawdown: "risk",
  goal: "allocation",
  concentration: "allocation",
  income: "income",
};

const ORDER: readonly VitalId[] = ["return", "volatility", "drawdown", "goal", "concentration", "income"];

const LABEL: Record<VitalId, string> = {
  return: "Rentabilidade",
  volatility: "Volatilidade",
  drawdown: "Queda desde o pico",
  goal: "Distância da meta",
  concentration: "Concentração",
  income: "Renda 12 meses",
};

function VitalLinkView({ link, onJump }: Readonly<{ link: VitalLink; onJump: (panelId: string) => void }>) {
  // O espaço sem quebra prende a seta à última palavra: ela nunca fica sozinha na linha de baixo.
  const arrow = (
    <span className="vital__arrow" aria-hidden="true">
      {" →"}
    </span>
  );
  if ("route" in link) {
    return (
      <a className="vital__link" href={link.route}>
        {link.text}
        {arrow}
      </a>
    );
  }
  return (
    <a
      className="vital__link"
      href="#/desempenho"
      onClick={(event) => {
        event.preventDefault();
        onJump(link.panel);
      }}
    >
      {link.text}
      {arrow}
    </a>
  );
}

/** O corpo de um número: o traço, a comparação escrita, o que falta e o link. */
function VitalBody({ sign, index, onJump }: Readonly<{ sign: VitalSign; index: number; onJump: (panelId: string) => void }>) {
  const { compare } = sign;
  // A posição na cascata (`--i`) desce até o traço: os seis se desenham um depois do outro, 30 ms de cada vez.
  return (
    <div className="vital" style={staggerIndex(index)}>
      <Sparkline values={sign.series} baseline={sign.baseline} />
      {compare?.kind === "delta" && (
        <Delta
          value={compare.value}
          format={compare.format}
          reference={compare.reference}
          better={compare.better}
          epsilon={compare.epsilon}
          equal={compare.equal}
          note={compare.note}
          className="vital__compare"
        />
      )}
      {compare?.kind === "text" && <span className="vital__compare">{compare.text}</span>}
      {sign.notes.map((note) => (
        <span key={note} className="vital__note">
          {note}
        </span>
      ))}
      <VitalLinkView link={sign.link} onJump={onJump} />
    </div>
  );
}

/** O número ainda não chegou (esqueleto) ou a consulta falhou (o motivo e como tentar de novo). */
function waiting(id: VitalId, source: VitalSource<unknown>): Stat {
  const label = LABEL[id];
  if (source.isError) {
    return {
      id,
      label,
      value: NO_VALUE,
      detail: (
        <div className="vital">
          <span className="vital__note">Não consegui carregar este número.</span>
          {source.refetch && (
            <button type="button" className="vital__retry" onClick={() => void source.refetch?.()}>
              Tentar de novo
            </button>
          )}
        </div>
      ),
    };
  }
  return {
    id,
    label,
    value: <Skeleton height={22} width="70%" />,
    detail: <span className="sr-only">Carregando {label.toLowerCase()}</span>,
  };
}

/**
 * Os sinais vitais: em um olhar, como a carteira está e para onde está indo.
 * O título é a resposta montada pelas regras de cada número (sem nota nem
 * semáforo); embaixo, seis números dos últimos 12 meses, cada um com a
 * referência e o sentido escritos, o traço da mesma janela (cinza, a ponta em
 * dourado) e o link para a visão que o detalha. Recebe as consultas por props:
 * uma tela "Saúde" pode montá-lo de novo. Um número sem dado diz o que falta, e
 * a faixa segue com os outros. Método em docs/desempenho.md.
 */
export function VitalSigns({ performance, risk, allocation, income, incomeHistory, onJump }: Readonly<VitalSignsProps>) {
  const money = useMoney();
  const sources = { performance, risk, allocation, income };
  const rolling = useMemo(
    () => (incomeHistory.data ? rollingTwelve(incomeHistory.data.buckets, incomeHistory.data.today) : null),
    [incomeHistory.data],
  );
  const points = allocation.data?.points;
  const headline = vitalHeadline({ performance: performance.data, risk: risk.data, allocation: points });

  const signs: Record<VitalId, VitalSign | null> = {
    return: performance.data ? returnSign(performance.data) : null,
    volatility: risk.data ? volatilitySign(risk.data) : null,
    drawdown: risk.data ? drawdownSign(risk.data) : null,
    goal: points ? goalSign(points) : null,
    concentration: points ? concentrationSign(points) : null,
    income: income.data ? incomeSign(income.data, rolling, money) : null,
  };

  const items: Stat[] = ORDER.map((id, index) => {
    const sign = signs[id];
    if (!sign) return waiting(id, sources[SOURCE[id]]);
    return {
      id,
      label: sign.label,
      value: sign.value,
      detail: <VitalBody sign={sign} index={index} onJump={onJump} />,
      info: sign.info,
    };
  });

  return (
    <Panel
      className="vital-signs"
      title={headline ?? "Sinais vitais da carteira"}
      subtitle="Últimos 12 meses. Cada número leva à visão que o detalha; o traço é a mesma janela, com a ponta em dourado."
      info="Seis números que respondem juntos como a carteira está: rentabilidade contra o CDI, volatilidade contra o Ibovespa, distância do pico, distância das metas, concentração e renda. Cada um sai da mesma conta da tela que o detalha. É retrato do passado, sem nota nem recomendação."
      infoLabel="Sobre os sinais vitais"
    >
      <StatStrip items={items} inset />
    </Panel>
  );
}
