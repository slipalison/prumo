import { describe, expect, it } from "vitest";
import { defaultChecklists, type StoredAsset } from "../test/fixtures";
import { questionsIn, resolveQuestionnaire } from "../test/questionnaireFixtures";
import { demoExtraAssets, seedDemoAutoAnswers } from "./demoHandlers";

/** Os ativos que só a demonstração tem, com as respostas automáticas dela. */
function demoAssets(): StoredAsset[] {
  const assets = demoExtraAssets();
  seedDemoAutoAnswers(assets);
  return assets;
}

const byId = (assets: StoredAsset[], id: string) => assets.find((a) => a.id === id) as StoredAsset;

describe("os ETFs fictícios da demonstração", () => {
  it("o de índice de fora na B3 responde o núcleo, o bloco amplo, o internacional e o do alimentador", () => {
    const ficu = byId(demoAssets(), "a-ficu");
    const q = resolveQuestionnaire(ficu, defaultChecklists());
    expect(q.kind).toBe("etf_broad");
    expect(q.why).toBe("etf");
    expect(q.venue).toBe("b3");
    expect(q.checklists).toEqual(["etf_core", "etf_broad", "etf_foreign", "etf_feeder"]);
    expect(questionsIn(q, defaultChecklists()).map((x) => x.id)).toEqual(expect.arrayContaining(["e1", "ea1", "ex1", "ex2"]));
  });

  it("o de índice de fora tem a taxa pela despesa contábil e a cesta sem resposta porque é alimentador", () => {
    const answers = byId(demoAssets(), "a-ficu").auto_answers ?? {};
    expect(answers.e1?.answer).toBe(true);
    expect(answers.e1?.evidence.source).toBe("cvm_expense_estimate");
    expect(answers.e1?.evidence.facts.at(-1)?.label).toBe("mediana dos ETFs da B3 (109 ETFs)");
    for (const id of ["ea1", "ea2", "ea3"]) {
      expect(answers[id]?.answer).toBeNull();
      expect(answers[id]?.evidence.reason).toBe("feeder_fund");
    }
  });

  it("o respondido no de empresas fica congelado com o aviso da troca; o de cripto, na nota na mão", () => {
    const assets = demoAssets();
    const ficb = resolveQuestionnaire(byId(assets, "a-ficb"), defaultChecklists());
    expect(ficb.kind).toBe("stocks");
    expect(ficb.offer).toBe(true);
    expect(ficb.lending).toEqual({ share: 0.042, reference: "2026-10-31" });
    const hash = byId(assets, "a-hash");
    expect(hash.score_override).toBe(6);
    expect(resolveQuestionnaire(hash, defaultChecklists()).kind).toBe("etf_crypto");
  });
});
