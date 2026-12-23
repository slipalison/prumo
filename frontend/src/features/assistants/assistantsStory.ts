import type { AccessEntry, ActivityCount, ActivityPeriod, ActivityView, AssistantClient, AssistantsSettings } from "../../api/assistantsTypes";
import { plural } from "../../lib/format";
import { day, dayTime } from "../answers/answersStory";

/*
 * O texto de Ajustes › Assistentes de IA (designer.md § 3). Funções puras,
 * testadas. O endereço do MCP nunca é escrito aqui: vem do servidor.
 */

/** O resumo do topo (D3.2), pelo estado do servidor, do acesso e de quem já entrou. */
export function assistantsSummary(settings: AssistantsSettings, week: ActivityCount | null): string {
  if (!settings.server.enabled) return "O acesso por assistentes está desligado neste servidor.";
  if (!settings.access.enabled) return "Nenhum assistente pode entrar agora: o acesso está desligado.";
  if (settings.clients.length === 0) return "O acesso está ligado; nenhum assistente entrou ainda.";
  const names = [...new Set(settings.clients.map(clientName))];
  const who = settings.clients.length === 1 ? `1 assistente já entrou (${names.join(" e ")})` : `${settings.clients.length} assistentes já entraram (${joinNames(names)})`;
  return `${who}; ${recentText(week)}.`;
}

/** "5 respostas e 3 mudanças via MCP nos últimos 7 dias", só com as partes que existem. */
function recentText(week: ActivityCount | null): string {
  const answers = week?.answers ?? 0;
  // Servidor de antes das mudanças: a conta não vem, e vale zero.
  const changes = week?.changes ?? 0;
  const tail = "via MCP nos últimos 7 dias";
  if (answers === 0 && changes === 0) return `nenhuma resposta nem mudança ${tail}`;
  const parts = [
    answers > 0 ? `${answers} ${plural(answers, ["resposta", "respostas"])}` : null,
    changes > 0 ? `${changes} ${plural(changes, ["mudança", "mudanças"])}` : null,
  ].filter((part): part is string => part !== null);
  return `${parts.join(" e ")} ${tail}`;
}

/** "Claude, ChatGPT e Codex". */
function joinNames(names: readonly string[]): string {
  if (names.length <= 1) return names.join("");
  return `${names.slice(0, -1).join(", ")} e ${names.at(-1) ?? ""}`;
}

/** O nome que o assistente informou; sem nome, "assistente via MCP". */
export function clientName(client: Pick<AssistantClient, "name">): string {
  return client.name ?? "assistente via MCP";
}

/** Os clientes sem identificação ficam juntos: bloquear vale para todos eles. */
export const UNKNOWN_CLIENT_NOTE = "Junta os assistentes que não se identificam: bloquear vale para todos eles.";

/** "hoje, 14:32" ou "08/12/2026 10:05". */
export function lastUseText(iso: string, now: Date = new Date()): string {
  const when = dayTime(iso);
  const [date, time] = when.split(" ");
  return date === day(now.toISOString()) ? `hoje, ${time ?? ""}` : when;
}

/** A linha de estado do acesso. */
export function accessLine(access: AssistantsSettings["access"]): string {
  if (!access.enabled) return "Desligado.";
  return access.since ? `Ligado desde ${day(access.since)}.` : "Ligado.";
}

export const ADDRESS_HINT = "Cole este endereço no seu assistente. Ele vai pedir o seu login do Cloudflare (o mesmo e-mail do Prumo).";
/**
 * O que ligar abre, colado ao botão de ligar (é o consentimento: lido antes do
 * toque, e ouvido pelo `aria-describedby`). Sem diálogo de confirmação.
 */
export const ACCESS_SCOPE_OFF =
  "Ligue o acesso para o assistente conseguir entrar. Ligado, ele lê a sua carteira com valores (quantidades, preço médio, lançamentos, aportes, caixa, proventos recebidos e impostos) e pode seguir ativos, adicioná-los a uma carteira, escolher o teto e gerir as carteiras: criar e editar carteira, mudar as metas, lançar, editar e apagar lançamentos, registrar aporte, transferir entre carteiras e importar o extrato da B3. Também mexe nos objetivos, nos proventos lançados à mão, nos dados do IR, nos ajustes, nos filtros guardados e nas perguntas do questionário. Cada mudança fica marcada via MCP, com Desfazer aqui. O que ele ler vai para a empresa que oferece o assistente.";

