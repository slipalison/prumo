# Assistentes de IA pelo MCP

O Prumo tem um servidor [MCP](https://modelcontextprotocol.io) em `/mcp`: um
assistente de IA da própria pessoa (Claude, ChatGPT, um agente de linha de
comando) lê a carteira dela (posições, preço médio, valores, lançamentos,
aportes, caixa, proventos e IR), busca ativos, usa o Rastreador, lê o
questionário de cada ativo e, com a confirmação da pessoa, responde perguntas,
segue e deixa de seguir, adiciona um ativo à carteira, escolhe o teto e gere as
carteiras: cria e edita carteira, muda as metas por classe, lança, edita e
apaga lançamentos, registra o aporte feito e transfere entre carteiras. Toda
escrita fica no histórico do Prumo e se desfaz. O que a tela mostra e controla está em
[api.md](api.md#assistentes-de-ia-mcp) (Ajustes › Assistentes de IA) e em
[api.md](api.md#respostas-do-questionário-estudo-histórico-e-desfazer)
(respostas de estudo, histórico e Desfazer).

**Um interruptor só.** O acesso da pessoa (Ajustes › Assistentes de IA, nasce
desligado) liga tudo o que o MCP oferece; não há permissão por grupo.

**O que fica fora**: apagar carteira (só arquivar); registrar ou editar
provento; importar da B3; mudar o caixa à mão (ele é calculado: não há
lançamento de caixa); tirar ativo da carteira (só o desfazer de uma adição
feita por assistente); editar dado do IR; criar ou editar pergunta; apagar
histórico; notícia. Nenhum documento sai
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
`readOnlyHint: true`; as escritas, `readOnlyHint: false`, e
`destructiveHint: true` só nas que trocam uma escolha da pessoa ou apagam
(`unfollow_asset`, `set_ceiling`, `update_portfolio`, `set_class_targets`,
`update_transaction` e `delete_transaction`). `market` é `b3` ou `us` (no
livro, também `crypto`, `treasury`, `us_treasury` e `manual`); sem ele, código no formato da B3 é
da B3 e o resto, dos EUA. `portfolio` é o nome (sem diferença de maiúsculas) ou
o id de uma carteira ativa; nas leituras, sem ele, valem todas as carteiras
ativas juntas, como "Todas" no app. Dinheiro e quantidade saem como número
JSON, como no resto da API (a não ser o `after` da adição no histórico, abaixo).

### Leitura

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `list_followed_assets` | nada | `assets`: símbolo, mercado, nome, `in_portfolio`, questionário, andamento (`total`, `answered`, `mine`, `by_data`, `unanswered`, `yes`, `no`) e a última resposta (origem e hora). |
| `get_asset_profile` | `symbol`, `market?` | Qualquer ativo do universo público (ação ou FII do rastreador da B3, ou um código dos EUA): nome, classe, tipo, questionário, `followed`, `in_portfolio`; na B3, emissor, setor, subsetor, segmento, preço e data do fechamento, recuperação judicial, os indicadores do rastreador e `returns { ytd, "12m" }`: em cada período, a janela (`base_date`, `end_date`), as datas efetivas (`base_price_date`, `price_date`), `price_return`, `total_return`, `excess_return` (fração; contra o benchmark da classe), `dividends`, `split_factor`, `gaps` (o motivo de cada número que falta) e `benchmark { code, label, kind, total_return, value_as_of, gap }` (Ibovespa nas ações e units, IFIX nos FIIs). Fora do universo da B3: `refused_not_found`. |
| `get_questionnaire` | `symbol`, `market?` | Só ativo permitido (seguido, da lista de estudo ou da carteira). Cada pergunta: `question_id`, ordem, texto, regra ligada, resposta do dado (`yes`/`no`/`null`, evidência, quando calculou), resposta da pessoa (`yes`/`no`, origem `app`/`mcp`, cliente, nota, hora) e a que vale; o andamento, `score_so_far`, `full_score_range`, `answers_go_to` (`study` ou `portfolio`) e o link da página. |
| `get_portfolio` | `portfolio?` | `portfolios` (id, nome), `scope`, `classes` (valor, % atual, meta, diferença, quantos ativos), `positions` (símbolo, mercado, nome, classe, quantidade, preço médio, custo, preço, moeda da cotação, valor (tudo em reais), `weight_percent` na carteira, % da classe e meta, ganho não realizado, rentabilidade, nota e teto: método, valor de hoje ou motivo de não haver; em "Todas", a parte de cada carteira) e `totals` (valor, custo conhecido, ganho não realizado e realizado, proventos recebidos, lucro total). Em "Todas", a meta por classe é zero, como no app. |
| `list_contributions` | `portfolio?`, `from?`, `to?` (AAAA-MM-DD; sem datas, os últimos 12 meses do calendário; só `to`, os 12 meses até o mês dele; `to` até hoje), `limit?` (padrão 20, até 100) | Os aportes lidos do livro, com a definição da página Carteira › Aportes ([`docs/api.md`](api.md#aportes-do-livro-carteira--aportes)): aporte = as compras de um dia numa carteira, com taxas; venda, resgate e amortização são retiradas (só no líquido); saldo inicial, transferências, eventos, ajustes e ativos removidos ficam fora. `summary` (aportes, aportado, taxas, retirado, líquido, média e mediana por aporte, média mensal, meses com aporte, meses, sequência, maior e último aporte, período anterior quando o livro chega lá e aportado por classe), `contributions` (aportes e retiradas do mais novo: dia, carteira, `kind`, aportado, retirado, líquido, venda no dia, origens e os itens com símbolo, nome, tipo, quantidade, preço, moeda, valor e origem), `more`, `opening` (o saldo inicial à parte, com o valor pelo preço do dia) e `note` (a diferença para o "Aportes" do Desempenho e o aporte médio dos Objetivos). |
| `get_income` | `portfolio?`, `from?`, `to?` (AAAA-MM-DD), `symbol?` | Os proventos da janela por data de pagamento (padrão: os últimos 12 meses até hoje; até 500, com `truncated`): pagamento, data ex, símbolo, tipo, valor por cota, quantidade, bruto, IR retido, líquido, situação. Os totais: da janela (líquido e bruto, sem amortização), de 12 meses e dos 12 anteriores, média mensal, a receber, por pagador e a estimativa mensal — os mesmos da Renda do app. |
| `get_taxes` | `year?`, `portfolio?` | O IR do titular (o da carteira pedida; sem ela, o da pessoa): por mês, vendas, isenção, ganho ou prejuízo por tipo, ganho de capital, IR retido e DARFs (código, valor, vencimento, pago); prejuízo a compensar e DARF abaixo do mínimo em 31/12; `unpaid_darfs`; o resumo do exterior do ano (ou o motivo de não haver). |
| `search_assets` | `query` (1 a 40 caracteres) | A busca da Página do ativo, até 20: símbolo, nome, bolsa, mercado, classe sugerida, `listed_on_b3`, `treasury`, `followed`, `in_portfolio`. `openWorldHint: true` (consulta o provedor de cotações). |
| `get_cash` | `portfolio?` | O caixa do Aportar, como `GET /cash` ([api.md](api.md#caixa)): `balance`, `since`, `income` e `sales` (o que entrou), `used` (o que os aportes tiraram), os movimentos recentes (`recent`, do mais novo, cada um com o nome da carteira) e `how`. Calculado: não há lançamento de caixa; o que o muda é provento, venda, resgate e aporte com caixa usado. |
| `list_transactions` | `portfolio?`, `symbol?`, `kind?`, `from?`, `to?` (AAAA-MM-DD), `direction?` (`desc`, padrão, ou `asc`), `limit?` (padrão 50, até 200) | Os lançamentos do livro com o `id` de cada um (para editar ou apagar): carteira, símbolo, nome, classe, tipo, data, quantidade, preço, taxa, moeda, câmbio, origem, `contribution_id` e `transfer_id`. Ordem pela data (e a ordem de entrada) antes do corte; `total`, `shown` e `truncated`. Renda fixa sem código: `symbol` é o nome. |
| `screen_assets` | `universe` (`stocks`\|`funds`), `period?` (`ytd`\|`12m`, padrão `12m`), `benchmark?` ou `beat?` (1 a 6), `ranges?`, `include_missing?`, `sectors?`, `segments?`, `exclude_judicial_recovery?`, `adherence_min?`, `coverage_min?`, `sort?`, `direction?` (padrão `asc`), `page?`, `page_size?` (padrão 20, até 50), `saved_screen?` | O Rastreador, com a mesma validação da tela ([api.md](api.md#post-apiv1marketscreen)): `total`, página, linhas compactas (símbolo, nome, tipo, setor, segmento, preço, `indicators` com `price_return`, `total_return` e `excess_return`, `gaps` com o motivo de cada número que falta, `return_dates`, `is_benchmark`, recuperação judicial, `followed`, `in_portfolio`, aderência e cobertura aos critérios da pessoa), as facetas (com `returns_pending`), `period { code, base_date, base_session, end_date }` (`null` antes da primeira montagem da tabela) e `benchmarks [{ code, label, kind, total_return, base_date, end_date, value_as_of, gap }]`. Faixas na unidade da resposta: percentuais e retornos em fração (`0.06` = 6%; `excess_return` `0.04` = 4 p.p.). `benchmark`: `IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker de uma ação, unit, FII ou ETF da B3; sem ele nem `beat`, `IBOV` nas ações e `IFIX` nos FIIs; com `beat`, o excesso mede contra o maior. Exemplo: `{universe:"stocks", period:"ytd", sectors:["Financeiro"], benchmark:"ITUB4", ranges:{excess_return:{min:0}}}`. Benchmark escolhido sem número: `refused_invalid` com o motivo. `saved_screen` (nome ou id de um filtro guardado) é a base; os outros campos mudam o que vierem (`benchmark` ou `beat` no pedido troca os dois do filtro). |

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
| `create_portfolio` | `name`, `taxpayer?` (o nome ou o id de um titular do IR, ou `none`; padrão: o titular "Eu") | A regra de `POST /portfolios` (a mesma função): nome de 1 a 60 caracteres, único na pessoa (`refused_duplicate`), até 20 carteiras, arquivadas inclusive (`refused_invalid`). Devolve a carteira (`id`, `name`, `position`, `archived`, `taxpayer`) e `change_id`. Nasce vazia. |
| `update_portfolio` | `portfolio` (nome ou id, arquivada inclusive), `name?`, `position?`, `taxpayer?` (nome, id ou `none`), `archived?` | A regra de `PATCH /portfolios/{id}` (a mesma função): a primeira carteira não se arquiva; carteira nunca se apaga pelo MCP. Sem nenhum campo: `refused_invalid`. Devolve a carteira, `before` e `after` (só os campos trocados) e `changed`; igual ao de hoje, `changed: false`, sem registro. |
| `set_class_targets` | `portfolio?` (obrigatório com mais de uma carteira ativa), `targets: { classe: percentual }` | As metas por classe da carteira, como `PUT /goals` (a mesma validação e a mesma escrita, com a versão para o histórico das metas): 0 a 100, soma 100, classe fora da lista vale zero. Devolve `before` e `after` (percentual de cada classe) e `changed`. |
| `add_transaction` | `symbol`, `market?`, `asset_class?`, `portfolio?`, `kind` (`opening`, `buy`, `sell`, `split`, `reverse_split`, `bonus`, `amortization`, `redemption`, `adjustment`), `quantity`, `trade_date?` (padrão: hoje em Brasília), `unit_price?`, `fees?`, `currency?`, `fx_rate?` | A regra de `POST /transactions` (a mesma função, com a posição refeita na mesma transação): preço exigido ou proibido pelo tipo, taxa só onde cabe, data não futura, venda que passa da posição recusada. O ativo tem de estar na carteira (`refused_not_held`, que aponta `add_to_portfolio`); em mais de uma carteira sem `portfolio`, recusa com os nomes; transferência é `transfer_position`. Devolve o lançamento, a posição (`quantity`, `average_price`) e `change_id`. |
| `update_transaction` | `transaction_id`, e os campos que mudam: `kind?`, `trade_date?`, `quantity?`, `unit_price?`, `fees?`, `currency?`, `fx_rate?` (`null` em `unit_price` e `fx_rate` limpa) | A regra de `PATCH /transactions/{id}` (a mesma função): a posição se refaz do começo e a edição que a deixaria impossível é recusada. Na perna de uma transferência, só `trade_date` e `quantity`, nas duas pernas. Devolve `before`, o lançamento, a posição e `changed`; igual ao de hoje, `changed: false`, sem registro. |
| `delete_transaction` | `transaction_id` | A regra de `DELETE /transactions/{id}` (a mesma função): a perna de uma transferência leva a outra; apagar a compra que sustenta uma venda depois é recusado. Devolve o lançamento apagado, `both_transfer_legs` e `change_id`. |
| `register_contribution` | `portfolio?` (obrigatório com mais de uma carteira ativa), `items`: `{ symbol, market?, asset_class?, quantity, unit_price }` (cada ativo uma vez, já na carteira), `amount?` (padrão: a soma das compras), `cash_used?` (padrão 0) | O "Registrar comprados" do Aportar, a mesma função de `POST /contributions`: o aporte e uma compra no livro por item, datados hoje, e o caixa usado conferido contra o saldo. Devolve o aporte (`id`, `amount`, `cash_used`, itens) e `change_id`. |
| `transfer_position` | `symbol`, `market?`, `asset_class?`, `from_portfolio?`, `to_portfolio`, `quantity`, `trade_date?` (padrão: hoje) | A mesma função de `POST /transfers`: as duas pernas pelo custo médio da origem (não é venda nem aporte); o ativo entra no destino se ainda não estava. Devolve `transfer_id`, as duas pernas, `created_asset` e `change_id`. |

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
- **A regra e a escrita da tela.** As ferramentas de carteira, metas e livro
  chamam a mesma validação e a mesma função de escrita das rotas da tela
  (`http::portfolios`, `PUT /goals`, `http::ledger`, `POST /contributions`,
  `POST /transfers`), com uma linha de histórico a mais; nenhuma regra é
  repetida. A recusa da regra volta com o texto da API.
- **Ação e histórico numa transação só.** Seguir, deixar de seguir, adicionar,
  escolher teto e as escritas de carteira, metas e livro gravam a mudança e a
  linha do histórico juntas: se uma falha,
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
adicionar, teto; e, desde a migração 0081, criar e editar carteira, metas por
classe, lançar, editar e apagar lançamento, registrar aporte e transferir) em
`assistant_changes` (migração 0073), com o cliente, a hora, o antes e o
depois. Nas ações de carteira e de metas, `market` e `symbol` vêm nulos; no
aporte, também quando ele tem mais de um ativo. A regra é a mesma das respostas: o desfazer nunca passa por
cima do que a pessoa mudou depois.

- **Nunca por cima de uma mais nova.** Uma mudança mais antiga não se desfaz
  enquanto uma mais nova do assistente, ainda não desfeita, mexeu no mesmo
  alvo — o mesmo papel (seguir e deixar de seguir), o mesmo ativo (adicionar e
  teto; a adição e um teto depois nesse ativo), a mesma pergunta do mesmo
  lugar (respostas), a mesma carteira (a criação e qualquer ação depois nela;
  duas edições; duas trocas de metas), o mesmo lançamento (no livro) —, mesmo que o estado de hoje bata com o depois da antiga:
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
- **Criar carteira** → apaga a carteira, só se ela está vazia — nenhum ativo,
  lançamento, aporte, provento, objetivo, regra, meta acima de zero nem
  corretora da importação (senão, `has_records`) — e como foi criada: o mesmo
  nome e titular, não arquivada (senão, `changed_later`). As outras carteiras
  fecham a ordem.
- **Editar carteira** → cada campo que o assistente trocou volta ao de antes,
  só se todos ainda estão como ele deixou e se o de antes ainda cabe (o nome
  livre nas outras carteiras, o titular existindo); senão, `changed_later`.
- **Metas por classe** → voltam às de antes (exatas, em pontos-base), só se as
  de hoje são as que o assistente gravou; senão, `changed_later`.
- **Lançar, editar, apagar, registrar aporte, transferir** → o livro volta ao
  de antes da ação: o lançamento lançado sai; o editado volta aos campos de
  antes; o apagado volta igual (o mesmo id, a mesma ordem de entrada, o mesmo
  aporte se ele ainda existe); o aporte sai com as compras; a transferência
  sai com as duas pernas, e o ativo que ela criou no destino sai se ficou
  vazio. Só se os lançamentos ainda estão como a ação os deixou (um retrato
  de colunas nomeadas, guardado na ação) e nenhum outro tomou o lugar do
  apagado (senão, `changed_later`), e se o livro de cada ativo tocado ainda
  fecha sem eles — sem venda maior que a posição em nenhum dia (senão,
  `has_records`: um lançamento posterior depende deste). A posição se refaz
  na mesma transação.
- **Já desfeita** → nada (`already_undone`).

O desfazer é uma transação só: trava o que a ação mudou (a pessoa, nos
seguidos, na lista e na carteira criada ou editada; o ativo, na adição e no
teto; a carteira, nas metas; os ativos tocados, em ordem, no livro) e a
própria ação, confere a
regra com o estado travado, volta e marca desfeita. Pulada, nada muda e a ação
segue aberta; dois desfazer ao mesmo tempo desfazem uma vez (o outro diz
`already_undone`).

Pela tela, `POST /assistants/changes/{id}/undo` desfaz uma ação qualquer
([api.md](api.md#assistentes-de-ia-mcp)). Pelo assistente, `undo_last_batch`
olha as mudanças abertas da mais nova para a mais antiga (até 100 lotes e 100
ações) e desfaz a primeira que se desfaz. As mais novas que não se desfazem
mais — a ação que a regra pula, o lote em que a pessoa mudou todas as
respostas — ficam como estão e voltam em `passed_over`, cada uma com `kind`
(`change` ou `answers`), `id` e `action` (ação) ou `batch_id` (lote),
`market`, `symbol` e `reason`, e a frase do resultado as cita, para o
assistente contar à pessoa.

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
   `follow_asset`, `unfollow_asset`, `add_to_portfolio`, `set_ceiling`,
   `create_portfolio`, `update_portfolio`, `set_class_targets`,
   `add_transaction`, `update_transaction`, `delete_transaction`,
   `register_contribution` e `transfer_position`. Leitura não conta.

A recusa volta como erro da ferramenta (`isError: true`), com a frase em
português para o assistente repassar. Os motivos no registro: os das travas,
`refused_not_followed` (questionário de ativo não permitido),
`refused_not_found` (fora do universo, carteira, lançamento ou filtro guardado
que não existe), `refused_not_held` (teto ou lançamento de ativo fora da
carteira), `refused_ambiguous` (falta dizer a carteira, ou a classe do mesmo
código duas vezes na carteira), `refused_duplicate` (já na carteira; carteira
com esse nome), `refused_limit` (seguidos ou lista de estudo cheios),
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
recusado; o catálogo tem as vinte e cinco ferramentas na ordem, com a leitura
marcada e destrutivas só as que trocam uma escolha ou apagam; o interruptor desligado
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
cada mercado.

`backend/tests/mcp_manage.rs` cobre a gestão: criar carteira (com titular,
sem titular, nome repetido, vazio, titular que não existe), editar (renomear e
arquivar numa chamada, o mesmo de novo sem registro, a primeira carteira que
não se arquiva, a que não existe, a chamada sem campo); a criação com uma
edição mais nova não se desfaz, desfeitas na ordem pelo `undo_last_batch` ela
sai, e com ativo dentro (`has_records`) ou renomeada pela pessoa
(`changed_later`) fica. Metas: soma diferente de 100, fora de 0 a 100 e classe
desconhecida recusam; a mesma não registra; trocadas pela tela, o desfazer
pula; com duas carteiras, pedem a carteira; o caixa lê o saldo e o "como".
Livro: venda acima da posição, data futura, compra sem preço, transferência
pelo `add_transaction` e ativo fora da carteira recusam; a lista traz os ids;
`limit` acima de 200 recusa; a edição registra o antes e o depois e, com uma
venda posterior que depende dela, não se desfaz (`has_records`); o apagado
volta com o mesmo id e na mesma ordem, e de novo diz `already_undone`; o
lançamento editado pela pessoa pula com `changed_later`. Aporte e
transferência: sem carteira com duas ativas, ativo fora da carteira, caixa
acima do saldo e sem item recusam; a transferência acima da posição e para
carteira que não existe recusam; o aporte do qual a transferência depende não
se desfaz; desfeita a transferência (o ativo criado no destino sai), o aporte
sai com as compras. O limite de escritas conta as novas, e as leituras não.
Os testes de unidade cobrem as regras puras do desfazer do livro (o retrato
como a ação deixou, o livro que fecha sem o que o assistente gravou), da
carteira criada e editada e das metas em pontos-base.

`backend/tests/study_answers.rs` cobre as rotas
da tela (respostas de estudo, histórico, Desfazer e Refazer, levar e devolver
as respostas ao entrar e sair da carteira).
