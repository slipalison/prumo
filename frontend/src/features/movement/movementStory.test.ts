import { describe, expect, it } from "vitest";
import type { MovementDay, MovementLive, MovementNews, SessionState } from "../../api/movementTypes";
import { createMoney } from "../../lib/money";
import { CALM } from "../../test/movementHandlers";
import { daysOf, LAST_SESSION, movementOf } from "../../test/movementFake";
import {
  baseRateText,
  blankDigits,
  closureText,
  dayMeaning,
  dayNotes,
  dayTitle,
  documentsGap,
  expectedLive,
  followWord,
  headlinesGap,
  liveClosingText,
  liveGapText,
  liveHeading,
  liveMoment,
  liveNotes,
  livePriceStep,
  livePriceText,
  liveVolumeText,
  movementStatText,
  noReadingText,
  periodsTitle,
  sourceTitle,
  timelineTitle,
  whySteps,
} from "./movementStory";
import { changeText, issuedText, timesText } from "./movementText";

const TODAY = "2026-12-23";
const money = createMoney(false);

function dayOf(symbol: string, over: Partial<MovementDay> = {}): MovementDay {
  const day = daysOf(symbol, LAST_SESSION).at(-1);
  if (!day) throw new Error(`Sem pregão de ${symbol}`);
  return { ...day, ...over };
}

const result = (day: MovementDay, id: string) => whySteps(day, "stocks", money).find((step) => step.id === id);

describe("o número à vista nunca contradiz a leitura", () => {
  it("perto de 2 e de 3, as casas necessárias; no resto, uma", () => {
    expect(timesText(1.96)).toBe("1,96 vez");
    expect(timesText(2.97)).toBe("2,97 vezes");
    expect(timesText(1.996)).not.toMatch(/^2,0/);
    expect(timesText(3.7)).toBe("3,7 vezes");
    expect(timesText(0.6)).toBe("0,6 vez");
    expect(issuedText(0.004)).toBe("menos de 0,01%");
    expect(changeText(-8.4)).toBe("−8,40%");
  });
});

describe("a frase do dia", () => {
  it("euforia e pânico levam o volume; as outras, os negócios", () => {
    expect(dayTitle("FORT3", dayOf("FORT3"), TODAY)).toBe("FORT3 subiu 9,12% na terça, 22/12, com volume 5,2 vezes o normal dele.");
    expect(dayTitle("DELT3", dayOf("DELT3"), TODAY)).toMatch(/^DELT3 caiu 11,30% na terça, 22\/12, com volume 4,1 vezes o normal dele\.$/);
    expect(dayTitle("BETA3", dayOf("BETA3"), TODAY)).toBe("BETA3 caiu 8,40% na terça, 22/12, com 14 negócios.");
    expect(dayTitle("BETA3", dayOf("BETA3", { trades: 1 }), TODAY)).toBe("BETA3 caiu 8,40% na terça, 22/12, com 1 negócio.");
  });

  it("com o mercado, contra o mercado e no mesmo preço, quem aparece é o mercado", () => {
    const flat = dayOf("ALFA4", { change_percent: 0, market_change_percent: 0.41 });
    expect(dayTitle("ALFA4", flat, TODAY)).toBe("ALFA4 fechou no mesmo preço na terça, 22/12; o mercado subiu 0,41%.");
    const along = dayOf("ALFA4", { reading: "with_market", change_percent: -9, market_change_percent: -8 });
    expect(dayTitle("ALFA4", along, TODAY)).toBe("ALFA4 caiu 9,00% na terça, 22/12, com o mercado em queda de 8,00%.");
    const against = dayOf("ALFA4", { reading: "backed", change_percent: -9, beyond_market_percent: 10.9, market_change_percent: -19.92 });
    expect(dayTitle("ALFA4", against, TODAY)).toBe("ALFA4 caiu 9,00% na terça, 22/12; o mercado caiu 19,92%.");
    expect(dayMeaning(against)).toMatch(/^Descontado o mercado, ele ficou acima dos outros\./);
  });

  it("o ano aparece quando não é o corrente", () => {
    expect(dayTitle("BETA3", dayOf("BETA3"), "2027-01-04")).toContain("22/12/2026");
  });
});