/** O mesmo, com o acesso ligado: onde ver e desfazer cada mudança. */
export const ACCESS_SCOPE_ON =
  "O assistente lê a sua carteira com valores e pode seguir ativos, adicioná-los a uma carteira, escolher o teto, gerir as carteiras e os lançamentos e mexer nos objetivos, nos proventos lançados à mão, no IR e nos ajustes. Cada mudança aparece em Atividade › Mudanças, com Desfazer.";
export const NO_CLIENTS = "Nenhum assistente entrou ainda. Escolha o seu em Como conectar e siga os passos.";
export const CLIENT_NAME_INFO = "O nome é o que o próprio assistente informou ao se conectar.";

/** Os passos de quem administra o servidor, com as variáveis que faltam (vêm do servidor). */
export function serverOffSteps(missing: readonly string[]): string[] {
  const vars = missing.length > 0 ? ` (${missing.join(", ")})` : "";
  return [
    "Crie no Cloudflare Access a aplicação do MCP (veja docs/mcp.md).",
    `Guarde o endereço público e o AUD da aplicação nas variáveis do servidor${vars} e reinicie o Prumo.`,
    "Volte aqui e ligue o acesso.",
  ];
}

/** O que o assistente lê (MCP 2: a carteira com valores, a busca e o Rastreador). */
export const CAN_READ = [
  "A sua carteira com valores: cada posição com quantidade, preço médio, valor de hoje, peso na carteira e na classe, ganho, nota e teto.",
  "Os lançamentos, os aportes, o caixa, os proventos recebidos e os impostos: a apuração de cada mês, os DARFs, o prejuízo a compensar e o resumo dos EUA.",
  "Os seus seguidos, a sua lista de estudo e o questionário deles e dos ativos da carteira, com a sua resposta e a do dado público.",
  "A ficha pública de qualquer ação ou FII da B3 e de ações e REITs dos EUA; o Selo Prumo, com os seus limites, as notas de estabilidade calculadas e as suas; a busca de ativos e o Rastreador, inclusive com os seus filtros salvos.",
  "Os movimentos de cada pregão: que ações e FIIs se mexeram fora do comum, de quantos negócios saiu o preço, o setor, o mercado e as notícias e os comunicados perto do dia. A leitura descreve o dia; não diz o que vem depois.",
] as const;

/** Antes da lista do que ele muda: toda mudança grava na hora, marcada, e se desfaz. */
export const CAN_CHANGE_LEAD =
  "Cada mudança grava na hora, marcada via MCP com data, hora e o nome do assistente. Você desfaz em Atividade › Mudanças ou na página do ativo, desde que nada tenha mudado depois.";

export const CAN_CHANGE = [
  "Responder Sim, Não ou limpar perguntas do questionário. Num ativo da carteira, a resposta muda a nota do aporte.",
  "Seguir e deixar de seguir ativos da B3; pôr e tirar ativos dos EUA da lista de estudo.",
  "Adicionar um ativo a uma carteira, com a quantidade e o preço médio que você já tem.",
  "Adicionar renda fixa por valor, título do Tesouro Direto e Treasury americano.",
  "Escolher o teto de um ativo da carteira: sem teto, um valor seu ou um método (Bazin, Graham, VP, Rendimento).",
  "Criar carteira e mudar nome, ordem, titular do IR ou arquivar. Apagar carteira, nunca: só arquivar.",
  "Mudar as metas por classe de uma carteira.",
  "Lançar, editar e apagar lançamentos (compra, saldo inicial, desdobramento e os outros tipos) de um ativo que já está na carteira, com as regras do formulário.",
  "Registrar um aporte feito, com as compras e o que veio do caixa, e transferir cotas entre as suas carteiras.",
  "Importar o extrato da Área do Investidor da B3, depois de mostrar a prévia.",
  "Criar, mudar e apagar objetivos (inclusive os de índice e a meta de renda) e escolher ou tirar a estratégia de cada um.",
  "Lançar, editar e apagar proventos lançados à mão.",
  "Marcar DARF como pago, informar o IR retido e o saldo de antes do Prumo; criar e renomear titular do IR, só com o nome.",
  "Mudar o limite por ativo, as regras da análise, os proventos automáticos, os alertas, os ajustes da cesta, os limites e as suas notas de estabilidade do Selo Prumo e os filtros guardados do Rastreador.",
  "Criar, editar e apagar perguntas do questionário (apagar uma pergunta respondida leva as respostas, e o Desfazer as devolve), e usar o dado no lugar da sua resposta.",
  "Desfazer uma mudança que um assistente fez, seja resposta ou ação: a mais nova, ou uma que ele escolha pelo id. A que não se desfaz mais fica, e nenhuma outra é desfeita no lugar dela.",
] as const;

