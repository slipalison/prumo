import type { Portfolio } from "../../api/types";
import { Page, PageHeader } from "../../components/Layout";
import { NewsPanel } from "./NewsPanel";

/**
 * Agenda › Notícias dos seus ativos (`#/agenda/noticias`): as manchetes que
 * citam os ativos da carteira. Era uma visão do seletor da Agenda, mas não é o
 * mesmo dado visto de outro jeito (não tem data futura, nem os filtros e o
 * período da agenda): é outra função, com nome na navegação (docs/design.md,
 * "Nada escondido"). A resposta é o título do painel, que segue o filtro.
 */
export function NewsScreen({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  return (
    <Page className="agenda">
      <PageHeader
        title="O que saiu sobre os seus ativos?"
        info="As manchetes que citam os ativos da B3 da sua carteira: só o título, o veículo, a data e o link. Informa, não recomenda."
        infoLabel="Sobre as notícias"
      />
      <NewsPanel portfolio={portfolio} />
    </Page>
  );
}
