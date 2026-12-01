import type { ComponentType, SVGProps } from "react";
import type { Portfolio } from "../api/types";

/*
 * Os tipos e as contas da navegação, sem importar tela nenhuma: quem lista as
 * áreas (`routes.tsx`) importa as telas, e as telas que precisam de um endereço
 * importam daqui, sem fechar um ciclo.
 */

/**
 * Uma página do app: tem nome na navegação e endereço próprio. É o segundo
 * nível (`#/<área>/<id>`); a primeira página de cada área também abre em
 * `#/<área>`.
 */
export type NavPage = {
  /** O segundo trecho do endereço. */
  id: string;
  /** O nome na navegação, no mapa de "Tudo" e no título da aba. Sem sigla solta. */
  label: string;
  /** Uma linha, na voz de quem usa: o que a página responde ou faz (o mapa de "Tudo" e a busca). */
  description: string;
  /** O que mais a pessoa pode digitar para achar a página: painéis, visões e sinônimos. */
  keywords?: readonly string[];
  Screen: ComponentType<{ portfolio: Portfolio }>;
  /**
   * A página só existe numa carteira (Aportar): em "Todas", ela inteira dá
   * lugar à escolha da carteira, com este motivo.
   */
  singleReason?: string;
  /**
   * O que a página grava e que vale para uma carteira só ("mudar as metas"). Com
   * ele, em "Todas" a página dá lugar à frase que pede a carteira; sem ele, abre
   * em "Todas" (é da pessoa, ou "Todas" tem a sua: objetivos, IR).
   */
  singleAction?: string;
};

/** Uma área: o primeiro nível da navegação, agrupada pela pergunta de quem usa. */
export type NavArea = {
  /** O primeiro trecho do endereço: `#/<id>`. */
  id: string;
  /** O nome no trilho e na barra de baixo. */
  label: string;
  /** A pergunta que a área responde (o título do grupo no mapa de "Tudo"). */
  question: string;
  Icon: ComponentType<SVGProps<SVGSVGElement>>;
  /** Fica na barra de baixo do celular (cabem seis com o nome); as outras se alcançam por "Tudo". */
  primary: boolean;
  /**
   * O endereço da primeira página é só `#/<área>` (a área e a página são a
   * mesma coisa para quem usa: "Carteira"). Sem isto, a primeira página tem o
   * próprio trecho (`#/ajustes/metas`), e `#/<área>` abre nela.
   */
  rootFirst: boolean;
  pages: readonly [NavPage, ...NavPage[]];
};

/** O endereço de uma página (sem o `#/`): `carteira`, `carteira/importar-b3`, `ajustes/metas`. */
export function pagePath(area: NavArea, page: NavPage): string {
  return area.rootFirst && area.pages[0] === page ? area.id : `${area.id}/${page.id}`;
}

/**
 * A página que um endereço abre: a área pelo primeiro trecho (a abertura, se
 * não existir) e a página pelo segundo (a primeira da área, se não existir).
 */
export function resolvePage(areas: readonly [NavArea, ...NavArea[]], areaId: string, pageId: string | null): { area: NavArea; page: NavPage } {
  const area = areas.find((entry) => entry.id === areaId) ?? areas[0];
  const page = area.pages.find((entry) => entry.id === pageId) ?? area.pages[0];
  return { area, page };
}

/** O título da aba do navegador: "Risco · Desempenho · Prumo"; "Aportar · Prumo" quando a área é a página. */
export function pageTitle(area: NavArea, page: NavPage): string {
  return page.label === area.label ? `${area.label} · Prumo` : `${page.label} · ${area.label} · Prumo`;
}
