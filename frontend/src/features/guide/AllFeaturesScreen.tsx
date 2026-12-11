import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useNavAreas } from "../../app/navContext";
import { Page, PageHeader } from "../../components/Layout";
import { IconChecklist, IconPlus, IconSearch, IconSparkle } from "../../components/icons";
import { Reveal } from "../../components/Reveal";
import { SortBar } from "../../components/SortBar";
import { plural } from "../../lib/format";
import { consumeSearchFocus } from "../../lib/navSearch";
import { orderKey, sortRows } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import type { NavArea } from "../../app/navigation";
import { areaFeatures, INNER_FEATURES, searchFeatures, type Feature, type SearchResult } from "./featureMap";
import { featuresSortSpec } from "./guideSort";
import { groupAnchor, useGroupJump } from "./groupJump";
import { GuideIndex } from "./GuideIndex";
import { Highlight } from "./highlight";
import "./guide.css";

type FeatureItemProps = {
  feature: Pick<Feature, "key" | "label" | "where" | "description" | "href">;
  /** O que foi digitado na busca: o trecho achado no nome e na descrição fica em destaque. */
  query?: string;
};

/**
 * Uma função: o nome é o link e a linha inteira é o alvo (o nome estica o
 * clique até a borda da linha); embaixo, onde fica (quando o nome não diz) e o
 * que faz. A seta à direita diz que a linha abre algo.
 */
function FeatureItem({ feature, query = "" }: Readonly<FeatureItemProps>) {
  return (
    <li className="feature" data-key={feature.key}>
      <a className="feature__link" href={feature.href}>
        <Highlight text={feature.label} query={query} />
      </a>
      {feature.where && <span className="feature__where">{feature.where}</span>}
      <p className="feature__text">
        <Highlight text={feature.description} query={query} />
      </p>
    </li>
  );
}

type FeatureGroupProps = {
  /** A chave do grupo: a âncora do título, para o índice do alto apontar. */
  id: string;
  label: string;
  question: string;
  features: readonly Feature[];
  icon: ReactNode;
  /** A posição do grupo na entrada em cascata. */
  index: number;
  /** Diz onde cada função fica (o que está em toda tela, o que abre por um botão); num grupo que já é o lugar (a área, a folha do ativo), não. */
  showWhere?: boolean;
};

/** Um grupo do mapa: o nome, a pergunta que ele responde e as funções. */
function FeatureGroupSection({ id, label, question, features, icon, index, showWhere = false }: Readonly<FeatureGroupProps>) {
  const headingId = groupAnchor(id);
  return (
    <Reveal as="section" index={index} className="feature-group" aria-labelledby={headingId}>
      <h2 id={headingId} className="feature-group__title" tabIndex={-1}>
        {icon}
        {label}
      </h2>
      <p className="feature-group__question">{question}</p>
      <ul className="feature-list">
        {features.map((feature) => (
          <FeatureItem key={feature.key} feature={showWhere ? feature : { ...feature, where: "" }} />
        ))}
      </ul>
    </Reveal>
  );
}

/** O sinal de cada grupo que não é área: a folha do ativo, o que está em toda tela, o que abre por um botão. */
function GroupIcon({ id }: Readonly<{ id: string }>) {
  const Icon = id === "ativo" ? IconChecklist : id === "sempre" ? IconSparkle : IconPlus;
  return <Icon className="feature-group__icon" width={18} height={18} />;
}

/** Todas as funções numa lista só, como o mapa as mostra: as das áreas, depois as de dentro das folhas e dos botões. */
function everyFeature(areas: readonly NavArea[]): SearchResult[] {
  return [...areas.flatMap(areaFeatures), ...INNER_FEATURES.flatMap((group) => group.features)].map((feature) => ({
    key: feature.key,
    label: feature.label,
    where: feature.where,
    description: feature.description,
    href: feature.href,
  }));
}

type FeatureRowsProps = {
  /** O nome acessível da região ("Resultado da busca", "Todas as funções, pelo nome"). */
  label: string;
  features: readonly SearchResult[];
  query?: string;
  /** A ordem da lista na tela, para o deslize ao reordenar. */
  order: string;
};

/** Uma lista corrida de funções (a busca, ou todas pelo nome): cada uma diz onde fica. */
function FeatureRows({ label, features, query = "", order }: Readonly<FeatureRowsProps>) {
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, "tudo.funcoes", `${order}#${features.map((feature) => feature.key).join(",")}`);
  return (
    <section className="feature-results" aria-label={label}>
      <ul ref={list} className="feature-list feature-list--results">
        {features.map((feature) => (
          <FeatureItem key={feature.key} feature={feature} query={query} />
        ))}
      </ul>
    </section>
  );
}

