import { describe, expect, it } from "vitest";
import { assistantChange } from "../test/assistantsHandlers";
import { readChange } from "./assistants";
import type { AssistantChangeWire } from "./assistantsTypes";

/*
 * A leitura das mudanças do assistente: uma versão mais nova do Prumo pode ter
 * gravado ações, mercados e linhas sem ativo que esta não conhece (depois de
 * uma volta de versão). Nenhuma delas quebra a tela.
 */

/** Uma linha gravada por uma versão mais nova, como o servidor a manda. */
const newer = (overrides: Partial<AssistantChangeWire> = {}): AssistantChangeWire => ({
  ...assistantChange({ can_undo: false, blocked: "newer_version" }),
  action: "future_wallet_action",
  market: null,
  symbol: null,
  after: { quantity: "1", average_price: null, ceiling: null },
  ...overrides,
});

describe("a leitura de uma mudança", () => {
  it("as ações que esta versão conhece passam como vieram", () => {
    const follow = assistantChange();
    expect(readChange(follow)).toEqual(follow);
    const ceiling = assistantChange({ action: "set_ceiling", before: { method: "manual", value: 92 }, after: { method: "bazin", value: null } });
    expect(readChange(ceiling)).toEqual(ceiling);
  });

  it("a ação de uma versão mais nova vira desconhecida, sem antes nem depois e sem ativo", () => {
    const read = readChange(newer());
    expect(read.action).toBe("unknown");
    expect(read.market).toBeNull();
    expect(read.symbol).toBeNull();
    expect(read.before).toBeNull();
    expect(read.after).toBeNull();
    expect(read.can_undo).toBe(false);
    expect(read.blocked).toBe("newer_version");
  });

  it("o mercado que esta versão não conhece vira nulo; o ativo fica", () => {
    const read = readChange(newer({ action: "future_book_action", market: "future_market", symbol: "CDB-FICTICIO" }));
    expect(read.action).toBe("unknown");
    expect(read.market).toBeNull();
    expect(read.symbol).toBe("CDB-FICTICIO");
    expect(readChange(newer({ action: "future_book_action", market: "b3", symbol: "FORT3" })).market).toBe("b3");
  });

  it("as ações e os mercados do livro e da importação da B3 são desta versão", () => {
    const book = readChange(newer({ action: "add_transaction", market: "crypto", symbol: "BTC" }));
    expect(book.action).toBe("add_transaction");
    expect(book.market).toBe("crypto");
    expect(book.after).not.toBeNull();
    expect(readChange(newer({ action: "b3_import", market: "b3" })).action).toBe("b3_import");
    expect(readChange(newer({ action: "transfer_position", market: "us_treasury", symbol: "T-BILL" })).market).toBe("us_treasury");
  });
});
