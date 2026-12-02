import { useFundamentalsHistory, type HistoryClass } from "../../api/fundamentalsHistory";
import type { CompanyHistory, FundHistory } from "../../api/fundamentalsHistoryTypes";
import type { Figure } from "../../api/fundamentalsTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { ViewSwap } from "../../components/Reveal";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { TermText } from "../../components/TermText";
import { termPieces, type TermPiece } from "../../lib/termPieces";
import type { Money } from "../../lib/money";
import { moneyIn } from "../../lib/currency";
import { useMoney } from "../../lib/privacy";
import { useWidth } from "../../lib/useElementSize";
import { useViewChoice } from "../../lib/viewChoice";
import { GAP_TEXT, UNSUPPORTED_TEXT } from "./fundamentalsText";
import {
  COMPANY_INDICATORS,
  companyIndicators,
  FUND_INDICATORS,
  companyFigure,
  companyValues,
  fundFigure,
  fundValues,
  indicatorTitle,
  type CompanyIndicatorId,
  type FundIndicatorId,
  type Indicator,
  type IndicatorUnit,
  type YearValue,
} from "./historyStory";
import { HoldingDiscountSection } from "./HoldingDiscountSection";
import { valueText, yearBlocks, yearSpan } from "./historyText";
import { Missing } from "./Missing";
import { YearBars, type YearBar } from "./YearBars";
import "./fundamentalsHistory.css";

const VIEWS = ["table", "chart"] as const;
type View = (typeof VIEWS)[number];
const VIEW_OPTIONS = [
  { id: "table", label: "Tabela" },
  { id: "chart", label: "Gráfico" },
] as const;

function cell(money: Money, unit: IndicatorUnit, figure: Figure | null) {
  if (figure === null) return <Missing gap="no_filing" />;
  if (figure.value === null) return <Missing gap={figure.gap} />;
  return valueText(money, unit, figure.value);
}

type Row<Id extends string> = Indicator<Id>;


type YearColumn = { year: number; figure: (id: string) => Figure | null };

/**
 * As colunas de um bloco: o nome do indicador (com o termo do glossário, só no
 * primeiro bloco) e um ano por coluna, o mais novo primeiro.
 */
function yearColumns<Id extends string>(
  years: YearColumn[],
  money: Money,
  names: ReadonlyMap<string, readonly TermPiece[]> | null,
  yearWidth: number,
): DataColumn<Row<Id>>[] {
  return [
    {
      key: "indicator",
      label: "Indicador",
      rowHeader: true,
      width: `${NAME_WIDTH}px`,
      cell: (row) => {
        const pieces = names?.get(row.id);
        return (
          <span className="fy-table__name">
            <span className="fy-table__group">{row.group}</span>
            <span>{pieces ? <TermText pieces={pieces} /> : row.label}</span>
          </span>
        );
      },
    },
    ...years.map<DataColumn<Row<Id>>>((y) => ({
      key: String(y.year),
      label: String(y.year),
      align: "end",
      width: `${yearWidth}px`,
      cell: (row) => cell(money, row.unit, y.figure(row.id)),
    })),
  ];
}

/** Quanto ocupa a coluna do nome e cada ano, para saber quantos anos cabem por bloco. */
const NAME_WIDTH = 200;
const YEAR_WIDTH = 92;

/**
 * A tabela inteira, em blocos de anos empilhados: os indicadores nas linhas e
 * os anos nas colunas, o mais novo primeiro. Os anos que não cabem na largura
 * descem para um segundo bloco, com os mesmos indicadores, em vez de a tabela
 * rolar de lado (todos os anos continuam à vista). No máximo dois blocos: no
 * painel estreito (celular, folha), cada bloco rola por dentro, com o nome
 * preso à esquerda, muito menos que a tabela inteira rolaria.
 */