describe("o que a leitura quer dizer", () => {
  it("euforia e pânico se dizem nomes, não juízo", () => {
    expect(dayMeaning(dayOf("FORT3"))).toMatch(/Euforia é o nome que o Prumo dá à alta com muito volume; não é um juízo sobre o preço\.$/);
    expect(dayMeaning(dayOf("DELT3"))).toMatch(/Pânico é o nome que o Prumo dá à queda com muito volume/);
  });

  it("preço frágil: por um motivo, pelo outro e pelos dois", () => {
    expect(dayMeaning(dayOf("BETA3"))).toMatch(/^Com tão poucos negócios.*E o fechamento ficou longe dos outros/);
    expect(dayMeaning(dayOf("CURT3"))).toMatch(/^O fechamento ficou longe dos outros negócios/);
    expect(dayMeaning(dayOf("BETA3", { reasons: ["few_trades_under_20"] }))).toBe("Com tão poucos negócios, um só já muda o preço do dia.");
  });

  it("dia comum que assusta, e o que saiu de poucos negócios", () => {
    expect(dayMeaning(dayOf("ALFA4"))).toMatch(/^Parece muito, mas é comum para ele/);
    expect(dayMeaning(dayOf("HOLD4"))).toMatch(/O preço saiu de 9 negócios: com tão poucos, um só já muda o preço do dia\.$/);
    expect(dayMeaning(dayOf("HOLD4", { trades: 1 }))).toMatch(/O preço saiu de um negócio só\.$/);
  });
});

describe("sem leitura", () => {
  it("cada motivo com o número dele", () => {
    const text = (symbol: string, over: Partial<MovementDay> = {}) => noReadingText(symbol, dayOf(symbol, over), TODAY, money);
    expect(text("TIJO11")).toMatch(/^Sem leitura em 22\/12: TIJO11 não negociou no pregão anterior\. O negócio de antes foi em .*pregões atrás/);
    expect(text("NOVA3")).toMatch(/precisa de 30 dias com negócio.*NOVA3 tem 12\.$/);
    expect(text("RECU3")).toMatch(/^Sem leitura em 22\/12: houve .* ou um salto grande de preço/);
    expect(text("PAPL11")).toMatch(/^PAPL11 não negociou em 22\/12\. O último negócio foi em .*, a R\$/);
    expect(text("NOVA3", { reasons: ["zero_normal_volume"] })).toMatch(/em mais da metade dos pregões NOVA3 não negocia/);
  });
});

describe("o porquê, linha a linha", () => {
  it("a conta com os números à vista fecha", () => {
    const step = result(dayOf("BETA3"), "price");
    expect(step?.result).toBe("Sim, 3,7 vezes");
    expect(step?.text).toBe("Caiu 8,40%; o mercado subiu 0,41%. A diferença, 8,81 p.p., é 3,7 vezes o que ele se mexe num dia comum (2,40 p.p.).");
  });

  it("só o que decidiu leva a marca, e os emitidos nunca decidem", () => {
    const decided = (symbol: string) => whySteps(dayOf(symbol), "stocks", money).filter((step) => step.decided).map((step) => step.id);
    expect(decided("BETA3")).toEqual(["average", "trades"]);
    expect(decided("CURT3")).toEqual(["average"]);
    expect(decided("FORT3")).toEqual(["volume"]);
    expect(decided("ALFA4")).toEqual(["price"]);
  });

  it("em dia comum, as linhas 2 a 4 são só o número", () => {
    const day = dayOf("HOLD4");
    expect(result(day, "average")?.result).toMatch(/%$/);
    expect(result(day, "trades")?.result).toBe("9");
    expect(result(day, "volume")?.result).not.toContain("normal");
  });

  it("o preço médio foi junto: sim, em parte, não", () => {
    expect([followWord(0.75), followWord(0.74), followWord(0.25), followWord(0.24), followWord(null)]).toEqual(["Sim", "Em parte", "Em parte", "Não", "Não"]);
  });

  it("com lastro e volume de 3 vezes diz por que não é euforia nem pânico", () => {
    expect(result(dayOf("ALFA4", { reading: "backed", volume_ratio: 4 }), "volume")?.text).toMatch(/Vira Euforia só quando o papel sobe, e Pânico, só quando cai\.$/);
  });

  it("a unit não tem total emitido, e a linha diz por quê", () => {
    expect(result(dayOf("GAMA11"), "issued")).toMatchObject({ result: "Sem número", text: "A unit é um pacote de ações: não há um total dela. Não entra na leitura." });
  });

  it("centavos, provento e recuperação judicial entram nas notas", () => {
    const day = dayOf("BETA3", { close: 0.43, notes: [{ type: "ex_income", amount: 0.8 }] });
    const notes = dayNotes(day, true, money);
    expect(notes[0]).toBe("Um centavo é 2,3% deste preço: ele muda muito em % com pouco dinheiro.");
    expect(notes[1]).toContain("desconta");
    expect(notes[2]).toMatch(/^Em recuperação judicial/);
  });
});

