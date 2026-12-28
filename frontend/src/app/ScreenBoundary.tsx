import type { ReactNode } from "react";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { Page, PageHeader, Panel } from "../components/Layout";
import { PartError } from "../components/PartError";
import { useFreshRetry } from "../lib/useFreshRetry";

type ScreenBoundaryProps = {
  /** O nome da tela na navegação. */
  name: string;
  /** O endereço inteiro: qualquer mudança nele limpa o erro. */
  hash: string;
  /** Onde fica o Início; sem ele (já é o Início), o aviso só tem "Tentar de novo". */
  homeHref?: string;
  /** Depois de "Tentar de novo": o botão some, e o foco precisa de um lugar. */
  onRetried: () => void;
  children: ReactNode;
};

/**
 * Uma tela que caiu ao desenhar (um dado num formato que ela não esperava): a
 * navegação fica de pé, e no lugar do conteúdo ficam o nome da tela, o aviso e
 * dois caminhos. É a rede do app inteiro; onde cabe perder menos que a tela, a
 * parte tem a própria barreira (o Início, `HomePart`).
 */
export function ScreenBoundary({ name, hash, homeHref, onRetried, children }: Readonly<ScreenBoundaryProps>) {
  const again = useFreshRetry();
  const recover = (retry: () => void) => () =>
    again(() => {
      retry();
      onRetried();
    });
  return (
    <ErrorBoundary
      resetKey={hash}
      renderFallback={(retry) => (
        <Page>
          <PageHeader title={name} />
          <Panel aria-label={name}>
            <PartError what={`“${name}”`} onRetry={recover(retry)}>
              {homeHref !== undefined && (
                <a className="link-btn" href={homeHref}>
                  Ir para o Início
                </a>
              )}
            </PartError>
          </Panel>
        </Page>
      )}
    >
      {children}
    </ErrorBoundary>
  );
}
