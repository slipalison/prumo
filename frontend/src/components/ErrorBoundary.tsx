import { Component, type ReactNode } from "react";

type ErrorBoundaryProps = {
  /** O que fica no lugar de quem caiu; `retry` desenha de novo. */
  renderFallback: (retry: () => void) => ReactNode;
  /** Quando muda, o erro é esquecido e os filhos desenham de novo (a tela, quando o endereço muda). */
  resetKey?: string;
  children: ReactNode;
};

type ErrorBoundaryState = { hasFailed: boolean; resetKey: string | undefined };

/**
 * Segura o erro de uma parte que caiu ao desenhar (um dado num formato que ela
 * não esperava): sem isto, o React tira a tela inteira. Só pega o que quebra no
 * desenho; a rota que falhou é a própria consulta que diz. É classe porque o
 * React não tem isto em função.
 */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  override state: ErrorBoundaryState = { hasFailed: false, resetKey: this.props.resetKey };

  static getDerivedStateFromError() {
    return { hasFailed: true };
  }

  static getDerivedStateFromProps({ resetKey }: ErrorBoundaryProps, state: ErrorBoundaryState) {
    return resetKey === state.resetKey ? null : { hasFailed: false, resetKey };
  }

  readonly #retry = () => this.setState({ hasFailed: false });

  override render() {
    return this.state.hasFailed ? this.props.renderFallback(this.#retry) : this.props.children;
  }
}
