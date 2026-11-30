import { errorMessage } from "../../api/client";
import { useDiversification } from "../../api/risk";
import type { Diversification, DiversificationWindow, RiskWindow } from "../../api/riskTypes";
import { GlassCard } from "../../components/GlassCard";
import { Grid, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { describeCoefficient, formatCoefficient, windowLabel } from "./riskFormat";
import { averageTitle, oppositeTitle } from "./riskStory";
import "./riskViews.css";

/**
 * A diversificação do risco, em dois painéis lado a lado: a correlação média
 * dos pares em cada janela (os ativos andam mais juntos que antes?) e os
 * pares que menos andam juntos na janela escolhida (quem amortece?). Os
 * números vêm do servidor numa consulta só (`GET /risk/diversification`), com
 * a mesma conta de cada janela do `/risk`.
 */
export function DiversificationRow({ selected }: Readonly<{ selected: RiskWindow }>) {
  const query = useDiversification();
  if (query.isPending) {
    return (
      <output className="risk__loading" aria-label="Carregando a diversificação">
        <Skeleton height={220} radius={22} />
      </output>
    );
  }
  if (query.isError) {
    return (
      <GlassCard as="section" className="state-card" role="alert">
        <h2 className="state-card__title">Não consegui carregar a diversificação</h2>
        <p className="state-card__text">{errorMessage(query.error)}</p>
        <MagneticButton onClick={() => void query.refetch()}>Tentar de novo</MagneticButton>
      </GlassCard>
    );
  }
  return (
    <Grid cols={2}>
      <CorrelationAveragePanel data={query.data} selected={selected} />
      <OppositePairsPanel data={query.data} selected={selected} />
    </Grid>
  );
}

type PanelProps = Readonly<{ data: Diversification; selected: RiskWindow }>;

/** A largura da barra: a correlação na escala natural dela, de 0 a 1. */
const barWidth = (average: number) => `${Math.min(Math.abs(average), 1) * 100}%`;

/**
 * A correlação média dos pares por janela: barras horizontais na mesma escala
 * (0 a 1), cinza, e a janela escolhida no topo da tela em destaque. Cada linha
 * diz quantos ativos entraram, porque as janelas longas só contam os ativos
 * que já existiam nelas.
 */
export function CorrelationAveragePanel({ data, selected }: PanelProps) {
  const title = averageTitle(data.windows, selected);
  const any = data.windows.some((w) => w.average !== null);
  return (
    <Panel
      title={title}
      subtitle="Média simples da correlação entre todos os pares de ativos, por janela; a janela escolhida em destaque"
      info={`Para cada janela, a média da correlação dos retornos diários de todos os pares de ativos que têm pelo menos ${data.min_common} pregões em comum nela (a matriz de baixo, janela a janela). Perto de 1: os ativos sobem e caem juntos, e diversificam pouco; perto de 0: andam sem relação; negativa: andam em sentido oposto. É retrato do passado, não previsão. Cada janela conta só os ativos que já tinham histórico nela, e a média é simples, sem ponderar pelo peso.`}
      infoLabel="Como se calcula a correlação média"
    >
      {any ? (
        <ol className="risk-avg" aria-label="Correlação média por janela">
          {data.windows.map((w) => (
            <AverageRow key={w.window} row={w} selected={w.window === selected} />
          ))}
        </ol>
      ) : (
        <p className="field__hint">
          A média aparece com dois ativos que tenham pelo menos {data.min_common} pregões em comum na janela.
        </p>
      )}
    </Panel>
  );
}

function AverageRow({ row, selected }: Readonly<{ row: DiversificationWindow; selected: boolean }>) {
  const { average } = row;
  return (
    <li className={cx("risk-avg__row", selected && "is-selected")} aria-current={selected ? "true" : undefined}>
      <span className="risk-avg__label">{windowLabel(row.window)}</span>
      <span className="risk-avg__bar" aria-hidden="true">
        {average !== null && <span style={{ width: barWidth(average) }} />}
      </span>
      <strong className="risk-avg__value">{average === null ? "—" : formatCoefficient(average)}</strong>
      <span className="risk-avg__note">
        {average === null
          ? "sem par com pregões bastantes"
          : `${row.assets} ${plural(row.assets, ["ativo", "ativos"])}, ${row.pairs} ${plural(row.pairs, ["par", "pares"])}`}
      </span>
    </li>
  );
}

/**
 * Os pares que menos andam juntos na janela escolhida (os 5 de menor
 * correlação), no mesmo desenho da lista dos que andam juntos. Destaque
 * neutro: o número e o sentido escritos, sem dizer o que fazer com eles.
 */
export function OppositePairsPanel({ data, selected }: PanelProps) {
  const window = data.windows.find((w) => w.window === selected);
  const pairs = window?.lowest_pairs ?? [];
  return (
    <Panel
      title={oppositeTitle(window)}
      subtitle={`Os pares com a menor correlação em ${windowLabel(selected)}; abaixo de zero, andam em sentido oposto`}
      info="Os menores valores da matriz de correlação da janela, fora a diagonal: os pares que menos subiram e caíram nos mesmos pregões. Só abaixo de −0,2 o par anda de fato em sentido oposto; entre −0,2 e 0,2 não há relação clara. É o que aconteceu na janela, não uma garantia de que um amorteça o outro."
      infoLabel="De onde saem os pares opostos"
    >
      {pairs.length === 0 ? (
        <p className="field__hint">
          Aparecem com dois ativos que tenham pelo menos {data.min_common} pregões em comum na janela.
        </p>
      ) : (
        <ol className="risk-list">
          {pairs.map((pair) => (
            <li key={`${pair.a}-${pair.b}`} className="risk-list__item">
              <span className="risk-list__name">
                {pair.a_label} e {pair.b_label}
              </span>
              <strong className="risk-list__value">{formatCoefficient(pair.value)}</strong>
              <span className="risk-list__note">{describeCoefficient(pair.value)}</span>
            </li>
          ))}
        </ol>
      )}
    </Panel>
  );
}
