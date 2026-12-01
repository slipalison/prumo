import { render, screen } from "@testing-library/react";
import { StrictMode } from "react";
import { describe, expect, it } from "vitest";
import { TermText } from "./TermText";

describe("TermText", () => {
  it("marca só a sigla no meio da frase, e a frase continua inteira", () => {
    const { container } = render(<TermText>do valor em FIIs vem de fundos com P/VP de até 1,10</TermText>);
    expect(screen.getByRole("button", { name: "FIIs" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "P/VP" })).toBeInTheDocument();
    expect(container).toHaveTextContent("do valor em FIIs vem de fundos com P/VP de até 1,10");
  });

  it("pega o jargão de mais de uma palavra, com a pontuação da frase fora do termo", () => {
    const { container } = render(<TermText>com dívida líquida, até 3 vezes o EBITDA.</TermText>);
    expect(screen.getByRole("button", { name: "dívida líquida" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "EBITDA" })).toBeInTheDocument();
    expect(container).toHaveTextContent("com dívida líquida, até 3 vezes o EBITDA.");
  });

  it("não marca palavra comum nem sigla no meio de outra palavra", () => {
    render(<TermText>a nota da classe, com PMT e DYNAMO</TermText>);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("o termo leva a marca só na primeira vez em que o bloco o apresenta", () => {
    const seen = new Set<string>();
    render(
      <>
        <TermText seen={seen}>ROE de 10% ou mais</TermText>
        <TermText seen={seen}>lucro e ROE positivos</TermText>
      </>,
    );
    expect(screen.getAllByRole("button", { name: "ROE" })).toHaveLength(1);
    expect(seen.has("roe")).toBe(true);
  });

  it("quem marcou o termo continua marcando quando a frase é desenhada de novo", () => {
    // O `StrictMode` desenha cada componente duas vezes, e o bloco pode guardar
    // o conjunto entre desenhos: a marca não pode sumir no segundo.
    const seen = new Set<string>();
    const view = (
      <StrictMode>
        <TermText seen={seen}>ROE de 10% ou mais</TermText>
        <TermText seen={seen}>lucro e ROE positivos</TermText>
      </StrictMode>
    );
    const { rerender } = render(view);
    expect(screen.getAllByRole("button", { name: "ROE" })).toHaveLength(1);
    rerender(view);
    expect(screen.getAllByRole("button", { name: "ROE" })).toHaveLength(1);
  });

  it("aceita os pedaços já calculados por quem monta o bloco", () => {
    render(<TermText pieces={["lucro e ", { id: "roe", text: "ROE" }, " positivos"]} />);
    expect(screen.getByRole("button", { name: "ROE" })).toBeInTheDocument();
  });

  it("a pontuação colada no termo vai com ele para a linha de baixo (cola sem quebra)", () => {
    const { container } = render(<TermText>com dívida líquida, até 3 vezes o EBITDA.</TermText>);
    const glues = [...container.querySelectorAll(".term-glue")];
    expect(glues.map((glue) => glue.textContent)).toEqual(["dívida líquida,", "EBITDA."]);
    // A frase não perde nem repete caractere.
    expect(container).toHaveTextContent("com dívida líquida, até 3 vezes o EBITDA.");
    expect(container.textContent).toBe("com dívida líquida, até 3 vezes o EBITDA.");
  });
});
