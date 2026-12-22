import { useId, type ReactElement } from "react";
import { errorMessage } from "../../api/client";
import { useSeal, useSealSettings } from "../../api/sealQueries";
import type { Seal, SealCriterion } from "../../api/sealTypes";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { TermById, TermText } from "../../components/TermText";
import { cx } from "../../lib/cx";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { YearBars } from "../fundamentals/YearBars";
import "../fundamentals/fundamentalsHistory.css";
import { BandScale } from "./BandScale";
import { GradeField } from "./GradeField";
import { GradeGuide } from "./GradeGuide";
import { SealLevel } from "./SealLevel";
import { SealLive } from "./SealLive";
import { StateMark } from "./SealIcons";
import { effectiveGrade, gradeIndex, gradeOriginText, scopesOf } from "./sealGrades";
import { SEAL_GRADES_HREF, SEAL_LIMITS_HREF, SEAL_SECTION_ID } from "./sealLinks";
import { debtYears, figureOf, needsGrade, profitSummary, reasonLine, sealHeadline, tagAlongReadings, yearFacts } from "./sealStory";
import { CRITERION_INFO, CRITERION_NAME, CRITERION_TERM, footerText, limitLine, noteText, PANEL_INFO, readsDeclared, sourceLine, stateText } from "./sealText";
import { useSealFlow, type SealFlow } from "./useSealFlow";
import "./seal.css";

type SealSectionProps = {
  symbol: string;
  /** Na folha do ativo a seção é uma aba: título um nível abaixo, sem âncora. */
  sheet?: boolean;
};

/**
 * O Selo Prumo de um ativo, com a conta aberta (docs/selo.md): o nível, a frase
 * que diz por quê, os três critérios de dado público lado a lado e, embaixo, o
 * segmento numa linha só dele, cada um com o estado, o número, o limite da
 * pessoa, o período e a fonte. A nota de segmento se dá aqui mesmo, ao lado das
 * três perguntas que ajudam a pensar nela, e grava no toque. A mesma seção serve
 * à Página do ativo e à aba Selo da folha.
 */
