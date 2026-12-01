import { act, screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { renderScopedApp } from "../../test/render";
import {
  firstPortfolio,
  FIRST_PORTFOLIO_ID,
  getScopeState,
  PORTFOLIO_LIMIT,
  secondPortfolio,
  SECOND_PORTFOLIO_ID,
  SELF_TAXPAYER_ID,
  useTwoPortfolios,
} from "../../test/scope";
import { server } from "../../test/server";

const rows = () => within(screen.getByRole("region", { name: "Suas carteiras" })).getAllByRole("listitem");
const taxOf = (name: string) => screen.getByRole("combobox", { name: `IR de ${name}` });
const switcher = () => screen.getByRole("button", { name: /Trocar de carteira/ });

async function openSettings() {
  const view = renderScopedApp("ajustes/carteiras");
  expect(await screen.findByRole("heading", { name: "Gerenciar carteiras", level: 1 })).toBeInTheDocument();
  return view;
}

describe("Ajustes › Carteiras", () => {
  it("\"Suas carteiras\" vem primeiro; titulares e corretoras vêm depois, menores, cada um com o para quê", async () => {
    await openSettings();
    const main = screen.getByRole("region", { name: "Suas carteiras" });
    expect(within(main).getByRole("heading", { level: 2, name: "Suas carteiras" })).toBeInTheDocument();
    const rare = screen.getByRole("region", { name: "Imposto de renda e importação da B3" });
    expect(main.compareDocumentPosition(rare) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const taxpayers = within(rare).getByRole("region", { name: "Titulares do IR" });
    expect(within(taxpayers).getByRole("heading", { level: 3, name: "Titulares do IR" })).toBeInTheDocument();
    expect(taxpayers).toHaveAccessibleDescription(/^Para a carteira de outro CPF/);
    const brokers = within(rare).getByRole("region", { name: "Corretoras na importação da B3" });
    expect(within(brokers).getByRole("heading", { level: 3 })).toBeInTheDocument();
    expect(brokers).toHaveAccessibleDescription(/^Para as linhas de cada corretora irem direto para a carteira certa/);
  });

  it("cria a 2ª carteira: o seletor aparece, troca para ela e \"Todas\" soma as duas", async () => {
    const { user } = await openSettings();
    expect(screen.getByText(/Uma carteira por enquanto/)).toBeInTheDocument();
    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toHaveTextContent("Não se arquiva");
    expect(screen.queryByRole("button", { name: /Trocar de carteira/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Nova carteira/ }));
    const input = screen.getByRole("textbox", { name: "Nome da carteira nova" });
    expect(input).toHaveFocus();
    // Nome repetido: o servidor recusa (409) e o formulário diz por quê.
    await user.type(input, "Minha carteira");
    await user.click(screen.getByRole("button", { name: "Criar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Já existe uma carteira com esse nome.");
    await user.clear(input);
    await user.type(input, "  Viagem ");
    await user.click(screen.getByRole("button", { name: "Criar" }));
    expect(await screen.findByText("Carteira Viagem criada.")).toBeInTheDocument();
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(getScopeState().portfolios.find((p) => p.name === "Viagem")).toMatchObject({
      position: 2,
      taxpayer_id: SELF_TAXPAYER_ID,
      archived: false,
    });

    // Duas carteiras: o seletor aparece; trocar para a nova abre ela, vazia.
    await user.click(await screen.findByRole("button", { name: "Carteira: Minha carteira. Trocar de carteira" }));
    await user.click(screen.getByRole("menuitemradio", { name: "Viagem" }));
    await waitFor(() => expect(switcher()).toHaveAccessibleName("Carteira: Viagem. Trocar de carteira"));
    act(() => {
      window.location.hash = "#/carteira";
    });
    expect(await screen.findByRole("heading", { name: "A carteira está na meta?" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /ITSA4/ })).not.toBeInTheDocument();

    // "Todas": a soma das duas, só de leitura.
    await user.click(switcher());
    await user.click(screen.getByRole("menuitemradio", { name: "Todas" }));
    expect(await screen.findByRole("heading", { name: "Como está a soma das carteiras?" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: /ITSA4/ })).toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent("Em Todas você vê a soma das 2 carteiras");
  });

  it("no limite de 20 carteiras, Nova carteira diz o limite em vez de criar", async () => {
    getScopeState().portfolios = [
      firstPortfolio(),
      ...Array.from({ length: PORTFOLIO_LIMIT - 1 }, (_, index) =>
        secondPortfolio(`Carteira ${index + 2}`, {
          id: `66666666-6666-4666-8666-${String(index).padStart(12, "0")}`,
          position: index + 2,
          archived: index > 10,
        }),
      ),
    ];
    await openSettings();
    const create = screen.getByRole("button", { name: /Nova carteira/ });
    expect(create).toHaveAttribute("aria-disabled", "true");
    expect(create).toHaveAccessibleDescription("Você chegou a 20 carteiras, o máximo do Prumo (as arquivadas contam).");
    expect(screen.queryByText(/próxima versão/)).not.toBeInTheDocument();
  });

  it("renomeia, reordena, arquiva e reativa; a arquivada sai do seletor e pode voltar", async () => {
    useTwoPortfolios();
    const { user } = await openSettings();
    expect(screen.getByText(/2 carteiras ativas/)).toBeInTheDocument();
    expect(screen.queryByText(/próxima versão/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Renomear Reserva" }));
    const field = screen.getByRole("textbox", { name: "Novo nome de Reserva" });
    expect(field).toHaveFocus();
    await user.clear(field);
    await user.type(field, "Reserva de emergência");
    await user.click(screen.getByRole("button", { name: "Salvar o nome" }));
    expect(await screen.findByText("Carteira renomeada para Reserva de emergência.")).toBeInTheDocument();
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.name).toBe("Reserva de emergência");
    // O seletor já mostra o nome novo.
    await user.click(switcher());
    expect(await screen.findByRole("menuitemradio", { name: "Reserva de emergência" })).toBeInTheDocument();
    await user.keyboard("{Escape}");

    // Nome repetido: o servidor recusa (409), a linha diz por quê e continua aberta.
    await user.click(screen.getByRole("button", { name: "Renomear Reserva de emergência" }));
    const again = screen.getByRole("textbox", { name: "Novo nome de Reserva de emergência" });
    await user.clear(again);
    await user.type(again, "Minha carteira");
    await user.click(screen.getByRole("button", { name: "Salvar o nome" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Já existe uma carteira com esse nome.");
    await user.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(screen.getByRole("button", { name: "Subir Minha carteira na ordem" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Subir Reserva de emergência na ordem" }));
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Reserva de emergência"));
    expect(getScopeState().portfolios.find((p) => p.first)?.position).toBe(2);
    await user.click(screen.getByRole("button", { name: "Descer Reserva de emergência na ordem" }));
    await waitFor(() => expect(rows()[0]).toHaveTextContent("Minha carteira"));

    await user.click(within(rows()[1] as HTMLElement).getByRole("button", { name: "Arquivar" }));
    const archived = await screen.findByRole("region", { name: "Carteiras arquivadas" });
    expect(archived).toHaveTextContent("Reserva de emergência");
    expect(await screen.findByText("Reserva de emergência arquivada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("button", { name: /Trocar de carteira/ })).not.toBeInTheDocument());
    await user.click(within(archived).getByRole("button", { name: "Reativar" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Carteiras arquivadas" })).not.toBeInTheDocument());
    expect(switcher()).toBeInTheDocument();
  });

  it("muda o IR da carteira, inclusive para outro titular, que passa a ter a carteira", async () => {
    useTwoPortfolios();
    const { user } = await openSettings();
    await waitFor(() => expect(taxOf("Reserva")).toHaveValue(SELF_TAXPAYER_ID));

    await user.selectOptions(taxOf("Reserva"), "Fora do IR");
    expect(await screen.findByText("Reserva: fora do IR.")).toBeInTheDocument();
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.taxpayer_id).toBeNull();

    const panel = screen.getByRole("region", { name: "Titulares do IR" });
    await user.type(within(panel).getByRole("textbox", { name: "Novo titular" }), "Ana");
    await user.click(within(panel).getByRole("button", { name: "Incluir" }));
    expect(await within(panel).findByText("Ana")).toBeInTheDocument();
    expect(within(panel).getByText(/apura à parte · sem carteira/)).toBeInTheDocument();

    await user.selectOptions(taxOf("Reserva"), "IR de Ana (à parte)");
    expect(await screen.findByText("Reserva: IR de Ana, à parte.")).toBeInTheDocument();
    const ana = getScopeState().taxpayers.find((t) => t.name === "Ana");
    expect(getScopeState().portfolios.find((p) => p.id === SECOND_PORTFOLIO_ID)?.taxpayer_id).toBe(ana?.id);
    expect(await within(panel).findByText(/apura à parte · 1 carteira/)).toBeInTheDocument();
    expect(within(panel).getByText(/você · 1 carteira/)).toBeInTheDocument();
    await user.selectOptions(taxOf("Minha carteira"), "Conta no meu IR");
    expect(await screen.findByText("Minha carteira: conta no seu IR.")).toBeInTheDocument();
  });

  it("renomeia e tira titulares, com a frase de cada recusa", async () => {
    useTwoPortfolios();
    getScopeState().taxpayers.push({ id: "55555555-5555-4555-8555-000000000077", name: "Ana", is_self: false });
    const { user } = await openSettings();
    const panel = screen.getByRole("region", { name: "Titulares do IR" });
    expect(await within(panel).findByText(/você · 2 carteiras/)).toBeInTheDocument();
    expect(within(panel).queryByRole("button", { name: "Tirar o titular Eu" })).not.toBeInTheDocument();

    await user.click(within(panel).getByRole("button", { name: "Renomear o titular Ana" }));
    const field = within(panel).getByRole("textbox", { name: "Novo nome de Ana" });
    expect(field).toHaveFocus();
    await user.clear(field);
    await user.type(field, "Eu");
    await user.click(within(panel).getByRole("button", { name: "Salvar o nome do titular" }));
    expect(await within(panel).findByRole("alert")).toHaveTextContent("Já existe um titular com esse nome.");
    await user.clear(field);
    await user.type(field, "Ana Maria");
    await user.click(within(panel).getByRole("button", { name: "Salvar o nome do titular" }));
    expect(await screen.findByText("Titular renomeado para Ana Maria.")).toBeInTheDocument();

    // Com carteira, não sai.
    getScopeState().portfolios[1] = { ...secondPortfolio(), taxpayer_id: "55555555-5555-4555-8555-000000000077" };
    await user.click(within(panel).getByRole("button", { name: "Tirar o titular Ana Maria" }));
    expect(await screen.findByText(/Esse titular ainda tem carteira/)).toBeInTheDocument();
    getScopeState().portfolios[1] = secondPortfolio();
    await user.click(within(panel).getByRole("button", { name: "Tirar o titular Ana Maria" }));
    expect(await screen.findByText("Titular Ana Maria tirado.")).toBeInTheDocument();
    await waitFor(() => expect(within(panel).queryByText("Ana Maria")).not.toBeInTheDocument());
  });

  it("liga cada corretora da B3 a uma carteira, ou deixa a importação perguntar", async () => {
    useTwoPortfolios({ institutions: [{ institution: "corretora exemplo s/a", portfolio_id: FIRST_PORTFOLIO_ID }] });
    const { user } = await openSettings();
    const panel = screen.getByRole("region", { name: "Corretoras na importação da B3" });
    const existing = await within(panel).findByRole("combobox", { name: "corretora exemplo s/a" });
    expect(existing).toHaveValue(FIRST_PORTFOLIO_ID);
    await user.selectOptions(existing, "Reserva");
    expect(await screen.findByText("corretora exemplo s/a ligada.")).toBeInTheDocument();
    expect(getScopeState().institutions[0]?.portfolio_id).toBe(SECOND_PORTFOLIO_ID);
    await user.selectOptions(within(panel).getByRole("combobox", { name: "corretora exemplo s/a" }), "Perguntar na prévia");
    expect(await screen.findByText("corretora exemplo s/a: a importação pergunta.")).toBeInTheDocument();
    expect(getScopeState().institutions).toHaveLength(0);

    await user.type(within(panel).getByRole("textbox", { name: "Corretora (como vem na planilha)" }), "BANCO FICTÍCIO");
    await user.selectOptions(within(panel).getByRole("combobox", { name: "Carteira da corretora" }), "Reserva");
    await user.click(within(panel).getByRole("button", { name: "Ligar" }));
    expect(await screen.findByText("BANCO FICTÍCIO ligada a Reserva.")).toBeInTheDocument();
    // O servidor grava pela chave: sem acento nem caixa.
    expect(getScopeState().institutions).toEqual([{ institution: "banco ficticio", portfolio_id: SECOND_PORTFOLIO_ID }]);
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