export const CANNOT = [
  "Apagar uma carteira.",
  "Tirar um ativo da carteira. A exceção é desfazer um ativo que um assistente adicionou e que ainda não tem lançamento.",
  "Apagar provento automático ou importado.",
  "Apagar titular do IR.",
  "Vincular ou desvincular o Telegram, ou mandar o teste.",
  "Mudar o próprio acesso (Assistentes de IA).",
  "Restaurar o padrão do questionário.",
  "Apagar o histórico das respostas e das mudanças.",
  "Ver ou informar CPF, documentos, e-mail ou número de conta da corretora.",
] as const;

/** O rodapé do "pode e não pode", com o limite que vem do servidor. */
export function canFooter(perMinute: number): string {
  return `O que o assistente lê, inclusive os valores da carteira, vai para a empresa que o oferece (Anthropic, OpenAI, Microsoft, Google…), pelas regras de cada uma. O Prumo aceita até ${perMinute} gravações por minuto, somando respostas e mudanças de todos os assistentes.`;
}

const PERIOD_PHRASE: Record<ActivityPeriod, string> = { "7d": "nos últimos 7 dias", "30d": "nos últimos 30 dias", all: "desde o começo" };

export const PERIOD_LABEL: Record<ActivityPeriod, string> = { "7d": "7 dias", "30d": "30 dias", all: "Tudo" };

/** O nome de cada visão da atividade, na ordem do seletor. */
export const VIEW_LABEL: Record<ActivityView, string> = { answers: "Respostas", changes: "Mudanças", access: "Todos os acessos" };

/** A conta de uma visão no período. */
export function viewCount(count: ActivityCount, view: ActivityView): number {
  if (view === "access") return count.accesses;
  // Servidor de antes das mudanças: a conta não vem, e vale zero.
  return view === "changes" ? (count.changes ?? 0) : count.answers;
}

/**
 * Quantas linhas a visão tem sem o filtro do período, para o "Ordenar por"
 * (§ 2.1 da spec: conta a lista sem filtro, e o controle não pisca ao trocar
 * de período). `all` é a conta de todo o período guardado, linha a linha:
 * lotes de respostas, mudanças ou acessos, sem o teto da lista.
 */
export function unfilteredRows(all: ActivityCount, view: ActivityView): number {
  return view === "answers" ? all.batches : viewCount(all, view);
}

/** A opção do seletor com a conta do período ("Mudanças · 3"); sem o dado ainda, só o nome. */
export function viewOption(view: ActivityView, count: number | null): string {
  return count === null ? VIEW_LABEL[view] : `${VIEW_LABEL[view]} · ${count}`;
}

