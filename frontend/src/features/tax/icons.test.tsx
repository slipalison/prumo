import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { VIEW_CHOICE_PREFIX } from "../../lib/viewChoice";
import { setIcons } from "../../test/iconsHandlers";
import { renderApp } from "../../test/render";
import { LOGOS, kind, logoOf } from "../../test/icons";
import { DECLARATION_VIEW_KEY } from "./DeclarationPanel";

/* O ícone do ativo nas listas desta área (ajuda em `test/icons.ts`). */

describe("Impostos", () => {
  it("cada linha de Bens e Direitos tem o ícone do ativo", async () => {
    setIcons(LOGOS);
    // A tabela é a visão "Resumo" da declaração (a escolha lembrada).
    window.localStorage.setItem(`${VIEW_CHOICE_PREFIX}${DECLARATION_VIEW_KEY}`, "summary");
    renderApp("impostos/declaracao");
    await screen.findByRole("heading", { level: 1, name: "O que vai na declaração?" });
    const goods = await screen.findByRole("table", { name: /^Bens e Direitos/ });
    const rows = Array.from(goods.querySelectorAll<HTMLElement>("tbody tr"));
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) expect(row.querySelector(".asset-icon")).not.toBeNull();
    expect(await logoOf(rows.find((r) => /ITSA4/.test(r.textContent ?? "")) as HTMLElement)).toBe(
      "/api/v1/icons/ITSA4?v=v-itsa",
    );
    // O bitcoin da declaração usa o desenho próprio.
    expect(kind(rows.find((r) => /BTC/.test(r.textContent ?? "")) as HTMLElement)).toBe("bitcoin");
  });

  it("cada bem da declaração ficha a ficha tem o ícone do ativo", async () => {
    setIcons(LOGOS);
    renderApp("impostos/declaracao");
    const itsa = await screen.findByRole("article", { name: "Bem: ITSA4" });
    expect(await logoOf(itsa)).toBe("/api/v1/icons/ITSA4?v=v-itsa");
    expect(kind(screen.getByRole("article", { name: "Bem: BTC" }))).toBe("bitcoin");
  });
});
