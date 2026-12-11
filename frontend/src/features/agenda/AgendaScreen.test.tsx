import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MASK_BRL } from "../../lib/money";
import { HIDE_VALUES_KEY } from "../../lib/privacy";
import { agendaOf, failAgenda, ITSA, setAgenda, setUnusualIncome } from "../../test/agendaHandlers";
import { sampleRange } from "../../test/agendaDesignHandlers";
import { sampleSummary, serveIncomeEvents } from "../../test/incomeHandlers";
import { renderApp } from "../../test/render";
import { server } from "../../test/server";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { AGENDA_VIEW_KEY } from "./AgendaScreen";

const MONEY = /R\$\s*\d/;

/** O "hoje" dos testes da Agenda: o relógio daqui e o do servidor concordam. */
const TODAY = "2026-11-15";

async function openAgenda() {
  setAgenda((from, to) => sampleRange(from, to, TODAY), TODAY);
  const rendered = renderApp("agenda");
  await screen.findByRole("heading", { name: "O que vem para os seus ativos?" });
  await screen.findByText(/^Nos próximos 30 dias: /);
  return rendered;
}

const timeline = () => screen.getByRole("region", { name: "Próximos 30 dias" });

/** Os pedidos de `GET /agenda` de um teste, com a resposta vazia e o mesmo "hoje". */
function recordRequests(): { from: string; to: string }[] {
  const asked: { from: string; to: string }[] = [];
  server.use(
    http.get("/api/v1/agenda", ({ request }) => {
      const url = new URL(request.url);
      const range = { from: url.searchParams.get("from") ?? "", to: url.searchParams.get("to") ?? "" };
      asked.push(range);
      return HttpResponse.json(agendaOf(range.from, range.to, [], TODAY));
    }),
  );
  return asked;
}

