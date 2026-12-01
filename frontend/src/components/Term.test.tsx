import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { HOW_TO_READ_KEY } from "../lib/howToRead";
import { DataTable } from "./DataTable";
import { HowToRead, HowToReadToggle } from "./HowToRead";
import { StatStrip } from "./Layout";
import { Term } from "./Term";

describe("Term", () => {
  it("marca o termo e abre a explicação no clique: o que é e como ler", async () => {
    const user = userEvent.setup();
    render(<Term>P/VP</Term>);
    // O nome do gatilho é o próprio texto: quem procura "P/VP" continua achando.
    const trigger = screen.getByRole("button", { name: "P/VP" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
    await user.click(trigger);
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    const bubble = screen.getByRole("status");
    expect(bubble).toHaveTextContent("preço sobre valor patrimonial");
    expect(bubble).toHaveTextContent("O preço da cota ou da ação dividido pelo valor patrimonial de cada uma.");
    expect(bubble).toHaveTextContent("Como ler: Acima de 1, o mercado paga mais que o valor contábil");
  });

  it("abre no foco do teclado e fecha com Esc", async () => {
    const user = userEvent.setup();
    render(<Term id="pp">p.p.</Term>);
    await user.tab();
    expect(screen.getByRole("button", { name: "p.p." })).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent("pontos percentuais");
    await user.keyboard("{Escape}");
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("abre no ponteiro e fecha ao sair", async () => {
    const user = userEvent.setup();
    render(<Term>DY</Term>);
    await user.hover(screen.getByRole("button", { name: "DY" }));
    expect(screen.getByRole("status")).toHaveTextContent("dividend yield");
    await user.unhover(screen.getByRole("button", { name: "DY" }));
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("a chave vence o texto: o rótulo da tela pode ser outro", async () => {
    const user = userEvent.setup();
    render(<Term id="cotas">pelo método de cotas</Term>);
    await user.click(screen.getByRole("button", { name: "pelo método de cotas" }));
    expect(screen.getByRole("status")).toHaveTextContent("trata a carteira como um fundo");
  });

  it("rótulo com dois termos explica os dois, na ordem em que aparecem", async () => {
    const user = userEvent.setup();
    render(<Term>Volatilidade a.a.</Term>);
    await user.click(screen.getByRole("button", { name: "Volatilidade a.a." }));
    const cards = screen.getByRole("status").querySelectorAll(".term-card");
    expect([...cards].map((card) => card.querySelector("strong")?.textContent)).toEqual(["Volatilidade", "a.a."]);
  });

  it("texto que não cita termo nenhum sai como veio, sem botão", () => {
    render(
      <p>
        <Term>Quantidade</Term>
      </p>,
    );
    expect(screen.getByText("Quantidade").tagName).toBe("P");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("chave que não existe cai no texto", () => {
    render(<Term id="nada">DY</Term>);
    expect(screen.getByRole("button", { name: "DY" })).toBeInTheDocument();
  });
});

describe("Siglas nos componentes comuns", () => {
  it("StatStrip: o rótulo com sigla ganha a explicação; o que já tem ⓘ fica só com ele", async () => {
    const user = userEvent.setup();
    render(
      <StatStrip
        items={[
          { label: "DY 12 meses", value: "8,0%" },
          { label: "Volatilidade", value: "8,4%", info: "Desvio-padrão dos retornos diários." },
          { label: "Quantidade", value: "10" },
        ]}
      />,
    );
    await user.click(screen.getByRole("button", { name: "DY 12 meses" }));
    expect(screen.getByRole("button", { name: "DY 12 meses" }).closest("dt")).not.toBeNull();
    expect(screen.getAllByRole("status").some((bubble) => bubble.textContent?.includes("dividend yield"))).toBe(true);
    // O número com ⓘ próprio não ganha um segundo gatilho.
    expect(screen.queryByRole("button", { name: "Volatilidade" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sobre Volatilidade" })).toBeInTheDocument();
    expect(screen.getByText("Quantidade").tagName).toBe("DT");
  });

  it("DataTable: a coluna com sigla continua se chamando pela sigla, e o cabeçalho próprio não muda", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        caption="Indicadores"
        rows={[{ id: "a", pvp: "1,10", roe: "12%" }]}
        rowKey={(row) => row.id}
        columns={[
          { key: "id", label: "Ativo", rowHeader: true, cell: (row) => row.id },
          { key: "pvp", label: "P/VP", cell: (row) => row.pvp },
          { key: "roe", label: "ROE", header: <span>ROE do ano</span>, cell: (row) => row.roe },
        ]}
      />,
    );
    const table = screen.getByRole("table", { name: "Indicadores" });
    const header = within(table).getByRole("columnheader", { name: "P/VP" });
    await user.click(within(header).getByRole("button", { name: "P/VP" }));
    expect(within(header).getByRole("status")).toHaveTextContent("preço sobre valor patrimonial");
    // Empilhada (celular), o nome da coluna antes do valor continua sendo o texto puro.
    expect(within(table).getByText("1,10")).toHaveAttribute("data-label", "P/VP");
    expect(within(within(table).getByRole("columnheader", { name: "ROE do ano" })).queryByRole("button")).not.toBeInTheDocument();
    expect(within(within(table).getByRole("columnheader", { name: "Ativo" })).queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("HowToRead", () => {
  beforeEach(() => {
    window.localStorage.removeItem(HOW_TO_READ_KEY);
  });

  const block = (
    <>
      <HowToReadToggle />
      <HowToRead measures="O tamanho do sobe e desce." scale="Quanto maior, mais balança." yours="Oscilou 8,4% ao ano." />
    </>
  );

  it("três linhas, com o número da pessoa primeiro", () => {
    render(block);
    expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["O seu número", "O que mede", "Como ler"]);
    expect(screen.getAllByRole("definition").map((definition) => definition.textContent)).toEqual([
      "Oscilou 8,4% ao ano.",
      "O tamanho do sobe e desce.",
      "Quanto maior, mais balança.",
    ]);
    expect(screen.getByRole("button", { name: "Como ler" })).toHaveAttribute("aria-pressed", "true");
  });

  it("desligado, some o que é fixo e fica o que o número significa; a escolha é lembrada", async () => {
    const user = userEvent.setup();
    const { unmount } = render(block);
    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(screen.getByRole("button", { name: "Como ler" })).toHaveAttribute("aria-pressed", "false");
    expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["O seu número"]);
    expect(window.localStorage.getItem(HOW_TO_READ_KEY)).toBe("off");
    unmount();
    render(block);
    expect(screen.getAllByRole("term")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(screen.getAllByRole("term")).toHaveLength(3);
    expect(window.localStorage.getItem(HOW_TO_READ_KEY)).toBeNull();
  });

  it("sem o número da pessoa, desligado não sobra nada", async () => {
    const user = userEvent.setup();
    render(
      <>
        <HowToReadToggle />
        <HowToRead measures="O que mede." scale="Como ler." />
      </>,
    );
    expect(screen.getAllByRole("term").map((term) => term.textContent)).toEqual(["O que mede", "Como ler"]);
    await user.click(screen.getByRole("button", { name: "Como ler" }));
    expect(screen.queryByRole("term")).not.toBeInTheDocument();
  });
});
