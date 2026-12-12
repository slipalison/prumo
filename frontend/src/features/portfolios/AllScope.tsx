import { usePortfolioScope } from "../../app/portfolioScope";
import { IconWallet } from "../../components/icons";
import { Page, PageHeader, Panel } from "../../components/Layout";
import { plural } from "../../lib/format";
import "./portfolios.css";

type PortfolioChoicesProps = {
  label: (name: string) => string;
  /**
   * Antes de trocar (a tela inteira monta de novo na carteira escolhida): Carteira
   * › Aportes escreve no endereço que a folha de "Lançar compra" abre de novo lá.
   */
  onBeforeSelect?: (id: string) => void;
};

/** Os botões que trocam para uma carteira, um por carteira ativa. */
export function PortfolioChoices({ label, onBeforeSelect }: Readonly<PortfolioChoicesProps>) {
  const { portfolios, select } = usePortfolioScope();
  const choose = (id: string) => {
    onBeforeSelect?.(id);
    select(id);
  };
  return (
    <ul className="scope-choices">
      {portfolios.map((p) => (
        <li key={p.id}>
          <button type="button" className="chip scope-choices__item" aria-label={label(p.name)} onClick={() => choose(p.id)}>
            <IconWallet width={16} height={16} aria-hidden="true" />
            {p.name}
          </button>
        </li>
      ))}
    </ul>
  );
}

type AllScopeNoteProps = {
  /** O que fica de fora em "Todas", no fim da frase: "lançar um provento", "adicionar um ativo". */
  action: string;
};

/**
 * A frase que fica no lugar dos botões de escrita em "Todas": a soma é só de
 * leitura, e a escrita vale para uma carteira (cada uma tem metas, regras e
 * livro próprios). Os botões ao lado trocam para a carteira.
 */
export function AllScopeNote({ action }: Readonly<AllScopeNoteProps>) {
  const { portfolios } = usePortfolioScope();
  return (
    <div className="scope-note" role="note">
      <p className="scope-note__text">
        Em <strong>Todas</strong> você vê a soma das {portfolios.length} {plural(portfolios.length, ["carteira", "carteiras"])}.
        Para {action}, escolha uma:
      </p>
      <PortfolioChoices label={(name) => `Abrir ${name} para ${action}`} />
    </div>
  );
}

type ChoosePortfolioProps = {
  /** O nome da tela: "Aportar". */
  screen: string;
  /** Por que a tela vale para uma carteira só. */
  reason: string;
};

/** A tela que só existe numa carteira (Aportar), aberta em "Todas": pede a carteira. */
export function ChoosePortfolio({ screen, reason }: Readonly<ChoosePortfolioProps>) {
  return (
    <Page className="choose-portfolio">
      <PageHeader title={`${screen} em qual carteira?`} summary={reason} />
      <Panel title="Escolha a carteira" compact>
        <PortfolioChoices label={(name) => `${screen} em ${name}`} />
      </Panel>
    </Page>
  );
}