/** O título-conclusão da atividade (D3.7), pela visão escolhida. */
export function activityTitle(count: ActivityCount, period: ActivityPeriod, view: ActivityView): string {
  if (view === "access") {
    if (count.accesses === 0) return `Nenhum acesso de assistente ${PERIOD_PHRASE[period]}`;
    return `${count.accesses} ${plural(count.accesses, ["acesso", "acessos"])} de assistentes ${PERIOD_PHRASE[period]}`;
  }
  if (view === "changes") {
    const changes = viewCount(count, "changes");
    if (changes === 0) return `Nenhuma mudança via MCP ${PERIOD_PHRASE[period]}`;
    return `${changes} ${plural(changes, ["mudança", "mudanças"])} via MCP ${PERIOD_PHRASE[period]}`;
  }
  if (count.answers === 0) return `Nenhuma resposta via MCP ${PERIOD_PHRASE[period]}`;
  const assets = `${count.assets} ${plural(count.assets, ["ativo", "ativos"])}`;
  return `${count.answers} ${plural(count.answers, ["resposta", "respostas"])} via MCP ${PERIOD_PHRASE[period]}, em ${assets}`;
}

/** O subtítulo: por quanto tempo cada coisa fica guardada. */
export function retentionText(days: number): string {
  return `Os acessos ficam guardados por ${days} dias; as respostas e as mudanças, para sempre.`;
}

/** Quantas linhas cada visão traz, no máximo: a ordem escolhe quais entram (o servidor ordena antes de cortar). */
export const ACTIVITY_CAP: Record<ActivityView, number> = { answers: 100, changes: 100, access: 200 };

const ACTIVITY_NOUN: Record<ActivityView, string> = { answers: "lotes", changes: "mudanças", access: "acessos" };

/** O que as frases do recorte usam: a visão (pelo nome e gênero dela), o sentido e as contas. */
type CutContext = {
  asc: boolean;
  /** A lista chegou ao teto: a frase diz quais entraram, não quantas. */
  atCap: boolean;
  cap: number;
  shown: number;
  /** "lotes", "mudanças" ou "acessos". */
  noun: string;
  /** "mudanças" é feminino; "lotes" e "acessos", masculino. */
  feminine: boolean;
};

/** O item do par que vale no sentido: o primeiro no crescente, o segundo no decrescente. */
function inDirection(context: CutContext, pair: readonly [asc: string, desc: string]): string {
  return context.asc ? pair[0] : pair[1];
}

/** Pelo assistente ou pelo ativo: "Os 100 primeiros pelo ativo, de A a Z", "4 lotes, pelo ativo, de Z a A". */
function cutByName(context: CutContext, what: string): string {
  const az = inDirection(context, ["de A a Z", "de Z a A"]);
  if (!context.atCap) return `${context.shown} ${context.noun}, ${what}, ${az}`;
  const the = context.feminine ? "As" : "Os";
  const firsts = context.feminine ? "primeiras" : "primeiros";
  return `${the} ${context.cap} ${firsts} ${what}, ${az}`;
}

/** Pela data: "Os 100 lotes mais recentes do período", "7 mudanças, da mais nova para a mais velha". */
function cutByTime(context: CutContext): string {
  const { feminine, noun } = context;
  if (context.atCap) {
    const the = feminine ? "As" : "Os";
    const oldest = feminine ? "mais antigas" : "mais antigos";
    return `${the} ${context.cap} ${noun} ${inDirection(context, [oldest, "mais recentes"])} do período`;
  }
  const span: readonly [string, string] = feminine
    ? ["da mais velha para a mais nova", "da mais nova para a mais velha"]
    : ["do mais velho para o mais novo", "do mais novo para o mais velho"];
  return `${context.shown} ${noun}, ${inDirection(context, span)}`;
}

/** Pelo tamanho do lote: "Os 100 maiores lotes do período", "3 lotes, do maior para o menor". */
function cutByCount(context: CutContext): string {
  if (context.atCap) return `Os ${context.cap} ${inDirection(context, ["menores", "maiores"])} lotes do período`;
  return `${context.shown} lotes, ${inDirection(context, ["do menor para o maior", "do maior para o menor"])}`;
}

/** Pelo tipo de mudança: "As 100 primeiras pelo tipo de mudança", "7 mudanças, pelo tipo de mudança, ao contrário". */
function cutByAction(context: CutContext): string {
  const how = inDirection(context, ["pelo tipo de mudança", "pelo tipo de mudança, ao contrário"]);
  return context.atCap ? `As ${context.cap} primeiras ${how}` : `${context.shown} mudanças, ${how}`;
}

