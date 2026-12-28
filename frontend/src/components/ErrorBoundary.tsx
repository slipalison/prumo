import { Component, type ReactNode } from "react";

type ErrorBoundaryProps = {
  /** O que fica no lugar de quem caiu; `retry` desenha de novo. */
  fallback: (retry: () => void) => ReactNode;
  children: ReactNode;
};

/**
 * Segura o erro de uma parte que caiu ao desenhar (um dado num formato que ela
 * não esperava): sem isto, o React tira a tela inteira. Só pega o que quebra no
 * desenho; a rota que falhou é a própria consulta que diz. É classe porque o
 * React não tem isto em função.
 */
export class ErrorBoundary extends Component<ErrorBoundaryProps, { hasFailed: boolean }> {
  override state = { hasFailed: false };

  static getDerivedStateFromError() {
    return { hasFailed: true };
  }

  readonly #retry = () => this.setState({ hasFailed: false });

  override render() {
    return this.state.hasFailed ? this.props.fallback(this.#retry) : this.props.children;
  }
}
