import type { Portfolio } from "../../api/types";
import { Page, PageHeader } from "../../components/Layout";
import { NewsPanel } from "./NewsPanel";

/**
 * Agenda › Notícias (`#/agenda/noticias`): as manchetes das posições, do que a
 * pessoa segue e do mercado. Era uma visão do seletor da Agenda, mas não é o
 * mesmo dado visto de outro jeito (não tem data futura, nem os filtros e o
 * período da agenda): é outra função, com nome na navegação (docs/design.md,
 * "Nada escondido"). A resposta é o título do painel, que segue a lista e o
 * filtro.
 */
export function NewsScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  return (
    <Page className="agenda">
      <PageHeader
        title="O que saiu nas notícias?"
        info="As manchetes dos ativos da B3 da sua carteira, dos papéis que você segue e do mercado em geral: só o título, o veículo, a data, a capa e o link. Informa, não recomenda."
        infoLabel="Sobre as notícias"
      />
      <NewsPanel portfolio={portfolio} />
    </Page>
  );
}
