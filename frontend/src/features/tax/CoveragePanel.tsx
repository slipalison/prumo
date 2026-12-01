import { errorMessage } from "../../api/client";
import { Panel } from "../../components/Layout";
import { Term } from "../../components/Term";
import { coveredItems, NOT_COVERED } from "./coverage";
import { useTaxRules } from "./useTax";

/**
 * O que o IR do Prumo cobre no ano, com a regra e a fonte de cada linha (da
 * tabela do servidor), e o que fica fora, com o porquê. Aberto, no fim da
 * Declaração anual: é o limite do que a conta do Prumo garante, e quem confere
 * a declaração precisa dele à vista (docs/design.md, "Recolher, cortar ou apagar
 * conta como tirar").
 */
export function CoveragePanel({ year }: Readonly<{ year: number }>) {
  const rules = useTaxRules(year);
  const covered = rules.data ? coveredItems(rules.data) : [];
  return (
    <Panel
      compact
      title="O que o Prumo cobre"
      subtitle={rules.data ? `${covered.length} itens calculados em ${year} e ${NOT_COVERED.length} fora da conta` : `${NOT_COVERED.length} itens fora da conta`}
    >
      <h3 className="tax-subtitle">Calcula em {year}</h3>
      <p className="field__hint tax-fold-text">
        Cada linha diz a regra e a fonte: a lei, a instrução normativa ou o guia de perguntas da Receita, citados como{" "}
        <Term id="fontes-receita">IN RFB e P&amp;R</Term>.
      </p>
      {rules.isError && <p className="field__hint tax-fold-text">{errorMessage(rules.error)}</p>}
      <ul className="tax-coverage" aria-label={`O que o Prumo calcula em ${year}`}>
        {covered.map((item) => (
          <li key={item.id}>
            <strong>{item.title}</strong>
            <span>{item.detail}</span>
            <span className="tax-source">Fonte: {item.source}</span>
          </li>
        ))}
      </ul>
      <h3 className="tax-subtitle">Fica fora da conta</h3>
      <ul className="tax-coverage" aria-label="O que o Prumo não calcula">
        {NOT_COVERED.map((item) => (
          <li key={item.id}>
            <strong>{item.title}</strong>
            <span className="field__hint">{item.why}</span>
          </li>
        ))}
      </ul>
    </Panel>
  );
}