/** Pelo resultado: "Os 200 primeiros, recusas e falhas antes", "9 acessos, recusas e falhas primeiro". */
function cutByOutcome(context: CutContext): string {
  if (context.atCap) return `Os ${context.cap} primeiros, recusas e falhas ${inDirection(context, ["antes", "por último"])}`;
  return `${context.shown} acessos, recusas e falhas ${inDirection(context, ["primeiro", "por último"])}`;
}

/**
 * O recorte da lista, pela ordem que está na tela (docs/design.md, "Ordenar
 * tabelas e listas"): no teto, quais entraram ("Os 100 lotes mais recentes do
 * período", "Os 200 primeiros, recusas e falhas antes"); abaixo dele, quantas
 * e em que ordem ("12 mudanças, da mais nova para a mais velha"). Com menos de
 * duas linhas não há ordem a dizer.
 */
export function activityCut(view: ActivityView, order: { by: string; dir: "asc" | "desc" }, shown: number): string | null {
  if (shown < 2) return null;
  const cap = ACTIVITY_CAP[view];
  const context: CutContext = { asc: order.dir === "asc", atCap: shown >= cap, cap, shown, noun: ACTIVITY_NOUN[view], feminine: view === "changes" };
  switch (order.by) {
    case "client":
      return cutByName(context, "pelo assistente");
    case "symbol":
      return cutByName(context, "pelo ativo");
    case "at":
      return cutByTime(context);
    case "count":
      return cutByCount(context);
    case "action":
      return cutByAction(context);
    case "outcome":
      return cutByOutcome(context);
    default:
      return null;
  }
}

/** O chip do período com a conta da visão: "7 dias · 14"; sem o dado ainda, só o período. */
export function periodChip(period: ActivityPeriod, count: ActivityCount | null, view: ActivityView): string {
  return count === null ? PERIOD_LABEL[period] : `${PERIOD_LABEL[period]} · ${viewCount(count, view)}`;
}

/** O vazio de cada visão: o título já diz "Nenhuma…"; aqui, o que vem. */
export const EMPTY_ANSWERS = "Quando um assistente responder o questionário, o lote aparece aqui, com Desfazer.";
export const EMPTY_CHANGES =
  "Quando um assistente seguir um ativo, adicioná-lo a uma carteira, escolher um teto, mexer numa carteira, nas metas, nos lançamentos, nos objetivos, nos proventos, no IR, nos ajustes, nos filtros ou nas perguntas, a mudança aparece aqui, com Desfazer.";
export const EMPTY_ACCESS = "Quando um assistente usar o Prumo, cada pedido aparece aqui, aceito ou recusado.";

type ToolContext = {
  /** " de FORT3", ou nada sem símbolo. */
  of: string;
  /** O símbolo, ou "um ativo". */
  s: string;
  symbol: string | null;
  count: number | null;
  us: boolean;
};

/** O pedido aceito (no passado) e o recusado ou que falhou (como pedido). */
type ToolPhrase = { done: (c: ToolContext) => string; asked: (c: ToolContext) => string };

const fixed = (done: string, asked: string): ToolPhrase => ({ done: () => done, asked: () => asked });

/** "Importou da B3: 12 lançamentos e proventos" (a contagem soma os dois); sem nada novo, "Importou da B3". */
function importedText(c: ToolContext): string {
  if (c.count === null || c.count < 1) return "Importou da B3";
  return `Importou da B3: ${c.count} ${plural(c.count, ["lançamento ou provento", "lançamentos e proventos"])}`;
}

/**
 * O desfazer no registro: a contagem é de respostas desfeitas; a ação desfeita
 * vem sem contagem; zero é o pedido que nada desfez (a mudança não se desfaz
 * mais, e nenhuma outra é desfeita no lugar dela).
 */
function undoneText(c: ToolContext): string {
  if (c.count === 0) return `Tentou desfazer uma mudança${c.of}: nada se desfez`;
  if (c.count !== null && c.count >= 1) return `Desfez ${c.count} ${plural(c.count, ["resposta", "respostas"])}${c.of}`;
  return `Desfez uma mudança${c.of}`;
}

