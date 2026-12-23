import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useCallback, useRef } from "react";
import { describe, expect, it } from "vitest";
import { useShowMore } from "../lib/useShowMore";
import { ShowMore } from "./ShowMore";

type ListProps = Readonly<{ total: number; step?: number; resetKey?: string }>;

function List({ total, step = 30, resetKey = "a" }: ListProps) {
  const list = useRef<HTMLUListElement>(null);
  const focusItem = useCallback((index: number) => list.current?.querySelectorAll("button")[index]?.focus(), []);
  const control = useShowMore({ total, step, resetKey, focusItem });
  return (
    <>
      <ul ref={list}>
        {Array.from({ length: control.shown }, (_, index) => (
          <li key={index}>
            <button type="button">item {index + 1}</button>
          </li>
        ))}
      </ul>
      <ShowMore control={control} />
    </>
  );
}

const items = () => screen.queryAllByRole("listitem").length;

describe("a lista comprida", () => {
  it("mostra o primeiro trecho, a conta do que falta e, no fim, um botão só", async () => {
    const user = userEvent.setup();
    render(<List total={75} />);
    expect(items()).toBe(30);
    await user.click(screen.getByRole("button", { name: "Mostrar mais 30 · faltam 45" }));
    expect(items()).toBe(60);
    // O último trecho: o que falta é o que o botão mostra, e "todos" diria o mesmo.
    expect(screen.queryByRole("button", { name: "Mostrar todos" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Mostrar mais 15" }));
    expect(items()).toBe(75);
    expect(screen.queryByRole("button", { name: /^Mostrar/ })).not.toBeInTheDocument();
  });

  it("o foco vai para o primeiro item novo, nos dois botões", async () => {
    const user = userEvent.setup();
    render(<List total={325} />);
    await user.click(screen.getByRole("button", { name: "Mostrar mais 30 · faltam 295" }));
    expect(screen.getByRole("button", { name: "item 31" })).toHaveFocus();
    await user.click(screen.getByRole("button", { name: "Mostrar todos" }));
    expect(items()).toBe(325);
    expect(screen.getByRole("button", { name: "item 61" })).toHaveFocus();
  });

  it("outra lista volta ao começo, sem roubar o foco, e a de antes também recomeça", async () => {
    const user = userEvent.setup();
    const { rerender } = render(<List total={325} />);
    await user.click(screen.getByRole("button", { name: "Mostrar todos" }));
    rerender(<List total={325} resetKey="b" />);
    expect(items()).toBe(30);
    expect(document.body).toHaveFocus();
    rerender(<List total={325} />);
    expect(items()).toBe(30);
  });

  it("cabe tudo: sem pé; e a lista que encolheu mostra o que tem", () => {
    const { rerender } = render(<List total={30} />);
    expect(items()).toBe(30);
    expect(screen.queryByRole("button", { name: /^Mostrar/ })).not.toBeInTheDocument();
    rerender(<List total={0} />);
    expect(items()).toBe(0);
    rerender(<List total={40} step={15} />);
    expect(screen.getByRole("button", { name: "Mostrar mais 15 · faltam 25" })).toBeInTheDocument();
  });
});
