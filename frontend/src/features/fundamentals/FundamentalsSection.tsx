import { useId } from "react";
import type { AnalysisRuleId } from "../../api/analysisTypes";
import { useSymbolFundamentals } from "../../api/market";
import type {
  CompanyFundamentals,
  Figure,
  FundFundamentals,
  PeriodFigures,
  Rates,
  YearCount,
} from "../../api/fundamentalsTypes";
import type { AssetClass } from "../../api/types";
import { IconAlert } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { formatDay, formatMultiple, formatPercent } from "../../lib/format";
import { moneyIn, type CurrencyMoney } from "../../lib/currency";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useAnalysisConfig } from "../analysis/useAnalysis";
import { FundMarketGrid, PriceToBook } from "./FundIndicators";
import { Missing } from "./Missing";
import { UsFfoBlock, UsMarketBlock, UsStaleNotice } from "./UsFundamentals";
import { usSourceLine } from "./usStory";
import { NOT_APPLICABLE_TEXT, QUALITY_CUTS, UNSUPPORTED_TEXT, cutNote, growthSign, notApplicableReason, type QualityCut } from "./fundamentalsText";
import "./fundamentals.css";
import { isoDay } from "../../lib/dates";

const percent = (figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : formatPercent(figure.value * 100);

const times = (figure: Figure, name: string) =>
  figure.value === null ? (
    <Missing gap={figure.gap} name={name} />
  ) : (
    formatMultiple(figure.value, 1)
  );

const reais = (cash: CurrencyMoney, figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : cash.compact(figure.value);

/** Lucro e patrimônio por ação: na moeda do balanço, com centavos. */
const perShare = (cash: CurrencyMoney, figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : cash.perShare(figure.value);

const growth = (figure: Figure, name: string) => {
  if (figure.value === null) return <Missing gap={figure.gap} name={name} />;
  return `${growthSign(figure.value)}${formatPercent(Math.abs(figure.value) * 100)} a.a.`;
};

/** As regras de Qualidade ligadas pela pessoa: só elas dão referência ao número. */
type Rules = ReadonlySet<AnalysisRuleId>;

/** O número contra o corte da regra ligada, numa linha pequena e neutra sob ele. */
function RuleNote({ cut, figure, rules }: Readonly<{ cut: QualityCut; figure: Figure; rules: Rules }>) {
  const note = cutNote(cut, figure.value, rules);
  return note ? <span className="fundamentals__rule">{note}</span> : null;
}

const count = (c: YearCount, name: string) => (c.known === 0 ? <Missing gap={c.gap} name={name} /> : `${c.positive} de ${c.known}`);

function periodLabel(period: PeriodFigures): string {
  const twelveMonths = period.sources.some((s) => s.kind === "quarterly");
  return twelveMonths
    ? `Últimos 12 meses, até ${isoDay(period.period_end, true)}`
    : `Exercício encerrado em ${isoDay(period.period_end, true)}`;
}

function sourceLine(company: CompanyFundamentals): string {
  const filing = company.latest_filing;
  const checked = company.synced_at ? ` · conferido em ${formatDay(company.synced_at)}` : "";
  if (!filing) return `Fonte: CVM${checked}`;
  const doc = filing.kind === "annual" ? "DFP" : "ITR";
  return `Fonte: CVM, ${doc} de ${isoDay(filing.reference_date, true)}${checked}`;
}

/** De onde vêm os números do fundo: o informe mensal, a vacância e quando foi conferido. */
function fundSourceLine(fund: FundFundamentals): string {
  const vacancyDate = fund.vacancy_reference_date ? `; vacância do trimestre encerrado em ${isoDay(fund.vacancy_reference_date, true)}` : "";
  const checked = fund.synced_at ? ` · conferido em ${formatDay(fund.synced_at)}` : "";
  return `Fonte: CVM, informe mensal de ${isoDay(fund.reference_date, true).slice(3)}${vacancyDate}${checked}.`;
}

/**
 * Por que a vacância não é a do informe mais novo: quase todos os imóveis dele
 * declaram exatamente 100% vagos (o campo preenchido com "sim"), e o Prumo não
 * usa esse trimestre; a vacância mostrada é a do último que tem número.
 */
function skippedNote(fund: FundFundamentals): string {
  const left = `informe de ${isoDay(fund.vacancy_skipped ?? "", true)} fora: quase todos os imóveis declaram 100% vagos`;
  return fund.vacancy.value === null || !fund.vacancy_reference_date ? left : `${left} (trimestre de ${isoDay(fund.vacancy_reference_date, true)})`;
}

function CompanyBody({ company, money, rules }: Readonly<{ company: CompanyFundamentals; money: CurrencyMoney; rules: Rules }>) {
  const period = company.trailing;
  const reason = notApplicableReason(company.template, company.holding);
  const situation = company.issuer_status && company.issuer_status !== "FASE OPERACIONAL" ? company.issuer_status : null;
  return (
    <>
      {company.judicial_recovery ? (
        <p className="inline-notice">
          <IconAlert width={16} height={16} style={{ verticalAlign: "-3px" }} /> Em recuperação judicial, segundo o cadastro da CVM.
        </p>
      ) : (
        situation && (
          <p className="inline-notice">
            <IconAlert width={16} height={16} style={{ verticalAlign: "-3px" }} /> Situação na CVM: {situation.toLowerCase()}.
          </p>
        )
      )}
      {period && (
        <>
          <span className="field__hint">{periodLabel(period)}</span>
          <dl className="fundamentals__grid">
            <div>
              <dt>Receita líquida</dt>
              <dd>{reais(money, period.revenue, "a receita líquida")}</dd>
            </div>
            <div>
              <dt>Lucro líquido</dt>
              <dd>{reais(money, period.net_income, "o lucro líquido")}</dd>
            </div>
            <div>
              <dt>
                <Term id="roe">ROE</Term>
              </dt>
              <dd>
                {percent(period.roe, "o ROE")}
                <RuleNote cut={QUALITY_CUTS.roe} figure={period.roe} rules={rules} />
              </dd>
            </div>
            <div>
              <dt>
                <Term id="margem">Margem líquida</Term>
              </dt>
              <dd>{percent(period.net_margin, "a margem líquida")}</dd>
            </div>
            <div>
              <dt>
                <Term id="divida-liquida">Dívida líquida/EBITDA</Term>
              </dt>
              <dd>
                {times(period.net_debt_to_ebitda, "a dívida líquida sobre o EBITDA")}
                <RuleNote cut={QUALITY_CUTS.leverage} figure={period.net_debt_to_ebitda} rules={rules} />
              </dd>
            </div>
            <div>
              {/* Patrimônio líquido por extenso: "PL" ao lado de "P/L" se confunde. */}
              <dt>Dívida líquida/patrimônio</dt>
              <dd>{times(period.net_debt_to_equity, "a dívida líquida sobre o patrimônio")}</dd>
            </div>
            <div>
              <dt>
                <Term id="lpa">LPA</Term>
              </dt>
              <dd>{perShare(money, company.earnings_per_share, "o LPA")}</dd>
            </div>
            <div>
              <dt>
                <Term id="vpa">VPA</Term>
              </dt>
              <dd>{perShare(money, company.book_value_per_share, "o VPA")}</dd>
            </div>
          </dl>
        </>
      )}
      <dl className="fundamentals__grid fundamentals__grid--history">
        <div>
          <dt>Anos com lucro</dt>
          <dd>{count(company.profitable_years, "anos com lucro")}</dd>
        </div>
        <div>
          <dt>Anos com caixa operacional positivo</dt>
          <dd>{count(company.positive_operating_cash_years, "anos com caixa operacional positivo")}</dd>
        </div>
        <div>
          <dt>
            Receita, <Term id="cagr">CAGR</Term> 5 anos
          </dt>
          <dd>{growth(company.revenue_cagr, "o crescimento da receita")}</dd>
        </div>
        <div>
          <dt>Lucro, CAGR 5 anos</dt>
          <dd>{growth(company.earnings_cagr, "o crescimento do lucro")}</dd>
        </div>
      </dl>
      {reason && <p className="field__hint">{NOT_APPLICABLE_TEXT[reason]}</p>}
    </>
  );
}

function FundBody({
  fund,
  symbol,
  price,
  money,
  rates,
  rules,
}: Readonly<{ fund: FundFundamentals; symbol: string; price: number | null; money: Money; rates: Rates; rules: Rules }>) {
  // O P/VP acompanha o preço de agora (o ao vivo); o do servidor é o da última leitura.
  const nav = fund.nav_per_share.value;
  const priceToBook: Figure =
    price === null || nav === null || nav <= 0
      ? fund.price_to_book
      : { value: price / nav, gap: null };
  return (
    <>
      <dl className="fundamentals__grid">
        <div>
          <dt>
            <Term id="vpa">Valor patrimonial por cota</Term>
          </dt>
          <dd>{nav === null ? <Missing gap={fund.nav_per_share.gap} name="o valor patrimonial por cota" /> : money.brl(nav)}</dd>
        </div>
        <div>
          <dt>
            <Term id="pvp">P/VP</Term>
          </dt>
          <dd>
            <PriceToBook figure={priceToBook} />
            <RuleNote cut={QUALITY_CUTS.priceToBook} figure={priceToBook} rules={rules} />
          </dd>
        </div>
        <div>
          <dt>
            <Term id="vacancia">Vacância física</Term>
          </dt>
          <dd>
            {percent(fund.vacancy, "a vacância física")}
            <RuleNote cut={QUALITY_CUTS.vacancy} figure={fund.vacancy} rules={rules} />
            {fund.vacancy_skipped && <span className="fundamentals__rule">{skippedNote(fund)}</span>}
          </dd>
        </div>
        <div>
          <dt>
            <Term id="patrimonio-liquido">Patrimônio líquido</Term>
          </dt>
          <dd>{reais(moneyIn(money, "BRL"), fund.net_assets, "o patrimônio líquido")}</dd>
        </div>
      </dl>
      {fund.market && (
        <>
          <span className="field__hint">Caixa do informe; mercado e proventos dos últimos pregões</span>
          <FundMarketGrid
            cashShare={fund.cash_share}
            market={fund.market}
            rates={rates}
            money={money}
            label={symbol}
          />
        </>
      )}
    </>
  );
}

type FundamentalsSectionProps = {
  /** O ticker (`ITSA4`, `KNRI11`, `AAPL`); sem ele, nada a mostrar. */
  symbol: string | null;
  /** Ações e FIIs da B3 (CVM) e ações e REITs dos EUA (SEC) têm fundamentos. */
  assetClass: AssetClass;
  /** O preço de agora, para o P/VP do FII acompanhar o ao vivo; `null` sem cotação. */
  price: number | null;
};

/**
 * A parte "Fundamentos" da folha do ativo: os números da CVM da companhia ou
 * do FII, com a fonte e a data. Quando a pessoa tem a regra de Qualidade
 * ligada na Análise (ROE, dívida sobre EBITDA, P/VP, vacância), o número leva
 * o corte dela escrito embaixo, em texto neutro. Só em Ações Nacionais e FIIs;
 * R$ passa pelo olho de ocultar valores. Recebe o símbolo, não o ativo da
 * carteira: a página de qualquer ativo do mercado monta a mesma seção.
 */
export function FundamentalsSection({ symbol, assetClass, price }: Readonly<FundamentalsSectionProps>) {
  const headingId = useId();
  // Ações Internacionais e REITs dos EUA: os balanços da SEC (docs/fundamentos.md, seção EUA).
  const abroad = assetClass === "intl_stocks" || assetClass === "us_reits";
  const covered = assetClass === "br_stocks" || assetClass === "br_reits" || abroad;
  const query = useSymbolFundamentals(symbol, assetClass, covered);
  const money = useMoney();
  const config = useAnalysisConfig();
  if (!covered || !symbol) return null;
  const rules: Rules = new Set(config.data?.rules.filter((r) => r.enabled).map((r) => r.rule) ?? []);
  const entry = query.data?.asset;
  const us = entry?.us ?? null;
  const pendingText = abroad ? "Buscando os balanços na SEC (até um minuto depois de abrir). Volte em alguns instantes." : UNSUPPORTED_TEXT.pending;

  let body;
  let source: string | null = null;
  if (query.isPending) {
    body = <Skeleton height={56} />;
  } else if (query.isError) {
    body = <p className="field__hint">Não consegui carregar os fundamentos agora.</p>;
  } else if (!entry) {
    body = <p className="field__hint">{pendingText}</p>;
  } else if (entry.kind === "company" && us) {
    const cash = moneyIn(money, us.currency);
    body = (
      <>
        <UsStaleNotice us={us} />
        <UsFfoBlock us={us} cash={cash} />
        <CompanyBody company={entry.company} money={cash} rules={rules} />
        <UsMarketBlock us={us} cash={cash} money={money} />
      </>
    );
    source = `${usSourceLine(us)} EBITDA aproximado: EBIT + depreciação e amortização.`;
  } else if (entry.kind === "company") {
    body = <CompanyBody company={entry.company} money={moneyIn(money, "BRL")} rules={rules} />;
    source = `${sourceLine(entry.company)}. EBITDA aproximado: EBIT + depreciação e amortização.`;
  } else if (entry.kind === "fund") {
    body = (
      <FundBody
        fund={entry.fund}
        symbol={symbol}
        price={price}
        money={money}
        rates={query.data?.rates ?? { cdi_12m: null, real_rate: null }}
        rules={rules}
      />
    );
    source = fundSourceLine(entry.fund);
  } else if (entry.reason === "pending") {
    body = <p className="field__hint">{pendingText}</p>;
  } else {
    body = <p className="field__hint">{UNSUPPORTED_TEXT[entry.reason]}</p>;
  }

  return (
    <section className="fundamentals" aria-labelledby={headingId}>
      <div className="fundamentals__head">
        <h3 id={headingId} className="section-title">
          Fundamentos
        </h3>
        {source && (
          <InfoTip label="De onde vêm os fundamentos" align="start">
            {source}
          </InfoTip>
        )}
      </div>
      {body}
    </section>
  );
}