describe("de onde veio e no período", () => {
  it("o papel, o setor ou o mercado", () => {
    const source = (over: Partial<MovementDay>) => sourceTitle(dayOf("BETA3", { change_percent: -10, ...over }));
    expect(source({ market_change_percent: -6 })).toBe("A maior parte da queda foi do mercado");
    expect(source({ market_change_percent: 0.4, sector_change_percent: -7 })).toBe("O setor caiu junto");
    expect(source({ market_change_percent: 0.4, sector_change_percent: -1 })).toBe("A maior parte da queda foi do papel");
    expect(source({ market_change_percent: 0.4, sector_change_percent: null })).toBe("Foi além do mercado; não há setor para comparar");
    expect(sourceTitle(dayOf("BETA3", { change_percent: 0.2 }))).toBe("O papel, o setor e o mercado no dia");
  });

  it("o maior período fora do comum vence; sem número, diz que não há", () => {
    const period = (unusual: boolean | null, change: number | null) => ({ from: "2026-12-15", change_percent: change, beyond_market_percent: change, times_usual: 2.1, unusual, volume_ratio: 1, gap: change === null ? ("corporate_event" as const) : null });
    expect(periodsTitle({ periods: { "5": period(true, -10.2), "20": period(null, null) } })).toBe("Em 5 pregões, caiu 10,20%: fora do comum para ele");
    expect(periodsTitle({ periods: { "5": period(true, -10.2), "20": period(true, 12) } })).toBe("Em 20 pregões, subiu 12,00%: fora do comum para ele");
    expect(periodsTitle({ periods: { "5": period(false, 1), "20": period(false, 2) } })).toBe("Em 5 e em 20 pregões, nada fora do comum");
    expect(periodsTitle({ periods: { "5": period(null, null), "20": period(null, null) } })).toBe("Em 5 e em 20 pregões, sem número para comparar");
  });

  it("os 60 pregões: nenhum, um e vários dias", () => {
    const quiet = dayOf("ALFA4");
    expect(timelineTitle([quiet, quiet])).toBe("Nenhum dia fora do comum em 2 pregões");
    expect(timelineTitle([quiet, dayOf("BETA3")])).toBe("1 dia fora do comum em 2 pregões, com preço frágil");
    expect(timelineTitle([dayOf("BETA3"), dayOf("CURT3"), dayOf("FORT3")])).toBe("3 dias fora do comum em 3 pregões; 2 com preço frágil");
    expect(timelineTitle([dayOf("BETA3"), dayOf("FORT3")])).toBe("2 dias fora do comum em 2 pregões");
  });
});

