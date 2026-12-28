import { useEffect, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import { useRisk } from "../../api/risk";
import type { Risk } from "../../api/riskTypes";
import { GlassCard } from "../../components/GlassCard";
import { HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { ViewSwap } from "../../components/Reveal";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { cx } from "../../lib/cx";
import { isoDay } from "../../lib/dates";
import { replaceHash } from "../../lib/historyEntry";
import { hashQuery } from "../../lib/route";
import { windowLabel, WINDOWS } from "./riskFormat";
import { setRiskWindow, useRiskWindow, windowFromQuery } from "./riskWindow";
import "../performance/performance.css";
import "./risk.css";

type RiskPageProps = {
  /** A pergunta da página. */
  title: string;
  /** O que a página traz e o limite dela (retrato do passado), no ⓘ do título. */
  info: ReactNode;
  infoLabel: string;
  /** A resposta em uma frase, pela regra da página (`riskStory.ts`); `null` sem dado para responder. */
  renderAnswer: (risk: Risk) => ReactNode;
  /** Os painéis da página, com o risco da janela escolhida. */
  children: (risk: Risk) => ReactNode;
};

/**
 * Quem chega por um link que diz a janela (`?janela=12m`: os sinais vitais do
 * Desempenho, que são de 12 meses) abre nela. Feito ao nascer, antes do
 * primeiro pedido, para a página não pedir a janela antiga e depois a certa.
 */
function adoptWindowFromAddress(): boolean {
  const asked = windowFromQuery(hashQuery(window.location.hash));
  if (asked) setRiskWindow(asked);
  return asked !== null;
}

/**
 * A casca das três páginas do Risco (docs/design.md, "Desempenho › Risco"): a
 * pergunta, a resposta, a janela (a mesma nas três) e o botão "Como ler" no
 * cabeçalho; depois os estados que valem para todas (carregando, erro com
 * "Tentar de novo", sem nada para medir, série sendo refeita) e a linha que
 * diz de quando a quando a janela vai. É retrato do passado, nunca previsão
 * nem recomendação. Método em `docs/risco.md`.
 */
export function RiskPage({ title, info, infoLabel, renderAnswer, children }: Readonly<RiskPageProps>) {
  const [fromAddress] = useState(adoptWindowFromAddress);
  const [selected, setSelected] = useRiskWindow();
  const risk = useRisk(selected);

  // A janela do link já foi adotada: o endereço volta ao da página, sem entrada nova no histórico.
  useEffect(() => {
    if (fromAddress) replaceHash(window.location.hash.split("?", 1)[0] ?? "");
  }, [fromAddress]);

  return (
    <Page className={cx("risk", risk.isPlaceholderData && "is-stale")}>
      <PageHeader
        title={title}
        summary={risk.data && !nothingToMeasure(risk.data) ? (renderAnswer(risk.data) ?? undefined) : undefined}
        info={info}
        infoLabel={infoLabel}
        actions={
          <>
            <Segmented className="period-picker" label="Janela" options={WINDOWS} value={selected} onChange={setSelected} />
            <HowToReadToggle />
          </>
        }
      />

      {risk.isPending && (
        <output className="risk__loading" aria-label="Carregando o risco">
          <Skeleton height={96} radius={22} />
          <Skeleton height={300} radius={22} />
        </output>
      )}
      {risk.isError && (
        <GlassCard as="section" className="state-card" role="alert">
          <h2 className="state-card__title">Não consegui carregar o risco</h2>
          <p className="state-card__text">{errorMessage(risk.error)}</p>
          <MagneticButton onClick={() => void risk.refetch()}>Tentar de novo</MagneticButton>
        </GlassCard>
      )}
      {risk.data && <Loaded risk={risk.data}>{children}</Loaded>}
    </Page>
  );
}

/** Carteira sem série e sem ativo: a página diz o que fazer em seguida, sem resposta nem painel. */
function nothingToMeasure(risk: Risk): boolean {
  return risk.assets.length === 0 && !risk.portfolio;
}

function Loaded({ risk, children }: Readonly<{ risk: Risk; children: (risk: Risk) => ReactNode }>) {
  if (nothingToMeasure(risk)) {
    return (
      <GlassCard as="section" className="state-card">
        <h2 className="state-card__title">Ainda não há o que medir</h2>
        <p className="state-card__text">
          O risco sai da série da carteira e do histórico de preço de cada ativo. Cadastre seus ativos na{" "}
          <a href="#/carteira">Carteira</a> ou <a href="#/carteira/importar-b3">importe o extrato da B3</a>.
        </p>
      </GlassCard>
    );
  }
  return (
    <>
      {risk.rebuilding_since && (
        <output className="risk__notice">
          Refazendo a série desde {isoDay(risk.rebuilding_since, true)}. Os números se acertam em instantes.
        </output>
      )}
      {risk.from && risk.to && (
        <p className="risk__window">
          <Term id="janela">Janela</Term> de {windowLabel(risk.window)}: do fechamento de {isoDay(risk.from, true)} ao último
          fechamento guardado, {isoDay(risk.to, true)} ({risk.trading_days} <Term id="pregao">pregões</Term>; o de hoje entra depois
          do fechamento).
        </p>
      )}
      {/* Os painéis da janela que chegou: quando a janela muda, eles entram de novo (as linhas se desenham, as barras
          crescem, as bolhas surgem) em vez de trocar os números no lugar. Enquanto a nova não chega, os de antes
          recuam (`.is-stale`). */}
      <ViewSwap view={risk.window} className="risk__body">
        {children(risk)}
      </ViewSwap>
    </>
  );
}
