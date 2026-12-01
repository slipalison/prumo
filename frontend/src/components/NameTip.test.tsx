import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PrivacyProvider } from "./PrivacyProvider";
import { PrivacyToggle } from "./PrivacyToggle";
import { ThemeToggle } from "./ThemeToggle";

/** O balão é `aria-hidden`: o nome do botão continua o dele. Acha-se pelo texto. */
const tip = (text: string) => screen.getByText(text, { selector: ".name-tip__bubble" });
const shown = (text: string) => tip(text).hasAttribute("data-shown");

describe("o nome à vista do olho e do tema", () => {
  beforeEach(() => {
    window.localStorage.clear();
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });
  afterEach(() => vi.useRealTimers());

  function setup() {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    render(
      <PrivacyProvider>
        <PrivacyToggle />
        <ThemeToggle />
      </PrivacyProvider>,
    );
    return user;
  }

  it("abre ao passar o ponteiro e fecha ao sair, sem mexer no nome acessível do botão", async () => {
    const user = setup();
    const eye = screen.getByRole("button", { name: "Ocultar valores" });
    expect(shown("Ocultar valores")).toBe(false);
    await user.hover(eye);
    expect(shown("Ocultar valores")).toBe(true);
    await user.unhover(eye);
    expect(shown("Ocultar valores")).toBe(false);
    expect(tip("Ocultar valores")).toHaveAttribute("aria-hidden", "true");
  });

  it("abre ao chegar com o teclado e fecha com Esc", async () => {
    const user = setup();
    await user.tab();
    expect(screen.getByRole("button", { name: "Ocultar valores" })).toHaveFocus();
    expect(shown("Ocultar valores")).toBe(true);
    await user.keyboard("{Escape}");
    expect(shown("Ocultar valores")).toBe(false);
  });

  it("no toque, mostra o nome com o estado novo por um instante e some sozinho", async () => {
    const user = setup();
    await user.click(screen.getByRole("button", { name: "Ocultar valores" }));
    // O olho agora está fechado: o nome diz o estado e o que o toque faz.
    expect(shown("Valores ocultos · mostrar")).toBe(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2300);
    });
    expect(shown("Valores ocultos · mostrar")).toBe(false);
  });

  it("o tema diz qual é e que o toque troca", async () => {
    const user = setup();
    expect(tip("Tema escuro · trocar")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Tema escuro/ }));
    expect(shown("Tema claro · trocar")).toBe(true);
  });
});
