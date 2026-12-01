import { pagePath, type NavArea } from "../../app/navigation";
import { fold, glossaryHref, searchGlossary } from "../../lib/glossary";

/** Uma função do Prumo no mapa de "Tudo": o nome, onde fica e o que faz. */
export type Feature = {
  key: string;
  label: string;
  /** Onde fica, para quem lê: "Carteira", "Carteira › toque no ativo". Vazio quando o nome já diz. */
  where: string;
  description: string;
  href: string;
  keywords: readonly string[];
};

/** Um grupo de funções que não são páginas: moram dentro de uma tela ou estão em toda tela. */
export type FeatureGroup = {
  id: string;
  label: string;
  question: string;
  /** Cada função diz onde fica (o grupo junta coisas de lugares diferentes). */
  showWhere: boolean;
  features: readonly Feature[];
};

const inAsset = (key: string, label: string, description: string, keywords: readonly string[] = []): Feature => ({
  key: `ativo.${key}`,
  label,
  where: "Carteira › toque no ativo",
  description,
  href: "#/carteira",
  keywords,
});

/**
 * O que mora dentro da folha de cada ativo e em toda tela: não tem endereço
 * próprio (depende do ativo ou é um botão), mas tem nome, e o mapa e a busca
 * dizem como chegar. Função nova dentro de folha é uma linha aqui.
 */
export const INNER_FEATURES: readonly FeatureGroup[] = [
  {
    id: "ativo",
    label: "Em cada ativo",
    question: "Em Carteira, toque num ativo para abrir a folha dele.",
    showWhere: false,
    features: [
      inAsset("lancamentos", "Lançamentos", "Compras, vendas e saldo inicial do ativo, com preço médio, custo, resultado e lucro realizado.", ["compra", "venda", "livro", "preço médio", "saldo inicial"]),
      inAsset("transferir", "Transferir para outra carteira", "Leva parte da posição para outra carteira com o preço médio junto; não é venda para o imposto.", ["transferência", "mudar de carteira"]),
      inAsset("nota", "Nota e checklist", "Responda às suas perguntas e veja a nota que reparte o aporte; ou digite a nota.", ["critérios", "peso", "avaliar"]),
      inAsset("teto", "Teto de preço", "Sem teto, um valor seu ou um método que acompanha o preço (Bazin, Graham, valor patrimonial).", ["preço máximo", "Bazin", "Graham"]),
      inAsset("cadastro", "Quantidade, preço manual e imposto", "Ajuste a quantidade, use um preço seu quando não há cotação e diga como o ativo é tratado no imposto de renda.", ["editar", "preço manual", "negociado na B3"]),
      inAsset("fundamentos", "Fundamentos e histórico anual", "Indicadores do ativo hoje e ano a ano: lucro, receita, dívida, proventos, valor patrimonial.", ["P/L", "P/VP", "ROE", "DY", "margem", "dívida", "desconto de holding"]),
      inAsset("meses", "Meses em que costuma pagar", "Em que meses do ano o ativo pagou proventos nos últimos anos.", ["meses típicos", "calendário de proventos"]),
      inAsset("magico", "Número mágico do fundo", "Nos FIIs: quantas cotas fazem o rendimento do mês pagar uma cota nova.", ["FII", "cotas"]),
      inAsset("noticias", "Notícias do ativo", "As manchetes recentes do ativo, com veículo, data e link.", ["manchetes"]),
      inAsset("imoveis", "Imóveis do fundo", "Nos FIIs de tijolo: a lista de imóveis, por estado, e a vacância.", ["tijolo", "vacância", "inquilinos"]),
      inAsset("remover", "Remover da carteira", "Tira o ativo da carteira, com confirmação.", ["apagar", "excluir"]),
    ],
  },
  {
    id: "sempre",
    label: "Em toda tela",
    question: "Ficam na navegação ou no cabeçalho da tela.",
    showWhere: true,
    features: [
      {
        key: "sempre.carteira",
        label: "Trocar de carteira e ver “Todas”",
        where: "Junto da marca, com duas carteiras ou mais",
        description: "Escolha a carteira que as telas mostram, ou “Todas” para a soma, só de leitura.",
        href: "#/carteira/gerenciar",
        keywords: ["seletor", "soma das carteiras"],
      },
      {
        key: "sempre.olho",
        label: "Ocultar valores",
        where: "O olho, junto do tema",
        description: "Esconde todo valor em reais e toda quantidade, em todas as telas; os percentuais ficam.",
        href: "#/carteira",
        keywords: ["olho", "privacidade", "esconder", "mascarar"],
      },
      {
        key: "sempre.tema",
        label: "Tema claro, escuro ou do sistema",
        where: "Junto do olho",
        description: "Troca as cores do app; a escolha fica guardada neste navegador.",
        href: "#/carteira",
        keywords: ["modo escuro", "modo claro", "aparência"],
      },
      {
        key: "sempre.compartilhar",
        label: "Compartilhar a carteira",
        where: "Carteira › Posições, botão Compartilhar",
        description: "Gera um cartão em imagem ou PDF com a composição, só em percentuais por padrão.",
        href: "#/carteira",
        keywords: ["imagem", "PDF", "cartão", "exportar"],
      },
      {
        key: "sempre.provento",
        label: "Lançar provento à mão",
        where: "Renda › Proventos, botão Lançar provento",
        description: "Registre um dividendo, JCP ou rendimento que não veio da B3.",
        href: "#/renda",
        keywords: ["dividendo", "JCP", "rendimento"],
      },
      {
        key: "sempre.declaracao",
        label: "Declaração anual para copiar",
        where: "Impostos, painel da declaração",
        description: "Bens e Direitos, rendimentos, renda variável e DARFs do ano, com o texto pronto e o arquivo para baixar.",
        href: "#/impostos",
        keywords: ["IRPF", "bens e direitos", "informe", "CSV"],
      },
    ],
  },
];