function YearTable<Id extends string>({
  symbol,
  indicators,
  years,
  money,
}: Readonly<{ symbol: string; indicators: readonly Row<Id>[]; years: YearColumn[]; money: Money }>) {
  const { ref, width } = useWidth(1240);
  const newestFirst = [...years].reverse();
  const fit = Math.floor((width - NAME_WIDTH) / YEAR_WIDTH);
  const blocks = yearBlocks(newestFirst, fit);
  // Toda coluna de ano com a mesma largura nos dois blocos (a do bloco mais
  // cheio, o primeiro): os anos do segundo bloco ficam embaixo dos do primeiro.
  const yearWidth = Math.max(YEAR_WIDTH, Math.floor((width - NAME_WIDTH) / Math.max(1, blocks[0]?.length ?? 1)));
  // Os termos (P/L, ROE, margem) marcados uma vez, no primeiro bloco.
  const used = new Set<string>();
  const names = new Map(indicators.map((row) => [row.id, termPieces(row.label, used)]));
  return (
    <div ref={ref} className="fy-blocks">
      {blocks.map((block, index) => {
        const first = block[0]?.year;
        const last = block.at(-1)?.year;
        const span = first === last ? `${first}` : `${first} a ${last}`;
        return (
          <DataTable
            key={span}
            caption={blocks.length > 1 ? `Indicadores de ${symbol} por ano, de ${span}` : `Indicadores de ${symbol} por ano`}
            columns={yearColumns<Id>(block, money, index === 0 ? names : null, yearWidth)}
            rows={indicators}
            rowKey={(row) => row.id}
            stack={false}
            className="fy-table"
          />
        );
      })}
    </div>
  );
}

function barsOf<Id extends string>(money: Money, indicator: Indicator<Id>, values: YearValue[], figures: (Figure | null)[]): YearBar[] {
  return values.map((v, i) => {
    const figure = figures[i] ?? null;
    if (v.value === null) {
      const gap = figure === null ? "no_filing" : figure.gap;
      const reason = gap ? GAP_TEXT[gap] : "sem número";
      return { year: v.year, value: null, text: "—", title: `${v.year}: ${reason}` };
    }
    const text = valueText(money, indicator.unit, v.value);
    return { year: v.year, value: v.value, text, title: `${v.year}: ${text}` };
  });
}

/** O seletor do indicador do gráfico (a escolha é lembrada). */
function IndicatorPicker<Id extends string>({
  indicators,
  value,
  onChange,
}: Readonly<{ indicators: readonly Indicator<Id>[]; value: Id; onChange: (id: Id) => void }>) {
  return (
    <label className="fy-picker">
      <span>Indicador</span>
      <select value={value} onChange={(e) => onChange(e.target.value as Id)}>
        {indicators.map((i) => (
          <option key={i.id} value={i.id}>
            {i.label}
          </option>
        ))}
      </select>
    </label>
  );
}

type HistoryBodyProps<Id extends string> = {
  symbol: string;
  indicators: readonly Indicator<Id>[];
  /** O indicador do título da tabela (a pergunta principal). */
  headline: Id;
  columns: YearColumn[];
  values: (id: Id) => YearValue[];
  figures: (id: Id) => (Figure | null)[];
  subtitle: string;
  info: string;
  money: Money;
  storageKey: string;
};

function HistoryBody<Id extends string>(props: Readonly<HistoryBodyProps<Id>>) {
  const { indicators, headline, values, figures, money, symbol } = props;
  const [view, setView] = useViewChoice<View>(`${props.storageKey}.visao`, VIEWS, "table");
  const ids = indicators.map((i) => i.id);
  const [chosen, setChosen] = useViewChoice<Id>(`${props.storageKey}.indicador`, ids, headline);
  const wanted = view === "chart" ? chosen : headline;
  const shown = indicators.find((i) => i.id === wanted) ?? indicators.find((i) => i.id === headline);
  if (!shown) return null;
  const title = indicatorTitle(shown, values(shown.id));
  const bars = barsOf(money, shown, values(shown.id), figures(shown.id));
  const barsText = bars.map((b) => `${b.year}: ${b.text}`).join("; ");
  return (
    <Panel
      className="fy"
      titleAs="h3"
      title={title}
      subtitle={props.subtitle}
      info={props.info}
      infoLabel="De onde vem o histórico"
      actions={<Segmented label={`Visão do histórico de ${symbol}`} options={VIEW_OPTIONS} value={view} onChange={setView} />}
    >
      {view === "table" ? (
        <YearTable
          symbol={symbol}
          indicators={indicators}
          years={props.columns}
          money={money}
        />
      ) : (
        <>
          <IndicatorPicker indicators={indicators} value={chosen} onChange={setChosen} />
          {/* Trocar o indicador redesenha as barras (crescem de novo), em vez do corte seco. */}
          <ViewSwap view={shown.id}>
            <YearBars bars={bars} indicator={shown.label} label={`${title}. ${barsText}.`} />
          </ViewSwap>
        </>
      )}
    </Panel>
  );
}

