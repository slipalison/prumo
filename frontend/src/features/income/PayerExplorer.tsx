import { useEffect, useMemo, useRef, useState } from "react";
import type { IncomePayer } from "../../api/incomeTypes";
import { AssetIcon } from "../../components/AssetIcon";
import { IconArrowRight, IconCheck } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { ViewSwap } from "../../components/Reveal";
import { Segmented } from "../../components/Segmented";
import { SortBar } from "../../components/SortBar";
import { SortHeader } from "../../components/SortHeader";
import { Term } from "../../components/Term";
import { iconSubjectOfLabel } from "../../lib/assetIcon";
import { cx } from "../../lib/cx";
import { formatPercent } from "../../lib/format";
import { OTHERS_KEY, payerSlices, type PayerSlice } from "../../lib/income";
import { staggerIndex } from "../../lib/motion";
import { useMoney } from "../../lib/privacy";
import { orderKey, orderSentence, sortRows, SORT_HEADERS_HINT, type SortSpec } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { ariaSortFor, useSort } from "../../lib/useSort";
import { useViewChoice } from "../../lib/viewChoice";
import { yieldText } from "../../lib/yieldOnCost";
import { FilterChip } from "./FilterChip";
import { payersTitle } from "./incomeStory";
import { PayerDonut } from "./PayerDonut";
import { TermText } from "../../components/TermText";
import { INCOME_TERMS } from "./incomeTerms";
import { ScrollRegion } from "./ScrollRegion";

type PayerExplorerProps = {
  payers: IncomePayer[];
  total: number;
  /** A chave do pagador que filtra as listas de pagamento; `null` sem filtro. */
  selected: string | null;
  onSelect: (key: string | null) => void;
};

type View = "bars" | "donut";

/** A principal primeiro: a barra na linha responde "de quem vem a renda?" sem tirar o olho da tabela. */
const VIEWS = [
  { id: "bars", label: "Barras" },
  { id: "donut", label: "Rosca" },
] as const;
const VIEW_IDS = VIEWS.map((v) => v.id);

/**
 * A ordem da tabela: o padrão é quem mais pagou primeiro (a ordem do servidor).
 * "Outros (N)" fica sempre no fim, e os seis nomeados continuam os seis que
 * mais pagaram (é a regra das cores da rosca): a ordem muda dentro deles.
 */
const PAYERS_SORT: SortSpec<PayerSlice> = {
  id: "renda.pagadores",
  defaultIs: { by: "total", dir: "desc" },
  fields: [
    { key: "label", label: "Pagador", kind: "text", value: (slice) => slice.label },
    { key: "total", label: "Recebido", kind: "number", value: (slice) => slice.total },
    { key: "percent", label: "% da renda", kind: "number", value: (slice) => slice.percent },
    { key: "yoc", label: "Yield on cost", kind: "number", value: (slice) => slice.yield?.percent ?? null },
  ],
};

/**
 * "Quem pagou": a tabela dos 12 meses para explorar, com o título que diz a
 * concentração (o maior pagador e a parte dele). Duas visões do mesmo dado, no
 * seletor do cabeçalho (a escolha é lembrada por `useViewChoice`):
 *
 * - **Barras** (a principal): a parte de cada pagador escrita e desenhada numa
 *   barra de 0 a 100% na própria linha; cinza, e a do pagador que filtra em
 *   dourado.
 * - **Rosca**: a rosca ao lado da tabela, que vira a legenda dela (o ponto da
 *   cor ao lado do nome). Passar o mouse, focar ou tocar numa fatia, ou numa
 *   linha, mostra o nome e o valor no meio da rosca e acende os dois.
 *
 * Nas duas: clicar (ou Enter) num pagador o destaca e filtra as listas de
 * pagamento; clicar de novo, ou no "x" do selo, limpa. Clicar em "Outros"
 * **entra no grupo**: a tabela (e a rosca) passa a mostrar só quem está lá, com
 * o "Voltar a todos os pagadores" no cabeçalho; o foco vai para o "Voltar" (e
 * volta para "Outros" ao sair). Com o olho fechado, todo R$ sai mascarado.
 */
