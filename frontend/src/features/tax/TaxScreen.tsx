import { Fragment, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { TaxMonth, TaxMonths, TaxpayerRef } from "../../api/taxTypes";
import { StatusPill } from "../../components/DataTable";
import { GlassCard } from "../../components/GlassCard";
import { IconAlert } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { cx } from "../../lib/cx";
import { useMoney } from "../../lib/privacy";
import { useSort } from "../../lib/useSort";
import { HowToReadToggle } from "../../components/HowToRead";
import { Term } from "../../components/Term";
import { AbroadNote, AbroadPanel } from "./AbroadPanel";
import { CarryforwardPanel } from "./CarryforwardPanel";
import { CoveragePanel } from "./CoveragePanel";
import { DeclarationPanel } from "./DeclarationPanel";
import { ExemptionPanel } from "./ExemptionPanel";
import { hasActivity } from "./monthActivity";
import { MonthDetails, MonthsPanel } from "./MonthsPanel";
import { PendingTransfersPanel } from "./PendingTransfersPanel";
import { usePortfolioScope } from "../../app/portfolioScope";
import { SkippedPanel } from "./SkippedPanel";
import { APURACAO_SORT, detailPools } from "./taxSort";
import { darfAnswer, declarationYear, detailsSubtitle, openDarfs, type DarfAnswer, type YearMonthRef } from "./taxStory";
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

/** Os chips do ano-calendário, à direita do título (iguais nas duas páginas). */
function YearChips({ covered, year, onChoose }: Readonly<{ covered: number[]; year: number | null; onChoose: (year: number) => void }>) {
  if (covered.length === 0) return null;
  return (
    <fieldset className="chips" aria-label="Ano-calendário">
      {covered.map((option) => (
        <button
          key={option}
          type="button"
          className={cx("chip chip--quick", option === year && "is-active")}
          aria-pressed={option === year}
          onClick={() => onChoose(option)}
        >
          {option}
        </button>
      ))}
    </fieldset>
  );
}

/** O aviso de responsabilidade: sempre à vista, em uma linha, nas duas páginas. */
function Disclaimer() {
  return (
    <aside className="tax-disclaimer" role="note" aria-label="Aviso de responsabilidade">
      <IconAlert width={18} height={18} className="tax-disclaimer__icon" />
      <p>{DISCLAIMER}</p>
      <InfoTip label="Mais sobre o aviso de responsabilidade" align="end" placement="bottom">
        {DISCLAIMER_MORE}
      </InfoTip>
    </aside>
  );
}

/** Com mais de uma carteira (ou titular que não é o "Eu"), o topo diz de quem é a apuração. */
function useWhoseTax(months: TaxMonths | undefined): string | undefined {
  const { everything } = usePortfolioScope();
  const taxpayer = months?.taxpayer;
  return taxpayer && (everything.length > 1 || !taxpayer.is_self) ? whoseTax(taxpayer) : undefined;
}

/** Erro com o motivo e o "Tentar de novo". */
function ErrorCard({ title, error, onRetry }: Readonly<{ title?: string; error: unknown; onRetry: () => void }>) {
  return (
    <GlassCard as="section" role="alert" className="state-card">
      {title && <h2 className="state-card__title">{title}</h2>}
      <p className="state-card__text">{errorMessage(error)}</p>
      <MagneticButton variant="ghost" magnetic={false} onClick={onRetry}>
        Tentar de novo
      </MagneticButton>
    </GlassCard>
  );
}

function Loading({ label }: Readonly<{ label: string }>) {
  return (
    <output className="tax__loading" aria-label={label}>
      <Skeleton height={120} radius={22} />
      <Skeleton height={260} radius={22} />
    </output>
  );
}

type TaxPageProps = {
  title: string;
  eyebrow?: string;
  summary: ReactNode;
  info: string;
  infoLabel: string;
  actions: ReactNode;
  children: ReactNode;
};

/** A casca das duas páginas de Impostos: o cabeçalho com os anos e o aviso de responsabilidade. */
function TaxPage({ children, ...header }: Readonly<TaxPageProps>) {
  return (
    <Page className="tax">
      <PageHeader {...header} />
      <Disclaimer />
      {children}
    </Page>
  );
}

/**
 * Impostos › Imposto do mês: no topo, se há DARF em atraso ou a pagar (de
 * qualquer ano, com o link para a linha); o DARF de cada mês com vencimento e
 * a marca de pago, o isentômetro do mês, o prejuízo a compensar, o que ficou
 * fora da conta e o saldo de antes do Prumo. A conta é do servidor
 * (docs/ir.md); a tela só mostra, e o aviso de responsabilidade fica sempre à
 * vista, em uma linha. A declaração do ano é a outra página da área.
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
  const everyYear = useTaxMonthsOf(covered.filter((y) => y <= today.getFullYear()));
  const answer = everyYear ? darfAnswer(openDarfs(everyYear), money) : null;
  const eyebrow = useWhoseTax(months.data);
  const show = (at: YearMonthRef) => {
    setChosen(at.year);
    setTarget(at);
  };
  const choose = (option: number) => {
    setChosen(option);
    setTarget(null);
  };

  const pending = months.data?.pending_transfers ?? [];
  const active = months.data?.months.filter(hasActivity) ?? [];

  return (
    <TaxPage
      title="Quanto devo de imposto?"
      eyebrow={eyebrow}
      summary={answer && <DarfSummary answer={answer} onShow={show} />}
      info="O DARF de cada mês com o IR retido, o isentômetro, o prejuízo a compensar e a multa e os juros de DARF em atraso, a partir do seu livro de lançamentos. A declaração do ano está na página Declaração anual."
      infoLabel="Sobre o imposto do mês"
      actions={
        <>
          {/* A ordem das ações de cabeçalho no app: o recorte (ano, período, janela), o "Como ler" e, por fim, a ação da tela. */}
          <YearChips covered={covered} year={year} onChoose={choose} />
          <HowToReadToggle />
        </>
      }
    >
      {carry.isError && <ErrorCard error={carry.error} onRetry={() => void carry.refetch()} />}
      {(carry.isPending || months.isPending) && !carry.isError && <Loading label="Carregando os impostos" />}
      {months.isError && <ErrorCard title={`Não consegui apurar ${year}`} error={months.error} onRetry={() => void months.refetch()} />}

      {months.data ? (
        <Grid cols="main-aside" alignStart>
          <MonthsPanel data={months.data} target={target?.year === months.data.year ? target.month : null} />
          <div className="tax-side">
            {pending.length > 0 && <PendingTransfersPanel pending={pending} />}
            <ExemptionPanel data={months.data} />
            <AbroadNote year={months.data.year} />
            <SkippedPanel skipped={months.data.skipped} subtitle="O que o Prumo não calculou nos meses, e por quê" />
            {carry.data && <CarryforwardPanel carry={carry.data} />}
          </div>
        </Grid>
      ) : (
        carry.data && <CarryforwardPanel carry={carry.data} />
      )}

      {active.length > 0 && <MonthDetailsPanel months={active} />}
    </TaxPage>
  );
}

