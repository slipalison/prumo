import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { defaultAssets, defaultChecklists, defaultGoals, toPortfolio, type StoredAsset } from "../../test/fixtures";
import { newsCover, newsItem } from "../../test/newsHandlers";
import { renderWithProviders } from "../../test/render";
import { NewsCard } from "./NewsCard";
import { symbolReader } from "./newsSymbols";

const ETF: StoredAsset = {
  ...(defaultAssets()[0] as StoredAsset),
  id: "a-etf",
  asset_class: "intl_stocks",
  listed_on_b3: true,
  symbol: "FAKE11",
  display_name: "ETF Fictício",
};

const read = symbolReader(toPortfolio([...defaultAssets(), ETF], defaultGoals(), defaultChecklists()).assets);

/** Uma matéria que cita quem tem página e quem não tem. */
const cited = () => newsItem(2, "KNRI11 e FAKE11 sobem no mesmo dia", "Diário Fictício", ["KNRI11", "FAKE11"], "dois", newsCover("dois"));

const photo = (container: HTMLElement) => container.querySelector<HTMLImageElement>(".news-cover__photo");

describe("NewsCard", () => {
  it("o título é o link da matéria, em outra aba, e cada papel com página é outro, nunca um dentro do outro", () => {
    const { container } = renderWithProviders(<NewsCard item={cited()} size="feature" readSymbol={read} />);
    const title = screen.getByRole("link", { name: "KNRI11 e FAKE11 sobem no mesmo dia (abre em outra aba)" });
    expect(title).toHaveAttribute("href", "https://noticias.example/materia/dois");
    expect(title).toHaveAttribute("target", "_blank");
    expect(title).toHaveAttribute("rel", "noopener noreferrer");
    expect(screen.getByRole("link", { name: "KNRI11" })).toHaveAttribute("href", "#/mercado/ativo/KNRI11");
    // O ETF não tem página no Prumo: a etiqueta é texto, não um link que dá em nada.
    expect(screen.queryByRole("link", { name: "FAKE11" })).not.toBeInTheDocument();
    expect(screen.getByText("FAKE11")).toBeInTheDocument();
    expect(container.querySelectorAll("a a, a button, button a")).toHaveLength(0);
  });

  it("título inteiro, veículo e há quanto tempo; sem veículo, só a hora", () => {
    const long = "Uma manchete comprida o bastante para passar de duas linhas em qualquer largura, com o motivo no fim da frase";
    const { unmount } = renderWithProviders(<NewsCard item={newsItem(2, long, "Diário Fictício", [], "longa")} size="compact" />);
    expect(screen.getByRole("link", { name: `${long} (abre em outra aba)` })).toBeInTheDocument();
    expect(screen.getByText("Diário Fictício")).toBeInTheDocument();
    expect(screen.getByText("há 2 h")).toHaveAttribute("datetime");
    unmount();
    renderWithProviders(<NewsCard item={newsItem(2, "Curta", null, [], "curta")} size="compact" />);
    expect(screen.getByText("há 2 h").parentElement?.children).toHaveLength(1);
  });

  it("a foto entra por cima da capa do Prumo quando carrega, no tamanho de cada cartão", () => {
    const { container, unmount } = renderWithProviders(<NewsCard item={cited()} size="feature" readSymbol={read} />);
    const large = photo(container);
    expect(large).toHaveAttribute("src", "/api/v1/news/covers/dois");
    expect(large).toHaveAttribute("alt", "");
    expect(large).toHaveAttribute("loading", "lazy");
    expect(large).toHaveAttribute("width", "640");
    expect(large).not.toHaveAttribute("data-loaded");
    if (large) fireEvent.load(large);
    expect(large).toHaveAttribute("data-loaded");
    unmount();
    const compact = renderWithProviders(<NewsCard item={cited()} size="compact" readSymbol={read} />);
    expect(photo(compact.container)).toHaveAttribute("src", "/api/v1/news/covers/dois?size=thumb");
  });

  it.each(["feature", "compact"] as const)("sem capa e com a foto que falha, fica a capa do Prumo (%s)", (size) => {
    const { container } = renderWithProviders(<NewsCard item={cited()} size={size} readSymbol={read} />);
    const image = photo(container);
    if (image) fireEvent.error(image);
    expect(photo(container)).toBeNull();
    // O logo do papel citado pende do fio, e nada disso é dito a quem ouve a tela.
    const cover = container.querySelector(".news-cover");
    expect(cover).toHaveAttribute("aria-hidden", "true");
    expect(cover?.querySelectorAll(".asset-icon")).toHaveLength(size === "feature" ? 2 : 1);
    expect(cover?.querySelector(".news-cover__plumb")).not.toBeNull();
  });

  it("sem papel citado, a capa leva as iniciais do veículo; sem veículo, só o prumo", () => {
    const { container, unmount } = renderWithProviders(<NewsCard item={newsItem(2, "Sem papel", "Diário Fictício", [], "sem")} size="feature" readSymbol={read} />);
    expect(container.querySelector(".news-cover__monogram")).toHaveTextContent("DF");
    unmount();
    const particle = renderWithProviders(<NewsCard item={newsItem(2, "Outra", "Gazeta de Mentira", [], "outra")} size="compact" readSymbol={read} />);
    expect(particle.container.querySelector(".news-cover__monogram")).toHaveTextContent("GM");
    particle.unmount();
    const bare = renderWithProviders(<NewsCard item={newsItem(2, "Sem nada", null, [], "nada")} size="feature" readSymbol={read} />).container;
    expect(bare.querySelector(".news-cover__monogram")).toBeNull();
    expect(bare.querySelector(".news-cover__plumb")).not.toBeNull();
  });

  it("título e endereço são texto de fora: sem HTML, e link só para https", () => {
    const hostile = { ...newsItem(2, "<img src=x onerror=alert(1)> Manchete", "Folha", [], "x"), url: "javascript:alert(1)" };
    const { container } = renderWithProviders(<NewsCard item={hostile} size="compact" />);
    expect(screen.getByText("<img src=x onerror=alert(1)> Manchete")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
    expect(container.querySelector("img")).toBeNull();
  });
});