/** As ferramentas do MCP (docs/mcp.md § Ferramentas; o nome é código, em inglês). */
const TOOL_TEXT: Record<string, ToolPhrase> = {
  list_followed_assets: fixed("Listou os seus ativos", "Pediu para listar os seus ativos"),
  get_asset_profile: { done: (c) => `Leu a ficha${c.of}`, asked: (c) => `Pediu para ler a ficha${c.of}` },
  get_questionnaire: { done: (c) => `Leu o questionário${c.of}`, asked: (c) => `Pediu para ler o questionário${c.of}` },
  answer_questions: {
    done: (c) => `Respondeu ${c.count ?? 0} ${plural(c.count ?? 0, ["pergunta", "perguntas"])}${c.of}`,
    asked: (c) => `Pediu para responder perguntas${c.of}`,
  },
  undo_last_batch: { done: undoneText, asked: () => "Pediu para desfazer uma mudança" },
  get_portfolio: fixed("Leu a carteira", "Pediu para ler a carteira"),
  list_contributions: fixed("Leu os aportes", "Pediu para ler os aportes"),
  get_income: { done: (c) => (c.symbol ? `Leu os proventos de ${c.symbol}` : "Leu os proventos recebidos"), asked: () => "Pediu para ler os proventos" },
  get_taxes: fixed("Leu os impostos", "Pediu para ler os impostos"),
  search_assets: fixed("Buscou ativos", "Pediu para buscar ativos"),
  screen_assets: fixed("Usou o Rastreador", "Pediu para usar o Rastreador"),
  follow_asset: {
    done: (c) => (c.us ? `Pôs ${c.s} na lista de estudo` : `Seguiu ${c.s}`),
    asked: (c) => (c.us ? `Pediu para pôr ${c.s} na lista de estudo` : `Pediu para seguir ${c.s}`),
  },
  unfollow_asset: {
    done: (c) => (c.us ? `Tirou ${c.s} da lista de estudo` : `Deixou de seguir ${c.s}`),
    asked: (c) => (c.us ? `Pediu para tirar ${c.s} da lista de estudo` : `Pediu para deixar de seguir ${c.s}`),
  },
  add_to_portfolio: { done: (c) => `Adicionou ${c.s} a uma carteira`, asked: (c) => `Pediu para adicionar ${c.s} a uma carteira` },
  set_ceiling: { done: (c) => `Mudou o teto de ${c.s}`, asked: (c) => `Pediu para mudar o teto de ${c.s}` },
  get_cash: fixed("Leu o caixa", "Pediu para ler o caixa"),
  create_portfolio: fixed("Criou uma carteira", "Pediu para criar uma carteira"),
  update_portfolio: fixed("Editou uma carteira", "Pediu para editar uma carteira"),
  set_class_targets: fixed("Mudou as metas por classe", "Pediu para mudar as metas por classe"),
  list_transactions: { done: (c) => `Leu os lançamentos${c.of}`, asked: (c) => `Pediu para ler os lançamentos${c.of}` },
  add_transaction: { done: (c) => `Lançou em ${c.s}`, asked: (c) => `Pediu para lançar em ${c.s}` },
  update_transaction: { done: (c) => `Editou um lançamento${c.of}`, asked: (c) => `Pediu para editar um lançamento${c.of}` },
  delete_transaction: { done: (c) => `Apagou um lançamento${c.of}`, asked: (c) => `Pediu para apagar um lançamento${c.of}` },
  register_contribution: fixed("Registrou um aporte", "Pediu para registrar um aporte"),
  transfer_position: { done: (c) => `Transferiu ${c.s} entre carteiras`, asked: (c) => `Pediu para transferir ${c.s} entre carteiras` },
  preview_b3_import: fixed("Fez a prévia da importação da B3", "Pediu a prévia da importação da B3"),
  commit_b3_import: { done: importedText, asked: () => "Pediu para importar da B3" },
  plan_contribution: fixed("Calculou um aporte", "Pediu para calcular um aporte"),
  compare_paths: fixed("Comparou os caminhos do aporte", "Pediu para comparar os caminhos do aporte"),
  get_price_history: fixed("Leu o histórico de preços", "Pediu para ler o histórico de preços"),
  simulate: fixed("Simulou um aporte no passado", "Pediu para simular um aporte no passado"),
  get_performance: fixed("Leu a rentabilidade", "Pediu para ler a rentabilidade"),
  get_risk: fixed("Leu o risco da carteira", "Pediu para ler o risco da carteira"),
  get_analysis: fixed("Leu os pontos a ver", "Pediu para ler os pontos a ver"),
  get_income_history: fixed("Leu o histórico da renda", "Pediu para ler o histórico da renda"),
  get_income_projection: fixed("Leu a projeção da renda", "Pediu para ler a projeção da renda"),
  get_agenda: fixed("Leu a agenda", "Pediu para ler a agenda"),
  get_news: fixed("Leu as notícias", "Pediu para ler as notícias"),
  get_objectives: fixed("Leu os objetivos", "Pediu para ler os objetivos"),
  get_objective_strategies: fixed("Leu as estratégias de um objetivo", "Pediu para ler as estratégias de um objetivo"),
  get_basket_candidates: fixed("Leu a cesta", "Pediu para ler a cesta"),
  get_movements: fixed("Leu os movimentos do pregão", "Pediu para ler os movimentos do pregão"),
  get_asset_movement: { done: (c) => `Leu o movimento do preço${c.of}`, asked: (c) => `Pediu para ler o movimento do preço${c.of}` },
  get_seal: { done: (c) => `Leu o Selo Prumo${c.of}`, asked: () => "Pediu para ler o Selo Prumo" },
  calculate: fixed("Usou uma calculadora", "Pediu para usar uma calculadora"),
  get_composition: fixed("Leu a composição da carteira", "Pediu para ler a composição da carteira"),
  get_results: fixed("Leu os resultados trimestrais", "Pediu para ler os resultados trimestrais"),
  compare_assets: fixed("Comparou ativos", "Pediu para comparar ativos"),
  get_tax_return: fixed("Leu a declaração anual", "Pediu para ler a declaração anual"),
  manage_objective: fixed("Mexeu nos objetivos", "Pediu para mexer nos objetivos"),
  set_objective_strategy: fixed("Mudou a estratégia de um objetivo", "Pediu para mudar a estratégia de um objetivo"),
  manage_income: { done: (c) => (c.symbol ? `Mexeu nos proventos de ${c.symbol}` : "Mexeu nos proventos"), asked: () => "Pediu para mexer nos proventos" },
  update_taxes: fixed("Mudou dados do imposto", "Pediu para mudar dados do imposto"),
  manage_taxpayer: fixed("Mexeu num titular do IR", "Pediu para mexer num titular do IR"),
  set_asset_limit: fixed("Mudou o limite por ativo", "Pediu para mudar o limite por ativo"),
  set_analysis_rules: fixed("Mudou as regras da análise", "Pediu para mudar as regras da análise"),
  set_income_auto: fixed("Mudou os proventos automáticos", "Pediu para mudar os proventos automáticos"),
  set_alerts: fixed("Mudou os alertas", "Pediu para mudar os alertas"),
  set_basket_settings: fixed("Mudou os ajustes da cesta", "Pediu para mudar os ajustes da cesta"),
  set_seal: fixed("Mudou o Selo Prumo", "Pediu para mudar o Selo Prumo"),
  manage_saved_screen: fixed("Mexeu nos filtros guardados", "Pediu para mexer nos filtros guardados"),
  manage_checklist: fixed("Mexeu nas perguntas do questionário", "Pediu para mexer nas perguntas do questionário"),
  adopt_auto_answers: {
    done: (c) => `Passou ${c.count ?? 0} ${plural(c.count ?? 0, ["resposta", "respostas"])} ao dado`,
    asked: () => "Pediu para usar o dado no lugar das respostas",
  },
};

