import { Fragment, useState } from "react";
import { errorMessage } from "../../api/client";
import type { Skipped, TaxpayerRef } from "../../api/taxTypes";
import { StatusPill } from "../../components/DataTable";
import { GlassCard } from "../../components/GlassCard";
import { IconAlert } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { FoldPanel } from "../income/FoldPanel";
import { CarryforwardPanel } from "./CarryforwardPanel";
import { CoveragePanel } from "./CoveragePanel";
import { DeclarationPanel } from "./DeclarationPanel";
import { ExemptionPanel } from "./ExemptionPanel";
import { hasActivity } from "./monthActivity";
import { MonthDetails, MonthsPanel } from "./MonthsPanel";
import { PendingTransfersPanel } from "./PendingTransfersPanel";
import { usePortfolioScope } from "../../app/portfolioScope";
import { SkippedPanel } from "./SkippedPanel";
import { darfAnswer, openDarfs, type DarfAnswer, type YearMonthRef } from "./taxStory";
import { DISCLAIMER, DISCLAIMER_MORE, periodName } from "./taxText";
import { useCarryforward, useIrpf, useTaxMonths, useTaxMonthsOf } from "./useTax";
import "./tax.css";

/** O ano que abre: o de hoje, se tem regra; senão o último com regra. */
function initialYear(covered: number[], today: Date): number | null {
  if (covered.length === 0) return null;
  const year = today.getFullYear();
  return covered.includes(year) ? year : Math.max(...covered.filter((y) => y <= year), Math.min(...covered));
}

/** De quem é a apuração, no alto da tela. */
function whoseTax(taxpayer: TaxpayerRef): string {
  return taxpayer.is_self ? "Seu IR" : `IR de ${taxpayer.name}`;
}

