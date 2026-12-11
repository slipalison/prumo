import { useRef, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { AbroadIncome, AbroadRealization, AbroadSkipped, PtaxQuote, TaxAbroad } from "../../api/taxAbroadTypes";
import type { Doubt } from "../../api/taxTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { signedMoney, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { keyBySource } from "../../lib/rowKeys";
import { orderKey, sortRows, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { abroadFormatters, abroadTitle, hasAbroad, summaryRows, type AbroadFormatters } from "./abroadFields";
import { ABROAD_NOTICE_TEXT, ABROAD_SKIP_TEXT, INCOME_LABEL } from "./abroadText";
import { DoubtTip } from "./DoubtTip";
import { skippedSort } from "./taxSort";
import { rateText } from "./taxText";
import { ABROAD_FIRST_YEAR, useTaxAbroad } from "./useTax";

const REALIZATION_LABEL: Record<AbroadRealization["kind"], string> = {
  sale: "Venda",
  redemption: "Resgate",
  amortization: "Amortização",
};

/** A data de uma venda ou de um provento, do mais antigo ao mais recente: a ordem da apuração. */
const OLDEST_FIRST = ["Mais antigo primeiro", "Mais recente primeiro"] as const;

/** Quanto do imposto pago nos EUA deduz: o retido, até o limite de 15% do bruto. A célula e a ordem usam a mesma conta. */
const deductible = (l: AbroadIncome) => Math.min(l.foreign_tax, l.credit_limit);

/** As vendas no exterior (`impostos.exterior.vendas`): o padrão é a ordem da apuração, pela data. */
const REALIZATIONS_SORT: SortSpec<AbroadRealization> = {
  id: "impostos.exterior.vendas",
  defaultIs: { by: "date", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (r) => r.symbol },
    { key: "date", label: "Data", kind: "date", first: "asc", phrases: OLDEST_FIRST, value: (r) => r.date },
    { key: "quantity", label: "Quantidade", kind: "number", value: (r) => r.quantity },
    // O negócio em reais não tem valor em dólar: vai para o fim.
    { key: "foreign", label: "Valor em dólar", kind: "number", value: (r) => (r.currency === "BRL" ? null : r.foreign_proceeds) },
    { key: "ptax", label: "PTAX", kind: "number", value: (r) => r.ptax?.sell ?? null },
    { key: "proceeds", label: "Valor em reais", kind: "number", value: (r) => r.proceeds },
    { key: "cost", label: "Custo em reais", kind: "number", value: (r) => r.cost },
    { key: "result", label: "Ganho ou perda", kind: "number", value: (r) => r.result },
  ],
};

/** Os proventos do exterior (`impostos.exterior.proventos`): o padrão é a data do pagamento, do mais antigo. */
const INCOMES_SORT: SortSpec<AbroadIncome> = {
  id: "impostos.exterior.proventos",
  defaultIs: { by: "pay_date", dir: "asc" },
  fields: [
    { key: "symbol", label: "Ativo", kind: "text", value: (l) => l.symbol },
    { key: "pay_date", label: "Pagamento", kind: "date", first: "asc", phrases: OLDEST_FIRST, value: (l) => l.pay_date },
    { key: "gross", label: "Bruto", kind: "number", value: (l) => l.gross },
    { key: "foreign_tax", label: "Retido nos EUA", kind: "number", value: (l) => l.foreign_tax },
    { key: "limit", label: "Deduz até (15%)", kind: "number", value: deductible },
    { key: "ptax", label: "PTAX do dia", kind: "number", value: (l) => l.ptax?.sell ?? null },
  ],
};

/** O que ficou fora no exterior (`impostos.exterior.fora`): os mesmos campos do "fora da conta" do Brasil. */
const ABROAD_SKIPPED_SORT = skippedSort("impostos.exterior.fora", ABROAD_SKIP_TEXT);

/** `5,4372`: a PTAX com quatro casas, como o Banco Central publica. */
function ptaxText(value: number): string {
  return value.toLocaleString("pt-BR", { minimumFractionDigits: 4, maximumFractionDigits: 6 });
}

/** A PTAX e, quando o dia não teve cotação, de que dia ela é (dúvida § 5.17). */
function PtaxCell({ quote, date, side }: Readonly<{ quote: PtaxQuote | null; date: string; side: "sell" | "both" }>) {
  if (!quote) return <>sem PTAX</>;
  const value = side === "sell" ? `venda ${ptaxText(quote.sell)}` : `venda ${ptaxText(quote.sell)}, compra ${ptaxText(quote.buy)}`;
  return (
    <>
      {value}
      {quote.day !== date && <span className="tax-payers">PTAX de {isoDay(quote.day, true)}, dia sem cotação</span>}
    </>
  );
}

function realizationColumns(fmt: AbroadFormatters, money: Money): DataColumn<AbroadRealization>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      sortBy: "symbol",
      cell: (r) => (
        <span className="tax-asset">
          <AssetIcon symbol={r.symbol} assetClass="intl_stocks" size="sm" />
          {r.symbol}
        </span>
      ),
    },
    { key: "date", label: "Data", sortBy: "date", cell: (r) => `${REALIZATION_LABEL[r.kind]} em ${isoDay(r.date, true)}` },
    { key: "quantity", label: "Quantidade", align: "end", wideOnly: true, sortBy: "quantity", cell: (r) => fmt.quantity(r.quantity, false) },
    {
      key: "foreign",
      label: "Valor em dólar",
      align: "end",
      sortBy: "foreign",
      cell: (r) => (r.currency === "BRL" ? "em reais" : fmt.usd(r.foreign_proceeds)),
    },
    { key: "ptax", label: "PTAX", sortBy: "ptax", cell: (r) => <PtaxCell quote={r.ptax} date={r.date} side="sell" /> },
    { key: "proceeds", label: "Valor em reais", align: "end", sortBy: "proceeds", cell: (r) => fmt.brl(r.proceeds) },
    { key: "cost", label: "Custo em reais", align: "end", sortBy: "cost", cell: (r) => fmt.brl(r.cost) },
    { key: "result", label: "Ganho ou perda", align: "end", sortBy: "result", cell: (r) => signedMoney(money, r.result) },
  ];
}

