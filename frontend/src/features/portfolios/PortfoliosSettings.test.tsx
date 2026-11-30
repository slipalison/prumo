import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { renderScopedApp } from "../../test/render";
import {
  firstPortfolio,
  FIRST_PORTFOLIO_ID,
  getScopeState,
  secondPortfolio,
  SECOND_PORTFOLIO_ID,
  SELF_TAXPAYER_ID,
  useTwoPortfolios,
} from "../../test/scope";
import { server } from "../../test/server";

const rows = () => within(screen.getByRole("region", { name: "Suas carteiras" })).getAllByRole("listitem");

async function openSettings() {
  const view = renderScopedApp("ajustes/carteiras");
  expect(await screen.findByRole("heading", { name: "Carteiras", level: 1 })).toBeInTheDocument();
  return view;
}

describe("Ajustes › Carteiras", () => {
  it("com uma carteira, diz como o seletor aparece; Nova carteira avisa que a criação chega em seguida", async () => {
    await openSettings();
    expect(screen.getByText(/Uma carteira por enquanto/)).toBeInTheDocument();
    const create = screen.getByRole("button", { name: /Nova carteira/ });
    expect(create).toHaveAttribute("aria-disabled", "true");
    expect(create).toHaveAccessibleDescription("Criar outra carteira chega na próxima versão do Prumo.");
    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toHaveTextContent("Minha carteira");
    expect(rows()[0]).toHaveTextContent("Não se arquiva");
  });

  it("com o servidor pronto, cria a carteira e o seletor aparece", async () => {
    getScopeState().canCreate = true;
    const { user } = await openSettings();
    await user.click(screen.getByRole("button", { name: /Nova carteira/ }));
    const input = screen.getByRole("textbox", { name: "Nome da carteira nova" });
    expect(input).toHaveFocus();
    await user.type(input, "Viagem");
    await user.click(screen.getByRole("button", { name: "Criar" }));
    expect(await screen.findByText("Carteira Viagem criada.")).toBeInTheDocument();
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(screen.getByRole("button", { name: /Trocar de carteira/ })).toBeInTheDocument();
  });

  it("renomeia, reordena e arquiva; a arquivada sai do seletor e pode voltar", async () => {
    useTwoPortfolios();
    const { user } = await openSettings();
    expect(screen.getByText(/2 carteiras ativas/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Renomear Reserva" }));
    const field = screen.getByRole("textbox", { name: "Novo nome de Reserva" });
    expect(field).toHaveFocus();
    await user.clear(field);
    await user.type(field, "Reserva de emergência");
    await user.click(screen.getByRole("button", { name: "Salvar o nome" }));
    expect(await screen.findByText("Carteira renomeada para Reserva de emergência.")).toBeInTheDocument();
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.name).toBe("Reserva de emergência");

    // Nome repetido: o servidor recusa, a linha diz por quê e continua aberta.
    await user.click(screen.getByRole("button", { name: "Renomear Reserva de emergência" }));
    const again = screen.getByRole("textbox", { name: "Novo nome de Reserva de emergência" });
    await user.clear(again);
    await user.type(again, "Minha carteira");
    await user.click(screen.getByRole("button", { name: "Salvar o nome" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Ja existe uma carteira com esse nome.");
    await user.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(screen.getByRole("button", { name: "Subir Minha carteira na ordem" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Subir Reserva de emergência na ordem" }));
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Reserva de emergência"));
    await user.click(screen.getByRole("button", { name: "Descer Reserva de emergência na ordem" }));
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Minha carteira"));

    await user.click(within(rows()[1] as HTMLElement).getByRole("button", { name: "Arquivar" }));
    const archived = await screen.findByRole("region", { name: "Carteiras arquivadas" });
    expect(archived).toHaveTextContent("Reserva de emergência");
    // Uma carteira ativa: o seletor some.
    await waitFor(() => expect(screen.queryByRole("button", { name: /Trocar de carteira/ })).not.toBeInTheDocument());
    await user.click(within(archived).getByRole("button", { name: "Reativar" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Carteiras arquivadas" })).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: /Trocar de carteira/ })).toBeInTheDocument();
  });

  it("escolhe o IR de cada carteira e inclui um titular que apura à parte", async () => {
    useTwoPortfolios();
    const { user } = await openSettings();
    const taxOf = (name: string) => screen.getByRole("combobox", { name: `IR de ${name}` });
    await waitFor(() => expect(taxOf("Reserva")).toHaveValue(SELF_TAXPAYER_ID));

    await user.selectOptions(taxOf("Reserva"), "Fora do IR");
    expect(await screen.findByText("Reserva agora conta fora do IR.")).toBeInTheDocument();
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.taxpayer_id).toBeNull();

    const panel = screen.getByRole("region", { name: "Titulares do IR" });
    await user.type(within(panel).getByRole("textbox", { name: "Novo titular" }), "Ana");
    await user.click(within(panel).getByRole("button", { name: "Incluir" }));
    expect(await within(panel).findByText("Ana")).toBeInTheDocument();
    expect(within(panel).getByText("apura à parte")).toBeInTheDocument();

    await user.selectOptions(taxOf("Reserva"), "IR de Ana (à parte)");
    expect(await screen.findByText("Reserva agora conta no IR.")).toBeInTheDocument();
    const ana = getScopeState().taxpayers.find((t) => t.name === "Ana");
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.taxpayer_id).toBe(ana?.id);
  });

  it("liga cada corretora da B3 a uma carteira, ou deixa a importação perguntar", async () => {
    useTwoPortfolios({ institutions: [{ institution: "CORRETORA EXEMPLO S/A", portfolio_id: FIRST_PORTFOLIO_ID }] });
    const { user } = await openSettings();
    const panel = screen.getByRole("region", { name: "Importação da B3" });
    const existing = await within(panel).findByRole("combobox", { name: "CORRETORA EXEMPLO S/A" });
    expect(existing).toHaveValue(FIRST_PORTFOLIO_ID);
    await user.selectOptions(existing, "Perguntar na importação");
    expect(await screen.findByText("CORRETORA EXEMPLO S/A: a importação pergunta.")).toBeInTheDocument();
    expect(getScopeState().institutions[0]?.portfolio_id).toBeNull();

    await user.type(within(panel).getByRole("textbox", { name: "Corretora (como vem na planilha)" }), "BANCO FICTICIO");
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Carteira da corretora" }), "Reserva");
    await user.click(within(panel).getByRole("button", { name: "Ligar" }));
    expect(await screen.findByText("BANCO FICTICIO ligada a Reserva.")).toBeInTheDocument();
    expect(getScopeState().institutions.find((i) => i.institution === "BANCO FICTICIO")?.portfolio_id).toBe(SECOND_PORTFOLIO_ID);
  });

  it("sem as rotas novas no servidor, os painéis dizem que chegam em seguida", async () => {
    server.use(
      http.get("/api/v1/taxpayers", () => HttpResponse.json({ code: "not_found" }, { status: 404 })),
      http.get("/api/v1/imports/b3/institutions", () => HttpResponse.json({ code: "not_found" }, { status: 404 })),
    );
    getScopeState().portfolios = [firstPortfolio(), secondPortfolio("Reserva", { taxpayer_id: null })];
    await openSettings();
    expect(await screen.findByText(/Os titulares chegam com a próxima versão do servidor/)).toBeInTheDocument();
    expect(await screen.findByText(/As ligações chegam com a próxima versão do servidor/)).toBeInTheDocument();
    // Sem a lista de titulares, a linha diz o IR em texto.
    expect(rows()[0]).toHaveTextContent("Conta no IR");
    expect(rows()[1]).toHaveTextContent("Fora do IR");
  });

  it("erro de verdade nas listas aparece como erro", async () => {
    server.use(
      http.get("/api/v1/taxpayers", () => HttpResponse.json({ code: "internal" }, { status: 500 })),
      http.get("/api/v1/imports/b3/institutions", () => HttpResponse.json({ code: "internal" }, { status: 500 })),
    );
    await openSettings();
    await waitFor(() => expect(screen.getAllByRole("alert")).toHaveLength(2));
  });
});