describe("Agenda", () => {
  // Só a data é falsa: os timers (msw, user-event) seguem de verdade.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${TODAY}T15:00:00Z`) });
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("abre nos próximos 30 dias, com hoje no topo e o que passou do mês à vista, depois", async () => {
    await openAgenda();
    expect(screen.getAllByRole("link", { name: /Agenda/ }).length).toBeGreaterThan(0);
    const list = timeline();
    expect(list).toHaveAccessibleDescription("15 de novembro a 15 de dezembro de 2026");
    // A resposta do topo conta de hoje em diante, o dinheiro primeiro.
    const answer = document.querySelector(".page-header__summary") as HTMLElement;
    expect(answer.textContent).toMatch(/^Nos próximos 30 dias: 2 pagamentos \(R\$\s18,50\), 2 datas com, 1 provento fora do padrão e mais 4 eventos\.$/);
    // "datas com" ganha a explicação no lugar, uma vez (o chip e o selo não levam a marca).
    expect(within(answer).getAllByRole("button")).toHaveLength(1);
    expect(within(answer).getByRole("button", { name: "datas com" })).toBeInTheDocument();
    // O que passou do mês fica à vista, num bloco com título e a contagem, depois dos dias que vêm.
    const past = within(list).getByRole("region", { name: "Antes de hoje em novembro" });
    expect(past.closest("details")).toBeNull();
    expect(within(past).getByRole("heading", { level: 3, name: /Antes de hoje em novembro · 6 eventos/ })).toBeVisible();
    expect(within(past).getAllByRole("listitem").length).toBeGreaterThan(0);
    const today = within(list).getByText("hoje", { selector: ".agenda-day__today" });
    expect(today.compareDocumentPosition(past) & Node.DOCUMENT_POSITION_FOLLOWING).not.toBe(0);
    // Fora desse bloco, o primeiro dia é hoje, e os dias seguem pelo mês que vem.
    const days = within(list)
      .getAllByRole("heading", { level: 3 })
      .filter((heading) => !past.contains(heading));
    expect(days[0]).toHaveTextContent(/15 de nov.*hoje/i);
    expect(days).toHaveLength(10);
    expect(days.at(-1)).toHaveTextContent(/14 de dez/);
    expect(within(list).getByText("Nada hoje.")).toBeInTheDocument();
    // Provento: o líquido; "a definir" é estimado e diz que o pagamento não tem data.
    expect(within(list).getByText(/pagamento a definir/)).toBeInTheDocument();
    expect(within(list).getByText("~R$ 41,25")).toBeInTheDocument();
    // O corte marca a data com e o pagamento, e é um evento no dia do anúncio.
    expect(within(list).getAllByText("Corte de 25%").length).toBeGreaterThan(1);
    expect(
      within(list).getAllByText(/R\$\s0,075 por cota; habitual de R\$\s0,10 nos 12 meses e R\$\s0,098 em 5 anos/).length,
    ).toBeGreaterThan(0);
    // Documentos com o link do original, que abre em nova aba.
    const [fact] = within(list).getAllByRole("link", { name: /Abrir o documento: Fato relevante de ITSA4/ });
    expect(fact).toHaveAttribute("href", expect.stringMatching(/^https:\/\/www\.rad\.cvm\.gov\.br\//));
    expect(fact).toHaveAttribute("target", "_blank");
    expect(fact).toHaveAttribute("rel", "noopener noreferrer");
    expect(within(list).getAllByText(/ITR do trimestre até 30\/09\/2026/).length).toBeGreaterThan(0);
    expect(within(list).getAllByText(/AGO · Edital de Convocação/).length).toBeGreaterThan(0);
    expect(within(list).getAllByText("Finados").length).toBeGreaterThan(0);
    // O pagamento depois de hoje ainda é "a receber".
    expect(within(list).getAllByText(/A receber · data com/).length).toBeGreaterThan(0);
  });

  it("o selo de cada linha tem o ponto da cor do tipo e o nome escrito", async () => {
    await openAgenda();
    const [badge] = within(timeline()).getAllByText("Pagamento", { selector: ".agenda-type" });
    expect(badge).toHaveClass("agenda-type--income_payment");
    expect(badge?.querySelector(".agenda-type__dot")).toHaveAttribute("aria-hidden", "true");
  });

  it("sem nada depois de hoje, diz até quando olhou", async () => {
    setAgenda((from, to) => sampleRange(from, to, TODAY).filter((e) => e.date < TODAY), TODAY);
    const { user } = renderApp("agenda");
    expect(await screen.findByText("Nada mais até 15 de dezembro.")).toBeInTheDocument();
    expect(screen.getByText("Nada na agenda nos próximos 30 dias.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Fato relevante/ }));
    expect(screen.getByText("Nada mais até 15 de dezembro com esses filtros.")).toBeInTheDocument();
    expect(screen.getByText("Nada na agenda nos próximos 30 dias com esses filtros.")).toBeInTheDocument();
  });

  it("filtra por tipo de evento e mostra quantos há de cada", async () => {
    const { user } = await openAgenda();
    const types = screen.getByRole("group", { name: "Tipo de evento" });
    const facts = within(types).getByRole("button", { name: /Fato relevante/ });
    expect(facts).toHaveAttribute("aria-pressed", "true");
    // O chip conta o mesmo que a resposta do topo: de hoje em diante (6/12; o de 6/11 está no recolhido).
    expect(facts).toHaveTextContent("1");
    expect(within(types).getByRole("button", { name: /Data com/ })).toHaveTextContent("2");
    await user.click(facts);
    expect(facts).toHaveAttribute("aria-pressed", "false");
    expect(within(timeline()).queryByRole("link", { name: /Fato relevante de ITSA4/ })).toBeNull();
    expect(screen.getByText(/^Nos próximos 30 dias com esses filtros: /)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(facts).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).toBeNull();
  });

  it("filtra por classe e por ativo; o dia sem pregão fica", async () => {
    const { user } = await openAgenda();
    await user.selectOptions(screen.getByLabelText("Classe"), "br_stocks");
    expect(within(timeline()).queryByText(/MXRF11/)).toBeNull();
    expect(within(timeline()).getAllByText(/ITR do trimestre/).length).toBeGreaterThan(0);
    expect(within(timeline()).getAllByText("Finados").length).toBeGreaterThan(0);
    // O ativo só oferece os da classe escolhida.
    const asset = screen.getByLabelText("Ativo");
    expect(within(asset).queryByRole("option", { name: "MXRF11" })).toBeNull();
    await user.selectOptions(screen.getByLabelText("Classe"), "");
    await user.selectOptions(screen.getByLabelText("Ativo"), "a-mxrf");
    expect(within(timeline()).queryByText(/ITSA4/)).toBeNull();
    expect(within(timeline()).getAllByText(/MXRF11/).length).toBeGreaterThan(0);
  });

  it("mostra o mês em calendário e a lista do dia escolhido, e lembra a escolha", async () => {
    const { user, unmount } = await openAgenda();
    await user.click(screen.getByRole("button", { name: "Calendário" }));
    expect(window.localStorage.getItem(VIEW_CHOICE_PREFIX + AGENDA_VIEW_KEY)).toBe("calendar");
    const calendar = await screen.findByRole("region", { name: "Novembro de 2026" });
    expect(await screen.findByText(/^Em novembro de 2026: /)).toBeInTheDocument();
    const day10 = await within(calendar).findByRole("button", { name: /, 10 de .*: 1 evento: Data com/ });
    // Hoje (o 15) vem escolhido.
    const today = within(calendar).getByRole("button", { name: /\(hoje\)/ });
    expect(today).toHaveAttribute("aria-pressed", "true");
    await user.click(day10);
    expect(day10).toHaveAttribute("aria-pressed", "true");
    const panel = screen.getByRole("region", { name: /10 de novembro/i });
    expect(within(panel).getByText("Data com")).toBeInTheDocument();
    expect(within(panel).getByText(/data ex/)).toBeInTheDocument();
    // Dia sem evento.
    await user.click(within(calendar).getByRole("button", { name: /, 3 de .*nenhum evento/ }));
    expect(screen.getByText("Nada neste dia com esses filtros.")).toBeInTheDocument();
    // Dia sem pregão listra o quadrado e diz o motivo na lista.
    await user.click(within(calendar).getByRole("button", { name: /, 2 de .*Sem pregão/ }));
    expect(screen.getByText("Finados")).toBeInTheDocument();
    // Volta na mesma visão.
    unmount();
    renderApp("agenda");
    expect(await screen.findByRole("region", { name: "Novembro de 2026" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Calendário" })).toHaveAttribute("aria-pressed", "true");
  });

  it("sem acesso ao armazenamento, abre na linha do tempo e troca de visão do mesmo jeito", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("bloqueado");
    });
    const { user } = await openAgenda();
    expect(timeline()).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Calendário" }));
    expect(await screen.findByRole("region", { name: "Novembro de 2026" })).toBeInTheDocument();
  });

  it("troca para por mês, anda de mês em mês e volta para os próximos 30 dias", async () => {
    const { user } = await openAgenda();
    const asked = recordRequests();
    const scope = screen.getByRole("group", { name: "Período da linha do tempo" });
    expect(within(scope).getByRole("button", { name: "Próximos 30 dias" })).toHaveAttribute("aria-pressed", "true");
    // Nos próximos 30 dias não há setas: o período é o que vem.
    expect(screen.queryByRole("button", { name: /^Ver / })).toBeNull();
    await user.click(within(scope).getByRole("button", { name: "Por mês" }));
    expect(await screen.findByRole("region", { name: "Novembro de 2026" })).toBeInTheDocument();
    await waitFor(() => expect(asked).toContainEqual({ from: "2026-11-01", to: "2026-11-30" }));
    expect(screen.queryByRole("button", { name: "Voltar para hoje" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Ver dezembro de 2026" }));
    expect(await screen.findByRole("region", { name: "Dezembro de 2026" })).toBeInTheDocument();
    await waitFor(() => expect(asked).toContainEqual({ from: "2026-12-01", to: "2026-12-31" }));
    expect(await screen.findByText(/Nada na agenda de dezembro de 2026/)).toBeInTheDocument();
    expect(screen.getByText("Nada na agenda em dezembro de 2026.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Voltar para hoje" }));
    expect(await screen.findByRole("region", { name: "Novembro de 2026" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver outubro de 2026" }));
    await waitFor(() => expect(asked).toContainEqual({ from: "2026-10-01", to: "2026-10-31" }));
    await user.click(within(scope).getByRole("button", { name: "Próximos 30 dias" }));
    expect(await screen.findByRole("region", { name: "Próximos 30 dias" })).toBeInTheDocument();
  });

  it("no calendário, o mês de hoje é a casa: só os outros meses oferecem voltar", async () => {
    const { user } = await openAgenda();
    await user.click(screen.getByRole("button", { name: "Calendário" }));
    await screen.findByRole("region", { name: "Novembro de 2026" });
    expect(screen.queryByRole("button", { name: "Voltar para hoje" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Ver dezembro de 2026" }));
    await screen.findByRole("region", { name: "Dezembro de 2026" });
    await user.click(screen.getByRole("button", { name: "Voltar para hoje" }));
    expect(await screen.findByRole("region", { name: "Novembro de 2026" })).toBeInTheDocument();
  });

  it("segue o hoje do servidor quando o relógio daqui discorda", async () => {
    vi.setSystemTime(new Date("2026-11-03T15:00:00Z"));
    const asked = recordRequests();
    renderApp("agenda");
    await waitFor(() => expect(asked).toContainEqual({ from: "2026-11-01", to: "2026-12-03" }));
    await waitFor(() => expect(asked).toContainEqual({ from: "2026-11-01", to: "2026-12-15" }));
    expect(await screen.findByRole("region", { name: "Próximos 30 dias" })).toHaveAccessibleDescription(
      "15 de novembro a 15 de dezembro de 2026",
    );
  });

  it("diz o aumento extraordinário em parcelas contra o maior pagamento dos 12 meses", async () => {
    setAgenda(
      (from) => [
        {
          date: `${from.slice(0, 8)}20`,
          type: "unusual_income",
          assets: [ITSA],
          income: null,
          document: null,
          closure: null,
          unusual: {
            direction: "increase",
            basis: "largest",
            kind: null,
            per_unit: 1.2384,
            installments: 3,
            record_date: `${from.slice(0, 8)}22`,
            ex_date: `${from.slice(0, 8)}23`,
            approved_on: `${from.slice(0, 8)}20`,
            pay_dates: ["2026-12-30", "2027-12-30", "2028-12-29"],
            recent: { usual: 0.2, change: 5.192, payments: 6 },
            long: null,
            years: 0,
          },
        },
      ],
      TODAY,
    );
    renderApp("agenda");
    expect(await screen.findByText("Aumento de 519% no provento de ITSA4")).toBeInTheDocument();
    expect(screen.getByText(/R\$\s1,2384 por cota em 3 parcelas; o maior pagamento dos 12 meses foi de R\$\s0,20/)).toBeInTheDocument();
  });

  it("avisa quando o período passa do calendário de pregões cadastrado", async () => {
    server.use(
      http.get("/api/v1/agenda", ({ request }) => {
        const url = new URL(request.url);
        const from = url.searchParams.get("from") ?? "";
        return HttpResponse.json({ ...agendaOf(from, url.searchParams.get("to") ?? "", [], TODAY), calendar_until: 2020 });
      }),
    );
    renderApp("agenda");
    expect(await screen.findByText(/O calendário de pregões da B3 está cadastrado até 2020/)).toBeInTheDocument();
  });

  it("diz quando não consegue carregar e tenta de novo", async () => {
    failAgenda(true);
    const { user } = renderApp("agenda");
    expect(await screen.findByText("Não consegui carregar a agenda")).toBeInTheDocument();
    failAgenda(false);
    setAgenda((from, to) => sampleRange(from, to, TODAY), TODAY);
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect((await screen.findAllByText(/Corte de 25% no rendimento de MXRF11/)).length).toBeGreaterThan(0);
  });

  it("ordenar por Ativo desfaz os dias numa lista com a data em cada linha; Data (padrão) refaz os dias", async () => {
    const { user } = await openAgenda();
    const list = timeline();
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    expect(within(select).getAllByRole("option").map((option) => option.textContent)).toEqual(["Data (padrão)", "Ativo", "Tipo", "Valor"]);
    expect(screen.getByRole("button", { name: "Sentido: Mais próximo primeiro" })).toBeInTheDocument();
    await user.selectOptions(select, "Ativo");
    // Os dias somem; o bloco "Antes de hoje" fica, com a mesma ordem dentro dele.
    const past = within(list).getByRole("region", { name: "Antes de hoje em novembro" });
    expect(within(list).getAllByRole("heading", { level: 3 })).toEqual([within(past).getByRole("heading", { level: 3 })]);
    expect(within(list).queryByText("Nada hoje.")).toBeNull();
    const items = within(list).getAllByRole("listitem");
    for (const item of items) expect(item.querySelector("time")).not.toBeNull();
    // Sem ativo ("Sem pregão") vai para o fim do bloco.
    expect(within(past).getAllByRole("listitem").at(-1)).toHaveTextContent("Sem pregão na B3");
    expect(window.localStorage.getItem("prumo.sort.v1.agenda.eventos")).toBe('{"by":"assets","dir":"asc"}');
    // A volta ao padrão refaz os dias, com hoje primeiro, e esquece a escolha.
    await user.selectOptions(select, "Data (padrão)");
    const days = within(list)
      .getAllByRole("heading", { level: 3 })
      .filter((heading) => !within(list).getByRole("region", { name: "Antes de hoje em novembro" }).contains(heading));
    expect(days[0]).toHaveTextContent(/15 de nov.*hoje/i);
    expect(within(list).getByText("Nada hoje.")).toBeInTheDocument();
    expect(window.localStorage.getItem("prumo.sort.v1.agenda.eventos")).toBeNull();
  });

  it("o Ordenar por conta a lista sem filtro: filtrar até sobrar uma linha ou nenhuma não o tira da tela", async () => {
    const { user } = await openAgenda();
    const types = screen.getByRole("group", { name: "Tipo de evento" });
    for (const chip of within(types).getAllByRole("button", { pressed: true })) await user.click(chip);
    expect(within(timeline()).queryAllByRole("listitem").length).toBeLessThan(2);
    expect(screen.getByRole("combobox", { name: "Ordenar por" })).toBeInTheDocument();
  });

  it("Data no inverso: os dias vão do mais distante ao mais próximo, e hoje cai no lugar dele", async () => {
    const { user } = await openAgenda();
    const list = timeline();
    await user.click(screen.getByRole("button", { name: "Sentido: Mais próximo primeiro" }));
    expect(screen.getByRole("button", { name: "Sentido: Mais distante primeiro" })).toBeInTheDocument();
    const past = within(list).getByRole("region", { name: "Antes de hoje em novembro" });
    const days = within(list)
      .getAllByRole("heading", { level: 3 })
      .filter((heading) => !past.contains(heading));
    expect(days[0]).toHaveTextContent(/14 de dez/);
    expect(days.at(-1)).toHaveTextContent(/15 de nov.*hoje/i);
    expect(window.localStorage.getItem("prumo.sort.v1.agenda.eventos")).toBe('{"by":"date","dir":"desc"}');
  });

  it("com o olho fechado, ordenar por Valor funciona e nenhuma opção mostra R$", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    const { user } = await openAgenda();
    const list = timeline();
    const select = screen.getByRole("combobox", { name: "Ordenar por" });
    for (const option of within(select).getAllByRole("option")) expect(option.textContent).not.toMatch(/R\$/);
    await user.selectOptions(select, "Valor");
    // O maior provento da janela (o JCP estimado) abre a lista; o valor segue mascarado.
    const first = within(list).getAllByRole("listitem")[0];
    expect(first).toHaveTextContent(`~${MASK_BRL}`);
    expect(list.textContent).not.toMatch(MONEY);
  });

  it("com o olho fechado, nenhum valor aparece nem é lido", async () => {
    window.localStorage.setItem(HIDE_VALUES_KEY, "1");
    await openAgenda();
    const list = timeline();
    expect(within(list).getAllByText(MASK_BRL).length).toBeGreaterThan(0);
    expect(within(list).getByText(`~${MASK_BRL}`)).toBeInTheDocument();
    // A resposta do topo também: a contagem fica, a soma vira máscara.
    expect(document.querySelector(".page-header__summary")?.textContent).toMatch(/^Nos próximos 30 dias: 2 pagamentos \(R\$ ••••\)/);
    const heard: string[] = [];
    const page = document.querySelector(".agenda") as HTMLElement;
    const walker = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) heard.push(node.textContent ?? "");
    for (const element of page.querySelectorAll("*")) {
      for (const attribute of ["aria-label", "title"]) {
        const value = element.getAttribute(attribute);
        if (value) heard.push(value);
      }
    }
    for (const text of heard) expect(text).not.toMatch(MONEY);
  });
});

describe("Renda: o selo de fora do padrão", () => {
  it("marca o próximo pagamento cujo valor por cota se afastou do habitual", async () => {
    const summary = sampleSummary();
    server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(summary)), serveIncomeEvents(summary.upcoming));
    const next = summary.upcoming[0];
    expect(next).toBeDefined();
    // Uma data com em três parcelas: um item com os três proventos da Renda.
    setUnusualIncome([
      {
        income_ids: ["outra-parcela", next?.id ?? "", "mais-uma"],
        installments: 3,
        asset_id: next?.asset_id ?? "",
        record_date: "2026-11-27",
        ex_date: "2026-11-30",
        per_unit: 1.5,
        direction: "increase",
        basis: "largest",
        kind: null,
        recent: { usual: 1.1, change: 0.3636, payments: 6 },
        long: null,
        years: 0,
      },
    ]);
    renderApp("renda");
    const upcoming = await screen.findByRole("region", { name: "Próximos pagamentos" });
    expect(await within(upcoming).findByText(/Aumento de 36% · 3 parcelas/)).toBeInTheDocument();
    expect(within(upcoming).getByText(/o maior pagamento dos 12 meses foi de R\$\s1,10/)).toBeInTheDocument();
  });

  it("sem nada fora do padrão, a lista fica como era", async () => {
    const summary = sampleSummary();
    server.use(http.get("/api/v1/income/summary", () => HttpResponse.json(summary)), serveIncomeEvents(summary.upcoming));
    renderApp("renda");
    const upcoming = await screen.findByRole("region", { name: "Próximos pagamentos" });
    await waitFor(() => expect(within(upcoming).getAllByRole("listitem").length).toBeGreaterThan(0));
    expect(within(upcoming).queryByText(/Corte de|Aumento de/)).toBeNull();
  });
});
