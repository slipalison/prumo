import { IconChart, IconCoins, IconSliders, IconTarget, IconWallet } from "../components/icons";
import { IconAgenda } from "../features/agenda/AgendaIcon";
import { AgendaScreen } from "../features/agenda/AgendaScreen";
import { AlertsScreen } from "../features/alerts/AlertsScreen";
import { AssistantsScreen } from "../features/assistants/AssistantsScreen";
import { AnalysisScreen } from "../features/analysis/AnalysisScreen";
import { AnalysisSettings } from "../features/analysis/AnalysisSettings";
import { SealSettingsScreen } from "../features/seal/SealSettingsScreen";
import { ReferencesScreen } from "../features/analysis/ReferencesScreen";
import { IconAnalysis } from "../features/analysis/icons";
import { CompoundScreen, IncomeCalculatorScreen, MagicNumberScreen, ReserveScreen } from "../features/calculators/CalculatorScreen";
import { CompareScreen } from "../features/compare/CompareScreen";
import { ContributeScreen } from "../features/contribute/ContributeScreen";
import { CriteriaScreen } from "../features/criteria/CriteriaScreen";
import { GoalsScreen } from "../features/goals/GoalsScreen";
import { AllFeaturesScreen } from "../features/guide/AllFeaturesScreen";
import { GlossaryScreen } from "../features/guide/GlossaryScreen";
import { HomeScreen } from "../features/home/HomeScreen";
import { ImportB3Screen } from "../features/importB3/ImportB3Screen";
import { IconIncome } from "../features/income/IncomeIcon";
import { IncomeHistoryScreen } from "../features/income/IncomeHistoryScreen";
import { IncomeProjectionScreen } from "../features/income/IncomeProjectionScreen";
import { IncomeScreen } from "../features/income/IncomeScreen";
import { IncomeAutoScreen } from "../features/incomeAuto/IncomeAutoScreen";
import { FollowsScreen } from "../features/market/FollowsScreen";
import { MarketAssetRoute } from "../features/market/MarketAssetRoute";
import { ScreenerScreen } from "../features/market/ScreenerScreen";
import { MovementsScreen } from "../features/movement/MovementsScreen";
import { NewsScreen } from "../features/news/NewsScreen";
import { ObjectivesScreen } from "../features/objectives/ObjectivesScreen";
import { PerformanceScreen } from "../features/performance/PerformanceScreen";
import { CompositionScreen } from "../features/portfolio/CompositionScreen";
import { ContributionsScreen } from "../features/contributions/ContributionsScreen";
import { PortfolioScreen } from "../features/portfolio/PortfolioScreen";
import { PortfoliosSettings } from "../features/portfolios/PortfoliosSettings";
import { ResultsScreen } from "../features/results/ResultsScreen";
import { RiskScreen } from "../features/risk/RiskScreen";
import { RiskSourcesScreen } from "../features/risk/RiskSourcesScreen";
import { RiskTogetherScreen } from "../features/risk/RiskTogetherScreen";
import { StrategiesScreen } from "../features/strategy/StrategiesScreen";
import { BasketScreen } from "../features/strategy/BasketScreen";
import { DeclarationScreen, TaxScreen } from "../features/tax/TaxScreen";
import type { NavArea } from "./navigation";
import { IconAll, IconHome, IconMarket, IconTax } from "./navIcons";

/**
 * A arquitetura de informação do Prumo (docs/design.md, "Navegação"): doze
 * áreas, cada uma com as suas páginas. **Toda funcionalidade tem nome aqui** e
 * está a até dois cliques de qualquer tela (a área e a página). Página nova é
 * uma linha: o trilho, a barra do celular, a subnavegação, o mapa e a busca de
 * "Tudo", o título da aba, o `aria-current` e o roteamento saem desta lista.
 *
 * A primeira área é a abertura.
 */
