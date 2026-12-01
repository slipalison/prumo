import { describe, expect, it } from "vitest";
import { markedIds, markedPieces } from "./termPieces";

describe("markedPieces: os termos que a tela escolhe", () => {
  it("marca a primeira ocorrência, como palavra inteira; minúscula não olha a caixa", () => {
    const marks = [
      { word: "teto", id: "teto" },
      { word: "nota", id: "nota" },
    ];
    expect(markedPieces("Teto e nota: o teto vale antes da nota", marks)).toEqual([
      { id: "teto", text: "Teto" },
      " e ",
      { id: "nota", text: "nota" },
      ": o teto vale antes da nota",
    ]);
    expect(markedPieces("arquiteto anotado", marks)).toEqual(["arquiteto anotado"]);
  });

  it("grafia com maiúscula só casa como está escrita", () => {
    const marks = [{ word: "Proventos", id: "proventos" }];
    expect(markedPieces("Soma dos proventos recebidos", marks)).toEqual(["Soma dos proventos recebidos"]);
    expect(markedIds(markedPieces("Proventos líquidos recebidos", marks))).toEqual(["proventos"]);
  });

  it("duas grafias do mesmo termo marcam uma vez só, a que vier primeiro", () => {
    const marks = [
      { word: "líquidos", id: "liquido-bruto" },
      { word: "brutos", id: "liquido-bruto" },
    ];
    expect(markedPieces("valores brutos e líquidos", marks)).toEqual(["valores ", { id: "liquido-bruto", text: "brutos" }, " e líquidos"]);
  });
});