/**
 * "Como cada mês foi apurado": a conta de cada mês com movimento, e uma ordem
 * só para as tabelas de todos eles, com o "Ordenar por" no alto do painel. Há
 * o que ordenar quando algum mês tem dois grupos ou mais.
 */
function MonthDetailsPanel({ months }: Readonly<{ months: TaxMonth[] }>) {
  const sort = useSort(APURACAO_SORT, { count: Math.max(0, ...months.map((month) => detailPools(month).length)) });
  return (
    <Panel compact title="Como cada mês foi apurado" subtitle={detailsSubtitle(months.length)}>
      <SortBar sort={sort} />
      <div className="tax-details">
        {months.map((month) => (
          <MonthDetails key={month.month} month={month} sort={sort} />
        ))}
      </div>
    </Panel>
  );
}

/**
 * Impostos › Declaração anual: o que vai para o programa da Receita, ficha a
 * ficha (com o resumo no seletor do painel), o que ficou fora da declaração e
 * o que o Prumo cobre. Abre no ano que se entrega agora (`declarationYear`).
 */
export function DeclarationScreen() {
  const carry = useCarryforward();
  const covered = carry.data?.covered_years ?? [];
  const [chosen, setChosen] = useState<number | null>(null);
  const year = chosen ?? declarationYear(covered, new Date());
  const months = useTaxMonths(year);
  const irpf = useIrpf(year);
  const eyebrow = useWhoseTax(months.data);

  return (
    <TaxPage
      title="O que vai na declaração?"
      eyebrow={eyebrow}
      summary={
        year !== null && (
          <>
            Ano-calendário {year}, no <Term id="irpf">IRPF</Term> {year + 1}: <Term id="bens-direitos">Bens e Direitos</Term>, rendimentos,
            renda variável e o exterior (<Term id="lei-14754">Lei 14.754</Term>), campo a campo para copiar.
          </>
        )
      }
      info="Cada campo do programa da Receita, na ordem dele, a partir do seu livro de lançamentos e dos proventos. O DARF de cada mês, o isentômetro e o prejuízo a compensar estão na página Imposto do mês."
      infoLabel="Sobre a declaração anual"
      actions={<YearChips covered={covered} year={year} onChoose={setChosen} />}
    >
      {carry.isError && <ErrorCard error={carry.error} onRetry={() => void carry.refetch()} />}
      {(carry.isPending || irpf.isPending) && !carry.isError && <Loading label="Carregando a declaração" />}
      {irpf.isError && <ErrorCard title={`Não consegui montar a declaração de ${year}`} error={irpf.error} onRetry={() => void irpf.refetch()} />}

      {irpf.data && (
        <>
          <DeclarationPanel irpf={irpf.data} />
          <AbroadPanel year={irpf.data.year} />
          <Grid cols={2} alignStart>
            <SkippedPanel skipped={irpf.data.skipped} subtitle="O que o Prumo não pôs na declaração, e por quê" />
            <CoveragePanel year={irpf.data.year} />
          </Grid>
        </>
      )}
    </TaxPage>
  );
}