function mergeSkipped(...lists: Skipped[][]): Skipped[] {
  const seen = new Set<string>();
  const out: Skipped[] = [];
  for (const item of lists.flat()) {
    const key = `${item.subject}|${item.date ?? ""}|${item.reason}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(item);
  }
  return out;
}

/**
 * A resposta do topo: o selo (o mesmo da tabela) e a frase, com cada mês
 * citado virando um link que abre o ano dele e leva à linha na tabela.
 */
function DarfSummary({ answer, onShow }: Readonly<{ answer: DarfAnswer; onShow: (at: YearMonthRef) => void }>) {
  const last = answer.months.length - 1;
  return (
    <span className={cx("tax-answer", `tax-answer--${answer.status}`)}>
      <StatusPill status={answer.status}>{answer.pill}</StatusPill>
      <span className="sr-only">:</span> {answer.lead}
      {answer.months.map((at, index) => (
        <Fragment key={`${at.year}-${at.month}`}>
          {index > 0 && (index === last ? " e " : ", ")}
          <button type="button" className="tax-answer__link" onClick={() => onShow(at)}>
            {periodName(at.year, at.month)}
          </button>
        </Fragment>
      ))}
      .{answer.tail}
    </span>
  );
}

/**
 * Impostos: no topo, se há DARF em atraso ou a pagar (de qualquer ano, com o
 * link para a linha); o isentômetro do mês, o DARF de cada mês com vencimento
 * e a marca de pago, a declaração do ano para copiar, o que ficou fora da
 * conta e o saldo de prejuízo que a pessoa traz de antes. A conta é do
 * servidor (docs/ir.md); a tela só mostra, e o aviso de responsabilidade fica
 * sempre à vista, em uma linha.
 */
export function TaxScreen() {
  const money = useMoney();
  const carry = useCarryforward();
  const covered = carry.data?.covered_years ?? [];
  const [chosen, setChosen] = useState<number | null>(null);
  // O mês que a resposta do topo mandou ver: a linha dele ganha o foco e o destaque.
  const [target, setTarget] = useState<YearMonthRef | null>(null);
  const today = new Date();
  const year = chosen ?? initialYear(covered, today);
  const months = useTaxMonths(year);
  const irpf = useIrpf(year);
  const everyYear = useTaxMonthsOf(covered.filter((y) => y <= today.getFullYear()));
  const answer = everyYear ? darfAnswer(openDarfs(everyYear), money) : null;
  const show = (at: YearMonthRef) => {
    setChosen(at.year);
    setTarget(at);
  };
  const choose = (option: number) => {
    setChosen(option);
    setTarget(null);
  };

  const skipped = mergeSkipped(months.data?.skipped ?? [], irpf.data?.skipped ?? []);
  const pending = months.data?.pending_transfers ?? [];
  // Com mais de uma carteira (ou titular que não é o "Eu"), o topo diz de quem é a apuração.
  const { everything } = usePortfolioScope();
  const taxpayer = months.data?.taxpayer;
  const eyebrow = taxpayer && (everything.length > 1 || !taxpayer.is_self) ? whoseTax(taxpayer) : undefined;
  const active = months.data?.months.filter(hasActivity) ?? [];

  return (
    <Page className="tax">
      <PageHeader
        title="Imposto de renda"
        eyebrow={eyebrow}
        summary={answer && <DarfSummary answer={answer} onShow={show} />}
        info="Isentômetro, DARF de cada mês com o IR retido, prejuízo a compensar, multa e juros de DARF em atraso e o que vai para a declaração, a partir do seu livro de lançamentos e dos proventos."
        infoLabel="Sobre os impostos"
        actions={
          covered.length > 0 && (
            <fieldset className="chips" aria-label="Ano-calendário">
              {covered.map((option) => (
                <button
                  key={option}
                  type="button"
                  className={cx("chip chip--quick", option === year && "is-active")}
                  aria-pressed={option === year}
                  onClick={() => choose(option)}
                >
                  {option}
                </button>
              ))}
            </fieldset>
          )
        }
      />

      <aside className="tax-disclaimer" role="note" aria-label="Aviso de responsabilidade">
        <IconAlert width={18} height={18} className="tax-disclaimer__icon" />
        <p>{DISCLAIMER}</p>
        <InfoTip label="Mais sobre o aviso de responsabilidade" align="end" placement="bottom">
          {DISCLAIMER_MORE}
        </InfoTip>
      </aside>

      {carry.isError && (
        <GlassCard as="section" role="alert" className="state-card">
          <p className="state-card__text">{errorMessage(carry.error)}</p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void carry.refetch()}>
            Tentar de novo
          </MagneticButton>
        </GlassCard>
      )}

      {(carry.isPending || months.isPending) && !carry.isError && (
        <output className="tax__loading" aria-label="Carregando os impostos">
          <Skeleton height={120} radius={22} />
          <Skeleton height={260} radius={22} />
        </output>
      )}
      {months.isError && (
        <GlassCard as="section" role="alert" className="state-card">
          <h2 className="state-card__title">Não consegui apurar {year}</h2>
          <p className="state-card__text">{errorMessage(months.error)}</p>
        </GlassCard>
      )}

      {months.data ? (
        <Grid cols="main-aside" alignStart>
          <MonthsPanel data={months.data} target={target?.year === months.data.year ? target.month : null} />
          <div className="tax-side">
            {pending.length > 0 && <PendingTransfersPanel pending={pending} />}
            <ExemptionPanel data={months.data} />
            {carry.data && <CarryforwardPanel carry={carry.data} />}
            {(months.data || irpf.data) && <SkippedPanel skipped={skipped} />}
            <CoveragePanel year={months.data.year} />
          </div>
        </Grid>
      ) : (
        carry.data && <CarryforwardPanel carry={carry.data} />
      )}

      {irpf.data && <DeclarationPanel irpf={irpf.data} />}

      {active.length > 0 && (
        <FoldPanel title="Como cada mês foi apurado" count={active.length}>
          <div className="tax-details">
            {active.map((month) => (
              <MonthDetails key={month.month} month={month} />
            ))}
          </div>
        </FoldPanel>
      )}
    </Page>
  );
}
