import { describe, expect, it } from "vitest";
import { studyListApi } from "../api/studyList";
import { scenarioOf, syncStudyScenario } from "./demoStudyList";

describe("a lista de estudo da demonstração", () => {
  it("lê o estado de borda do endereço e só troca quando ele muda", async () => {
    expect(scenarioOf("#/mercado/seguidos")).toBeNull();
    expect(scenarioOf("#/mercado/seguidos?lista=cheia")).toBe("cheia");

    expect(syncStudyScenario("#/mercado/seguidos?lista=vazia")).toBe(true);
    expect((await studyListApi.list()).count).toBe(0);
    expect(syncStudyScenario("#/mercado/seguidos?lista=vazia")).toBe(false);

    expect(syncStudyScenario("#/mercado/seguidos?lista=cheia")).toBe(true);
    expect((await studyListApi.list()).count).toBe(100);

    expect(syncStudyScenario("#/mercado/seguidos?lista=sem-sec")).toBe(true);
    const off = await studyListApi.list();
    expect(off.sec_disabled).toBe(true);
    expect(off.items.every((item) => item.status === "sec_disabled" && item.answers === null)).toBe(true);

    expect(syncStudyScenario("#/mercado/seguidos")).toBe(true);
    expect((await studyListApi.list()).count).toBe(4);
  });
});
