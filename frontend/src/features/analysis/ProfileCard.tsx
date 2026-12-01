import { useId } from "react";
import { HowToRead } from "../../components/HowToRead";
import { TermText } from "../../components/TermText";
import { termPieces } from "../../lib/termPieces";
import type { Analysis, Mix } from "../../api/analysisTypes";
import { InfoTip } from "../../components/InfoTip";
import { PROFILE_LABEL } from "../../lib/analysisText";
import { formatPercent } from "../../lib/format";
import { IDEAL_TOLERANCE } from "../../lib/ideal";
import { direction, relationWord } from "../../lib/story";

type Profile = Analysis["profile"];

/** A barra de uma mistura: renda fixa de um lado (listrada), renda variável do outro (lisa), os dois em texto. */
function MixBar({ title, mix, empty }: Readonly<{ title: string; mix: Mix | null; empty: string }>) {
  if (!mix) {
    return (
      <div className="mix">
        <p className="mix__title">{title}</p>
        <p className="mix__empty">{empty}</p>
      </div>
    );
  }
  const fixed = formatPercent(mix.fixed_income);
  const variable = formatPercent(mix.variable);
  return (
    <div className="mix">
      <p className="mix__title">
        {title}: <strong>{PROFILE_LABEL[mix.profile]}</strong>
      </p>
      <div // NOSONAR: barra de proporção desenhada com spans; <img> pediria um arquivo, e o role="img" com aria-label é o que a nomeia
        className="mix__bar chart-draw"
        role="img"
        aria-label={`${title}: perfil ${PROFILE_LABEL[mix.profile].toLowerCase()}, renda fixa ${fixed}, renda variável ${variable}`}
      >
        <span className="mix__fixed" style={{ width: `${mix.fixed_income}%` }} />
        <span className="mix__variable" style={{ width: `${mix.variable}%` }} />
      </div>
      <p className="mix__legend">
        <span>
          <i className="mix__dot mix__dot--fixed" aria-hidden="true" /> Renda fixa {fixed}
        </span>
        <span>
          <i className="mix__dot mix__dot--variable" aria-hidden="true" /> Renda variável {variable}
        </span>
      </p>
    </div>
  );
}

/**
 * Quanto a renda variável de agora está acima ou abaixo da meta, em uma frase.
 * "No perfil" usa a mesma folga do selo "abaixo do ideal" da Carteira
 * (`IDEAL_TOLERANCE`), para as duas telas nunca se contradizerem.
 */
function comparison(profile: Profile): { text: string; off: boolean } | null {
  const { current, target } = profile;
  if (!current || !target) return null;
  const gap = current.variable - target.variable;
  if (Math.abs(gap) <= IDEAL_TOLERANCE) return { text: "A sua carteira está no perfil que as suas metas pedem.", off: false };
  const points = formatPercent(Math.abs(gap), 1).replace("%", " p.p.");
  return { text: `A renda variável está ${points} ${relationWord(direction(gap))} do que as suas metas pedem.`, off: true };
}

/**
 * Perfil de risco, compacto, dentro do veredito: onde a carteira está entre
 * renda fixa e renda variável, o rótulo que isso merece e o mesmo para as
 * metas, para comparar o atual com o desejado. Os limiares do Prumo ficam no ⓘ.
 */
export function ProfileCard({ profile }: Readonly<{ profile: Profile }>) {
  const titleId = useId();
  const note = comparison(profile);
  const conservative = formatPercent(profile.conservative_max, 0);
  const moderate = formatPercent(profile.moderate_max, 0);

  return (
    <section className="profile" aria-labelledby={titleId}>
      <div className="profile__head">
        <h2 id={titleId} className="profile__title">
          Perfil de risco
        </h2>
        <InfoTip label="Como o perfil de risco é calculado" align="start">
          Renda fixa são Renda Fixa e Renda Fixa Internacional; o resto é renda variável. Pelos limiares do Prumo, até{" "}
          {conservative} em renda variável é conservador, até {moderate} é moderado e acima disso é arrojado.
        </InfoTip>
      </div>
      <MixBar title="Agora" mix={profile.current} empty="Ainda não há ativos com valor." />
      <MixBar
        title="Suas metas"
        mix={profile.target}
        empty="Defina as metas por classe, em Ajustes › Metas por classe, para comparar com o que você tem."
      />
      {note && (
        <p className="profile__note">
          <TermText pieces={termPieces(note.text)} />
          {/* A distância de cada classe até a meta está na Carteira: aqui só a soma da renda variável. */}
          {note.off && (
            <>
              {" "}
              <a className="profile__link" href="#/carteira">
                Ver por classe na Carteira
              </a>
            </>
          )}
        </p>
      )}
      <HowToRead
        measures="A divisão da carteira entre renda fixa (Renda Fixa e Renda Fixa Internacional) e renda variável (o resto), agora e nas suas metas por classe."
        scale={`Até ${conservative} em renda variável o Prumo chama de conservador, até ${moderate} de moderado e acima disso de arrojado. É o nome da mistura: não diz se ela serve para você.`}
      />
    </section>
  );
}
