import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { GLOSSARY, GLOSSARY_GROUPS } from "../../lib/glossary";
import { renderApp } from "../../test/render";

/*
 * Ordenar Tudo › Todas as funções e o Glossário (docs/design.md, "Ordenar
 * tabelas e listas"): pelo nome, os grupos se desfazem numa lista corrida de
 * A a Z, e cada item diz o que o grupo dizia. Com busca, o padrão é a ordem
 * da busca.
 */

const byName = new Intl.Collator("pt-BR", { sensitivity: "base", numeric: true });

describe("Glossário: ordenar", () => {
  it("pelo Termo, de A a Z numa lista só, cada termo com o assunto escrito; voltar refaz os grupos", async () => {
    const { user } = renderApp("tudo/glossario");
    await screen.findByRole("heading", { level: 1, name: "Glossário" });
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: por assunto" })).toBeInTheDocument();

    await user.selectOptions(select, "Termo");
    expect(screen.queryByRole("navigation", { name: "Grupos do glossário" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: GLOSSARY_GROUPS[0]?.label })).not.toBeInTheDocument();
    const list = document.querySelector<HTMLElement>(".glossary") as HTMLElement;
    const terms = within(list)
      .getAllByRole("term")
      .map((term) => term.querySelector(".glossary-entry__name") ? (term.firstChild?.textContent ?? "") : (term.textContent ?? ""));
    expect(terms).toHaveLength(GLOSSARY.length);
    expect(terms).toEqual(GLOSSARY.map((entry) => entry.term).toSorted((a, b) => byName.compare(a, b)));
    const first = GLOSSARY.toSorted((a, b) => byName.compare(a.term, b.term))[0];
    const subject = GLOSSARY_GROUPS.find((group) => group.id === first?.group)?.label ?? "";
    expect(list.querySelector(".glossary-entry__subject")).toHaveTextContent(subject);
    expect(window.localStorage.getItem("prumo.sort.v1.tudo.glossario")).toBe('{"by":"term","dir":"asc"}');

    await user.selectOptions(select, "Padrão: por assunto");
    expect(screen.getByRole("navigation", { name: "Grupos do glossário" })).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.tudo.glossario")).toBeNull();
  });

  it("o Ordenar por conta o glossário inteiro: a busca que acha um termo ou nenhum não o tira da tela", async () => {
    const { user } = renderApp("tudo/glossario");
    const search = await screen.findByRole("searchbox", { name: "Buscar termo" });
    await user.type(search, "xyzw");
    expect(screen.getByText(/^Nenhum termo com/)).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
  });

  it("com texto na busca, a opção padrão passa a Padrão: pela busca", async () => {
    const { user } = renderApp("tudo/glossario");
    await user.type(await screen.findByRole("searchbox", { name: "Buscar termo" }), "pre");
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: pela busca" })).toBeInTheDocument();
    expect(within(select).queryByRole("option", { name: "Padrão: por assunto" })).not.toBeInTheDocument();
  });
});

describe("Todas as funções: ordenar", () => {
  it("pelo Nome, as áreas se desfazem numa lista de A a Z, e cada função diz onde fica", async () => {
    const { user } = renderApp("tudo");
    await screen.findByRole("heading", { level: 1, name: "O que você quer ver?" });
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getByRole("option", { name: "Padrão: pelas áreas do menu" })).toBeInTheDocument();
    await user.selectOptions(select, "Nome");
    const flat = screen.getByRole("region", { name: "Todas as funções, pelo nome" });
    expect(screen.queryByRole("navigation", { name: "Grupos do mapa" })).not.toBeInTheDocument();
    const names = within(flat)
      .getAllByRole("link")
      .map((link) => link.textContent ?? "");
    expect(names).toEqual(names.toSorted((a, b) => byName.compare(a, b)));
    expect(within(flat).getByText("Carteira › Posições, botão Compartilhar")).toBeInTheDocument();

    // Com busca, o padrão é a ordem da busca.
    await user.type(screen.getByRole("searchbox", { name: "Buscar função ou termo" }), "risco");
    expect(within(select).getByRole("option", { name: "Padrão: pela busca" })).toBeInTheDocument();
    // A escolha é a mesma com e sem busca.
    expect(select).toHaveValue("label");
  });
});
