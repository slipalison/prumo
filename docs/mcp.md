# Assistentes de IA pelo MCP

O Prumo tem um servidor [MCP](https://modelcontextprotocol.io) em `/mcp`: um
assistente de IA da própria pessoa (Claude, ChatGPT, um agente de linha de
comando) lê a carteira dela (posições, preço médio, valores, lançamentos,
aportes, caixa, proventos e IR), busca ativos, usa o Rastreador, lê o
questionário de cada ativo, calcula o aporte como o Aportar (sem gravar nada) e,
com a confirmação da pessoa, responde perguntas,
segue e deixa de seguir, adiciona um ativo à carteira, escolhe o teto e gere as
carteiras: cria e edita carteira, muda as metas por classe, lança, edita e
apaga lançamentos, registra o aporte feito, transfere entre carteiras e
importa o extrato da B3 (as planilhas da Área do Investidor). Também mexe nos objetivos e
na estratégia de cada um, nos proventos lançados à mão, nos dados do IR e nos
titulares (só o nome), nos ajustes (limite por ativo, regras da análise,
proventos automáticos, alertas, cesta, limites e notas do Selo Prumo), nos
filtros guardados do Rastreador e
nas perguntas do questionário, e adiciona renda fixa por valor e Tesouro. Toda
escrita fica no histórico do Prumo e se desfaz. O que a tela mostra e controla está em
[api.md](api.md#assistentes-de-ia-mcp) (Ajustes › Assistentes de IA) e em
[api.md](api.md#respostas-do-questionário-estudo-histórico-e-desfazer)
(respostas de estudo, histórico e Desfazer).

**Um interruptor só.** O acesso da pessoa (Ajustes › Assistentes de IA, nasce
desligado) liga tudo o que o MCP oferece; não há permissão por grupo.

**O que fica fora**: apagar carteira (só arquivar); apagar provento
automático (o apagado vai para a lista dos dispensados da rodada) ou importado
(sai pelo desfazer da importação); apagar titular do IR; mudar o caixa à mão
(ele é calculado: não há lançamento de caixa); tirar ativo da carteira (só o
desfazer de uma adição feita por assistente); vincular ou desvincular o
Telegram e mandar o teste dos alertas (o código de vínculo entregaria o chat a
um terceiro, e desvincular não se desfaz); mudar o próprio acesso (Ajustes ›
Assistentes de IA); restaurar o padrão do questionário; apagar histórico;
notícia. Nenhum documento entra nem sai
pelo MCP: nem CPF, nem conta ou CNPJ de corretora ou custodiante, nem e-mail;
o titular do IR aparece só pelo nome que a pessoa deu. A exceção é o CNPJ
público da empresa ou do fundo (de quem paga o rendimento e do emissor do bem),
que sai só na [declaração anual](#declaração-anual) porque a ficha do IR pede
(decisão da pessoa, 15/12/2026).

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
`update_transaction`, `delete_transaction`, `commit_b3_import`, que troca
saldos iniciais e proventos provisionados, as treze do PR 2, que trocam ou
apagam alguma coisa, e `set_seal`). Dessas catorze, `idempotentHint: true` nas
`set_*` e em `adopt_auto_answers` (gravar o mesmo valor de novo não muda nada);
`false` nas `manage_*` e em `update_taxes`. `market` é `b3` ou `us` (no
livro, também `crypto`, `treasury`, `us_treasury` e `manual`); sem ele, código no formato da B3 é
da B3 e o resto, dos EUA. `portfolio` é o nome (sem diferença de maiúsculas) ou
o id de uma carteira ativa; nas leituras, sem ele, valem todas as carteiras
ativas juntas, como "Todas" no app. Dinheiro e quantidade saem como número
JSON, como no resto da API (a não ser o `after` da adição no histórico, abaixo).

### Leitura

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `list_followed_assets` | nada | `assets`: símbolo, mercado, nome, `in_portfolio`, questionário, andamento (`total`, `answered`, `mine`, `by_data`, `unanswered`, `yes`, `no`), a nota (`score_so_far`, sins menos nãos; com todas respondidas, a nota completa) e `full_score_range` (`min`, `max`), os mesmos do `get_questionnaire`, e a última resposta (origem e hora). |
| `get_asset_profile` | `symbol`, `market?` | Qualquer ativo do universo público (ação ou FII do rastreador da B3, ou um código dos EUA): nome, classe, tipo, questionário, `followed`, `in_portfolio`; na B3, emissor, setor, subsetor, segmento, preço e data do fechamento, recuperação judicial, os indicadores do rastreador e `returns { ytd, "12m" }`: em cada período, a janela (`base_date`, `end_date`), as datas efetivas (`base_price_date`, `price_date`), `price_return`, `total_return`, `excess_return` (fração; contra o benchmark da classe), `dividends`, `dividends_used`, `split_factor`, `gaps` (o motivo de cada número que falta) e `benchmark { code, label, kind, total_return, value_as_of, gap }` (Ibovespa nas ações e units, IFIX nos FIIs). `dividends_used { total, items }`: os proventos que a conta do retorno total usou, a mesma lista que deu a soma (`total` = `dividends`, por cota do fim), em ordem de data ex; cada item com `source` (`b3` ou `yahoo`), `label` (o tipo como a B3 escreve), `record_date` (data com), `ex_date`, `rate` (o valor publicado, por cota da época), `amount` (por cota do fim, o que soma) e `pay_date`; o Yahoo não dá tipo, data com nem pagamento (`null`). Uma linha por parcela (a B3 publica o provento parcelado em uma linha por pagamento); a linha idêntica conta uma vez; a janela é a da data ex, nunca a do pagamento ([mercado.md](mercado.md#as-contas)). `null` sem a soma ou com o retorno gravado antes da lista. `price_references`: as referências de preço da Página do ativo, os mesmos números de `GET /market/assets/{symbol}/references` (ou `/market/us/{symbol}/references`) sem nada da carteira (sem `ceiling`, `asset_id`, `in_portfolio`): `kind`, `family`, `currency`, `price`, `price_as_of`, `bazin_yield`; nas ações, `stock { bazin, graham, combined }`; nos FIIs, `fund { fund_type, composition, nav, fund_yield, combined }`; nos EUA, `bazin`, `graham`, `combined`, `usd_brl`, `sec_reason`; cada valor com as entradas e o motivo de faltar, na moeda do papel. Referência não é preço justo nem recomendação. `company_profile`: o cadastro de `GET /market/assets/{symbol}/profile` (ou `/market/us/{symbol}/profile`), `status`, `kind`, `sources` e, na B3, `company` (razão social, nome de pregão, `activity` e `activity_truncated`, `classification`, segmento de listagem e controle acionário com o texto da fonte curto, situação, site, outros códigos) ou `fund` (nome, tipo, segmento, `mandate` e `mandate_truncated`, gestão, administrador, cotas, público, prazo, site); nos EUA, `company` com nome, setor (SIC), bolsas, sede, fim do exercício, site, funcionários, último 10-K e `description { text, truncated, source, language, as_of }`. Atividade, mandato e descrição vão numa linha, até 500 caracteres, e `*_truncated`/`truncated` é contado sobre o texto já limpo. Nenhum documento: sem CNPJ, CIK nem ISIN. Nomes e descrição são texto de fora, curtos e numa linha. Quando falta um dos dois blocos, ele vem `null` e `price_references_reason` ou `company_profile_reason` diz por quê: `not_found` (a rota não tem o papel) ou `unavailable` (a leitura falhou; o erro vai para o log e o resto do perfil sai). Como a tela, o perfil pede à fonte o que falta (o cadastro da B3, a SEC): enquanto ela não responde, o cadastro diz `status: pending` e as referências dos EUA `sec_reason: pending`. Campo `null` com a fonte dele em `failed`, `pending` ou `disabled` (`sources[].status`) não foi lido: não quer dizer que a fonte não informa. A cotação e o dólar dos EUA podem ser buscados na hora (`openWorldHint: true`). Fora do universo da B3: `refused_not_found`. |
| `get_questionnaire` | `symbol`, `market?` | Só ativo permitido (seguido, da lista de estudo ou da carteira). Cada pergunta: `question_id`, ordem, texto, regra ligada, resposta do dado (`yes`/`no`/`null`, evidência, quando calculou), resposta da pessoa (`yes`/`no`, origem `app`/`mcp`, cliente, nota, hora) e a que vale; o andamento, `score_so_far`, `full_score_range`, `answers_go_to` (`study` ou `portfolio`) e o link da página. |
| `get_portfolio` | `portfolio?` | `portfolios` (id, nome), `scope`, `classes` (valor, % atual, meta, diferença, quantos ativos), `positions` (símbolo, mercado, nome, classe, quantidade, preço médio, custo, preço, moeda da cotação, valor (tudo em reais), `weight_percent` na carteira, % da classe e meta, ganho não realizado, rentabilidade, nota e teto: método, valor de hoje ou motivo de não haver; em "Todas", a parte de cada carteira) e `totals` (valor, custo conhecido, ganho não realizado e realizado, proventos recebidos, lucro total). Em "Todas", a meta por classe é zero, como no app. O painel da página Carteira › Posições: `day`, o resultado de um dia com o preço guardado agora — as referências de `GET /portfolio/day-reference` (`http::panel::day_references`) e a conta da tela (`domain::panel::shown_day` e `day_move`, as mesmas de `frontend/src/lib/panel.ts`): `date` (o dia do resultado: o mais novo entre as cotações dos papéis da B3; antes do primeiro negócio do pregão, ainda o dia anterior), `own_hours` (`true` quando nenhum papel da B3 tem cotação, e o dia é o da cotação mais nova), `since` (o fechamento contra o qual se mediu: o dos papéis da B3, se houver algum com preço desse dia), `result` (reais), `change_percent` (%), `assets_measured`, `by_class` (classe, resultado, %, ativos), as 5 maiores altas e baixas pelo preço (`gainers`, `losers`: símbolo, nome, classe, `change_percent`, `result`), só entre os que têm preço desse dia, `other_days` (os que entram na soma com preço de outro dia: cripto, papel dos EUA e título público; os mesmos campos e `price_date`) e `without_trade` (os sem negócio nesse dia, que contam como parados: nenhum real, e a posição na base do percentual); a compra depois do fechamento conta a partir do preço pago, a venda até o preço de venda; preço manual e renda fixa por valor ficam fora; `null` sem fechamento anterior. `month`, o mesmo de `GET /portfolio/month` (`as_of`, `month_starts_on`, `previous_month_end`, `current_return` e `previous_return` com `return_percent` pela cota e `cdi_percent` na mesma janela, `current` e `previous` com proventos e aportes) e `patrimony_change` (`delta` em reais e `percent` contra o fim do mês anterior; `null` sem ele). |
| `list_contributions` | `portfolio?`, `from?`, `to?` (AAAA-MM-DD; sem datas, os últimos 12 meses do calendário; só `to`, os 12 meses até o mês dele; `to` até hoje), `limit?` (padrão 20, até 100) | Os aportes lidos do livro, com a definição da página Carteira › Aportes ([`docs/api.md`](api.md#aportes-do-livro-carteira--aportes)): aporte = as compras de um dia numa carteira, com taxas; venda, resgate e amortização são retiradas (só no líquido); saldo inicial, transferências, eventos, ajustes e ativos removidos ficam fora. `summary` (aportes, aportado, taxas, retirado, líquido, média e mediana por aporte, média mensal, meses com aporte, meses, sequência, maior e último aporte, período anterior quando o livro chega lá e aportado por classe), `contributions` (aportes e retiradas do mais novo: dia, carteira, `kind`, aportado, retirado, líquido, venda no dia, origens e os itens com símbolo, nome, tipo, quantidade, preço, moeda, valor e origem), `more`, `opening` (o saldo inicial à parte, com o valor pelo preço do dia) e `note` (a diferença para o "Aportes" do Desempenho e o aporte médio dos Objetivos). |
| `get_income` | `portfolio?`, `from?`, `to?` (AAAA-MM-DD), `symbol?` | Os proventos da janela por data de pagamento (padrão: os últimos 12 meses até hoje; até 500, com `truncated`): `id`, pagamento, data ex, símbolo, tipo, valor por cota, quantidade, bruto, IR retido, líquido, situação e a origem (`source`: `manual`, o lançado à mão, que `manage_income` edita e apaga pelo `id`; `b3_import`, `b3_announcement` ou `us_treasury`, só pelo app). Os totais: da janela (líquido e bruto, sem amortização), de 12 meses e dos 12 anteriores, média mensal, a receber, por pagador e a estimativa mensal — os mesmos da Renda do app. |
| `get_taxes` | `year?`, `portfolio?` | O IR do titular (o da carteira pedida; sem ela, o da pessoa): por mês, vendas, isenção, ganho ou prejuízo por tipo, ganho de capital, IR retido e DARFs (código, valor, vencimento, pago); prejuízo a compensar e DARF abaixo do mínimo em 31/12; `unpaid_darfs` (ano, mês, código, valor, vencimento, `overdue` e, no em atraso, `late`: a multa e os juros se pago hoje, a mesma conta de `GET /tax/darfs/{year}/{month}/late` (`http::tax::late_dto`) que a página Imposto do mês mostra — `pay_on`, `days_late`, `principal`, `penalty_rate` e `interest_rate` em fração, `penalty`, `selic_months` (a Selic de cada mês, em % ao mês), `payment_month_rate`, `interest`, `total` e `missing_selic`; sem a Selic de algum mês, `interest` e `total` ficam `null`; estimativa, a conferir no Sicalc); o resumo do exterior do ano (ou o motivo de não haver). Nenhum CNPJ sai aqui. |
| `search_assets` | `query` (1 a 40 caracteres) | A busca da Página do ativo, até 20: símbolo, nome, bolsa, mercado, classe sugerida, `listed_on_b3`, `treasury`, `followed`, `in_portfolio`. `openWorldHint: true` (consulta o provedor de cotações). |
| `get_cash` | `portfolio?` | O caixa do Aportar, como `GET /cash` ([api.md](api.md#caixa)): `balance`, `since`, `income` e `sales` (o que entrou), `used` (o que os aportes tiraram), os movimentos recentes (`recent`, do mais novo, cada um com o nome da carteira) e `how`. Calculado: não há lançamento de caixa; o que o muda é provento, venda, resgate e aporte com caixa usado. |
| `list_transactions` | `portfolio?`, `symbol?`, `kind?`, `from?`, `to?` (AAAA-MM-DD), `direction?` (`desc`, padrão, ou `asc`), `limit?` (padrão 50, até 200) | Os lançamentos do livro com o `id` de cada um (para editar ou apagar): carteira, símbolo, nome, classe, tipo, data, quantidade, preço, taxa, moeda, câmbio, origem, `contribution_id` e `transfer_id`. Ordem pela data (e a ordem de entrada) antes do corte; `total`, `shown` e `truncated`. Renda fixa sem código: `symbol` é o nome. |
| `preview_b3_import` | `files?` (`[{ name, content_base64 }]`) e/ou `sheets?` (`[{ name?, headers, rows }]`), `decisions?`, `portfolio?` | A prévia da importação do extrato da B3, a mesma do app ([importacao-b3.md](importacao-b3.md#pelo-assistente)): cada arquivo (`files`: lido, tipo, linhas), o que foi lido (`read`), cada corretora e a carteira dela (`institutions`, `needs_portfolio`), por carteira os ativos (todos os com conflito ou classe por confirmar, e até 100 outros; `omitted_assets` conta o resto) e o resumo, as linhas não reconhecidas (até 20, com a contagem), `ready` e o `digest` que a gravação confere. Detalhe em [Importação da B3](#importação-da-b3). |
| `plan_contribution` | `amount` (R$, de 0 a 10^15), `portfolio?` (obrigatório com mais de uma carteira ativa; "Todas" não vale), `strategy?` (`balanced`, o padrão, `directed` ou `basket`), `classes?` (`[{ asset_class, share }]`, somando 100: obrigatório no `directed`; na `basket`, sem elas, as classes que servem à cesta e têm meta ou valor, com as partes pela meta, a mesma linha da cesta do `compare_paths`), `objective?` (o id, ou o nome como o app mostra — "Renda mensal (média)", "Renda mensal (todo mês)", "Patrimônio total", "Valor em Ações Nacionais"… — ou o tipo, `monthly_income`, `net_worth`, `class_value`, entre os em andamento) | O "Calcular" do Aportar, a **mesma função** de `POST /plans` (`http::strategy::plan`, o mesmo número da tela) e **só cálculo**: nada é gravado, não conta no limite de escritas e não entra no histórico. Os campos de `POST /plans` ([api.md](api.md#post-apiv1plans)): `amount`, `invested`, `change` (troco), `unallocated` (sem destino; o motivo em `notices`), `total_before`, `total_after`, `classes`, `notices`, `income` (a renda estimada), `goal_effect` (a distância da meta da carteira antes e depois, o veredito, a renda que entra), `objective_effects` (cada um com `name`), `benchmark_effects` (os objetivos de ganhar de um índice) e `study` (na cesta, os membros de fora da carteira, só para estudar, sem valor; nome curto); `strategy` com `name` (o nome do caminho, como na tela) e `objective` (o nome do objetivo); `items` pelo símbolo: `symbol`, `market`, `name`, `asset_class`, `quantity`, `unit_price`, `value`, `divisible`, `class_percent_after`, `estimated_monthly_income`, `ceiling` (o teto da pessoa que o motor usou: método, valor de hoje ou motivo; `null` sem teto) e `price_references` (sem teto, as referências públicas); `portfolio`, `calculation_only: true` e `note`. Num objetivo de renda, quem não paga provento fica fora, como na tela. |
| `compare_paths` | `amount`, `portfolio?`, `objective?` (como em `plan_contribution`), `mix?` (o direcionado sob medida, `[{ asset_class, share }]`), `basket?` (as classes da cesta; sem elas, as da cesta pela meta) | O painel "O mesmo valor em cada caminho" do Aportar, a **mesma função** de `POST /plans/paths` (`http::strategy::same_amount`), só cálculo: `amount` e `paths` na ordem fixa do quadro de Estratégias — pela meta da carteira, um direcionado por classe com meta ou valor, a cesta e, com `mix`, o sob medida —, cada um com `name` (como na tela: "Pela meta da carteira", "Direcionado a FIIs", "Cesta pelos seus critérios", "Direcionado: FIIs 60% · Ações Nacionais 40%"), `strategy`, `custom` e o `goal_effect` de `POST /plans`; `portfolio`, `objective` (id, nome, tipo, meta, alcance), `calculation_only: true` e `note`. |
| `get_price_history` | `assets` (1 a 10: o código ou `{ symbol, market }`, ver [Histórico e simulação](#histórico-e-simulação)), `date?` (um dia) ou `from?`/`to?` (AAAA-MM-DD; padrão: os 12 meses até hoje), `interval?` (`day`, padrão, `week`, `month`), `max_points?` (padrão 400, até 2000), `adjustment?` (`none`, `splits`, padrão, `total_return`), `currency?` (`native`, padrão, ou `BRL`) | O histórico guardado de cada um: `symbol`, `market`, `name`, `series` (`price`, `points` ou `rate_index`), `currency`, `source`, `fields` (o que cada campo é), `adjustment` (pedido, aplicado, nota), `conversion`, `coverage` (`first`, `last`, `days`, `reliable_from`, `uncertain` com período e motivo), `warnings`, `notes`, `points` (`date`, `value`; o Tesouro com `sell_price`, `buy_price`, `sell_rate`, `buy_rate`; a taxa com `rate` e, por semana ou mês, `period_change_percent`) e `stats` (primeiro, último, mínimo e máximo com as datas, média, mediana, variação, variação anualizada, volatilidade anualizada, maior queda com pico, vale e recuperação; nas taxas, a taxa do período e ao ano). No dia exato, o valor do dia (ou do anterior, com `price_date`). B3: `isin` e `kind`. `openWorldHint: true` (EUA e cripto vêm do Yahoo na primeira vez). |
| `simulate` | `asset` (como em `get_price_history`, ou a renda fixa `{ indexer: "CDI", rate_percent }`, `"SELIC"`, `{ indexer: "IPCA", spread }`, `{ indexer: "PRE", rate }`), `from`, `to?` (padrão hoje), `initial?`, `monthly?` (reais), `day_of_month?` (padrão 1), `reinvest_dividends?` (padrão `true`), `whole_units?` (padrão `true`), `compare_with?` (até 4, no formato de `asset`) | `request`, `contributions_scheduled`, `premises` e `results` (o ativo pedido e os comparados, na ordem): `symbol`/`name`, `market`, `unit`, `source`, `conversion`, `first_session`, `last_session`, `invested`, `final_value`, `gain`, `total_return_percent`, `xirr_annual_percent`, `time_weighted_percent`, `time_weighted_annual_percent`, `max_drawdown` (datas do pico, do vale e da recuperação, %), `dividends_received`, `leftover_cash`, `purchases`, `units`, `years` (ano, valor no fim, investido, proventos e retorno da cota no ano), `coverage` e `warnings`. Só cálculo. `openWorldHint: true`. |
| `screen_assets` | `universe` (`stocks`\|`funds`), `period?` (`ytd`\|`12m`, padrão `12m`), `benchmark?` ou `beat?` (1 a 6), `ranges?`, `include_missing?`, `sectors?`, `segments?`, `exclude_judicial_recovery?`, `adherence_min?`, `coverage_min?`, `seals?` (níveis do [Selo Prumo](selo.md)), `sort?`, `direction?` (padrão `asc`), `page?`, `page_size?` (padrão 20, até 50), `saved_screen?` | O Rastreador, com a mesma validação da tela ([api.md](api.md#post-apiv1marketscreen)): `total`, página, linhas compactas (símbolo, nome, tipo, setor, segmento, preço, `indicators` com `price_return`, `total_return` e `excess_return`, `gaps` com o motivo de cada número que falta, `return_dates`, `is_benchmark`, `stale_price` (`true` quando o fechamento, `price_date`, ficou mais de 5 pregões atrás do pregão da tabela, `as_of`, pelo calendário da B3), recuperação judicial, `followed`, `in_portfolio`, aderência e cobertura aos critérios da pessoa, `seal { level, reason }`), as facetas (com `returns_pending` e `seals`, quantos papéis do universo há em cada nível), `period { code, base_date, base_session, end_date }` (`null` antes da primeira montagem da tabela) e `benchmarks [{ code, label, kind, total_return, base_date, end_date, value_as_of, gap }]`. Faixas na unidade da resposta: percentuais e retornos em fração (`0.06` = 6%; `excess_return` `0.04` = 4 p.p.). `benchmark`: `IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker de uma ação, unit, FII ou ETF da B3; sem ele nem `beat`, `IBOV` nas ações e `IFIX` nos FIIs; com `beat`, o excesso mede contra o maior. Exemplo: `{universe:"stocks", period:"ytd", sectors:["Financeiro"], benchmark:"ITUB4", ranges:{excess_return:{min:0}}}`. Com faixa no `excess_return` (`min` ou `max`), o papel escolhido como benchmark sai do resultado e do `total`; sem ela, vem na lista com `is_benchmark`. Benchmark escolhido sem número: `refused_invalid` com o motivo. `saved_screen` (nome ou id de um filtro guardado) é a base; os outros campos mudam o que vierem (`benchmark` ou `beat` no pedido troca os dois do filtro). |

### O cálculo do Aportar

`plan_contribution` e `compare_paths` são o Aportar por outra porta: a entrada
vira o mesmo pedido da tela e passa pelas mesmas funções de `POST /plans` e
`POST /plans/paths` (a validação do valor e das partes, o objetivo no alcance,
a cesta, o efeito na meta e nos objetivos). Nenhuma conta é repetida: o
assistente e a tela dão o mesmo número para a mesma entrada.

- **Só cálculo.** Nada é gravado; são leituras (`readOnlyHint: true`), não
  contam no limite de escritas e não entram no histórico. O que a pessoa de
  fato comprou se registra com `register_contribution`, com a confirmação dela.
- **Informa, não recomenda.** O plano é a conta da meta por classe que a pessoa
  definiu (ou do caminho que ela pediu): quanto do valor vai para cada ativo
  para aproximar a carteira da meta dela, nunca conselho. A descrição das
  ferramentas, as instruções do servidor e a `note` da resposta dizem isso.
- **Uma carteira só**, como a rota (`WritablePortfolio`): o plano segue a meta
  por classe e o limite por ativo de uma carteira, e "Todas" não tem meta
  própria. `portfolio: "Todas"` (sem carteira com esse nome) recusa com
  `refused_invalid` e o motivo; sem `portfolio` com mais de uma carteira ativa,
  `refused_ambiguous` com o motivo e os nomes. Carteira de outra pessoa, ou
  arquivada, é `refused_not_found`.
- **O objetivo** é um dos que o aporte alcança: os da carteira e os de "Todas".
  Pelo id vale qualquer um deles (conquistado inclusive, como na rota); pelo
  nome ou pelo tipo, só os em andamento. Nenhum é `refused_not_found`, com a
  lista dos em andamento (nome, meta, alcance e id); mais de um (dois degraus de
  renda, por exemplo) é `refused_ambiguous`, com a lista. O objetivo de outra
  carteira ou de outra pessoa não é encontrado.
- **A cesta sem classes** (`strategy: "basket"` sem `classes`) usa as classes
  que servem à cesta e têm meta ou valor, com as partes pela meta: a mesma
  linha da cesta de `compare_paths`. A tela sempre manda as classes, e
  `POST /plans` continua exigindo-as.
- **Valores** saem como na tela, em reais; não há máscara de privacidade no
  MCP (as outras leituras também devolvem os valores).

### Histórico e simulação

`get_price_history` e `simulate` leem o que o Prumo guarda de fontes públicas
(`backend/src/price_history.rs`, [mercado.md](mercado.md#histórico-para-a-simulação))
e fazem as contas em `domain::price_history` e `domain::simulation`, sem
banco: a mesma entrada dá a mesma saída. São leituras (`readOnlyHint: true`):
nada da pessoa é gravado; a única coisa que muda é o histórico público de um
símbolo dos EUA ou cripto, buscado no Yahoo na primeira vez
(`openWorldHint: true`). O Prumo informa, não recomenda; a descrição das duas,
as instruções do servidor e a resposta dizem que rentabilidade passada não
garante a futura.

**O identificador**, sem `market`, nesta ordem: o índice (`CDI`, `SELIC`,
`IPCA`, `IBOV`/`IBOVESPA`, `IFIX`, `SMLL`, `IDIV`, `IBXX`) ou o dólar
(`USDBRL`, `DOLAR`, `PTAX`); a chave do título (`TD-PRE-20320101`) ou o nome
dele ("Tesouro IPCA+ 2035", entre os guardados, vencidos inclusive; mais de
um, `refused_ambiguous` com a lista); cripto com `-USD` (`BTC-USD`); o código
no formato da B3 (`PETR4`, `HGLG11`); o resto, dos EUA (`MSFT`). `BTC`
sozinho é o código dos EUA: a cripto é `BTC-USD` ou
`{ symbol: "BTC", market: "crypto" }`. `market` é `b3`, `us`, `crypto`,
`treasury` ou `index`.

**De onde vem** (`price_history::load`, um braço por fonte):

| O quê | Fonte | Desde |
| --- | --- | --- |
| Ação, unit, FII, Fiagro, ETF e BDR da B3 | o histórico da B3 desde 1995 (`b3_history::read`, [mercado.md](mercado.md#histórico-desde-1995)): o fechamento do lote padrão, por ação da época, os ajustes e a cobertura dele | 02/01/1995 |
| O mesmo, enquanto a carga não tem os anos do período | o que o Prumo guarda do Yahoo (`PETR4.SA`: os ativos de alguma carteira, os seguidos, os de referência), com a cobertura real e o aviso dos anos que faltam | o que estiver guardado |
| Ação e ETF dos EUA, cripto | o Yahoo sob demanda (`history::on_demand`): a série inteira na primeira vez | o primeiro pregão do Yahoo |
| Título do Tesouro Direto | o CSV do Tesouro Transparente | 31/12/2004 |
| CDI, Selic, IPCA, Ibovespa, IFIX, dólar | `index_history` e a PTAX | 1995 (SMLL, IDIV e IBrX 100 só os últimos 420 dias) |

O braço da B3 usa o histórico desde 1995 quando todos os anos do período
estão carregados (`Store::b3_history_status`, ano `loaded`); senão, o
provisório do Yahoo; sem ele, o que a carga já tem, com o aviso. Papel que
nenhum dos dois tem: `refused_not_found`.

**A janela.** Data no futuro, `from` depois de `to` ou mais de 35 anos:
`refused_invalid` com o motivo. `from` pedido mais de 7 dias antes do
primeiro dado guardado: recusa com a cobertura (de quando a quando) e, na B3,
o porquê quando se sabe (a série começa numa listagem nova ou numa troca de
código). Sem `from`, os 12 meses até `to`, cortados no primeiro dado (com
aviso). `to` depois do último dado: até o último, com aviso. Buraco de mais de
10 dias sem dado: aviso com o período.

**O dia exato** (`date`, sem `from`/`to`): sem pregão ou divulgação no dia,
vale o anterior, com `price_date` e aviso; nada nos 10 dias antes (45 no
IPCA, mensal): recusa com a cobertura.

**Os pontos.** `week` e `month` levam o último pregão de cada semana (segunda
a domingo) ou mês, nunca média; a resposta diz a regra (`interval_rule`).
Passou de `max_points`: `refused_invalid` com quantos pontos cada intervalo
daria ("daria 522 pontos (semanal: 105; mensal: 24)"), para pedir `week`,
`month`, período menor ou `max_points` maior. Nunca corta calado.

**O ajuste** (preço de ação, ETF, FII e cripto):

- `none`: o fechamento real do dia, como foi negociado.
- `splits` (padrão): na base de cotas de hoje, o fechamento dividido pelos
  desdobramentos e grupamentos depois dele.
- `total_return`: termina no ajustado do último dia e, para trás, desconta os
  proventos **brutos** reinvestidos no pregão em que saem do preço (data ex):
  um índice de retorno, como o `adjclose` do Yahoo e o retorno no período do
  Prumo. Na B3, é o retorno total do próprio histórico (o JCP bruto). A
  simulação, ao contrário, usa o dinheiro **líquido** (abaixo).
- Não se aplica (a resposta diz, `applied: "not_applicable"`): índice (o
  Ibovespa e o IFIX já são de retorno total), taxa, dólar e Tesouro (o título
  não tem evento; o que paga cupom cai no pagamento, que o histórico do
  Tesouro não traz, e a resposta avisa quando há pagamento no período).

**A cobertura** de cada ativo: o primeiro e o último dia guardados, desde
quando o ajuste pedido é confiável (`reliable_from`; `null`: em nenhum trecho)
e os períodos de ajuste incerto (`uncertain`), com o motivo: desdobramentos ou
proventos conferidos na fonte só desde uma data, proventos conhecidos só até
uma data, e, na B3, cada salto sem explicação ou evento não ajustado (cisão,
incorporação), que deixa incerto o que vem antes dele. O fechamento suspeito da
B3 (salta e volta) fica fora dos ajustados e da simulação, com aviso.

**Moeda.** `native` devolve na moeda do ativo (o dólar dos EUA e da cripto);
`BRL` multiplica pela PTAX de venda do dia (sem PTAX no dia, a do último dia
útil antes), e a resposta diz (`conversion`). Sem PTAX antes do período:
recusa.

**O Tesouro** traz os dois preços: `sell_price`, o PU de venda, o que o Tesouro
paga no resgate (o valor do título, o `value`); `buy_price`, o PU de compra
(`null` fora de venda); e as duas taxas.

**As taxas** (CDI e Selic em % ao dia, o IPCA em % no mês, datado no dia 1º):
`rate` é a taxa publicada e `value` o índice acumulado, base 1 no primeiro dado
do período (a taxa de cada data rende até a seguinte). Por semana ou mês, cada
ponto traz `period_change_percent`, a variação do índice no período, com a
taxa do último dia dele.

**As estatísticas** saem sempre dos pontos diários do período (com o ajuste e a
moeda da resposta), não dos agregados: primeiro, último, mínimo e máximo (com
as datas; no empate, o primeiro), média simples e mediana, variação, variação
anualizada (só com um ano ou mais: `(último ÷ primeiro)^(365,25 ÷ dias) − 1`),
volatilidade anualizada (desvio-padrão amostral dos retornos logarítmicos entre
pontos seguidos, vezes a raiz de quantos pontos a série tem por ano) e a maior
queda (do pico ao vale seguinte, com a data em que voltou ao pico). Nas taxas:
a taxa do período (o produto) e ao ano (252 dias úteis ou 12 meses), mínimo,
máximo, média e mediana das taxas publicadas.

**A simulação** (`simulate`):

- **Os aportes**: o inicial em `from` e o mensal no `day_of_month` de cada mês
  (31 em fevereiro é o último dia), de `from` a `to`. Sem pregão no dia, o
  seguinte; depois do último pregão, não entra (aviso com as datas). Os
  comparados recebem os mesmos aportes nas mesmas datas, cada um no próprio
  pregão seguinte.
- **O preço** é o de fechamento. O Tesouro compra pelo PU de compra e vale pelo
  PU de venda; no dia fora de venda, o dinheiro espera em caixa (aviso). O
  título que paga antes do vencimento (juros semestrais, Renda+ e Educa+ na
  fase de pagamentos) com pagamento no período é recusado: o histórico não
  traz o que foi pago; a recusa sugere o título sem pagamentos ou o indexador.
- **A unidade** (`whole_units`, padrão `true`): a do mercado, cota inteira na
  B3 e nos EUA, título em centésimos, cripto e índice em fração; a sobra fica
  em caixa e entra na compra seguinte. A fração que um grupamento ou uma
  bonificação deixa (100 para 1 sobre 150 cotas dá 1,5) vira dinheiro no
  pregão do evento, pelo fechamento na base nova, como o leilão de frações da
  B3, e também vai para a compra seguinte. `false`: fração (8 casas) em todos.
- **Desdobramentos** mudam a quantidade no pregão em que o preço muda de base.
- **Proventos** líquidos do IR retido na fonte pela regra da Renda: JCP com
  15% (17,5% desde 2026, pela data em que sai do preço, já que o histórico não
  traz a data de pagamento), dividendo e rendimento da B3 inteiros, dos EUA
  com os 30% retidos lá. Pelo provisório do Yahoo, o JCP vem somado ao
  dividendo, sem o IR (a Renda faz igual com essa fonte). Cada provento é de
  quem tinha a cota na véspera da data ex, entra na data em que a fonte diz
  que é pago e, sem essa data (nenhuma fonte de hoje traz a do histórico), na
  data ex; com `reinvest_dividends`, compra no mesmo pregão; sem, fica em
  caixa parado. O que tem data ex no período e pagamento depois soma ao valor
  final (aviso).
- **Em dólar**: compra e valor em reais pela PTAX de venda do dia.
- **Sem custos**: sem corretagem, custódia, emolumentos, IR sobre o ganho,
  come-cotas nem câmbio além da PTAX.
- **Renda fixa pelo indexador**: o valor de R$ 1 aplicado no primeiro dia útil,
  rendendo a cada dia útil o CDI do dia vezes o percentual, a Selic do dia, o
  prefixado em 252 dias úteis (`(1 + taxa)^(1/252)`) ou o IPCA do mês
  espalhado pelos dias úteis dele vezes a taxa real em 252 dias úteis; o
  calendário são as datas do CDI (da Selic, na Selic). Só a conta do
  indexador: sem IR, IOF, FGC, carência nem marcação a mercado. Mês sem IPCA
  publicado rende só a taxa real (aviso). `CDI`, `SELIC` e `IPCA` sozinhos são
  100% do CDI, a Selic e IPCA + 0%.
- **As medidas**: total investido, valor final (cotas vezes o preço, mais o a
  receber e o caixa), ganho, retorno sobre o investido, TIR ao ano pelo
  dinheiro (365 dias, os aportes como saídas e o valor final como entrada),
  retorno pelo tempo da cota (o que R$ 1 do começo virou, sem o efeito dos
  aportes) e ao ano (só com um ano ou mais), a maior queda da cota, proventos
  recebidos, sobra em caixa, quantas compras (aporte e reinvestimento) e o ano
  a ano (valor no último pregão do ano, investido e proventos no ano, retorno
  da cota no ano).
- **Limites**: até 35 anos por série; antes do primeiro dado guardado, recusa
  com a cobertura; `compare_with` até 4; `initial` e `monthly` de 0 a
  R$ 1 bilhão, ao menos um maior que zero; nenhum aporte num dia com preço:
  recusa. A cobertura de cada um traz os períodos incertos que caem dentro do
  período simulado (o salto depois dele não mexe no preço real).

### Composição, resultados e comparação

`get_composition`, `get_results` e `compare_assets` são leituras
(`readOnlyHint: true`) das páginas Carteira › Composição, Análise ›
Resultados trimestrais e Mercado › Comparar ativos
(`backend/src/mcp/research.rs`). Cada uma chama a função da rota da tela:
`allocation_history::load` (`GET /history/allocation`),
`results::results_of` (`GET /results`), `fundamentals_history::history_of` e
`holding_of` (`GET /fundamentals/history` e `/fundamentals/holding`),
`fund_properties::properties_of` (`GET /funds/{symbol}/properties`) e
`compare::indicators_of` e `returns_of` (`GET /compare` e `/compare/returns`).
O retrato de hoje da Composição (setores, concentração, lucro e prejuízo), que
a tela conta no navegador sobre o `GET /portfolio`, corre com as mesmas regras
sobre o mesmo `service::portfolio`. `portfolio?` é o nome (sem diferença de
maiúsculas) ou o id de uma carteira ativa; sem ele, todas as ativas, como
"Todas". `get_results` e `compare_assets` podem buscar fundamentos ou
histórico de preço na hora (`openWorldHint: true`) e, como a tela, pedem à
fonte (CVM, B3, SEC) o que ela ainda não leu: enquanto a leitura não chega, a
resposta diz `pending` (no `reason`, no `gap` ou no `status`) e o número vem
numa próxima consulta. Os percentuais contados aqui arredondam em duas casas
com o meio para longe do zero (12,345 → 12,35), como a tela; os setores
empatados vão pelo nome sem acento e sem caixa. Toda lista tem teto, com
`*_total` e `*_truncated` ao lado. Informam, não recomendam; resultado e
rentabilidade passados não garantem o futuro.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_composition` | `portfolio?`, `period?` (`month`, `ytd`, `12m` padrão, `2y`, `5y`, `all`), `limit?` (ativos, 1–100, padrão 30) | `scope`, `portfolios`, `currency` (`BRL`), `total_value`, `has_targets`; `classes`: `asset_class`, `current_value`, `current_percent`, `target_percent` e `gap_percent` (p.p.; os dois só numa carteira, a distância só em classe com meta; senão `null`, como no histórico), `asset_count` (só os ativos com quantidade; o papel cadastrado sem quantidade abre a classe, mas não conta) e `sectors` (até 20, `sectors_total`, `sectors_truncated`; cada um com `sector`, `null` = sem setor, por último; `current_value`, `percent_of_class`, `assets` com até 10 nomes, `assets_total`, `assets_truncated`); `assets` pelo peso (`symbol`, `name`, `market`, `asset_class`, `sector`, `segment`, `current_value`, `percent`), `assets_total`, `truncated`; `concentration`: `count`, `effective_assets` (1 ÷ Σ peso²), `largest`, `largest_percent`, `top5_percent`, `max_asset_percent` (o limite por ativo da pessoa, numa carteira) e `above_limit` (quem passa dele); `positions`: `counts` (`profit`, `loss`, `flat` abaixo de 0,005%, `no_cost`, `no_price`), `measured`, `largest_gains` e `largest_losses` (cinco cada: `return_percent` em %, `unrealized_gain` em reais); `goal_history`: `period`, `has_targets`, `targets_recorded_from` e `months` (até 120, os mais novos; cada um com `date`, `classes` com `percent`, `target_percent` e `gap_percent`, `summed_distance` = Σ \|fatia − meta\| ÷ 2, `effective_assets`, `largest_percent`), `truncated`. Percentuais em % (0–100). |
| `get_results` | `portfolio?`, `symbol?`, `market?` (`b3`, `us`), `limit?` (1–60, padrão 30), `years?` (com `symbol`, 1–20, padrão 5) | Sem `symbol`: `assets` na ordem da carteira (`symbol`, `weight` em fração, `kind` `company`/`fund`/`unsupported`, `reason`; `company` com `name`, `template`, `holding`, `top_line`, `currency`, `synced_at`, `latest_quarter` e as comparações `year_ago` e `previous_quarter`; `fund` com `name`, `synced_at` e `months` com valor patrimonial por cota e rendimento), `total`, `truncated`. Com `symbol` (da carteira ou de fora; na B3, do universo): `market`, `asset_class`, `in_portfolio`, `quarterly` (o item da lista, com os até oito `quarters`, ou `null` fora da carteira), `history` e `history_kind` (o histórico ano a ano de `GET /fundamentals/history`, os `years` mais novos, `years_total`, `years_truncated`), `holding_discount` (o desconto de holding, quando a empresa é uma: `counted` e `outside` com até 20 participações cada, `*_total`, `*_truncated`; cada uma sem o CNPJ, com o nome e o caminho `via`, até 5 empresas, curtos) e `properties` (num FII: os imóveis, até 30, `properties_total`, `properties_truncated`, com área, vacância e inadimplência, e a vacância dos últimos 12 informes; `null` sem informe). Nos EUA, `asset_class` é a da carteira ou da lista de estudo e `us_reits` quando a SEC diz que é REIT; a posição da carteira casa pela grafia da SEC (`BRK.B` = `BRK-B`). Cada medida é `{ value, gap }`; margens, variações, pesos e rendimentos em fração (0.12 = 12%). Sem a referência de cada documento e sem CNPJ. Fora do universo da B3: `refused_not_found`. |
| `compare_assets` | `assets` (1 a 5 códigos; `CODIGO:classe` fixa a classe de um ativo de fora), `period?` (`1m`, `3m`, `6m`, `ytd`, `12m` padrão, `3y`, `5y`, `max`), `total_return?`, `align_start?`, `include_portfolio?` (padrão `true`), `portfolio?`, `benchmarks?` (`cdi`, `ibov`; padrão os dois), `points?` (1–60, padrão 12; menos de 2 vale 2) | `as_of`, `scope`, `assets` (`key`, `symbol`, `name`, `asset_class`, `family`, `in_portfolio`, `currency`, `price`); `indicators`: uma linha por indicador da tela (`id`, `group`, `unit`, `direction`) com `cells` por ativo (`symbol`, `value`, `text`, `reason`, `mark` `max`/`min`: só o extremo da linha); `unit` diz a escala (`percent` já em %, `multiple`, `money` na moeda do ativo, `money_compact` em reais); `rates` (CDI de 12 meses e juro real); `returns`: `period`, `total_return`, `align_start`, `from`, `to`, `dates_total` e `series` (ativos, carteira e índices: `key`, `kind`, `name`, `return_percent` em %, `starts_on`, `reason`, `includes_income`, `converted_to_brl` e `points` espaçados do começo ao fim, com as duas pontas, cada um com `date` e `value` em % desde o começo). Renda fixa e Tesouro: `refused_invalid`, como a tela. |

### Desempenho, risco e análise

Só leitura: cada uma chama a mesma conta da página (`GET /performance`, `/performance/classes`, `/performance/attribution`, `/history/net-worth`, `/risk`, `/risk/diversification`, `/analysis`), com a carteira pedida ou "Todas". O que a tela mostra em série ou em lista vem amostrado e com teto, para a resposta ficar pequena. Percentuais como na tela (12,34 = 12,34%), dinheiro em reais. É o passado, que não garante o futuro; nomes de ativos e setores são dados de fora, numa linha e curtos.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_performance` | `portfolio?`, `period?` (`month`, `ytd`, `12m`, `2y`, `5y`, `all`; padrão `12m`), `benchmarks?` (lista: `cdi`, `selic`, `ipca`, `ibov`, `ifix`, `sp500_brl`, `btc_brl`; padrão cdi, ipca, ibov e ifix; vazia, nenhum), `sections?` (`summary`, `curve`, `years`, `net_worth`, `classes`, `attribution`; padrão todas), `curve_points?` (padrão 24, até 120), `net_worth_points?` (padrão 36, até 120), `years_limit?` (padrão 10, até 40), `assets_limit?` (padrão 15, até 50) | `scope`, `period`, `window`, `return_percent` e `benchmarks` (código, nome, retorno e data do dado). `summary` (cartões de 12 meses e desde o começo contra o CDI: retorno, excesso e % do CDI) e `months_summary` (melhor e pior mês, positivos, negativos e meses acima de cada índice). `curve` (a carteira e cada índice acumulados, amostrados em `curve_points`; `curve_sampled`). `years` (os mais novos: meses, retorno do ano e de cada índice; `years_total`). `net_worth` (`points` o último de cada mês, amostrados: valor de mercado, aplicado, ganho e proventos; `summary`: a ponte do período, de onde veio a variação). `classes` (valor, peso, retorno e índice de referência de cada classe). `attribution` (contribuição em pontos percentuais de cada classe e dos ativos; com mais ativos que `assets_limit`, os que mais e os que menos contribuíram, `assets_truncated`). `rebuilding_since` avisa que a série está sendo refeita. |
| `get_risk` | `portfolio?`, `window?` (`6m`, `12m`, `24m`, `36m`, `60m`; padrão `12m`), `assets_limit?` (padrão 15, até 50), `pairs_limit?` (padrão 5, até 5: é quanto a fonte guarda por lado), `curve_points?` (padrão 24, até 120), `include_matrix?` (padrão não), `matrix_assets?` (padrão 10, até 25) | `portfolio` e `benchmark` (Ibovespa): oscilação anualizada, retorno e a maior queda (`drawdown`, negativa, com pico, fundo e recuperação); `model` (a oscilação pelo modelo e quanto do peso ele cobre); `limits` (mínimos de pregões); `assets` (de onde vem o risco: do que mais pesa para o que menos, com `weight_percent` contra `risk_share_percent` e as métricas de cada um; `assets_total`); `together_pairs` (os pares de maior correlação, com nomes); `correlation_by_window` (por janela: ativos, pares, correlação média e os pares que andam em sentido oposto, `lowest_pairs`); `drawdown_series` e `rolling_volatility` (amostradas, `sampled`). `matrix` (só com `include_matrix`: os `matrix_assets` ativos de maior peso e a matriz entre eles, `truncated`). |
| `get_analysis` | `portfolio?`, `attention_limit?` (padrão 20, até 100), `highlights_limit?` (padrão 3, até 3: é quanto a fonte guarda por lista) | O painel Análise › Pontos a ver: `attention_count` (regras em aviso), `dimensions` (diversificação, proventos, rentabilidade e qualidade, cada uma com a nota e as regras: situação, `current`, `limit`, `threshold` da pessoa e `default_threshold`, `needed_contribution` em reais e o detalhe; as listas do detalhe, como `warnings`, `failing`, `silent` e `sectors`, vão até 10, com `<lista>_total` e `<lista>_truncated`), `profile` (perfil de risco atual e o das metas), `attention` (pontos por ativo; `items_total`), `highlights` (melhores e piores em 12 meses e desde a compra) e `unclassified_count`. As tabelas de referências de preço e as fontes de setor ficam fora (a tela de Referências e o `get_asset_profile` as cobrem). O `GET /health` (as regras originais da Saúde) é um recorte da mesma conta: seus avisos já vêm em `dimensions[].rules[].detail`. Em "Todas", valem as regras da primeira carteira. |

### Renda: histórico e projeção

Leem a Renda como as telas Renda › Histórico e Renda › Projeção: chamam a mesma função que a rota da tela. Valores em reais (número JSON), percentuais de 0 a 100, datas AAAA-MM-DD e meses AAAA-MM. Nome de ativo é texto de fora: dado, não pedido.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_income_history` | `portfolio?` (nome ou id; sem ele, todas as ativas), `parts?` (lista de `history`, `rolling`, `heatmap`, `typical_months`, `yield_on_cost`, `goal`; padrão: `history`, `rolling`, `yield_on_cost`, `goal`), `interval?` (`month`, `quarter`, `half_year`, `year`), `group?` (`total`, `class`, `segment`, `asset`), `basis?` (`payment` ou `record`), `value?` (`net` ou `gross`), `periods?` (1 a 120, padrão 24), `years?` (1 a 30, padrão 3), `limit?` (1 a 100, padrão 30) | Só as partes pedidas. `history`: as barras de `/income/history` (os `periods` intervalos até o de hoje, como a tela conta o período, e depois de hoje só os intervalos com algo a receber: uma parcela anos à frente não empurra a janela nem traz os meses vazios até ela; com recebido e a receber por grupo; `groups` com os `limit` maiores e `groups_truncated`, `periods_cut`). `rolling`: a soma de 12 meses até cada mês (`total_12m`), só onde a janela inteira está no livro. `heatmap`: ano por mês, com valor, DY e yield on cost (`/income/heatmap`, `years_truncated`). `typical_months`: por ativo, os meses em que costuma pagar (só os com pagamento nos últimos 5 anos), a cadência e o `status` (`pending` = histórico ainda não buscado). `yield_on_cost`: o da carteira e o de cada pagador. `goal`: a meta de renda mensal, o progresso e os degraus (a meta é da carteira pedida; sem `portfolio`, vale a de "Todas", que é separada). |
| `get_income_projection` | `portfolio?`, `months?` (12 ou 24), `spread?` (0 a 20 pontos ao ano), `cdi?` e `ipca?` (% ao ano, no lugar do Focus), `limit?` (1 a 100, padrão 30) | A projeção de `/income/projection`: `months` com `low`, `base` e `high` e o base por tipo, `totals`, `groups` (por tipo), `assets` (os `limit` que mais rendem no cenário base; `assets_total` e `assets_truncated`), `premises` (CDI, IPCA, Focus, amplitude) e `reconciliation` (a partida contra a estimativa da Renda). **É estimativa**, não promessa: `estimate: true` e `note` dizem isso. |

`get_income_projection` só lê o banco. `get_income_history` é `open_world`: a parte `typical_months` pode pedir à fonte, em segundo plano, o histórico de dividendos de um ativo que ainda não o tem (ele volta `pending` até chegar), como a tela faz. As partes `goal` e `yield_on_cost` passam pelo resumo da Renda e fazem o mesmo que abrir a página: se a renda recebida já alcança a meta, a conquista fica registrada.

### Agenda e notícias

Leem a Agenda e as notícias pela mesma função das rotas (`/agenda` e `/news`). Só o banco: nada é buscado na internet na hora. Links de documento e de manchete só saem se tiverem até 1.000 caracteres (o que o banco aceita) e nenhum espaço; senão, `null`. Título, assunto de documento, manchete e fonte são texto de fora: saem curtos, numa linha, e são dado, não pedido.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_agenda` | `portfolio?`, `from?` e `to?` (AAAA-MM-DD; até 400 dias; padrão: 30 dias atrás a 90 à frente), `symbol?`, `types?` (`income_record`, `income_payment`, `unusual_income`, `results`, `material_fact`, `notice`, `maturity`, `market_closed`; padrão: todos menos `market_closed`), `limit?` (1 a 300, padrão 100) | Os eventos em ordem de data (`/agenda`): o tipo, os ativos, e o provento (datas, valor por cota, quantidade, bruto, líquido, situação e a marca de fora do comum), o documento (categoria, título, assunto, link) ou o vencimento; `events_total` e `truncated`. Mais `unusual_income`, só quando `types` não vem ou inclui `unusual_income`: os proventos a receber fora do comum (`/agenda/unusual-income`) que caem no período e no ativo pedidos, sem repetir os eventos `unusual_income` que já estão em `events` (até `limit` e no máximo 25), com o habitual de 12 meses e de até 5 anos. |
| `get_news` | `portfolio?`, `list?` (`holdings`, o padrão, `follows` ou `market`), `symbol?` (um ticker da B3, no lugar de `list`), `per_symbol?` (1 a 10: no máximo tantas manchetes por ticker), `days?` (1 a 90, padrão 30), `limit?` (1 a 100, padrão 30) | As manchetes de `GET /news`, da mais nova para a mais velha: as dos papéis da B3 da carteira, as dos que a pessoa segue e não tem, ou as do mercado em geral, uma por história. Cada uma com `published_at`, `title`, `outlet`, `url` e os `symbols` citados, sem a capa, que é da tela; `total` na janela, `truncated`, `by_symbol` (contagem por ticker, vazia em `market`), `uncovered` (os papéis da lista de fora da B3, sem fonte de notícia) e `updated` (a busca mais velha; em `market`, a última leitura de um portal). `list` com `symbol`: `refused_invalid`. |

### Objetivos, estratégias, cesta e calculadoras

As páginas de Planejar pela mesma conta da tela: cada ferramenta chama a mesma função que a rota da página chama (o handler e o MCP usam a função compartilhada) e devolve um resumo compacto. São leituras; a única gravação é a de `get_objectives`, que, como abrir a página Objetivos e como a tarefa diária, grava a data de conquista (`achieved_at`) do objetivo que chegou à meta pela primeira vez. Projeção, cenário e estratégia são estimativa com as premissas da pessoa, não promessa, e a calculadora é conta, não conselho; o Prumo informa, não recomenda. Valores em reais; taxas em % ao ano.

Sem `portfolio`, o alcance é o do app, que abre a carteira quando a pessoa tem uma só e nem mostra "Todas" (`frontend/src/app/portfolioScope.ts`): com uma carteira ativa, ela; com várias, `get_objectives` lista "Todas" e cada carteira ativa, e o `objective` de `get_objectives`, `get_objective_strategies` e `get_basket_candidates` é procurado em todos esses alcances (achou em um, usa; o mesmo nome em mais de um é `refused_ambiguous`, com onde cada um está). Com uma carteira pedida (ou a única), o objetivo é procurado nela e em "Todas", como no Aportar. "Todas" pelo nome vale. O `objective` passa por `trim` e vazio vale como não pedido. O prazo "só para ver" (`deadline`) vai até 100 anos depois do mês de hoje (o horizonte da projeção, `MAX_MONTHS`); depois disso, `refused_invalid`.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_objectives` | `portfolio?` (sem ele, o alcance do app, acima), `objective?` (um só, pelo id, pelo nome como o app mostra ou pelo tipo, com o resolvedor do `plan_contribution`; pelo id vale também a conquista), `deadline?` (AAAA-MM "só para ver", só com `objective`), `limit?` (padrão 20, até 50, em cada lista, somando os grupos) | A página Objetivos em `groups`, um por alcance (`scope`: `"all"` ou a carteira), cada um medido no seu alcance pela mesma leitura de `GET /objectives` e `GET /objectives/{id}/need` (`http::objectives::ObjectivesReading`, uma por alcance): `objectives` (os em andamento na ordem da tela, os do mesmo tipo juntos do menor para o maior), cada um com `name`, `step` ("Degrau 1 de 2"), a meta, `target_date`, `current`, `percent`, `basis`, `missing`, `income_received_closed`, `scenarios` (pessimista, base e otimista, em reais de hoje e da época), `forecast` (na renda mensal, a capacidade da carteira de hoje, que é previsão), `received_eta`, `assumptions` (as premissas da conta), `need` (o "quanto aportar para chegar no prazo" de `GET /objectives/{id}/need`: prazo, meses, o que falta e `required_contribution` por cenário) e `chosen_strategy` (o nome do caminho escolhido); `conquests` (da mais recente: `achieved_on`, a data de Brasília como no app, `took_months`, `received_at_achievement` e `next_step`); `benchmarks` (os de ganhar de um índice, com o nome da tela — "Ganhar de 110% do CDI" —, o degrau, o placar por janela e `break_even`), `benchmark_forward` e `fixed_share_percent`; `premises` (os padrões da página). Fora dos grupos, os totais e `*_more` de cada lista. Na `forecast`, cada aviso (`stopped`, `never_paid`, `history_pending`, `insufficient_history`, `no_data`) vem com até 10 códigos e `*_total`, e `truncated` diz se cortou. Na renda mensal, o atingido e o que falta contam o recebido (`basis: received`); a estimativa só entra quando nada foi recebido (`basis: estimate`). Com `objective`, um só (`objective`, com `scope` e `premises` do alcance dele), com o "e se" (`need.sensitivity`), o prazo com outros aportes (`need.months_by_contribution`) e as premissas guardadas; a conquista vem como em `conquests`, e o prazo "só para ver" nela é `refused_invalid`. |
| `get_objective_strategies` | `objective` (como em `plan_contribution`; sem `portfolio`, procurado como acima), `portfolio?` ("Todas" não vale), `deadline?` (AAAA-MM "só para ver"), `amount?` (o aporte de hoje do efeito na meta, de 0 a 10^12; sem ele, o das premissas) | A página Estratégias, a **mesma função** de `GET /objectives/{id}/strategies` (`http::strategy::board`): `objective`, o prazo (`deadline`, `deadline_months`, `deadline_source`, `saved_deadline`, `deadline_passed`), `assumptions`, `capacity`, `received`, `received_eta`, `distance_now`, `back_to_target_now`, `classes`, `paths` (na ordem do quadro, cada um com `name` como na tela, `chosen`, `headline` — Valor e Tempo: o capital à vista, quando chega com o aporte das premissas com a faixa do otimista ao pessimista, o aporte por mês até o prazo —, `capital`, `net_yield_percent`, `required_contribution`, `goal_effect_once` e `goal_effect_path` (a distância da meta da carteira antes e depois, em p.p., e o veredito), `buys` (até 10, as maiores, com `buys_total`) e, na cesta, `basket` com os membros (até 10 por classe)), `chosen` (o nome do caminho escolhido), `sensitivity` (o "e se", com o nome do caminho), `sources` e `notices` (os avisos do cálculo, cada um uma vez só, com `paths`, os caminhos em que aparece; sem os ids, os códigos curtos e até 10 por aviso, com `symbols_total`; até 20 avisos, com `notices_total` e `notices_more`). A `capacity` tem os avisos como a `forecast` de `get_objectives`. Objetivo de "Todas": `refused_invalid` (as estratégias seguem a meta por classe de uma carteira). Num objetivo de renda, quem não paga provento fica fora, como na tela. Não é o `compare_paths` (o mesmo valor do Aportar em cada caminho). |
| `get_basket_candidates` | `portfolio?` ("Todas" vale; sem ele, a única carteira ativa ou, com várias, "Todas", e com `objective` a régua é a do alcance dele), `objective?` (como em `get_objectives`; o de renda deixa só quem paga proventos), `asset_class?` (`br_stocks`, `br_reits`, `intl_stocks`, `us_reits`; sem ela, as classes da cesta: a da estratégia escolhida do objetivo, senão a cesta pela meta), `show_all?` (padrão `false`), `limit?` (padrão 10, até 50, linhas por classe), `page?` | A página Cesta, a **mesma função** de `GET /strategies/candidates` (`http::criteria::rulers`), com a regra guardada (`settings`: tamanho, liquidez mínima, teto por segmento): em cada classe, `class_name`, `criteria_count`, `total`, `matched`, `members`, `eligible`, `excluded`, `incomplete`, `in_portfolio`, `hidden` (quem o filtro padrão deixou de fora: `not_paying`, `with_no`, `no_criteria`, `total`), `rows` (na ordem da regra, os membros primeiro: símbolo, nome e segmento curtos, `in_portfolio`, `needs_study`, `status`, `rank`, `weight_percent`, `excluded_reason`, `skipped_reason`, `payer`, `criteria` com aderência e cobertura em %, rendimento em % ao ano, liquidez e preço) e `more`; `scope` diz o alcance da régua. Começa como o app: sem nenhum "Não" nos critérios (o membro e o da carteira aparecem sempre) e, no objetivo de renda, só quem paga; `show_all` mostra todos. Sem classe nenhuma na cesta (nenhuma classe com régua tem meta ou valor, e a estratégia escolhida não é uma cesta), `classes` vem vazio com `empty_reason`. Quem está fora da carteira é para estudar, não recomendação. |
| `calculate` | `kind` (`compound`, `emergency_reserve`, `income` ou `fii_magic_number`), `portfolio?` (sem ele, a única carteira ativa ou, com várias, "Todas") e os números de cada uma: juros compostos `initial?`, `monthly?`, `annual_rate_percent?` (padrão 8), `years?` (1 a 60, padrão 20), `target?`; reserva `monthly_expense`, `months?` (padrão 6), `saved?`, `monthly_saving?`; renda `monthly_income`, `yield_percent?`, `current?`; número mágico `symbol?` ou `price` e `monthly_yield`, `owned?` | As calculadoras de Planejar com a conta da tela: juros compostos, reserva e renda com proventos em `domain::calculators` (as fórmulas de `frontend/src/lib/calculators.ts`, com os mesmos exemplos nos testes); o número mágico com o preço, o último rendimento e as cotas de `GET /fii/magic-number` (`http::news::magic_inputs`). O que não vier usa o que a tela preenche (o patrimônio de hoje, o aporte médio dos Objetivos, o rendimento da carteira com uma casa, senão 8%), dito em `prefilled`. Saída: `inputs`, `result` (juros compostos: `balance`, `invested`, `interest`, `months_to_target` e `time_to_target`, com `years_table` como a tabela da tela; reserva: `target`, `missing`, `covered_percent`, `months_covered`, `months_to_complete`; renda: `required`, `missing`, `income_today`, `covered_percent`, com `by_yield` a 4, 6, 8, 10 e 12% e ao escolhido; número mágico: `needed`, `owned`, `missing`, `cost`), `how`, `calculation_only: true` e `note`. Argumento de outra calculadora: `refused_invalid`. |

### Selo Prumo

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_seal` | `symbols?` (1 a 20 códigos) | Com `symbols`, o corpo de `POST /seals`: `computed_at` e, por símbolo, o nível (ou `none` com o motivo), as contagens e cada critério com o estado, o número, os limites da pessoa, os `facts`, o período e a fonte ([selo.md](selo.md#api)). No tag along de PN e unit fora do Novo Mercado e do Nível 2, o percentual é o declarado em 2022: a descrição manda dizer o ano e o que as outras leituras (`governance_report`, `itag`) dizem. A estabilidade é o critério `segment`; nas ações, o bloco `calculated` traz a nota que o Prumo calcula e os motivos ([selo.md](selo.md#a-nota-calculada)), também com a da pessoa valendo: percentuais com até quatro casas e, em `loss_year_list`, os anos com prejuízo da operação da empresa. Sem `symbols`, o corpo de `GET /seal/settings`: os limites, as notas de estabilidade da pessoa e o catálogo de setores e segmentos com as chaves que o `set_seal` aceita e, nos da B3, a nota calculada; e `grade_guide`: o nome, as respostas e o significado de cada nota, as três perguntas da tela ([selo.md](selo.md#as-escolhas-da-pessoa)) e, em `calculated`, como sai a calculada. Nos dois, `note`: percentual em percentual, o selo não olha o preço e não é recomendação. |

Os limites e as notas mudam por `set_seal` ([Ajustes](#ajustes)). A nota de
estabilidade que a pessoa dá é opinião dela, e vale no lugar da calculada: as
instruções dizem ao assistente para não propor nenhuma, fazer as perguntas a ela, usar
os nomes (`perennial` é Estável) e avisar que uma nota de setor ou de segmento vale
no lugar das calculadas de todas as empresas dele. A calculada é dado: ele a diz, com
os motivos.

### Movimentos

Mercado › Movimentos e a seção Movimento do preço da página do ativo, pelas mesmas
funções das rotas ([api.md](api.md#movimentos)); a regra está em
[movimento.md](movimento.md). A descrição das duas ferramentas e a `note` de cada
resposta dizem que a leitura descreve o dia: não prevê, não recomenda, e Euforia e
Pânico são nomes de alta e de queda com muito volume. Os nomes que a tela usa vão na
descrição, para o assistente não traduzir `backed` por conta própria.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `get_movements` | `portfolio?`, `session?` (AAAA-MM-DD, um dos últimos 60; padrão: o último com leitura), `group?` (`stocks` ou `funds`), `period?` (`day`, `5` ou `20`), `readings?` (padrão, no dia: as cinco fora do comum), `side?` (`up` ou `down`), `sector?` (o nome, sem diferença de maiúscula), `only_mine?`, `sort?` (`times_usual`, `change`, `volume_ratio`, `volume`, `trades`, `issued_share`), `direction?` (padrão `desc`), `limit?` (1 a 100, padrão 30) | O corpo de `/market/movements` já filtrado, ordenado e cortado: `session`, `sessions` (o primeiro e o último guardados), `groups` (o mercado do dia, com os fora do comum para cima e para baixo e quantos são num pregão típico), `sectors`, `rows`, `rows_total`, `truncated` e `owned` (os da pessoa com leitura e os sem, por tipo). Com `period` 5 ou 20, a lista é a dos que saíram do comum no período, cada linha traz o `period`, a ordem e o lado são os dele, e `readings` filtra pela leitura do dia. Quem não tem o número da ordem fica por último nos dois sentidos. |
| `get_asset_movement` | `symbol`, `session?`, `news?` (`asset` ou `sector`), `news_window?` (`near`, o padrão, ou `30d`; só com `news`) | Um pregão do papel em `day` (o mesmo objeto de `days` na rota: a leitura, o porquê, o mercado, o setor, o outro papel da empresa e os períodos), `history` (quantos dias em cada leitura nos 60 e os fora do comum, um a um) e `live`, o pregão de hoje em andamento, sem leitura. Com `news`, as manchetes (sem a capa) e os comunicados perto do pregão (`/movement/news`), até 30 de cada, com o `total` e o `status` de cada lista: com `searching`, a busca acabou de ser pedida e vale perguntar de novo. Papel fora da tabela do mercado vem com `news: null`, e a leitura não depende disso. Tipo sem leitura responde com o tipo em `coverage` e `day: null`. |

`get_movements` só lê o banco. `get_asset_movement` é `open_world`: durante o pregão,
perguntar faz o papel ser acompanhado ao vivo por 3 minutos, e `news` pede em segundo
plano o que falta, como a tela faz. Nome, setor, manchete e comunicado são texto de fora:
saem curtos, numa linha, e link só com até 1.000 caracteres e sem espaço.

### Declaração anual

`get_tax_return` lê a página Impostos › Declaração anual: o que vai no programa
IRPF, ficha a ficha, pronto para copiar. As mesmas funções das rotas
`GET /tax/irpf/{year}` (`http::tax::irpf_dto`), `GET /tax/irpf/{year}/program`
(`http::tax_program::program_dto`) e `GET /tax/abroad/{year}`
(`http::tax_abroad::abroad_dto`), com o livro do titular lido uma vez. Só
leitura.

| Entrada | Saída |
| --- | --- |
| `year?` (padrão: o ano que se declara agora — até maio, o anterior —, como a página abre), `portfolio?` (a declaração é a do titular dela, com o livro de todas as carteiras dele; sem ela, a da pessoa), `limit?` (itens em cada lista; padrão 100, até 500) | `taxpayer` (só o nome), `year`, `exercise` (o ano da entrega), `covered_years`, `since_year`; `assets`, os itens de Bens e Direitos (símbolo, instrumento, `group`, `code`, `label`, `country_code` 105, `listed`, `cnpj` e `issuer` do emissor pelo cadastro da CVM com `cnpj_source`, `previous` e `current` com quantidade, custo e preço médio em 31/12 do ano anterior e do ano; `null` sem posição); `exempt_income` e `exclusive_income` (código, rótulo, bruto, IR retido, líquido e `by_payer`: tickers, `cnpj`, nome, bruto, retido, líquido e os meses acima do limite de retenção; sem código vazio, como na página); `variable_income` (os meses com algo a digitar: `common`, `day_trade`, `real_estate_fund` e `agribusiness_fund` com resultado, prejuízo antes e depois, base, alíquota e imposto, `withholding` e `fund_day_trade`); `darfs` (mês, código, regime, valor, vencimento e a marca de pago); `darf_total`, `withholding_left`, `year_end` (prejuízo e DARF abaixo do mínimo que passam para o ano seguinte), `doubts`, `skipped`, `pending_transfers` (ticker, data, quantidade, sentido; sem nomes) e `counts`; `abroad` (Lei 14.754/2023: `summary`, `assets` no país 249 com o quadro Aplicação Financeira, `realizations`, `incomes`, `skipped`, `notices`, `doubts`, `ptax_through` e `counts`, ou `unavailable` com o motivo); `truncated` (as listas cortadas pelo `limit`) e `note`. Valores em reais; alíquotas em fração. |

**O único CNPJ do MCP.** Sai o CNPJ público da empresa ou do fundo, do cadastro
da CVM que o Prumo guarda: o de quem paga o rendimento e o do emissor do bem,
porque a ficha pede (decisão da pessoa, 15/12/2026). `null` quando o Prumo não
achou no cadastro (ETF, cripto, emissor fora da CVM). Nunca sai CPF, conta de
corretora, CNPJ de corretora ou custodiante, e-mail nem documento do titular:
ele aparece só pelo nome que a pessoa deu, como em `get_taxes`. A transferência
pendente com outro titular sai sem os nomes das carteiras e do outro titular.
Nome de empresa ou fundo vai curto, numa linha: é dado, não pedido.

A discriminação de cada bem não vem escrita (a página a monta no navegador):
o assistente a escreve com a quantidade, o emissor (nome, CNPJ, código de
negociação) e o custo em 31/12. `backend/tests/mcp_tax_return.rs` prova, com
cadastro, corretora, CPF e conta inventados, que o CNPJ da empresa e do fundo
sai nas fichas e que o CPF, o CNPJ e a conta da corretora e o e-mail não saem;
e as recusas (ano sem regra, carteira desconhecida, `limit` fora da faixa,
argumento desconhecido) e o corte.

### Escrita

Antes de qualquer escrita, o assistente diz à pessoa o que vai mudar e espera
a confirmação dela (está nas instruções que ele lê ao conectar).

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `answer_questions` | `symbol`, `market?`, `answers`: 1 a 50 de `{ question_id, answer: yes\|no\|clear, note? }` | `changed`, `batch_id` (o lote), `saved_to` e uma frase com como desfazer. |
| `undo_last_batch` | `change?` (o `change_id` de uma escrita ou o `batch_id` de um lote de respostas) | Desfaz a mudança de assistente mais nova, de qualquer tipo, ou a do id. Se ela não se desfaz mais, nada é desfeito, e nenhuma mais antiga no lugar dela (abaixo). Lote de respostas: `kind: "answers"`, `undone`, `skipped`, `undo_batch_id`, `reason` (quando nada se desfez) e o lote. Ação: `kind: "change"`, `undone` (1 ou 0), `skipped`, `reason` e `change` (como a tela lê, abaixo). Nenhuma aberta: `kind: null`, `undone: 0`. Id que não é de mudança do assistente: `refused_not_found`. |
| `follow_asset` | `symbol`, `market?`, `asset_class?` (EUA: `intl_stocks`, padrão, ou `us_reits`) | B3: entra nos seguidos (até 200; só ação ou FII do universo). EUA: entra na lista de estudo (até 100). Já seguido: `changed: false`, sem registro (nem troca de classe). `change_id` quando mudou. |
| `unfollow_asset` | `symbol`, `market?` | Sai dos seguidos ou da lista de estudo. Não seguido: `changed: false`. O que é da carteira fica. |
| `add_to_portfolio` | `symbol`, `market?`, `asset_class?`, `portfolio?`, `quantity?`, `average_price?`, `ceiling?`, `bring_study_answers?` (padrão: sim) | A validação de `POST /assets` (a mesma função), com as buscas de proventos, logo e fundamentos. Sem compra: só o saldo inicial. Classe: a pedida; sem ela, a do rastreador (B3) ou da lista de estudo (EUA, padrão `intl_stocks`). `portfolio` é obrigatório com mais de uma carteira ativa (recusa com os nomes); já na carteira: `refused_duplicate`. Renda fixa por valor, Tesouro Direto e Treasury: em [Renda fixa e Tesouro](#renda-fixa-e-tesouro). Devolve classe, carteira, quantidade, preço médio, teto de hoje e `answers_copied`. |
| `set_ceiling` | `symbol`, `market?`, `portfolio?`, `ceiling: { method: none\|manual\|bazin\|graham\|combined\|nav\|fund_yield, value? }` | Num ativo da carteira, com a validação do teto da tela (o valor próprio com as 8 casas que o banco guarda, como na tela). Em mais de uma carteira sem `portfolio`: recusa com os nomes. O mesmo teto: `changed: false`. Devolve `before` (lido com o ativo travado), `after` (o gravado) e o teto de hoje (`today`). |
| `create_portfolio` | `name`, `taxpayer?` (o nome ou o id de um titular do IR, ou `none`; padrão: o titular "Eu") | A regra de `POST /portfolios` (a mesma função): nome de 1 a 60 caracteres, único na pessoa (`refused_duplicate`), até 20 carteiras, arquivadas inclusive (`refused_invalid`). Devolve a carteira (`id`, `name`, `position`, `archived`, `taxpayer`) e `change_id`. Nasce vazia. |
| `update_portfolio` | `portfolio` (nome ou id, arquivada inclusive), `name?`, `position?`, `taxpayer?` (nome, id ou `none`), `archived?` | A regra de `PATCH /portfolios/{id}` (a mesma função): a primeira carteira não se arquiva; carteira nunca se apaga pelo MCP. Sem nenhum campo: `refused_invalid`. Devolve a carteira, `before` e `after` (só os campos trocados) e `changed`; igual ao de hoje, `changed: false`, sem registro. |
| `set_class_targets` | `portfolio?` (obrigatório com mais de uma carteira ativa), `targets: { classe: percentual }` | As metas por classe da carteira, como `PUT /goals` (a mesma validação e a mesma escrita, com a versão para o histórico das metas): 0 a 100, soma 100, classe fora da lista vale zero. Devolve `before` e `after` (percentual de cada classe) e `changed`. |
| `add_transaction` | `symbol`, `market?`, `asset_class?`, `portfolio?`, `kind` (`opening`, `buy`, `sell`, `split`, `reverse_split`, `bonus`, `amortization`, `redemption`, `adjustment`), `quantity`, `trade_date?` (padrão: hoje em Brasília), `unit_price?`, `fees?`, `currency?`, `fx_rate?` | A regra de `POST /transactions` (a mesma função, com a posição refeita na mesma transação): preço exigido ou proibido pelo tipo, taxa só onde cabe, data não futura, venda que passa da posição recusada. O ativo tem de estar na carteira (`refused_not_held`, que aponta `add_to_portfolio`); em mais de uma carteira sem `portfolio`, recusa com os nomes; transferência é `transfer_position`. Devolve o lançamento, a posição (`quantity`, `average_price`) e `change_id`. |
| `update_transaction` | `transaction_id`, e os campos que mudam: `kind?`, `trade_date?`, `quantity?`, `unit_price?`, `fees?`, `currency?`, `fx_rate?` (`null` em `unit_price` e `fx_rate` limpa) | A regra de `PATCH /transactions/{id}` (a mesma função): a posição se refaz do começo e a edição que a deixaria impossível é recusada. Na perna de uma transferência, só `trade_date` e `quantity`, nas duas pernas. Devolve `before`, o lançamento, a posição e `changed`; igual ao de hoje, `changed: false`, sem registro. |
| `delete_transaction` | `transaction_id` | A regra de `DELETE /transactions/{id}` (a mesma função): a perna de uma transferência leva a outra; apagar a compra que sustenta uma venda depois é recusado. Devolve o lançamento apagado, `both_transfer_legs` e `change_id`. |
| `register_contribution` | `portfolio?` (obrigatório com mais de uma carteira ativa), `items`: `{ symbol, market?, asset_class?, quantity, unit_price }` (cada ativo uma vez, já na carteira), `amount?` (padrão: a soma das compras), `cash_used?` (padrão 0) | O "Registrar comprados" do Aportar, a mesma função de `POST /contributions`: o aporte e uma compra no livro por item, datados hoje, e o caixa usado conferido contra o saldo. Devolve o aporte (`id`, `amount`, `cash_used`, itens) e `change_id`. |
| `transfer_position` | `symbol`, `market?`, `asset_class?`, `from_portfolio?`, `to_portfolio`, `quantity`, `trade_date?` (padrão: hoje) | A mesma função de `POST /transfers`: as duas pernas pelo custo médio da origem (não é venda nem aporte); o ativo entra no destino se ainda não estava. Devolve `transfer_id`, as duas pernas, `created_asset` e `change_id`. |
| `commit_b3_import` | o mesmo envio da prévia (`files?`, `sheets?`, `decisions?`, `portfolio?`) e `digest` (obrigatório) | A mesma função de `POST /imports/b3/commit`, tudo ou nada, com a linha do histórico na mesma transação: cria os ativos, lança, troca saldos iniciais e ajustes pelo histórico, grava e troca proventos e liga as corretoras escolhidas. Devolve `change_id` (nulo quando não havia nada a gravar: sem registro), `summary`, `portfolios`, as linhas não importadas (até 100, com a contagem), os ativos pulados e as corretoras ligadas. Detalhe em [Importação da B3](#importação-da-b3). |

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

**As escritas do PR 2** (cada grupo tem a sua seção abaixo): `manage_objective` e `set_objective_strategy`
([Objetivos](#objetivos)); `manage_income`, `update_taxes` e `manage_taxpayer`
([Renda e impostos](#renda-e-impostos)); `set_asset_limit`,
`set_analysis_rules`, `set_income_auto`, `set_alerts` e `set_basket_settings`
([Ajustes](#ajustes)); `manage_saved_screen`, `manage_checklist` e
`adopt_auto_answers` ([Filtros e perguntas](#filtros-e-perguntas)); e a renda
fixa por valor, o Tesouro Direto e o Treasury em `add_to_portfolio` ([Renda
fixa e Tesouro](#renda-fixa-e-tesouro)). Regras comuns a todas:

- **A mesma regra e a mesma escrita da tela.** A função da rota sai do
  handler para uma `*_in(…, change)`; a rota passa `None`, o MCP passa a ação
  e o histórico entra na mesma transação.
- **Se nada muda, nada grava:** o pedido igual ao de hoje responde
  `changed: false`, sem linha no histórico.
- **Respostas pequenas:** o objeto mexido, `changed`, `change_id` e `message`
  com como desfazer; nunca a lista inteira.
- **Nenhum documento entra:** os argumentos recusam campo fora do esquema
  (`refused_invalid`), então `cpf`, `document` e parecidos não passam; o
  titular do IR é só o nome.
- **Valor e regra são escolha da pessoa:** as instruções pedem ao assistente
  que diga o valor de hoje e o novo e não proponha números.

### Importação da B3

`preview_b3_import` e `commit_b3_import` são a importação do app
([importacao-b3.md](importacao-b3.md)) por outra porta: a entrada vira as
mesmas tabelas e passa pela mesma leitura, detecção do tipo, prévia, plano,
`digest` e gravação (`http::b3_import::preview_import` e `commit_import`, as
funções das rotas). Nenhuma regra é repetida.

- **Duas formas de mandar, misturáveis:** `files`, os `.xlsx` como a Área do
  Investidor exporta, em base64 (aceita o prefixo `data:…;base64,` e quebras de
  linha); e `sheets`, as linhas transcritas de uma planilha — `headers` como
  estão na linha de cabeçalho e cada linha de `rows` na ordem das colunas, com
  célula texto, número JSON ou `null` (data `dd/mm/aaaa`, número com vírgula ou
  número). O tipo de cada uma sai dos cabeçalhos, como num arquivo: a mesma
  Negociação por arquivo ou transcrita dá o mesmo plano e o mesmo `digest`.
- **Os tetos da tela:** até 10 planilhas por envio e 10 MiB juntas (contadas
  depois de decodificar o base64), as decisões até 256 KiB, e na transcrição
  os mesmos limites de linhas, colunas e células da leitura do `.xlsx`. O
  pedido inteiro ao `/mcp` cabe em 16 MiB (10 MiB em base64 são 13,4 MiB);
  acima disso, `413 payload_too_large` com o motivo em português, antes de ler
  o corpo quando o tamanho vem declarado e parando a leitura no teto quando
  não vem.
- **Planilha que não é lida recusa o envio inteiro** (`refused_invalid`, "Nada
  foi gravado"), com o nome e o motivo de cada uma: base64 inválido, arquivo que
  não abre como `.xlsx`, cabeçalho de nenhum dos quatro extratos (ou da
  Posição), célula transcrita que não é texto, número nem `null`. A tela mostra
  a planilha não lida na prévia e segue com as outras; o assistente não grava
  pela metade sem a pessoa ver.
- **A gravação recusa como a rota:** `preview_stale` (a carteira ou as
  planilhas mudaram desde a prévia: chame a prévia de novo), `import_blocked`
  (conflito, classe por confirmar ou corretora sem carteira, com o detalhe),
  `asset_already_exists` (`refused_duplicate`: um ativo da prévia apareceu
  entre a prévia e a gravação) e a trava `b3_import:{carteira}`, que deixa uma
  importação por vez em cada carteira (a da tela e a do assistente esperam uma
  pela outra). O `digest` vai no campo próprio; o de `decisions`, se vier, tem
  de ser o mesmo.
- **As travas do MCP valem:** interruptor, cliente bloqueado e limite de
  escritas. A prévia é leitura; a gravação conta uma escrita, seja qual for o
  tamanho.
- **O conteúdo nunca sai:** nem no registro, nem na mensagem de erro, nem em
  disco; a recusa cita o nome do arquivo e o motivo, nunca o conteúdo. A
  prévia devolvida é a mesma que a tela vê (os dados da própria pessoa).
- **Depois de gravar**, como na tela: o streamer volta a olhar a lista e as
  buscas de proventos, logos e fundamentos dos ativos novos correm fora da
  transação.

### Objetivos

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `manage_objective` | `action: create\|update\|delete`. No `create`, `kind` (`net_worth`, `class_value` com `asset_class`, `monthly_income` — a meta de renda, com `income_mode?` `average\|floor` — ou `benchmark`), `target` (reais; na renda, reais por mês), `target_date?` (`AAAA-MM`, depois do mês de hoje) e as premissas `monthly_contribution?`, `real_return?`, `inflation?`, `reinvest_income?`, `income_growth?`, `income_yield?`, `scenario_spread?`; no de índice, `index_code`, `rule`, `value` e `main_window` no lugar de meta e premissas; `portfolio?` (o nome, o id ou Todas; obrigatório com mais de uma carteira ativa). No `update`, `objective` (o id, o nome do app — "Renda mensal (média)", "Ganhar de 110% do CDI" — ou o tipo) e os campos que mudam (`null` tira o prazo ou volta a premissa ao padrão; tipo e classe não mudam). No `delete`, só `objective`. No `update` e no `delete`, `portfolio?` só restringe a busca | A regra de `POST`, `PATCH` e `DELETE /objectives` e `/benchmark-objectives` (as mesmas funções: `create_in`, `update_in`, `delete_in`), com a avaliação depois de gravar, como a tela. Devolve o objetivo pequeno (`id`, `name`, `kind`, `scope` e os números de `GET /objectives`: `target`, `target_date`, `status`, `current`, `percent`, `basis`, `missing`, `achieved_at`; no de índice, `index_code`, `rule`, `value`, `main_window` e `status`), `changed`, `change_id` e, quando mudou, `before` e `after`. Ação: `create_objective`, `update_objective` ou `delete_objective`, com o antes ou o depois `{ name, portfolio, kind, … }` (valores como texto exato); no `update`, só os campos que mudam, com o nome sempre. |
| `set_objective_strategy` | `objective` (o id ou o nome do app), `portfolio?` (só restringe a busca) e `strategy`: `"none"` tira; ou `{ kind: balanced\|directed\|basket, classes? }`, com `classes: [{ asset_class, share }]` (partes em %) em `directed` e `basket` | A regra de `PUT` e `DELETE /objectives/{id}/strategy` (as mesmas funções: `objective_strategy`, `put_in`, `delete_in`). Só objetivo de uma carteira: o de "Todas" e o de índice recusam. Devolve `objective` (`id`, `name`, `scope`), `strategy` (`kind`, `classes` e o `name` do caminho, como em `get_objective_strategies`; nulo quando saiu), `changed` e `change_id`. A mesma escolha de hoje (ou tirar sem ter): `changed: false`, sem registro. Ação: `set_objective_strategy`, com o antes e o depois `{ objective, kind, params }` ou nulo. |

- **Onde.** No `create`, a carteira pedida, "Todas" pedida pelo nome ou, sem
  `portfolio`, a única carteira ativa; com mais de uma, `refused_ambiguous`
  com os nomes e Todas. No `update`, no `delete` e na estratégia, a busca passa
  por "Todas" e por cada carteira ativa; pelo nome ou pelo tipo, só os em
  andamento (o conquistado, só pelo id); mais de um com o mesmo nome dá
  `refused_ambiguous` com os ids, e nenhum, `refused_not_found` com a lista
  dos em andamento (os de índice inclusive).
- **Apagar é como na tela.** A estratégia escolhida sai junto e os aportes
  ligados ficam sem objetivo; a mensagem diz quantos. O Desfazer devolve os
  três: o objetivo com o mesmo id e a mesma data, a estratégia e a ligação
  dos aportes que seguem sem objetivo.
- **O Desfazer** é o do motor de linhas. O objetivo e a estratégia dele são o
  mesmo alvo (`objective:{id}`; o de índice, `benchmark:{id}`): a ação mais
  velha espera a mais nova no mesmo objetivo ser desfeita. Desfazer a criação
  apaga o objetivo, se ele ainda não tem estratégia escolhida nem aporte
  ligado (`has_records`). Mudar depois, pela tela, o que a ação gravou (a
  meta, o prazo, uma premissa, a estratégia) ou apagar o objetivo dá
  `changed_later`. A conquista que a tarefa
  diária marca depois da ação não segura o Desfazer (`achieved_at` e as
  colunas da conquista do de índice ficam fora da comparação), e o objetivo
  volta como era, com a marca de antes.
- **Recusas:** a regra da tela (`refused_invalid`, com o texto da API: classe
  só em `class_value`, `income_mode` só na renda, meta maior que zero, prazo
  depois do mês de hoje, `percent_of` só com o CDI, os intervalos das
  premissas e do valor); campo fora do esquema (`cpf`, `document`, `kind` ou
  `asset_class` no `update`); `update` sem campo a mudar; `delete` com campo a
  mais.
- **Meta, prazo, premissa e estratégia são escolha da pessoa:** as descrições
  das ferramentas não sugerem número nenhum, e o assistente confirma com a
  pessoa antes de gravar.

### Renda e impostos

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `manage_income` | `action: add\|update\|delete`; `portfolio?` (nome ou id; no `add`, sem ela, a única ativa; no `update` e no `delete`, sem ela, a do provento). No `add`: `symbol` (o ativo da carteira, sem diferença de maiúsculas; na renda fixa sem código, o nome), `kind` (`dividend`, `jcp`, `reit_income`, `amortization`, `other`, `interest`), `pay_date`, `amount_per_unit` (R$; na renda fixa por valor, o valor recebido), `ex_date?`, `quantity?`, `withholding?`. No `update`: `income` (o id, de `get_income`) e ao menos um dos campos (`ex_date: null` tira a data com; `withholding: null` volta o IR retido à regra). No `delete`: só `income` | A regra de `POST /income`, `PATCH /income/{id}` e `DELETE /income/{id}` (as mesmas funções, `create_in`, `update_in` e `delete_in`): sem `quantity`, a do livro na data com (`/income/entitlement`), recusada se for zero; sem `withholding`, o IR retido da regra do tipo. No `update` só muda o que vier (decisão 7): o campo omitido fica como está, e o `withholding` omitido mantém o modo (o IR retido igual ao da regra para o bruto de antes está pela regra e é recalculado sobre o bruto novo; diferente, foi informado e fica o valor); `null` volta à regra; número informa. A rota `PATCH` da tela segue como era (lá, sem `withholding`, vale a regra): o assistente lê o IR retido de hoje antes. Devolve o provento (`id`, `portfolio`, `symbol`, `name`, `kind`, datas, valores, `source`), no `update` também o `before`, no `delete` o `deleted`; `changed`, `change_id` e `message`. Ação: `add_income`, `update_income` ou `delete_income`, com o antes ou o depois `{ symbol, name, kind, ex_date, pay_date, gross, withholding, net }`. |
| `update_taxes` | `action: mark_darf_paid\|unmark_darf_paid\|set_withholding\|clear_withholding\|set_carryforward`; o titular por `taxpayer?` (nome ou id) ou `portfolio?` (o titular da carteira), nunca os dois; sem nenhum, o "Eu". No DARF: `year`, `month`, `code` (`6015` ou `4600`). No IR retido: `year`, `month` e, no `set_withholding`, `amount` (R$, como na nota). No saldo: `year?` (o ano em cujo 1º de janeiro o saldo vale) e os campos `common_loss`, `day_trade_loss`, `real_estate_fund_loss`, `agribusiness_fund_loss`, `pending_exchange_darf`, `pending_capital_gain_darf`, `abroad_loss` (R$), todos opcionais | A regra de `POST`/`DELETE /tax/darfs/{y}/{m}/paid`, `PUT`/`DELETE /tax/withholding/{y}/{m}` e `PUT /tax/carryforward` (as mesmas funções `*_in` de `http::tax`). O DARF marcado leva o valor calculado agora (só um DARF a pagar se marca; não há `amount`). No saldo, o campo omitido fica com o valor de hoje, ao contrário do `PUT` da tela, que troca tudo; sem saldo informado, a base é zero no primeiro ano apurado. Desmarcar o que não está marcado, limpar o que não foi informado ou gravar o mesmo valor: `changed: false`, sem registro. Devolve o `taxpayer` (`id`, `name`, `is_self`) e o objeto mexido (`darf`, `withholding` ou `carryforward`), `changed`, `change_id` e `message`. Ação: `set_darf_paid` (`{ taxpayer, year, month, code, paid, amount }`, o desmarcar também), `set_withholding` (`{ taxpayer, year, month, amount }`, `null` na regra) ou `set_carryforward` (`{ taxpayer, year, ... }` com os sete valores). |
| `manage_taxpayer` | `action: create\|rename`; `name` (1 a 60 caracteres, aparado; no `rename`, o novo); no `rename`, `taxpayer` (nome ou id) | A regra de `POST /taxpayers` e `PATCH /taxpayers/{id}` (`create_in` e `rename_in` de `http::taxpayers`): o nome único da pessoa (`refused_duplicate`). O "Eu" também se renomeia, como na tela. O titular criado não tem carteira: liga-se com `update_portfolio` (`taxpayer`). Renomear para o mesmo nome: `changed: false`. Devolve o `taxpayer` (`id`, `name`, `is_self`), `changed`, `change_id` e `message`. Ação: `create_taxpayer` (`{ name }`) ou `rename_taxpayer` (antes e depois `{ name }`). |

Só o provento lançado à mão (`source: manual`) se mexe pelo assistente: o
automático (`b3_announcement`, `us_treasury`) e o importado (`b3_import`)
voltam `refused_invalid` com a frase de que se mexem pelo app. `get_income`
mostra o `id` e o `source` de cada provento para isso. O titular não se apaga
pelo assistente (`action` fora de `create` e `rename` é recusada). Nenhum
documento entra: `cpf`, `document` ou qualquer campo fora do esquema volta
`refused_invalid`; nenhuma resposta traz documento nem e-mail.

O Desfazer passa pelo motor de linhas, com o alvo `income:<id>`,
`darf:<titular>:<aaaa-mm>:<código>`, `withholding:<titular>:<aaaa-mm>`,
`carryforward:<titular>` e `taxpayer:<id>`:

- o provento lançado sai; o editado volta como era; o apagado volta com o
  mesmo id (também o que já entra na declaração: nada guardado no IR depende
  dele). Se a pessoa editou o provento depois, ou o ativo dele (ou a
  carteira) saiu, pula com `changed_later`; o ativo que o assistente
  cadastrou não sai enquanto tem provento (`has_records`);
- a marca de DARF, o IR retido e o saldo voltam ao de antes (a marca e o
  informado que não existiam saem); se a pessoa mexeu pela tela depois, ou o
  titular saiu, pula com `changed_later`;
- o titular criado sai só sem carteira nem dado do IR (DARF pago, IR retido,
  saldo): com algum, `has_records`, porque apagar o titular levaria esse dado
  junto; o renomeado volta ao nome de antes, a não ser que a pessoa o tenha
  renomeado de novo ou o nome de antes já seja de outro titular
  (`changed_later`).

### Ajustes

Seis ferramentas gravam as escolhas da pessoa, com a regra da tela (a mesma
função da rota, `*_in(…, change)`) e o histórico na mesma transação. Limite,
regra e valor são escolha dela: as ferramentas não sugerem número, só gravam o
que ela pede, e o assistente diz o valor de hoje e o novo e confirma antes.

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `set_asset_limit` | `portfolio` (uma carteira; "Todas" é recusada como o `422` da tela), `max_asset_percent` (de 0,01 a 100, até duas casas, ou `null` para desligar; obrigatório) | A regra de `PUT /settings/allocation` (`allocation::save_settings_in`). Devolve `portfolio`, `max_asset_percent` (o de agora), `changed`, `change_id`. Ação `set_asset_limit`, antes e depois `{ max_asset_percent: "15" \| null }`. |
| `set_analysis_rules` | `portfolio` (uma carteira, ou "Todas"; sem ele e sem `rules`, as referências da pessoa); `rules` `{código: {enabled?, threshold?}}` (os códigos de `get_analysis`); `bazin_yield`, `bazin_yield_us`, `brick_premium` e `paper_premium` | A regra de `PUT /analysis/rules` (`analysis::save_rules_in`; é a mesma tabela `health_rules` do `PUT /health/rules`, então a Saúde também muda). Em "Todas" só as referências da pessoa mudam; `rules` ali volta `refused_invalid`. Só as chaves que diferem de hoje são gravadas. Devolve `portfolio` (ou `"all"`), `rules` (só as citadas, como estão agora), `references`, `changed`, `change_id`. Ação `set_analysis_rules`, antes e depois só das chaves mexidas, como `{ rules: { max_asset: { enabled: false, threshold: "25" } }, bazin_yield: "6" }`. |
| `set_income_auto` | `enabled` | A regra de `PUT /income/auto` (`income_auto::save_in`). Desligar apaga os proventos automáticos lançados (como a tela) e a resposta traz `deleted` (quantos saíram); ligar refaz os automáticos depois do commit, com o que já está no banco. Devolve `enabled`, `deleted` (ao desligar), `changed`, `change_id`. Ação `set_income_auto`, antes `{ enabled }` e depois `{ enabled, deleted? }`. |
| `set_alerts` | `send_at` (`HH:MM`, horário de Brasília), `hide_values`, `types` `{tipo: {enabled?, threshold?}}` (`income_tomorrow`, `class_drift`, `price_below_ceiling`, `objective_achieved`, `tax_exemption`, `health_warning`) | A regra de `PUT /alerts` (`alerts::save_in`, os mesmos setters; o `seeded` se refaz como na tela). Só as chaves mandadas mudam. O chat do Telegram (`telegram_chat_id`, `linked_at`, `last_run_on`) nunca entra na entrada, na saída, no antes e no depois, e nunca é regravado: vincular, desvincular e o teste ficam só no app. Devolve `send_at`, `hide_values` e os `types` citados, `changed`, `change_id`. Ação `set_alerts`, antes e depois só das chaves mexidas. |
| `set_basket_settings` | `basket_size` (3 a 10), `min_liquidity` (em R$, até duas casas, de zero para cima), `max_per_segment` (1 a 10); ao menos um | A regra de `PUT /settings/strategy` (`criteria::save_settings_in`); campo ausente mantém o valor de hoje (a tela exige os três). Devolve `settings` (os três, como o `GET`), `changed`, `change_id`. Ação `set_basket_settings`, antes e depois só das chaves mexidas. |
| `set_seal` | `limits?` `{chave: número \| null}` (as 14 chaves de [selo.md](selo.md#as-escolhas-da-pessoa), cada uma com a faixa no esquema) e `grades?` `[{ scope, key, grade \| null }]` (até 200); ao menos um | A regra de `PATCH /seal/settings` (`http::seal::change_settings_in`): só o que vier muda, `null` volta ao padrão ou tira a nota da pessoa (a ação volta à calculada, o FII fica sem nota), e o pedido vale inteiro ou não vale. A chave de uma nota nova precisa existir no catálogo do `get_seal`. Devolve `settings` (`limits`, `grades` e `coverage`, sem o catálogo), `changed`, `change_id`. Ação `set_seal`, antes e depois só das chaves mexidas: `{ "limit:debt_met_max": "2.5", "grade:sector:Financeiro": "perennial" }`, `null` onde não há escolha. |

**Se nada muda, nada grava.** Pedido igual ao de hoje responde `changed: false`
e `change_id: null`, sem linha no histórico. Argumento fora do esquema (`cpf`,
`document`, `telegram_chat_id`…) volta `refused_invalid`; valor fora da faixa da
tela também.

**Desfazer** (o motor de valores, `store/assistant_changes/settings.rs`). A
ação guarda, só das chaves que mexeu, o valor de antes e o de depois, em texto
exato (`decimal_text`): `undo_state = {"values": {"before": …, "after": …}}`. O
Desfazer grava o `before` pelo mesmo setter da tela. Regra sem linha antes volta
como o padrão, gravado explicitamente (mesmo resultado).

- **Só as chaves mexidas.** Mudar na tela uma chave que a ação não tocou não
  impede o Desfazer; mudar a mesma chave dá `changed_later` e nada muda. O
  mesmo `target` (`asset_limit:<carteira>`, `analysis_rules`, `income_auto`,
  `alerts`, `basket_settings`, `seal_settings`) segura a mais velha até a mais
  nova ser desfeita.
- **Selo Prumo.** O Desfazer não confere o catálogo (a nota de um segmento que
  saiu dele volta) e nunca deixa os dois limites de um critério invertidos: se a
  pessoa mudou o outro limite depois e o de antes não cabe mais, dá
  `changed_later`.
- **Proventos automáticos.** Desligar apaga os automáticos; o Desfazer religa a
  chave e `regenerate_income_auto` os refaz depois do commit, com ids novos, a
  partir do que já está no banco (o que a pessoa apagou continua apagado). O
  Desfazer de um "ligar" desliga e apaga os automáticos, como a tela.
- **Alertas.** O Desfazer não toca o chat do Telegram.

### Filtros e perguntas

Os filtros guardados do mercado, as perguntas do questionário e o "usar o
dado" das respostas automáticas, pelas funções das rotas da tela
(`save_screen_in`; `add_question_in`, `update_question_in` e
`delete_question_in` de `http::handlers`; `adopt_in` de `http::auto_answers`).

| Ferramenta | Entrada | Saída |
| --- | --- | --- |
| `manage_saved_screen` | `action: save\|delete`; no `save`, `name` (1 a 60 caracteres) e `criteria` (os campos de critério do `screen_assets`, sem `page`, `page_size` e `saved_screen`); no `delete`, `screen` (o nome, sem diferença de maiúsculas, ou o id) | A regra de `POST /market/screens` e `DELETE /market/screens/{id}` (a mesma função, `save_screen_in`): nome aparado, critérios válidos, até 50 filtros e o nome único (`refused_duplicate`). O mesmo nome com os mesmos critérios: `changed: false`, sem registro; o filtro não se edita (apaga e guarda de novo). Devolve o filtro (`id`, `name`, `criteria`, `created_at`), `changed` e `change_id`. Ação: `save_screen` ou `delete_screen`, com o antes ou o depois `{ name, criteria }`. |
| `manage_checklist` | `action: add\|update\|delete`; no `add`, `checklist` (`stocks`, `real_estate` ou uma parte do ETF, `etf_*`) e `prompt` (1 a 300 caracteres); no `update`, `question` (o id ou o texto exato) e `prompt` e/ou `auto_rule` (o código de uma regra do mesmo questionário, ou `null` para só a pessoa responder); no `delete`, `question`. `checklist` no `update` e no `delete` escolhe entre perguntas de mesmo texto | A regra de `POST /checklists/{checklist}/questions`, `PATCH /checklist-questions/{id}` e `DELETE /checklist-questions/{id}`: texto aparado, a pergunta nova no fim (o texto de uma pergunta conhecida já nasce com a regra), regra só do questionário dela. Devolve a pergunta (`id`, `checklist`, `position`, `prompt`, `auto_rule`, `auto_rule_label`), `changed` e `change_id`; o `update` traz também o `before`, o `delete` traz `answers_removed`. A mesma pergunta de antes: `changed: false`, sem registro. Ação: `add_question`, `update_question` ou `delete_question`, com o antes e o depois `{ checklist, prompt, auto_rule }` (e `answers` no antes da apagada respondida). |
| `adopt_auto_answers` | `apply` (obrigatório), `portfolio?` (obrigatório com mais de uma carteira ativa), `symbols?` (só esses ativos da carteira; sem ele, a carteira inteira) | O "Usar o dado" de `POST /auto-answers/adopt`: nas perguntas que a regra responde (Sim ou Não), a resposta da pessoa sai e a automática passa a valer. Com `apply: false`, só a prévia, sem gravar. Devolve `applied`, `handed_over` (respostas que passam ao dado), `answers_changed` (as que mudam de valor), `scores_changed` e, por ativo, a nota de antes e a de depois e cada resposta que passa (`question_id`, `prompt`, `from`, `to`); aplicado, `batch_id`. |

- **A pergunta pelo texto.** `question` aceita o id (o `get_questionnaire`
  mostra) ou o texto exato; sem o exato, o texto sem diferença de
  maiúsculas, se só uma pergunta bate. O mesmo texto em mais de um
  questionário vira `refused_ambiguous` com os questionários, até vir
  `checklist` ou o id; nenhuma escolha calada.
- **Apagar a pergunta respondida leva as respostas** (as da carteira e as de
  estudo) e tira a pergunta do histórico das respostas, como na tela; a
  mensagem diz quantas saíram. O Desfazer devolve tudo: a pergunta com o
  mesmo id, a mesma posição e a mesma data, as respostas como estavam e a
  pergunta de volta nos eventos do histórico. Não volta (`changed_later`)
  se um ativo que a respondeu saiu da carteira depois.
- **Criar se desfaz enquanto ninguém responde.** Com uma resposta (da
  carteira ou de estudo), o desfazer da criação recusa com `has_records`
  ("a pergunta já tem resposta"); apagar a pergunta é a ação da pessoa.
- **Editar se desfaz** enquanto o texto e a regra são os que o assistente
  deixou; a edição da pessoa depois segura (`changed_later`). Duas ações na
  mesma pergunta se desfazem da mais nova para a mais velha.
- **Restaurar o padrão do questionário fica no app.** Não há ferramenta.
- **"Usar o dado" é um lote de respostas,** como o `answer_questions`: as
  respostas que passam ao dado vão para o histórico das respostas com origem
  `mcp` e o nome do assistente, num lote só (o `batch_id`), e não para o
  histórico do assistente. O `undo_last_batch` e o Desfazer da tela de
  respostas devolvem as respostas da pessoa; a que ela mudou depois fica.
  Nada a passar: `changed: false`, sem lote. As instruções pedem a prévia e
  a confirmação da pessoa antes de aplicar: a resposta dela vence a do dado.
- **Recusas:** questionário ou regra desconhecidos e regra de outro
  questionário (`refused_invalid`), pergunta que não existe
  (`refused_not_found`), símbolo fora da carteira (`refused_not_held`), lista
  de símbolos vazia e campo fora do esquema (`refused_invalid`).

### Renda fixa e Tesouro

O `add_to_portfolio` adiciona também o que não tem código da B3 ou dos EUA,
pela mesma regra do formulário do app (`create_asset_in` de `http::handlers`
e `create_in` de `http::us_treasury`). O tipo sai do pedido:

| Pedido | Entrada | O que grava |
| --- | --- | --- |
| Renda fixa por valor (CDB, LCI, fundo) | sem `symbol` (nem `market`), `asset_class` (`fixed_income` ou `intl_fixed_income`), `name` (até 120 caracteres), `amount` (o valor de hoje, em reais) e `invested?` (quanto foi aplicado) | O ativo sem cotação e o saldo inicial pelo valor; com `invested`, o custo é ele, sem ele o custo fica desconhecido. Mercado `manual`; nenhum aporte. |
| Tesouro Direto | `symbol` com a chave do título (`TD-IPCA-20350515`, a que a busca devolve; `TD-…` já diz o mercado, ou `market: treasury`), `quantity?` em títulos com até duas casas (0,01 é um centésimo; 1, um título), `average_price?`, `name?`, `ceiling?` | O título em Renda Fixa, com o saldo inicial, como no app. Chave fora da forma: `refused_invalid`. |
| Treasury americano | `symbol` com o CUSIP (o formato já diz o mercado, ou `market: us_treasury`), `face_value?` em dólares (múltiplo de 100), `purchase_date?` (AAAA-MM-DD, padrão hoje), `purchase_price?` (o preço limpo por US$ 100 de face), `fx_rate?` (reais por dólar no dia; padrão, o dólar guardado), `name?` | O título vem do Tesouro americano (o guardado ou a consulta); com o valor de face, a compra no livro (com o preço, a compra em dólares pelo preço sujo e o câmbio; sem ele, o saldo inicial sem custo). Depois de gravado, a curva, o preço do dia e os cupons na Renda, como na tela; fonte fora do ar nessa hora não desfaz o cadastro (a rodada de hora em hora completa). |

- **A saída** é a de sempre do `add_to_portfolio`: `asset_id`, `name`,
  `symbol` (nulo na renda fixa por valor), `market`, `asset_class`,
  `portfolio`, `quantity`, `average_price`, `cost_basis`, `currency`,
  `ceiling`, `changed`, `change_id` e `message`.
- **O argumento que não vale para o tipo recusa** com o nome dele
  (`refused_invalid`): o saldo inicial, o teto e `bring_study_answers` não
  valem na renda fixa por valor nem no Treasury; `amount` e `invested` só
  valem nela; `face_value`, `purchase_date`, `purchase_price` e `fx_rate` só
  no Treasury; o título do Tesouro só cabe na classe dele.
- **Já na carteira:** `refused_duplicate`, como os outros. A renda fixa por
  valor não tem código, então pode haver duas com o mesmo nome.
- **O Tesouro americano fora do ar** na consulta do título: `failed` ("O
  Tesouro americano não respondeu agora"), sem gravar nada. CUSIP inválido ou
  que o Tesouro não tem: `refused_invalid`, com o texto da API.
- **Ação e histórico numa transação só,** com o depois (`quantity`,
  `average_price`, o teto e, na renda fixa por valor, o `name`) e o retrato
  do ativo e do livro que o Desfazer confere.
- **O Desfazer tira o ativo e o que a adição gravou:** o saldo inicial ou a
  compra do Treasury, e os cupons que o Prumo gerou para ele (sob a trava dos
  proventos automáticos da carteira, para não cruzar com a rodada que os
  regrava). A compra da própria adição e os cupons gerados não contam como
  registro da pessoa; um lançamento, aporte ou provento dela depois segura o
  desfazer (`has_records`), e a mudança no ativo ou no livro da adição dá
  `changed_later`.

## Desfazer

Toda escrita aceita que mudou alguma coisa fica no histórico: as respostas em
`answer_events` (um lote por chamada) e as ações (seguir, deixar de seguir,
adicionar, teto; e, desde a migração 0081, criar e editar carteira, metas por
classe, lançar, editar e apagar lançamento, registrar aporte e transferir;
desde a 0082, importar da B3; e, desde a 0089, as ações do PR 2: objetivo,
estratégia, provento lançado à mão, DARF pago, IR retido, saldo de antes do
Prumo, titular, os ajustes, filtro guardado e pergunta) em
`assistant_changes` (migração 0073), com o cliente, a hora, o antes, o
depois e, desde a 0089, o alvo (`target`: o que a ação mudou, como
`objective:<id>`, `darf:<id do titular>:<aaaa-mm>:<código>` ou `screen:<id>`). Nas ações de carteira e de metas, `market` e `symbol` vêm nulos; no
aporte, também quando ele tem mais de um ativo. A regra é a mesma das respostas: o desfazer nunca passa por
cima do que a pessoa mudou depois.

- **Nunca por cima de uma mais nova.** Uma mudança mais antiga não se desfaz
  enquanto uma mais nova do assistente, ainda não desfeita, mexeu no mesmo
  alvo — o mesmo papel (seguir e deixar de seguir), o mesmo ativo (adicionar e
  teto; a adição e um teto depois nesse ativo), a mesma pergunta do mesmo
  lugar (respostas), a mesma carteira (a criação e qualquer ação depois nela;
  duas edições; duas trocas de metas), o mesmo lançamento (no livro), o mesmo
  `target` (nas ações da 0089: o mesmo objetivo e a estratégia dele, o mesmo
  provento, o mesmo mês do IR, o mesmo ajuste, o mesmo filtro, a mesma
  pergunta) —, mesmo que o estado de hoje bata com o depois da antiga:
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
  lançamento, aporte, provento, objetivo, limite por ativo ligado, regra
  diferente da de fábrica, meta acima de zero nem corretora da importação
  (senão, `has_records`; o limite desligado e a regra de fábrica, que o
  desfazer deles deixa gravados, são o mesmo que nada) — e como foi criada: o mesmo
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
- **Importar da B3** → volta exatamente ao antes, numa transação só: os
  lançamentos e proventos que ela gravou saem; os lançamentos que ela trocou
  (saldo inicial, ajuste) voltam iguais, com o mesmo id e a mesma ordem; os que
  ela reconheceu no extrato (`external_ref`) voltam sem a marca; os proventos
  que ela atualizou (o "a receber" que virou recebido, o automático que virou
  da B3) voltam ao que eram; os ativos que ela criou saem; as corretoras voltam
  à carteira de antes (ou a nenhuma). A linha do histórico guarda os ids do
  que ela gravou, as linhas inteiras do que ela trocou e um resumo (`digest`)
  de colunas nomeadas do que ela deixou. Recusa com `changed_later`, sem mexer
  em nada, se alguma coisa que ela tocou mudou depois (um lançamento, um
  provento, um ativo criado, a corretora), se um ativo criado ganhou lançamento,
  provento (fora os automáticos dos anúncios) ou aporte de outra fonte, ou se
  o que volta esbarra num registro novo com a mesma identidade; e com
  `has_records` se o livro de algum ativo não fecha sem ela (uma venda
  posterior depende do que ela lançou). A posição de cada ativo tocado se
  refaz na mesma transação; o desempenho fica marcado para refazer desde o
  lançamento mais antigo tocado; o caixa, que é calculado, volta junto.
  Importação gravada pela tela não entra no histórico (não é de assistente).
- **As ações sobre linhas da 0089** (objetivo, estratégia, provento, DARF
  pago, IR retido, saldo de antes do Prumo, titular, filtro guardado,
  pergunta; `store/assistant_changes/rows.rs`) → as linhas da chave voltam ao
  de antes: a criada sai; a editada volta inteira, com o mesmo id; a apagada
  volta com o mesmo id e a mesma data, e com o que a cascata levou junto,
  pelas ligações de cada tabela (o gancho `Links`: a estratégia e a ligação
  dos aportes do objetivo; as respostas da pergunta e os eventos do histórico
  delas). A linha do histórico guarda as linhas
  inteiras de antes, as colunas da tabela naquela hora (uma coluna nova de uma
  migração futura fica com o padrão dela, nunca nula) e um resumo (SHA-256) só
  das colunas da pessoa como a ação as deixou; o que o sistema escreve
  (`created_at`, `updated_at`, a conquista do objetivo) fica fora do resumo,
  para a tarefa diária não travar o desfazer. Recusa com `changed_later` se o
  resumo de hoje não bate, se a linha sumiu ou se o que volta esbarra numa
  regra (o nome de antes já é de outro, o ativo do provento saiu); com
  `has_records` se o que a ação criou já tem registro da pessoa que depende
  dele (o objetivo com estratégia escolhida ou aporte ligado, o titular com
  carteira ou dado do IR, a pergunta com resposta); e com `limit` se recriar
  o apagado passaria do limite (os 50 filtros guardados). Volta numa escrita
  só (`insert … on conflict do update`), sem apagar antes: apagar levaria os
  filhos em cascata.
- **Os ajustes da 0089** (limite por ativo, regras da análise, proventos
  automáticos, alertas, cesta; `store/assistant_changes/settings.rs`) → cada
  chave que a ação mexeu volta ao valor de antes, pelo mesmo setter da tela,
  só se todas ainda têm o valor que ela deixou (senão, `changed_later`).
  Desfazer o desligar dos proventos automáticos os religa e refaz os
  automáticos depois de gravado (o que a pessoa dispensou continua
  dispensado).
- **Filtro guardado** → o guardado sai; o apagado volta com o mesmo id, o
  mesmo nome, os mesmos critérios e a mesma data. Pula com `changed_later` se
  a pessoa apagou o guardado, ou se outro filtro já tem o nome do apagado; com
  `limit` se já há 50 guardados.
- **Já desfeita** → nada (`already_undone`).
- **Ação de uma versão mais nova do Prumo** (depois de uma volta de versão, o
  histórico pode ter ações que esta versão não conhece, com mercado e símbolo
  nulos ou de outro mercado) → nada (`newer_version`): só a versão que a gravou
  sabe desfazê-la. Aberta, ela segura a adição e o teto mais antigos no mesmo
  ativo (`changed_later`).

O desfazer é uma transação só: trava o que a ação mudou (a pessoa, nos
seguidos, na lista e na carteira criada ou editada; o ativo, na adição e no
teto; a carteira, nas metas; os ativos tocados, em ordem, no livro; na
importação, as carteiras com a trava da importação e as dos proventos
automáticos, e depois os ativos, os proventos e as corretoras tocados; nas
ações sobre linhas da 0089, a pessoa ou a linha pai — o titular, o objetivo —
e depois as linhas da chave; nos ajustes, a pessoa e, na chave dos proventos
automáticos, as rodadas deles em cada carteira) e a
própria ação, confere a
regra com o estado travado, volta e marca desfeita. Pulada, nada muda e a ação
segue aberta; dois desfazer ao mesmo tempo desfazem uma vez (o outro diz
`already_undone`).

Pela tela, `POST /assistants/changes/{id}/undo` desfaz uma ação qualquer
([api.md](api.md#assistentes-de-ia-mcp)). Pelo assistente, `undo_last_batch`
desfaz a mudança aberta mais nova (até 100 lotes e 100 ações olhados) ou, com
`change`, a do id: o `change_id` de uma escrita ou o `batch_id` de um lote de
respostas do assistente. A que não se desfaz mais — a ação que a regra pula,
o lote em que a pessoa mudou todas as respostas, a ação de uma versão mais
nova — fica como está e **nada é desfeito**: a resposta traz `reason`, a
mudança (ou o lote) e a frase com onde, o quê e por quê ("Nada foi desfeito em
carteira Reserva (criar carteira): …"), para o assistente contar à pessoa.
Nunca passa por cima dela para desfazer uma mais antiga (decisão da pessoa,
2026-12-16: no teste em produção, o pular desfez respostas de dias antes no
lugar da carteira de teste); a mais antiga, só pelo id. A que outro pedido
acabou de desfazer já não está aberta: o desfazer segue para a próxima.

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
   `register_contribution`, `transfer_position`, `commit_b3_import` (uma
   escrita por gravação, seja qual for o tamanho) e as do PR 2:
   `manage_objective`, `set_objective_strategy`, `manage_income`,
   `update_taxes`, `manage_taxpayer`, `set_asset_limit`,
   `set_analysis_rules`, `set_income_auto`, `set_alerts`,
   `set_basket_settings`, `manage_saved_screen`, `manage_checklist` e
   `adopt_auto_answers`; e `set_seal`. Leitura não conta.

Antes delas, o tamanho: o corpo do pedido ao `/mcp` vai até 16 MiB (cabem as
10 planilhas da importação em base64); acima, `413 payload_too_large`, com o
motivo em português e sem registro (o pedido não chega a ser lido).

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
recusado; o catálogo tem as sessenta e três ferramentas na ordem, com a
leitura marcada, destrutivas só as que trocam uma escolha ou apagam e, das
treze do PR 2 e do `set_seal`, idempotentes só as `set_*` e
`adopt_auto_answers`; o interruptor desligado recusa também as ferramentas
novas; o cliente bloqueado e o limite de escritas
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
`undo_last_batch` para no teto trocado pela pessoa (nada desfeito, com o
motivo), desfaz pelo id o lote, que diz que a pessoa mudou todas depois, e a
ação mais antiga; id que não é de mudança do assistente recusa;
"Caixa" e "caixa" como carteiras: o nome exato vale, o resto recusa com os
nomes. Nunca por cima de uma mais nova: dois tetos do assistente com a pessoa
de volta ao primeiro, dois lotes na mesma pergunta com a pessoa de volta à
primeira resposta e a adição com um teto do assistente depois (e a pessoa
tirando o teto) não se desfazem pela tela nem pelo `undo_last_batch`, que
para na mais nova e nada desfaz; com a pessoa de volta ao teto da mais nova,
ela se desfaz, e em seguida a mais antiga. Os testes de unidade cobrem as regras puras do desfazer
(`domain::assistant_changes`: o seguir pela data, a ação mais nova aberta no
mesmo alvo, a adição pelo retrato, o teto exato; `domain::answers`: a pergunta
com resposta mais nova do assistente), a leitura da carteira pedida
(nome exato antes, sem palpite entre maiúsculas), o arredondamento do teto de
valor próprio, a frase do que nada desfez, o mercado pelo símbolo, a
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

`backend/tests/mcp_lists.rs` cobre o filtro guardado pelo assistente
(`manage_saved_screen`, o exemplo do motor de linhas do desfazer): guardar, o
mesmo de novo sem registro; o nome de outro filtro, o nome vazio, o critério
inválido, a ação desconhecida e o campo fora do esquema (um `cpf`) recusados;
apagar pelo nome sem diferença de maiúsculas e pelo id, e o que não existe
recusado com os nomes; o desfazer do guardado pela tela e do apagado pelo
`undo_last_batch` (que volta com o mesmo id e a mesma data); o guardado que a
pessoa apagou e o apagado cujo nome a pessoa deu a outro filtro pulam com
`changed_later` (com o nome livre de novo, volta), o 51º filtro é recusado e,
com 50 guardados, o apagado pula com `limit`; duas mudanças no mesmo filtro
desfazem da mais nova, e a mais antiga espera a mais nova sair.

`backend/tests/mcp_seal.rs` cobre o Selo Prumo: `get_seal` com e sem símbolos
dá o corpo das rotas da tela; a nota calculada vem com os motivos, a da pessoa a
vence e `null` volta a ela; `set_seal` muda limites e notas, guarda no
histórico só as chaves que mudaram e o mesmo pedido de novo não registra; o que
a tela recusa ele recusa; o Desfazer volta tudo, passa quando a pessoa mexeu em
outra chave, pula com `changed_later` na mesma (e a mais velha espera a mais
nova), nunca inverte os dois limites e devolve a nota de um segmento que saiu do
catálogo; `screen_assets` filtra pelo nível.

`backend/tests/mcp_movement.rs` cobre os movimentos, numa bolsa inventada com a rodada
da tarefa feita: `get_movements` sem filtro dá os fora do comum do mais afastado para o
menos, com os números da tela; cada filtro, a ordem nos dois sentidos, o período e o
pregão pedido; o que não existe é recusado com os valores que valem. `get_asset_movement`
dá o mesmo dia da rota, a contagem dos 60, o ETF sem leitura e sem falhar, e as notícias
só quando pedidas, cortadas, numa linha e sem link torto.

`backend/tests/mcp_b3_import.rs` cobre a importação, com planilhas fictícias
montadas no teste: a mesma Negociação por arquivo e transcrita dá o mesmo plano
e o mesmo `digest`, e a transcrita grava com o `digest` da prévia do arquivo;
sem a classe de um ativo só com código, a prévia diz o que falta e a gravação
recusa (`import_blocked`); sem `digest`, com outro (`preview_stale`), com
base64 inválido, arquivo que não é `.xlsx`, cabeçalho de nada ou célula que
não é texto nem número, recusa sem gravar e sem ecoar o conteúdo; a mesma
importação de novo não grava nem registra. Dez planilhas de quase 1 MB cabem;
onze, mais de 10 MiB juntas ou um pedido acima de 16 MiB (declarado ou não)
recusam com o motivo. Desligado, nem a prévia; a prévia não conta no limite de
escritas e a gravação conta uma. O caminho inteiro: uma importação que troca o
saldo inicial digitado, reconhece a compra do "Já comprei", cria um ativo só
com código (classe pela decisão), troca o provento "a receber" de uma
importação anterior pelo recebido e liga a corretora; a Atividade mostra o
resumo, a anterior fica com `changed_later`, e o `undo_last_batch` volta as
tabelas da pessoa (ativos, lançamentos, proventos, corretoras, aportes) e o
caixa exatamente ao antes, com o desempenho marcado desde 2020; de novo,
`already_undone`; e a anterior volta a se desfazer. Um lançamento importado
editado pela pessoa, ou uma compra de fora no ativo criado, recusam o
desfazer com `changed_later` sem mexer em nada; desfeita a mudança da pessoa,
o desfazer tira o ativo criado. A compra lançada pelo assistente e
reconhecida no extrato por uma importação mais nova não se desfaz por cima
dela (`changed_later`); desfeita a importação, ela sai. Os testes de unidade cobrem a leitura das
células transcritas, o base64, a mensagem sem eco, os códigos de recusa, o
resumo do histórico e o 413.

`backend/tests/mcp_aportar.rs` cobre o cálculo do Aportar, com uma carteira
fictícia (FIIs, ações com teto próprio e renda fixa, metas por classe, um
objetivo de renda e um de ganhar do CDI): pela meta, direcionado, com o
objetivo (pelo nome, pelo tipo e pelo id) e na cesta com classes,
`plan_contribution` dá campo a campo o que `POST /plans` dá para a mesma
entrada (valores, itens, classes, avisos, renda, efeito na meta, nos objetivos
e nos de índice), com o teto da pessoa no item; a cesta sem classes é a linha
da cesta de `compare_paths`; `compare_paths`, sem nada e com `mix` e objetivo,
dá os caminhos de `POST /plans/paths`, com o nome de cada um. As duas recusam
valor negativo, objetivo que não existe (com a lista dos em andamento), "Todas",
a carteira e o objetivo de outra pessoa, o objetivo de outra carteira da pessoa
e, com duas carteiras, o pedido sem carteira (com o motivo e os nomes);
`plan_contribution` recusa também partes que não somam 100 e estratégia
desconhecida. O livro e os aportes ficam iguais, e as recusas ficam no
registro. Os testes de unidade cobrem a carteira do cálculo, o nome do
objetivo e do caminho e a escolha do objetivo.

`backend/tests/mcp_history.rs` cobre `get_price_history` e `simulate` com
dados inventados: CDI, IPCA, Ibovespa, dólar e um título do Tesouro por mês
(a taxa do período e ao ano, o índice acumulado, os dois PUs, o ajuste que não
se aplica), o dia exato num sábado (vale a sexta) e o título fora de venda; um
símbolo dos EUA por um Yahoo falso, em reais pela PTAX do dia e com retorno
total bruto, e a simulação em cota inteira conta a conta (sobra para a compra
seguinte, provento com os 30% retidos, reinvestido, PTAX de cada dia); a
renda fixa a 100% e 110% do CDI, IPCA + 6% (com o aviso do mês sem IPCA) e
prefixado, com os mesmos aportes; um papel da B3 pelo provisório (`.SA`, com o
aviso da carga) e outro pelo histórico desde 1995 (desdobramento e JCP: o
retorno total bruto na leitura e o JCP líquido de 15% na simulação); as
recusas (data futura, antes da cobertura, pontos demais com a contagem por
semana e mês, identificador desconhecido, mais de 10 ativos, `date` com
`from`, simulação sem aporte, mais de 4 comparados); o determinismo; e os
proventos da janela da Renda voltando à base de cotas da data ex. Os testes
de unidade cobrem a agregação por semana (semana ISO entre anos) e mês, o dia
exato, a janela, as estatísticas contadas à mão, o índice das taxas, a
conversão com PTAX de sábado, os pagamentos do Tesouro, a confiabilidade do
ajuste, a TIR, a simulação (cota inteira com sobra, desdobramento, provento
na data de pagamento e na data ex, eventos entre dois pregões, Tesouro fora
de venda, PTAX, TIR e retorno pelo tempo, ano a ano, nível de retorno total),
a renda fixa (CDI 100% e 110%, prefixado, IPCA + taxa) e o braço da B3
(ajustes da fonte, JCP líquido, saltos como período incerto, troca de código).

`backend/tests/study_answers.rs` cobre as rotas
da tela (respostas de estudo, histórico, Desfazer e Refazer, levar e devolver
as respostas ao entrar e sair da carteira).
