import { useEffect, useId, useRef, useState } from "react";
import { HowToRead, HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { IconSearch } from "../../components/icons";
import { Reveal } from "../../components/Reveal";
import { SortBar } from "../../components/SortBar";
import { Term } from "../../components/Term";
import { plural } from "../../lib/format";
import { GLOSSARY, GLOSSARY_GROUPS, searchGlossary, type GlossaryEntry } from "../../lib/glossary";
import { hashQuery, useHash } from "../../lib/route";
import { isReturning } from "../../lib/historyEntry";
import { orderKey, sortRows } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort } from "../../lib/useSort";
import { groupAnchor, useGroupJump } from "./groupJump";
import { glossarySortSpec } from "./guideSort";
import { GuideIndex } from "./GuideIndex";
import { Highlight } from "./highlight";
import "./guide.css";

/** A âncora de um termo na página. */
const anchorOf = (id: string) => `termo-${id}`;

/** O nome do assunto de um termo, para a lista corrida (sem os títulos dos grupos). */
const subjectOf = (entry: GlossaryEntry) => GLOSSARY_GROUPS.find((group) => group.id === entry.group)?.label ?? "";

type EntryProps = {
  entry: GlossaryEntry;
  focused: boolean;
  query?: string;
  /** Na lista corrida (a busca, ou pelo termo), o assunto que o título do grupo dizia. */
  showSubject?: boolean;
};

function Entry({ entry, focused, query = "", showSubject = false }: Readonly<EntryProps>) {
  return (
    <div id={anchorOf(entry.id)} className="glossary-entry" data-key={entry.id} data-focused={focused ? "" : undefined} tabIndex={-1}>
      <dt className="glossary-entry__term">
        <Highlight text={entry.term} query={query} />
        {entry.name && (
          <span className="glossary-entry__name">
            {" · "}
            <Highlight text={entry.name} query={query} />
          </span>
        )}
      </dt>
      {showSubject && <dd className="glossary-entry__subject">{subjectOf(entry)}</dd>}
      <dd className="glossary-entry__text">
        <Highlight text={entry.what} query={query} />
      </dd>
      <dd className="glossary-entry__text">
        <span className="glossary-entry__label">Como ler: </span>
        <Highlight text={entry.how} query={query} />
      </dd>
    </div>
  );
}

type EntryRowsProps = {
  entries: readonly GlossaryEntry[];
  wanted: string | null;
  query?: string;
  /** A ordem da lista na tela, para o deslize ao reordenar. */
  order: string;
};

/** Os termos numa lista corrida (a busca, ou todos pelo termo): cada um diz o assunto. */
function EntryRows({ entries, wanted, query = "", order }: Readonly<EntryRowsProps>) {
  const list = useRef<HTMLDListElement>(null);
  useReorderGlide(list, "tudo.glossario", `${order}#${entries.map((entry) => entry.id).join(",")}`);
  return (
    <dl ref={list} className="glossary-list">
      {entries.map((entry) => (
        <Entry key={entry.id} entry={entry} focused={entry.id === wanted} query={query} showSubject />
      ))}
    </dl>
  );
}

/** O grupo do índice que leva ao painel "Onde as explicações aparecem", no fim da página. */
const HOW_GROUP = { id: "explicacoes", label: "Onde as explicações aparecem" };

/**
 * Onde as explicações aparecem no app, com um exemplo de cada (números
 * fictícios): o termo marcado e o "como ler" das análises, mais o interruptor
 * que liga e desliga o "como ler" em todas as telas. Fica depois dos termos:
 * quem abre o Glossário veio achar um termo, e a busca e o índice vêm antes.
 */
