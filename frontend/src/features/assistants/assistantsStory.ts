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
  const answers = week?.answers ?? 0;
  const recent = answers === 0 ? "nenhuma resposta via MCP nos últimos 7 dias" : `${answers} ${plural(answers, ["resposta", "respostas"])} via MCP nos últimos 7 dias`;
  return `${who}; ${recent}.`;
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
export const TURN_ON_HINT = "Ligue o acesso para o assistente conseguir entrar.";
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

/** O que o assistente pode e não pode fazer (D3.5, com a decisão do dono: ele também responde quem está na carteira). */
export const CAN = [
  "Listar os ativos que você segue na B3 e os da sua lista de estudo dos EUA, dizendo quais estão na carteira e quantas perguntas faltam em cada um.",
  "Ler a ficha pública de um desses ativos: nome, classe, setor, preço de fechamento e os indicadores do rastreador.",
  "Ler o questionário de um ativo seguido ou da carteira: as suas perguntas, a sua resposta e a do dado público, com a evidência.",
  "Responder Sim, Não ou limpar uma pergunta de um ativo seguido ou da carteira. A resposta grava na hora, marcada via MCP com data, hora e o nome do assistente, e você pode desfazer. Na carteira, ela muda a nota do aporte.",
  "Desfazer o lote mais novo que um assistente gravou.",
] as const;

export const CANNOT = [
  "Ver quantidades, preço médio, valores, aportes, proventos recebidos ou impostos.",
  "Criar, mudar ou apagar perguntas do questionário.",
  "Seguir, deixar de seguir, adicionar à carteira ou escolher teto.",
  "Apagar o histórico das respostas.",
] as const;

/** O rodapé do "pode e não pode", com o limite que vem do servidor. */
export function canFooter(perMinute: number): string {
  return `O que o assistente lê vai para a empresa que o oferece (Anthropic, OpenAI, Microsoft, Google…), pelas regras de cada uma. O Prumo aceita até ${perMinute} gravações de respostas por minuto, somando todos os assistentes.`;
}

const PERIOD_PHRASE: Record<ActivityPeriod, string> = { "7d": "nos últimos 7 dias", "30d": "nos últimos 30 dias", all: "desde o começo" };

export const PERIOD_LABEL: Record<ActivityPeriod, string> = { "7d": "7 dias", "30d": "30 dias", all: "Tudo" };

/** O título-conclusão da atividade (D3.7), pela visão escolhida. */
export function activityTitle(count: ActivityCount, period: ActivityPeriod, view: ActivityView): string {
  if (view === "access") {
    if (count.accesses === 0) return `Nenhum acesso de assistente ${PERIOD_PHRASE[period]}`;
    return `${count.accesses} ${plural(count.accesses, ["acesso", "acessos"])} de assistentes ${PERIOD_PHRASE[period]}`;
  }
  if (count.answers === 0) return `Nenhuma resposta via MCP ${PERIOD_PHRASE[period]}`;
  const assets = `${count.assets} ${plural(count.assets, ["ativo", "ativos"])}`;
  return `${count.answers} ${plural(count.answers, ["resposta", "respostas"])} via MCP ${PERIOD_PHRASE[period]}, em ${assets}`;
}

/** O subtítulo: por quanto tempo cada coisa fica guardada. */
export function retentionText(days: number): string {
  return `Os acessos ficam guardados por ${days} dias; as respostas, para sempre.`;
}

/** O chip do período com a conta da visão: "7 dias · 14". */
export function periodChip(period: ActivityPeriod, count: ActivityCount, view: ActivityView): string {
  return `${PERIOD_LABEL[period]} · ${view === "access" ? count.accesses : count.answers}`;
}

export const NO_ACTIVITY = "Nenhum acesso de assistente ainda.";

/**
 * O que o assistente fez, pela ferramenta (docs/mcp.md § Ferramentas; o nome é
 * código, em inglês). Ferramenta nova que o front ainda não conhece aparece
 * pelo nome, nunca some.
 */
export function toolText(entry: Pick<AccessEntry, "tool" | "symbol" | "count">): string {
  const of = entry.symbol ? ` de ${entry.symbol}` : "";
  const count = entry.count ?? 0;
  switch (entry.tool) {
    case "list_followed_assets":
      return "Listou os seus ativos";
    case "get_asset_profile":
      return `Leu a ficha${of}`;
    case "get_questionnaire":
      return `Leu o questionário${of}`;
    case "answer_questions":
      return `Respondeu ${count} ${plural(count, ["pergunta", "perguntas"])}${of}`;
    case "undo_last_batch":
      return `Desfez ${count} ${plural(count, ["resposta", "respostas"])}${of}`;
    default:
      return `Usou ${entry.tool}${of}`;
  }
}

/** O resultado de um acesso: "Feito" ou a recusa com o motivo (a palavra vem sempre, além do ícone). */
export function outcomeText(entry: Pick<AccessEntry, "outcome" | "symbol">): string {
  switch (entry.outcome) {
    case "ok":
      return "Feito";
    case "refused_disabled":
      return "Recusado: acesso desligado";
    case "refused_blocked":
      return "Recusado: assistente bloqueado";
    case "refused_rate_limit":
      return "Recusado: limite de pedidos";
    case "refused_not_followed":
      return entry.symbol ? `Recusado: ${entry.symbol} não é seguido` : "Recusado: ativo não seguido";
    case "refused_invalid":
      return "Recusado: pedido inválido";
    case "failed":
      return "Falhou";
  }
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