describe("o bloco de hoje", () => {
  const open: SessionState = { state: "open", today: TODAY, closure: null, last_session: LAST_SESSION, computing: null };
  const live: MovementLive = {
    status: "live",
    as_of: "2026-12-23T14:32:00-03:00",
    price: 4.14,
    change_percent: -5.05,
    previous_close: 4.36,
    previous_session: LAST_SESSION,
    quantity: 20_600,
    normal_quantity: 12_900,
    usual_move_percent: 2.4,
    issued_share_percent: 0.05,
    normal_issued_share_percent: 0.03,
    notes: [],
  };

  it("no presente, com o que é definitivo", () => {
    expect(liveMoment(open, live)).toBe("open");
    expect(liveHeading(open, live, "open")).toBe("Hoje, qua., 23/12 · em andamento");
    expect(livePriceText("BETA3", open, live, "open", money)).toMatch(/^BETA3 cai 5,05% agora, a R\$\s4,14\. Num dia comum inteiro, ele se mexe cerca de 2,40 p\.p\.$/);
    expect(liveVolumeText(live, { kind: "stock", group: "stocks" }, "open")).toBe("Já negociou mais que um dia inteiro comum: 20.600 ações, 1,6 vez.");
  });

  it("abaixo de um dia comum, avisa que falta pregão em vez de julgar", () => {
    expect(liveVolumeText({ ...live, quantity: 5_000 }, { kind: "stock", group: "stocks" }, "open")).toMatch(/Ainda falta pregão: isto não diz se o volume está abaixo do comum\.$/);
  });

  it("fechado à espera do arquivo, e o arquivo de ontem que não saiu", () => {
    const awaiting: SessionState = { ...open, state: "awaiting_file" };
    expect(liveMoment(awaiting, live)).toBe("closed");
    expect(liveClosingText(awaiting, live, "closed")).toBe("A leitura sai à noite, quando a B3 publicar o arquivo do dia.");
    const old = { ...live, as_of: "2026-12-22T18:05:00-03:00" };
    const behind: SessionState = { ...awaiting, last_session: "2026-12-21" };
    expect(liveMoment(behind, old)).toBe("late");
    expect(liveHeading(behind, old, "late")).toBe("Ter., 22/12 · leitura ainda não saiu");
    expect(liveClosingText(behind, old, "late")).toMatch(/^A leitura de 22\/12 ainda não saiu/);
    expect(liveMoment({ ...open, state: "idle" }, live)).toBeNull();
  });

  it("sem negócio hoje, o preço e a hora são os do último negócio, e o bloco continua a falar de hoje", () => {
    const silent: MovementLive = { ...live, status: "no_trade", as_of: "2026-12-22T20:12:00Z", price: 4.36, change_percent: null, quantity: null, issued_share_percent: null };
    const awaiting: SessionState = { ...open, state: "awaiting_file" };
    expect(liveHeading(open, silent, "open")).toBe("Hoje, qua., 23/12 · em andamento");
    expect(liveMoment(awaiting, silent)).toBe("closed");
    expect(liveMoment({ ...awaiting, last_session: "2026-12-21" }, silent)).toBe("closed");
    expect(liveHeading(awaiting, silent, "closed")).toBe("Hoje, qua., 23/12 · fechado, leitura a caminho");
    expect(liveGapText("BETA3", open, silent, money)).toMatch(/^O Prumo não recebeu nenhum negócio de BETA3 hoje\. O último foi em 22\/12, a R\$\s4,36\.$/);
    expect(livePriceText("BETA3", open, silent, "open", money)).toBe("");
    // Sem conexão e com o preço de ontem, não há nada de hoje embaixo da frase.
    expect(liveGapText("BETA3", open, { ...silent, status: "offline" }, money)).toBe("Sem conexão com o preço ao vivo agora.");
    expect(liveGapText("BETA3", open, { ...live, status: "offline" }, money)).toBe("Sem conexão com o preço ao vivo agora. O que está aqui é das 14h32.");
  });

  it("papel que ninguém segue: a frase enquanto pergunta rápido e a de quando passou do limite", () => {
    const untracked: MovementLive = { ...live, status: "not_tracked", as_of: null, price: null, change_percent: null, quantity: null, issued_share_percent: null };
    expect(livePriceStep(untracked, false)).toBe("waiting");
    expect(livePriceStep(untracked, true)).toBe("overdue");
    expect(livePriceStep(live, true)).toBe("settled");
    expect(liveGapText("BETA3", open, untracked, money)).toBe("Buscando o preço de hoje de BETA3…");
    expect(liveGapText("BETA3", open, untracked, money, true)).toBe(
      "O preço de hoje de BETA3 ainda não chegou, e isso não quer dizer que ele não negociou. Esta página pergunta de novo a cada minuto.",
    );
    expect(liveGapText("BETA3", open, live, money)).toBeNull();
  });

  it("o molde do bloco: as frases de sempre, do mesmo tamanho e sem algarismo nenhum", () => {
    const untracked: MovementLive = { ...live, status: "not_tracked", as_of: null, price: null, change_percent: null, quantity: null, issued_share_percent: null };
    const expected = expectedLive(untracked);
    const written = blankDigits(livePriceText("BETA3", open, expected, "open", money));
    expect(written).toMatch(/^BETA0 sobe 0,00% agora, a R\$\s0,00\. Num dia comum inteiro, ele se mexe cerca de 0,00 p\.p\.$/);
    expect(written).toHaveLength(livePriceText("BETA3", open, { ...live, change_percent: 5.05 }, "open", money).length);
    expect(liveVolumeText(expected, { kind: "stock", group: "stocks" }, "open")).toMatch(/^Até agora, /);
    // O papel sem volume normal não tem barra nem linha de volume: o molde também não.
    expect(expectedLive({ ...untracked, normal_quantity: null }).quantity).toBeNull();
  });

  it("o provento e o evento que entraram hoje, já fora da variação", () => {
    const noted: MovementLive = { ...live, notes: [{ type: "ex_income", amount: 0.8 }, { type: "split" }, { type: "reverse_split" }, { type: "bonus" }] };
    expect(liveNotes(noted, "open", money).map((note) => note.replace(/\s/g, " "))).toEqual([
      "Ficou sem direito ao provento de R$ 0,80 hoje. A variação daqui já desconta isso.",
      "Teve desdobramento hoje. A variação daqui já desconta isso.",
      "Teve grupamento hoje. A variação daqui já desconta isso.",
      "Teve bonificação hoje. A variação daqui já desconta isso.",
    ]);
    expect(liveNotes(noted, "late", money)[1]).toBe("Teve desdobramento neste dia. A variação daqui já desconta isso.");
    expect(liveNotes(live, "open", money)).toEqual([]);
  });

  it("nenhuma frase do bloco leva o nome de uma leitura", () => {
    const texts = [liveHeading(open, live, "open"), livePriceText("BETA3", open, live, "open", money), liveVolumeText(live, { kind: "stock", group: "stocks" }, "open"), liveClosingText(open, live, "open")];
    for (const text of texts) expect(text).not.toMatch(/Euforia|Pânico|Com lastro|Poucos negócios|Preço frágil|Dia comum/);
  });
});

