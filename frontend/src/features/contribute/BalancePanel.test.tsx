import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { samplePlan } from "../../test/fixtures";
import { renderWithProviders } from "../../test/render";
import { BalancePanel } from "./BalancePanel";

/** O painel do plano já na rosca (a visão lembrada), com o relógio na mão do teste. */
function renderDonut() {
  window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}aportar.classes`, "donut");
  const plan = samplePlan();
  renderWithProviders(<BalancePanel classes={plan.classes} totalBefore={plan.total_before} totalAfter={plan.total_after} mode="plan" planKey={plan} />);
  const compare = screen.getByRole("group", { name: "Comparar" });
  const pressed = () => within(compare).getAllByRole("button").find((b) => b.getAttribute("aria-pressed") === "true")?.textContent;
  const choose = (label: string) => fireEvent.click(within(compare).getByRole("button", { name: label }));
  return { pressed, choose };
}

describe("a rosca do plano: Antes e Depois", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
    window.localStorage.clear();
  });

  it("nasce no antes e escorrega sozinha para o depois", async () => {
    const { pressed } = renderDonut();
    expect(pressed()).toBe("Antes");
    expect(screen.getByRole("heading", { name: /da carteira hoje$/ })).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(400));
    expect(pressed()).toBe("Depois");
    expect(screen.getByRole("heading", { name: /da carteira depois do aporte$/ })).toBeInTheDocument();
  });

  it("a escolha da pessoa vence o escorregão: quem toca no Antes antes dos 400 ms fica no Antes", async () => {
    const { pressed, choose } = renderDonut();
    choose("Depois");
    choose("Antes");
    // O escorregão, que ainda não tinha acontecido, não desfaz a escolha.
    await act(() => vi.advanceTimersByTimeAsync(1000));
    expect(pressed()).toBe("Antes");
    expect(screen.getByRole("heading", { name: /da carteira hoje$/ })).toBeInTheDocument();
  });
});