function HowItWorks() {
  return (
    <Panel title={HOW_GROUP.label} className="glossary-how" actions={<HowToReadToggle />} id={groupAnchor(HOW_GROUP.id)} tabIndex={-1}>
      <p className="glossary-how__text">
        <strong>No termo.</strong> Palavra com pontilhado, como <Term id="pvp">P/VP</Term>, <Term id="pp">p.p.</Term> ou{" "}
        <Term id="volatilidade">volatilidade</Term>, abre a explicação ao passar o ponteiro, ao tocar ou ao chegar com o teclado.
      </p>
      <p className="glossary-how__text">
        <strong>Nas análises.</strong> Três linhas dizem o que o seu número significa, o que a análise mede e como ler a escala. O botão “Como ler”
        mostra ou esconde as duas últimas em todas as telas; o seu número fica sempre à vista. Um exemplo, com números fictícios:
      </p>
      <HowToRead
        yours="A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa (17,9%) nos mesmos 12 meses."
        measures="O tamanho do sobe e desce do valor da carteira de um dia para o outro, levado para o ano."
        scale="Quanto maior, mais o valor balança. Mede o tamanho da oscilação, não o sentido: não diz se a carteira subiu ou caiu."
      />
    </Panel>
  );
}

/**
 * Glossário (`#/tudo/glossario`): toda sigla e todo termo que o Prumo usa, com
 * o que é e como ler, pelos mesmos textos do `Term` (docs/design.md,
 * "Glossário"). `?termo=<id>` abre no termo (o link da busca de "Tudo").
 */
export function GlossaryScreen() {
  const [query, setQuery] = useState("");
  const fieldId = useId();
  const countId = useId();
  const wanted = hashQuery(useHash()).get("termo");
  const list = useRef<HTMLDivElement>(null);
  const found = searchGlossary(query);
  const searching = query.trim() !== "";
  // Com busca, o padrão é a ordem da busca; pelo termo, de A a Z, os assuntos se desfazem numa lista só.
  const spec = glossarySortSpec(searching);
  // Conta o glossário inteiro, não o que a busca achou: o controle não pisca enquanto a pessoa digita.
  const sort = useSort(spec, { count: GLOSSARY.length });
  const flat = searching || sort.state !== null;
  useGroupJump();

  // O termo pedido no endereço vem à vista e recebe o foco (o leitor de tela lê a definição).
  useEffect(() => {
    if (!wanted || isReturning()) return;
    const target = document.getElementById(anchorOf(wanted));
    target?.scrollIntoView({ block: "center" });
    target?.focus({ preventScroll: true });
  }, [wanted]);

  return (
    <Page className="guide">
      <PageHeader
        title="Glossário"
        summary="Toda sigla e todo termo que aparece nas telas: o que é e como ler. Nenhum deles diz o que fazer com o dinheiro."
      />
      <div className="feature-tools">
        <div className="feature-search">
          <label className="sr-only" htmlFor={fieldId}>
            Buscar termo
          </label>
          <IconSearch className="feature-search__icon" width={18} height={18} />
          <input
            id={fieldId}
            type="search"
            className="feature-search__input"
            placeholder="Buscar termo: DY, a.a., correlação…"
            autoComplete="off"
            value={query}
            aria-describedby={countId}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <SortBar sort={sort} className="feature-tools__sort" />
      </div>
      <output id={countId} className="sr-only">
        {searching ? `${found.length} ${plural(found.length, ["termo", "termos"])}.` : ""}
      </output>
      {!flat && <GuideIndex label="Grupos do glossário" path="tudo/glossario" groups={[...GLOSSARY_GROUPS, HOW_GROUP]} />}

      <div ref={list} className="glossary">
        {searching && found.length === 0 && (
          <p className="feature-results__empty">Nenhum termo com “{query.trim()}”. Se a palavra aparece numa tela e falta aqui, é um defeito do glossário.</p>
        )}
        {flat && found.length > 0 && <EntryRows entries={sortRows(found, spec, sort.state)} wanted={searching ? null : wanted} query={query} order={orderKey(sort.state)} />}
        {!flat &&
          GLOSSARY_GROUPS.map((group, position) => (
            <Reveal as="section" key={group.id} index={position} className="glossary-group" aria-labelledby={groupAnchor(group.id)}>
              <h2 id={groupAnchor(group.id)} className="glossary-group__title" tabIndex={-1}>
                {group.label}
              </h2>
              <dl className="glossary-list">
                {found
                  .filter((entry) => entry.group === group.id)
                  .map((entry) => (
                    <Entry key={entry.id} entry={entry} focused={entry.id === wanted} />
                  ))}
              </dl>
            </Reveal>
          ))}
      </div>
      <HowItWorks />
    </Page>
  );
}