describe("a caixa da faixa de números", () => {
  it("fechado, em andamento, sem leitura, sem negócio e calculando", () => {
    const { session_state: idle } = CALM;
    const stat = (reading: MovementDay["reading"], state = idle) => movementStatText({ session: LAST_SESSION, reading }, state);
    expect(stat("fragile")).toEqual({ reading: "fragile", text: "Preço frágil", day: "em 22/12 · ", link: "ver por quê" });
    expect(stat("fragile", { ...idle, state: "open" })).toEqual({ reading: null, text: "Sai à noite", day: "em 22/12: Preço frágil · ", link: "ver" });
    expect(stat("no_trade")).toMatchObject({ text: "Não negociou", link: "ver" });
    expect(movementStatText(null, { ...idle, last_session: null, computing: { sessions_read: 34, sessions_needed: 60 } })).toEqual({ reading: null, text: "Calculando", day: "primeira leitura", link: null });
    expect(movementStatText(null, undefined)).toMatchObject({ text: "Sem leitura" });
  });
});

describe("fim de semana e feriado", () => {
  it("o dia pelo nome, e que pregão é este", () => {
    const { session_state: idle } = CALM;
    expect(closureText({ ...idle, today: "2026-12-19", closure: "weekend", last_session: "2026-12-18" })).toBe("Hoje não tem pregão (sábado). Este é o de sexta, 18/12.");
    expect(closureText({ ...idle, today: "2026-12-25", closure: "christmas", last_session: "2026-12-23" })).toMatch(/^Hoje não tem pregão \(Natal\)\./);
    expect(closureText(idle)).toBeNull();
  });
});