/** O histórico de uma empresa dos EUA: os mesmos indicadores, a SEC como fonte e os valores na moeda do balanço. */
function UsCompanyBody({ symbol, company, money }: Readonly<{ symbol: string; company: CompanyHistory; money: Money }>) {
  const years = company.years;
  const span = yearSpan(years.map((y) => y.year));
  const currency = company.currency ?? "USD";
  const cash = moneyIn(money, currency);
  const inCurrency: Money = { ...money, compact: cash.compact, brl: cash.perShare, axis: cash.compact };
  const indicators = companyIndicators(true, company.reit === true);
  const info = [
    "Fonte: SEC (EDGAR), o dado XBRL do 10-K (ou 20-F) de cada exercício; vale o número entregue por último para o mesmo período (a reapresentação vence).",
    "Margens, ROE, ROIC e payout pelas mesmas fórmulas da B3; payout = dividendos pagos ÷ lucro. Fluxo de caixa livre = caixa operacional − compra de imobilizado; recompra líquida = recompra − emissão de ações.",
    company.reit ? "FFO pela definição da Nareit: lucro dos acionistas ordinários + depreciação e amortização + impairment de imóveis − ganho na venda de imóveis; P/FFO = valor de mercado do fim do ano ÷ FFO." : "",
    "Valor de mercado no fim de cada exercício = fechamento real do último pregão × as ações da capa do 10-K daquele ano, desfeitos os desdobramentos entre o fim do exercício e a capa.",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <HistoryBody
      symbol={symbol}
      indicators={indicators}
      headline={company.reit ? "ffo" : "net_income"}
      columns={years.map((y) => ({ year: y.year, figure: (id) => companyFigure(y, id as CompanyIndicatorId) }))}
      values={(id) => companyValues(years, id)}
      figures={(id) => years.map((y) => companyFigure(y, id))}
      subtitle={`Exercícios de ${span}; razões em %, múltiplos em vezes, valores em ${currency === "USD" ? "dólares" : currency}`}
      info={info}
      money={inCurrency}
      storageKey={company.reit ? "ativo.historico.reit" : "ativo.historico.empresa-eua"}
    />
  );
}

function CompanyBody({ symbol, company, money }: Readonly<{ symbol: string; company: CompanyHistory; money: Money }>) {
  if (company.cvm_code === null) return <UsCompanyBody symbol={symbol} company={company} money={money} />;
  const years = company.years;
  const span = yearSpan(years.map((y) => y.year));
  const info = [
    "Fonte: CVM, DFP de cada exercício (a coluna do próprio ano; sem ela, a de comparação do ano seguinte).",
    "Margens sobre a receita líquida; ROE pelo patrimônio dos controladores no fim do ano; ROIC = EBIT × (1 − taxa efetiva de IR da própria DRE) ÷ (patrimônio + dívida líquida); payout = juros sobre capital próprio + dividendos da DVA ÷ lucro.",
    "Indicadores de mercado no último pregão até o fim do exercício: valor de mercado = fechamento do dia × ações daquele dia (as de hoje, da B3, desfeitos os desdobramentos, grupamentos e bonificações depois da data; emissões e recompras não entram). Dividend yield = proventos por ação com data ex no exercício ÷ o mesmo fechamento.",
  ].join(" ");
  return (
    <HistoryBody
      symbol={symbol}
      indicators={COMPANY_INDICATORS}
      headline="net_income"
      columns={years.map((y) => ({ year: y.year, figure: (id) => companyFigure(y, id as CompanyIndicatorId) }))}
      values={(id) => companyValues(years, id)}
      figures={(id) => years.map((y) => companyFigure(y, id))}
      subtitle={`Exercícios de ${span}; razões em %, múltiplos em vezes, valores em reais`}
      info={info}
      money={money}
      storageKey="ativo.historico.empresa"
    />
  );
}

