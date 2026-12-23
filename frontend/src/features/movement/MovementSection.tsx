import { useRef, useState } from "react";
import { errorMessage } from "../../api/client";
import { useAssetMovement } from "../../api/movement";
import type { AssetMovement, MovementDay } from "../../api/movementTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { NearViewport } from "../../components/NearViewport";
import { Skeleton } from "../../components/Skeleton";
import { useMoney } from "../../lib/privacy";
import { hashQuery, useHash } from "../../lib/route";
import { ComputingFirst } from "./ComputingFirst";
import { MovementAnswer } from "./MovementAnswer";
import { MovementBlock, type HeadingTag } from "./MovementBlock";
import { MovementLive } from "./MovementLive";
import { MovementNews } from "./MovementNews";
import { MovementPeriods } from "./MovementPeriods";
import { MovementSource } from "./MovementSource";
import { arrivalAnnouncement, closureText, liveMoment, periodsTitle, sessionAnnouncement, sourceTitle } from "./movementStory";
import { COVERAGE_TEXT, hasReading, HOW_MEASURES, HOW_SCALE, pickerDay, READING_LABEL, TIP } from "./movementText";
import { MovementTimeline } from "./MovementTimeline";
import { MovementWhy } from "./MovementWhy";
import { SessionPicker } from "./SessionPicker";
import "./movement.css";

type MovementSectionProps = {
  symbol: string;
  /** Na folha do ativo a seção é uma aba: títulos um nível abaixo. */
  sheet?: boolean;
};

/**
 * O movimento do preço de um papel: o que houve no pregão, o nome da leitura e
 * o porquê, de onde veio, os 60 pregões e o que saiu perto do dia. A mesma
 * seção serve à Página do ativo e à aba Movimento da folha.
 */
export function MovementSection({ symbol, sheet = false }: Readonly<MovementSectionProps>) {
  const { query, overdue } = useAssetMovement(symbol);
  const movement = query.data;
  return (
    <Panel compact={sheet} title="Movimento do preço" titleAs={sheet ? "h3" : "h2"} info={TIP.section.text} infoLabel={TIP.section.label} className="movement-section">
      {query.isPending && <LoadingBody />}
      {query.isError && !movement && (
        <div className="movement-section__error">
          <p className="form-error" role="alert">
            Não consegui ler o movimento de {symbol} agora. {errorMessage(query.error)}
          </p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </div>
      )}
      {movement && <SectionBody key={symbol} movement={movement} overdue={overdue} titleAs={sheet ? "h4" : "h3"} />}
    </Panel>
  );
}

/** O lugar de cada bloco enquanto o dado chega: a frase, as duas colunas e a linha do tempo. */
function LoadingBody() {
  return (
    <div className="movement-section__loading" aria-hidden="true">
      <Skeleton height={44} radius={12} />
      <Skeleton height={96} radius={12} />
      <div className="movement-section__pair">
        <Skeleton height={220} radius={12} />
        <Skeleton height={220} radius={12} />
      </div>
      <Skeleton height={300} radius={12} />
    </div>
  );
}

/** O papel, e se o preço de hoje já demorou mais que as perguntas rápidas (`useAssetMovement`). */
type BodyProps = Readonly<{ movement: AssetMovement; overdue: boolean; titleAs: HeadingTag }>;

/** O que a seção mostra em cada caso: sem regra para o tipo, a primeira leitura a caminho, ou os pregões. */
function SectionBody({ movement, overdue, titleAs }: BodyProps) {
  const { coverage, session_state: state, days, symbol } = movement;
  if (coverage !== "covered") return <p className="movement-section__out">{COVERAGE_TEXT[coverage]}</p>;
  if (state.computing) return <ComputingFirst computing={state.computing} />;
  const last = days.at(-1);
  if (!last) return <p className="movement-section__out">Sem leitura: o Prumo ainda não tem nenhum pregão de {symbol}.</p>;
  return <Sessions movement={movement} overdue={overdue} last={last} titleAs={titleAs} />;
}