function incomeColumns(fmt: AbroadFormatters): DataColumn<AbroadIncome>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      sortBy: "symbol",
      cell: (l) => (
        <span className="tax-asset">
          <AssetIcon symbol={l.symbol} assetClass={l.income === "reit_distribution" ? "us_reits" : "intl_stocks"} size="sm" />
          {l.symbol}
        </span>
      ),
    },
    { key: "date", label: "Pagamento", sortBy: "pay_date", cell: (l) => `${INCOME_LABEL[l.income]} em ${isoDay(l.pay_date, true)}` },
    { key: "gross", label: "Bruto", align: "end", sortBy: "gross", cell: (l) => fmt.brl(l.gross) },
    { key: "foreign", label: "Retido nos EUA", align: "end", sortBy: "foreign_tax", cell: (l) => fmt.brl(l.foreign_tax) },
    { key: "limit", label: "Deduz até (15%)", align: "end", sortBy: "limit", cell: (l) => fmt.brl(deductible(l)) },
    { key: "ptax", label: "PTAX do dia", sortBy: "ptax", cell: (l) => <PtaxCell quote={l.ptax} date={l.pay_date} side="both" /> },
  ];
}

function Doubts({ doubts, only }: Readonly<{ doubts: Doubt[]; only: Doubt[] }>) {
  return (
    <>
      {doubts
        .filter((d) => only.includes(d))
        .map((d) => (
          <DoubtTip key={d} doubt={d} />
        ))}
    </>
  );
}