/**
 * O que o assistente fez, pela ferramenta: o aceito no passado ("Seguiu FORT3"),
 * o recusado ou que falhou como pedido ("Pediu para seguir FORT3"). Ferramenta
 * nova que o front ainda não conhece aparece pelo nome, nunca some.
 */
export function toolText(entry: Pick<AccessEntry, "tool" | "symbol" | "count" | "market" | "outcome">): string {
  const context: ToolContext = {
    of: entry.symbol ? ` de ${entry.symbol}` : "",
    s: entry.symbol ?? "um ativo",
    symbol: entry.symbol,
    count: entry.count,
    us: entry.market === "us",
  };
  const done = entry.outcome === "ok";
  const phrase = Object.hasOwn(TOOL_TEXT, entry.tool) ? TOOL_TEXT[entry.tool] : undefined;
  if (phrase) return done ? phrase.done(context) : phrase.asked(context);
  return done ? `Usou ${entry.tool}${context.of}` : `Pediu ${entry.tool}${context.of}`;
}

type OutcomeEntry = Pick<AccessEntry, "outcome" | "symbol" | "market">;

/** O motivo de cada recusa que a tela conhece; com o símbolo quando ele ajuda. */
const OUTCOME_TEXT: Record<string, (entry: OutcomeEntry) => string> = {
  ok: () => "Feito",
  refused_disabled: () => "Recusado: acesso desligado",
  refused_blocked: () => "Recusado: assistente bloqueado",
  refused_rate_limit: () => "Recusado: limite de gravações por minuto",
  refused_not_followed: (e) => (e.symbol ? `Recusado: ${e.symbol} não é seguido` : "Recusado: ativo não seguido"),
  refused_not_held: (e) => (e.symbol ? `Recusado: ${e.symbol} não está na carteira` : "Recusado: ativo fora da carteira"),
  refused_ambiguous: () => "Recusado: faltou dizer qual carteira",
  // Sem símbolo, a recusa pode ser de carteira ou de lançamento: o texto não diz qual.
  refused_not_found: (e) => (e.symbol ? `Recusado: ${e.symbol} não encontrado` : "Recusado: não encontrado"),
  refused_invalid: () => "Recusado: pedido inválido",
  // Os nomes que o backend pode criar (mcp2 § 8.4): já traduzidos, para não aparecerem como código.
  refused_duplicate: (e) => (e.symbol ? `Recusado: ${e.symbol} já está nessa carteira` : "Recusado: já existe"),
  refused_limit: (e) => (e.market === "us" ? "Recusado: lista de estudo cheia" : "Recusado: seguidos no limite"),
  refused_out_of_scope: () => "Recusado: esse ativo entra só pelo app",
  failed: () => "Falhou",
};

