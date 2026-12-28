import { notifyManager, useQueryClient } from "@tanstack/react-query";

/**
 * O "Tentar de novo" de quem caiu ao desenhar (`ErrorBoundary`), com o dado
 * buscado outra vez: com o mesmo, cairia de novo.
 */
export function useFreshRetry() {
  const client = useQueryClient();
  return (retry: () => void) => {
    // O que só ela lia ficou sem ninguém: sai do cache, e a parte o busca ao voltar.
    client.removeQueries({ type: "inactive" });
    // O que ela divide com outra parte continua em uso: espera a resposta nova e,
    // na fila dos avisos dela, que a tela já a tenha. Antes disso, cairia de novo.
    void client.refetchQueries({ type: "active" }).then(() => notifyManager.schedule(retry));
  };
}
