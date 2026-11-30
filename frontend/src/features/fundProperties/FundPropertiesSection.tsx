import { useId } from "react";
import { useFundProperties } from "../../api/fundProperties";
import type { FundProperties } from "../../api/fundPropertiesTypes";
import type { AssetClass } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { Skeleton } from "../../components/Skeleton";
import { isoDay } from "../../lib/dates";
import { formatDay } from "../../lib/format";
import { useViewChoice } from "../../lib/viewChoice";
import {
  availableViews,
  listSubtitle,
  listTitle,
  locationNote,
  mainProperties,
  measureOf,
  noticeText,
  revenueNote,
  sectionMode,
  staleNote,
  stateGroups,
  stateSubtitle,
  stateTitle,
  vacancyNote,
  vacancySubtitle,
  vacancyTitle,
} from "./fundPropertiesStory";
import { PropertyList } from "./PropertyList";
import { StateBars } from "./StateBars";
import { VacancyLine } from "./VacancyLine";
import "./fundProperties.css";

type PropertyView = "list" | "states" | "vacancy";

const VIEW_OPTIONS: readonly SegmentedOption<PropertyView>[] = [
  { id: "list", label: "Lista" },
  { id: "states", label: "Por estado" },
  { id: "vacancy", label: "Vacância" },
];

const VIEW_IDS: readonly PropertyView[] = ["list", "states", "vacancy"];

type FundPropertiesSectionProps = {
  /** O código de negociação do FII (`KNRI11`); a seção não recebe um ativo da carteira, para servir a qualquer página de FII. */
  symbol: string | null | undefined;
  assetClass: AssetClass;
};

/** De onde vêm os imóveis: o informe, a conferência e como ler o que o fundo declara. */
function sourceLine(data: FundProperties): string {
  const date = data.reference_date ? `informe trimestral de ${isoDay(data.reference_date, true)}` : "informe trimestral";
  const checked = data.synced_at ? ` · conferido em ${formatDay(data.synced_at)}` : "";
  return `Fonte: CVM, ${date}${checked}. Tudo como o fundo declarou; só o estado é lido do endereço.`;
}

function Notes({ data, view }: Readonly<{ data: FundProperties; view: PropertyView }>) {
  const notes = [
    staleNote(data),
    view === "vacancy" ? null : locationNote(data.properties),
    view === "list" ? revenueNote(data) : null,
    vacancyNote(data.vacancy_history, view === "vacancy" ? "all" : "latest"),
  ].filter((note) => note !== null);
  if (notes.length === 0) return null;
  return (
    <div className="fund-properties__notes">
      {notes.map((note) => (
        <p key={note} className="field__hint">
          {note}
        </p>
      ))}
    </div>
  );
}

function PropertiesPanel({ data }: Readonly<{ data: FundProperties }>) {
  const views = availableViews(data);
  const [choice, choose] = useViewChoice<PropertyView>("imoveis.visao", VIEW_IDS, "list");
  const view = views.includes(choice) ? choice : "list";
  const base = mainProperties(data.properties);
  const options = VIEW_OPTIONS.filter((option) => views.includes(option.id));
  const usable = data.revenue.value !== null;

  let title: string;
  let subtitle: string;
  let body;
  if (view === "states") {
    title = stateTitle(data) ?? listTitle(data);
    subtitle = stateSubtitle(data);
    body = <StateBars groups={stateGroups(base, usable)} measure={measureOf(data)} label={`Imóveis de ${data.symbol} por estado`} />;
  } else if (view === "vacancy") {
    title = vacancyTitle(data.vacancy_history);
    subtitle = vacancySubtitle(data.vacancy_history);
    body = <VacancyLine points={data.vacancy_history} title={title} />;
  } else {
    title = listTitle(data);
    subtitle = listSubtitle(data);
    body = <PropertyList properties={data.properties} revenue={data.revenue} caption={`Imóveis de ${data.symbol}`} />;
  }

  return (
    <Panel
      compact
      className="fund-properties"
      titleAs="h3"
      title={title}
      subtitle={subtitle}
      info={sourceLine(data)}
      infoLabel={`De onde vêm os imóveis de ${data.symbol}`}
      actions={
        options.length > 1 ? (
          <Segmented label="Ver os imóveis como" options={options} value={view} onChange={choose} />
        ) : undefined
      }
    >
      {body}
      <Notes data={data} view={view} />
    </Panel>
  );
}

/**
 * A parte "Imóveis" da folha do ativo e de qualquer página de FII: o que o fundo
 * declara de cada imóvel no informe trimestral da CVM, pelo símbolo (não por um
 * ativo da carteira). Só FII de tijolo ou híbrido, que tem imóvel: o de papel
 * ou de fundos que não lista nenhum não ganha seção vazia, e o de tijolo sem
 * imóvel no informe ganha só um aviso do porquê. A lista inteira está à vista;
 * o agrupamento por estado e a vacância do fundo, trimestre a trimestre, são
 * outras visões do mesmo dado, no seletor do cabeçalho. Não há valor em reais
 * aqui (área, percentuais e contagens).
 */
export function FundPropertiesSection({ symbol, assetClass }: Readonly<FundPropertiesSectionProps>) {
  const headingId = useId();
  const enabled = assetClass === "br_reits" && Boolean(symbol);
  const query = useFundProperties(symbol ?? null, enabled);
  if (!enabled) return null;
  if (query.isPending) return <Skeleton height={56} />;
  if (query.isError) {
    return <p className="field__hint">Não consegui carregar os imóveis do fundo agora.</p>;
  }
  const mode = sectionMode(query.data);
  if (mode === "hidden") return null;
  if (mode === "notice") {
    return (
      <section className="fund-properties-notice" aria-labelledby={headingId}>
        <div className="fundamentals__head">
          <h3 id={headingId} className="section-title">
            Imóveis
          </h3>
          <InfoTip label="De onde vêm os imóveis" align="start">
            {sourceLine(query.data)}
          </InfoTip>
        </div>
        <p className="field__hint">{noticeText(query.data)}</p>
      </section>
    );
  }
  return <PropertiesPanel data={query.data} />;
}
