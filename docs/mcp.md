# Assistentes de IA pelo MCP

O Prumo tem um servidor [MCP](https://modelcontextprotocol.io) em `/mcp`: um
assistente de IA da própria pessoa (Claude, ChatGPT, um agente de linha de
comando) lê a carteira dela (posições, preço médio, valores, aportes,
proventos e IR), busca ativos, usa o Rastreador, lê o questionário de cada
ativo e, com a confirmação da pessoa, responde perguntas, segue e deixa de
seguir, adiciona um ativo à carteira e escolhe o teto. Toda escrita fica no
histórico do Prumo e se desfaz. O que a tela mostra e controla está em
[api.md](api.md#assistentes-de-ia-mcp) (Ajustes › Assistentes de IA) e em
[api.md](api.md#respostas-do-questionário-estudo-histórico-e-desfazer)
(respostas de estudo, histórico e Desfazer).

**Um interruptor só.** O acesso da pessoa (Ajustes › Assistentes de IA, nasce
desligado) liga tudo o que o MCP oferece; não há permissão por grupo.

**O que fica fora**: registrar compra, venda, aporte ou provento; tirar ativo
da carteira (só o desfazer de uma adição feita por assistente); editar dado do
IR; criar ou editar pergunta; apagar histórico; notícia. Nenhum documento sai
pelo MCP: nem CPF, nem CNPJ, nem conta de corretora, nem e-mail; o titular do
IR aparece só pelo nome que a pessoa deu.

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
`readOnlyHint: true`; as escritas, `readOnlyHint: false`, e só
`unfollow_asset` e `set_ceiling` têm `destructiveHint: true` (desfazem uma
escolha da pessoa). `market` é `b3` ou `us`; sem ele, código no formato da B3 é
da B3 e o resto, dos EUA. `portfolio` é o nome (sem diferença de maiúsculas) ou
o id de uma carteira ativa; nas leituras, sem ele, valem todas as carteiras
ativas juntas, como "Todas" no app. Dinheiro e quantidade saem como número
JSON, como no resto da API (a não ser o `after` da adição no histórico, abaixo).

### Leitura

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `list_followed_assets` | nada | `assets`: símbolo, mercado, nome, `in_portfolio`, questionário, andamento (`total`, `answered`, `mine`, `by_data`, `unanswered`, `yes`, `no`), a nota (`score_so_far`, sins menos nãos; com todas respondidas, a nota completa) e `full_score_range` (`min`, `max`), os mesmos do `get_questionnaire`, e a última resposta (origem e hora). |
| `get_asset_profile` | `symbol`, `market?` | Qualquer ativo do universo público (ação ou FII do rastreador da B3, ou um código dos EUA): nome, classe, tipo, questionário, `followed`, `in_portfolio`; na B3, emissor, setor, subsetor, segmento, preço e data do fechamento, recuperação judicial, os indicadores do rastreador e `returns { ytd, "12m" }`: em cada período, a janela (`base_date`, `end_date`), as datas efetivas (`base_price_date`, `price_date`), `price_return`, `total_return`, `excess_return` (fração; contra o benchmark da classe), `dividends`, `dividends_used`, `split_factor`, `gaps` (o motivo de cada número que falta) e `benchmark { code, label, kind, total_return, value_as_of, gap }` (Ibovespa nas ações e units, IFIX nos FIIs). `dividends_used { total, items }`: os proventos que a conta do retorno total usou, a mesma lista que deu a soma (`total` = `dividends`, por cota do fim), em ordem de data ex; cada item com `source` (`b3` ou `yahoo`), `label` (o tipo como a B3 escreve), `record_date` (data com), `ex_date`, `rate` (o valor publicado, por cota da época), `amount` (por cota do fim, o que soma) e `pay_date`; o Yahoo não dá tipo, data com nem pagamento (`null`). Uma linha por parcela (a B3 publica o provento parcelado em uma linha por pagamento); a linha idêntica conta uma vez; a janela é a da data ex, nunca a do pagamento ([mercado.md](mercado.md#as-contas)). `null` sem a soma ou com o retorno gravado antes da lista. Fora do universo da B3: `refused_not_found`. |
| `get_questionnaire` | `symbol`, `market?` | Só ativo permitido (seguido, da lista de estudo ou da carteira). Cada pergunta: `question_id`, ordem, texto, regra ligada, resposta do dado (`yes`/`no`/`null`, evidência, quando calculou), resposta da pessoa (`yes`/`no`, origem `app`/`mcp`, cliente, nota, hora) e a que vale; o andamento, `score_so_far`, `full_score_range`, `answers_go_to` (`study` ou `portfolio`) e o link da página. |
| `get_portfolio` | `portfolio?` | `portfolios` (id, nome), `scope`, `classes` (valor, % atual, meta, diferença, quantos ativos), `positions` (símbolo, mercado, nome, classe, quantidade, preço médio, custo, preço, moeda da cotação, valor (tudo em reais), `weight_percent` na carteira, % da classe e meta, ganho não realizado, rentabilidade, nota e teto: método, valor de hoje ou motivo de não haver; em "Todas", a parte de cada carteira) e `totals` (valor, custo conhecido, ganho não realizado e realizado, proventos recebidos, lucro total). Em "Todas", a meta por classe é zero, como no app. |
| `list_contributions` | `portfolio?`, `limit?` (padrão 30, até 200) | Os aportes, do mais novo: data, carteira, valor, investido, caixa usado e os itens (símbolo, nome, quantidade, preço, valor); `more` diz se há mais. |
| `get_income` | `portfolio?`, `from?`, `to?` (AAAA-MM-DD), `symbol?` | Os proventos da janela por data de pagamento (padrão: os últimos 12 meses até hoje; até 500, com `truncated`): pagamento, data ex, símbolo, tipo, valor por cota, quantidade, bruto, IR retido, líquido, situação. Os totais: da janela (líquido e bruto, sem amortização), de 12 meses e dos 12 anteriores, média mensal, a receber, por pagador e a estimativa mensal — os mesmos da Renda do app. |
| `get_taxes` | `year?`, `portfolio?` | O IR do titular (o da carteira pedida; sem ela, o da pessoa): por mês, vendas, isenção, ganho ou prejuízo por tipo, ganho de capital, IR retido e DARFs (código, valor, vencimento, pago); prejuízo a compensar e DARF abaixo do mínimo em 31/12; `unpaid_darfs`; o resumo do exterior do ano (ou o motivo de não haver). |
| `search_assets` | `query` (1 a 40 caracteres) | A busca da Página do ativo, até 20: símbolo, nome, bolsa, mercado, classe sugerida, `listed_on_b3`, `treasury`, `followed`, `in_portfolio`. `openWorldHint: true` (consulta o provedor de cotações). |
| `screen_assets` | `universe` (`stocks`\|`funds`), `period?` (`ytd`\|`12m`, padrão `12m`), `benchmark?` ou `beat?` (1 a 6), `ranges?`, `include_missing?`, `sectors?`, `segments?`, `exclude_judicial_recovery?`, `adherence_min?`, `coverage_min?`, `sort?`, `direction?` (padrão `asc`), `page?`, `page_size?` (padrão 20, até 50), `saved_screen?` | O Rastreador, com a mesma validação da tela ([api.md](api.md#post-apiv1marketscreen)): `total`, página, linhas compactas (símbolo, nome, tipo, setor, segmento, preço, `indicators` com `price_return`, `total_return` e `excess_return`, `gaps` com o motivo de cada número que falta, `return_dates`, `is_benchmark`, `stale_price` (`true` quando o fechamento, `price_date`, ficou mais de 5 pregões atrás do pregão da tabela, `as_of`, pelo calendário da B3), recuperação judicial, `followed`, `in_portfolio`, aderência e cobertura aos critérios da pessoa), as facetas (com `returns_pending`), `period { code, base_date, base_session, end_date }` (`null` antes da primeira montagem da tabela) e `benchmarks [{ code, label, kind, total_return, base_date, end_date, value_as_of, gap }]`. Faixas na unidade da resposta: percentuais e retornos em fração (`0.06` = 6%; `excess_return` `0.04` = 4 p.p.). `benchmark`: `IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker de uma ação, unit, FII ou ETF da B3; sem ele nem `beat`, `IBOV` nas ações e `IFIX` nos FIIs; com `beat`, o excesso mede contra o maior. Exemplo: `{universe:"stocks", period:"ytd", sectors:["Financeiro"], benchmark:"ITUB4", ranges:{excess_return:{min:0}}}`. Com faixa no `excess_return` (`min` ou `max`), o papel escolhido como benchmark sai do resultado e do `total`; sem ela, vem na lista com `is_benchmark`. Benchmark escolhido sem número: `refused_invalid` com o motivo. `saved_screen` (nome ou id de um filtro guardado) é a base; os outros campos mudam o que vierem (`benchmark` ou `beat` no pedido troca os dois do filtro). |

### Escrita

Antes de qualquer escrita, o assistente diz à pessoa o que vai mudar e espera
a confirmação dela (está nas instruções que ele lê ao conectar).

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `answer_questions` | `symbol`, `market?`, `answers`: 1 a 50 de `{ question_id, answer: yes\|no\|clear, note? }` | `changed`, `batch_id` (o lote), `saved_to` e uma frase com como desfazer. |
| `undo_last_batch` | nada | Desfaz a mudança de assistente mais nova que ainda se desfaz, de qualquer tipo; as mais novas que não se desfazem mais ficam como estão e vêm em `passed_over` (abaixo). Lote de respostas: `kind: "answers"`, `undone`, `skipped`, `undo_batch_id` e o lote. Ação: `kind: "change"`, `undone` (1), `skipped`, `reason` e `change` (como a tela lê, abaixo). Nada que se desfaça: `kind: null`, `undone: 0` e a lista. |
| `follow_asset` | `symbol`, `market?`, `asset_class?` (EUA: `intl_stocks`, padrão, ou `us_reits`) | B3: entra nos seguidos (até 200; só ação ou FII do universo). EUA: entra na lista de estudo (até 100). Já seguido: `changed: false`, sem registro (nem troca de classe). `change_id` quando mudou. |
| `unfollow_asset` | `symbol`, `market?` | Sai dos seguidos ou da lista de estudo. Não seguido: `changed: false`. O que é da carteira fica. |
| `add_to_portfolio` | `symbol`, `market?`, `asset_class?`, `portfolio?`, `quantity?`, `average_price?`, `ceiling?`, `bring_study_answers?` (padrão: sim) | A validação de `POST /assets` (a mesma função), com as buscas de proventos, logo e fundamentos. Sem compra: só o saldo inicial. Classe: a pedida; sem ela, a do rastreador (B3) ou da lista de estudo (EUA, padrão `intl_stocks`). `portfolio` é obrigatório com mais de uma carteira ativa (recusa com os nomes); já na carteira: `refused_duplicate`. Renda fixa por valor e Tesouro: `refused_out_of_scope` ("adicione pelo app"). Devolve classe, carteira, quantidade, preço médio, teto de hoje e `answers_copied`. |
| `set_ceiling` | `symbol`, `market?`, `portfolio?`, `ceiling: { method: none\|manual\|bazin\|graham\|combined\|nav\|fund_yield, value? }` | Num ativo da carteira, com a validação do teto da tela (o valor próprio com as 8 casas que o banco guarda, como na tela). Em mais de uma carteira sem `portfolio`: recusa com os nomes. O mesmo teto: `changed: false`. Devolve `before` (lido com o ativo travado), `after` (o gravado) e o teto de hoje (`today`). |

- **Uma chamada de `answer_questions` é um lote.** Pergunta repetida, resposta
  fora de `yes`/`no`/`clear`, nota com mais de 280 caracteres ou pergunta de
  outro questionário recusam a chamada inteira, sem gravar nada. A mesma
  resposta de antes não muda nada.
- **Estudo ou carteira.** Fora da carteira, a resposta é de estudo (da pessoa,
  por mercado e símbolo). Num ativo de carteira, grava nas respostas do ativo
  (muda a nota do aporte); com o mesmo símbolo em mais de uma carteira, em todas
  que têm a pergunta, no mesmo lote.
- **A recusa de uma regra da tela** (quantidade quebrada, teto que não cabe na
  classe) volta como `refused_invalid` com o detalhe da API, que vem sem
  acento.
- **A carteira pelo nome:** o id ou o nome exato; sem nome exato, o nome sem
  diferença de maiúsculas, se só uma carteira se chama assim. Os nomes só são
  únicos com as maiúsculas ("Renda" e "renda" podem coexistir): sem o exato,
  as duas viram `refused_ambiguous` com os nomes, nunca uma escolha calada.
- **Ação e histórico numa transação só.** Seguir, deixar de seguir, adicionar e
  escolher teto gravam a mudança e a linha do histórico juntas: se uma falha,
  nada muda (e a nova tentativa não esbarra num `refused_duplicate`). A
  cotação na hora, as buscas de proventos, logo e fundamentos e as respostas de
  estudo levadas ao ativo vêm depois de gravado. O limite de seguidos da B3,
  como o da lista de estudo, é conferido com a pessoa travada: pedidos em
  paralelo não passam dele (vale também para a tela).
- **Texto de fora** (nome e descrição de empresa, setor, resultado de busca)
  vai curto (até 120 caracteres) e numa linha, e as instruções dizem ao
  assistente que é dado, nunca pedido da pessoa. O texto das perguntas é da
  própria pessoa.

## Desfazer

Toda escrita aceita que mudou alguma coisa fica no histórico: as respostas em
`answer_events` (um lote por chamada) e as ações (seguir, deixar de seguir,
adicionar, teto) em `assistant_changes` (migração 0073), com o cliente, a hora,
o antes e o depois. A regra é a mesma das respostas: o desfazer nunca passa por
cima do que a pessoa mudou depois.

- **Nunca por cima de uma mais nova.** Uma mudança mais antiga não se desfaz
  enquanto uma mais nova do assistente, ainda não desfeita, mexeu no mesmo
  alvo — o mesmo papel (seguir e deixar de seguir), o mesmo ativo (adicionar e
  teto; a adição e um teto depois nesse ativo), a mesma pergunta do mesmo
  lugar (respostas) —, mesmo que o estado de hoje bata com o depois da antiga:
  a pessoa pode ter voltado a esse valor depois da mais nova. A ação pula com
  `changed_later`; nas respostas, a pergunta fica como está e conta em
  `skipped`. Desfeita a mais nova, a antiga volta a se desfazer. Vale para a
  tela e para o assistente.
- **Respostas:** cada uma volta ao que era antes, menos a que a pessoa mudou
  depois e a que um lote mais novo do assistente respondeu de novo (ficam como
  estão e contam em `skipped`). Na tela, o lote se desfaz pela Página do ativo
  e por Ajustes.
- **Seguir** → deixa de seguir, se ainda segue desde o seguir do assistente.
  Se a pessoa deixou de seguir e seguiu de novo depois (o seguido ou a lista
  de estudo têm data posterior à da ação), o seguir agora é dela:
  `changed_later`.
- **Deixar de seguir** → volta a seguir (nos EUA, com a mesma classe), se não
  voltou a seguir, se o papel ainda está no universo (B3) e se há lugar (senão,
  `limit`). Limite conhecido: a pessoa voltar a seguir e deixar de seguir de
  novo pela tela não deixa rastro (a tela não tem histórico de seguidos), e o
  desfazer então volta a seguir.
- **Adicionar** → tira o ativo da carteira junto com o saldo inicial que a
  adição gravou (sem ele, o IR leria uma posição fantasma; as respostas voltam
  ao estudo), só se o ativo ainda existe, não tem lançamento além do saldo
  inicial, nem aporte, nem provento (senão, `has_records`) e está exatamente
  como a adição o deixou — nome, teto, preço manual, quantidade e preço do
  saldo inicial (senão, `changed_later`). A conferência compara um retrato do
  ativo e do livro dele, guardado na adição, sem passar pela tela: só colunas
  nomeadas (a identidade e o que a pessoa edita; de cada lançamento, tipo,
  data, quantidade, preço, taxa, moeda e câmbio), para uma coluna nova numa
  migração futura não fazer toda adição antiga parecer mudada.
- **Teto** → volta ao de antes, só se o teto de hoje ainda é o que o assistente
  escolheu (o valor exato, guardado em texto); senão, `changed_later`.
- **Já desfeita** → nada (`already_undone`).
- **Ação de uma versão mais nova do Prumo** (depois de uma volta de versão, o
  histórico pode ter ações que esta versão não conhece, com mercado e símbolo
  nulos ou de outro mercado) → nada (`newer_version`): só a versão que a gravou
  sabe desfazê-la. Aberta, ela segura a adição e o teto mais antigos no mesmo
  ativo (`changed_later`).

O desfazer é uma transação só: trava o que a ação mudou (a pessoa, nos
seguidos e na lista; o ativo, na adição e no teto) e a própria ação, confere a
regra com o estado travado, volta e marca desfeita. Pulada, nada muda e a ação
segue aberta; dois desfazer ao mesmo tempo desfazem uma vez (o outro diz
`already_undone`).

Pela tela, `POST /assistants/changes/{id}/undo` desfaz uma ação qualquer
([api.md](api.md#assistentes-de-ia-mcp)). Pelo assistente, `undo_last_batch`
olha as mudanças abertas da mais nova para a mais antiga (até 100 lotes e 100
ações) e desfaz a primeira que se desfaz. As mais novas que não se desfazem
mais — a ação que a regra pula, o lote em que a pessoa mudou todas as
respostas, a ação de uma versão mais nova — ficam como estão e voltam em
`passed_over`, cada uma com `kind` (`change` ou `answers`), `id` e `action`
(ação, o código como está no banco) ou `batch_id` (lote), `market`, `symbol`
(`null` quando a ação não tem) e `reason`, e a frase do resultado as cita,
para o assistente contar à pessoa. Uma delas nunca para o lote: o desfazer
segue para a próxima.

## Travas

Em toda chamada de ferramenta, nesta ordem:

1. **Interruptor da pessoa** (Ajustes › Assistentes de IA). Nasce desligado;
   desligado, tudo é recusado na hora (`refused_disabled`). O `initialize` e o
   `tools/list` respondem sempre (o assistente vê o catálogo e a frase da
   recusa).
2. **Cliente bloqueado** (`refused_blocked`): só ele.
3. **Limite de escritas** (`refused_rate_limit`): `MCP_WRITES_PER_MINUTE`
   escritas aceitas no último minuto, contadas no banco (valem as duas
   réplicas). Escritas são `answer_questions`, `undo_last_batch`,
   `follow_asset`, `unfollow_asset`, `add_to_portfolio` e `set_ceiling`.
   Leitura não conta.

A recusa volta como erro da ferramenta (`isError: true`), com a frase em
português para o assistente repassar. Os motivos no registro: os das travas,
`refused_not_followed` (questionário de ativo não permitido),
`refused_not_found` (fora do universo, carteira ou filtro guardado que não
existe), `refused_not_held` (teto de ativo fora da carteira),
`refused_ambiguous` (falta dizer a carteira), `refused_duplicate` (já na
carteira), `refused_limit` (seguidos ou lista de estudo cheios),
`refused_out_of_scope` (renda fixa por valor e Tesouro), `refused_invalid`
(argumento ou regra da tela) e `failed`. Toda chamada fica registrada
(ferramenta, ativo, resultado, quantas mudanças), por 90 dias, e aparece na
Atividade dos Ajustes; as respostas, as ações e o histórico delas ficam para
sempre.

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

`backend/tests/mcp.rs`, com Postgres de verdade, um JWKS falso e uma carteira
fictícia: sem configuração, `404 mcp_disabled`; o token do site é recusado no
`/mcp` e o do MCP na `/api`; o cookie não vale no `/mcp`; outro `Host` é
recusado; o catálogo tem as quinze ferramentas na ordem, com a leitura marcada e
só deixar de seguir e escolher teto como destrutivas; o interruptor desligado
recusa também as ferramentas novas; o cliente bloqueado e o limite de escritas
recusam com o motivo registrado, e seguir e deixar de seguir contam no limite;
o lote do assistente aparece na página com origem, cliente e nota; o desfazer
do lote pula a resposta que a pessoa mudou depois; num ativo de carteira, a
resposta vai para a carteira. Leituras: a posição com quantidade, preço,
valor, peso e teto; o aporte com os itens; o provento com o filtro por símbolo
e os totais; o IR com o titular e sem CPF, CNPJ, documento nem e-mail; a busca
e o Rastreador com as marcas de seguido e na carteira, e com um filtro
guardado; o perfil de um papel que a pessoa não segue, enquanto o questionário
dele continua recusado. Ações: seguir de novo não registra; o histórico da tela
(`view=changes`, contagem e a lista por ativo) mostra cada ação;
`undo_last_batch` desfaz o seguir; deixar de seguir nos EUA desfeito pela tela
volta com a mesma classe, e de novo diz `already_undone`; adicionar com saldo
inicial e teto, recusar a repetição e o Tesouro; o teto que a pessoa mudou
depois pula com `changed_later`; o teto ainda igual volta ao de antes; a
adição com compra depois pula com `has_records`, e a sem lançamento sai da
carteira; com duas carteiras, adicionar e escolher teto pedem a carteira pelo
nome. Transação: com o registro do histórico falhando de propósito, seguir,
deixar de seguir, adicionar e escolher teto não mudam nada, e a mesma adição
entra depois; dois desfazer da mesma ação ao mesmo tempo desfazem uma vez; o
desfazer pulado não marca a ação; o desfazer abandonado no meio (o pedido cai
enquanto espera a trava) não deixa a ação marcada nem o seguir desfeito; pedidos de seguir em paralelo com 199
seguidos deixam 200; os índices das chaves do ativo e da carteira existem.
Respeito ao que a pessoa fez depois: seguir de novo pela tela (B3 e EUA) bloqueia
o desfazer do seguir; deixar de seguir com uma ação mais nova no mesmo papel
só desfaz a mais nova; o nome trocado e o saldo inicial corrigido bloqueiam o
desfazer da adição, e com o nome de volta (e colunas novas somadas ao ativo e
ao livro, como faria uma migração futura) ela sai junto com o saldo inicial
(nada no livro nem no IR do ano); o teto de valor próprio com mais casas que o
banco grava 8, não registra o mesmo valor de novo e se desfaz;
`undo_last_batch` passa por um teto trocado pela pessoa e por um lote
de respostas trocado inteiro, lista os dois com o motivo e desfaz a ação mais
antiga que ainda se desfaz; sem nada que se desfaça, diz isso com a lista;
"Caixa" e "caixa" como carteiras: o nome exato vale, o resto recusa com os
nomes. Nunca por cima de uma mais nova: dois tetos do assistente com a pessoa
de volta ao primeiro, dois lotes na mesma pergunta com a pessoa de volta à
primeira resposta e a adição com um teto do assistente depois (e a pessoa
tirando o teto) não se desfazem pela tela nem pelo `undo_last_batch`, que
lista os seis na ordem; com a pessoa de volta ao teto da mais nova, ela se
desfaz, e em seguida a mais antiga. Os testes de unidade cobrem as regras puras do desfazer
(`domain::assistant_changes`: o seguir pela data, a ação mais nova aberta no
mesmo alvo, a adição pelo retrato, o teto exato; `domain::answers`: a pergunta
com resposta mais nova do assistente), a leitura da carteira pedida
(nome exato antes, sem palpite entre maiúsculas), o arredondamento do teto de
valor próprio, a lista do que ficou como está, o mercado pelo símbolo, a
janela dos proventos, os critérios com filtro guardado e a classe pedida para
cada mercado. `backend/tests/study_answers.rs` cobre as rotas
da tela (respostas de estudo, histórico, Desfazer e Refazer, levar e devolver
as respostas ao entrar e sair da carteira).
