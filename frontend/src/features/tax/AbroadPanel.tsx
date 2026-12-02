import type { ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { AbroadIncome, AbroadRealization, PtaxQuote, TaxAbroad } from "../../api/taxAbroadTypes";
import type { Doubt } from "../../api/taxTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { signedMoney, type Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { abroadFormatters, abroadTitle, hasAbroad, summaryRows, type AbroadFormatters } from "./abroadFields";
import { ABROAD_NOTICE_TEXT, ABROAD_SKIP_TEXT, INCOME_LABEL } from "./abroadText";
import { DoubtTip } from "./DoubtTip";
import { rateText } from "./taxText";
import { ABROAD_FIRST_YEAR, useTaxAbroad } from "./useTax";

const REALIZATION_LABEL: Record<AbroadRealization["kind"], string> = {
  sale: "Venda",
  redemption: "Resgate",
  amortization: "Amortização",
};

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
      cell: (r) => (
        <span className="tax-asset">
          <AssetIcon symbol={r.symbol} assetClass="intl_stocks" size="sm" />
          {r.symbol}
        </span>
      ),
    },
    { key: "date", label: "Data", cell: (r) => `${REALIZATION_LABEL[r.kind]} em ${isoDay(r.date, true)}` },
    { key: "quantity", label: "Quantidade", align: "end", wideOnly: true, cell: (r) => fmt.quantity(r.quantity, false) },
    { key: "foreign", label: "Valor em dólar", align: "end", cell: (r) => (r.currency === "BRL" ? "em reais" : fmt.usd(r.foreign_proceeds)) },
    { key: "ptax", label: "PTAX", cell: (r) => <PtaxCell quote={r.ptax} date={r.date} side="sell" /> },
    { key: "proceeds", label: "Valor em reais", align: "end", cell: (r) => fmt.brl(r.proceeds) },
    { key: "cost", label: "Custo em reais", align: "end", cell: (r) => fmt.brl(r.cost) },
    { key: "result", label: "Ganho ou perda", align: "end", cell: (r) => signedMoney(money, r.result) },
  ];
}

function incomeColumns(fmt: AbroadFormatters): DataColumn<AbroadIncome>[] {
  return [
    {
      key: "asset",
      label: "Ativo",
      rowHeader: true,
      cell: (l) => (
        <span className="tax-asset">
          <AssetIcon symbol={l.symbol} assetClass={l.income === "reit_distribution" ? "us_reits" : "intl_stocks"} size="sm" />
          {l.symbol}
        </span>
      ),
    },
    { key: "date", label: "Pagamento", cell: (l) => `${INCOME_LABEL[l.income]} em ${isoDay(l.pay_date, true)}` },
    { key: "gross", label: "Bruto", align: "end", cell: (l) => fmt.brl(l.gross) },
    { key: "foreign", label: "Retido nos EUA", align: "end", cell: (l) => fmt.brl(l.foreign_tax) },
    { key: "limit", label: "Deduz até (15%)", align: "end", cell: (l) => fmt.brl(Math.min(l.foreign_tax, l.credit_limit)) },
    { key: "ptax", label: "PTAX do dia", cell: (l) => <PtaxCell quote={l.ptax} date={l.pay_date} side="both" /> },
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

function AbroadBody({ report, fmt, money }: Readonly<{ report: TaxAbroad; fmt: AbroadFormatters; money: Money }>) {
  const { year } = report;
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
              rows={report.realizations}
              rowKey={(r) => `${r.symbol}-${r.date}-${r.quantity}`}
              empty={`Nenhuma venda nos EUA em ${year}.`}
            />
          </Section>

          <Section title="Dividendos e juros" actions={<Doubts doubts={report.doubts} only={["abroad_foreign_tax_field", "abroad_accrued_interest"]} />}>
            <DataTable
              caption={`Proventos do exterior em ${year}`}
              columns={incomeColumns(fmt)}
              rows={report.incomes}
              rowKey={(l) => `${l.symbol}-${l.pay_date}-${l.gross}`}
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
              <ul className="tax-facts" aria-label="Não calculado no exterior">
                {report.skipped.map((s) => (
                  <li key={`${s.subject}-${s.reason}-${s.date ?? ""}`}>
                    <strong>{s.subject}</strong>
                    {s.date && <> ({isoDay(s.date, true)})</>}: {ABROAD_SKIP_TEXT[s.reason]}
                    {s.amount !== null && <> Valor: {money.brl(s.amount)}.</>}
                  </li>
                ))}
              </ul>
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
