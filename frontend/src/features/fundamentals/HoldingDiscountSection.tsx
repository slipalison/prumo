import { useRef } from "react";
import { useHoldingDiscount } from "../../api/fundamentalsHistory";
import type { CountedStake, HoldingDiscount } from "../../api/fundamentalsHistoryTypes";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { isoDay } from "../../lib/dates";
import { staggerIndex } from "../../lib/motion";
import { formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, useStableOrder } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { DISCOUNT_GAP_TEXT, STAKE_ISSUE_TEXT, holdingTitle } from "./historyStory";
import { HOLDING_OUTSIDE_SORT, HOLDING_SORT } from "./holdingSort";

const VIEWS = ["bars", "table"] as const;
type View = (typeof VIEWS)[number];
const VIEW_OPTIONS = [
  { id: "bars", label: "Comparação" },
  { id: "table", label: "Composição" },
] as const;

/**
 * A cor de cada participação: categorias sem cor fixa no produto (docs/design.md,
 * "Cor"). Sem a `--cat-2`, que fica perto do dourado da barra da holding.
 */
const CATEGORY = ["--cat-1", "--cat-3", "--cat-4", "--cat-5", "--cat-6", "--cat-7"];
const categoryOf = (index: number) => `var(${CATEGORY[index % CATEGORY.length]})`;

const percent = (value: number) => formatPercent(value);

/** As ações de uma participação: "4,1 bi ON + 0,2 mi PN", pelo olho de ocultar valores. */
function sharesText(money: Money, stake: CountedStake): string {
  const parts: string[] = [];
  if (stake.common > 0) parts.push(`${money.quantity(stake.common, false)} ON`);
  if (stake.preferred > 0) parts.push(`${money.quantity(stake.preferred, false)} PN`);
  return parts.join(" + ");
}

function priceText(money: Money, stake: CountedStake): string {
  const parts: string[] = [];
  if (stake.common_ticker && stake.common_price !== null) parts.push(`${stake.common_ticker} ${money.brl(stake.common_price)}`);
  if (stake.preferred_ticker && stake.preferred_price !== null) parts.push(`${stake.preferred_ticker} ${money.brl(stake.preferred_price)}`);
  return parts.join(" · ");
}

/**
 * A comparação: a barra das participações listadas (cada uma com a cor e o
 * nome dela) e a barra da holding, na mesma escala. A diferença entre as duas
 * é o desconto; o número dele está no título.
 */