export const NAV_AREAS = [
  {
    id: "inicio",
    label: "Início",
    question: "Como está a carteira hoje?",
    Icon: IconHome,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "resumo",
        label: "Início",
        description: "O patrimônio e o resultado do dia, as altas e baixas da carteira, do que você segue e da bolsa, as metas, os objetivos e as notícias, com capa.",
        keywords: ["home", "página inicial", "resumo", "hoje", "altas e baixas", "notícias com capa"],
        Screen: HomeScreen,
      },
    ],
  },
  {
    id: "aportar",
    label: "Aportar",
    question: "Quanto aportar, e em quê?",
    Icon: IconCoins,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "calcular",
        label: "Aportar",
        description: "Digite o valor e veja o que comprar para a carteira voltar às metas; depois registre o que comprou.",
        keywords: ["plano de aporte", "calcular", "comprar", "registrar aporte", "caixa", "rebalancear", "troco"],
        Screen: ContributeScreen,
        singleReason: "O aporte segue as metas, as notas e o caixa de uma carteira: cada uma tem os seus.",
      },
    ],
  },
  {
    id: "carteira",
    label: "Carteira",
    question: "O que eu tenho, e está na meta?",
    Icon: IconWallet,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "posicoes",
        label: "Posições",
        description: "A carteira está na meta? A distância de cada classe, o resumo do patrimônio e do dia, os ativos com quantidade, preço médio e nota e as altas e baixas de hoje.",
        keywords: [
          "Selo Prumo",
          "ativos",
          "adicionar ativo",
          "editar ativo",
          "lançamentos",
          "compra e venda",
          "nota",
          "checklist",
          "teto",
          "preço médio",
          "distância da meta",
          "patrimônio",
          "altas e baixas",
          "compartilhar",
          "transferir para outra carteira",
          "fundamentos",
          "notícias",
          "imóveis do fundo",
          "folha do ativo",
          "preço ao vivo",
          "cotação",
        ],
        Screen: PortfolioScreen,
      },
      {
        id: "composicao",
        label: "Composição",
        description: "Do que a carteira é feita: o diagrama das classes, setores e ativos, os setores de cada classe, a concentração, quem está no lucro e no prejuízo e a distância da meta mês a mês.",
        keywords: [
          "composição",
          "diagrama",
          "sankey",
          "setores",
          "tipo de fundo",
          "segmento",
          "concentração",
          "lucro e prejuízo",
          "distância da meta no tempo",
          "histórico da meta",
        ],
        Screen: CompositionScreen,
      },
      {
        id: "aportes",
        label: "Aportes",
        description: "Quanto você tem aportado: a média por aporte e por mês, o ritmo mês a mês, para onde foi o dinheiro, o tamanho de cada aporte, o calendário e todos os aportes, com filtros e o botão de lançar uma compra.",
        keywords: [
          "aportes",
          "histórico de aportes",
          "aporte médio",
          "média por aporte",
          "quanto aportei",
          "aporte por mês",
          "aporte líquido",
          "regularidade",
          "calendário de aportes",
          "compras",
          "lançar compra",
          "para onde foi",
          "registros do aportar",
        ],
        Screen: ContributionsScreen,
      },
      {
        id: "importar-b3",
        label: "Importar da B3",
        description: "Suba as planilhas da Área do Investidor da B3 e traga negociações, posições e proventos de todas as corretoras.",
        keywords: ["planilha", "extrato", "área do investidor", "negociação", "movimentação", "corretora", "xlsx"],
        Screen: ImportB3Screen,
        singleAction: "importar da B3",
      },
      {
        id: "gerenciar",
        label: "Gerenciar carteiras",
        description: "Crie, renomeie, ordene e arquive carteiras; diga de quem é o imposto de cada uma e para onde vai cada corretora.",
        keywords: ["nova carteira", "várias carteiras", "arquivar", "titular do IR", "corretora", "todas"],
        Screen: PortfoliosSettings,
      },
    ],
  },
  {
    id: "renda",
    label: "Renda",
    question: "Quanto a carteira paga?",
    Icon: IconIncome,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "proventos",
        label: "Proventos",
        description: "O que você recebeu e vai receber: a meta, mês a mês, os próximos pagamentos, quem pagou, a estimativa da carteira de hoje e os proventos lançados.",
        keywords: [
          "dividendos",
          "JCP",
          "rendimentos",
          "lançar provento",
          "proventos lançados",
          "apagar provento",
          "meta de renda",
          "yield on cost",
          "quem pagou",
          "próximos pagamentos",
          "a receber",
          "estimativa",
        ],
        Screen: IncomeScreen,
      },
      {
        id: "historico",
        label: "Histórico",
        description: "Como a renda evoluiu: barras, mapa de calor, ano por mês e 12 meses móveis, e os meses em que cada ativo costuma pagar.",
        keywords: ["histórico de proventos", "mapa de calor", "ano por mês", "12 meses móveis", "meses que pagam", "meses típicos", "data com", "bruto", "DY", "evolução"],
        Screen: IncomeHistoryScreen,
      },
      {
        id: "projecao",
        label: "Projeção",
        description: "Quanto a carteira de hoje pode pagar nos próximos 12 ou 24 meses, em três cenários, por tipo e por ativo, com as premissas à vista.",
        keywords: ["projeção de renda", "cenários", "pessimista", "otimista", "premissas", "Focus", "CDI", "IPCA", "renda futura"],
        Screen: IncomeProjectionScreen,
      },
    ],
  },
  {
    id: "agenda",
    label: "Agenda",
    question: "O que vem para os meus ativos, e quando?",
    Icon: IconAgenda,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "eventos",
        label: "Eventos",
        description: "O que vem para os seus ativos: data com e pagamento de proventos, resultados, fatos relevantes e comunicados, em linha do tempo ou calendário.",
        keywords: ["calendário", "linha do tempo", "data com", "pagamento", "resultados", "fato relevante", "feriado", "eventos", "fora do padrão", "assembleia"],
        Screen: AgendaScreen,
      },
      {
        id: "noticias",
        label: "Notícias",
        description: "As manchetes, com capa, das suas posições, dos títulos que você segue e do mercado em geral, da mais nova para a mais velha, com o filtro por ativo.",
        keywords: ["notícias dos seus ativos", "minhas posições", "títulos que sigo", "mercado em geral", "manchetes", "capa", "imprensa", "jornal"],
        Screen: NewsScreen,
      },
    ],
  },
  {
    id: "desempenho",
    label: "Desempenho",
    question: "Estou ganhando do CDI, e com que risco?",
    Icon: IconChart,
    // Consulta de período, não do dia: no celular o número dela está no Início, e o rótulo leva até aqui.
    primary: false,
    rootFirst: true,
    pages: [
      {
        id: "rentabilidade",
        label: "Rentabilidade",
        description: "A carteira contra CDI, IPCA, Ibovespa e IFIX por período, a evolução do patrimônio, o ano a ano e o que cada classe contribuiu.",
        keywords: ["CDI", "IPCA", "Ibovespa", "IFIX", "patrimônio", "ganho", "ano a ano", "contribuição por classe", "atribuição", "sinais vitais", "12 meses móveis", "cotas"],
        Screen: PerformanceScreen,
      },
      {
        id: "risco",
        label: "Risco",
        description: "Quanto a carteira oscila e a maior queda dela, contra o Ibovespa; a correlação e a origem do risco ficam nas duas páginas ao lado.",
        keywords: ["risco da carteira", "volatilidade", "oscilação", "maior queda", "queda máxima", "queda desde o pico", "drawdown", "volatilidade móvel", "como ler o risco"],
        Screen: RiskScreen,
      },
      {
        id: "risco-anda-junto",
        label: "Risco: o que anda junto",
        description: "Quais ativos sobem e caem nos mesmos dias: a correlação média, os pares mais juntos, os opostos e a matriz inteira.",
        keywords: ["correlação", "correlação média", "pares", "sentido oposto", "matriz de correlação", "diversificação", "andam juntos"],
        Screen: RiskTogetherScreen,
      },
      {
        id: "risco-de-onde-vem",
        label: "Risco: de onde vem",
        description: "Quanto do risco da carteira vem de cada ativo contra o peso dele, o risco × retorno de todos e a tabela por ativo.",
        keywords: ["parte do risco", "risco e retorno", "risco por ativo", "volatilidade por ativo", "pesos de hoje", "contribuição ao risco"],
        Screen: RiskSourcesScreen,
      },
    ],
  },
  {
    id: "analise",
    label: "Análise",
    question: "A carteira está dentro das minhas regras?",
    Icon: IconAnalysis,
    primary: false,
    rootFirst: true,
    pages: [
      {
        id: "pontos",
        label: "Pontos a ver",
        description: "As suas regras de diversificação, proventos, rentabilidade e qualidade: o que passou do limite, o perfil de risco, os pontos de atenção e os destaques de 12 meses.",
        keywords: ["regras", "diversificação", "proventos", "dividendos", "qualidade", "perfil de risco", "pontos de atenção", "destaques", "rentabilidade"],
        Screen: AnalysisScreen,
      },
      {
        id: "referencias",
        label: "Referências de preço",
        description: "Bazin e Graham das ações, valor patrimonial e rendimento dos FIIs, e o teto de preço que você escolhe para cada ativo.",
        keywords: ["referências de preço", "Bazin", "Graham", "teto", "teto de preço", "escolher o teto", "valor patrimonial", "VP", "rendimento-alvo", "preço-teto"],
        Screen: ReferencesScreen,
      },
      {
        id: "resultados",
        label: "Resultados trimestrais",
        description: "O último balanço de cada empresa da carteira e o mês a mês dos seus fundos imobiliários.",
        keywords: ["balanço", "lucro", "receita", "trimestre", "ITR", "DFP", "FIIs mês a mês"],
        Screen: ResultsScreen,
      },
    ],
  },
  {
    id: "mercado",
    label: "Mercado",
    question: "O que existe na B3, e o que se mexeu?",
    Icon: IconMarket,
    primary: false,
    rootFirst: false,
    pages: [
      {
        id: "rastreador",
        label: "Rastreador",
        description: "Filtre as ações e os FIIs da B3 pelos indicadores que você escolher: P/L, P/VP, DY, ROE, liquidez, setor.",
        keywords: ["Selo Prumo", "filtrar pelo selo", "filtro", "filtrar ações", "screener", "achar ação", "indicadores", "P/L", "P/VP", "DY", "ROE", "setor", "FIIs"],
        Screen: ScreenerScreen,
      },
      {
        id: "movimentos",
        label: "Movimentos: euforia e pânico",
        description:
          "As ações e os FIIs que se mexeram fora do comum em cada pregão: de quantos negócios saiu o preço, o volume contra o normal, o setor, o mercado e os últimos 60 pregões.",
        keywords: [
          "euforia",
          "pânico",
          "movimento",
          "fora do comum",
          "subiu",
          "caiu",
          "alta",
          "queda",
          "disparou",
          "despencou",
          "volume",
          "número de negócios",
          "poucos negócios",
          "preço frágil",
          "com lastro",
          "especulação",
          "bolha",
          "termômetro",
          "setor",
          "por que caiu",
          "por que subiu",
        ],
        Screen: MovementsScreen,
      },
      {
        id: "seguidos",
        label: "Seguidos",
        description: "Os ativos que você acompanha sem ter: preço de agora, variação do dia e indicadores; e a lista de estudo dos EUA, com a régua e a renda por cota.",
        keywords: ["Selo Prumo", "seguir", "favoritos", "lista de acompanhamento", "watchlist", "acompanhar", "preço ao vivo", "lista de estudo", "EUA", "estudar ação americana", "REIT", "ETF dos EUA"],
        Screen: FollowsScreen,
      },
      {
        id: "comparar",
        label: "Comparar ativos",
        description: "Até cinco ativos lado a lado, da carteira ou de fora: indicadores e rentabilidade contra a carteira e os índices.",
        keywords: ["Selo Prumo", "comparador", "lado a lado", "comparar dois ativos", "rentabilidade comparada"],
        Screen: CompareScreen,
      },
      {
        id: "ativo",
        label: "Página do ativo",
        description:
          "Qualquer ação ou FII da B3, ou ação dos EUA, pelo ticker: a empresa ou o fundo, as referências de preço com a conta aberta, o movimento do preço, o Selo Prumo, os seus critérios, indicadores, histórico, proventos, notícias e, nos fundos, os imóveis.",
        keywords: [
          "Selo Prumo",
          "buscar ativo",
          "ticker",
          "ação",
          "FII",
          "cadastro da empresa",
          "CNPJ",
          "Novo Mercado",
          "escriturador",
          "referências de preço",
          "Bazin",
          "Graham",
          "valor patrimonial",
          "imóveis",
          "vacância",
          "fundamentos",
          "histórico anual",
          "número mágico",
          "notícias",
          "movimento do preço",
          "euforia",
          "volume",
        ],
        Screen: MarketAssetRoute,
      },
    ],
  },
  {
    id: "planejar",
    label: "Planejar",
    question: "Para onde a carteira vai?",
    Icon: IconTarget,
    primary: false,
    rootFirst: false,
    pages: [
      {
        id: "objetivos",
        label: "Objetivos",
        description: "Quanto você quer ter ou receber por mês: quanto falta, quando chega em três cenários e quanto aportar por mês para chegar no prazo, com as premissas à vista.",
        keywords: ["meta de patrimônio", "meta de renda", "projeção", "cenários", "premissas", "independência financeira", "aposentadoria", "liberdade financeira", "prazo", "quanto aportar", "quanto falta", "sensibilidade", "ganhar do CDI", "ganhar de um índice", "acima do CDI", "IPCA mais", "carteira-sombra"],
        Screen: ObjectivesScreen,
      },
      {
        id: "estrategias",
        label: "Estratégias",
        description: "Para um objetivo, quanto cada caminho de aporte pede em capital, prazo e aporte por mês, e o que ele faz com a meta da carteira.",
        keywords: ["caminho", "direcionado", "como chegar", "aporte por mês", "capital necessário", "prazo", "meta da carteira", "rendimento", "ganhar do CDI", "conta de empate", "frequência histórica"],
        Screen: StrategiesScreen,
        singleReason: "Os caminhos seguem as metas por classe e os ativos de uma carteira: cada uma tem os seus.",
      },
      {
        id: "cesta",
        label: "Cesta",
        description:
          "A régua dos seus critérios em cada classe, dentro e fora da carteira: quem entra na cesta, por que os outros ficaram fora, com filtros e busca. Para estudar, não é recomendação.",
        keywords: ["régua", "aderência", "perguntas", "sim e não", "fora da carteira", "estudar", "filtrar ativos", "cesta pelos seus critérios", "pagam proventos"],
        Screen: BasketScreen,
        singleReason: "A régua marca quem já está numa carteira e segue os caminhos dela: cada uma tem a sua.",
      },
      {
        id: "juros-compostos",
        label: "Juros compostos",
        description: "Calculadora: quanto o que você tem, mais um aporte por mês, vira no prazo e na taxa que você escolher.",
        keywords: ["calculadora", "simulador", "juros", "quanto rende"],
        Screen: CompoundScreen,
      },
      {
        id: "reserva-de-emergencia",
        label: "Reserva de emergência",
        description: "Calculadora: quantos meses de gasto guardar e quanto isso dá em reais.",
        keywords: ["calculadora", "reserva", "emergência", "meses de gasto", "colchão"],
        Screen: ReserveScreen,
      },
      {
        id: "renda-com-proventos",
        label: "Renda com proventos",
        description: "Calculadora: o patrimônio que paga a renda mensal que você quer, pelo rendimento que você escolher.",
        keywords: ["calculadora", "viver de renda", "renda passiva", "quanto preciso"],
        Screen: IncomeCalculatorScreen,
      },
      {
        id: "numero-magico",
        label: "Número mágico",
        description: "Calculadora: quantas cotas de um FII fazem o rendimento do mês pagar uma cota nova.",
        keywords: ["calculadora", "FII", "cotas", "bola de neve"],
        Screen: MagicNumberScreen,
      },
    ],
  },
  {
    id: "impostos",
    label: "Impostos",
    question: "Quanto devo de imposto, e o que declaro?",
    Icon: IconTax,
    primary: false,
    rootFirst: true,
    pages: [
      {
        id: "ir",
        label: "Imposto do mês",
        description: "O DARF de cada mês com o vencimento e a marca de pago, o limite de isenção das vendas, o prejuízo a compensar e a multa e os juros do DARF em atraso.",
        keywords: ["IR", "imposto de renda", "quanto devo de imposto", "DARF", "isentômetro", "isenção", "prejuízo a compensar", "multa e juros", "IR retido", "day trade", "saldo de antes do Prumo"],
        Screen: TaxScreen,
      },
      {
        id: "declaracao",
        label: "Declaração anual",
        description: "O que vai na declaração do imposto de renda, ficha a ficha e pronto para copiar: Bens e Direitos, rendimentos, renda variável, os DARFs do ano e o exterior (Lei 14.754).",
        keywords: ["IRPF", "declaração", "imposto de renda", "bens e direitos", "informe de rendimentos", "rendimentos isentos", "copiar", "CSV", "imprimir", "exterior", "Lei 14.754", "ações americanas", "REIT", "PTAX", "imposto pago no exterior"],
        Screen: DeclarationScreen,
      },
    ],
  },
  {
    id: "ajustes",
    label: "Ajustes",
    question: "Como o Prumo trabalha para mim?",
    Icon: IconSliders,
    primary: false,
    rootFirst: false,
    pages: [
      {
        id: "metas",
        label: "Metas por classe",
        description: "A fatia da carteira que você quer em cada classe, com perfis prontos, e o limite por ativo: é o que guia o aporte.",
        keywords: [
          "meta",
          "alocação",
          "percentual por classe",
          "quanto quero em cada classe",
          "perfis prontos",
          "conservador",
          "moderado",
          "arrojado",
          "equilibrar",
          "limite por ativo",
          "concentração",
        ],
        Screen: GoalsScreen,
        singleAction: "mudar as metas e o limite por ativo",
      },
      {
        id: "criterios",
        label: "Critérios",
        description: "As perguntas de sim ou não que você responde sobre cada ativo: as respostas viram a nota que reparte o aporte.",
        keywords: ["checklist", "perguntas", "nota", "avaliar um ativo", "sim ou não", "pontuação", "adicionar pergunta", "restaurar padrão"],
        Screen: CriteriaScreen,
      },
      {
        id: "analise",
        label: "Regras da análise",
        description: "Ligue, desligue e ajuste os limites das regras da Análise, o rendimento-alvo do Bazin e os prêmios dos FIIs.",
        keywords: ["limites", "regras", "ligar e desligar regras", "ROE", "P/VP", "dividend yield", "Bazin", "rendimento-alvo", "prêmio", "referências de preço"],
        Screen: AnalysisSettings,
      },
      {
        id: "selo",
        label: "Selo Prumo",
        description:
          "A nota de estabilidade de cada ação, calculada pelo Prumo, e a sua no lugar dela quando você quiser; as notas dos FIIs, a comparação dos segmentos, como a nota é calculada e os limites dos critérios, com o padrão à vista.",
        keywords: [
          "selo",
          "limites do selo",
          "nota de estabilidade",
          "calculada",
          "como a nota é calculada",
          "serviço essencial",
          "prejuízo da operação",
          // O nome antigo: continua achando a página, sem aparecer na tela.
          "nota de segmento",
          "estável",
          "intermediário",
          "instável",
          "estabilidade",
          // O nome antigo de "Estável": continua achando a página, sem aparecer na tela.
          "perene",
          "setor",
          "segmento",
          "lucro",
          "anos em bolsa",
          "dívida líquida",
          "EBITDA",
          "tag along",
          "vacância",
          "número de imóveis",
          "alavancagem",
          "voltar ao padrão",
          "incompleto",
          "atende a tudo",
        ],
        Screen: SealSettingsScreen,
      },
      {
        id: "alertas",
        label: "Alertas",
        description: "Um resumo por dia no Telegram, só quando há algo a dizer: você escolhe o que avisar, a hora e se ele leva valores. Vale quando o Telegram estiver ligado.",
        keywords: ["Telegram", "bot", "vincular", "avisos", "notificações", "resumo diário", "sem valores", "hora do resumo"],
        Screen: AlertsScreen,
      },
      {
        id: "assistentes",
        label: "Assistentes de IA",
        description:
          "Conecte o Claude, o ChatGPT, o Copilot, o Gemini ou outro assistente com MCP para ler a sua carteira com valores, buscar ativos, seguir, adicionar à carteira, escolher teto, gerir carteiras, metas e lançamentos e responder o questionário; veja e desfaça o que ele mudou, e desconecte.",
        keywords: [
          "MCP",
          "Model Context Protocol",
          "Claude",
          "ChatGPT",
          "OpenAI",
          "Codex",
          "Copilot",
          "GitHub",
          "Gemini",
          "OpenCode",
          "inteligência artificial",
          "conector",
          "conectar assistente",
          "responder questionário pela IA",
          "revogar",
          "desconectar",
          "bloquear",
          "carteira com valores",
          "lançamentos pela IA",
          "aportes",
          "proventos",
          "impostos",
          "Rastreador",
          "buscar ativos",
          "seguir pelo assistente",
          "adicionar à carteira pelo assistente",
          "teto pelo assistente",
          "mudanças do assistente",
          "desfazer mudança",
        ],
        Screen: AssistantsScreen,
      },
      {
        id: "proventos-automaticos",
        label: "Proventos automáticos",
        description: "Deixe o Prumo calcular os proventos pelo que a B3 anuncia e confira os eventos em ações (desdobramentos, bonificações).",
        keywords: ["calcular pela B3", "dividendos automáticos", "JCP", "anúncios da B3", "data com", "desdobramento", "grupamento", "bonificação", "eventos em ações"],
        Screen: IncomeAutoScreen,
      },
    ],
  },
  {
    id: "tudo",
    label: "Tudo",
    question: "O que o Prumo faz, e o que cada termo quer dizer?",
    Icon: IconAll,
    primary: true,
    rootFirst: true,
    pages: [
      {
        id: "funcoes",
        label: "Todas as funções",
        description: "O mapa do Prumo: toda função pelo nome e pela pergunta que responde, com busca por nome, sinônimo e termo.",
        keywords: ["mapa", "menu", "índice", "buscar", "procurar", "onde fica", "atalho", "ajuda"],
        Screen: AllFeaturesScreen,
      },
      {
        id: "glossario",
        label: "Glossário",
        description: "Toda sigla e todo termo que aparece na tela, por grupo e com busca: o que é e como ler.",
        keywords: ["siglas", "termos", "dicionário", "o que é", "o que significa", "significado", "como ler"],
        Screen: GlossaryScreen,
      },
    ],
  },
] as const satisfies readonly NavArea[];

export type AreaId = (typeof NAV_AREAS)[number]["id"];

export const AREA_IDS: readonly AreaId[] = NAV_AREAS.map((area) => area.id);

/** A área que reúne o que não cabe na barra de baixo do celular. */
export const ALL_AREA_ID: AreaId = "tudo";