export function SealSection({ symbol, sheet = false }: Readonly<SealSectionProps>) {
  const query = useSeal(symbol);
  const flow = useSealFlow();
  const seal = query.data;
  return (
    <Panel
      id={sheet ? undefined : SEAL_SECTION_ID}
      tabIndex={sheet ? undefined : -1}
      compact={sheet}
      title="Selo Prumo"
      titleAs={sheet ? "h3" : "h2"}
      info={PANEL_INFO}
      className="seal-section"
      actions={
        <a className="link-btn seal-section__link" href={SEAL_LIMITS_HREF}>
          Mudar os limites
        </a>
      }
    >
      {query.isPending && <Skeleton height={320} radius={16} />}
      {query.isError && !seal && (
        <div className="seal-section__error">
          <p className="form-error" role="alert">
            Não consegui ler o selo de {symbol} agora. {errorMessage(query.error)}
          </p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {seal && <SealBody symbol={symbol} seal={seal} flow={flow} />}
      <SealLive live={flow.live} />
    </Panel>
  );
}

function SealBody({ symbol, seal, flow }: Readonly<{ symbol: string; seal: Seal; flow: SealFlow }>) {
  const pickerId = useId();
  // As perguntas param no alto, abaixo da barra fixa; as pílulas só puxam a tela
  // de volta se ficaram de fora (`nearest`): quando não cabem juntas, elas vencem.
  // O que as barras do alto e de baixo cobrem é o `scroll-margin` dos dois (seal.css).
  // Salto seco, sem rolagem suave: serve igual a quem pede menos movimento.
  const toPicker = () => {
    const picker = document.getElementById(pickerId);
    const guide = picker?.closest(".seal-criterion")?.querySelector(".grade-guide");
    guide?.scrollIntoView?.({ behavior: "instant", block: "start" });
    picker?.scrollIntoView?.({ behavior: "instant", block: "nearest" });
    picker?.querySelector("button")?.focus({ preventScroll: true });
  };
  return (
    <>
      <div className="seal-summary">
        <SealLevel seal={seal} size="title" />
        <p className="seal-summary__line">{sealHeadline(seal)}</p>
        {/* Numa coluna só, o segmento é o último de quatro: o botão leva direto a ele. */}
        {needsGrade(seal) && (
          <MagneticButton variant="soft" magnetic={false} className="seal-summary__jump" onClick={toPicker}>
            Dar a nota de segmento
          </MagneticButton>
        )}
      </div>
      {seal.criteria.length > 0 && (
        <ul className="seal-criteria">
          {seal.criteria.map((criterion) => (
            <Criterion key={criterion.criterion} symbol={symbol} seal={seal} criterion={criterion} flow={flow} pickerId={pickerId} />
          ))}
        </ul>
      )}
      <p className="seal-section__footer">{footerText(seal.criteria.length > 0 ? seal.computed_at : null)}</p>
    </>
  );
}

type CriterionProps = { symbol: string; seal: Seal; criterion: SealCriterion; flow: SealFlow; pickerId: string };

/**
 * Um critério: nome, estado, número, desenho, limite e fonte, sempre nesta ordem;
 * até o começo do desenho, na mesma altura dos vizinhos. No segmento, as
 * perguntas vêm antes das pílulas, na tela e na leitura; são texto fixo, à vista
 * mesmo enquanto as notas da pessoa não chegam.
 */
function Criterion({ symbol, seal, criterion, flow, pickerId }: Readonly<CriterionProps>) {
  const money = useMoney();
  const { criterion: code, state } = criterion;
  const info = CRITERION_INFO[code];
  const figure = figureOf(criterion);
  const reason = reasonLine(criterion, money);
  const note = noteText(criterion, money);
  const segment = code === "segment";
  // No tag along declarado, cada termo leva a marca uma vez: a do nome do critério já conta.
  const seen = readsDeclared(criterion) ? new Set(["tag-along"]) : undefined;
  return (
    <li className={cx("seal-criterion", segment && "seal-criterion--segment")} data-criterion={code}>
      <div className="seal-criterion__name">
        <TermById id={CRITERION_TERM[code]}>{CRITERION_NAME[code]}</TermById>
        <InfoTip label={info.label}>{info.text}</InfoTip>
      </div>
      <p className="seal-criterion__state">
        <StateMark state={state} />
        {stateText(code, state)}
      </p>
      <div className="seal-criterion__figure">
        {figure && <p className={cx("seal-criterion__value", segment && "seal-criterion__value--path")}>{figure.main}</p>}
        {figure?.detail && (
          <p className="seal-criterion__detail">
            <TermText>{figure.detail}</TermText>
          </p>
        )}
        {reason && <p className="seal-criterion__reason">{reason}</p>}
      </div>
      {segment && <GradeGuide density="short" />}
      <div className="seal-criterion__body">
        <CriterionDrawing criterion={criterion} money={money} />
        <TagAlongReadings criterion={criterion} seen={seen} />
        {segment && <SegmentGrade symbol={symbol} seal={seal} criterion={criterion} flow={flow} pickerId={pickerId} />}
        {note && <p className="seal-criterion__note">{note}</p>}
        {state !== "not_applicable" && <p className="seal-criterion__limit">{limitLine(criterion)}</p>}
        {segment ? <GradeOrigin symbol={symbol} seal={seal} criterion={criterion} /> : <CriterionSource criterion={criterion} seen={seen} />}
      </div>
    </li>
  );
}

/** Os termos que o critério já marcou; sem o conjunto, a frase sai sem marca nenhuma. */
type Marked = Readonly<{ criterion: SealCriterion; seen: Set<string> | undefined }>;

/** O período e a fonte, a legenda do que está acima; sem os dois, nenhuma linha. */
function CriterionSource({ criterion, seen }: Marked) {
  const text = sourceLine(criterion);
  return text ? <p className="seal-criterion__source">{seen ? <TermText seen={seen}>{text}</TermText> : text}</p> : null;
}

/** O desenho do critério: as barras do lucro, a régua dos limites e, na dívida, os cinco anos por extenso. */
function CriterionDrawing({ criterion, money }: Readonly<{ criterion: SealCriterion; money: Money }>): ReactElement | null {
  if (criterion.state === "not_applicable") return null;
  const { criterion: code } = criterion;
  if (code === "profit") return <ProfitBars criterion={criterion} money={money} />;
  if (code === "debt") {
    return (
      <>
        <BandScale criterion={criterion} />
        <DebtYears criterion={criterion} />
      </>
    );
  }
  return code === "vacancy" || code === "properties" || code === "leverage" ? <BandScale criterion={criterion} /> : null;
}

function ProfitBars({ criterion, money }: Readonly<{ criterion: SealCriterion; money: Money }>) {
  const years = yearFacts(criterion);
  if (years.length === 0) return null;
  const bars = years.map(({ year, value }) => {
    const text = value === null ? "sem número" : money.compact(value);
    return { year, value, text, title: `${year}: ${text}` };
  });
  return <YearBars bars={bars} label={profitSummary(criterion)} indicator="Lucro dos controladores" />;
}

function DebtYears({ criterion }: Readonly<{ criterion: SealCriterion }>) {
  const years = debtYears(criterion);
  if (years.length === 0) return null;
  return (
    <ul className="seal-years" aria-label="Dívida líquida/EBITDA por exercício">
      {years.map(({ year, text, key }) => (
        <li key={year} className={cx("seal-years__item", key && "is-key")}>
          <span className="seal-years__year">{year}</span> {text}
        </li>
      ))}
    </ul>
  );
}

/**
 * O que cada fonte diz do tag along declarado, com o dia de cada uma: a evidência
 * ao lado da conclusão, sempre à vista. Sem ícone por linha: o estado é um só, o
 * do alto da coluna.
 */
function TagAlongReadings({ criterion, seen }: Marked) {
  const titleId = useId();
  const readings = tagAlongReadings(criterion);
  if (!readings) return null;
  return (
    <div className="seal-readings">
      <p id={titleId} className="seal-readings__title">
        {readings.title}
      </p>
      <dl className="seal-readings__list" aria-labelledby={titleId}>
        {readings.lines.map(({ source, word, rest }) => (
          <div key={source}>
            <dt className="seal-readings__source">
              <TermText seen={seen}>{source}</TermText>
            </dt>
            <dd className="seal-readings__answer">
              <span className="seal-readings__word">{word}</span>
              <TermText seen={seen}>{rest}</TermText>
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** As pílulas da nota: esperam as notas da pessoa (é delas que sai o que está marcado). */
function SegmentGrade({ symbol, seal, criterion, flow, pickerId }: Readonly<CriterionProps>) {
  const settings = useSealSettings();
  if (settings.isPending) return <Skeleton height={176} radius={16} />;
  if (!settings.data) {
    return (
      <p className="seal-line">
        <span className="seal-line__part">Não consegui ler as suas notas agora.</span>
        <button type="button" className="link-btn seal-line__action" onClick={() => void settings.refetch()}>
          Tentar de novo
        </button>
      </p>
    );
  }
  return <GradeField symbol={symbol} seal={seal} criterion={criterion} settings={settings.data} flow={flow} pickerId={pickerId} />;
}

/** De onde vem a nota que vale, e o caminho para todas elas. */
function GradeOrigin({ symbol, seal, criterion }: Readonly<{ symbol: string; seal: Seal; criterion: SealCriterion }>) {
  const settings = useSealSettings();
  const valid = settings.data ? effectiveGrade(scopesOf(symbol, criterion, seal.kind), gradeIndex(settings.data.grades)) : null;
  return (
    <p className="seal-criterion__source seal-criterion__source--grade">
      {valid && <span>{gradeOriginText(valid)}</span>}
      <a className="link-btn seal-line__action" href={SEAL_GRADES_HREF}>
        Ver todas as notas
      </a>
    </p>
  );
}
