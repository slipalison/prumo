import { HowToReadToggle } from "../../components/HowToRead";
import { Page, PageHeader } from "../../components/Layout";
import { IncomeProjectionPanel } from "./IncomeProjectionPanel";

/**
 * Renda › Projeção (`#/renda/projecao`): quanto a carteira de hoje pode pagar
 * nos próximos 12 ou 24 meses, em três cenários. É cenário com premissas, não
 * a renda recebida (Proventos) nem o que já passou (Histórico): por isso mora
 * numa página própria. A resposta é o título do primeiro bloco (o cenário base).
 */
export function IncomeProjectionScreen() {
  return (
    <Page className="income">
      <PageHeader
        title="Quanto a carteira pode pagar daqui para a frente?"
        info="Um cenário com premissas à vista (o CDI e o IPCA esperados pelo Focus), não uma promessa: parte da carteira de hoje e não conta compras, vendas nem cortes futuros. Informa, não recomenda."
        infoLabel="Sobre a projeção da renda"
        actions={<HowToReadToggle />}
      />
      <IncomeProjectionPanel />
    </Page>
  );
}
