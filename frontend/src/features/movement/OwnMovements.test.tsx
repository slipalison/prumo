import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { failMovement, setMovementScenario } from "../../test/movementHandlers";
import { offendingMovement } from "../../test/movementWords";
import { renderWithProviders } from "../../test/render";
import { OwnMovements } from "./OwnMovements";

const block = (name = "Fora do comum em 22/12") => screen.findByRole("region", { name });

describe("Fora do comum, na Carteira", () => {
  it("os três que mais se afastaram, com a leitura, e o resto a um toque", async () => {
    setMovementScenario("meus-oito");
    renderWithProviders(<OwnMovements />);
    const region = await block();
    const links = within(region).getAllByRole("listitem").map((item) => within(item).getByRole("link"));
    expect(links).toHaveLength(3);
    expect(links[0]).toHaveAttribute("href", expect.stringMatching(/^#\/mercado\/ativo\/\w+\?secao=movimento&pregao=2026-12-22$/));
    expect(within(region).getByRole("link", { name: /^Ver os \d+ em Movimentos$/ })).toHaveAttribute("href", "#/mercado/movimentos?meus=1&pregao=2026-12-22");
    expect(offendingMovement([region.textContent ?? ""])).toEqual([]);
  });

  it("nenhum: quantos foram olhados, no mesmo lugar", async () => {
    setMovementScenario("meus-nenhum");
    renderWithProviders(<OwnMovements />);
    expect(await block()).toHaveTextContent("Nenhum dos seus 9 ativos com leitura se mexeu fora do comum.");
  });

  it("calculando e com falha, o bloco fica e diz", async () => {
    setMovementScenario("primeiro-uso");
    const { unmount } = renderWithProviders(<OwnMovements />);
    await waitFor(() => expect(screen.getByRole("region")).toHaveTextContent("Calculando a primeira leitura."));
    unmount();
    failMovement({ portfolio: true });
    renderWithProviders(<OwnMovements />);
    await waitFor(() => expect(screen.getByRole("region")).toHaveTextContent("Não consegui ler os movimentos agora."));
    expect(screen.getByRole("link", { name: "Ver em Movimentos" })).toHaveAttribute("href", "#/mercado/movimentos");
  });
});