function FundBody({ symbol, fund, money }: Readonly<{ symbol: string; fund: FundHistory; money: Money }>) {
  const years = fund.years;
  const span = yearSpan(years.map((y) => y.year));
  const info =
    "Fonte: CVM, informe mensal (patrimônio e cotas do último mês de cada ano) e trimestral (vacância física do último trimestre); proventos e fechamentos do Yahoo. Rendimento por cota = proventos com data ex no ano; DY = esse rendimento ÷ o fechamento do último pregão do ano; P/VP = esse fechamento ÷ o valor patrimonial por cota.";
  return (
    <HistoryBody
      symbol={symbol}
      indicators={FUND_INDICATORS}
      headline="dividends_per_share"
      columns={years.map((y) => ({ year: y.year, figure: (id) => fundFigure(y, id as FundIndicatorId) }))}
      values={(id) => fundValues(years, id)}
      figures={(id) => years.map((y) => fundFigure(y, id))}
      subtitle={`Anos fechados de ${span}; rendimento em reais por cota, DY e vacância em %`}
      info={info}
      money={money}
      storageKey="ativo.historico.fii"
    />
  );
}

type SectionProps = { symbol: string; assetClass: HistoryClass };

/**
 * O histórico ano a ano de um ativo (ação ou FII da B3): a tabela inteira com
 * os anos nas colunas e, no seletor, o gráfico de um indicador. Recebe o
 * símbolo, não um ativo da carteira: a página de qualquer ativo monta a mesma
 * seção.
 */
export function FundamentalsHistorySection({ symbol, assetClass }: Readonly<SectionProps>) {
  const query = useFundamentalsHistory(symbol, assetClass);
  const money = useMoney();
  if (query.isPending) return <Skeleton height={120} />;
  if (query.isError) return <p className="field__hint">Não consegui carregar o histórico agora.</p>;
  const data = query.data;
  if (data.kind === "company" && data.company.years.length > 0) {
    return <CompanyBody symbol={symbol} company={data.company} money={money} />;
  }
  if (data.kind === "fund" && data.fund.years.length > 0) {
    return <FundBody symbol={symbol} fund={data.fund} money={money} />;
  }
  const reason = data.kind === "unsupported" ? UNSUPPORTED_TEXT[data.reason] : "A CVM ainda não tem um ano fechado deste ativo.";
  return (
    <section className="fy fy--empty" aria-label="Histórico ano a ano">
      <h3 className="section-title">Histórico ano a ano</h3>
      <p className="field__hint">{reason}</p>
    </section>
  );
}

/**
 * Na folha do ativo: o histórico ano a ano e, nas ações da B3, o desconto de
 * holding (que não aparece em quem não é holding). Ação e FII da B3, ação e
 * REIT dos EUA (a SEC).
 */
export function FundamentalsYearly({ symbol, assetClass }: Readonly<{ symbol: string | null; assetClass: string }>) {
  const covered: readonly string[] = ["br_stocks", "br_reits", "intl_stocks", "us_reits"];
  if (!symbol || !covered.includes(assetClass)) return null;
  return (
    <div className="fy-sections">
      <FundamentalsHistorySection symbol={symbol} assetClass={assetClass as HistoryClass} />
      {assetClass === "br_stocks" && <HoldingDiscountSection symbol={symbol} />}
    </div>
  );
}
