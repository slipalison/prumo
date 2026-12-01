import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useNavAreas } from "../../app/navContext";
import { Grid, Page, PageHeader } from "../../components/Layout";
import { IconSearch } from "../../components/icons";
import { plural } from "../../lib/format";
import { consumeSearchFocus, SEARCH_FIELD_ATTRIBUTE } from "../../lib/navSearch";
import { areaFeatures, INNER_FEATURES, searchFeatures, type Feature, type SearchResult } from "./featureMap";
import "./guide.css";

/** Uma função: o nome é o link; embaixo, onde fica (quando o nome não diz) e o que faz. */
function FeatureItem({ feature }: Readonly<{ feature: Pick<Feature, "label" | "where" | "description" | "href"> }>) {
  return (
    <li className="feature">
      <a className="feature__link" href={feature.href}>
        {feature.label}
      </a>
      {feature.where && <span className="feature__where">{feature.where}</span>}
      <p className="feature__text">{feature.description}</p>
    </li>
  );
}

/** Um grupo do mapa: o nome, a pergunta que ele responde e as funções. */
function FeatureGroupSection({ label, question, features, icon }: Readonly<{ label: string; question: string; features: readonly Feature[]; icon?: ReactNode }>) {
  const headingId = useId();
  return (
    <section className="feature-group" aria-labelledby={headingId}>
      <h2 id={headingId} className="feature-group__title">
        {icon}
        {label}
      </h2>
      <p className="feature-group__question">{question}</p>
      <ul className="feature-list">
        {features.map((feature) => (
          <FeatureItem key={feature.key} feature={{ ...feature, where: "" }} />
        ))}
      </ul>
    </section>
  );
}

function Results({ query, results, onClear }: Readonly<{ query: string; results: readonly SearchResult[]; onClear: () => void }>) {
  if (results.length === 0) {
    return (
      <section className="feature-results" aria-label="Resultado da busca">
        <p className="feature-results__empty">
          Nada com “{query.trim()}”. Tente outra palavra (o nome de um número, de um gráfico ou de uma tela) ou veja o mapa inteiro.
        </p>
        <button type="button" className="link-btn" onClick={onClear}>
          Limpar a busca
        </button>
      </section>
    );
  }
  return (
    <section className="feature-results" aria-label="Resultado da busca">
      <ul className="feature-list feature-list--results">
        {results.map((result) => (
          <FeatureItem key={result.key} feature={result} />
        ))}
      </ul>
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
  const results = searchFeatures(query, areas);
  const searching = query.trim() !== "";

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
          {...{ [SEARCH_FIELD_ATTRIBUTE]: "" }}
        />
        <kbd className="feature-search__key" aria-hidden="true">
          /
        </kbd>
      </div>
      <output id={countId} className="sr-only">
        {searching ? `${results.length} ${plural(results.length, ["resultado", "resultados"])}. Enter abre o primeiro.` : ""}
      </output>

      {searching ? (
        <Results query={query} results={results} onClear={() => setQuery("")} />
      ) : (
        <Grid cols="auto" minWidth="280px" alignStart className="feature-map">
          {areas.map((area) => (
            <FeatureGroupSection
              key={area.id}
              label={area.label}
              question={area.question}
              features={areaFeatures(area)}
              icon={<area.Icon className="feature-group__icon" width={18} height={18} />}
            />
          ))}
          {INNER_FEATURES.map((group) => (
            <section key={group.id} className="feature-group" aria-label={group.label}>
              <h2 className="feature-group__title">{group.label}</h2>
              <p className="feature-group__question">{group.question}</p>
              <ul className="feature-list">
                {group.features.map((feature) => (
                  <FeatureItem key={feature.key} feature={group.id === "ativo" ? { ...feature, where: "" } : feature} />
                ))}
              </ul>
            </section>
          ))}
        </Grid>
      )}
    </Page>
  );
}
