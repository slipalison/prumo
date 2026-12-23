import { useSealSettings } from "../../api/sealQueries";
import type { Seal, SealCriterion } from "../../api/sealTypes";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { GradeField } from "./GradeField";
import { GradeGuide } from "./GradeGuide";
import { GradeOrigin } from "./GradeOrigin";
import { StateMark } from "./SealIcons";
import { effectiveGrade, gradeIndex, noGradeReason, personGrade, scopesOf, type NoGrade, type ScopeOption, type ValidGrade } from "./sealGrades";
import { SEAL_COMPARE_HREF, SEAL_GRADES_HREF, SEAL_METHOD_HREF } from "./sealLinks";
import { segmentPath } from "./sealStory";
import { criterionInfo, CRITERION_NAME, FUND_GRADE_NOTE, GRADE_MEANING, limitLine, REASON_SHORT, sourceLine, stateText } from "./sealText";
import { StabilityWhy } from "./StabilityWhy";
import { accountOf, whySteps, whyTitle } from "./stabilityStory";
import type { SealFlow } from "./useSealFlow";
import { WhyNoGrade } from "./WhyNoGrade";
import "./seal.css";

type StabilityProps = { symbol: string; seal: Seal; criterion: SealCriterion; flow: SealFlow; pickerId: string };

/**
 * O critério da estabilidade, numa linha própria embaixo dos três de dado
 * público, em três blocos: a resposta (a nota que vale, de quem ela é e onde o
 * ativo está), o porquê da calculada e a nota da pessoa, que vale no lugar. A
 * ordem no código é a de uma coluna só; lado a lado, o limite, a fonte e os
 * caminhos fecham a coluna da resposta (seal.css).
 */
export function StabilityCriterion({ symbol, seal, criterion, flow, pickerId }: Readonly<StabilityProps>) {
  const settings = useSealSettings();
  const info = criterionInfo("segment", seal.kind);
  const index = settings.data ? gradeIndex(settings.data.grades) : null;
  const options = scopesOf(symbol, criterion, seal.kind);
  // As notas no ar respondem no toque, antes de o selo se refazer; sem elas, vale o que o selo diz.
  const valid = index ? effectiveGrade(options, index, criterion.calculated) : sealGrade(options, criterion);
  const own = index ? personGrade(options, index) !== null : criterion.source === "person";
  const noGrade = noGradeReason(seal.kind, criterion);
  return (
    <li className="seal-criterion seal-criterion--segment" data-criterion="segment">
      <div className="seal-criterion__name">
        {CRITERION_NAME.segment}
        <InfoTip label={info.label}>{info.text}</InfoTip>
      </div>
      <p className="seal-criterion__state">
        <StateMark state={criterion.state} />
        {stateText(criterion)}
      </p>
      <div className="seal-criterion__figure">
        <Answer valid={valid} criterion={criterion} />
        <p className="stability__place">{segmentPath(criterion).join(" › ")}</p>
      </div>
      <Why symbol={symbol} criterion={criterion} own={own} noGrade={noGrade} />
      {seal.kind !== "fund" && (
        <p className="stability__links">
          <a className="link-btn stability__link" href={SEAL_METHOD_HREF}>
            Como a nota é calculada
          </a>
          <a className="link-btn stability__link" href={SEAL_COMPARE_HREF}>
            Comparar os segmentos
          </a>
        </p>
      )}
      <div className="stability__own">
        <p className="stability__title">A sua nota</p>
        <OwnLead own={own} noGrade={noGrade} />
        {noGrade === "unclassified" && <GradeGuide density="ask" />}
        <OwnGrade symbol={symbol} seal={seal} criterion={criterion} flow={flow} pickerId={pickerId} />
        {(noGrade === null || noGrade === "waiting") && <GradeGuide density="ask" />}
        <a className="link-btn stability__link" href={SEAL_GRADES_HREF}>
          Ver todas as notas
        </a>
      </div>
      <div className="stability__foot">
        <p className="seal-criterion__limit">{limitLine(criterion)}.</p>
        <Source text={sourceLine(criterion)} />
      </div>
    </li>
  );
}

