import { notifyManager, useQueryClient } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { Panel } from "../../components/Layout";
import { cx } from "../../lib/cx";
import { StatLabel, StatMissing } from "../portfolio/StatParts";
import { PartError } from "./PartError";

/*
 * Cada parte do Início cai sozinha (docs/design.md, "Início › Estados"): o dado
 * que uma não sabe desenhar não leva as outras. No lugar dela ficam o nome e o
 * mesmo aviso de quando a rota falha.
 */

/** "Tentar de novo" com o dado buscado outra vez: com o mesmo, a parte cairia de novo. */
function useFreshRetry() {
  const client = useQueryClient();
  return (retry: () => void) => {
    // O que só ela lia ficou sem ninguém: sai do cache, e a parte o busca ao voltar.
    client.removeQueries({ type: "inactive" });
    // O que ela divide com outra parte continua em uso: espera a resposta nova e,
    // na fila dos avisos dela, que a tela já a tenha. Antes disso, cairia de novo.
    void client.refetchQueries({ type: "active" }).then(() => notifyManager.schedule(retry));
  };
}

type HomePartProps = {
  /** O que falhou, no fim da frase: "as altas e baixas", "os objetivos". */
  what: string;
  title: string;
  titleAs?: "h2" | "h3";
  /** O alvo do índice da tela e dos links de fora: continua existindo. */
  id?: string;
  className?: string;
  children: ReactNode;
};

/** Um painel do Início. */
export function HomePart({ what, id, className, children, ...panel }: Readonly<HomePartProps>) {
  const again = useFreshRetry();
  const target = id === undefined ? {} : { id, tabIndex: -1 };
  return (
    <ErrorBoundary
      fallback={(retry) => (
        <Panel className={cx("home-block", id !== undefined && "jump-target", className)} {...target} {...panel}>
          <PartError what={what} onRetry={() => again(retry)} />
        </Panel>
      )}
    >
      {children}
    </ErrorBoundary>
  );
}

type HomeNumberProps = {
  name: string;
  /** A classe que põe o número no lugar dele na grade do resumo. */
  className?: string;
  children: ReactNode;
};

/** Um número do resumo: caído, o travessão e o caminho para tentar de novo, como na rota que falha. */
export function HomeNumber({ name, className, children }: Readonly<HomeNumberProps>) {
  const again = useFreshRetry();
  return (
    <ErrorBoundary
      fallback={(retry) => (
        <section className={cx("stat-card", className)} aria-label={name}>
          <StatLabel>{name}</StatLabel>
          <StatMissing reason="Não consegui carregar este número agora." onRetry={() => again(retry)} />
        </section>
      )}
    >
      {children}
    </ErrorBoundary>
  );
}
