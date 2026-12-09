# Assistentes de IA pelo MCP

O Prumo tem um servidor [MCP](https://modelcontextprotocol.io) em `/mcp`: um
assistente de IA da própria pessoa (Claude, ChatGPT, um agente de linha de
comando) lê os ativos que ela segue, lê o questionário de cada um e responde as
perguntas por ela, com nota curta do motivo. Toda resposta fica no histórico do
Prumo e se desfaz. O que a tela mostra e controla está em
[api.md](api.md#assistentes-de-ia-mcp) (Ajustes › Assistentes de IA) e em
[api.md](api.md#respostas-do-questionário-estudo-histórico-e-desfazer)
(respostas de estudo, histórico e Desfazer).

**Nada da carteira sai pelo MCP**: nem quantidade, nem valor, nem total, nem
lançamento. O assistente não apaga ativo, não edita pergunta e não vê notícia.

## Arquitetura do acesso

```
assistente ──OAuth──▶ Cloudflare Access (aplicação do MCP, AUD própria)
                          │  Cf-Access-Jwt-Assertion (JWT do Access)
                          ▼
                     túnel ▶ gateway do cluster (host do MCP: só /mcp)
                          ▼
                     app: /mcp ── confere o JWT (AUD do MCP, só o cabeçalho)
                          │        e o Host (só o host público do MCP)
                          ▼
                     rmcp, Streamable HTTP, sem sessão
```

- **Uma aplicação do Access só para o MCP**, num host próprio
  (`prumo-mcp.<seu domínio>`), com **Managed OAuth** ligado: o Access vira o
  servidor de autorização (descoberta em `/.well-known/…`, registro dinâmico de
  cliente, PKCE). O assistente recebe um token opaco; a origem recebe o JWT do
  Access em `Cf-Access-Jwt-Assertion`, como no site.
- **AUD separada.** A aplicação do MCP tem outro AUD (`CF_ACCESS_MCP_AUD`). O
  `/mcp` só aceita JWT com esse AUD, e a `/api` continua aceitando só o do site
  (`CF_ACCESS_AUD`): o token de um não abre o outro. Os dois usam o mesmo team e
  o mesmo JWKS.
- **Só o cabeçalho.** O `/mcp` não lê o cookie `CF_Authorization`: assistente não
  é navegador, e sem cookie uma página de fora não chama ferramenta com a sessão
  de quem está logado no site.
- **Só o host do MCP.** O SDK confere o `Host` (proteção contra DNS rebinding)
  contra o host de `MCP_PUBLIC_URL`. Pelo host do site, o `/mcp` recusa (e o
  token do site já seria recusado antes).
- **Sem sessão.** O servidor roda com `NeverSessionManager`: cada pedido HTTP se
  resolve sozinho, nas duas réplicas, sem afinidade. Só `POST`; resposta em JSON.
- **A pessoa é o `email` do JWT**, a mesma pessoa do site.

## Configuração

| Variável | O que é |
| --- | --- |
| `CF_ACCESS_MCP_AUD` | O AUD da aplicação do Access do MCP. Obrigatória no modo Access. |
| `MCP_PUBLIC_URL` | O endereço público, `https://prumo-mcp.<seu domínio>/mcp`. O host dele é o único aceito no `/mcp`, e a tela de Ajustes o mostra. |
| `APP_PUBLIC_URL` | Opcional. O endereço do site; as respostas das ferramentas apontam a Página do ativo ("para conferir ou desfazer"). |
| `MCP_WRITES_PER_MINUTE` | Opcional, padrão 60 (1 a 1000). Escritas aceitas por pessoa por minuto, somadas nas duas réplicas. |

Ligado no modo Access com `CF_ACCESS_MCP_AUD` e `MCP_PUBLIC_URL`; no modo dev,
só com `MCP_PUBLIC_URL` (toda chamada entra como a pessoa do modo dev).
Faltando alguma, o `/mcp` responde `404` com `code: mcp_disabled`, e
`GET /settings/assistants` lista o que falta em `server.missing`.

Nenhum host novo de saída: o MCP só lê o banco e o JWKS do Access que o site já
usa.

### Na Cloudflare e no cluster

1. **Aplicação do Access** (self-hosted) no host `prumo-mcp.<seu domínio>`,
   cobrindo o host inteiro (o Access responde a descoberta do OAuth em
   `/.well-known/…` e o `401` de descoberta antes da origem). Política: só a
   pessoa dona (a mesma do site). Copie o AUD para `CF_ACCESS_MCP_AUD`.
2. **Managed OAuth** ligado nessa aplicação, com registro dinâmico de cliente:
   `allow_any_on_localhost` e `allow_any_on_loopback` (assistentes de linha de
   comando e editores) e, em `allowed_uris`, os retornos dos assistentes na
   nuvem que forem usados (Claude: `https://claude.ai/api/mcp/auth_callback` e
   `https://claude.com/api/mcp/auth_callback`; ChatGPT:
   `https://chatgpt.com/connector_platform_oauth_redirect`). Token de acesso
   curto (15 min) e sessão de 7 a 14 dias; ao renovar, o Access reavalia a
   política.
3. **Túnel e gateway**: o host do MCP entra pelo mesmo túnel do site. No
   gateway, só o caminho `/mcp` desse host vai para o serviço do app; o resto é
   `404` (o app também serviria o PWA ali, e não há motivo). A conferência do
   JWT no gateway, se houver, usa o AUD do MCP para esse host.
4. **WAF e regras de robô** não podem barrar os assistentes que chamam da nuvem
   (Claude e ChatGPT chamam dos servidores deles).

Depois de ligar, confira a descoberta:
`curl https://prumo-mcp.<seu domínio>/.well-known/oauth-protected-resource`.

## Quem é o cliente

O registro de quem respondeu guarda o cliente quando dá para saber:

- **Pelo token.** A documentação do Managed OAuth não cita, no JWT que chega à
  origem, uma claim com o cliente OAuth. O app lê `client_id` ou `azp` se
  vierem (chave `oauth:<id>`) e `common_name` de um token de serviço do Access
  (chave `service:<id>`). Sem nenhuma, a chave é `unknown`: os assistentes sem
  identificação ficam juntos, e bloquear `unknown` bloqueia todos eles.
- **Pelo próprio assistente.** O nome que ele informa ao conectar
  (`clientInfo` do `initialize`, o título antes do nome) fica guardado para a
  chave identificada; num pedido que traga o `clientInfo` no `_meta` (versão
  2026-07-28 do protocolo), vale o do pedido. Sem nome, a tela diz "assistente
  via MCP".

O nome é texto do assistente: entra cortado em 100 caracteres, numa linha.

## Ferramentas

Nomes em inglês, descrições em português. As de leitura têm
`readOnlyHint: true`. "Ativo permitido" é um ativo seguido (B3), da lista de
estudo (EUA) ou de alguma carteira da pessoa; outro é recusado. `market` é
`b3` ou `us`; sem ele, código no formato da B3 é da B3 e o resto, dos EUA.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `list_followed_assets` (leitura) | nada | `assets`: símbolo, mercado, nome, `in_portfolio`, questionário, andamento (`total`, `answered`, `mine`, `by_data`, `unanswered`, `yes`, `no`) e a última resposta (origem e hora). Sem quantidade nem valor. |
| `get_asset_profile` (leitura) | `symbol`, `market?` | Nome, classe, tipo, questionário; na B3, emissor, setor, subsetor, segmento, preço e data do fechamento, recuperação judicial e os indicadores do rastreador. Sem notícia. |
| `get_questionnaire` (leitura) | `symbol`, `market?` | Cada pergunta: `question_id`, ordem, texto, regra ligada, resposta do dado (`yes`/`no`/`null`, evidência, quando calculou), resposta da pessoa (`yes`/`no`, origem `app`/`mcp`, cliente, nota, hora) e a que vale; o andamento, `score_so_far`, `full_score_range`, `answers_go_to` (`study` ou `portfolio`) e o link da página. |
| `answer_questions` (escrita) | `symbol`, `market?`, `answers`: 1 a 50 de `{ question_id, answer: yes\|no\|clear, note? }` | `changed`, `batch_id` (o lote), `saved_to` e uma frase com como desfazer. |
| `undo_last_batch` (escrita) | nada | Desfaz o lote de respostas mais novo de assistente ainda não desfeito: `undone`, `skipped`, `undo_batch_id` e o lote desfeito. |

- **Uma chamada de `answer_questions` é um lote.** Pergunta repetida, resposta
  fora de `yes`/`no`/`clear`, nota com mais de 280 caracteres ou pergunta de
  outro questionário recusam a chamada inteira, sem gravar nada. A mesma
  resposta de antes não muda nada.
- **Estudo ou carteira.** Fora da carteira, a resposta é de estudo (da pessoa,
  por mercado e símbolo). Num ativo de carteira, grava nas respostas do ativo
  (muda a nota do aporte); com o mesmo símbolo em mais de uma carteira, em todas
  que têm a pergunta, no mesmo lote.
- **Desfazer** volta cada resposta ao que era antes, menos a que a pessoa mudou
  depois (fica como está e conta em `skipped`). Na tela, o mesmo lote se desfaz
  pela Página do ativo e por Ajustes.
- **Texto de fora** (nome da empresa, setor) vai curto (até 120 caracteres) e
  numa linha. O texto das perguntas é da própria pessoa.

## Travas

Em toda chamada de ferramenta, nesta ordem:

1. **Interruptor da pessoa** (Ajustes › Assistentes de IA). Nasce desligado;
   desligado, tudo é recusado na hora (`refused_disabled`). O `initialize` e o
   `tools/list` respondem sempre (o assistente vê o catálogo e a frase da
   recusa).
2. **Cliente bloqueado** (`refused_blocked`): só ele.
3. **Limite de escritas** (`refused_rate_limit`): `MCP_WRITES_PER_MINUTE`
   escritas aceitas no último minuto, contadas no banco (valem as duas
   réplicas). Leitura não conta.

A recusa volta como erro da ferramenta (`isError: true`), com a frase em
português para o assistente repassar. Toda chamada fica registrada (ferramenta,
ativo, resultado, quantas respostas), por 90 dias, e aparece na Atividade dos
Ajustes; as respostas e o histórico delas ficam para sempre.

## Como conectar

Com o Access e o Managed OAuth ligados, o assistente só precisa do endereço
`https://prumo-mcp.<seu domínio>/mcp`:

- **Claude** (web, Desktop, celular): Configurações › Conectores › adicionar
  conector personalizado, com o endereço. O login abre a tela do Access.
- **Claude Code**: `claude mcp add --transport http prumo https://prumo-mcp.<seu domínio>/mcp`.
- **ChatGPT**: um app/conector com o endereço; o login é o do Access.
- **Outros** (Codex, VS Code, Gemini CLI, OpenCode): servidor HTTP remoto com o
  endereço; o OAuth é descoberto sozinho.

Depois, em Ajustes › Assistentes de IA, a pessoa liga o acesso. Quem não fala
OAuth (um agente em CI, por exemplo) pode usar um token de serviço do Access
nos cabeçalhos `CF-Access-Client-Id` e `CF-Access-Client-Secret`, com uma
política `Service Auth` na aplicação do MCP; esse token não identifica a pessoa
sozinho, então só sirva-o a quem pode agir como ela.

## O que os testes provam

`backend/tests/mcp.rs`, com Postgres de verdade e um JWKS falso: sem
configuração, `404 mcp_disabled`; o token do site é recusado no `/mcp` e o do
MCP na `/api`; o cookie não vale no `/mcp`; outro `Host` é recusado; o catálogo
tem as cinco ferramentas com a leitura marcada; o interruptor desligado, o
cliente bloqueado e o limite de escritas recusam com o motivo registrado; o
lote do assistente aparece na página com origem, cliente e nota; o desfazer do
lote pula a resposta que a pessoa mudou depois; num ativo de carteira, a
resposta vai para a carteira. `backend/tests/study_answers.rs` cobre as rotas
da tela (respostas de estudo, histórico, Desfazer e Refazer, levar e devolver
as respostas ao entrar e sair da carteira).