/** A nota pelo próprio selo, enquanto as da pessoa não chegam: a origem que ele já traz. */
function sealGrade(options: readonly ScopeOption[], { grade, source, grade_scope: scope }: SealCriterion): ValidGrade | null {
  if (!grade) return null;
  if (source === "calculated") return { scope: "calculated", grade };
  const from = options.find((o) => o.scope === scope);
  return from ? { scope: from.scope, key: from.key, grade } : null;
}

/** A nota no tamanho do número dos outros critérios; sem nota, o que falta. */
function Answer({ valid, criterion }: Readonly<{ valid: ValidGrade | null; criterion: SealCriterion }>) {
  if (!valid) return criterion.reason === "stability_not_read" ? <p className="seal-criterion__detail">{sentenceCase(REASON_SHORT.stability_not_read ?? "")}</p> : null;
  return (
    <>
      <GradeOrigin valid={valid} calculated={criterion.calculated} size="figure" />
      <p className="seal-criterion__detail">Quer dizer: {GRADE_MEANING[valid.grade]}.</p>
    </>
  );
}

const sentenceCase = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** O bloco do meio: a conta da calculada ou por que não há uma. No FII, as perguntas, que ajudam a pensar na da pessoa. */
function Why({ symbol, criterion, own, noGrade }: Readonly<{ symbol: string; criterion: SealCriterion; own: boolean; noGrade: NoGrade | null }>) {
  const { calculated } = criterion;
  return (
    <div className="stability__why">
      {calculated && (
        <StabilityWhy
          title={whyTitle(calculated.grade, own)}
          steps={whySteps(calculated, symbol, !criterion.segment)}
          account={accountOf(calculated)}
        />
      )}
      {noGrade === "fund" && (
        <>
          <GradeGuide density="short" />
          <p className="stability__text">{FUND_GRADE_NOTE}</p>
        </>
      )}
      {(noGrade === "waiting" || noGrade === "unclassified") && <WhyNoGrade reason={noGrade} />}
    </div>
  );
}

/** A abertura do bloco da pessoa: para que serve dar a nota, ou até quando ela fica. */
function OwnLead({ own, noGrade }: Readonly<{ own: boolean; noGrade: NoGrade | null }>) {
  const text = leadText(own, noGrade);
  return text ? <p className="stability__text">{text}</p> : null;
}

function leadText(own: boolean, noGrade: NoGrade | null): string {
  if (noGrade === "fund" || noGrade === "unclassified") return "";
  if (own) return "A sua nota fica até você tirar, mesmo que a calculada mude.";
  if (noGrade === "waiting") return "Você pode dar a sua já: ela vale no lugar da calculada quando ela chegar.";
  return "Se você não concordar com a calculada, a sua vale no lugar dela.";
}

/** O seletor e as pílulas esperam as notas da pessoa (é delas que sai o que está marcado); a resposta e o porquê, não. */
function OwnGrade({ symbol, seal, criterion, flow, pickerId }: Readonly<StabilityProps>) {
  const settings = useSealSettings();
  if (settings.isPending) return <Skeleton height={236} radius={16} />;
  if (!settings.data) {
    return (
      <p className="seal-line">
        <span className="seal-line__part">Não deu para carregar as suas notas.</span>
        <button type="button" className="link-btn seal-line__action" onClick={() => void settings.refetch()}>
          Tentar de novo
        </button>
      </p>
    );
  }
  return <GradeField symbol={symbol} seal={seal} criterion={criterion} settings={settings.data} flow={flow} pickerId={pickerId} />;
}

function Source({ text }: Readonly<{ text: string }>) {
  return text ? <p className="seal-criterion__source">{text}</p> : null;
}
