import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SEAL_GRADES } from "../../api/sealTypes";
import { GradeGuide, GradeMeanings } from "./GradeGuide";
import { GradePicker } from "./GradePicker";
import { GradeMark, StateMark } from "./SealIcons";
import { GRADE_KEY, GRADE_OPINION, GRADE_QUESTIONS, GRADE_QUESTIONS_TITLE } from "./sealText";

const LINES = {
  Estável: "sim nas três: o negócio dá resultado em qualquer fase da economia",
  Intermediário: "sim em uma ou duas: o resultado varia com a economia",
  Instável: "não nas três: o resultado muda muito de uma fase da economia para outra",
};
const NOTES = "[id^='nota-de-estabilidade-']";
const drawing = (element: Element) => [...element.querySelectorAll("path")].map((path) => path.getAttribute("d")).join(" ");

describe("GradeGuide: as perguntas e o que cada nota quer dizer", () => {
  it.each(["short", "ask", "questions"] as const)("%s: as três perguntas numeradas, e nada que se toque, se marque ou se anuncie sozinho", (density) => {
    const { container } = render(<GradeGuide density={density} />);
    const questions = screen.getByRole("list", { name: GRADE_QUESTIONS_TITLE });
    expect(questions.tagName).toBe("OL");
    expect(within(questions).getAllByRole("listitem").map((item) => item.textContent)).toEqual(GRADE_QUESTIONS);
    expect(container.querySelectorAll("button, input, a, [tabindex], [aria-live], [role='status'], output")).toHaveLength(0);
  });

  it("na seção do FII, a resposta de cada nota à vista e o significado só para o leitor de tela", () => {
    const { container } = render(<GradeGuide density="short" />);
    const answers = Object.values(LINES).map((line) => line.slice(0, line.indexOf(":")));
    expect([...container.querySelectorAll("dt")].map((name) => name.textContent)).toEqual(Object.keys(LINES));
    expect([...container.querySelectorAll("dd [aria-hidden]")].map((answer) => answer.textContent)).toEqual(answers);
    expect([...container.querySelectorAll(NOTES)].map((line) => line.textContent)).toEqual(Object.values(LINES));
    expect(screen.queryByRole("heading")).toBeNull();
  });

  it("na seção da ação, a chave numa frase só, sem lista de notas ao lado da que já vale", () => {
    const { container } = render(<GradeGuide density="ask" />);
    expect(screen.getByText(new RegExp(`^${GRADE_KEY.replaceAll(".", "\\.")}`))).toBeInTheDocument();
    expect(container.querySelector("dl")).toBeNull();
    expect([...container.querySelectorAll(NOTES)].map((line) => line.textContent?.trim())).toEqual(Object.values(LINES).map((line) => `${line}.`));
  });

  it("nos Ajustes, as perguntas ficam no painel dos FIIs e os significados no alto: cada frase uma vez na página", () => {
    const { container } = render(
      <>
        <GradeMeanings />
        <GradeGuide density="questions" />
      </>,
    );
    expect(screen.getAllByRole("heading", { level: 3 }).map((title) => title.textContent)).toEqual(["O que cada nota quer dizer", GRADE_QUESTIONS_TITLE]);
    expect([...container.querySelectorAll(NOTES)].map((line) => line.textContent)).toEqual(Object.values(LINES).map((line) => line.slice(line.indexOf(":") + 2)));
    expect(screen.getByText(`${GRADE_KEY} ${GRADE_OPINION}`)).toBeInTheDocument();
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
    const pills = within(screen.getByRole("group", { name: "Nota de estabilidade: Financeiro" })).getAllByRole("button");
    expect(pills.map((pill) => pill.textContent)).toEqual(Object.keys(LINES));
    for (const [name, line] of Object.entries(LINES)) expect(screen.getByRole("button", { name })).toHaveAccessibleDescription(line);
  });

  it("a herdada diz primeiro de onde vem", () => {
    picker({ grade: "perennial", text: "Calculada para FORT3: Estável" });
    expect(screen.getByRole("button", { name: "Estável" })).toHaveAccessibleDescription(`Calculada para FORT3: Estável ${LINES["Estável"]}`);
    // Tracejada não é marcada: ninguém a escolheu.
    expect(screen.getByRole("button", { name: "Estável" })).toHaveAttribute("aria-pressed", "false");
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
