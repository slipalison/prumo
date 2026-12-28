import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fakePageScroll, type PageScroll } from "../test/pageScroll";
import { arrive, followHistory, isReturning, replaceHash, resetHistoryEntry } from "./historyEntry";

/*
 * O histórico do navegador, andado à mão: cada entrada tem o estado e o
 * endereço dela, e andar avisa com `popstate` e, se o endereço muda, `hashchange`.
 */
type Stop = { hash: string; state: unknown };
let stops: Stop[] = [];
let here = 0;

function move(to: number, isNewPlace: boolean): void {
  const from = window.location.hash;
  const stop = stops[to] as Stop;
  here = to;
  window.history.pushState(stop.state, "", stop.hash);
  window.dispatchEvent(new PopStateEvent("popstate"));
  if (stop.hash === from) return;
  window.dispatchEvent(new HashChangeEvent("hashchange"));
  arrive(isNewPlace);
}

/** O estado e o endereço que a tela deixou na entrada antes de sair. */
function leave(): void {
  stops[here] = { hash: window.location.hash, state: window.history.state };
}

function go(hash: string, isNewPlace = true): void {
  leave();
  stops = [...stops.slice(0, here + 1), { hash, state: null }];
  move(here + 1, isNewPlace);
}

function back(isNewPlace = true): void {
  leave();
  move(here - 1, isNewPlace);
}

let page: PageScroll;
let stop: () => void;

beforeEach(() => {
  vi.useFakeTimers();
  page = fakePageScroll(3000);
  window.history.pushState(null, "", "#/carteira");
  stops = [{ hash: "#/carteira", state: null }];
  here = 0;
  stop = followHistory();
  arrive(false);
});

afterEach(() => {
  stop();
  page.restore();
  resetHistoryEntry();
  vi.useRealTimers();
});

const wheel = (deltaY: number, deltaX = 0) => new WheelEvent("wheel", { deltaY, deltaX });

describe("O ponto da página em cada entrada do histórico", () => {
  it("abrir o app não mexe na rolagem; a tela nova abre do topo, sem animação", () => {
    expect(page.asked()).toEqual([]);
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    expect(page.asked()).toEqual([{ top: 0, left: 0, behavior: "instant" }]);
    expect(isReturning()).toBe(false);
  });

  it("o Voltar devolve o ponto de antes na hora em que a tela monta; o Avançar, o da tela de que se voltou", () => {
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    page.scrollBy(400);
    back();
    expect(window.scrollY).toBe(1500);
    expect(isReturning()).toBe(true);
    expect(page.asked().every(({ behavior }) => behavior === "instant")).toBe(true);
    leave();
    move(here + 1, true);
    expect(window.scrollY).toBe(400);
  });

  it("espera a página ter altura, no topo, e acompanha o que ainda cresce acima do ponto", () => {
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    page.scrollBy(600);
    page.resize(900);
    back();
    expect(window.scrollY).toBe(0);
    page.resize(1100);
    expect(window.scrollY).toBe(0);
    page.resize(3000);
    expect(window.scrollY).toBe(1500);
    // O esqueleto sai antes de a seção entrar: a página encurta e volta.
    page.resize(1200);
    expect(window.scrollY).toBe(400);
    page.resize(3200);
    expect(window.scrollY).toBe(1500);
  });

  it("quem rolou enquanto o dado não chegava não é puxado", () => {
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    page.resize(1000);
    back();
    page.scrollBy(120, wheel(120));
    page.resize(3000);
    expect(window.scrollY).toBe(120);
  });

  it("rolar sem gesto que o navegador conte (a barra de rolagem) também para; o deslize de lado do trackpad, não", () => {
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    page.resize(1000);
    back();
    page.scrollBy(90);
    page.resize(3000);
    expect(window.scrollY).toBe(90);

    page.scrollBy(1500);
    go("#/mercado/ativo/HGLG11");
    page.resize(1000);
    back();
    window.dispatchEvent(wheel(2, -40));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Alt", altKey: true }));
    page.resize(3000);
    expect(window.scrollY).toBe(1500);
  });

  it("depois de 4 s, ninguém é puxado; o ponto que não coube continua sendo o da entrada enquanto se espera", () => {
    page.scrollBy(1500);
    go("#/mercado/ativo/KNRI11");
    page.resize(1000);
    back();
    // Saiu antes de a lista chegar e voltou de novo: ainda é o ponto de antes.
    go("#/renda");
    back();
    page.resize(3000);
    expect(window.scrollY).toBe(1500);

    go("#/agenda");
    page.resize(1000);
    back();
    vi.advanceTimersByTime(4000);
    page.resize(3000);
    expect(window.scrollY).toBe(0);
  });

  it("a página que encurtou um pouco devolve o fim dela, e não o topo", () => {
    page.scrollBy(2200);
    go("#/mercado/ativo/KNRI11");
    page.resize(2900);
    back();
    expect(window.scrollY).toBe(2100);
  });

  it("trocar o endereço da tela mantém o ponto da entrada; o recorte novo na mesma tela não mexe na rolagem", () => {
    page.scrollBy(1500);
    replaceHash("#/carteira?ativo=KNRI11&aba=nota");
    arrive(false);
    expect(page.asked()).toEqual([]);
    go("#/mercado/ativo/KNRI11");
    back();
    expect(window.location.hash).toBe("#/carteira?ativo=KNRI11&aba=nota");
    expect(window.scrollY).toBe(1500);

    go("#/carteira?ativo=HGLG11", false);
    expect(window.scrollY).toBe(1500);
  });

  it("duas entradas com o mesmo endereço: o Voltar vale na hora, e não no próximo desenho da tela", () => {
    page.scrollBy(1500);
    go("#/carteira?ativo=HGLG11", false);
    replaceHash("#/carteira");
    page.scrollBy(700);
    back(false);
    expect(window.scrollY).toBe(1500);
    // A pessoa rola, e um preço novo desenha a tela de novo.
    page.scrollBy(200, wheel(-1300));
    arrive(false);
    expect(window.scrollY).toBe(200);
  });

  it("recarregar devolve o ponto; sem armazenamento, ou com texto que não é nosso, abre do topo", () => {
    page.scrollBy(1500);
    window.dispatchEvent(new Event("pagehide"));
    const reload = () => {
      resetHistoryEntry();
      page.scrollBy(0);
      arrive(false);
    };
    reload();
    expect(window.scrollY).toBe(1500);
    window.sessionStorage.setItem("prumo.scroll.v1", "{");
    reload();
    expect(window.scrollY).toBe(0);
    expect(isReturning()).toBe(false);
  });

  it("guarda só as cinquenta entradas mais novas", () => {
    for (let index = 0; index < 60; index += 1) go(`#/mercado/ativo/PAPA${index}`);
    window.dispatchEvent(new Event("pagehide"));
    expect(JSON.parse(window.sessionStorage.getItem("prumo.scroll.v1") ?? "[]")).toHaveLength(50);
  });
});