export function PayerExplorer({ payers, total, selected, onSelect }: Readonly<PayerExplorerProps>) {
  const money = useMoney();
  const [view, setView] = useViewChoice<View>("renda.pagadores", VIEW_IDS, "bars");
  const donut = view === "donut";
  const slices = useMemo(() => payerSlices(payers), [payers]);
  const others = slices.find((s) => s.key === OTHERS_KEY) ?? null;
  const [inside, setInside] = useState(false);
  const [hover, setHover] = useState<string | null>(null);
  const back = useRef<HTMLButtonElement>(null);
  const othersRow = useRef<HTMLButtonElement>(null);
  const wasInside = useRef(inside);
  const scroller = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLTableSectionElement>(null);

  const group = inside && others ? others : null;
  const rows = group ? group.members : slices;
  const sort = useSort(PAYERS_SORT, { count: rows.length });
  // A tabela na ordem escolhida, com "Outros" no fim; a rosca segue a do servidor (as fatias por tamanho).
  const sorted = [...sortRows(rows.filter((s) => s.key !== OTHERS_KEY), PAYERS_SORT, sort.state), ...rows.filter((s) => s.key === OTHERS_KEY)];
  useReorderGlide(body, sort.enabled ? PAYERS_SORT.id : "", `${orderKey(sort.state)}#${sorted.map((s) => s.key).join(",")}`);
  const viewTotal = group ? group.total : total;
  const selectedSlice = selected ? (slices.concat(others?.members ?? []).find((s) => s.key === selected) ?? null) : null;

  // O arco ou a linha da tela (e não de outra): o que o ponteiro toca vale mais que o filtro.
  const activeKey = hover ?? (selected && rows.some((s) => s.key === selected) ? selected : null);
  const active = rows.find((s) => s.key === activeKey) ?? null;

  // O botão em que a pessoa clicou some da tela: o foco acompanha para onde ela foi.
  useEffect(() => {
    if (wasInside.current === inside) return;
    wasInside.current = inside;
    (inside ? back.current : othersRow.current)?.focus();
  }, [inside]);

  /** A fatia acesa pelo ponteiro ou pelo foco traz a linha dela para a janela da tabela (só a tabela rola). */
  const lightUp = (key: string | null) => {
    setHover(key);
    const box = scroller.current;
    const row = key ? Array.from(box?.querySelectorAll<HTMLElement>("tbody tr") ?? []).find((r) => r.dataset.key === key) : null;
    if (!box || !row) return;
    if (row.offsetTop < box.scrollTop) box.scrollTop = row.offsetTop;
    else if (row.offsetTop + row.offsetHeight > box.scrollTop + box.clientHeight) box.scrollTop = row.offsetTop + row.offsetHeight - box.clientHeight;
  };

  const enter = () => {
    setHover(null);
    setInside(true);
  };
  const leave = () => {
    setHover(null);
    // O filtro de quem está dentro de "Outros" não tem onde aparecer fora do grupo.
    if (selected && others?.members.some((s) => s.key === selected)) onSelect(null);
    setInside(false);
  };
  const pick = (key: string) => {
    if (key === OTHERS_KEY) enter();
    else onSelect(selected === key ? null : key);
  };

  const shareOf = (slice: PayerSlice) => `${formatPercent(slice.percent)} da renda`;
  const arcLabel = (slice: PayerSlice) =>
    slice.key === OTHERS_KEY
      ? `${slice.label}: ${money.brl(slice.total)}, ${shareOf(slice)}. Ver quem está no grupo`
      : `${slice.label}: ${money.brl(slice.total)}, ${shareOf(slice)}`;
  const inGroup = group ? ` dentro de ${group.label}` : "";
  const donutShares = rows.map((s) => `${s.label} ${formatPercent(s.percent)}`).join(", ");
  const donutLabel = `Renda dos últimos 12 meses por pagador${inGroup}: ${donutShares}`;

  return (
    <Panel
      title={payersTitle(payers)}
      subtitle={<TermText text="Proventos líquidos recebidos por pagador, nos últimos 12 meses" marks={INCOME_TERMS} />}
      className="payers-panel"
      info="O que cada pagador somou nos últimos 12 meses, a parte dele na renda e o yield on cost dele (a renda ÷ o que você pagou). Clique num pagador para filtrar os pagamentos; clique em Outros para ver quem está lá. Barras e Rosca mostram o mesmo dado de dois jeitos."
      infoLabel="Como explorar Quem pagou"
      actions={
        <>
          {group && (
            <button ref={back} type="button" className="link-btn payers__back" onClick={leave}>
              <IconArrowRight aria-hidden="true" width={16} height={16} className="payers__back-icon" />
              Voltar<span className="payers__back-long"> a todos os pagadores</span>
            </button>
          )}
          {selectedSlice && <FilterChip label={selectedSlice.label} onClear={() => onSelect(null)} />}
          <Segmented label="Visão de Quem pagou" options={VIEWS} value={view} onChange={setView} className="income-history__segmented" />
        </>
      }
    >
      {/* Barras ↔ Rosca: o seletor dentro do painel já faz o corpo reentrar. Entrar e sair de
          "Outros" troca o conteúdo: monta de novo, e a rosca varre e as barras crescem outra vez. */}
      <ViewSwap view={group ? "inside" : "all"} className={cx("payers", donut && "payers--donut")}>
        {donut && (
          <PayerDonut
            arcs={rows.map((s) => ({
              key: s.key,
              value: s.total,
              color: s.color,
              label: arcLabel(s),
              pressed: s.key === OTHERS_KEY ? undefined : selected === s.key,
            }))}
            label={donutLabel}
            activeKey={activeKey}
            onActive={lightUp}
            onPick={pick}
          >
            {active ? (
              <>
                <span className="donut__caption payers__center-name">{active.label}</span>
                <strong className="donut__number donut__number--sm">{money.brl(active.total)}</strong>
                <span className="donut__caption">{formatPercent(active.percent)}</span>
              </>
            ) : (
              <>
                <span className="donut__caption">{group ? group.label : "12 meses"}</span>
                <strong className="donut__number donut__number--sm">{money.compact(viewTotal)}</strong>
              </>
            )}
          </PayerDonut>
        )}
        <div className="payers__list">
          <SortBar sort={sort} />
          <ScrollRegion
            scrollRef={scroller}
            className="payers__scroll"
            label={group ? `Quem pagou dentro de ${group.label}, lista com rolagem` : "Quem pagou, lista com rolagem"}
          >
            <table className="payers__table">
              <caption className="sr-only">
                {group ? `Quem pagou dentro de ${group.label}` : "Quem pagou nos últimos 12 meses"}
                {sort.enabled && ` ${orderSentence(PAYERS_SORT, sort.state)} ${SORT_HEADERS_HINT}`}
              </caption>
              <thead>
                <tr>
                  <th scope="col" aria-sort={ariaSortFor(sort, "label")}>
                    <SortHeader sort={sort} by="label" label="Pagador" markTerms={false} />
                  </th>
                  <th scope="col" className="is-end" aria-sort={ariaSortFor(sort, "total")}>
                    <SortHeader sort={sort} by="total" label="Recebido" markTerms={false} align="end" />
                  </th>
                  <th scope="col" className="payers__share-head" aria-sort={ariaSortFor(sort, "percent")}>
                    <SortHeader sort={sort} by="percent" label="% da renda" markTerms={false} />
                  </th>
                  <th scope="col" className="is-end" aria-sort={ariaSortFor(sort, "yoc")}>
                    <SortHeader
                      sort={sort}
                      by="yoc"
                      label="Yield on cost"
                      align="end"
                      name={
                        <Term id="yoc" align="end">
                          Yield on cost
                        </Term>
                      }
                    />
                  </th>
                </tr>
              </thead>
              <tbody ref={body}>
                {sorted.map((slice, index) => {
                  const isOthers = slice.key === OTHERS_KEY;
                  const isSelected = selected === slice.key;
                  return (
                    <tr
                      key={slice.key}
                      data-key={slice.key}
                      className={cx(isSelected && "is-selected", donut && slice.key === activeKey && "is-active")}
                      onPointerEnter={donut ? () => setHover(slice.key) : undefined}
                      onPointerLeave={donut ? () => setHover(null) : undefined}
                    >
                      <th scope="row">
                        <button
                          ref={isOthers ? othersRow : undefined}
                          type="button"
                          className="payers__pick"
                          aria-pressed={isOthers ? undefined : isSelected}
                          onClick={() => pick(slice.key)}
                          onFocus={donut ? () => setHover(slice.key) : undefined}
                          onBlur={donut ? () => setHover(null) : undefined}
                        >
                          {/* Na rosca, o ponto é a legenda: liga a linha à fatia. */}
                          {donut && <span className="dot" style={{ background: slice.color }} aria-hidden="true" />}
                          {!isOthers && <AssetIcon size="sm" {...iconSubjectOfLabel(slice.label)} />}
                          <span className="payers__name">{slice.label}</span>
                          {isOthers && (
                            <>
                              <span className="sr-only"> — ver quem está no grupo</span>
                              <IconArrowRight aria-hidden="true" width={16} height={16} className="payers__more" />
                            </>
                          )}
                          {isSelected && <IconCheck aria-hidden="true" width={14} height={14} className="payers__check" />}
                        </button>
                      </th>
                      <td className="is-end payers__value">
                        <strong>{money.brl(slice.total)}</strong>
                      </td>
                      <td className="payers__share">
                        {/* A barra vai de 0 a 100% da renda: o tamanho é a parte, não a posição no ranking. */}
                        {!donut && (
                          <span className="payers__bar" aria-hidden="true">
                            <span
                              className="payers__bar-fill chart-grow-x"
                              style={{ width: `${Math.min(Math.max(slice.percent, 0), 100)}%`, ...staggerIndex(index) }}
                            />
                          </span>
                        )}
                        <span className="payers__percent">{formatPercent(slice.percent)}</span>
                      </td>
                      <td className="is-end payers__yield">
                        {slice.yield && (
                          <>
                            <span className="payers__yield-label" aria-hidden="true">
                              yield on cost{" "}
                            </span>
                            <strong>{yieldText(slice.yield)}</strong>
                          </>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </ScrollRegion>
        </div>
      </ViewSwap>
    </Panel>
  );
}
