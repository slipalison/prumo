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

/** Um grupo de funções que não são páginas: moram na folha do ativo, estão em toda tela ou abrem por um botão. */
export type FeatureGroup = {
  id: string;
  label: string;
  question: string;
  /** Cada função diz onde fica (o grupo junta coisas de lugares diferentes). */
  showWhere: boolean;
  features: readonly Feature[];
};

/** As abas da folha do ativo, com o nome que a pessoa vê (o endereço guarda a aberta em `?aba=`). */
const ASSET_TABS = {
  posicao: "Posição",
  nota: "Nota",
  lancamentos: "Lançamentos",
  movimento: "Movimento",
  selo: "Selo",
  fundamentos: "Fundamentos",
  proventos: "Proventos",
  noticias: "Notícias",
  imoveis: "Imóveis",
} as const;

const inAsset = (
  key: string,
  tab: keyof typeof ASSET_TABS,
  label: string,
  description: string,
  keywords: readonly string[] = [],
): Feature => ({
  key: `ativo.${key}`,
  label,
  where: `Carteira › toque no ativo › aba ${ASSET_TABS[tab]}`,
  description,
  href: `#/carteira?aba=${tab}`,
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
    question: "Em Carteira, toque num ativo para abrir a folha dele: cada parte é uma aba com nome.",
    showWhere: false,
    features: [
      inAsset("lancamentos", "lancamentos", "Lançamentos", "Compras, vendas e saldo inicial do ativo, com preço médio, custo, resultado e lucro realizado.", ["compra", "venda", "livro", "preço médio", "saldo inicial"]),
      inAsset("aportes", "lancamentos", "Ver nos aportes", "As compras do ativo como aportes, desde o começo: Carteira › Aportes abre com o filtro do ativo.", ["aportes do ativo", "histórico de compras"]),
      inAsset("transferir", "lancamentos", "Transferir para outra carteira", "Leva parte da posição para outra carteira com o preço médio junto; não é venda para o imposto.", ["transferência", "mudar de carteira"]),
      inAsset("nota", "nota", "Nota e checklist", "Responda às suas perguntas e veja a nota que reparte o aporte; ou digite a nota.", ["critérios", "peso", "avaliar"]),
      inAsset("teto", "posicao", "Teto de preço", "Sem teto, um valor seu ou um método que acompanha o preço (Bazin, Graham, valor patrimonial); de todos os ativos de uma vez em Análise › Referências de preço.", ["preço máximo", "Bazin", "Graham", "referências de preço"]),
      inAsset("cadastro", "posicao", "Quantidade, preço manual e imposto", "Ajuste a quantidade, use um preço seu quando não há cotação e diga como o ativo é tratado no imposto de renda.", ["editar", "preço manual", "negociado na B3"]),
      inAsset("movimento", "movimento", "Movimento do preço", "De quantos negócios saiu o preço do ativo, se foi fora do comum para ele, e se foi o papel, o setor ou o mercado.", ["euforia", "pânico", "volume", "negócios"]),
      inAsset("selo", "selo", "Selo Prumo", "Em que critérios a ação ou o FII atende, com o número, o limite e a fonte; a nota de estabilidade vem calculada nas ações, com a conta à vista, e a sua se dá ali mesmo.", ["selo", "lucro", "dívida", "tag along", "vacância", "alavancagem", "segmento", "estabilidade"]),
      inAsset("fundamentos", "fundamentos", "Fundamentos e histórico anual", "Indicadores do ativo hoje e ano a ano: lucro, receita, dívida, proventos, valor patrimonial.", ["P/L", "P/VP", "ROE", "DY", "margem", "dívida", "desconto de holding"]),
      inAsset("meses", "proventos", "Meses em que costuma pagar", "Em que meses do ano o ativo pagou proventos nos últimos anos.", ["meses típicos", "calendário de proventos"]),
      inAsset("magico", "proventos", "Número mágico do fundo", "Nos FIIs: quantas cotas fazem o rendimento do mês pagar uma cota nova.", ["FII", "cotas"]),
      inAsset("noticias", "noticias", "Notícias do ativo", "As manchetes recentes do ativo, com veículo, data e link.", ["manchetes"]),
      inAsset("imoveis", "imoveis", "Imóveis do fundo", "Nos FIIs de tijolo: a lista de imóveis, por estado, e a vacância.", ["tijolo", "vacância", "inquilinos"]),
      inAsset("remover", "posicao", "Remover da carteira", "Tira o ativo da carteira, com confirmação.", ["apagar", "excluir"]),
    ],
  },
  {
    id: "sempre",
    label: "Em toda tela",
    question: "Ficam na navegação ou no cabeçalho, em qualquer tela.",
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
        description: "Esconde todo valor em reais e toda quantidade, em todas as telas; os percentuais ficam. O nome abre ao passar o ponteiro ou ao tocar.",
        href: "#/carteira",
        keywords: ["olho", "privacidade", "esconder", "mascarar"],
      },
      {
        key: "sempre.tema",
        label: "Tema claro, escuro ou do sistema",
        where: "Junto do olho",
        description: "Troca as cores do app entre escuro, claro e o do sistema; a escolha fica guardada neste navegador. Cada toque passa ao próximo.",
        href: "#/carteira",
        keywords: ["modo escuro", "modo claro", "aparência"],
      },
      {
        key: "sempre.busca",
        label: "Buscar uma função ou um termo",
        where: "Tecla / ou Ctrl/⌘ + K, de qualquer tela",
        description: "Abre Tudo com o cursor na busca: digite o nome, um sinônimo ou uma sigla e aperte Enter para abrir o primeiro resultado.",
        href: "#/tudo",
        keywords: ["atalho", "teclado", "procurar", "achar"],
      },
      {
        key: "sempre.comoler",
        label: "Mostrar ou esconder o “Como ler”",
        where: "Botão Como ler, no cabeçalho das telas de análise e no fim do Glossário",
        description: "Liga e desliga, em todas as telas, as linhas que dizem o que a análise mede e como ler a escala; “O seu número” fica sempre.",
        href: "#/tudo/glossario?grupo=explicacoes",
        keywords: ["explicações", "ajuda", "ler o gráfico", "esconder explicação"],
      },
    ],
  },
  {
    id: "botoes",
    label: "Dentro das telas",
    question: "Abrem por um botão ou um link da tela, numa folha por cima dela.",
    showWhere: true,
    features: [
      {
        key: "botoes.adicionar",
        label: "Adicionar ativo",
        where: "Carteira › Posições, botão Adicionar ativo",
        description: "Busque o ticker ou digite o nome, diga a classe e a quantidade; a nota e os lançamentos vêm depois, na folha do ativo.",
        href: "#/carteira",
        keywords: ["novo ativo", "incluir ativo", "cadastrar", "comprar pela primeira vez"],
      },
      {
        key: "botoes.registrar",
        label: "Registrar o aporte",
        where: "Aportar, depois de calcular: marque o que comprou",
        description: "Grava as compras do plano no livro de cada ativo, com a quantidade e o preço que você pagou de verdade.",
        href: "#/aportar",
        keywords: ["comprei", "confirmar compra", "gravar aporte", "lançar compra"],
      },
      {
        key: "botoes.lancar-compra",
        label: "Lançar compra",
        where: "Carteira › Aportes, botão Lançar compra",
        description: "Escolha o ativo da carteira e preencha a compra no formulário do livro dele; a página dos aportes lê de novo em seguida.",
        href: "#/carteira/aportes",
        keywords: ["nova compra", "registrar compra", "comprei", "lançamento"],
      },
      {
        key: "botoes.compartilhar",
        label: "Compartilhar a carteira",
        where: "Carteira › Posições, botão Compartilhar",
        description: "Gera um cartão em imagem ou PDF com a composição, só em percentuais por padrão.",
        href: "#/carteira",
        keywords: ["imagem", "PDF", "cartão", "exportar"],
      },
      {
        key: "botoes.provento",
        label: "Lançar provento à mão",
        where: "Renda › Proventos, botão Lançar provento",
        description: "Registre um dividendo, JCP ou rendimento que não veio da B3.",
        href: "#/renda",
        keywords: ["dividendo", "JCP", "rendimento"],
      },
      {
        key: "botoes.meta-renda",
        label: "Meta de renda mensal",
        where: "Renda › Proventos, botão Definir meta ou Editar meta",
        description: "Diga quanto quer receber por mês: o mês a mês passa a ser lido contra essa linha.",
        href: "#/renda",
        keywords: ["definir meta", "editar meta", "renda por mês", "quanto quero receber"],
      },
      {
        key: "botoes.estimativa-por-ativo",
        label: "Estimativa de renda por ativo",
        where: "Renda › Proventos, “Ver todos os ativos” na estimativa",
        description: "A lista inteira da estimativa: cotas, o que cada cota pagou em 12 meses, a renda por mês e a média de 5 anos de cada ativo.",
        href: "#/renda",
        keywords: ["estimativa", "renda por ativo", "média de 5 anos", "acima do habitual"],
      },
      {
        key: "botoes.multa",
        label: "Multa e juros do DARF em atraso",
        where: "Impostos › Imposto do mês, link Multa e juros no mês em atraso",
        description: "Quanto o DARF vencido custa hoje, com a multa por dia e os juros pela Selic, e a conta aberta.",
        href: "#/impostos",
        keywords: ["DARF atrasado", "pagar com atraso", "mora", "Selic"],
      },
      {
        key: "botoes.caminho-aporte",
        label: "Como este aporte entra?",
        where: "Aportar, junto do valor: Pela meta da carteira ou Direcionado",
        description: "Escolha se o aporte segue a meta da carteira ou vai só para as classes que você indicar; o painel mostra a distância da meta antes e depois.",
        href: "#/aportar",
        keywords: ["direcionado", "caminho do aporte", "aportar só em FIIs", "objetivo do aporte"],
      },
      {
        key: "botoes.escolher-caminho",
        label: "Escolher um caminho para o Aportar",
        where: "Planejar › Estratégias, botão Escolher no quadro Lado a lado",
        description: "Guarda o caminho de um objetivo: ele vem selecionado no Aportar quando você escolhe esse objetivo.",
        href: "#/planejar/estrategias",
        keywords: ["estratégia", "caminho escolhido", "guardar caminho"],
      },
      {
        key: "botoes.responder-seguido",
        label: "Responder o questionário de um ativo seguido",
        where: "Mercado › Página do ativo › Seus critérios",
        description: "Responda Sim ou Não às suas perguntas de um ativo que você segue (ou da lista de estudo dos EUA): grava no toque, com o histórico e o Desfazer; ao adicionar à carteira, as respostas vão junto.",
        href: "#/mercado/seguidos",
        keywords: ["estudar", "seguidos", "lista de estudo", "questionário", "responder fora da carteira", "histórico das respostas"],
      },
      {
        key: "botoes.selo-pagina",
        label: "Selo Prumo de qualquer ativo da B3",
        where: "Mercado › Página do ativo › Selo Prumo",
        description: "Os quatro critérios de um ativo dentro ou fora da carteira, com a conta aberta.",
        href: "#/mercado/ativo",
        keywords: ["selo", "critérios do selo"],
      },
      {
        key: "botoes.selo-filtro",
        label: "Filtrar pelo Selo Prumo",
        where: "Mercado › Rastreador › Pelo Selo Prumo",
        description: "Fique só com os papéis nos níveis que você marcar, com a contagem de cada um.",
        href: "#/mercado/rastreador",
        keywords: ["filtrar por selo", "atende a tudo", "incompleto"],
      },
      {
        key: "botoes.desfazer-assistente",
        label: "Desfazer respostas do assistente",
        where: "Mercado › Página do ativo › Seus critérios, a aba Nota e Ajustes › Assistentes de IA",
        description: "O que o assistente de IA respondeu fica marcado via MCP, com o nome e a hora; um toque desfaz o lote inteiro.",
        href: "#/ajustes/assistentes",
        keywords: ["via MCP", "MCP", "assistente de IA", "Claude", "ChatGPT", "desfazer lote", "refazer"],
      },
      {
        key: "botoes.desfazer-mudanca-assistente",
        label: "Desfazer mudanças do assistente",
        where: "Mercado › Página do ativo e Ajustes › Assistentes de IA › Atividade › Mudanças",
        description: "O que o assistente de IA mudou (seguir, adicionar à carteira, escolher teto) fica marcado via MCP, com o nome e a hora; um toque desfaz, se nada mudou depois.",
        href: "#/ajustes/assistentes",
        keywords: [
          "via MCP",
          "MCP",
          "assistente de IA",
          "desfazer mudança",
          "seguido pelo assistente",
          "adicionado pelo assistente",
          "teto pelo assistente",
          "Claude",
          "ChatGPT",
        ],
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

/** As palavras de ligação de uma frase de busca ("como declarar o IR"), que não dizem o que se procura. */
const FILLER = new Set([
  ...["de", "do", "da", "dos", "das", "o", "a", "os", "as", "um", "uma", "para", "por", "com", "em", "no", "na", "nos", "nas"],
  ...["meu", "minha", "meus", "minhas", "quero", "como", "ver", "que", "e", "ou", "se", "eu", "tem", "tenho", "fazer", "faco"],
  // "onde vejo o risco", "onde fica a calculadora", "qual é a minha…": a pergunta de quem procura, não o que procura.
  ...["onde", "vejo", "fica", "ficam", "acho", "esta", "estao", "qual", "quais", "quanto", "quanta"],
]);

/**
 * A raiz de cada palavra que importa numa frase de busca: "declarar" acha
 * "declaração", "calcular" acha "calculadora". Palavra de seis letras ou mais
 * perde as duas últimas; as curtas ficam como estão.
 */
export function searchStems(needle: string): string[] {
  return needle
    .split(/[^\p{L}\p{N}/.]+/u)
    .filter((word) => word.length > 1 && !FILLER.has(word))
    .map((word) => (word.length >= 6 ? word.slice(0, -2) : word));
}

/**
 * Quão bem uma função responde à busca: 0 é o nome exato; -1, não responde. O
 * 5 é a frase de quem não sabe o nome ("declarar o IR", "calcular minha reserva"):
 * todas as palavras que importam aparecem no nome, nos sinônimos ou na descrição,
 * e entre as que servem vem primeiro a que tem mais dessas palavras no nome.
 */
function rank(feature: Feature, needle: string, stems: readonly string[]): number {
  const label = fold(feature.label);
  if (label === needle) return 0;
  if (label.startsWith(needle)) return 1;
  if (label.includes(needle)) return 2;
  if (feature.keywords.some((keyword) => fold(keyword).includes(needle))) return 3;
  const text = fold(`${feature.where} ${feature.description}`);
  if (text.includes(needle)) return 4;
  if (stems.length === 0) return -1;
  const everything = `${label} ${feature.keywords.map(fold).join(" ")} ${text}`;
  if (!stems.every((stem) => everything.includes(stem))) return -1;
  const inName = stems.filter((stem) => label.includes(stem)).length;
  return 5 + 0.9 * (1 - inName / stems.length);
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
  const stems = searchStems(needle);
  const features = [...areas.flatMap(areaFeatures), ...INNER_FEATURES.flatMap((group) => group.features)]
    .map((feature) => ({ feature, rank: rank(feature, needle, stems) }))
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