/** O resultado de um acesso: "Feito" ou a recusa com o motivo (a palavra vem sempre, além do ícone); código novo, pelo nome. */
export function outcomeText(entry: OutcomeEntry): string {
  const known = Object.hasOwn(OUTCOME_TEXT, entry.outcome) ? OUTCOME_TEXT[entry.outcome] : undefined;
  if (known) return known(entry);
  return entry.outcome.startsWith("refused_") ? `Recusado (código ${entry.outcome})` : `Resultado: ${entry.outcome}`;
}

/** Como desconectar (D3.7), aberto no fim da página. */
export const DISCONNECT_STEPS = [
  { lead: "Desligar o acesso", rest: ", no alto desta página: o Prumo recusa na hora todo pedido de assistente, inclusive de quem já entrou." },
  { lead: "Bloquear", rest: " um assistente na lista: só ele passa a ser recusado." },
  { lead: "", rest: "Encerrar o login no Cloudflare: no painel do Cloudflare Zero Trust, na aplicação do MCP do Prumo, revogue as sessões. O assistente vai pedir login de novo." },
  { lead: "", rest: "No próprio assistente, remova o conector." },
] as const;

/** O que fica para uma próxima etapa: clientes sem o login OAuth, que precisam de token de serviço. */
export const LATER_CLIENTS =
  "Em uma próxima etapa: o agente do Copilot no github.com, a API Responses da OpenAI e o Gemini Enterprise. Eles não fazem o login sozinhos e precisam de um token de serviço, que o Prumo ainda não emite.";

/** Depois de desligar: o estado com o Desfazer (sem aviso com prazo). */
export const TURNED_OFF_NOW = "Desligado agora.";
