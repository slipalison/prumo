import { useState, type ReactNode } from "react";
import type { Portfolio } from "../../api/types";
import { GlassCard } from "../../components/GlassCard";
import { IconSparkle } from "../../components/icons";
import { MagneticButton } from "../../components/MagneticButton";
import { Plumb } from "../../components/Plumb";
import { ratingIntro } from "../../lib/rating";
import { RateAssetSheet, type RatingTarget } from "../portfolio/RateAssetSheet";
import { Onboarding } from "./Onboarding";

type WelcomeProps = {
  onStart: () => void;
  /** `h1` onde o convite é a tela inteira (Aportar); `h2` onde ele é um bloco dela (Início). */
  titleAs?: "h1" | "h2";
};

/** O convite de quem ainda não tem ativo nenhum. */
export function Welcome({ onStart, titleAs: Title = "h1" }: Readonly<WelcomeProps>) {
  return (
    <GlassCard as="section" className="welcome" aria-labelledby="welcome-title">
      <Plumb state="idle" size={110} label="Prumo esperando a carteira" />
      <Title id="welcome-title" className="welcome__title">
        Vamos colocar sua carteira no prumo
      </Title>
      <p className="welcome__text">
        Em três passos: seu perfil, o primeiro ativo, e pronto — a partir daí você só diz quanto vai aportar.
      </p>
      <MagneticButton onClick={onStart} className="wide">
        <IconSparkle /> Montar minha carteira
      </MagneticButton>
    </GlassCard>
  );
}

type FirstUseProps = {
  portfolio: Portfolio;
  /** "Calcular meu primeiro aporte", no fim do assistente, onde a calculadora não está nesta tela. */
  onCalculate?: () => void;
  /** A tela; `start` abre o assistente. */
  children: (start: () => void) => ReactNode;
};

/**
 * O assistente de primeiro uso em volta de uma tela. Ele fica fora do que a tela
 * mostra: quando o primeiro ativo entra, a tela troca o convite pelo conteúdo, e
 * o assistente precisa continuar aberto para o passo final.
 */
export function FirstUse({ portfolio, onCalculate, children }: Readonly<FirstUseProps>) {
  const [open, setOpen] = useState(false);
  const [rating, setRating] = useState<RatingTarget>(null);
  return (
    <>
      {children(() => setOpen(true))}
      <Onboarding
        open={open}
        portfolio={portfolio}
        onClose={() => setOpen(false)}
        onCalculate={() => {
          setOpen(false);
          onCalculate?.();
        }}
        onRateAsset={(asset) => {
          setOpen(false);
          setRating({ asset, intro: ratingIntro(asset) });
        }}
      />
      <RateAssetSheet target={rating} portfolio={portfolio} onClose={() => setRating(null)} />
    </>
  );
}