function NoResults({ query, onClear }: Readonly<{ query: string; onClear: () => void }>) {
  return (
    <section className="feature-results feature-results--empty m-enter" aria-label="Resultado da busca">
      <span className="feature-results__icon" aria-hidden="true">
        <IconSearch width={20} height={20} />
      </span>
      <p className="feature-results__empty">
        Nada com “{query.trim()}”. Tente outra palavra (o nome de um número, de um gráfico ou de uma tela) ou veja o mapa inteiro.
      </p>
      <button type="button" className="link-btn" onClick={onClear}>
        Limpar a busca
      </button>
    </section>
  );
}

/**
 * Tudo (`#/tudo`): o mapa do Prumo. Toda função tem nome aqui, agrupada pela
 * pergunta que a parte responde, com uma linha dizendo o que faz, e uma busca
 * que acha por nome, por sinônimo e por termo do glossário (docs/design.md,
 * "Navegação"). É a regra "nada escondido" em uma tela: o que existe está
 * listado, e o que mora dentro de uma folha diz como chegar.
 *
 * `/` ou Ctrl/⌘ + K, de qualquer tela, abrem aqui com o foco na busca; Enter
 * abre o primeiro resultado.
 */
export function AllFeaturesScreen() {
  const areas = useNavAreas();
  const [query, setQuery] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const fieldId = useId();
  const countId = useId();
  const searching = query.trim() !== "";
  const everything = everyFeature(areas);
  // Com busca, o padrão é a ordem da busca; o nome ordena os resultados de A a Z.
  const spec = featuresSortSpec(searching);
  const sort = useSort(spec, { count: everything.length });
  const results = sortRows(searchFeatures(query, areas), spec, sort.state);
  useGroupJump();

  // Quem chegou pelo atalho quer digitar; quem tocou em "Tudo" quer ler o mapa (e no celular o teclado não sobe à toa).
  useEffect(() => {
    if (consumeSearchFocus()) field.current?.focus({ preventScroll: true });
  }, []);

  const onKey = (event: KeyboardEvent<HTMLInputElement>) => {
    const first = results[0];
    if (event.key === "Enter" && first) {
      event.preventDefault();
      window.location.hash = first.href;
    } else if (event.key === "Escape" && query !== "") {
      event.preventDefault();
      setQuery("");
    }
  };

  return (
    <Page className="guide">
      <PageHeader title="O que você quer ver?" summary="Tudo o que o Prumo faz, pela pergunta que cada parte responde." />

      <div className="feature-tools">
        <div className="feature-search">
          <label className="sr-only" htmlFor={fieldId}>
            Buscar função ou termo
          </label>
          <IconSearch className="feature-search__icon" width={18} height={18} />
          <input
            ref={field}
            id={fieldId}
            type="search"
            className="feature-search__input"
            placeholder="Buscar função ou termo: reserva, risco, DARF, P/VP…"
            autoComplete="off"
            value={query}
            aria-describedby={countId}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={onKey}
            data-nav-search=""
          />
          <kbd className="feature-search__key" aria-hidden="true">
            /
          </kbd>
        </div>
        <SortBar sort={sort} className="feature-tools__sort" />
      </div>
      <output id={countId} className="sr-only">
        {searching ? `${results.length} ${plural(results.length, ["resultado", "resultados"])}. Enter abre o primeiro.` : ""}
      </output>

      {searching && results.length === 0 && <NoResults query={query} onClear={() => setQuery("")} />}
      {searching && results.length > 0 && <FeatureRows label="Resultado da busca" features={results} query={query} order={orderKey(sort.state)} />}
      {/* Pelo nome, as áreas se desfazem numa lista só, e cada função diz onde fica. */}
      {!searching && sort.state !== null && (
        <FeatureRows label="Todas as funções, pelo nome" features={sortRows(everything, spec, sort.state)} order={orderKey(sort.state)} />
      )}
      {!searching && sort.state === null && (
        <>
          <GuideIndex
            label="Grupos do mapa"
            path="tudo"
            groups={[...areas.map((area) => ({ id: area.id, label: area.label })), ...INNER_FEATURES.map((group) => ({ id: group.id, label: group.label }))]}
          />
          {/* Colunas de índice: os grupos correm de cima para baixo, na ordem da navegação, e as colunas se equilibram sozinhas. */}
          <div className="feature-map">
            {areas.map((area, position) => (
              <FeatureGroupSection
                key={area.id}
                id={area.id}
                index={position}
                label={area.label}
                question={area.question}
                features={areaFeatures(area)}
                icon={<area.Icon className="feature-group__icon" width={18} height={18} />}
              />
            ))}
            {INNER_FEATURES.map((group, position) => (
              <FeatureGroupSection
                key={group.id}
                id={group.id}
                index={areas.length + position}
                label={group.label}
                question={group.question}
                features={group.features}
                showWhere={group.showWhere}
                icon={<GroupIcon id={group.id} />}
              />
            ))}
          </div>
        </>
      )}
    </Page>
  );
}
