import { http, HttpResponse, type HttpHandler } from "msw";
import type { NewsItem } from "../api/newsTypes";
import { newsCover, newsHandler, newsItem } from "../test/newsHandlers";
import { drawCover } from "./demoCovers";

/*
 * As notícias da demonstração: três listas de manchetes FICTÍCIAS, de veículos
 * que não existem. Quatro em cada dez vêm sem capa, como no servidor, e a capa
 * de uma delas falha (a imagem responde 404).
 */

/** A matéria que diz ter capa, e a imagem não existe. */
const BROKEN = "broken-relatorio";

const holdings = (): NewsItem[] => [
  newsItem(2, "KNRI11 anuncia o rendimento de dezembro e mantém a ocupação dos prédios acima de 95%", "Diário Fictício", ["KNRI11"], "knri-rendimento", newsCover("city-knri")),
  newsItem(5, "Itaúsa (ITSA4) divulga o resultado do trimestre com lucro maior", "Folha Inventada", ["ITSA4"], "itsa-resultado"),
  newsItem(9, "HGLG11 e KNRI11 pagam rendimento no mesmo dia; veja quem recebe", "Veículo Alfa", ["HGLG11", "KNRI11"], "hglg-knri", newsCover("port-hglg")),
  newsItem(22, "Maxi Renda publica o relatório gerencial de novembro", "Veículo Alfa", ["MXRF11"], "mxrf-relatorio", newsCover(BROKEN)),
  newsItem(30, "BTLG11 compra galpão logístico no interior e emite novas cotas", "Diário Fictício", ["BTLG11"], "btlg-galpao", newsCover("factory-btlg")),
  newsItem(52, "Assembleia da ITSA4 aprova o pagamento de juros sobre o capital", "Gazeta de Mentira", ["ITSA4"], "itsa-assembleia"),
  newsItem(80, "KNRI11 renova contrato com o maior inquilino", null, ["KNRI11"], "knri-contrato"),
  newsItem(200, "Fundos de galpão: o que muda com a nova regra", "Folha Inventada", ["HGLG11", "BTLG11"], "galpoes-regra", newsCover("port-galpoes")),
];

const follows = (): NewsItem[] => [
  newsItem(1, "FORT3 inaugura fábrica e contrata 400 pessoas", "Diário Fictício", ["FORT3"], "fort-fabrica"),
  newsItem(6, "NOVA3 troca o presidente e mantém o plano de investimento para os próximos três anos", "Folha Inventada", ["NOVA3"], "nova-presidente", newsCover("board-nova")),
  newsItem(27, "GAMA11 e TIJO11 entram na carteira de um índice de fundos", "Veículo Alfa", ["GAMA11", "TIJO11"], "gama-indice"),
  newsItem(75, "BETA3 vence leilão de energia eólica", "Gazeta de Mentira", ["BETA3"], "beta-leilao", newsCover("hills-beta")),
  // A mesma matéria das posições: o Início não a repete.
  newsItem(9, "HGLG11 e KNRI11 pagam rendimento no mesmo dia; veja quem recebe", "Veículo Alfa", ["HGLG11"], "hglg-knri", newsCover("port-hglg")),
];

const market = (): NewsItem[] => [
  newsItem(1, "Bolsa fecha em alta com exportadoras e juros futuros em queda", "Diário Fictício", [], "bolsa-alta", newsCover("board-bolsa")),
  newsItem(3, "Banco central mantém a taxa básica e fala em cautela com os preços", "Folha Inventada", [], "juros-mantidos", newsCover("palace-juros")),
  newsItem(4, "Dólar recua pelo terceiro dia seguido", "Gazeta de Mentira", [], "dolar-recua"),
  newsItem(7, "FORT3 lidera as altas do dia; TIJO11 é a maior baixa entre os fundos", "Veículo Alfa", ["FORT3", "TIJO11"], "fort-lidera"),
  newsItem(20, "Safra recorde deve segurar o preço dos alimentos", "Diário Fictício", [], "safra", newsCover("hills-safra")),
  newsItem(44, "Movimento no maior porto do país cresce 8% no ano", "Folha Inventada", [], "porto", newsCover("port-porto")),
];

export const demoNewsHandlers: HttpHandler[] = [
  newsHandler(holdings, { follows, market }, ["XMPL"]),
  http.get("/api/v1/news/covers/:id", ({ params }) => {
    const id = String(params.id);
    if (id === BROKEN) return new HttpResponse(null, { status: 404 });
    return new HttpResponse(drawCover(id), { headers: { "Content-Type": "image/svg+xml" } });
  }),
];
