import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SEAL_GRADES } from "../../api/sealTypes";
import { GradeGuide } from "./GradeGuide";
import { GradePicker } from "./GradePicker";
import { GradeMark, StateMark } from "./SealIcons";
import { GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE } from "./sealText";

const LINES = {
  Estável: "sim nas três: a receita se mantém em qualquer fase da economia",
  Intermediário: "sim em uma ou duas: a receita varia com a economia",
  Instável: "não nas três: a receita muda muito de uma fase da economia para outra",
};
const drawing = (element: Element) => [...element.querySelectorAll("path")].map((path) => path.getAttribute("d")).join(" ");

describe("GradeGuide: as perguntas e o que cada nota quer dizer", () => {
  it.each(["full", "short"] as const)("%s: as três perguntas numeradas e as três notas, sempre na mesma ordem", (density) => {
    const { container } = render(<GradeGuide density={density} />);
    const questions = screen.getByRole("list", { name: GRADE_QUESTIONS_TITLE });
    expect(questions.tagName).toBe("OL");
    expect(within(questions).getAllByRole("listitem").map((item) => item.textContent)).toEqual(GRADE_QUESTIONS);
    expect([...container.querySelectorAll("dt")].map((name) => name.textContent)).toEqual(Object.keys(LINES));
    expect([...container.querySelectorAll("[id^='nota-de-segmento-']")].map((line) => line.textContent)).toEqual(Object.values(LINES));
  });

  it("é texto: nada se toca, nada se marca e nada é anunciado sozinho", () => {
    const { container } = render(<GradeGuide density="full" />);
    expect(container.querySelectorAll("button, input, a, [tabindex], [aria-live], [role='status'], output")).toHaveLength(0);
    expect(screen.getByText(GRADE_OPINION)).toBeInTheDocument();
  });

  it("no curto, o significado fica só para o leitor de tela, e o título não vira cabeçalho", () => {
    const { container } = render(<GradeGuide density="short" />);
    const answers = Object.values(LINES).map((line) => line.slice(0, line.indexOf(":")));
    expect([...container.querySelectorAll("dd [aria-hidden]")].map((answer) => answer.textContent)).toEqual(answers);
    expect([...container.querySelectorAll("dd .sr-only")].map((line) => line.textContent)).toEqual(Object.values(LINES));
    expect(screen.queryByRole("heading")).toBeNull();
    expect(screen.queryByText(GRADE_OPINION)).toBeNull();
  });
});

describe("as pílulas: o nome é a palavra; a descrição, a linha da nota no guia", () => {
  const picker = (inherited: Parameters<typeof GradePicker>[0]["inherited"]) =>
    render(
      <>
        <GradeGuide density="short" />
        <GradePicker name="Financeiro" value={null} inherited={inherited} onChange={vi.fn()} />
      </>,
    );

  it("cada uma diz a resposta e o significado, na ordem fixa", () => {
    picker(null);
    const pills = within(screen.getByRole("group", { name: "Nota de segmento: Financeiro" })).getAllByRole("button");
    expect(pills.map((pill) => pill.textContent)).toEqual(Object.keys(LINES));
    for (const [name, line] of Object.entries(LINES)) expect(screen.getByRole("button", { name })).toHaveAccessibleDescription(line);
  });

  it("a herdada diz primeiro de onde vem", () => {
    picker({ grade: "perennial", text: "Igual ao setor: Estável" });
    expect(screen.getByRole("button", { name: "Estável" })).toHaveAccessibleDescription(`Igual ao setor: Estável ${LINES["Estável"]}`);
    expect(screen.getByRole("button", { name: "Instável" })).toHaveAccessibleDescription(LINES["Instável"]);
  });
});

describe("o desenho de cada nota", () => {
  it("três linhas diferentes no mesmo eixo, sem cor de estado e fora da leitura", () => {
    const marks = SEAL_GRADES.map((grade) => render(<GradeMark grade={grade} />).container.querySelector("svg"));
    const drawings = marks.map((mark) => (mark ? drawing(mark) : ""));
    expect(new Set(drawings).size).toBe(SEAL_GRADES.length);
    for (const mark of marks) {
      expect(mark).toHaveAttribute("aria-hidden", "true");
      expect(mark).toHaveAttribute("stroke", "currentColor");
      expect(mark).not.toHaveClass("seal-mark");
      expect(mark?.querySelectorAll("path")).toHaveLength(2);
    }
    // A linha reta sozinha é o "Não se aplica": o eixo é o que separa os dois.
    const { container } = render(<StateMark state="not_applicable" />);
    expect(drawings).not.toContain(drawing(container));
  });
});