/** A apuração do ano numa tabela miúda, com o que fica pendente escrito. */
function SummaryTable({ report, fmt }: Readonly<{ report: TaxAbroad; fmt: AbroadFormatters }>) {
  return (
    <table className="tax-computed tax-abroad__summary">
      <caption className="sr-only">Apuração do exterior em {report.year}</caption>
      <tbody>
        {summaryRows(report.summary, report.year, fmt).map((row) => (
          <tr key={row.label}>
            <th scope="row">{row.label}</th>
            <td>{row.pending ? <strong>{row.shown}</strong> : row.shown}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Section({ title, children, actions }: Readonly<{ title: string; children: ReactNode; actions?: ReactNode }>) {
  return (
    <section className="tax-block" aria-label={title}>
      <h3 className="tax-subtitle">
        {title}
        {actions}
      </h3>
      {children}
    </section>
  );
}

/**
 * Impostos › Declaração anual › "Exterior: Lei 14.754": a apuração anual das
 * aplicações nos EUA (15% sobre ganhos e proventos, perdas compensadas, o
 * imposto pago lá deduzido até o limite), as vendas com a PTAX de cada data,
 * os proventos, o que ficou fora e a regra com as fontes (docs/ir.md § 10).
 * O que a lei deixa em aberto fica "Pendente", com o ponto a confirmar ao
 * lado.
 */
export function AbroadPanel({ year }: Readonly<{ year: number }>) {
  const money = useMoney();
  const abroad = useTaxAbroad(year);
  if (year < ABROAD_FIRST_YEAR) return null;
  const fmt = abroadFormatters(money);
  const report = abroad.data;

  return (
    <Panel
      title={report ? abroadTitle(report, money) : `Exterior em ${year}`}
      info="Ações, REITs, ETFs e títulos nos EUA seguem a Lei 14.754/2023 desde 1/1/2024: apuração anual, na declaração, à alíquota de 15%, sem isenção e sem DARF mensal. Fontes: a lei, a IN RFB 2.180/2024 e o Perguntas e Respostas IRPF 2026."
      infoLabel="Sobre o exterior na declaração"
      className="tax-abroad"
    >
      <p className="tax-facts">
        <strong>Exterior: Lei 14.754.</strong> Apuração anual, que entra na declaração de {year + 1}; não há{" "}
        <Term id="darf">DARF</Term> por mês. Valores em reais pela <Term id="ptax">PTAX</Term> do Banco Central.
      </p>
      {abroad.isPending && (
        <output className="tax__loading" aria-label="Carregando o exterior">
          <Skeleton height={140} radius={16} />
        </output>
      )}
      {abroad.isError && (
        <p role="alert" className="tax-facts">
          Não consegui apurar o exterior: {errorMessage(abroad.error)}
        </p>
      )}
      {report && <AbroadBody report={report} fmt={fmt} money={money} />}
    </Panel>
  );
}

/** O que ficou fora no exterior, com o motivo de cada item e o "Ordenar por". */
function AbroadSkippedList({ skipped, money }: Readonly<{ skipped: AbroadSkipped[]; money: Money }>) {
  const sort = useSort(ABROAD_SKIPPED_SORT, { count: skipped.length });
  const rows = sortRows(skipped, ABROAD_SKIPPED_SORT, sort.state);
  const keyOf = keyBySource(skipped, (s) => `${s.subject}-${s.reason}-${s.date ?? ""}`);
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? ABROAD_SKIPPED_SORT.id : "", orderKey(sort.state));
  return (
    <>
      <SortBar sort={sort} />
      <ul ref={list} className="tax-facts" aria-label="Não calculado no exterior">
        {rows.map((s) => {
          const key = keyOf(s);
          return (
            <li key={key} data-key={key}>
              <strong>{s.subject}</strong>
              {s.date && <> ({isoDay(s.date, true)})</>}: {ABROAD_SKIP_TEXT[s.reason]}
              {s.amount !== null && <> Valor: {money.brl(s.amount)}.</>}
            </li>
          );
        })}
      </ul>
    </>
  );
}

function AbroadBody({ report, fmt, money }: Readonly<{ report: TaxAbroad; fmt: AbroadFormatters; money: Money }>) {
  const { year } = report;
  const realizationSort = useSort(REALIZATIONS_SORT, { count: report.realizations.length });
  const incomeSort = useSort(INCOMES_SORT, { count: report.incomes.length });
  return (
    <>
      <HowToRead
        measures={
          <>
            O imposto de {rateText(report.rules.rate)} sobre o que as aplicações nos EUA renderam no ano: o ganho nas vendas e resgates
            (com a variação do dólar) mais os dividendos e juros, menos as perdas.
          </>
        }
        scale={
          <>
            Venda e custo vão a reais pela PTAX de venda do dia de cada um. O <Term id="imposto-pago-exterior">imposto pago no exterior</Term>{" "}
            deduz até {rateText(report.rules.rate)} de cada rendimento e não passa para outro ano; a perda que sobra passa para o ano seguinte.
          </>
        }
      />

      {hasAbroad(report) ? (
        <>
          <Section title={`Apuração de ${year}`} actions={<Doubts doubts={report.doubts} only={["abroad_credit_with_loss", "abroad_average_cost"]} />}>
            <SummaryTable report={report} fmt={fmt} />
            {report.summary.tax_due === null && (
              <p className="tax-field__hint">
                Pendente: a conta da dedução depende de uma escolha que a lei não faz. Veja o ponto a confirmar ao lado do título.
              </p>
            )}
          </Section>

          <Section title="Vendas, resgates e amortizações" actions={<Doubts doubts={report.doubts} only={["abroad_cost_quote", "abroad_ptax_previous_day"]} />}>
            <DataTable
              caption={`Vendas no exterior em ${year}`}
              columns={realizationColumns(fmt, money)}
              rows={sortRows(report.realizations, REALIZATIONS_SORT, realizationSort.state)}
              rowKey={keyBySource(report.realizations, (r) => `${r.symbol}-${r.kind}-${r.date}`)}
              sorting={realizationSort}
              empty={`Nenhuma venda nos EUA em ${year}.`}
            />
          </Section>

          <Section title="Dividendos e juros" actions={<Doubts doubts={report.doubts} only={["abroad_foreign_tax_field", "abroad_accrued_interest"]} />}>
            <DataTable
              caption={`Proventos do exterior em ${year}`}
              columns={incomeColumns(fmt)}
              rows={sortRows(report.incomes, INCOMES_SORT, incomeSort.state)}
              rowKey={keyBySource(report.incomes, (l) => `${l.symbol}-${l.income}-${l.pay_date}`)}
              sorting={incomeSort}
              empty={`Nenhum provento dos EUA em ${year}.`}
            />
          </Section>

          {report.notices.length > 0 && (
            <ul className="tax-facts tax-abroad__notices" aria-label="Avisos do exterior">
              {report.notices.map((notice) => (
                <li key={notice}>{ABROAD_NOTICE_TEXT[notice]}</li>
              ))}
            </ul>
          )}

          {report.skipped.length > 0 && (
            <Section title="O que ficou fora no exterior">
              <AbroadSkippedList skipped={report.skipped} money={money} />
            </Section>
          )}
        </>
      ) : (
        <p className="tax-facts">Nenhuma venda, provento ou posição em ativos dos EUA neste ano.</p>
      )}

      <Section title="A regra, com a fonte">
        <ul className="tax-coverage" aria-label="A regra do exterior">
          <li>
            <span>Alíquota de {rateText(report.rules.rate)} sobre a parcela anual dos rendimentos.</span>
            <span className="tax-source">Fonte: {report.rules.rate_source}</span>
          </li>
          {report.rules.items.map((rule) => (
            <li key={rule.text}>
              <span>{rule.text}.</span>
              <span className="tax-source">Fonte: {rule.source}</span>
            </li>
          ))}
          <li>
            <span>
              Cripto em exchange ou custódia no exterior segue a mesma lei, mas o Prumo não sabe onde a cripto está guardada: ela fica na regra do
              Brasil.
            </span>
            <span className="tax-source">Fonte: Lei 14.754/2023, art. 3º; IN RFB 2.180/2024, art. 9º, § 2º; P&amp;R 473 e 653</span>
          </li>
        </ul>
        <p className="tax-field__hint">
          {report.ptax_through
            ? `PTAX do Banco Central (SGS 1 e 10813) guardada até ${isoDay(report.ptax_through, true)}.`
            : "A PTAX do Banco Central ainda não chegou: os negócios em dólar ficam fora até ela chegar."}
          {report.since_year > ABROAD_FIRST_YEAR && ` A conta parte do saldo de 1º de janeiro de ${report.since_year}.`}
        </p>
      </Section>
    </>
  );
}

/**
 * Impostos › Imposto do mês: o exterior não tem DARF por mês. Uma nota curta
 * diz quanto vai até agora no ano e leva à Declaração anual.
 */
export function AbroadNote({ year }: Readonly<{ year: number }>) {
  const money = useMoney();
  const abroad = useTaxAbroad(year);
  const report = abroad.data;
  if (!report || !hasAbroad(report)) return null;
  return (
    <Panel compact title="Exterior: Lei 14.754" infoLabel="Sobre o exterior" info="Ações, REITs, ETFs e títulos nos EUA: apuração anual, na declaração, sem DARF por mês.">
      <p className="tax-facts">{abroadTitle(report, money)}.</p>
      <a className="link-btn" href="#/impostos/declaracao">
        Ver a apuração do exterior
      </a>
    </Panel>
  );
}
