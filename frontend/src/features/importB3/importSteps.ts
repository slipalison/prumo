/*
 * Os passos da importação da B3 (docs/design.md, "Carteira › Importar da B3"):
 * a mesma página de sempre, com o caminho numerado e nomeado no alto e o passo
 * de agora marcado. É a visibilidade do estado: a pessoa vê onde está e o que
 * falta, sem um assistente novo. Função pura, testada à parte.
 */

export type ImportStepId = "send" | "portfolios" | "review" | "import";

export type ImportStepState = "done" | "current" | "upcoming";

export type ImportStep = { id: ImportStepId; number: number; label: string; state: ImportStepState };

/** O que a tela sabe agora, sem nada do servidor além do que a prévia já trouxe. */
export type ImportProgress = {
  /** Mais de uma carteira ativa (ou a prévia trouxe corretoras para escolher): o passo "Carteiras" existe. */
  several: boolean;
  /** Há prévia na tela. */
  previewed: boolean;
  /** Corretoras ainda sem carteira, na prévia. */
  waiting: number;
  /** A prévia está pronta para gravar (sem conflito nem classe por confirmar). */
  ready: boolean;
  /** Uma escolha mudou depois da prévia: falta atualizar. */
  dirty: boolean;
  /** Quantos lançamentos e proventos o Importar gravaria. */
  writes: number;
  /** A importação foi gravada. */
  done: boolean;
};

const LABELS: Record<ImportStepId, string> = {
  send: "Enviar",
  portfolios: "Carteiras",
  review: "Conferir",
  import: "Importar",
};

/** O passo de agora: o primeiro que ainda pede algo da pessoa. `null` depois de gravar. */
function currentStep(progress: ImportProgress): ImportStepId | null {
  if (progress.done) return null;
  if (!progress.previewed) return "send";
  if (progress.several && progress.waiting > 0) return "portfolios";
  if (progress.dirty || !progress.ready || progress.writes === 0) return "review";
  return "import";
}

/**
 * Os passos, na ordem da página: Enviar, Carteiras (só com mais de uma), Conferir
 * e Importar, cada um feito, de agora ou por vir. Depois de gravar, todos feitos.
 */
export function importSteps(progress: ImportProgress): ImportStep[] {
  const ids: ImportStepId[] = progress.several ? ["send", "portfolios", "review", "import"] : ["send", "review", "import"];
  const current = currentStep(progress);
  const at = current === null ? ids.length : ids.indexOf(current);
  return ids.map((id, index) => ({
    id,
    number: index + 1,
    label: LABELS[id],
    state: index < at ? "done" : index === at ? "current" : "upcoming",
  }));
}
