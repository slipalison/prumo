import type { ReactNode } from "react";
import type { Risk, RiskMetrics } from "../../api/riskTypes";
import { HowToRead } from "../../components/HowToRead";
import { Grid, StatStrip, type Stat } from "../../components/Layout";
import { isoDay } from "../../lib/dates";
import { formatPercent, formatSignedPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { DrawdownPanel } from "./DrawdownPanel";
import { RiskPage } from "./RiskPage";
import { RollingVolatilityPanel } from "./RollingVolatilityPanel";
import { drawdownDates, formatVolatility, windowLabel } from "./riskFormat";
import { VOLATILITY_HOW } from "./riskHowTo";
import { riskAnswer, volatilityReading } from "./riskStory";
import { TermIn } from "./TermIn";

/**
 * Risco, a primeira das três páginas (`#/desempenho/risco`): quanto a
 * carteira oscila e quanto cai, contra o Ibovespa. Os dois números da pergunta
 * (volatilidade e maior queda) abrem a faixa; depois, as duas linhas no tempo.
 * O que anda junto e de onde vem o risco são as páginas ao lado
 * (`RiskTogetherScreen`, `RiskSourcesScreen`), com a mesma janela.
 */
export function RiskScreen() {
  return (
    <RiskPage
      title="Sua carteira oscila mais que o Ibovespa?"
      info={
        <>
          Quanto a cota da carteira oscilou na janela e a maior queda dela, contra o Ibovespa. A volatilidade é o desvio-padrão
          dos retornos diários, levado para o ano (× √252). É retrato do passado, com os retornos diários em reais e os
          proventos dentro: não é previsão nem recomendação. O que anda junto e de onde vem o risco estão nas duas páginas ao
          lado, na mesma janela.
        </>
      }
      infoLabel="Sobre a página Risco"
      renderAnswer={(risk) => {
        const answer = riskAnswer(risk);
        return answer === null ? null : <TermIn text={answer} word={risk.benchmark?.label ?? "Ibovespa"} />;
      }}
    >
      {(risk) => <Swings risk={risk} />}
    </RiskPage>
  );
}

function Swings({ risk }: Readonly<{ risk: Risk }>) {
  const money = useMoney();
  return (
    <>
      <section className="risk__summary" aria-label="Resumo do risco">
        <StatStrip items={summary(risk)} />
        <HowToRead
          yours={volatilityReading(risk, money) ?? undefined}
          measures={VOLATILITY_HOW.measures}
          scale={VOLATILITY_HOW.scale}
        />
      </section>
      {/* Do resumo ao detalhe: a queda e a oscilação no tempo (as duas linhas da janela, lado a lado). */}
      <Grid cols={2}>
        <DrawdownPanel risk={risk} />
        <RollingVolatilityPanel risk={risk} />
      </Grid>
    </>
  );
}

/** "a série começa em 10/02/2026" quando a série não cobre a janela inteira. */
function shortNote(metrics: RiskMetrics | null): ReactNode {
  if (!metrics || metrics.full_window) return null;
  return <span className="stat__note">a série começa em {isoDay(metrics.from, true)}</span>;
}

/** A maior queda da carteira; sem queda só quando há retorno medido. */
function drawdownValue(p: RiskMetrics | null): string {
  if (p?.drawdown) return formatSignedPercent(p.drawdown.depth_percent, 2);
  return p?.return_percent != null ? "Sem queda" : "—";
}

/** As datas da queda da carteira; sem ela, a queda do Ibovespa, se houver. */
function drawdownDetail(p: RiskMetrics | null, b: RiskMetrics | null): string | undefined {
  if (p?.drawdown) return drawdownDates(p.drawdown);
  return b?.drawdown ? `Ibovespa ${formatSignedPercent(b.drawdown.depth_percent, 2)}` : undefined;
}

/**
 * A faixa de números: primeiro os dois da pergunta da página (volatilidade e
 * maior queda, com o termo do glossário no rótulo), depois o contexto: a
 * rentabilidade da mesma janela e a segunda volatilidade, a da carteira de
 * hoje, com o rótulo e o detalhe dizendo por que ela difere da primeira.
 */
function summary(risk: Risk): Stat[] {
  const p = risk.portfolio;
  const b = risk.benchmark;
  const ibovVol = b?.volatility_percent ?? null;
  const ibovRet = b?.return_percent ?? null;
  const short = p?.volatility_percent === null;
  const span = windowLabel(risk.window);
  const items: Stat[] = [
    {
      id: "volatility",
      label: "Volatilidade",
      value: p?.volatility_percent != null ? formatVolatility(p.volatility_percent) : "—",
      detail: (
        <>
          {ibovVol !== null ? `Ibovespa ${formatVolatility(ibovVol)}` : "Ibovespa sem dado na janela"}
          {short && <span className="stat__note">histórico curto: {p.returns} pregões</span>}
          {shortNote(p)}
        </>
      ),
    },
    {
      id: "drawdown",
      label: "Maior queda",
      value: drawdownValue(p),
      detail: drawdownDetail(p, b),
      ...(p?.drawdown ? { tone: "down" as const } : {}),
    },
    {
      id: "return",
      label: `Rentabilidade em ${span}`,
      value: p?.return_percent != null ? formatSignedPercent(p.return_percent, 2) : "—",
      detail: ibovRet !== null ? `Ibovespa ${formatSignedPercent(ibovRet, 2)}` : undefined,
      info: "Pelo método de cotas, com os proventos recebidos: o aporte não conta como ganho. É a mesma rentabilidade da página Rentabilidade, medida nesta janela.",
    },
    {
      id: "model",
      label: "Volatilidade com os pesos de hoje",
      value: risk.model ? formatVolatility(risk.model.volatility_percent) : "—",
      detail: risk.model ? (
        <>
          se os pesos de hoje valessem os {span} inteiros
          <span className="stat__note">{formatPercent(risk.model.covered_weight_percent, 1)} da carteira na conta</span>
        </>
      ) : (
        `precisa de ${risk.limits.min_common} pregões em comum na janela inteira`
      ),
      info: "Quanto a carteira de hoje teria oscilado na janela se os pesos fossem os de hoje o tempo todo. É diferente da primeira volatilidade, que é a da carteira como ela foi em cada dia, com os pesos de cada dia. Renda fixa por valor e ativo sem histórico na janela inteira entram como se não oscilassem. É desta conta que sai a parte do risco de cada ativo, na página “Risco: de onde vem”.",
    },
  ];
  return items;
}