describe("notícias e comunicados", () => {
  const news: MovementNews = {
    from: "2026-12-21",
    to: "2026-12-23",
    headlines: { status: "ready", kept_since: "2026-11-08", checked_at: null, peers: [], items: [] },
    documents: { status: "ready", source: "cvm", published_through: "2026-12-27", items: [] },
  };
  const context = { symbol: "BETA3", session: LAST_SESSION, today: TODAY, sector: null, window: "near" as const };

  it("cada falta com o motivo dela", () => {
    expect(headlinesGap(news, context)).toMatch(/^Nenhuma manchete perto desse dia cita BETA3 ou o nome da empresa/);
    expect(headlinesGap({ ...news, headlines: { ...news.headlines, status: "searching" } }, context)).toBe("Buscando manchetes de BETA3…");
    expect(headlinesGap(news, { ...context, session: "2026-10-05" })).toBe("O Prumo guarda manchetes por 45 dias; de 05/10 não há mais.");
    expect(documentsGap(news, context)).toBe("Nenhum comunicado de BETA3 de 21/12 a 23/12 no arquivo da CVM, que vai até 27/12.");
    expect(documentsGap({ ...news, documents: { ...news.documents, published_through: "2026-12-20" } }, context)).toBe("O arquivo da CVM vai até 20/12 e sai uma vez por semana. O de depois ainda não chegou.");
    const searching = { ...news, documents: { ...news.documents, status: "searching" as const, source: "fundosnet" as const, published_through: null } };
    expect(documentsGap(searching, { ...context, symbol: "FAKE11" })).toBe("Buscando comunicados de FAKE11…");
    expect(documentsGap(searching, { ...context, symbol: "FAKE11", sector: "Papel" })).toBe("Buscando comunicados de papéis de Papel…");
    expect(documentsGap({ ...news, documents: { ...news.documents, status: "not_linked" } }, context)).toMatch(/Isso não quer dizer que não saiu comunicado\.$/);
  });

  it("a frase de quantas não têm comunicado é de fato relevante e resultado, e nunca de FII", () => {
    expect(baseRateText(dayOf("BETA3"), "stocks")).toMatch(/^3 em cada 4 quedas fortes não têm fato relevante nem resultado/);
    expect(baseRateText(dayOf("DELT3"), "stocks")).toMatch(/^2 em cada 3 quedas de 10% ou mais/);
    expect(baseRateText(dayOf("FORT3"), "stocks")).toMatch(/^4 em cada 5 altas fortes/);
    expect(baseRateText(dayOf("FAKE11"), "funds")).toBe("Não achar nada aqui não diz nada sobre o preço.");
    expect(baseRateText(dayOf("ALFA4"), "stocks")).toBeNull();
  });
});

it("nenhum papel que caiu aparece como euforia, nem um que subiu como pânico", () => {
  for (const symbol of ["FORT3", "DELT3", "GAMA11", "BETA3", "CURT3", "AERF3", "SOLO3", "FAKE11"]) {
    for (const day of movementOf(symbol, CALM.session_state, null).days) {
      if (day.reading === "euphoria") expect(day.change_percent).toBeGreaterThan(0);
      if (day.reading === "panic") expect(day.change_percent).toBeLessThan(0);
    }
  }
});