/** As páginas de uma área como funções do mapa. */
export function areaFeatures(area: NavArea): Feature[] {
  return area.pages.map((page) => ({
    key: `${area.id}/${page.id}`,
    label: page.label,
    where: page.label === area.label ? "" : area.label,
    description: page.description,
    href: `#/${pagePath(area, page)}`,
    keywords: page.keywords ?? [],
  }));
}

/** Quão bem uma função responde à busca: 0 é o nome exato; -1, não responde. */
function rank(feature: Feature, needle: string): number {
  const label = fold(feature.label);
  if (label === needle) return 0;
  if (label.startsWith(needle)) return 1;
  if (label.includes(needle)) return 2;
  if (feature.keywords.some((keyword) => fold(keyword).includes(needle))) return 3;
  return fold(`${feature.where} ${feature.description}`).includes(needle) ? 4 : -1;
}

export type SearchResult = Pick<Feature, "key" | "label" | "where" | "description" | "href">;

/**
 * A busca de "Tudo": as funções (páginas e o que mora dentro delas) e os
 * termos do glossário que respondem ao que foi digitado, as funções primeiro.
 * Sem acento e sem caixa; vazia, não devolve nada (a tela mostra o mapa).
 */
export function searchFeatures(query: string, areas: readonly NavArea[]): SearchResult[] {
  const needle = fold(query.trim());
  if (needle === "") return [];
  const features = [...areas.flatMap(areaFeatures), ...INNER_FEATURES.flatMap((group) => group.features)]
    .map((feature) => ({ feature, rank: rank(feature, needle) }))
    .filter((one) => one.rank >= 0)
    .sort((a, b) => a.rank - b.rank)
    .map(({ feature }) => ({ key: feature.key, label: feature.label, where: feature.where, description: feature.description, href: feature.href }));
  const terms = searchGlossary(needle).map((entry) => ({
    key: `termo.${entry.id}`,
    label: entry.term,
    where: "Glossário",
    description: entry.what,
    href: glossaryHref(entry.id),
  }));
  return [...features, ...terms];
}