function ComparisonBars({ holding, money, title }: Readonly<{ holding: HoldingDiscount; money: Money; title: string }>) {
  const stakes = holding.stakes_value ?? 0;
  const value = holding.holding_value ?? 0;
  const scale = Math.max(stakes, value) || 1;
  const summary = [
    `${title}.`,
    `Participações listadas: ${money.compact(stakes)}`,
    holding.holding_value === null ? "valor da holding: sem número" : `valor da holding: ${money.compact(value)}`,
    ...holding.counted.map((s) => `${s.name}: ${money.compact(s.value)} (${percent(s.weight * 100)})`),
  ].join("; ");
  return (
    <div className="holding-bars">
      <div // NOSONAR: barras desenhadas com elementos; o role="img" com aria-label é o que as nomeia
        className="holding-bars__plot"
        role="img"
        aria-label={summary}
      >
        <div className="holding-bars__row">
          <span className="holding-bars__label">Participações listadas</span>
          <span className="holding-bars__track">
            {/* As duas barras crescem do zero, uma depois da outra, na mesma escala (styles/chart.css). */}
            <span className="holding-bars__stack chart-grow-x" style={{ width: `${(stakes / scale) * 100}%`, ...staggerIndex(0) }}>
              {holding.counted.map((s, i) => (
                <span
                  key={s.investee_cnpj}
                  className="holding-bars__part"
                  style={{ width: `${s.weight * 100}%`, background: categoryOf(i) }}
                  title={`${s.name}: ${money.compact(s.value)}`}
                />
              ))}
            </span>
          </span>
          <span className="holding-bars__value">{money.compact(stakes)}</span>
        </div>
        <div className="holding-bars__row">
          <span className="holding-bars__label">Valor de mercado da holding</span>
          <span className="holding-bars__track">
            <span className="holding-bars__holding chart-grow-x" style={{ width: `${(value / scale) * 100}%`, ...staggerIndex(1) }} />
          </span>
          <span className="holding-bars__value">{holding.holding_value === null ? "—" : money.compact(value)}</span>
        </div>
      </div>
      <ul className="holding-bars__legend" aria-hidden="true">
        {holding.counted.map((s, i) => (
          <li key={s.investee_cnpj}>
            <span className="holding-bars__swatch" style={{ background: categoryOf(i) }} />
            <span className="holding-bars__name">{s.name}</span>
            <span className="holding-bars__num">
              {money.compact(s.value)} · {percent(s.weight * 100)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function CompositionTable({ holding, money }: Readonly<{ holding: HoldingDiscount; money: Money }>) {
  const columns: DataColumn<CountedStake>[] = [
    { key: "name", label: "Participação", rowHeader: true, sortBy: "name", cell: (s) => s.name },
    {
      key: "percent",
      label: "Participação contada",
      align: "end",
      sortBy: "counted",
      cell: (s) =>
        s.declared_percent === null
          ? percent(s.counted_percent)
          : `${percent(s.counted_percent)} (declarado ${percent(s.declared_percent)})`,
    },
    { key: "shares", label: "Ações", align: "end", cell: (s) => sharesText(money, s) },
    { key: "price", label: "Cotação", align: "end", cell: (s) => priceText(money, s) },
    { key: "value", label: "Valor", align: "end", sortBy: "value", cell: (s) => money.compact(s.value) },
    { key: "weight", label: "Peso", align: "end", sortBy: "weight", cell: (s) => percent(s.weight * 100) },
  ];
  const sort = useSort(HOLDING_SORT, { count: holding.counted.length });
  const rows = useStableOrder(holding.counted, (s) => s.investee_cnpj, HOLDING_SORT, sort.state);
  return (
    <DataTable
      caption="Composição das participações listadas"
      columns={columns}
      rows={rows}
      rowKey={(s) => s.investee_cnpj}
      sorting={sort}
      empty="Nenhuma participação listada entrou na conta."
    />
  );
}

function Outside({ holding }: Readonly<{ holding: HoldingDiscount }>) {
  const sort = useSort(HOLDING_OUTSIDE_SORT, { count: holding.outside.length });
  const rows = useStableOrder(holding.outside, (o) => o.investee_cnpj, HOLDING_OUTSIDE_SORT, sort.state);
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? HOLDING_OUTSIDE_SORT.id : "", `${orderKey(sort.state)}#${rows.map((o) => o.investee_cnpj).join(",")}`);
  if (rows.length === 0) return null;
  return (
    <div className="holding-outside">
      <div className="holding-outside__head">
        <h4 className="holding-outside__title">Fora da conta</h4>
        <SortBar sort={sort} />
      </div>
      <ul ref={list}>
        {rows.map((o) => (
          <li key={o.investee_cnpj} data-key={o.investee_cnpj}>
            <strong>{o.name}</strong>
            {o.declared_percent === null ? "" : ` (${percent(o.declared_percent)} declarado)`}: {STAKE_ISSUE_TEXT[o.issue]}
          </li>
        ))}
      </ul>
    </div>
  );
}

const DEFINITION =
  "Desconto = 1 − valor de mercado da holding ÷ soma das participações em companhias listadas, a preço de agora. Positivo: a holding vale menos que as participações; negativo: vale mais. As participações sem ação em bolsa ficam fora da soma, mas o mercado as conta no valor da holding: parte da diferença é o valor delas. Também fica fora o que os dados abertos da CVM não deixam contar com segurança (o motivo vai ao lado do nome).";

/**
 * O desconto de holding de uma ação (por símbolo): o valor de mercado da
 * holding contra o das participações listadas, a diferença e a composição.
 * Fato com a definição escrita, sem "barato" ou "caro". Em quem não é
 * holding, nada aparece.
 */
export function HoldingDiscountSection({ symbol }: Readonly<{ symbol: string }>) {
  const query = useHoldingDiscount(symbol, true);
  const money = useMoney();
  const [view, setView] = useViewChoice<View>("ativo.holding.visao", VIEWS, "bars");
  if (query.isPending) return <Skeleton height={80} />;
  if (query.isError) return <p className="field__hint">Não consegui carregar o desconto de holding agora.</p>;
  if (query.data.kind !== "holding") return null;
  const holding = query.data.holding;
  const title = holdingTitle(holding);
  const source = holding.stakes_reference
    ? `Fonte: CVM, Formulário de Referência de ${isoDay(holding.stakes_reference, true)} (participações declaradas e posição acionária das investidas) e Formulário Cadastral (códigos); cotações de agora.`
    : "Fonte: CVM, Formulário de Referência e Formulário Cadastral; cotações de agora.";
  return (
    <Panel
      className="holding"
      titleAs="h3"
      title={title}
      subtitle="Valor de mercado da holding × soma das participações listadas, em reais, a preço de agora"
      info={`${DEFINITION} ${source}`}
      infoLabel="Como o desconto é contado"
      actions={<Segmented label={`Visão do desconto de ${symbol}`} options={VIEW_OPTIONS} value={view} onChange={setView} />}
    >
      {holding.gap && <p className="field__hint">{DISCOUNT_GAP_TEXT[holding.gap]}</p>}
      {view === "bars" ? <ComparisonBars holding={holding} money={money} title={title} /> : <CompositionTable holding={holding} money={money} />}
      <Outside holding={holding} />
    </Panel>
  );
}
