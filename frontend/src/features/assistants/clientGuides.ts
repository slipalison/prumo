/*
 * Como conectar cada assistente (designer.md D3.6; pesquisa de clientes MCP de
 * 09/12/2026): os que fazem o login OAuth do Cloudflare sozinhos. Cada passo é
 * texto com trechos de código (um comando, um caminho de arquivo); o trecho de
 * configuração vem com uma chave por linha, para só a linha do endereço
 * quebrar no celular. O endereço entra em `{url}`, preenchido com o que o
 * servidor manda (nunca escrito aqui: o repositório é público).
 */

/** Um pedaço de passo: texto, ou código para copiar ao pé da letra. */
export type StepPart = string | { code: string };

export type ClientGuide = {
  id: string;
  /** O nome da aba. */
  label: string;
  /** Uma linha antes dos passos (onde vale, o que precisa). */
  lead?: string;
  steps: ReadonlyArray<readonly StepPart[]>;
  /** O trecho para copiar: um comando ou um arquivo de configuração. */
  snippet?: { title: string; code: string; copyLabel: string };
};

const TEST_STEP: readonly StepPart[] = ["Para testar, peça: “Quais ativos eu sigo no Prumo?”. A resposta lista os seus seguidos."];

function loginStep(client: string, how: readonly StepPart[]): readonly StepPart[] {
  return [...how, `: o ${client} abre a tela de login do Cloudflare. Entre com o seu e-mail do Prumo e autorize.`];
}

export const CLIENT_GUIDES: readonly ClientGuide[] = [
  {
    id: "claude",
    label: "Claude",
    lead: "No site, no app do computador e no celular: o conector adicionado num vale nos outros.",
    steps: [
      ["No Claude, abra Configurações › Conectores e escolha Adicionar conector personalizado."],
      ["Dê o nome Prumo e cole o endereço acima."],
      loginStep("Claude", ["Na primeira vez, toque em Conectar"]),
      TEST_STEP,
    ],
  },
  {
    id: "claude-code",
    label: "Claude Code",
    steps: [
      ["No terminal, adicione o servidor com o comando abaixo."],
      loginStep("navegador", ["Dentro do Claude Code, rode ", { code: "/mcp" }, ", escolha prumo e Autenticar"]),
      TEST_STEP,
    ],
    snippet: { title: "Terminal", code: "claude mcp add --transport http prumo {url}", copyLabel: "Copiar o comando do Claude Code" },
  },
  {
    id: "chatgpt",
    label: "ChatGPT",
    steps: [
      ["No ChatGPT, abra Configurações › Apps e conectores. Se Criar não aparecer, ligue o modo desenvolvedor em Avançado."],
      ["Em Criar, dê o nome Prumo, cole o endereço acima e escolha OAuth como autenticação."],
      loginStep("ChatGPT", ["Na primeira vez, toque em Conectar"]),
      TEST_STEP,
    ],
  },
  {
    id: "codex",
    label: "Codex",
    steps: [
      ["No arquivo ", { code: "~/.codex/config.toml" }, ", adicione o trecho abaixo."],
      loginStep("navegador", ["No terminal, rode ", { code: "codex mcp login prumo" }]),
      TEST_STEP,
    ],
    snippet: { title: "~/.codex/config.toml", code: '[mcp_servers.prumo]\nurl = "{url}"', copyLabel: "Copiar o trecho do config.toml" },
  },
  {
    id: "copilot",
    label: "Copilot (VS Code)",
    steps: [
      ["Na pasta do projeto, crie ", { code: ".vscode/mcp.json" }, " com o trecho abaixo (ou rode MCP: Add Server na paleta de comandos)."],
      loginStep("VS Code", ["No arquivo, toque em Iniciar, acima de prumo"]),
      ["No chat do Copilot, no modo Agente, peça: “Quais ativos eu sigo no Prumo?”. A resposta lista os seus seguidos."],
    ],
    snippet: {
      title: ".vscode/mcp.json",
      code: '{\n  "servers": {\n    "prumo": {\n      "type": "http",\n      "url": "{url}"\n    }\n  }\n}',
      copyLabel: "Copiar o trecho do mcp.json",
    },
  },
  {
    id: "gemini",
    label: "Gemini CLI",
    steps: [
      ["No arquivo ", { code: "~/.gemini/settings.json" }, ", adicione o trecho abaixo."],
      loginStep("navegador", ["No Gemini CLI, rode ", { code: "/mcp auth prumo" }]),
      TEST_STEP,
    ],
    snippet: {
      title: "~/.gemini/settings.json",
      code: '{\n  "mcpServers": {\n    "prumo": {\n      "httpUrl": "{url}"\n    }\n  }\n}',
      copyLabel: "Copiar o trecho do settings.json",
    },
  },
  {
    id: "opencode",
    label: "OpenCode",
    steps: [
      ["No ", { code: "opencode.json" }, " do projeto (ou em ", { code: "~/.config/opencode/opencode.json" }, "), adicione o trecho abaixo."],
      loginStep("navegador", ["No terminal, rode ", { code: "opencode mcp auth prumo" }]),
      TEST_STEP,
    ],
    snippet: {
      title: "opencode.json",
      code: '{\n  "$schema": "https://opencode.ai/config.json",\n  "mcp": {\n    "prumo": {\n      "type": "remote",\n      "url": "{url}"\n    }\n  }\n}',
      copyLabel: "Copiar o trecho do opencode.json",
    },
  },
  {
    id: "outro",
    label: "Outro cliente",
    lead: "Precisa aceitar conector remoto por HTTP e login OAuth.",
    steps: [
      ["Abra a área de conectores (ou de servidores MCP) do seu assistente."],
      ["Adicione um conector remoto com o endereço acima."],
      ["Na primeira vez, o assistente abre a tela de login do Cloudflare: entre com o seu e-mail do Prumo e autorize."],
      TEST_STEP,
    ],
  },
];

/** O trecho com o endereço do servidor no lugar; sem endereço, um marcador que diz o que falta. */
export function fillUrl(code: string, url: string | null): string {
  return code.replaceAll("{url}", url ?? "<endereço do servidor>");
}
