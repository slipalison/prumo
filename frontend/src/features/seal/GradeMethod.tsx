import type { CSSProperties } from "react";
import { SEAL_GRADES } from "../../api/sealTypes";
import { Panel } from "../../components/Layout";
import { TermText } from "../../components/TermText";
import { formatPercent } from "../../lib/format";
import { jumpToSection } from "../../lib/jumpTo";
import { staggerIndex } from "../../lib/motion";
import { GradeMark } from "./SealIcons";
import { GRADE_CHECK, GRADE_TEXT } from "./sealText";
import { cutsText } from "./stabilityStory";
import "./sealSettings.css";

type GradeMethodProps = {
  id: string;
  /** "Os seus ativos", para onde "Trocar uma nota" leva; `null` enquanto a tabela não está na página. */
  assetsId: string | null;
  /** A média da bolsa; `null` enquanto os balanços não chegam: os cortes saem em palavras. */
  market: number | null;
};

const ESSENTIAL =
  "é aquilo em que o gasto da família muda menos que a renda, e que caiu menos que a economia nas crises de 2015–2016 e de 2020, pelas contas do IBGE.";

const NOT_RIGHT: readonly string[] = [
  "Uma empresa sozinha. As notas separam bem na média, mas uma empresa Estável pode ter anos de prejuízo, e uma Instável pode não ter nenhum.",
  "A regra é a quarta versão testada nesses mesmos anos. Em anos novos, a diferença entre as notas pode ser menor.",
  "É o passado, não uma promessa.",
  "FII não tem nota calculada: os dados públicos não bastam para uma.",
];

/**
 * Como a nota é calculada e o quanto ela acerta, escrito por extenso: é para cá
 * que a página do ativo leva. É texto fixo, menos a média da bolsa de hoje.
 */
export function GradeMethod({ id, assetsId, market }: Readonly<GradeMethodProps>) {
  const steps = [
    {
      title: "O prejuízo da operação",
      text: "Um ano conta quando o negócio perdeu dinheiro antes de juros e impostos. Em bancos e seguradoras, antes dos impostos. Não é o lucro final: a dívida pode derrubar o lucro de um negócio que fatura todo ano, e disso já tratam os critérios de lucro e de dívida.",
    },
    {
      title: "O segmento",
      text: "A parte dos anos com prejuízo em cada empresa, desde 2010, e a média delas. As que saíram da bolsa também entram: sem elas, um setor em que muitas quebraram pareceria estável. Segmento com poucas empresas usa junto os números do setor.",
    },
    { title: "A comparação com a bolsa", text: cutsText(market) },
    {
      title: "O histórico da empresa",
      text: "Nenhum ano com prejuízo da operação sobe um degrau; mais anos que a média da bolsa desce um. Só conta com 10 anos medidos, com os das crises de 2015, 2016 e 2020.",
    },
  ];
  return (
    <Panel id={id} tabIndex={-1} title="Como a nota é calculada" subtitle="A pergunta é uma só: a operação deste negócio dá prejuízo com frequência? Quanto menos, mais estável." className="grade-method">
      <div className="grade-method__cols">
        <div className="grade-method__block">
          <ol className="grade-method__steps">
            {steps.map(({ title, text }) => (
              <li key={title} className="grade-method__step">
                <div>
                  <strong>{title}.</strong> {text}
                </div>
              </li>
            ))}
          </ol>
          <p className="grade-method__text">
            <strong>Serviço essencial</strong> {ESSENTIAL}
          </p>
        </div>
        <div className="grade-method__block">
          <h3 className="grade-method__title">Quanto mais estável a nota, menos anos de prejuízo depois</h3>
          <p className="seal-settings__note">
            Nota calculada só com 2010 a 2017 e conferida em 2018 a 2025, com {GRADE_CHECK.companies} empresas, sem os bancos.
          </p>
          <AccuracyTable />
          <h3 className="grade-method__title">O que ela não acerta</h3>
          <ul className="grade-method__limits">
            {NOT_RIGHT.map((text) => (
              <li key={text}>
                <TermText>{text}</TermText>
              </li>
            ))}
          </ul>
          <p className="grade-method__text">
            Se você não concordar, a sua nota vale no lugar da calculada.{" "}
            {assetsId !== null && (
              <button type="button" className="link-btn seal-line__action" onClick={() => jumpToSection(assetsId)}>
                Trocar uma nota
              </button>
            )}
          </p>
        </div>
      </div>
    </Panel>
  );
}

/** O fim do eixo das barras: o mesmo nas duas colunas, para elas se compararem. */
const AXIS_END = 40;

/** A conferência em tabela: a barra do zero e o valor na ponta. A tabela é o próprio gráfico, e o leitor de tela lê as células. */
function AccuracyTable() {
  return (
    <table className="accuracy">
      <caption className="sr-only">Parte dos anos com prejuízo de 2018 a 2025, pela nota calculada com 2010 a 2017</caption>
      <thead>
        <tr>
          <th scope="col">
            <span className="sr-only">Nota</span>
          </th>
          <th scope="col">Anos com prejuízo da operação</th>
          <th scope="col">Anos com prejuízo no fim do ano (lucro final)</th>
        </tr>
      </thead>
      <tbody>
        {SEAL_GRADES.map((grade, index) => (
          <tr key={grade}>
            <th scope="row">
              <span className="accuracy__grade">
                <GradeMark grade={grade} />
                {GRADE_TEXT[grade]}
              </span>
            </th>
            <AccuracyCell value={GRADE_CHECK.operation[grade]} index={index} />
            <AccuracyCell value={GRADE_CHECK.net[grade]} index={index + SEAL_GRADES.length} />
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function AccuracyCell({ value, index }: Readonly<{ value: number; index: number }>) {
  const size = { "--at": value / AXIS_END } as CSSProperties;
  return (
    <td>
      <span className="accuracy__cell" style={{ ...size, ...staggerIndex(index) }}>
        <span className="accuracy__bar chart-grow-x" aria-hidden="true" />
        <span className="accuracy__value">{formatPercent(value, 0)}</span>
      </span>
    </td>
  );
}