/** O pregão escolhido: o que a pessoa tocou, o que o endereço pede (`?pregao=`) ou o último. */
function useChosenDay(days: readonly MovementDay[], last: MovementDay) {
  const wanted = hashQuery(useHash()).get("pregao");
  const [picked, setPicked] = useState<{ wanted: string | null; session: string | null } | null>(null);
  // Um link novo para a mesma página vence a escolha de antes.
  const session = picked?.wanted === wanted ? picked.session : wanted;
  const day = days.find((d) => d.session === session) ?? last;
  // Escolher o último é voltar a acompanhá-lo: quando sair outro, a seção vai junto.
  const pick = (next: string) => setPicked({ wanted, session: next === last.session ? null : next });
  return { day, pick };
}

/** O que o leitor de tela ouve: a troca de pregão, e a leitura que saiu sozinha. */
function useAnnouncement(last: MovementDay, following: boolean, today: string) {
  const [state, setState] = useState({ last: last.session, text: "" });
  if (state.last !== last.session) setState({ last: last.session, text: following ? arrivalAnnouncement(last, today) : "" });
  return { text: state.text, say: (text: string) => setState({ last: last.session, text }) };
}

function lastLabel(isLast: boolean, waiting: boolean): string {
  if (!isLast) return "Pregão escolhido";
  return waiting ? "Último pregão com leitura" : "Último pregão";
}

function Sessions({ movement, overdue, last, titleAs }: BodyProps & Readonly<{ last: MovementDay }>) {
  const money = useMoney();
  const top = useRef<HTMLDivElement>(null);
  const { symbol, days, session_state: state, live } = movement;
  const { day, pick } = useChosenDay(days, last);
  const isLast = day.session === last.session;
  const { text, say } = useAnnouncement(last, isLast, state.today);
  const moment = liveMoment(state, live);
  const closure = isLast ? closureText(state) : null;
  const choose = (session: string) => {
    const next = days.find((d) => d.session === session);
    if (!next) return;
    pick(session);
    say(sessionAnnouncement(next));
  };
  const toWhy = () => {
    top.current?.scrollIntoView?.({ behavior: "instant", block: "start" });
    top.current?.focus({ preventScroll: true });
  };
  const read = hasReading(day.reading);
  return (
    <>
      <output className="sr-only">{text}</output>
      {isLast && moment && live && <MovementLive movement={movement} live={live} moment={moment} money={money} overdue={overdue} />}
      <div ref={top} tabIndex={-1} className="movement-section__top">
        <div className="movement-section__when">
          <p className="eyebrow">{lastLabel(isLast, moment !== null)}</p>
          {closure && <p className="movement-section__closure">{closure}</p>}
          {!isLast && (
            <button type="button" className="link-btn movement-section__back" onClick={() => choose(last.session)}>
              Voltar ao último pregão
            </button>
          )}
        </div>
        <SessionPicker
          options={days.map((d) => ({ session: d.session, label: `${pickerDay(d.session)} · ${READING_LABEL[d.reading]}` }))}
          value={day.session}
          onChange={choose}
          today={state.today}
        />
      </div>
      {/* Cada pregão monta o seu: o texto reentra e os desenhos crescem de novo do zero. */}
      <div key={day.session} className="movement-section__day m-enter">
        <MovementAnswer symbol={symbol} day={day} today={state.today} money={money} titleAs={titleAs} />
        {read && <MovementWhy movement={movement} day={day} money={money} titleAs={titleAs} />}
        {read && (
          <div className="movement-section__pair">
            <MovementBlock title={sourceTitle(day)} titleAs={titleAs}>
              <MovementSource movement={movement} day={day} />
            </MovementBlock>
            <MovementBlock title={periodsTitle(day)} titleAs={titleAs}>
              <MovementPeriods day={day} label={`${symbol} no dia, em 5 e em 20 pregões`} />
            </MovementBlock>
          </div>
        )}
      </div>
      <MovementTimeline movement={movement} selected={day.session} onSelect={choose} onWhy={toWhy} today={state.today} money={money} titleAs={titleAs} />
      <NearViewport height={320} className="movement-section__news">
        <MovementNews movement={movement} day={day} titleAs={titleAs} />
      </NearViewport>
      <HowToRead measures={HOW_MEASURES} scale={HOW_SCALE} />
    </>
  );
}
