# Contrato da API

Tudo em JSON, sob `/api/v1`. Identificadores e campos em inglês (`snake_case`);
texto que a pessoa lê (`title`, `detail` dos erros) em português.

Dinheiro e quantidade trafegam como **número JSON**. Percentuais vão de 0 a 100
(não de 0 a 1). Datas com hora em RFC 3339, UTC; a data de um negócio
(`trade_date`) é `AAAA-MM-DD`, sem hora.

(não de 0 a 1). Instantes em RFC 3339, UTC. Datas de calendário (pagamento de
provento) em `AAAA-MM-DD`; o "hoje" que separa recebido de a receber é o de
Brasília (UTC−3).

## Autenticação

Em produção quem autentica é o **Cloudflare Access**. A borda injeta o JWT no
cabeçalho `Cf-Access-Jwt-Assertion` (e no cookie `CF_Authorization`); o backend
confere assinatura (JWKS do team), `iss`, `aud` e `exp`, e usa o claim `email`
como identidade. Cada e-mail tem a própria carteira.

O navegador não faz nada: não há tela de login, token nem cabeçalho para
montar. Requisição sem token válido recebe `401`.

Em desenvolvimento, `AUTH_MODE=dev` aceita toda requisição como
`DEV_USER_EMAIL`. O binário só entra nesse modo quando a variável diz isso.

O servidor MCP (`/mcp`, fora de `/api/v1`) é outra aplicação do Access, com
**outro AUD** (`CF_ACCESS_MCP_AUD`): `/api` aceita só o AUD do site e `/mcp` só o
do MCP, e um token não abre o outro (`401`). Arquitetura, ferramentas e como
conectar em [mcp.md](mcp.md); o que o app lê e controla em
[Assistentes de IA](#assistentes-de-ia-mcp).

## Carteiras

A pessoa pode ter várias carteiras independentes e ver a soma delas
("Todas"): `POST /portfolios` cria, `PATCH /portfolios/{id}` renomeia,
reordena, troca o titular do IR e arquiva. Migração (0045 expandir, 0046
contrair) e canário em [`carteiras-migracao.md`](carteiras-migracao.md).

A carteira 1 tem o mesmo id da pessoa. **Rota sem prefixo = carteira 1, para
sempre**: nada do que existe hoje muda.

### Prefixo `/api/v1/portfolios/{pid}/…`

`pid` é o id de uma carteira da pessoa ou `all` ("Todas"). O resto do caminho,
a query, o corpo e a resposta são os da rota sem prefixo:
`/api/v1/portfolios/{pid}/transactions?from=2026-01-01` é
`/api/v1/transactions?from=2026-01-01` naquela carteira. Vale para o stream
(`/portfolios/{pid}/portfolio/stream`): o `EventSource` não manda cabeçalho, e
por isso a carteira vai no caminho, não num cabeçalho nem na query.

| Pedido | Resposta |
|---|---|
| `pid` que não é uuid nem `all` (`ALL`, `1`, `abc`) | `404 not_found` |
| carteira que não existe ou é de outra pessoa | `404 not_found` |
| rota da pessoa com prefixo (lista abaixo) | `404 not_found` |
| `all` numa rota fora da lista de "Todas" | `422 portfolio_required` |
| `/api/v1/portfolios/{pid}` sem resto | `404` (não é rota) |

Carteira arquivada sai de "Todas" mas continua respondendo pelo id. A carteira
1 nunca é arquivada.

**Rotas da pessoa** (só sem prefixo): `/info`, `/me`, `/portfolios`,
`/symbols`, `/quotes/refresh`, `/checklists/*`, `/checklist-questions/*`, `/auto-rules`
(critérios únicos da pessoa), `/income/auto` (liga e desliga para todas),
`/alerts*`, `/fundamentals*`, `/funds/{symbol}/properties`, `/compare`,
`/market/*` (menos `/market/movements` e `/market/movers`), `/icons*`,
`/news/covers/{id}`, `/seal/settings` e `/seals*` (o Selo Prumo), `/taxpayers*`
(titulares do IR, abaixo). As que marcam "está na carteira" (comparador, mercado,
fundamentos) olham a **união** das carteiras da pessoa
(`Store::person_scope`). A lista exata é `PERSON_ROUTES` em
`backend/src/http/portfolios.rs`, e um teste de lá varre o roteador: rota nova
sem lugar numa das listas (da pessoa, de "Todas" ou de uma carteira só) reprova. (`/news` e `/fii/magic-number` saíram desta
lista na fatia B: sem símbolo, as notícias são dos papéis da carteira do
prefixo, e o número mágico conta as cotas dela.)

**Rotas de "Todas"** (`all`), só estas: leitura de `/portfolio` (e `/stream`,
`/month`, `/day-reference`), `/assets/{id}/references`, `/contributions` (e
`/overview`, `/days`, `/entries`),
`/transactions`, `/income` (e `/summary`, `/yield-on-cost`, `/projection`,
`/history`, `/typical-months`, `/heatmap`), `/cash`, `/analysis`, `/health`,
`/history/net-worth`, `/history/allocation`, `/performance*`, `/risk*`,
`/agenda*`, `/results`, `/compare/returns`, `/news`, `/fii/magic-number`,
`/market/movements`, `/market/movers`,
`GET /analysis/rules` (as regras da carteira 1, que valem em "Todas") e `PUT
/analysis/rules` só com o Bazin e os prêmios dos FIIs (da pessoa; mandar
regra em "Todas" é `422 portfolio_required`); os objetivos de "Todas" (`GET`
e `POST /objectives`, `POST /objectives/impact`, `PATCH`/`DELETE
/objectives/{id}`, `/income/goal`); e o IR (`/tax/*`, leitura e escrita, menos
`PUT /tax/taxpayer`), que em `all` é o do titular "Eu". A lista exata é `ALL_ROUTES`, no mesmo arquivo.

**Proibidas em "Todas"** (`422 portfolio_required`): todo o resto, em
particular `POST /plans`, `POST /contributions`, `PUT /goals`, escrita em
`/assets`, `/transactions` e `/income`, `GET`/`PUT /settings/allocation`,
`/health/rules`, regra em `PUT /analysis/rules`, `GET /income/entitlement`,
`POST /transfers` e a importação da B3. Em "Todas" não existe meta, regra nem
ajuste do aporte: cada carteira tem os seus (com uma carteira só, "Todas"
mostra as metas dela, porque é ela).

O que "Todas" responde (a fatia de cada área implementa): a soma das carteiras
não arquivadas. Posições do mesmo símbolo juntadas, com a quebra por carteira;
caixa somado; lançamentos, aportes e proventos com a carteira de cada um; a
cota de "Todas" é a conta da cota aplicada à soma do patrimônio, do fluxo, dos
proventos e do custo da compra do dia (somar cotas não vale), e a
transferência entre carteiras se anula no fluxo. Com uma carteira só, "Todas"
responde exatamente o que a carteira 1 responde.

### O que a leitura responde em cada alcance (fatia B)

Renda, desempenho, risco, objetivos, análise, saúde, agenda, resultados,
notícias e número mágico, com o prefixo de uma carteira, leem só ela; com
`all`, a soma das carteiras não arquivadas. Os campos são os mesmos da rota
sem prefixo, com estes acréscimos e regras:

| Rota | Em "Todas" |
|---|---|
| `/income`, `/income/summary` (`upcoming`) | os proventos de todas; cada evento traz `portfolio_id` (campo novo, também numa carteira só) |
| `/income/summary`, `/yield-on-cost`, `/projection`, `/history`, `/heatmap`, `/typical-months` | somas sobre o livro e os ativos de todas; o mesmo papel em duas carteiras são dois ativos (cada um com a estimativa dele; o total é o mesmo) |
| `/income/goal` | a meta de renda de "Todas" (objetivo com `portfolio_id` nulo), medida sobre a soma; independente da meta de cada carteira (uma por alcance) |
| `/history/net-worth`, `/performance` | `ΣP`, `ΣF`, `ΣR` e a cota de "Todas" (`domain::performance::aggregate`, [desempenho.md](desempenho.md#várias-carteiras-a-série-de-todas)); `rebuilding_since` é a marca mais antiga das carteiras |
| `/performance/classes`, `/performance/attribution` | os ativos de todas, cada um com o próprio livro; na atribuição, o mesmo papel em duas carteiras são duas linhas (uma por carteira) |
| `/history/allocation` | as posições de todas no fim de cada mês; campo novo `has_targets` (`false` em "Todas" com mais de uma carteira: sem meta, `target_percent` zero) |
| `/risk`, `/risk/diversification` | a cota de "Todas" e a união das posições: o mesmo papel em duas carteiras é uma posição (pesos somados) |
| `/analysis`, `/health` | os ativos de todas, o mesmo papel (classe e símbolo) somado; as regras são as da carteira 1; o Bazin é da pessoa |
| `/results` | um item por papel, com o peso somado |
| `/agenda*` | os eventos dos ativos e proventos de todas |
| `/news` | `list=holdings`: os papéis da B3 de todas (a união); numa carteira, os dela. `list=follows`: os seguidos que não estão em nenhuma (numa carteira, os que não estão nela). `list=market` e `symbol`: o mesmo em qualquer alcance |
| `/market/movers` | a mesma lista; muda só `in_portfolio` |
| `/fii/magic-number` | `owned` = a soma das cotas das carteiras (numa carteira, as dela; `null` se não tem) |
| `/objectives` | só os objetivos de "Todas" (`portfolio_id` nulo), medidos sobre a soma; criar, editar e apagar com `all` mexe nesses. A carteira lê e mexe só nos dela (`id` de outro alcance é `404`) |

A escrita de provento (`POST`/`PATCH`/`DELETE /income`, `GET
/income/entitlement`) e das regras da saúde (`/health/rules`) é de uma
carteira só: o ativo e o provento precisam ser da carteira do prefixo (de
outra carteira = `404`). As regras da análise (`PUT /analysis/rules`) vão para
a carteira do prefixo; o Bazin e os prêmios dos FIIs, para a pessoa (valem em
todas as carteiras).

As tarefas em segundo plano percorrem as carteiras: a foto diária e a
reconstrução da série (`snapshot_portfolios`, `performance_rebuilds` por
carteira), os proventos automáticos (por carteira, com o lock da carteira; a
chave liga e desliga para todas), os objetivos atingidos (cada carteira e o
"Todas" de cada pessoa) e o resumo diário dos alertas (cada carteira com o
nome dela, ver [alertas.md](alertas.md)).
### Carteira, aporte, livro, caixa e importação por carteira

O que cada rota da carteira devolve com o prefixo (os detalhes de cada uma
estão na seção dela):

| Rota | Numa carteira | Em "Todas" |
|---|---|---|
| `GET /portfolio` | os ativos dela; `scope: { "id", "name" }` | `scope: "all"`; o mesmo papel (classe + símbolo) de várias carteiras numa linha (id, cadastro, preço, nota e respostas do ativo da primeira carteira; quantidade, valor, custo e lucro somados); renda fixa sem símbolo não junta; `target_percent` 0 em toda classe |
| cada ativo de `/portfolio` | `portfolios`: uma parte | `portfolios`: uma parte por carteira que tem o papel |
| `GET /portfolio/stream` | o evento `prices` da carteira | o de "Todas"; acompanha a união dos símbolos |
| `GET /portfolio/day-reference` | a foto da carteira | por linha, a soma das partes (cada uma contra a foto da carteira dela) |
| `GET /portfolio/month` | a série da carteira | a série de "Todas" (`series(&scope)`, a soma; ver a tabela da leitura acima) |
| `GET /transactions`, `/contributions` | os dela | os de todas, com `portfolio_id` |
| `GET /contributions/overview`, `/days`, `/entries` | os aportes dela | cada dia em cada carteira é um aporte (a soma das carteiras); `by_portfolio` e `months[].by_portfolio`; a transferência de dentro é um item só |
| `GET /cash` | o caixa dela (`portfolios.cash_since`) | a soma dos caixas (cada um cortado em zero na própria carteira); `since` = o mais antigo; `recent[].portfolio_id` |
| `GET /history/allocation` | metas e histórico dela | a soma, sem meta |
| `POST /plans`, `POST /plans/paths`, `POST /contributions`, `PUT /goals`, `GET`/`PUT /settings/allocation`, escrita em `/assets` e `/transactions`, `POST /transfers`, importação da B3 | na carteira | `422 portfolio_required` |

O ativo de cada linha de `/portfolio` ganha:

```json
"portfolios": [
  { "portfolio_id": "…", "asset_id": "…", "quantity": 10, "current_value": 1420.0,
    "cost_basis": 1300.0, "average_price": 130.0 }
]
```

(`cost_basis`/`average_price` nulos = desconhecidos; o preço ao vivo atualiza
só a linha, a parte traz o valor da última leitura.)

- **Por id:** ativo, lançamento e perna de transferência de outra carteira são
  `404` nas rotas da carteira (`where id = $1 and portfolio_id = $2`).
- **Mesmo papel em duas carteiras** é permitido (resposta 2 do dono).
- **Locks:** o aporte que usa o caixa trava `cash:{carteira}`; a importação,
  `b3_import:{carteira}` de cada carteira do envio. Na carteira 1 são as
  chaves de antes (o id da pessoa).
- **Transferência entre carteiras:** [`POST /transfers`](#post-apiv1transfers).
- **Importação da B3 pela corretora:** [`POST /imports/b3/preview`](#post-apiv1importsb3preview)
  e as ligações em [`/imports/b3/institutions`](#ligações-de-corretora-apiv1importsb3institutions)
  (rota da pessoa).

### IR por titular

O IR é por **CPF** (o titular), não por carteira. `portfolios.taxpayer_id` diz
de quem é cada carteira; nulo = fora do IR. Toda pessoa tem o titular "Eu"
(`is_self`, com o id dela, dono da carteira 1); carteira de familiar ganha
outro titular e é apurada **à parte** (resposta 4 do dono). Regra em
[`ir.md` § 7.5](ir.md).

| Rota `/tax/*` | Apura |
|---|---|
| sem prefixo | o titular da carteira 1 (o "Eu", se ninguém mudou) |
| `/portfolios/{pid}/tax/*` | o titular da carteira `pid`, com o livro de **todas** as carteiras dele (arquivadas inclusive) |
| `/portfolios/all/tax/*` | o "Eu" (mesmo que a carteira 1 seja de outro) |
| carteira sem titular | `404 not_taxed` |

- Duas carteiras do mesmo titular dão a mesma resposta (o mesmo CPF); as de
  titulares diferentes nunca se somam: isentômetro, prejuízo a compensar,
  DARFs, IR retido, saldo de antes do Prumo, Bens e Direitos e a ficha a ficha
  são do titular.
- A marca de DARF pago, o IR retido informado e o saldo (`PUT`/`POST`/`DELETE`
  em `/tax/*`) gravam no titular da carteira do prefixo.
- `GET /tax/rules/{year}` é a tabela da lei: igual para todos, não pede
  titular (não dá `not_taxed`).
- Transferência entre carteiras do mesmo titular não é evento (posição e custo
  seguem). Com outro titular (ou carteira fora do IR) fica **pendente**: o
  ticker sai da conta, aparece em `skipped` (`transfer_between_taxpayers`) e
  em `pending_transfers`, e a dúvida `transfer_between_taxpayers` (ir.md
  § 5.15) entra em `doubts`.

#### `GET /api/v1/taxpayers`

Os titulares da pessoa, "Eu" primeiro, cada um com as carteiras dele
(arquivadas inclusive, na ordem da pessoa):

```json
{
  "taxpayers": [
    { "id": "…", "name": "Eu", "is_self": true, "portfolio_ids": ["…", "…"] },
    { "id": "…", "name": "Ana", "is_self": false, "portfolio_ids": ["…"] }
  ]
}
```

#### `POST /api/v1/taxpayers` e `PATCH /api/v1/taxpayers/{id}`

`{ "name": "Ana" }`. O nome vai sem espaços nas pontas, de 1 a 60
caracteres (`422 validation_failed`) e único entre os titulares da pessoa
(`409 taxpayer_name_taken`). `POST` responde `201` com
`{ "id", "name", "is_self": false }`; `PATCH` (o "Eu" também pode mudar de
nome), `200` com o mesmo objeto, ou `404`.

#### `DELETE /api/v1/taxpayers/{id}`

`204`. O "Eu" não sai (`422 taxpayer_is_self`); titular com carteira também
não (`409 taxpayer_in_use`: troque o titular dela antes). O saldo, os DARFs
pagos e o IR retido do titular saem com ele.

#### `PUT /api/v1/portfolios/{pid}/tax/taxpayer`

De quem é o IR da carteira (sem prefixo, a carteira 1; `all` é `422
portfolio_required`):

```json
{ "taxpayer_id": "…" }
```

`null` tira a carteira do IR. Responde `200` com
`{ "portfolio_id": "…", "taxpayer": { "id", "name", "is_self" } | null }`.
Titular que não é da pessoa: `422 validation_failed`. É o mesmo que
`PATCH /portfolios/{id}` com `taxpayer_id`.

### `GET /api/v1/portfolios`

As carteiras da pessoa, arquivadas inclusive, na ordem dela.

```json
{
  "portfolios": [
    { "id": "…", "name": "Minha carteira", "position": 1, "first": true,
      "taxpayer_id": "…", "archived": false }
  ]
}
```

`first`: a carteira das rotas sem prefixo. `taxpayer_id`: o titular do IR
(nulo = carteira fora do IR). `can_create`: `POST /portfolios` aceita mais uma
(cada pessoa tem até 20 carteiras, arquivadas inclusive). O seletor de
carteira só aparece com duas ou mais.

### `POST /api/v1/portfolios`

```json
{ "name": "Reserva" }
```

Responde `201` com a carteira (mesma forma de um item da lista): no fim da
ordem, no IR do titular "Eu", com o caixa começando hoje (Brasília). Nome de 1
a 60 caracteres (aparado), único entre as carteiras da pessoa: repetido é
`409 portfolio_name_taken`; vazio ou longo, `422 validation_failed`; acima do
limite, `422 portfolio_limit`.

### `PATCH /api/v1/portfolios/{id}`

```json
{ "name": "Aposentadoria", "position": 1, "taxpayer_id": null, "archived": true }
```

Rota da pessoa (sem prefixo: `/portfolios/{id}` sem resto não é prefixo).
Só o que veio muda, tudo ou nada; responde `200` com a carteira.

- `name`: as mesmas regras do `POST` (`409 portfolio_name_taken`).
- `position`: a posição nova, a partir de 1 (acima do total vai para o fim);
  as outras andam uma casa e a ordem volta a ser 1, 2, 3…
- `taxpayer_id`: o titular do IR (da pessoa, senão `422 validation_failed`);
  `null` tira a carteira do IR.
- `archived`: `true` arquiva (sai de "Todas" e do seletor, continua
  respondendo pelo id), `false` desarquiva. A carteira 1 não arquiva:
  `422 first_portfolio_not_archivable`.
- Carteira que não existe ou é de outra pessoa: `404`.

### Contrato para o código

**Extratores** (`http/portfolios.rs`). O prefixo sai do caminho antes do
roteamento (`rewrite_prefix`), e um guarda depois do roteamento confere a
carteira e a lista de "Todas" para **toda** rota, inclusive a que ainda filtra
`user_id`. O handler pega o alcance pronto:

```rust
use crate::domain::portfolio::{PortfolioId, Scope};
use super::portfolios::WritablePortfolio;

// leitura: uma carteira ou "Todas"
pub async fn list(State(state): State<AppState>, scope: Scope, …) -> ApiResult<…> {
    state.store.transactions(&scope, &filter).await?
}

// escrita: uma carteira só; `all` vira 422 portfolio_required
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    WritablePortfolio(portfolio): WritablePortfolio,
    ApiJson(body): ApiJson<…>,
) -> ApiResult<…> {
    state.store.insert_transaction(user.id, portfolio, &new).await?
}
```

Sem prefixo, `Scope` é `Scope::One(PortfolioId::first_of(user.id))`
(`Scope::first_of(user.id)`).
`Scope::All { user, ids }` traz as carteiras não arquivadas (nunca vazio).

**Store.** Leitura recebe `&Scope`; escrita recebe `PortfolioId` (com o `user`,
que a linha também grava):

```rust
pub async fn transactions(&self, scope: &Scope, filter: &Filter) -> Result<Vec<…>, StoreError> {
    sqlx::query_as("select … from transactions where portfolio_id = any($1) …")
        .bind(scope.ids())
        …
}

pub async fn insert_transaction(&self, user: Uuid, portfolio: PortfolioId, new: &NewTransaction) -> … {
    sqlx::query("insert into transactions (id, user_id, portfolio_id, …) values ($1, $2, $3, …)")
        .bind(Uuid::new_v4()).bind(user).bind(portfolio.as_uuid())
        …
}
```

- `portfolio_id = any($1)` com `scope.ids()` vale para uma e para todas.
- Editar ou apagar por id: `where id = $1 and portfolio_id = $2` (id de outra
  carteira = 404, como id de outra pessoa).
- Toda escrita grava `portfolio_id` explícito. A chave composta
  `(portfolio_id, user_id) → portfolios (id, user_id)` recusa carteira de outra
  pessoa; lançamento e provento só apontam para ativo da mesma carteira.
- `on conflict` mira a chave nova, por carteira:
  `goals (portfolio_id, asset_class)`, `allocation_settings (portfolio_id)`,
  `health_rules (portfolio_id, rule)`, `income_events (portfolio_id,
  external_ref) where external_ref is not null`, `income_auto_dismissed
  (portfolio_id, external_ref)`, `portfolio_snapshots (portfolio_id, date)`,
  `performance_rebuilds (portfolio_id)`, `goal_history (portfolio_id,
  effective_on, asset_class)`, `assets (portfolio_id, asset_class, symbol)
  where symbol is not null`, `transactions (portfolio_id, external_ref) where
  external_ref is not null`.
- `objectives.portfolio_id` nulo = objetivo de "Todas" (`POST
  /portfolios/all/objectives`); "Todas" lê os nulos, a carteira lê os dela.
- IR por titular: `tax_carryforward`, `tax_darf_payments`,
  `tax_withholding_informed` têm `taxpayer_id` (o "Eu" tem o id da pessoa);
  `on conflict (taxpayer_id, …)`. A apuração junta o livro das carteiras com
  `portfolios.taxpayer_id` do titular (`http::taxpayers::TaxScope`, que o
  handler de `/tax/*` recebe no lugar de `CurrentUser`; o store do IR filtra
  `portfolio_id = any($carteiras do titular)` e `taxpayer_id = $1`).
- `alert_seen.scope_id`: a carteira (meta, teto, objetivo, saúde) ou o titular
  (isenção do IR).
- Lock por carteira com a chave da carteira: `cash:{portfolio_id}`,
  `b3_import:{portfolio_id}`; a carteira 1 tem a chave de antes.
- Livro: `transfer_out` (origem) e `transfer_in` (destino) com o mesmo
  `transfer_id`, quantidade e custo médio por unidade em reais; não é venda no
  IR nem aporte/resgate em "Todas".
- Importação da B3: `portfolio_b3_institutions (user_id, institution) →
  portfolio_id`; corretora sem ligação pergunta na prévia.
- Desempenho: `portfolio_snapshots.purchase_cost` (custo da compra do dia) é
  gravado com a foto; "Todas" soma `market_value`, `net_flow`, `income` e
  `purchase_cost` por dia. A série gravada é por carteira (`snapshot_points`,
  `replace_snapshots`, `dirty_since` recebem `PortfolioId`); a de "Todas" é
  `performance::series(&Scope::All{..})`, calculada na leitura.
- `service::portfolio(store, user, &Scope)`: a carteira (ou "Todas") pronta
  para a tela. A meta só existe com uma carteira (`Scope::single`): em
  "Todas" com mais de uma, `Targets::default()`.
- Regras da análise e da saúde de um alcance: `store::rules_portfolio(&scope)`
  (a própria carteira; em "Todas", a carteira 1).
- Por pessoa, sem carteira: `users` (`income_auto`), `checklist_questions`,
  `analysis_settings`, `alert_settings`, `alert_types`, `alert_link_codes`,
  `market_follows`, `market_saved_screens`. Do mercado (de todos): cotações,
  preços, índices, B3, CVM, fundamentos, imóveis, notícias, universo do
  rastreador.
- Teste com duas carteiras: `common::create_portfolio(&app.router, "Reserva")`
  (o `POST /portfolios` de verdade) devolve o id da carteira nova.

## Classes de ativo

Sempre as sete, sempre nesta ordem:

| `asset_class` | Rótulo | Checklist | Unidade | Cotação |
|---|---|---|---|---|
| `br_stocks` | Ações Nacionais | `stocks` | inteira | Yahoo `<SYMBOL>.SA` |
| `br_reits` | Fundos Imobiliários | `real_estate` | inteira | Yahoo `<SYMBOL>.SA` |
| `intl_stocks` | Ações Internacionais | `stocks` | inteira | Yahoo `<SYMBOL>` em USD → BRL |
| `us_reits` | REITs | `real_estate` | inteira | Yahoo `<SYMBOL>` em USD → BRL |
| `crypto` | Criptomoedas | — (nota manual) | fracionada | Yahoo `<SYMBOL>-USD` em USD → BRL |
| `fixed_income` | Renda Fixa | — (nota manual) | por valor; fração de título no Tesouro Direto | sem cotação; Tesouro: tabela do Tesouro Transparente |
| `intl_fixed_income` | Renda Fixa Internacional | — (nota manual) | por valor; lote inteiro de US$ 100 de face no Treasury | sem cotação; Treasury: curva do Tesouro americano em USD → BRL |

Classes **por valor** não têm símbolo nem cotação: a pessoa informa quanto tem
(`amount`) e o sistema guarda como `quantity = amount`, `unit_price = 1`. A
exceção é o título do Tesouro Direto, em `fixed_income` (próxima seção).

### Negociado na B3 (`listed_on_b3`)

A classe diz o que o ativo **é** para a carteira; `listed_on_b3`, onde ele é
**negociado**. Um ETF de bitcoin da B3 é cripto na carteira e ação na bolsa:
`{ "asset_class": "crypto", "symbol": "QBTC11", "listed_on_b3": true }`. Com a
marca, o ativo é cotado como papel da B3 — Yahoo `<SYMBOL>.SA`, em reais, cota
**inteira** —, seja qual for a classe. Serve para ETF de cripto, ETF de S&P 500
e BDR em Ações Internacionais, ETF de REITs, ETF de IMA-B em Renda Fixa.

- Em `br_stocks` e `br_reits` é sempre `true` (o mercado delas é a B3);
  mandar `false` nelas é `422`.
- Nas outras classes o padrão é `false`.
- Renda fixa com a marca tem ticker e cota; sem ela, nome e valor. Trocar de
  um para o outro no `PATCH` é `422`: é outro cadastro.

### Título do Tesouro Direto (`treasury`)

Renda Fixa tem dois cadastros. **Por valor** (CDB, LCI): nome e valor, sem
cotação, como sempre. **Título do Tesouro Direto**: `treasury: true`, `symbol`
é a **chave do título** — tipo e vencimento, `TD-IPCA-20350515` — e `quantity`
é a quantidade de títulos, **fracionária** (`0.35`). O preço vem sozinho da
tabela diária do Tesouro (o preço de resgate), em reais, e entra no
patrimônio como qualquer cotação. A chave é a que `GET /symbols` devolve ao
digitar "tesouro", "ipca", "selic", "prefixado", "renda+" ou "educa+"; o
`display_name` sai do tipo e do ano (`Tesouro IPCA+ 2035`).

```json
{ "asset_class": "fixed_income", "symbol": "TD-IPCA-20350515", "treasury": true, "quantity": 0.35, "score_override": 6 }
```

- `treasury: true` só vale em `fixed_income`, com a chave de um título (tipo
  conhecido, data que existe) e sem `listed_on_b3: true`: o resto é `422`.
- Sem `treasury`, Renda Fixa com símbolo é a de B3 (`listed_on_b3: true`,
  como um ETF de IMA-B); a chave de título não vira título por acidente.
- O preço é de uma data-base (`quote_updated_at` é a meia-noite dela em
  Brasília), não do pregão: o Tesouro publica um preço por dia útil. Título
  que ainda não está na tabela nasce sem preço (`price_source: "missing"`).
- Não passa pelo provedor de cotações nem pelo stream ao vivo; `POST
  /quotes/refresh` o ignora (não conta como falha).
- `manual_price` vale e vence a tabela, como nos outros ativos.
- No `PATCH`, `quantity` é a quantidade de títulos; `amount` e
  `listed_on_b3: true` são `422`. O plano compra em **centésimos de título**
  (`0.39`), o menor pedaço que o Tesouro vende.
- Um ativo por valor que já existe **não vira** título: são cadastros
  diferentes (valor informado × quantidade de títulos). Para migrar, cadastre o
  título e remova o antigo. Ver [`tesouro.md`](tesouro.md).

### Treasury americano

Renda Fixa Internacional também tem dois cadastros: **por valor** e o
**Treasury americano** (Bill, Note, Bond e TIPS), `treasury: true` com o
**CUSIP** em `symbol`. A quantidade é em **lotes de US$ 100 de valor de
face** (inteiros: o Tesouro americano emite em múltiplos de US$ 100), o preço
do lote é o preço sujo × index ratio (1 fora do TIPS) em dólar, pela curva par
do dia, e o valor entra em reais pelo câmbio como uma ação americana
(`currency: "USD"`, `price_source: "quote"`). Fontes, fórmulas e limites em
[`treasuries.md`](treasuries.md).

- O cadastro é em `POST /api/v1/us-treasuries` (abaixo); `POST /assets` com
  `intl_fixed_income` e `treasury: true` é `422`.
- `PATCH /assets/{id}` vale como em qualquer ativo por unidade: `quantity` em
  lotes inteiros (ajuste no livro), `manual_price` (em reais por lote) vence a
  curva, `listed_on_b3: true` é `422`. Compra e venda vão por `POST
  /transactions` em `USD` com `fx_rate`, por lote.
- Não passa pelo provedor nem pelo stream; `POST /quotes/refresh` o ignora. A
  rodada de hora em hora grava o preço do dia (o símbolo da cotação é
  `UST-<CUSIP>`) e avisa o stream.

#### `GET /api/v1/us-treasuries/{cusip}` (rota da pessoa, sem prefixo de carteira)

A prévia do cadastro: o título do CUSIP (do Fiscal Data, guardado) e a
avaliação de hoje. Sem a curva (ou, no TIPS, sem o CPI do dia) no Prumo, busca
o que falta para este título antes de responder (download condicional);
`no_curve` só sobra com a fonte fora do ar.

```json
{
  "security": {
    "cusip": "91282CJN2", "kind": "note", "name": "Treasury Note 4,375% 30/11/2028",
    "coupon_rate": 4.375, "issue_date": "2023-11-30", "dated_date": "2023-11-30",
    "maturity": "2028-11-30", "term": "5-Year",
    "next_coupon_dates": ["2027-05-31", "2027-11-30", "2028-05-31", "2028-11-30"],
    "ref_cpi_base": null
  },
  "valuation": {
    "date": "2026-12-01", "rate_source": "curve", "curve": "nominal", "extrapolated": false,
    "yield_percent": 4.832, "clean": 99.214512, "accrued": 0.012019, "dirty": 99.226531,
    "index_ratio": null, "index_ratio_source": null, "adjusted_clean": null, "adjusted_accrued": null,
    "value_per_lot": 99.226531, "current_yield": 4.41, "modified_duration": 1.87,
    "discount_rate": null
  },
  "unavailable_reason": null
}
```

- `kind`: `bill`, `note`, `bond` ou `tips`. `coupon_rate` em % ao ano (zero no
  Bill); no TIPS, sobre o principal corrigido, e `ref_cpi_base` é o CPI de
  referência da dated date.
- `valuation`: por US$ 100 de face, no dia da curva (`date`). `yield_percent` é
  o YTM (% ao ano, semestral; no Bill, a taxa de investimento; no TIPS, real);
  `clean`, `accrued` (juros acumulados, actual/actual) e `dirty = clean +
  accrued`; no TIPS são os reais, e `index_ratio`, `adjusted_clean` e
  `adjusted_accrued` trazem a correção; `index_ratio_source` diz de onde veio
  o CPI de referência do dia: `official` (publicado pelo Tesouro) ou
  `computed` (a regra do Tesouro, 31 CFR 356, Appendix B, com o CPI-U do BLS,
  enquanto o Fiscal Data não publica o dia; troca pelo oficial quando ele
  sai), `null` fora do TIPS. `value_per_lot` = sujo × index ratio
  (o preço do lote, em dólar). `current_yield` (%; `null` no Bill),
  `modified_duration` (anos), `discount_rate` (só no Bill, actual/360).
  `extrapolated`: o prazo ficou fora da curva e valeu a taxa da ponta.
- `valuation: null` com `unavailable_reason`: `no_curve` (ainda sem curva),
  `missing_index_ratio` (TIPS sem o CPI do dia, nem o publicado nem o
  calculável: o CPI-U de dois meses antes ainda não saiu ou o BLS não
  respondeu), `matured` ou `out_of_range`.
- CUSIP fora do formato ou com o dígito verificador errado é `422` antes de ir
  à fonte; CUSIP que o Tesouro não conhece, ou FRN (taxa flutuante, não
  coberto), `422` com o motivo; fonte fora do ar, `502 source_unavailable`.

#### `POST /api/v1/us-treasuries`

```json
{ "cusip": "91282CJN2", "face_value": 5000, "purchase_date": "2026-03-10", "purchase_price": 99.5, "fx_rate": 5.2, "score_override": 7 }
```

- `face_value`: dólares, múltiplos de 100 (vira `quantity = face ÷ 100`
  lotes); ausente ou 0 cadastra o título ainda não comprado (data e preço
  junto de face zero são `422`).
- `purchase_date` (a liquidação; padrão hoje, nunca no futuro nem antes da dated
  date) e `purchase_price` (o **preço limpo** pago por US$ 100 de face; no
  TIPS, o real) viram uma compra (`buy`) em `USD` no livro, datada, pelo
  **preço sujo** (limpo + juros acumulados até a data, × index ratio do dia no
  TIPS). `fx_rate` (reais por dólar) é opcional: sem ele vale o fechamento do
  dólar guardado até 7 dias antes da data (ou o de agora, se a compra é de
  hoje); sem nenhum, `422` pedindo o câmbio. Sem `purchase_price`, o saldo
  entra com custo desconhecido.
- Opcionais: `score_override` (0 a 10), `display_name` (padrão: o nome do
  título). Mesmo CUSIP na carteira: `409 asset_already_exists`.
- Responde `201` com o ativo no formato de `portfolio.assets[]`, já com o preço
  e os cupons (a curva e o CPI que faltam são buscados na hora; com a fonte fora
  do ar, nasce sem preço e a rodada seguinte completa).

#### `GET /api/v1/assets/{id}/us-treasury`

O bloco da aba "Título" da folha (vale em "Todas": a posição soma o mesmo CUSIP
das carteiras). `404` em ativo que não é Treasury.

```json
{
  "security": { "…": "como na consulta" },
  "valuation": { "…": "como na consulta" },
  "unavailable_reason": null,
  "position": {
    "lots": 50, "face_value": 5000, "value_usd": 4961.33, "fx_rate": 5.5,
    "value_brl": 27287.32, "maturity_principal_usd": 5000
  },
  "coupons": [
    { "pay_date": "2027-05-31", "per_lot_usd": 2.1875, "total_usd": 109.38, "total_brl": 601.59, "withholding_rate": 0 }
  ]
}
```

- `position`: lotes, valor de face, valor em dólar e em reais (câmbio da
  carteira) e o principal no vencimento (no TIPS, face × index ratio com o
  **piso** da face).
- `coupons`: os dos próximos 12 meses (pagamento de amanhã até 365 dias à
  frente, os mesmos que a estimativa de renda soma), com a quantidade de hoje
  (no TIPS, com o index ratio mais recente). `withholding_rate` é **0**: juro de Treasury pago
  a não residente é isento da retenção de 30% ("portfolio interest", IRC §
  871(h); IRS Publication 515).

### Ativo que a pessoa ainda não comprou

`quantity: 0` (ou `amount: 0`) é válido e é o jeito de montar a lista de
ativos que a pessoa quer ter. Com nota ≥ 0 e preço, o ativo entra na divisão do
aporte como qualquer outro — é assim que uma classe ainda vazia passa a
receber.

## Nota (`score`)

- Com `score_override` (0 a 10), a nota é ele (`score_source: "manual"`).
- Senão, numa classe com checklist com ao menos uma resposta: `sim − não`
  sobre as respostas dadas, **sem piso** (`score_source: "checklist"`): vai de
  −N a +N, N = perguntas respondidas, e pode ser negativa. Pergunta sem
  resposta não conta.
- Senão, o ativo **nunca foi avaliado**: `score` vem `0` com
  `score_source: "none"` — é "sem nota", não nota 0.

`score` é um inteiro com sinal (número JSON). No aporte, dentro da classe, a
nota vira **peso** ([`alocacao.md`](alocacao.md#4-dentro-da-classe-a-nota-vira-peso-e-o-peso-vira-fatia)):
nota ≥ 0 pesa `nota + 1` (nota 0 recebe, com peso 1); nota negativa pesa 0 e
fica fora do aporte (aviso `assets_with_negative_score`); sem nota também fica
fora (aviso `assets_without_score`). Notas 10, 5, 0 e −3 na mesma classe: pesos
11, 6, 1 e 0 — 61,1%, 33,3%, 5,6% e 0%.

A nota não é gravada: sai das respostas e de `score_override` a cada leitura.
No banco só ficam as respostas e `score_override` (`smallint`, de 0 a 10).

**Respostas automáticas** ([respostas-automaticas.md](respostas-automaticas.md)):
a pergunta ligada a uma regra (`auto_rule`) tem a resposta do dado público em
`auto_answers`. As respostas que entram na conta são as da pessoa (`answers`,
que vencem sempre) e, **só nas perguntas que ela deixou em branco**, a
automática que diz Sim ou Não. Automática sem resposta (`answer: null`) não
pesa. Quem respondeu tudo à mão tem a mesma nota de antes.

## Erros

[RFC 9457](https://www.rfc-editor.org/rfc/rfc9457), `application/problem+json`:

```json
{
  "type": "urn:prumo:error:targets_must_sum_100",
  "title": "As metas precisam somar 100%",
  "status": 422,
  "detail": "A soma enviada foi 95%.",
  "code": "targets_must_sum_100"
}
```

Alguns problemas levam **membros de extensão** (RFC 9457 § 3.2) ao lado de
`code`, cada um no seu campo, para a tela montar a frase sem ler o `detail`:
hoje, os do benchmark do Rastreador (`benchmark` e `gap`; abaixo).

| `code` | status | quando |
|---|---|---|
| `unauthenticated` | 401 | sem token, token inválido ou de outra aplicação |
| `validation_failed` | 422 | corpo com campo fora do domínio (detalhe diz qual) |
| `targets_must_sum_100` | 422 | metas que não somam 100 |
| `asset_already_exists` | 409 | mesmo símbolo duas vezes na mesma classe |
| `exceeds_position` | 422 | lançamento que deixaria a posição negativa em alguma data (ver [Lançamentos](#lançamentos)) |
| `not_found` | 404 | id que não existe ou não é da pessoa |
| `portfolio_required` | 422 | escrita (ou rota de uma carteira só) com `/portfolios/all/…` (ver [Carteiras](#carteiras)) |
| `unreadable_file` | 422 | planilha que quebrou o leitor no servidor (só `POST /imports/b3/*`; o detalhe cita só o nome do arquivo) |
| `payload_too_large` | 413 | envio de planilhas acima de 10 MiB (só `POST /imports/b3/*`); no `/mcp`, pedido acima de 16 MiB (ver [mcp.md](mcp.md#travas)) |
| `preview_stale` | 409 | `POST /imports/b3/commit` com um `digest` que não é o do plano refeito agora (a carteira ou as planilhas mudaram desde a prévia) |
| `import_blocked` | 422 | `POST /imports/b3/commit` com conflito ou classe por confirmar (o detalhe só conta quantos) |
| `quote_provider_unavailable` | 502 | busca de símbolo sem resposta do provedor |
| `tax_year_not_covered` | 422 | IR de um ano sem regra cadastrada (hoje só 2025 e 2026); nunca a regra de outro ano |
| `tax_year_before_balance` | 422 | IR de um ano antes do saldo de prejuízo informado |
| `tax_book_invalid` | 422 | o livro não fecha para o IR (o detalhe diz o ticker) |
| `not_taxed` | 404 | rota `/tax/*` de uma carteira sem titular no IR (ver [IR por titular](#ir-por-titular)) |
| `taxpayer_name_taken` | 409 | titular com o nome de outro titular da pessoa |
| `taxpayer_is_self` | 422 | `DELETE /taxpayers/{id}` do titular "Eu" |
| `taxpayer_in_use` | 409 | `DELETE /taxpayers/{id}` de titular que ainda tem carteira |
| `portfolio_name_taken` | 409 | `POST`/`PATCH /portfolios` com o nome de outra carteira da pessoa |
| `portfolio_limit` | 422 | `POST /portfolios` com a pessoa já no limite de carteiras |
| `first_portfolio_not_archivable` | 422 | `PATCH /portfolios/{id}` arquivando a carteira 1 |
| `study_list_full` | 422 | `POST /study-list` com 100 papéis na lista e um símbolo novo (quem já está troca de classe; ver [Lista de estudo](#lista-de-estudo-dos-eua-apiv1study-list)) |
| `asset_in_portfolio` | 409 | responder ou limpar pela rota de estudo um ativo que está em alguma carteira (lá a resposta vai por `PATCH /assets/{id}`; ver [Respostas do questionário](#respostas-do-questionário-estudo-histórico-e-desfazer)) |
| `answer_changed` | 409 | `POST /market/answers/undo` de uma mudança cuja resposta já mudou de novo depois dela |
| `benchmark_unknown` | 422 | `POST /market/screen` (e o filtro guardado) com um `benchmark`/`beat` que não é índice, CDI nem ação, unit, FII ou ETF da B3; extensão `benchmark` (o que veio, até 20 caracteres) |
| `benchmark_without_return` | 422 | `POST /market/screen` com um papel escolhido como benchmark sem retorno total no período; extensões `benchmark` (o ticker) e `gap` (o motivo, de [mercado.md](mercado.md#sem-número-os-motivos)) |
| `benchmark_unavailable` | 422 | `POST /market/screen` com um índice ou o CDI escolhido como benchmark ainda sem número no período; extensões `benchmark` (`IBOV`...) e `gap`. O padrão da classe sem número **não** recusa (ver o Rastreador) |
| `mcp_disabled` | 404 | `/mcp` num servidor sem o MCP configurado (ver [mcp.md](mcp.md)) |
| `darf_not_due` | 422 | marcar como pago um DARF que o Prumo não apurou a pagar |
| `too_many_requests` | 429 | pedido repetido cedo demais (só `POST /alerts/test`) |
| `telegram_unavailable` | 502 | o Telegram não aceitou o envio (só `POST /alerts/test`; ver [Alertas](#alertas)) |
| `internal` | 500 | o resto (detalhe genérico; o log tem o porquê) |

## Ordenar no servidor

Lista que o servidor pagina ou corta num teto é ordenada **no servidor, antes
do corte**: a ordem vale sobre o conjunto inteiro do filtro, e o teto escolhe
quais linhas entram depois dela (ordenar os proventos por valor traz os 30
maiores de todos, não os maiores dos 30 mais recentes). Vale para a régua da
Cesta ([`GET /strategies/candidates`](#get-apiv1strategiescandidatesclassbr_reitsobjective_idpage1page_size1000)),
o Rastreador ([`POST /market/screen`](#post-apiv1marketscreen), com os nomes no
corpo) e as listas com teto: [`GET /income`](#get-apiv1income),
[`GET /contributions`](#get-apiv1contributions),
[`GET /contributions/days` e `/entries`](#get-apiv1contributionsdays) (estas
paginam: `page`, `page_size`),
[`GET /news`](#get-apiv1newslistholdingsfollowsmarketsymbolpetr4per_symbol2days30limit100),
[`GET /assistants/activity`](#get-apiv1assistantsactivityperiod7d30dallviewanswersaccesschanges),
o [histórico de respostas](#get-apiv1marketassetssymbolanswersevents-e-get-apiv1marketussymbolanswerseventsclass)
e [`GET /cash`](#get-apiv1cash). Cada rota lista as próprias chaves.

- **`sort`**: a chave do campo. **`direction`**: `asc` ou `desc`.
- **Sem `sort`**: a resposta é a de sempre (mesma ordem, mesmo corte).
- **Custo, nas listas com teto**: pedir por nome a ordem em que a rota já lê
  não lê mais do que sem `sort` (o teto fica no banco). É a ordem de sem
  `sort`, da data mais nova; no "A receber" de `GET /income`, `pay_date`
  `asc`; em `GET /news`, `published_at` `desc`, com o corte contando
  manchetes. Outra ordem lê o conjunto inteiro do filtro (da pessoa, no
  período ou alcance pedido) para ordenar antes de cortar.
- **Sem `direction`**: a primeira direção do tipo da chave: número e data do
  maior (`desc`), texto e lista fixa do começo (`asc`). Exceções escritas na
  rota (a data do "A receber" abre da mais próxima).
- **Vazio no fim** nos dois sentidos (sem número, sem veículo, assistente sem
  nome).
- **Empate**: a ordem de sem `sort`, escrita em cada rota.
- **Texto**: sem acento e sem caixa, com os números pelo valor (`BOVA9` antes de
  `BOVA11`; `Lote 007` empata com `lote 7`).
- **Tipo que vira ordem** (tipo de provento, de movimento, resultado de acesso):
  uma lista fixa, escrita na rota.
- **Recusa**: `422 validation_failed`, como todo parâmetro inválido da API, com
  o `detail` dizendo qual:

  | caso | `detail` |
  |---|---|
  | chave que a rota (ou a visão) não tem | `Valor desconhecido em sort: preco.` |
  | sentido fora de `asc`/`desc` | `Valor desconhecido em direction: up.` |
  | `direction` sem `sort` | `direction vai junto com sort.` |

  O histórico de respostas é a exceção do último caso: a única chave é `at`, e
  `direction` sozinho basta. O Rastreador mantém o contrato do corpo (sem
  `sort`, `direction` não recusa nada; ver a rota).

## Rotas

### `GET /api/v1/info` (sem autenticação)

```json
{ "version": "0.1.0", "commit": "a1b2c3d" }
```

### `GET /api/v1/me`

```json
{ "email": "pessoa@exemplo.com" }
```

### `GET /api/v1/portfolio`

A tela inteira numa chamada.

```json
{
  "total_value": 120000.0,
  "quotes_updated_at": "2026-11-25T12:00:00Z",
  "classes": [
    {
      "asset_class": "br_reits",
      "target_percent": 5.0,
      "current_value": 9890.65,
      "current_percent": 8.24,
      "asset_count": 7,
      "eligible": true
    }
  ],
  "assets": [
    {
      "id": "8f0c…",
      "asset_class": "br_reits",
      "symbol": "KNRI11",
      "display_name": "Kinea Renda Imobiliária",
      "listed_on_b3": true,
      "treasury": false,
      "quantity": 10,
      "unit_price": 142.0,
      "manual_price": null,
      "ceiling": { "method": "manual", "value": 150.0, "unavailable_reason": null },
      "currency": "BRL",
      "price_source": "quote",
      "quote_updated_at": "2026-11-25T12:00:00Z",
      "current_value": 1420.0,
      "class_percent": 14.36,
      "ideal_class_percent": 22.22,
      "score": 6,
      "score_source": "checklist",
      "score_override": null,
      "answers": { "4c1e…": true, "9a77…": false },
      "auto_answers": {
        "9a77…": {
          "rule": "vacancy_below_10",
          "answer": true,
          "evidence": {
            "source": "cvm_fund_quarterly",
            "period": { "from": "2026-09-30", "to": "2026-09-30" },
            "facts": [{ "label": "vacância física", "value": "0.05", "unit": "percent", "key": true }],
            "reason": null
          },
          "computed_at": "2026-12-01T10:00:00Z"
        }
      },
      "auto_changes": [],
      "sector": "Tijolo",
      "subsector": null,
      "segment": "Multicategoria",
      "average_price": 130.0,
      "cost_basis": 1300.0,
      "unrealized_gain": 120.0,
      "realized_gain": 0.0,
      "return_percent": 9.23,
      "tax_instrument": "real_estate_fund",
      "tax_instrument_default": "real_estate_fund",
      "questionnaire": {
        "kind": "real_estate",
        "checklists": ["real_estate"],
        "why": "class",
        "chosen": null,
        "etf": null,
        "venue": "b3",
        "options": ["real_estate", "etf_broad", "etf_sector", "etf_fixed_income", "etf_crypto"],
        "offer": false,
        "lending": null
      }
    }
  ],
  "profit": {
    "unrealized": 120.0,
    "realized": 0.0,
    "income_received": 85.0,
    "total": 205.0,
    "partial": false,
    "partial_assets": [],
    "removed_assets": false
  },
  "checklists": {
    "stocks": [{ "id": "…", "position": 1, "prompt": "…" }],
    "real_estate": [{ "id": "…", "position": 1, "prompt": "…" }],
    "etf_core": [{ "id": "…", "position": 1, "prompt": "…" }],
    "etf_broad": [],
    "etf_sector": [],
    "etf_fixed_income": [],
    "etf_crypto": [],
    "etf_foreign": [],
    "etf_feeder": []
  }
}
```

- `eligible`: a classe tem pelo menos um ativo avaliado com nota ≥ 0 e com
  preço > 0 (a fatia na composição-alvo). O teto e o limite de concentração não entram
  aqui: o teto depende das referências do dia (que só o plano resolve) e vai
  por ativo (`ceiling`) e no plano; o limite depende do valor do aporte.
- `ceiling`: o teto de preço que a pessoa escolheu, com o valor de hoje (`null`
  = sem teto). Ver [Teto de preço](#teto-de-preço-ceiling). Acima do valor, ou
  com o método sem valor, o ativo fica fora do aporte
  ([`alocacao.md`](alocacao.md#teto-de-preço-por-ativo-ceiling)).
- `price_source`: `quote` (cotação automática), `manual` (`manual_price`
  vence a cotação) ou `missing` (sem preço — vale 0 e não recebe aporte).
- `unit_price` já vem em reais. `currency` é a moeda da cotação original.
- `class_percent`: quanto o ativo representa dentro da própria classe.
- `ideal_class_percent`: a fatia que o motor mira para o ativo dentro da
  classe — `peso ÷ soma dos pesos` dos ativos que recebem aporte, com peso =
  nota + 1 (passo 4 de [`alocacao.md`](alocacao.md)), de 0 a 100, com duas casas. É
  a mesma função do motor (`ideal_class_percents`), não uma segunda fórmula.
  Ativo sem nota, de nota negativa ou sem preço vale `0`; numa classe com ao
  menos um ativo que recebe, a soma
  dos ideais é 100 (com a folga do arredondamento). O ideal não depende de
  quanto se aporta nem do valor dos ativos: muda com a nota e com o ativo
  ganhar ou perder preço. Também **não** muda com o teto (`ceiling`): o ideal é a
  composição-alvo pela nota, e o teto é filtro temporário de compra (o ativo
  acima dele mantém o ideal e só fica fora do aporte de hoje).
  - **O selo "abaixo do ideal" é da tela**, não do servidor: ele compara o
    valor do ativo com o ideal, e o valor muda ao vivo. A tela mede o ativo
    entre os ativos da classe que recebem (`ideal_class_percent > 0`),
    como o motor faz, e acende o selo quando falta mais de 0,5 ponto
    percentual para o ideal (a folga evita o selo piscar a cada preço novo).
    Por isso o evento `prices` leva `ideal_class_percent` junto de
    `current_value`: o selo e o "N ativos abaixo do ideal" do topo se acertam
    sozinhos, sem novo `GET /portfolio`.
- `quote_updated_at`: de quando é o preço — a hora do negócio que o formou,
  não a hora em que o Prumo buscou. Na B3 fica uns 15 minutos para trás (o
  dado gratuito da bolsa sai atrasado); fora do pregão, é a do último
  negócio. Ativo em moeda estrangeira leva a mais velha entre a do preço e a
  do câmbio. `quotes_updated_at` é a mais velha da carteira.
- `sector`, `subsector`, `segment`: onde o papel está, de fonte pública (ver
  [Saúde da carteira](#saúde-da-carteira)). Em `br_stocks` é a Classificação
  Setorial da B3 (setor, subsetor, segmento); em `br_reits`, `sector` é o
  **tipo** do fundo (`Tijolo`, `Papel`, `Fundo de fundos` ou `Híbrido`) e
  `segment` o que o administrador declara à CVM. Nulos nas outras classes e
  enquanto a fonte não respondeu ou não conhece o papel: a carteira nunca
  falha por isso.
- `quantity` é a soma do livro do ativo ([Lançamentos](#lançamentos)).
- `questionnaire`: qual questionário dá a nota do ativo e por quê (ver
  [Questionário do ativo](#questionário-do-ativo)).
- `checklists` traz todas as partes (`stocks`, `real_estate` e as sete de ETF);
  servidor de antes do ETF manda só as duas primeiras.
- Do livro, em reais (`null` = desconhecido, diferente de zero):
  - `average_price`: custo ÷ quantidade. `null` sem posição, com custo
    desconhecido e sempre em renda fixa por valor (lá não há "unidade").
  - `cost_basis`: custo total da posição (em renda fixa por valor, o aplicado).
  - `unrealized_gain`: `current_value − cost_basis`. `null` sem preço ou sem
    custo.
  - `realized_gain`: lucro realizado acumulado nas vendas, resgates e
    amortizações.
  - `return_percent`: `unrealized_gain ÷ cost_basis × 100`, duas casas. `null`
    com custo desconhecido ou zero.

#### `profit`: lucro total

`total = realized + unrealized + income_received` — o ganho de capital
(realizado e não realizado) mais os proventos recebidos. Tudo em reais. A conta
é `backend/src/domain/profit.rs`.

- `unrealized`: a soma do `unrealized_gain` dos ativos com posição, custo e
  preço conhecidos.
- `realized`: a soma do `realized_gain` dos ativos (inclusive os já zerados).
- `income_received`: o líquido dos proventos com `pay_date` até hoje (dia de
  Brasília), de qualquer ativo — também dos que já saíram da carteira. O que
  ainda vai cair não entra.
- **O que não se sabe fica de fora, e é dito.** `partial` é `true` quando algum
  ativo não entrou inteiro, e `partial_assets` lista quem: `{ asset_id, label,
  reason }` com `reason` `unknown_cost` (posição de custo desconhecido: falta o
  preço médio), `unknown_realized` (uma venda saiu de custo desconhecido) ou
  `missing_price` (sem cotação). O ativo conta com o que se sabe dele e nunca
  vira zero ou estimativa. A tela escreve "Lucro total (parcial)".
- `removed_assets`: há venda de um ativo que já saiu da carteira. O lançamento
  fica no livro, mas sem o ativo não há como refazer a posição dele, então o
  ganho realizado dessa venda **não entra** no total. Os proventos dele entram.
- O bloco também vai no evento `prices` do stream (`profit`): o ganho não
  realizado muda com o preço.

### `GET /api/v1/portfolio/stream`

A carteira ao vivo, em [Server-Sent Events](https://html.spec.whatwg.org/multipage/server-sent-events.html)
(`text/event-stream`). Abra com `new EventSource("/api/v1/portfolio/stream")`.

```text
event: prices
data: {"total_value":120080.0,"quotes_updated_at":"2026-11-25T13:44:58Z","classes":[…],"assets":[…]}
retry: 3000
```

- Um evento `prices` sai **na hora** da conexão e outro sempre que muda um
  preço de que a carteira depende (do ativo ou do câmbio dele). Só sai evento
  quando algum número mudou.
- `classes` tem a forma de `GET /portfolio`; cada item de `assets` traz só
  `id`, `unit_price`, `currency`, `price_source`, `quote_updated_at`,
  `current_value`, `class_percent`, `ideal_class_percent`, `unrealized_gain` e
  `return_percent` — o que muda com o preço (o ideal muda quando um ativo
  ganha ou perde preço e entra ou sai da divisão; ganho e rentabilidade andam
  com o valor de hoje) —, e o evento leva também o bloco `profit` inteiro (o
  lucro total anda com o ganho não realizado). O resto (preço médio, custo, lucro realizado, notas) a
  tela já tem do `GET /portfolio`.
- Comentário de keep-alive (`: keep-alive`… ) a cada 15 s, para proxy nenhum
  derrubar a conexão parada.
- O servidor **fecha** a conexão quando a credencial do Access vence e
  quando o processo vai encerrar (deploy). O `EventSource` reconecta em 3 s
  (`retry`); com a sessão vencida, a reconexão recebe o redirecionamento do
  Access e o navegador desiste — o app tenta de novo com espera crescente.
- De onde vêm os preços: o streamer do Yahoo (o WebSocket da página deles)
  para B3, EUA, cripto e dólar, gravado no banco a cada segundo; e o `chart`,
  a cada 15 minutos, para todo o resto e para moeda e nome. Vale o negócio
  mais recente, venha de onde vier. Medido em 25/11/2026: B3 com 15 minutos
  de atraso (tempo real na B3 exige licença paga de distribuidor), EUA e
  câmbio com 1–2 s, cripto a cada ~5 s. Nos EUA o streamer inclui o pré e o
  pós-mercado.
- O streamer traz também o volume do dia de cada papel, gravado com a cotação
  ([mercado.md](mercado.md#o-volume-do-dia-ao-vivo)). Ele não sai neste fluxo e
  não provoca evento.

### `PUT /api/v1/goals`

```json
{ "targets": { "br_stocks": 33, "intl_stocks": 33, "br_reits": 5, "crypto": 5, "fixed_income": 24 } }
```

Classe ausente vale 0. Cada valor entre 0 e 100, até duas casas. A soma tem de
ser 100 — senão `422 targets_must_sum_100`. Responde `200` com
`{ "targets": { …as sete classes… } }`. Quando o conjunto muda, o servidor também
grava uma versão no histórico das metas (ver `GET /history/allocation`); gravar o
mesmo conjunto de novo não cria versão, e duas mudanças no mesmo dia (Brasília)
ficam com a última.

### `POST /api/v1/assets`

Por unidade:

```json
{ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10 }
```

Por valor:

```json
{ "asset_class": "fixed_income", "display_name": "Tesouro IPCA+ 2035", "amount": 50000, "score_override": 7 }
```

Negociado na B3 numa classe de fora dela:

```json
{ "asset_class": "crypto", "symbol": "QBTC11", "quantity": 0, "listed_on_b3": true, "score_override": 7 }
```

Título do Tesouro Direto (ver [Título do Tesouro Direto](#título-do-tesouro-direto-treasury)):

```json
{ "asset_class": "fixed_income", "symbol": "TD-IPCA-20350515", "treasury": true, "quantity": 0.35, "score_override": 6 }
```

Opcionais em todos: `display_name`, `manual_price` e `ceiling` (só por
unidade; em renda fixa por valor são `422`), `score_override`, `listed_on_b3`,
`treasury`. `ceiling` é a escolha do teto ([Teto de preço](#teto-de-preço-ceiling));
ausente ou `null`, o ativo nasce **sem teto**. `quantity`/`amount` ausente vale
0. Na B3 e nas ações americanas a quantidade é inteira; no Tesouro, em
centésimos (até duas casas).

Com o custo de entrada (opcional):

```json
{ "asset_class": "br_reits", "symbol": "KNRI11", "quantity": 10, "average_price": 130 }
{ "asset_class": "fixed_income", "display_name": "CDB ficticio", "amount": 52000, "invested": 50000 }
```

Com quantidade, o ativo nasce com um saldo inicial (`opening`) no livro,
datado hoje:
- por unidade (inclusive título do Tesouro), `average_price` (em reais, > 0)
  é o preço do saldo inicial; sem ele, o custo fica **desconhecido** até a
  pessoa informar;
- por valor, `invested` (> 0) é quanto foi aplicado: o saldo inicial é o
  aplicado (preço 1) e a diferença até `amount` entra como `adjustment` — o
  rendimento, que não é custo. Sem ele, custo desconhecido.
- `average_price` em renda fixa por valor, `invested` em ativo com cotação ou
  qualquer um dos dois com quantidade 0 é `422`.

O símbolo é normalizado para
maiúsculas, sem `.SA`. Responde
`201` com o ativo no mesmo formato de `portfolio.assets[]`. Mesmo símbolo na
mesma classe: `409 asset_already_exists`.

`bring_study_answers` (opcional, padrão `false`): com `true`, as respostas de
estudo do símbolo ([Respostas do questionário](#respostas-do-questionário-estudo-histórico-e-desfazer))
que são de perguntas do questionário do ativo novo são copiadas para ele, num
lote do histórico (`action: "from_study"`); as de estudo continuam guardadas
(servem para outra carteira). A resposta traz `answers_copied` (quantas foram
copiadas; `0` sem o campo, sem resposta de estudo ou em ativo sem
questionário).

### `PATCH /api/v1/assets/{id}`

Qualquer subconjunto de:

```json
{
  "quantity": 26,
  "amount": 52000,
  "display_name": "Kinea Renda",
  "manual_price": null,
  "score_override": null,
  "ceiling": { "method": "graham" },
  "answers": { "4c1e…": true, "9a77…": null },
  "listed_on_b3": true,
  "tax_instrument": "etf",
  "questionnaire": "etf_broad"
}
```

`quantity`/`amount` diferente da atual grava um `adjustment` no livro, datado
hoje, com a diferença (o custo não muda). Compra e venda vão por `POST
/transactions`, com data e preço.

`null` em `manual_price`/`score_override` limpa o campo; `"ceiling": null` tira o
teto (ausente, fica como está). O campo antigo `max_price` não existe mais e é
`422` como qualquer campo desconhecido. Em `answers`, `true`/
`false` grava e `null` apaga a resposta; cada resposta que muda entra no
histórico (um lote por pedido, `origin: "app"`; ver
[Respostas do questionário](#respostas-do-questionário-estudo-histórico-e-desfazer)).
Trocar `listed_on_b3` cota o ativo no
mercado novo na hora; se a unidade passa a ser inteira, a quantidade que fica
(a enviada ou a atual) tem de ser inteira. Responde `200` com o ativo.

`tax_instrument` escolhe o instrumento fiscal (ver [Impostos](#impostos));
`null` volta ao padrão. Sem escolha da pessoa, o instrumento segue o padrão
quando `listed_on_b3` ou o nome mudam; com escolha, fica.

`questionnaire` é o "Trocar tipo": um dos `questionnaire.options` do ativo
(`stocks`/`real_estate`, o da classe, ou `etf_broad`, `etf_sector`,
`etf_fixed_income`, `etf_crypto`); `null` volta ao padrão do Prumo. Outro valor:
`422`. As respostas não são apagadas: voltar ao questionário anterior traz a
nota de volta. `answers` no mesmo pedido vale para o questionário novo.

### `DELETE /api/v1/assets/{id}`

`204`. As respostas do questionário do ativo apagado (B3 e EUA) voltam para as
respostas de estudo do símbolo, num lote do histórico (`action:
"from_portfolio"`, "veio da carteira"); pergunta que já tinha resposta de estudo
fica com a da carteira, e o lote se desfaz como os outros.

### Teto de preço (`ceiling`)

O teto é **escolha da pessoa** e é opcional: o Prumo informa, nunca impõe nem
preenche sozinho (ativo novo nasce sem teto). No pedido (`POST` e `PATCH
/assets`), `ceiling` é uma de:

```json
{ "ceiling": null }
{ "ceiling": { "method": "graham" } }
{ "ceiling": { "method": "manual", "value": 30.5 } }
```

- `method` de referência — grava-se **o método**, e o valor é recalculado a cada
  leitura com o balanço, os proventos e as taxas de hoje
  ([`analise.md`](analise.md#referências-de-preço)):
  - Ações Nacionais: `bazin`, `graham` ou `combined` (o menor dos dois);
  - FIIs: `nav` (valor patrimonial por cota), `fund_yield` (Rendimento) ou
    `combined` (o menor dos dois).
- `manual`: valor próprio, fixo, em reais por unidade, maior que zero (`value`
  obrigatório; com método, `value` é `422`). Vale em qualquer ativo com preço
  por unidade (exterior, cripto, título do Tesouro).
- Método de outra família (Graham em FII, VP em ação) ou de classe sem
  referência (cripto, EUA, ETF/BDR noutras classes) é `422 validation_failed`,
  com a mensagem sem acento. Renda fixa por valor não tem teto (`422`). O banco
  garante que método e valor próprio não coexistem.

Na resposta (o ativo, a Análise e as referências), o teto vem com o valor de hoje:

```json
"ceiling": { "method": "graham", "value": 27.43, "unavailable_reason": null }
"ceiling": { "method": "graham", "value": null, "unavailable_reason": "loss" }
"ceiling": { "method": "manual", "value": 30.5, "unavailable_reason": null }
"ceiling": null
```

Método **sem valor hoje** nunca vira "sem teto": `value` é `null` e
`unavailable_reason` diz por quê, e o ativo fica fora do aporte
(`asset_ceiling_unavailable` no plano). Os motivos (os mesmos das referências,
campo `gap`):

| Código | Quando |
|---|---|
| `no_dividends` | sem provento por cota no período (Bazin, Rendimento) |
| `no_fundamentals` | sem os dados da CVM (lucro e patrimônio por ação; o VP do FII) |
| `loss` | lucro por ação zero ou negativo (Graham) |
| `negative_equity` | patrimônio por ação (ou por cota) zero ou negativo |
| `unit` | Graham de uma unit: o preço é de uma cesta de ações e o LPA é por ação ("pelas duas" da unit é o Bazin) |
| `unknown_fund_type` | o tipo do FII não é conhecido (Rendimento) |
| `no_composition` | FII híbrido sem a composição da carteira (Rendimento) |
| `no_market_rate` | falta o juro real do Tesouro ou o CDI de 12 meses (Rendimento) |
| `non_positive_target` | o alvo de rendimento saiu zero ou negativo |
| `no_reference` | "pelas duas" sem nenhuma das duas |

### Questionário do ativo

Lógica, tipos e limiares em [questionario-etf.md](questionario-etf.md).
`assets[].questionnaire` em `GET /portfolio`:

- `kind`: `stocks`, `real_estate`, `etf_broad`, `etf_sector`,
  `etf_fixed_income`, `etf_crypto` ou `null` (sem questionário: só a nota
  manual, como cripto e renda fixa que não são ETF).
- `checklists`: as partes na ordem da tela (`etf_core`, o bloco,
  `etf_foreign`, `etf_feeder`); a nota é Sim − Não sobre as perguntas delas.
- `why`: `class` (o da classe), `etf` (é ETF, o tipo sugerido), `chosen` (a
  pessoa escolheu) ou `frozen` (é ETF, mas já tinha resposta no questionário
  da classe: fica nele até a pessoa trocar).
- `chosen`: a escolha da pessoa, ou `null` (o padrão do Prumo).
- `etf`: `null` quando o Prumo não reconhece o ativo como ETF; senão
  `{ venue: "b3" | "bdr" | "us", evidence, fund_name, suggested }`, com
  `evidence` `b3_list`, `b3_list_fixed_income`, `bdr_code`,
  `tax_instrument`, `index_fund_name`, `listed_outside_stocks` ou
  `yahoo_etf`.
- `venue`: o mercado do ETF se a pessoa escolher o de ETF (decide o
  complemento internacional e os fatos da faixa "O que a regra garante").
- `options`: o que "Trocar tipo" oferece.
- `offer`: ETF congelado no da classe sem escolha da pessoa — a tela avisa e
  oferece a troca.
- `lending`: quanto da carteira do ETF da B3 está emprestado a terceiros, na
  carteira mensal da CVM (CDA): `{ share, reference }`, `share` em fração
  (0.031 = 3,1%) e `reference` o mês da carteira (data ISO). `null` fora da
  B3, sem a carteira do fundo no Prumo, com posição confidencial no mês ou
  carteira com mais de 150 dias ([dados-etf.md](dados-etf.md)).

#### `GET /api/v1/assets/{id}/questionnaire-preview?kind=etf_broad`

"Ver como fica": a nota e o peso do ativo hoje e no questionário `kind`, sem
gravar nada. `kind` fora de `options`: `422`; ativo de outra pessoa: `404`.

```json
{
  "asset_id": "…",
  "from": {
    "kind": "stocks", "checklists": ["stocks"], "score": 0, "score_source": "checklist",
    "weight": 1, "class_share": 0.25, "questions": 8, "answered": 2
  },
  "to": {
    "kind": "etf_broad", "checklists": ["etf_core", "etf_broad"], "score": 1, "score_source": "checklist",
    "weight": 2, "class_share": 0.4, "questions": 9, "answered": 1
  },
  "manual": false
}
```

`weight` é o peso no aporte (nota + 1; 0 sem nota ou com nota negativa);
`class_share` é a fatia do ativo na classe pelo peso (fração, quatro casas;
`null` sem peso nenhum na classe); `answered` conta as respostas da pessoa e as
automáticas que valem. `manual: true`: a nota manual vence nos dois lados.

### `GET /api/v1/assets/{id}/references`

As referências de preço e o teto de **um** ativo, para a escolha do teto na
folha dele. Mesmo formato do bloco `references` de [`GET /analysis`](#get-apiv1analysis),
com as listas só com esse ativo (as duas vazias para quem não tem referência:
exterior, cripto, renda fixa). Ativo de outra pessoa: `404`. Só lê o que já está
guardado, sem rede.

### Checklists

- `POST /api/v1/checklists/{checklist}/questions` — `{ "prompt": "…" }` → `201`
  com `{ "id", "position", "prompt", "auto_rule" }` (entra no fim). A pergunta
  que pede uma regra que o Prumo tem (tema, comparação e limiar no texto) já
  nasce com ela ([respostas-automaticas.md](respostas-automaticas.md)).
- `PATCH /api/v1/checklist-questions/{id}` — `{ "prompt"?: "…", "auto_rule"?:
  "código" | null }` → `200` (ao menos um dos dois). Editar o texto não tira a
  regra; `"auto_rule": null` tira ("só você responde"). Regra desconhecida ou de
  outro checklist: `422`.
- `DELETE /api/v1/checklist-questions/{id}` → `204` (as respostas vão junto).
- `POST /api/v1/checklists/{checklist}/reset` → `200` com a lista padrão
  (apaga as perguntas da pessoa e as respostas delas, as de estudo também; o
  histórico fica, com a pergunta como `null`).
- `GET /api/v1/checklists/{checklist}/reset-preview` → `200
  { "study_answers_affected": 34 }`: quantas respostas de estudo o "Restaurar
  padrão" apagaria (a confirmação conta).

`{checklist}` é `stocks`, `real_estate` ou uma parte do questionário de ETF
(`etf_core`, `etf_broad`, `etf_sector`, `etf_fixed_income`, `etf_crypto`,
`etf_foreign`, `etf_feeder`). Cada pergunta traz `auto_rule` (o código da regra
que responde sozinha, ou `null`).

### Respostas automáticas

Regras, fontes e limites em [respostas-automaticas.md](respostas-automaticas.md).

- `GET /api/v1/auto-rules` (da pessoa, sem prefixo de carteira) →
  `{ "stocks": [{ "code", "label" }], "real_estate": [...], "etf_core": [...], … }`:
  as regras de cada checklist em linguagem comum (a lista de Ajustes ›
  Critérios), uma chave por checklist (as sete de ETF incluídas, vazias onde
  não há regra).
- Em cada ativo de `GET /portfolio`:
  - `auto_answers`: `{ id da pergunta: { rule, answer: true | false | null,
    evidence, computed_at } }`, para toda pergunta do checklist do ativo ligada
    a uma regra. `evidence` é `{ source, period: { from, to } | null, facts:
    [{ label, value, unit, key }], reason }`: `value` vem como texto (decimal com
    ponto, data ISO ou o texto da fonte); `unit` é `percent` (fração), `multiple`,
    `brl`, `count`, `years`, `date` ou `text`; `key` marca os números da linha
    curta; `reason` (só no branco) é `not_listed_on_b3`, `no_cvm_data`,
    `pending`, `insufficient_history`, `stale_data`, `not_applicable`,
    `missing_figure`, `young_registration`, `no_registration_date`,
    `private_control`, `no_control_data`, `mixed_dividends`, `no_dividend_data`,
    `no_quote`, `no_traded_value`, `wrong_kind`, `etf_data_pending` (ETF sem
    símbolo, ou da lista da B3 ainda sem o CNPJ), `not_an_etf`, `index_not_open`, `confidential_portfolio`,
    `no_ledger_data`, `estimate_near_threshold`, `not_an_index_fund`,
    `no_open_data`, `feeder_fund` ou `unadjusted_price` (as de ETF em
    [dados-etf.md](dados-etf.md)). `source` ganhou `yahoo_chart` (o primeiro
    pregão do ETF dos EUA), `cvm_fund_registry`, `cvm_portfolio`,
    `cvm_expense_estimate`, `b3_price_tracking`, `sec_ncen`,
    `sec_risk_return` e `sec_nport`. `computed_at` nulo: sem cache
    (fora da B3, ou o primeiro cálculo ainda não rodou: `reason: "pending"`).
  - `auto_changes`: as mudanças da automática no último ano, só nas perguntas
    que contam na nota hoje (ligadas e sem resposta da pessoa), da mais nova
    para a mais velha: `{ question_id, rule, previous, answer,
    previous_evidence, evidence, changed_at }`.
- `POST /api/v1/portfolios/{pid}/auto-answers/adopt` — "usar o dado" em lote.
  Corpo `{ "apply": false | true, "asset_ids"?: [uuid] }` (sem `asset_ids`, a
  carteira inteira; ativo que não é da carteira: `404`; "Todas": `422
  portfolio_required`). Com `apply: false` só a prévia; com `true` apaga as
  respostas da pessoa nas perguntas em que o dado responde Sim ou Não. Resposta:
  `{ applied, handed_over, changed, scores_changed, assets: [{ asset_id, label,
  score_before, score_source_before, score_after, score_source_after, changed,
  handovers: [{ question_id, prompt, from, to }] }] }`. Ativo sem nada a
  entregar não aparece.
- Uma pergunta só: `PATCH /api/v1/assets/{id}` com `{ "answers": { id: null } }`
  (apagar a resposta à mão: a automática passa a valer).

### `POST /api/v1/plans`

Calcula, não grava. O assistente lê o mesmo cálculo pelo MCP
(`plan_contribution`, em [mcp.md](mcp.md#o-cálculo-do-aportar)): a mesma
função, o mesmo número.

```json
{ "amount": 6000 }
```

```json
{
  "amount": 6000,
  "invested": 5999.97,
  "change": 0.03,
  "unallocated": 0,
  "total_before": 120000.0,
  "total_after": 125999.97,
  "items": [
    {
      "asset_id": "…",
      "asset_class": "crypto",
      "symbol": "BTC",
      "display_name": "Bitcoin",
      "listed_on_b3": false,
      "treasury": false,
      "quantity": 0.01214582,
      "unit_price": 345000.0,
      "value": 4190.31,
      "divisible": true,
      "class_percent_after": 100.0
    }
  ],
  "classes": [
    {
      "asset_class": "br_reits",
      "target_percent": 10,
      "percent_before": 8.24,
      "percent_after": 9.28,
      "allocated": 1809.66,
      "status": "receiving"
    }
  ],
  "notices": [
    { "code": "class_blocked", "asset_class": "intl_stocks", "amount": 37800.0, "reason": "no_assets" }
  ],
  "income": { "available": true, "missing": [], "added_monthly": 35.4, "before_monthly": 410.5, "after_monthly": 445.9 }
}
```

- `items[].estimated_monthly_income`: a renda mensal que o item soma,
  **estimada** (o que a cota pagou em 12 meses × a quantidade comprada ÷ 12,
  em reais, **líquido** do IR retido na fonte: o mesmo `per_unit_12m` da estimativa da
  Renda, para "+~R$ X/mês" e "sua renda vai de A para B" falarem da mesma renda
  que a Renda e a meta). `null` quando o ativo não tem nenhuma fonte (renda
  fixa, cripto, histórico ainda não buscado ou provedor fora do ar).
- `items[].price_references`: o aviso de quem está **sem teto** (`ceiling`
  nulo), só informativo: a lista das referências que têm valor, uma por método —
  `bazin` e `graham` nas ações, `nav` e `fund_yield` nos FIIs ("pelas duas" é a
  menor delas e não vira item):
  `[{ "method": "bazin", "value": 18.69 }, { "method": "graham", "value": 77.77 }]`.
  `null` quando o ativo tem teto ou não tem nenhuma referência com valor
  (cripto, exterior, renda fixa). São os mesmos números de `GET /analysis`
  (`references.stocks[]`/`funds[]`, com o rendimento-alvo e os prêmios da
  pessoa), lidos só do que já está guardado, sem rede. O plano não muda por
  causa dele; a tela compara com `unit_price`. Referência pública, não é
  recomendação.
- `income`: o que o aporte soma por mês (`added_monthly`, a soma dos itens) e a
  renda mensal estimada da carteira antes e depois (`before_monthly` é o
  `estimate.monthly` da Renda), tudo líquido do IR retido na fonte. É estimativa, nunca
  extrato; o motor não olha para ela.
  - `null` quando nenhum ativo da carteira paga provento (só renda fixa e
    cripto): não há o que estimar.
  - `available: false` quando há ativo que paga provento e nenhum tem histórico
    em cache ainda: os três valores vêm zerados e a tela diz "estimativa
    indisponível".
  - `missing`: os ativos que pagam provento e ficaram fora da conta.
- **O cálculo do plano nunca espera a rede.** A estimativa lê só o cache do
  banco (ver `GET /income/summary`); quem o enche é uma tarefa em segundo plano.

- `invested`: soma dos itens. `change`: troco do arredondamento para cotas
  inteiras. `unallocated`: dinheiro sem destino porque a classe que precisaria
  dele não tem ativo que receba (ver `notices`).
- `amount = invested + change + unallocated`, sempre.
- `status`: `receiving` (recebe neste aporte), `below_target` (abaixo da meta,
  mas o valor não chegou a comprar uma unidade), `on_target`, `above_target`,
  `blocked` (abaixo da meta sem ativo elegível) ou `no_target` (meta 0).
- `divisible`: o item aceita fração (cripto fora da B3, renda fixa por valor).
- `notices[].code`:
  - `class_blocked`, com `asset_class`, `amount` (quanto falta na classe) e
    `reason`: `no_assets` (nenhum ativo cadastrado), `unrated` (há ativos,
    nenhum avaliado), `negative_scores` (os ativos avaliados têm todos nota
    negativa), `unpriced` (há ativo com nota ≥ 0, mas sem preço),
    `above_ceiling` (os com nota ≥ 0 e preço estão acima do teto),
    `ceiling_unavailable` (os com nota ≥ 0 e preço estão fora pelo teto, e ao
    menos um porque o método escolhido está sem valor hoje) ou
    `concentration_limit` (os que receberiam já estão no limite por ativo);
  - `assets_without_price` e `assets_without_score` (ativos com preço nunca
    avaliados — nota 0 não entra aqui, ela recebe), com `symbols`;
  - `assets_with_negative_score`: os ativos fora deste aporte pela nota
    negativa, com `symbols`. Um ativo de nota negativa acima do teto aparece só
    aqui, não em `asset_above_ceiling`.
    `{ "code": "assets_with_negative_score", "symbols": ["XPTO3"] }`;
  - `no_targets`: nenhuma meta definida, nada é comprado;
  - `asset_above_ceiling`: o ativo ficou fora deste aporte porque o preço passou
    do teto da pessoa; `max_price` é o teto de hoje e `method` diz de onde ele
    veio (`manual` ou o método).
    `{ "code": "asset_above_ceiling", "asset_id": "…", "symbol": "XPTO3", "unit_price": 32.5, "max_price": 30.0, "method": "bazin" }`;
  - `asset_ceiling_unavailable`: o ativo ficou fora deste aporte porque o método
    de teto escolhido está sem valor hoje (`reason` como em
    [Teto de preço](#teto-de-preço-ceiling)); nunca cai calado para "sem teto".
    `{ "code": "asset_ceiling_unavailable", "asset_id": "…", "symbol": "XPTO3", "method": "graham", "reason": "loss" }`;
  - `concentration_limit`: o limite por ativo mudou o plano. `symbols` (e
    `asset_ids`, na mesma ordem) chegaram no limite, e o que iria para eles
    foi para os outros ativos da classe ou para outras classes; `amount` é o
    que ficou sem destino por causa do limite (0 quando tudo coube).
    `{ "code": "concentration_limit", "max_percent": 15.0, "asset_ids": ["…"], "symbols": ["XPTO3"], "amount": 0 }`;
  - `basket_part_moved`, só na cesta: a parte `amount` de `asset_class` não
    compra nenhum membro da carteira e passou para as classes `to`, na
    proporção delas (`to` vazio: nenhuma classe da cesta compra e o valor
    ficou de fora). `reason` pode ser:
    - `no_member_in_portfolio`;
    - `price_above_part`, com `symbols` = o membro mais barato e `unit_price`
      = o preço de uma unidade dele;
    - `members_cannot_receive`, com `symbols` = os membros da carteira na
      classe.

    Substitui o `class_blocked` da classe. Ver
    [`estrategias.md`](estrategias.md), "A parte que não compra".
    `{ "code": "basket_part_moved", "asset_class": "intl_stocks", "amount": 464.8, "reason": "price_above_part", "symbols": ["TECX"], "unit_price": 761.74, "to": ["br_stocks", "br_reits"] }`.

O algoritmo está em [`alocacao.md`](alocacao.md).

### `GET /api/v1/settings/allocation`

Os guarda-corpos do motor que a pessoa liga. Sem nada salvo, tudo desligado.

```json
{ "max_asset_percent": 15.0 }
```

- `max_asset_percent`: nenhum ativo passa desta fatia da carteira **depois do
  aporte** (de 0,01 a 100); `null` = sem limite. Detalhes em
  [`alocacao.md`](alocacao.md#limite-de-concentração-max_asset_percent).

### `PUT /api/v1/settings/allocation`

```json
{ "max_asset_percent": 15 }
```

O campo é obrigatório: um número de 0,01 a 100, com até duas casas, ou `null`
para desligar. Fora disso, `422 validation_failed`. Responde `200` no formato
do `GET`. O próximo `POST /plans` já usa o valor novo.

### `POST /api/v1/contributions`

Registra o que a pessoa comprou de fato — normalmente o plano, editado ou não.

```json
{ "amount": 6000, "cash_used": 812.5, "items": [{ "asset_id": "…", "quantity": 5, "unit_price": 94.55 }] }
```

O `amount` e os `items` não precisam ser os do plano: o Aportar grava **só o que a
pessoa marcou como comprado**, com a quantidade e o preço pagos, e `amount` é a
soma desses itens (um ativo que ficou de fora simplesmente não vai em `items`).
Nenhuma mudança no contrato foi preciso para isso.

`cash_used` (opcional, padrão `0`) é a parte do aporte que veio do **caixa**
([`GET /cash`](#caixa)): o saldo baixa por esse valor. O resto do `amount` é
dinheiro de fora e não toca o caixa. `cash_used` não pode passar do `amount`
nem do saldo na hora do registro (`422`, com o saldo na mensagem); a conferência
é na mesma transação que grava o aporte, sob um lock por pessoa, então dois
aportes ao mesmo tempo não gastam o mesmo dinheiro. O valor é arredondado a
centavos. O Aportar manda o menor entre o caixa incluído no valor digitado e o
`amount` registrado: o caixa é gasto primeiro, e num aporte parcial nunca passa do
que foi registrado.

Cada item vira uma compra (`buy`, `source: "plan"`, com `contribution_id`) no
livro do ativo, datada hoje, com o preço do item — nas classes por valor, a
compra é `quantity × unit_price` em reais, a preço 1. Responde `201`:

```json
{ "id": "…", "created_at": "…", "amount": 6000, "cash_used": 812.5, "invested": 472.75, "items": [
  { "asset_id": "…", "symbol": "BTLG11", "display_name": "BTG Logística", "quantity": 5, "unit_price": 94.55, "value": 472.75 }
] }
```

### `GET /api/v1/contributions`

Lista do mais novo para o mais antigo (`created_at desc, id`), no formato
acima, até 200. Parâmetros, todos opcionais: `sort` e `direction`
([Ordenar no servidor](#ordenar-no-servidor)); outro parâmetro é `422`.

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `created_at` | a data do aporte | `desc` |
| `invested` | `invested` (a soma dos itens) | `desc` |
| `portfolio` | o nome da carteira do aporte (texto) | `asc` |

Com `sort`, a ordem vale sobre todos os aportes do escopo e os 200 saem dela;
o empate fica em `created_at desc, id`. `portfolio` vale em qualquer escopo
(numa carteira só, todos empatam).

### Aportes do livro (Carteira › Aportes)

`GET /contributions/overview`, `GET /contributions/days` e `GET
/contributions/entries` leem os aportes **do livro de lançamentos** (não dos
registros do Aportar, que são `GET /contributions` acima e continuam iguais).
Valem numa carteira (`/api/v1/...` é a carteira 1;
`/api/v1/portfolios/{id}/...`) e em "Todas" (`/api/v1/portfolios/all/...`). A
regra está em `backend/src/domain/contribution_days.rs`.

- **Aporte** = as compras (`buy`, com as taxas, em reais pelo câmbio do
  lançamento) de **um dia numa carteira**. Em "Todas", cada dia em cada
  carteira é um aporte. Venda no mesmo dia não desconta (o aporte ganha
  `sold_same_day`).
- **Retirada**: venda, resgate (pelo líquido das taxas) e amortização. Só
  entram no líquido (`net = bought − withdrawn`), nunca na média.
- **Fora**: saldo inicial (à parte, em `opening`), transferência entre
  carteiras, desdobramento, grupamento, bonificação, ajuste e lançamento de
  ativo removido.
- **Origem** de cada lançamento: `b3` (importação da B3), `manual` (à mão ou
  da migração de antes do livro) ou `aportar` (o "Já comprei" do Aportar).
  `matched_b3`: lançamento à mão ou do Aportar que a importação reconheceu.
- Dinheiro em reais, até duas casas; datas `AAAA-MM-DD`; meses `AAAA-MM`.

**Período e filtros** (as três rotas):

| parâmetro | valores | padrão |
|---|---|---|
| `period` | `month` (o mês de hoje), `ytd`, `12m` (o mês de hoje e os 11 antes), `2y`, `5y`, `all` (desde o mês da primeira compra ou retirada), `custom` | `12m`; com `from`/`to` e sem `period`, `custom` |
| `from`, `to` | `AAAA-MM-DD`, só com `custom` (os dois; `from ≤ to ≤ hoje`) | — |
| `asset_class` | uma classe | todas |
| `symbol` | um símbolo (sem diferença de maiúscula); em "Todas" junta as carteiras | todos |
| `asset_id` | o id de um ativo do alcance: o caminho do ativo **sem símbolo** (CDB, renda fixa por valor), o `asset_id` da linha de `by_asset`; id inválido, de outra carteira ou que não existe é valor desconhecido | todos |
| `origin` | lista separada por vírgula de `b3`, `manual`, `aportar` | todas |
| `min`, `max` | reais (≥ 0, `min ≤ max`): o aportado do dia, depois dos outros filtros; com eles, só aportes | — |

Classe, ativo (`symbol` ou `asset_id`) e origem cortam os **lançamentos** (o
aporte de um dia passa a valer só os itens que ficaram); o valor corta o
**aporte**. Valor desconhecido
é `422 validation_failed` com `Valor desconhecido em <parâmetro>: <valor>.`;
parâmetro que a rota não conhece também é `422`.

#### `GET /api/v1/contributions/overview`

Os números do período, as séries, o explorador e as pontes. Aceita só o
período e os filtros.

```json
{
  "today": "2026-12-11",
  "period": { "key": "12m", "from": "2026-01-01", "to": "2026-12-11", "months": 12 },
  "previous": { "from": "2025-01-01", "to": "2025-12-31", "covered": true },
  "first_buy": "2024-03-04",
  "filtered": false,
  "totals": {
    "contributions": 14, "contributions_unfiltered": 14, "buys": 31, "assets": 9,
    "bought": 22190.4, "fees": 12.3, "withdrawn": 2250.0, "net": 19940.4,
    "mean": 1585.03, "median": 1200.0, "monthly_mean": 1849.2,
    "largest": { "date": "2026-03-10", "portfolio_id": "…", "value": 5000.0 },
    "months_with": 11, "months_total": 12,
    "streak": { "months": 10, "until": "2026-11" },
    "last": { "date": "2026-12-04", "portfolio_id": "…", "value": 1850.4 }
  },
  "previous_totals": {
    "contributions": 12, "bought": 18800.0, "withdrawn": 0.0, "net": 18800.0,
    "mean": 1566.67, "median": 1500.0, "monthly_mean": 1566.67,
    "months_with": 10, "months_total": 12
  },
  "months": [
    { "month": "2026-01", "bought": 1200.0, "withdrawn": 0.0, "net": 1200.0, "contributions": 1,
      "until": null, "by_class": { "br_reits": 1200.0 }, "by_portfolio": null }
  ],
  "history": [ { "month": "2024-03", "bought": 900.0, "withdrawn": 0.0, "net": 900.0, "contributions": 1, "until": null } ],
  "rolling_12m": [ { "month": "2025-02", "bought": 15000.0, "net": 14200.0 } ],
  "points": [ { "date": "2026-01-12", "portfolio_id": "…", "value": 1200.0 } ],
  "by_class": [
    { "asset_class": "br_reits", "bought": 10200.0, "share": 45.97, "contributions": 9,
      "mean": 1133.33, "withdrawn": 0.0, "last": "2026-12-04" }
  ],
  "by_asset": [
    { "symbol": "KNRI11", "asset_id": null, "asset_class": "br_reits", "display_name": "…", "unit": "unit",
      "listed_on_b3": true, "treasury": false, "bought": 4200.0, "share": 18.93,
      "contributions": 6, "mean": 700.0, "withdrawn": 0.0, "last": "2026-12-04",
      "quantity": 30.0, "purchase_average_price": 140.0 },
    { "symbol": null, "asset_id": "…", "asset_class": "fixed_income", "display_name": "CDB Fictício",
      "unit": "value", "listed_on_b3": false, "treasury": false, "bought": 800.0, "share": 3.61,
      "contributions": 2, "mean": 400.0, "withdrawn": 0.0, "last": "2026-08-03",
      "quantity": null, "purchase_average_price": null }
  ],
  "by_portfolio": null,
  "origins": { "b3": 25, "manual": 4, "aportar": 2 },
  "references": [
    { "kind": "objective_need", "objective_id": "…", "label": "Patrimônio total", "objective_kind": "net_worth",
      "asset_class": null, "target": 1000000.0, "monthly": 2950.0, "deadline": "2036-12",
      "already_enough": false, "reason": null },
    { "kind": "objective_informed", "objective_id": "…", "label": "Patrimônio total", "objective_kind": "net_worth",
      "asset_class": null, "target": 1000000.0, "monthly": 2400.0, "deadline": null,
      "already_enough": false, "reason": null }
  ],
  "opening": { "entries": 14, "assets": 12, "first": "2024-03-01", "last": "2024-03-01",
               "value_at_day_price": 48300.0, "unpriced_assets": 0, "unknown_cost_assets": 2 },
  "excluded": { "corporate_events": 1, "adjustments": 0, "transfers": 1, "removed_assets": 0 },
  "bridges": {
    "performance": { "contributions": 19940.4, "net": 19940.4, "opening": 0.0, "adjustments": 0.0,
                     "transfers": 0.0, "other": 0.0 },
    "objectives_monthly": { "value": 1662.0, "months": 12, "reinvest_income": true }
  }
}
```

- `previous`: o período anterior do mesmo tamanho (`month`: os mesmos dias
  do mês passado; `ytd`: o mesmo trecho do ano passado; `12m`/`2y`/`5y`: os
  meses do calendário logo antes; `custom`: o mesmo número de dias logo
  antes); `null` em `all`. `covered`: o livro chega ao mês do começo dele;
  só então há `previous_totals` (senão `null`).
- `first_buy`: a primeira compra com os filtros, de sempre (para "desde").
- `totals`: `contributions_unfiltered` conta os aportes do período sem
  filtro ("14 de 22 aportes"); `buys`, as compras; `assets`, os ativos
  comprados; `mean` e `median` por aporte (`null` sem aporte); `monthly_mean`
  = `bought ÷ months_total` (os meses do período, os sem aporte também);
  `largest` (no empate, o mais novo) e `last` (o último aporte com os filtros
  até o fim do período, de qualquer data antes; `null` sem nenhum) com
  `{ date, portfolio_id, value }`; `streak`: os meses seguidos com aporte até
  o fim do período (o mês de hoje sem aporte não quebra: conta até o
  anterior), `until` `null` sem sequência.
- `months`: um por mês do período (os sem aporte com zero); `until` é o
  último dia contado no mês que não terminou; `by_class` o aportado por
  classe; `by_portfolio` (id → aportado) só em "Todas". `history`: os meses
  desde o primeiro com compra ou retirada (com os filtros) até hoje, para o
  calendário e o acumulado. `rolling_12m`: a soma dos 12 meses até cada mês,
  do 12º mês de `history` em diante. `points`: cada aporte do período (as
  faixas de tamanho), da data mais antiga.
- `by_class`, `by_asset`, `by_portfolio` (só em "Todas"; `null` numa
  carteira): o explorador, do maior aportado. Usam o período, a origem e o
  valor, **sem** os filtros de classe e ativo (é onde se escolhe um).
  `share`: a parte do aportado do explorador, de 0 a 100. `contributions`:
  em quantos aportes o grupo entrou com compra; `mean` = `bought ÷
  contributions`. Em `by_asset`: `unit` é `unit` (cota, ação), `fraction`
  (cripto, Tesouro) ou `value` (renda fixa por valor); `quantity` e
  `purchase_average_price` (as compras com taxas ÷ a quantidade) são `null`
  em `value`. O mesmo símbolo de carteiras diferentes é um ativo só.
  `asset_id`: o id do ativo **sem símbolo** (a linha filtra por ele, com o
  parâmetro `asset_id`); `null` com símbolo (a linha filtra por `symbol`).
- `origins`: as compras de cada origem, no período, com classe e ativo
  (sem a origem e o valor, para o filtro dizer quantas há).
- `references`: o que cada objetivo ativo pede por mês. `objective_need`:
  o "Para chegar no prazo" do cenário base em reais de hoje (o mesmo número
  de [`GET /objectives/{id}/need`](#get-apiv1objectivesidneed)), só de
  objetivo com prazo; `monthly` `null` com `reason` (`no_yield`,
  `uncovered_month`, `out_of_reach`) quando não há aporte que chegue.
  `objective_informed`: o aporte que a pessoa informou nas premissas.
  `label`: o nome pronto do objetivo, o mesmo da tela de Objetivos
  ("Patrimônio total", "Renda mensal (média)", "Renda mensal (todo mês)",
  "Valor em Fundos Imobiliários"); dois objetivos do mesmo tipo têm o mesmo
  `label`, e quem lista os dois junta a meta (`target`).
- `opening`: o saldo inicial do livro inteiro (fora do período e dos
  filtros); `null` sem saldo inicial. `value_at_day_price`: o valor pelo
  preço do dia em que entrou (o que o Desempenho usa), só dos ativos com
  preço naquele dia (`unpriced_assets` ficam fora); `unknown_cost_assets`:
  ativos com saldo inicial sem preço médio.
- `excluded`: o que ficou fora no período, sem filtro: eventos (desdobramento,
  grupamento, bonificação), ajustes, transferências (cada uma uma vez) e
  ativos removidos com compra ou retirada.
- `bridges`: `null` com qualquer filtro (o Desempenho e os Objetivos não
  filtram). `performance`: o "Aportes" do [Desempenho](#get-apiv1performanceperiod12mbenchmarkscdiipcaibovifix)
  no mesmo trecho (`contributions`, a soma do fluxo da série) em partes que
  fecham no centavo: `contributions = net + opening + adjustments +
  transfers + other`, com saldo inicial, ajustes e transferências pelo preço
  do dia; `other` é o resto (ativo que ganhou ou perdeu a cotação, lançamento
  sem preço do dia, arredondamento por dia), zero no caso comum; `null`
  enquanto a série é refeita ou sem série. `objectives_monthly`: o aporte
  médio dos Objetivos (o dinheiro novo por mês dos últimos 12 meses, com os
  proventos reinvestidos descontados) e em quantos meses sai.

#### `GET /api/v1/contributions/days`

A lista "Por aporte": um bloco por aporte ou retirada (e, se pedidos, por
saldo inicial e transferência), ordenada no servidor antes da página. Além do
período e dos filtros:

| parâmetro | valores | padrão |
|---|---|---|
| `kinds` | lista de `buy`, `withdrawal`, `amortization` (vazio: nenhum) | os três |
| `include` | lista de `opening`, `transfers` | nenhum |
| `sort`, `direction` | abaixo ([Ordenar no servidor](#ordenar-no-servidor)) | `date desc` |
| `page` | ≥ 1 | 1 |
| `page_size` | 1 a 100 | 50 |

`page` ou `page_size` fora da faixa é `422`. `kinds` mostra o bloco que tem
lançamento de um dos tipos ligados (o dia continua com o número inteiro).

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `date` | o dia | `desc` |
| `bought` | o aportado do dia | `desc` |
| `net` | o líquido do dia | `desc` |
| `items` | quantos lançamentos | `desc` |
| `portfolio` | o nome da carteira (texto; vale em qualquer alcance) | `asc` |

Sem `sort`, a ordem natural: do dia mais novo; no mesmo dia, na ordem das
carteiras, e aporte, retirada, saldo inicial, transferência. Saldo inicial e
transferência não têm `bought`/`net` e ficam no fim nos dois sentidos.

```json
{
  "total": 23, "page": 1, "page_size": 50, "sort": "date", "direction": "desc",
  "kinds": { "buy": 31, "withdrawal": 2, "amortization": 0, "opening": 14, "transfers": 1 },
  "counts": { "contribution": 22, "withdrawal": 1, "opening": 0, "transfer": 0 },
  "days": [
    {
      "key": "2026-12-04:…", "date": "2026-12-04", "portfolio_id": "…", "kind": "contribution",
      "bought": 1850.4, "withdrawn": 0.0, "net": 1850.4, "fees": 0.4,
      "origins": ["b3"], "sold_same_day": false,
      "registrations": [
        { "id": "…", "created_at": "2026-12-04T13:02:11Z", "amount": 1850.0, "cash_used": 0.0, "strategy": null }
      ],
      "items": [
        { "transaction_id": "…", "asset_id": "…", "symbol": "KNRI11", "display_name": "…",
          "asset_class": "br_reits", "unit": "unit", "listed_on_b3": true, "treasury": false,
          "kind": "buy", "quantity": 5.0, "unit_price": 140.0, "currency": "BRL", "fx_rate": null,
          "fees": 0.4, "value": 700.4, "origin": "b3", "matched_b3": false,
          "contribution_id": null, "transfer": null }
      ]
    }
  ]
}
```

- `kinds`: quantos lançamentos de cada tipo há no período com os filtros
  (para os chips dizerem quantos há antes de ligar); em "Todas", cada
  transferência de dentro conta uma vez.
- `counts`: quantos blocos de cada `kind` a lista inteira tem (antes da
  página), com o período, os filtros, `kinds` e `include` que vieram; somam
  `total`. É deles que sai "22 aportes e 1 retirada" com qualquer recorte. O
  bloco continua do tipo do dia: com `kinds=withdrawal`, o dia de troca é um
  `contribution` com só a venda à vista.
- Bloco: `key` única (`AAAA-MM-DD:<carteira>`; `…:opening` e `…:transfer`
  nos outros); `kind` `contribution` (teve compra), `withdrawal` (só
  retirada), `opening` ou `transfer`; `bought`, `withdrawn`, `net` e `fees`
  do dia com os filtros (`null` em saldo inicial e transferência);
  `registrations`: os registros do Aportar das compras do dia (`strategy`
  como em [`GET /contributions`](#get-apiv1contributions)).
- Em "Todas", as transferências de um dia são um bloco só (`portfolio_id`
  `null`, `key` `AAAA-MM-DD:all:transfer`), e cada uma é um item só com
  `kind: "transfer"` e `transfer: { from_portfolio_id, to_portfolio_id }`;
  numa carteira, a perna dela (`transfer_out` ou `transfer_in`).
- Item: os itens do dia do maior para o menor (compras antes das
  retiradas). `unit_price`, `fees` na moeda do lançamento (`fx_rate`: reais
  por unidade dela, `null` em reais); `value` em reais com o sinal do
  caminho (retirada negativa, transferência que sai negativa numa carteira),
  `null` sem preço (saldo inicial ou transferência de custo desconhecido).

#### `GET /api/v1/contributions/entries`

A lista "Por lançamento": os itens dos mesmos blocos de `days` (os mesmos
parâmetros), um por linha, com o dia e a carteira.

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `date` | o dia | `desc` |
| `symbol` | o símbolo (o nome, sem símbolo) | `asc` |
| `asset_class` | a classe, na ordem fixa das classes | `asc` |
| `kind` | o tipo, na ordem `buy`, `sell`, `redemption`, `amortization`, `opening`, `transfer_in`, `transfer_out` | `asc` |
| `quantity` | a quantidade | `desc` |
| `unit_price` | o preço em reais | `desc` |
| `fees` | as taxas em reais | `desc` |
| `value` | `value` (com o sinal) | `desc` |
| `origin` | a origem, na ordem `b3`, `manual`, `aportar` | `asc` |
| `portfolio` | o nome da carteira | `asc` |

```json
{
  "total": 33, "page": 1, "page_size": 50, "sort": "date", "direction": "desc",
  "kinds": { "buy": 31, "withdrawal": 2, "amortization": 0, "opening": 14, "transfers": 1 },
  "entries": [
    { "date": "2026-12-04", "portfolio_id": "…", "transaction_id": "…", "symbol": "KNRI11", "…": "o item acima" }
  ]
}
```

O "Último aporte" do Aportar lê a primeira linha de
`GET /contributions/days?period=all&kinds=buy&page_size=1` (`days[0].bought`
e `days[0].date`; `days` vazio sem aporte).

### `GET /api/v1/symbols?query=knri`

Busca no provedor de cotações, para o autocompletar.

```json
[
  { "symbol": "KNRI11", "display_name": "Kinea Renda Imobiliária", "exchange": "SAO", "suggested_class": "br_reits", "listed_on_b3": true, "treasury": false }
]
```

**Títulos do Tesouro Direto** vêm antes, do banco (a tabela diária), quando a
busca (3 caracteres ou mais) casa com o nome do título — cada palavra
digitada aparece no nome, em qualquer ordem: `tesouro`, `ipca`, `ipca 2035`,
`selic`, `prefixado`, `renda+`, `educa+`. Só os vigentes (não vencidos, ainda
na tabela), até 10, do tipo mais simples ao mais longo e, dentro do tipo, do
vencimento mais próximo ao mais distante:

```json
{ "symbol": "TD-IPCA-20350515", "display_name": "Tesouro IPCA+ 2035", "exchange": "Tesouro Direto", "suggested_class": "fixed_income", "listed_on_b3": false, "treasury": true }
```

Quem escolhe o título cadastra com `treasury: true` e esse `symbol`. Se o
provedor de cotações cair e já houver título para sugerir, a resposta é `200`
só com eles; sem título, continua `502 quote_provider_unavailable`.

`suggested_class` é palpite; a pessoa confirma. Na B3 o nome separa o que o
Yahoo marca igual (`EQUITY`): ETF de índice ("fundo de índice") de bitcoin/
cripto → `crypto`, de IMA-B/Tesouro → `fixed_income`, de REITs → `us_reits`,
de IFIX → `br_reits`, de S&P 500/Nasdaq/MSCI → `intl_stocks`, o resto →
`br_stocks`; BDR (código `31`–`35`/`39`, nome curto `DRN`…) → `intl_stocks`
ou `us_reits`; FII e ação como antes. Fora da B3: cripto → `crypto`, EUA →
`intl_stocks` ou `us_reits`. `listed_on_b3` é `true` em todo resultado da B3.

### `POST /api/v1/quotes/refresh`

Atualiza agora as cotações dos ativos da pessoa pelo `chart` (o título do
Tesouro fica de fora: o preço dele vem da tabela diária). O servidor
também atualiza sozinho a cada 15 minutos, e o streamer entre uma rodada e
outra (ver `GET /portfolio/stream`). Quem estiver com o stream aberto recebe
o resultado por lá.

```json
{ "refreshed": 8, "failed": ["XYZW11"] }
```

## Painel da Carteira

Método em `docs/painel.md`.

### `GET /api/v1/portfolio/month`

```json
{
  "as_of": "2026-11-25",
  "month_starts_on": "2026-11-01",
  "previous_month_end": { "date": "2026-10-30", "value": 112000.0 },
  "current_return": { "from": "2026-10-30", "to": "2026-11-25", "return_percent": 1.84, "full_window": true,
                      "cdi_percent": 0.92, "cdi_as_of": "2026-11-25" },
  "previous_return": { "from": "2026-09-30", "to": "2026-10-30", "return_percent": 2.31, "full_window": true,
                       "cdi_percent": 1.05, "cdi_as_of": "2026-10-30" },
  "current": { "income": 410.25, "contribution": 1500.0 },
  "previous": { "income": 380.0, "contribution": 1200.0 }
}
```

`as_of` é `null` sem série (os demais vêm nulos ou zerados). `previous_month_end`
e `previous_return` são `null` quando a série começou depois. `income` é líquido;
`contribution`, aportes menos retiradas.

`cdi_percent` é o CDI acumulado na **mesma janela** da rentabilidade (de `from`,
o fechamento de base, até a última taxa publicada), em %, com 4 casas;
`cdi_as_of` é até onde ele foi (o dia seguinte à última taxa: o CDI de hoje sai
amanhã, então no mês corrente ele costuma ir até hoje e a carteira até agora).
Os dois são `null` quando nenhuma taxa da janela foi publicada (nos primeiros
dias do mês, antes de sair a taxa do dia de base). Com eles a tela diz "x% do CDI no mês" (`return_percent ÷
cdi_percent`, só com o CDI positivo; ver `percentOf` em `docs/design.md`).

### `GET /api/v1/portfolio/day-reference`

```json
{
  "assets": [
    { "asset_id": "uuid", "previous_close": 140.0, "date": "2026-11-24",
      "previous_quantity": 10.0, "bought": 708.5, "sold": 0.0 },
    { "asset_id": "uuid", "previous_close": null, "date": "2026-11-24",
      "previous_quantity": 0.0, "bought": 280.0, "sold": 0.0 }
  ]
}
```

Só ativos cotados. `previous_close` é o preço na última foto da carteira antes
do dia da cotação (reais por unidade); `null` só no ativo que não estava nela (ou
estava sem preço) e teve compra ou venda depois. `date` é o dia desse fechamento:
a foto é diária, e na de domingo o fechamento de um papel da B3 é o de sexta.
`previous_quantity` são as cotas que havia nessa foto;
`bought` (custo das compras, com taxas) e `sold` (líquido das vendas e
resgates) somam os lançamentos com data depois dela, em reais. A conta do
resultado do dia está em [painel.md](painel.md).

## Saúde da carteira

> A Saúde virou a [Análise da carteira](#análise-da-carteira), com mais regras e
> dimensões. `GET /health` e `GET`/`PUT /health/rules` **continuam respondendo**
> como antes (o motor de avisos e os alertas do Telegram dependem deles) e
> compartilham a configuração com `/analysis/rules`: `/health/rules` mostra e
> grava só as sete regras originais, e a tela não os chama mais.

Avisos sobre o que a meta por classe não enxerga, com regras da própria pessoa.
**Não há nota.** O desenho, as fontes de setor e os limites estão em
[saude.md](saude.md). Tudo pelo dono, como o resto.

### `GET /api/v1/health`

```json
{
  "total_value": 9665.0,
  "warnings": [
    {
      "rule": "max_asset",
      "subject": { "kind": "asset", "asset_id": "8f0c…", "label": "ITUB4" },
      "unit": "percent",
      "current": 31.04,
      "limit": 15.0,
      "needed_contribution": 10335.0
    },
    {
      "rule": "max_sector",
      "subject": { "kind": "sector", "asset_class": "br_stocks", "sector": "Financeiro" },
      "unit": "percent",
      "current": 83.33,
      "limit": 40.0,
      "needed_contribution": 6500.0
    },
    {
      "rule": "empty_class",
      "subject": { "kind": "class", "asset_class": "crypto" },
      "unit": "count",
      "current": 0.0,
      "limit": 1.0,
      "needed_contribution": null
    },
    {
      "rule": "income_every_month",
      "subject": {
        "kind": "income_months",
        "empty_months": ["2026-02", "2026-04"],
        "payers": [
          { "asset_id": "3b1d…", "label": "HGLG11", "asset_class": "br_reits", "months": [2, 4] }
        ]
      },
      "unit": "count",
      "current": 10.0,
      "limit": 12.0,
      "needed_contribution": null
    },
    {
      "rule": "max_payer",
      "subject": { "kind": "payer", "asset_id": "8f0c…", "label": "KNRI11", "received": 4800.5, "total": 6000.0 },
      "unit": "percent",
      "current": 80.01,
      "limit": 25.0,
      "needed_contribution": null
    }
  ],
  "rules": [
    {
      "rule": "max_asset",
      "enabled": true,
      "unit": "percent",
      "threshold": 15.0,
      "default_threshold": 15.0,
      "status": "warning"
    }
  ],
  "unclassified_count": 1,
  "sources": [
    {
      "source": "b3_stocks",
      "asset_class": "br_stocks",
      "updated_at": "2026-11-25T12:00:00Z",
      "failing": false
    }
  ]
}
```

- `warnings`: só as regras ligadas que passaram do limite, na ordem das regras
  (e, dentro de uma, do maior para o menor). O servidor manda fatos; o texto
  que a pessoa lê é montado na tela.
- `rule`: `max_asset`, `top_five`, `max_sector`, `min_assets`, `empty_class`,
  `income_every_month` ou `max_payer`.
- `subject.kind`: `asset` (`asset_id`, `label`), `top_assets` (`labels`, do maior
  para o menor), `sector` (`asset_class`, `sector`), `class` (`asset_class`),
  `income_months` ou `payer`.
  - `income_months` (`income_every_month`): `empty_months` são os meses
    `AAAA-MM` sem provento recebido entre os 12 meses fechados antes do de
    hoje, do mais velho ao mais novo; `payers` são os ativos que **ainda estão
    na carteira** e já pagaram, pelo histórico, em algum desses meses do
    calendário (`months`: 1 a 12), do que cobre mais meses para o que cobre
    menos. Nunca traz ativo de fora da carteira; pode vir vazio. `current` é
    quantos dos 12 meses tiveram provento.
  - `payer` (`max_payer`): `asset_id` (`null` se o ativo saiu da carteira),
    `label`, `received` (R$ líquido que ele pagou nos 12 meses que terminam no
    mês de hoje) e `total` (R$ líquido de todos). `current` é `received / total`
    em percentual.
- `unit`: `percent` (0 a 100) ou `count` (quantidade de ativos, ou de meses em
  `income_every_month`). `current` e `limit` estão nessa unidade.
- `needed_contribution`: quantos reais de **dinheiro novo**, em outros ativos
  (em `max_sector`, em outros setores da mesma classe), levam o percentual de
  volta ao limite sem vender nada. `null` nas regras de contagem e nas de renda.
- `rules`: sempre as sete, na ordem acima. `status`: `warning` (passou do
  limite), `ok`, `off` (desligada) ou `not_applicable` (ligada, mas a
  carteira ainda não dá o que medir: poucos ativos, sem setor, sem metas; nas
  regras de renda, menos de 3 meses de proventos recebidos).
  `threshold` e `unit` são nulos em `empty_class`, que não tem limite.
- `unclassified_count`: ativos **com valor** em `br_stocks` e `br_reits` que a
  fonte de setor não classificou.
- `sources`: uma por fonte de setor. `updated_at` é da última busca que deu
  certo (`null` se nunca deu); `failing` diz que a última tentativa falhou e o
  setor mostrado é o da busca anterior.

### `GET /api/v1/health/rules`

```json
{
  "rules": [
    { "rule": "max_asset", "enabled": true, "unit": "percent", "threshold": 15.0, "default_threshold": 15.0 },
    { "rule": "empty_class", "enabled": true, "unit": null, "threshold": null, "default_threshold": null }
  ]
}
```

As sete regras como a pessoa as deixou (o que ela nunca mexeu vale o padrão
de `default_threshold`; quem já tinha regras salvas ganha as duas de renda
ligadas, com 12 meses e 25%, sem mudar as outras).

### `PUT /api/v1/health/rules`

```json
{ "rules": { "max_asset": { "enabled": false }, "top_five": { "threshold": 70 } } }
```

Muda só as regras e os campos enviados; o resto fica como está. Cada regra
leva `enabled`, `threshold` ou os dois (vazio é `422`). Responde como o `GET`.
Tudo ou nada: uma regra inválida não grava nenhuma.

- `threshold` em `max_asset`, `top_five` e `max_sector`: percentual maior que
  0 e até 100, com até duas casas (`max_payer` também). Em `min_assets`:
  inteiro de 1 a 50. Em `income_every_month`: inteiro de 1 a 12 (meses).
- `empty_class` não tem limite: mandar `threshold` é `422`.
- Regra desconhecida, campo desconhecido ou corpo que não é objeto: `422`.

## Análise da carteira

As regras do Prumo em quatro dimensões (diversificação, dividendos,
rentabilidade e qualidade), o perfil de risco, os destaques de 12 meses e as
referências de preço. A pontuação de uma dimensão é o percentual das regras
ligadas, **com dado**, que estão ok, com o número exato. Fórmulas, limiares e o
que a Análise não faz estão em [analise.md](analise.md). Tudo pelo dono.

### `GET /api/v1/analysis`

```json
{
  "as_of": "2026-11-25",
  "total_value": 84300.0,
  "attention_count": 11,
  "dimensions": [
    {
      "id": "diversification",
      "score": { "ok": 3, "measured": 9, "no_data": 1, "percent": 33.3 },
      "rules": [
        {
          "rule": "min_abroad",
          "dimension": "diversification",
          "enabled": true,
          "unit": "percent",
          "direction": "at_least",
          "threshold": 10.0,
          "default_threshold": 10.0,
          "status": "warning",
          "current": 0.0,
          "limit": 10.0,
          "needed_contribution": 14500.0,
          "detail": null
        },
        {
          "rule": "max_asset",
          "dimension": "diversification",
          "enabled": true,
          "unit": "percent",
          "direction": "at_most",
          "threshold": 15.0,
          "default_threshold": 15.0,
          "status": "warning",
          "current": 70.76,
          "limit": 15.0,
          "needed_contribution": null,
          "detail": {
            "kind": "findings",
            "warnings": [
              {
                "rule": "max_asset",
                "subject": { "kind": "asset", "asset_id": "8f0c…", "label": "ITUB4" },
                "unit": "percent",
                "current": 70.76,
                "limit": 15.0,
                "needed_contribution": 446000.0
              }
            ]
          }
        }
      ]
    },
    {
      "id": "quality",
      "score": { "ok": 1, "measured": 2, "no_data": 6, "percent": 50.0 },
      "rules": [
        {
          "rule": "quality_roe",
          "dimension": "quality",
          "enabled": true,
          "unit": "percent",
          "direction": "at_least",
          "threshold": 70.0,
          "default_threshold": 70.0,
          "status": "warning",
          "current": 66.67,
          "limit": 70.0,
          "needed_contribution": null,
          "detail": { "kind": "quality", "covered": 2, "total": 2, "failing": ["FRAC3"], "not_applicable": [] }
        }
      ]
    }
  ],
  "attention": {
    "assessed": 4,
    "without_data": 0,
    "items": [
      {
        "asset_id": "8f0c…",
        "label": "FRAC3",
        "asset_class": "br_stocks",
        "points": [
          { "kind": "judicial_recovery" },
          { "kind": "low_roe", "percent": 2.0 },
          { "kind": "debt_above_equity", "times": 2.9 }
        ]
      }
    ]
  },
  "profile": {
    "current": { "fixed_income": 70.76, "variable": 29.24, "profile": "conservative" },
    "target": { "fixed_income": 35.0, "variable": 65.0, "profile": "moderate" },
    "conservative_max": 30.0,
    "moderate_max": 70.0
  },
  "highlights": {
    "price_12m": {
      "best": [{ "asset_id": "8f0c…", "label": "KNRI11", "asset_class": "br_reits", "change_percent": 18.4 }],
      "worst": []
    },
    "since_purchase": { "best": [], "worst": [] }
  },
  "references": {
    "bazin_yield": 6.0,
    "market": {
      "real_rate": {
        "percent": 7.12,
        "base_date": "2026-11-19",
        "bond": "Tesouro IPCA+ com Juros Semestrais 2037",
        "bond_symbol": "TD-IPCAJS-20370515",
        "source": "tesouro_transparente"
      },
      "cdi_12m": { "percent": 14.2, "net_percent": 12.07, "from": "2025-11-19", "to": "2026-11-18", "source": "bcb_sgs_12" },
      "brick_premium": 2.5,
      "paper_premium": 1.0,
      "default_brick_premium": 2.5,
      "default_paper_premium": 1.0,
      "brick_target": 9.62,
      "paper_target": 13.07
    },
    "stocks": [
      {
        "asset_id": "8f0c…",
        "label": "ITSA4",
        "asset_class": "br_stocks",
        "unit_price": 11.2,
        "ceiling": { "method": "manual", "value": 10.0, "unavailable_reason": null },
        "bazin": { "value": 12.5, "gap": null, "annual_average": 0.75, "years": 4 },
        "graham": { "value": 9.5, "gap": null },
        "combined": { "value": 9.5, "gap": null }
      }
    ],
    "funds": [
      {
        "asset_id": "1a2b…",
        "label": "KNRI11",
        "asset_class": "br_reits",
        "unit_price": 142.0,
        "ceiling": null,
        "fund_type": "brick",
        "composition": { "brick": 0.9, "paper": 0.1, "funds": 0.0 },
        "nav": { "value": 98.4, "gap": null },
        "fund_yield": {
          "value": 137.21, "gap": null, "dividends_12m": 13.2,
          "target": { "percent": 9.62, "brick": 9.62, "paper": null, "brick_weight": 1.0, "paper_weight": 0.0 }
        },
        "combined": { "value": 98.4, "gap": null },
        "indicators": {
          "cash_share": { "value": 0.064, "gap": null },
          "liquidity_30d": { "value": 8400000.0, "gap": null },
          "liquidity_90d": { "value": 7900000.0, "gap": null },
          "dividend_cagr_3y": { "value": 0.052, "gap": null },
          "dividend_cagr_5y": { "value": 0.041, "gap": null },
          "price_cagr_3y": { "value": -0.018, "gap": null },
          "price_cagr_5y": { "value": 0.012, "gap": null },
          "dividend_yield_12m": { "value": 0.0929, "gap": null },
          "dividends_12m": 13.2
        }
      }
    ]
  },
  "unclassified_count": 1,
  "sources": [
    { "source": "b3_stocks", "asset_class": "br_stocks", "updated_at": "2026-11-20T09:00:00Z", "failing": false }
  ]
}
```

- `attention_count`: quantas regras estão em `warning` ("N pontos a ver").
- `dimensions`: sempre as quatro, na ordem `diversification`, `dividends`,
  `returns`, `quality`, cada uma com as suas regras e a sua pontuação.
- `score`: `ok` regras ok; `measured` as ligadas com dado (ok + `warning`);
  `no_data` as ligadas sem dado, **fora** da conta; `percent = ok ÷ measured`
  (uma casa), `null` sem nenhuma medida.
- Regra (`rules[]`): `rule`, `dimension`, `enabled`, `unit` (`percent` ou
  `count`: em que o número e o limite são medidos), `direction` (`at_most`: bom
  é ficar em ou abaixo; `at_least`: em ou acima; `null`: sem limite),
  `threshold` (o da pessoa; `null` sem limite editável) e `default_threshold`.
- `status`: `ok`, `warning`, `no_data` (ligada, sem o que medir: **não é falha**)
  ou `off` (desligada). `current` é o número de agora (`null` sem dado,
  desligada ou, em `income_growth`, quando a renda anterior foi zero); `limit` é
  o que ele precisa alcançar — o limite da pessoa ou, nas regras `beat_*`, o que
  o índice rendeu; `needed_contribution` é o aporte, em reais, que leva a fatia
  de volta ao limite sem vender nada (`min_abroad`, `min_low_risk`).
- `detail` (`null` quando não há o que dizer), pelo `kind`:
  - `findings`: os avisos das sete regras originais (`warnings`, o mesmo formato
    de `GET /health`: `subject`, `current`, `limit`, `needed_contribution`);
  - `classes` (`asset_classes`), `sectors` (`sectors`);
  - `yield` (`income_12m`, `base_value`), `paying` (`paying`, `total`, `silent`),
    `income_growth` (`current_12m`, `previous_12m`), `brick` (`reits`, `brick`);
  - `benchmark` (`benchmark` `cdi`, `ibov` ou `ipca`; `horizon` `12m` ou `5y`;
    `from`, `to`, `portfolio_percent`, `benchmark_percent`);
  - `years` (`positive`, `total`), `losses` (`assets[]` com `asset_id`, `label`,
    `asset_class`, `loss_percent`);
  - `quality` (`covered`, `total`, `failing`, `not_applicable`): as regras de
    Qualidade, ponderadas pelo valor de quem tem o dado. `covered` é quantos
    ativos do grupo entraram na conta, `total` quantos o grupo tem, `failing` os
    que reprovaram (em `quality_recovery`, as empresas em recuperação judicial) e
    `not_applicable` os do grupo em que a medida não se aplica, do maior valor
    para o menor: `[{ "label": "ITSA4", "reason": "holding" }]`, com `reason`
    `bank`, `insurer` ou `holding` (dívida ÷ EBITDA e margem EBITDA: banco,
    seguradora e holding; caixa operacional: banco e seguradora). Sempre presente
    (`[]` quando ninguém fica de fora por isso).
- `attention`: os pontos de atenção por ativo (do maior valor para o menor; só
  quem tem ponto). `assessed` são os ativos com fundamentos e `without_data` as
  ações e FIIs ainda sem dados. Cada ponto tem `kind` — `income_drop` (`percent`),
  `low_revenue_growth` e `low_earnings_growth` (`percent` ao ano em 5 anos),
  `low_roe` e `low_net_margin` (`percent`), `debt_above_equity` (`times`, dívida
  líquida ÷ patrimônio líquido) e `judicial_recovery` — e são fatos, não
  recomendação. Cortes em [analise.md](analise.md).
- `profile`: o perfil de agora e o das metas por classe (`null` sem ativos, ou
  sem metas); `fixed_income` + `variable` somam 100; `conservative_max` e
  `moderate_max` são os limiares de renda variável (30 e 70) que dão o rótulo
  (`conservative`, `moderate`, `aggressive`).
- `highlights`: até 3 de cada lado, só quem subiu em `best` e quem caiu em
  `worst`; ativo sem histórico não entra (`price_12m` ajusta desdobramentos).
- `references`: as referências de preço de cada ação e FII da B3 da carteira
  (inclusive os sem nenhuma referência: é dali que a pessoa escolhe ou tira o
  teto), em ordem de rótulo. Fórmulas, fontes e prêmios em
  [analise.md](analise.md#referências-de-preço). Referência pública, não é
  recomendação.
  - Cada referência é `{ "value": …, "gap": … }`: o valor em reais por cota, ou
    `null` com o motivo (`gap`, os códigos de [Teto de preço](#teto-de-preço-ceiling)).
  - `stocks[]`: `bazin` (mais `annual_average` e `years` da média), `graham` e
    `combined` (o menor dos dois, ou o que existir).
  - `funds[]`: `fund_type` (`brick`, `paper`, `hybrid`, `fund_of_funds` ou
    `null`, o tipo que a CVM dá ao fundo), `composition` (frações de imóveis,
    recebíveis e cotas de FII, somam 1; `null` sem informe), `nav` (o VP),
    `fund_yield` (mais `dividends_12m`, os proventos por cota de 12 meses, e
    `target`: o alvo em %, os alvos de tijolo e papel que entraram e os pesos),
    `combined` e `indicators` (na Análise e em `GET /assets/{id}/references`;
    `null` sem leitura): `cash_share` e os campos de `market` de
    [`GET /fundamentals`](#get-apiv1fundamentals) (liquidez de 30 e 90 pregões,
    CAGR de proventos e da cota em 3 e 5 anos, rendimento de 12 meses), a linha
    aberta da tabela de FIIs. FII nunca tem Bazin nem Graham.
  - `ceiling`: o teto escolhido, com o valor de hoje (o mesmo do ativo); muda
    pelo `PATCH /assets/{id}`.
  - `bazin_yield` é o rendimento-alvo da pessoa; `market` traz o juro real
    (taxa de compra do título IPCA+ de referência, com a data-base e o título),
    o CDI de 12 meses (bruto e depois dos 15% de IR, com a janela), os prêmios
    da pessoa e os padrões, e os alvos de hoje (`brick_target` = juro real +
    prêmio; `paper_target` = CDI líquido + prêmio; `null` sem a taxa).
- `unclassified_count` e `sources`: como em `GET /health`.

Valores em reais (`needed_contribution`, `income_12m`, `base_value`,
`current_12m`, `previous_12m`, preços das referências, `received` e `total` dos
avisos) são mascarados pela tela com o olho fechado; percentuais e contagens
não.

### `GET /api/v1/analysis/rules`

```json
{
  "rules": [
    { "rule": "max_asset", "dimension": "diversification", "enabled": true, "unit": "percent",
      "direction": "at_most", "threshold": 15.0, "default_threshold": 15.0 },
    { "rule": "beat_cdi_12m", "dimension": "returns", "enabled": true, "unit": "percent",
      "direction": "at_least", "threshold": null, "default_threshold": null }
  ],
  "bazin_yield": 6.0,
  "bazin_yield_us": 3.0,
  "market": { "real_rate": { "percent": 7.12, "base_date": "2026-11-19", "…": "…" }, "brick_premium": 2.5, "…": "…" }
}
```

As 33 regras na ordem da tela, como a pessoa as deixou (o que ela nunca mexeu
vale `default_threshold`), o rendimento-alvo do Bazin (padrão 6), o do Bazin
dos papéis dos EUA, em dólar (`bazin_yield_us`, padrão 3) e `market`, o
mesmo bloco de `references.market` da Análise: os prêmios dos FIIs (padrões
2,5 e 1,0) com as taxas e os alvos de hoje.

### `PUT /api/v1/analysis/rules`

```json
{ "rules": { "min_abroad": { "threshold": 15 }, "max_loss": { "enabled": false } }, "bazin_yield": 7.5, "bazin_yield_us": 3.5, "brick_premium": 3, "paper_premium": 0.5 }
```

Muda só as regras e os campos enviados; o resto fica como está. Cada regra leva
`enabled`, `threshold` ou os dois; `bazin_yield`, `bazin_yield_us`,
`brick_premium` e `paper_premium` são opcionais, mas o corpo precisa de ao
menos uma regra ou um deles (vazio é `422`). Responde como o `GET`. As regras
são da carteira do prefixo (sem prefixo, a carteira 1); `bazin_yield`,
`bazin_yield_us`, `brick_premium` e `paper_premium` são da pessoa e valem em
todas as carteiras. Em "Todas"
(`/portfolios/all/analysis/rules`) só esses quatro: mandar regra é `422
portfolio_required`; o `GET` de "Todas" mostra as regras da carteira 1, as que
a Análise e a Saúde de "Todas" usam.
Tudo ou nada: um valor inválido não grava nada.

- `threshold` de percentual: maior que 0 e até 100, com até duas casas. De
  contagem: inteiro de 1 até o máximo da regra — `min_assets` 50,
  `min_portfolio_assets` 100, `min_classes` 7, `min_sectors` 30,
  `income_every_month` 12.
- Regras de Qualidade (`quality_*`, exceto `quality_recovery`): percentual do valor,
  maior que 0 e até 100, com até duas casas (padrão 70).
- Regra sem limite editável (`empty_class`, `income_growth`, `brick_reit`,
  `quality_recovery` e as seis `beat_*`): mandar `threshold` é `422`; elas só ligam e desligam.
- `bazin_yield` e `bazin_yield_us`: percentual maior que 0 e até 100, com até
  duas casas (a mesma validação).
- `brick_premium` e `paper_premium`: pontos percentuais de 0 a 20, com até duas
  casas.
- Regra desconhecida, campo desconhecido ou corpo que não é objeto: `422`.

## Desempenho

Patrimônio no tempo e rentabilidade contra os índices. Método, fontes e
limites em [desempenho.md](desempenho.md). Tudo pelo dono, como o resto.

### `GET /api/v1/history/allocation?period=12m&step=month`

A fatia de cada classe e de cada ativo no fim de cada mês, com a meta que valia
no mês: a base da "distância da meta ao longo do tempo" e da concentração no
tempo da Carteira. Método e limites em [`painel.md`](painel.md).

`period`: `month`, `ytd`, `12m` (padrão), `2y`, `5y` ou `all`, como no
Desempenho (os pontos vão do fim do mês da base em diante). `step`: só `month`
(outro valor, `422`). Um ponto por mês **com foto**, no último dia gravado do
mês (o mês corrente traz a última foto até agora); mês sem foto não vira ponto.

```json
{
  "period": "12m",
  "step": "month",
  "targets_recorded_from": "2026-12-01",
  "has_targets": true,
  "assets": [
    { "asset_id": "…", "symbol": "ITSA4", "name": "Itaúsa", "asset_class": "br_stocks" },
    { "asset_id": "…", "symbol": null, "name": "Tesouro IPCA+ 2035", "asset_class": "fixed_income" }
  ],
  "points": [
    {
      "date": "2026-10-30",
      "classes": [
        { "asset_class": "br_stocks", "percent": 23.0, "target_percent": 30.0 },
        { "asset_class": "intl_stocks", "percent": 0.0, "target_percent": 20.0 },
        { "asset_class": "fixed_income", "percent": 77.0, "target_percent": 35.0 }
      ],
      "assets": [
        { "asset_id": "…", "percent": 77.0 },
        { "asset_id": "…", "percent": 23.0 }
      ]
    }
  ]
}
```

- `percent`: a fatia, em % da carteira (0–100, quatro casas), pelo valor de cada
  posição na foto do dia. `classes` traz as classes com fatia **ou** com meta
  naquele mês (a que não vem tinha as duas em zero); `assets`, os ativos com
  valor, do maior para o menor.
- `target_percent`: a meta da classe naquele mês (0 = sem meta). Vem da última
  versão do histórico das metas que já valia no dia do ponto; **antes da
  primeira versão**, a meta de hoje.
- `targets_recorded_from`: o dia da primeira versão registrada (a migração 0038
  grava a meta de quem já tinha, no dia do deploy); `null` sem nenhuma meta. A
  tela usa para dizer "contra a meta de cada mês desde dd/mm/aaaa; antes, a de
  hoje".
- `assets`: o cadastro de hoje dos ativos que aparecem nos pontos. A classe é a
  de **hoje** (a foto guarda ativo, quantidade e preço, não a classe do dia); o
  ativo que saiu do cadastro fica fora da conta (da fatia e do total).
- Sem foto, `points` e `assets` vêm `[]`.

### `GET /api/v1/history/net-worth?period=12m`

O patrimônio no tempo, separado em aplicado e ganho. Uma foto por dia corrido
(horário de Brasília) desde o primeiro lançamento do livro; a de hoje é tirada
depois do fechamento e, antes dela, o ponto de hoje é calculado na hora e vem
com `partial: true`. Método em [`desempenho.md`](desempenho.md).

`period`: `month` (desde o fim do mês passado), `ytd` (desde 31/12), `12m`
(padrão), `2y`, `5y` ou `all`. Outro valor é `422`. Os pontos começam no
fechamento de base do período (o último em ou antes do começo dele).

```json
{
  "period": "12m",
  "starts_on": "2026-11-23",
  "rebuilding_since": null,
  "points": [
    { "date": "2026-11-23", "market_value": 1000.0, "invested": 1000.0, "gain": 0.0, "income": 0.0, "partial": false },
    { "date": "2026-11-25", "market_value": 1490.0, "invested": 1500.0, "gain": -10.0, "income": 12.5, "partial": true }
  ],
  "summary": {
    "from": null, "to": "2026-11-25",
    "start_value": 0.0, "contributions": 1500.0, "market": -10.0, "income": 12.5, "end_value": 1490.0,
    "invested": 1500.0, "gain": -10.0, "income_total": 12.5
  }
}
```

- `starts_on`: o primeiro dia da série, que é o do lançamento mais antigo
  (`null` sem série: livro vazio).
- `rebuilding_since`: o livro mudou no passado (importação, lançamento antigo
  editado ou apagado) e a série está sendo refeita em segundo plano desde
  essa data; os pontos ainda são os de antes. `null` quando a série está em
  dia. A tela pergunta de novo enquanto não for `null`.
- `invested`: a soma dos fluxos desde `starts_on` — o que a pessoa pôs
  (compras com taxas) menos o que tirou (vendas, resgates, amortizações).
  `gain = market_value - invested`, o ganho de preço.
- `income`: proventos líquidos recebidos (pela data de pagamento) desde
  `starts_on`. Não estão em `gain`; estão na rentabilidade.
- `summary` (patrimônio × aportado; `null` sem série): de onde veio a variação
  do patrimônio no período, `end_value = start_value + contributions + market`.
  `from` é o fechamento de base; `null` quando a janela começa do zero (o
  período `all`, ou uma série mais nova que o período), e aí `start_value` é 0.
  `contributions`: aportes menos retiradas depois da base; `market`: o que o
  preço fez; `income`: proventos recebidos no período (fora do patrimônio).
  `invested`, `gain` e `income_total` são desde `starts_on`. Método em
  [desempenho.md](desempenho.md#patrimônio--aportado).

### `GET /api/v1/performance?period=12m&benchmarks=cdi,ipca,ibov,ifix`

Rentabilidade pelo método de cotas (TWR) contra os índices, os cartões de 12
meses e desde o início, a tabela mês × ano (ano a ano) e o resumo dos meses.
Percentuais de 0 a 100, com 4 casas.

`period` como acima. `benchmarks`: lista de `cdi`, `selic`, `ipca`, `ibov`,
`ifix`, `sp500_brl` (S&P 500 em reais) e `btc_brl` (Bitcoin em reais) (padrão
`cdi,ipca,ibov,ifix`; índice desconhecido é `422`). Os dois últimos são as
referências das classes de fora; a tela não os pede aqui.

```json
{
  "period": "12m",
  "starts_on": "2026-11-23",
  "rebuilding_since": null,
  "window": { "from": "2026-11-23", "to": "2026-11-25" },
  "return_percent": 1.2345,
  "benchmarks": [
    { "code": "cdi", "label": "CDI", "return_percent": 0.1016, "as_of": "2026-11-25" },
    { "code": "ipca", "label": "IPCA", "return_percent": null, "as_of": null }
  ],
  "points": [
    { "date": "2026-11-23", "portfolio": 0.0, "benchmarks": { "cdi": 0.0, "ipca": 0.0 } },
    { "date": "2026-11-25", "portfolio": 1.2345, "benchmarks": { "cdi": 0.1016, "ipca": null } }
  ],
  "summary": {
    "twelve_months": {
      "from": "2026-11-23", "to": "2026-11-25", "return_percent": 1.2345,
      "cdi_percent": 0.1016, "cdi_as_of": "2026-11-25",
      "excess_over_cdi": 1.1317, "percent_of_cdi": 1215.0, "full_window": false
    },
    "since_start": { "...": "o mesmo formato" }
  },
  "years": [
    { "year": 2026, "months": [null, null, null, null, null, null, null, null, null, null, 1.2345, null],
      "return_percent": 1.2345, "cdi_percent": 0.1016,
      "accumulated": [null, null, null, null, null, null, null, null, null, null, 1.2345, null],
      "accumulated_percent": 1.2345,
      "benchmarks": {
        "cdi": { "months": ["…12 valores…"], "accumulated": ["…12 valores…"],
                 "return_percent": 0.1016, "accumulated_percent": 0.1016, "as_of": "2026-11-25" },
        "ipca": { "months": ["…"], "accumulated": ["…"], "return_percent": null, "accumulated_percent": null, "as_of": null }
      } }
  ],
  "months_summary": {
    "best": { "year": 2026, "month": 11, "return_percent": 1.2345 },
    "worst": { "year": 2026, "month": 11, "return_percent": 1.2345 },
    "positive": 1, "negative": 0, "flat": 0,
    "versus": [
      { "code": "cdi", "label": "CDI", "above": 1, "compared": 1 },
      { "code": "ipca", "label": "IPCA", "above": 0, "compared": 0 }
    ]
  }
}
```

- `rebuilding_since`: como em `GET /history/net-worth`.
- `return_percent`: pelo método de cotas, com os proventos recebidos como
  retorno (não como aporte).
- `window`: as datas que a conta usou de fato (`from` é o fechamento de base;
  se a série é mais nova que o período, é a primeira foto). `null`, com
  `return_percent: null`, sem série.
- `benchmarks[].return_percent` e os valores de `points[].benchmarks` são
  `null` quando o índice ainda não tem dado na janela (o IPCA do mês sai no
  mês seguinte); `as_of` é o último dia coberto por dado publicado.
- `points[]`: tudo acumulado desde `window.from`, um ponto por foto.
- `excess_over_cdi`: quanto a carteira rendeu acima (+) ou abaixo (−) do CDI,
  de forma composta, `(1 + r) / (1 + cdi) - 1`. `percent_of_cdi`: `r / cdi`
  em % (só com CDI positivo). `full_window`: a série cobre o período inteiro.
- `years[].months`: janeiro a dezembro; `null` onde não há série. Cada mês
  mede do último fechamento do mês anterior ao último do mês (o corrente, até
  hoje).
- `years[].accumulated` e `accumulated_percent`: desde a primeira foto até o
  fim de cada mês e do ano (modo "Acumulado" da tela).
- `years[].benchmarks`: cada índice pedido nas **mesmas janelas** da carteira:
  `months` (cada mês), `accumulated` (desde a primeira foto até o fim de cada
  mês), `return_percent` (o ano), `accumulated_percent` (até o fim do ano) e
  `as_of` (último dia coberto no ano). `null` onde o índice não tem dado.
- `months_summary`: melhor e pior mês da série (`month` de 1 a 12; no empate,
  o mais antigo; `null` sem mês medido), quantos meses ficaram positivos,
  negativos e no zero, e, para cada índice pedido, em quantos meses a carteira
  rendeu mais que ele (`above`) entre os que tinham dado do índice
  (`compared`). Método em [desempenho.md](desempenho.md#ano-a-ano).

### `GET /api/v1/performance/classes?period=12m`

Desempenho por classe: o peso de cada classe no patrimônio do fim do período e
a rentabilidade dela pelo método de cotas (cada classe como uma carteira só
dela, sem viés de aporte), ao lado do índice da classe na mesma janela. A
janela é a da rentabilidade da carteira no mesmo `period` (os mesmos valores
de `GET /performance`); a série das classes é refeita na leitura, sem gravar.

```json
{
  "period": "12m",
  "rebuilding_since": null,
  "window": { "from": "2025-11-27", "to": "2026-11-27" },
  "classes": [
    { "asset_class": "br_reits", "market_value": 2250.0, "weight_percent": 69.0184,
      "return_percent": 6.1054, "from": "2025-11-27", "to": "2026-11-27", "full_window": true,
      "benchmark": { "code": "ifix", "label": "IFIX", "return_percent": 1.0, "as_of": "2026-11-26" } },
    { "asset_class": "crypto", "market_value": 0.0, "weight_percent": 0.0,
      "return_percent": -3.1, "from": "2025-11-27", "to": "2026-03-10", "full_window": false,
      "benchmark": { "code": "btc_brl", "label": "Bitcoin em reais", "return_percent": 4.2, "as_of": "2026-03-09" } }
  ]
}
```

- Só as classes que tiveram patrimônio em algum dia do período, na ordem das
  classes (`asset_class` como em [Classes de ativo](#classes-de-ativo)).
  `window: null` e `classes: []` sem série.
- `from`/`to`: a janela da classe — a base do período, ou o dia em que a classe
  recebeu o primeiro dinheiro; o fim do período, ou o dia em que a classe zerou
  (`market_value` 0). `full_window`: a classe mede o período inteiro.
- `weight_percent`: patrimônio da classe no fim ÷ patrimônio da carteira.
- `benchmark`: IFIX para `br_reits`, Ibovespa para `br_stocks`, CDI para
  `fixed_income`, S&P 500 em reais (`sp500_brl`, label `"S&P 500 em reais"`)
  para `intl_stocks` e `us_reits`, Bitcoin em reais (`btc_brl`, label
  `"Bitcoin em reais"`) para `crypto`; `null` só em `intl_fixed_income`.
  `return_percent: null` quando o índice não tem dado na janela. Os índices de
  fora são o fechamento do Yahoo vezes o dólar do dia
  ([desempenho.md](desempenho.md#fontes)).
- `period` inválido é `422`. Método em [desempenho.md](desempenho.md#por-classe).

### `GET /api/v1/performance/attribution?period=12m`

De onde veio o retorno: quanto cada classe e cada ativo fizeram da
rentabilidade da carteira no período, em pontos percentuais. A cada dia, o
peso da véspera vezes o retorno do dia (com os proventos no ativo que pagou e
o custo da compra no ativo comprado), e os dias encadeados pelo GRAP: as
contribuições somam a rentabilidade da carteira pelo método de cotas, a mesma
de `GET /performance` no mesmo `period`. Refeito na leitura, sem gravar.
Método, fórmula e exemplo em [desempenho.md](desempenho.md#de-onde-veio-o-retorno).

```json
{
  "period": "all",
  "rebuilding_since": null,
  "window": { "from": "2026-11-26", "to": "2026-11-27" },
  "return_percent": 4.0381,
  "total_pp": 4.04,
  "classes": [
    { "asset_class": "br_reits", "contribution_pp": 3.62, "return_percent": 6.1054,
      "average_weight_percent": 58.6777, "from": "2026-11-26", "to": "2026-11-27" },
    { "asset_class": "fixed_income", "contribution_pp": 0.42, "return_percent": 1.0,
      "average_weight_percent": 41.3223, "from": "2026-11-26", "to": "2026-11-27" }
  ],
  "assets": [
    { "asset_id": "9b1c…", "label": "KNRI11", "asset_class": "br_reits", "contribution_pp": 3.62,
      "return_percent": 6.1054, "average_weight_percent": 58.6777, "from": "2026-11-26", "to": "2026-11-27" },
    { "asset_id": "4e07…", "label": "CDB Fictício", "asset_class": "fixed_income", "contribution_pp": 0.42,
      "return_percent": 1.0, "average_weight_percent": 41.3223, "from": "2026-11-26", "to": "2026-11-27" }
  ]
}
```

- `return_percent`: a rentabilidade da carteira no período, com 4 casas (a de
  `GET /performance`); `total_pp`, a mesma com 2 casas. `null`, com listas
  vazias, sem série (`window: null`) ou sem dia medido.
- `contribution_pp`: em pontos percentuais, com 2 casas, arredondadas pelos
  maiores restos: as classes somam exatamente `total_pp`, e os ativos também.
  Nenhuma se afasta do valor exato 0,01 ou mais.
- `classes[]` e `assets[]` vêm da maior contribuição para a menor. Entram as
  classes e os ativos que tiveram dinheiro em algum dia do período, ou que
  pagaram provento nele. `label` é o nome que a tela mostra (o ticker; o nome,
  no Tesouro e na renda fixa por valor).
- `return_percent` de cada linha: a rentabilidade própria pelo método de
  cotas, nos dias em que teve dinheiro (a da classe é a de
  `GET /performance/classes`); `null` quando não teve dinheiro em nenhum dia
  (só um provento pago depois de vender tudo, que conta na contribuição).
- `average_weight_percent`: a média do peso de cada véspera em todos os dias
  medidos do período; as classes somam 100.
- `from`/`to`: o primeiro dia medido (a base do período, ou o dia em que
  recebeu o primeiro dinheiro) e o último (o fim do período, ou o dia em que
  zerou); `null` sem dia com dinheiro.
- `rebuilding_since` como em `GET /history/net-worth`. `period` inválido é
  `422`.

### `GET /api/v1/risk?window=12m`

Risco da carteira e de cada ativo na janela: volatilidade anualizada, retorno,
queda máxima (com as datas), correlação entre os ativos, a parte de cada um no
risco da carteira de hoje e as duas curvas no tempo (queda desde o pico e
volatilidade móvel). Método, fórmulas e limites em
[`risco.md`](risco.md). Lê só o banco (a sincronia em segundo plano enche o
histórico). Percentuais de 0 a 100 com 2 casas; correlação de −1 a 1 com 3.

`window`: `6m`, `12m` (padrão), `24m`, `36m` ou `60m`; outro valor é `422`.

```json
{
  "window": "12m",
  "from": "2025-11-26",
  "to": "2026-11-26",
  "trading_days": 249,
  "limits": { "min_returns": 20, "min_common": 60, "trading_days_per_year": 252.0, "rolling_days": 63 },
  "rebuilding_since": null,
  "portfolio": {
    "from": "2025-11-26", "to": "2026-11-26", "full_window": true, "returns": 249,
    "volatility_percent": 8.42, "return_percent": 11.37,
    "drawdown": { "depth_percent": -6.85, "peak": "2026-03-04", "trough": "2026-04-08", "recovered": "2026-05-21" }
  },
  "benchmark": { "code": "ibov", "label": "Ibovespa", "...": "o mesmo formato de portfolio" },
  "model": { "volatility_percent": 5.61, "days": 249, "covered_weight_percent": 29.26 },
  "assets": [
    { "asset_id": "…", "label": "Tesouro IPCA+ 2035", "asset_class": "fixed_income", "weight_percent": 70.74,
      "status": "no_series", "metrics": null, "risk_share_percent": null, "in_correlation": false },
    { "asset_id": "…", "label": "ITSA4", "asset_class": "br_stocks", "weight_percent": 23.31,
      "status": "ok", "metrics": { "...": "o mesmo formato de portfolio" },
      "risk_share_percent": 61.2, "in_correlation": true }
  ],
  "correlation": {
    "asset_ids": ["…", "…"],
    "values": [[1.0, 0.31], [0.31, 1.0]],
    "top_pairs": [{ "a": "…", "b": "…", "value": 0.31, "days": 249 }]
  },
  "drawdown_series": [
    { "date": "2025-11-26", "portfolio": null, "benchmark": 0.0 },
    { "date": "2026-03-04", "portfolio": 0.0, "benchmark": 0.0 },
    { "date": "2026-04-08", "portfolio": -6.85, "benchmark": -12.4 }
  ],
  "rolling_volatility": [
    { "date": "2026-02-25", "portfolio": 10.8, "benchmark": 16.0 },
    { "date": "2026-11-26", "portfolio": 8.0, "benchmark": 16.8 }
  ]
}
```

- `from`/`to`: o fechamento de base (o último pregão em ou antes de hoje menos
  a janela) e o último pregão guardado; `trading_days`, os pregões entre eles.
  `null` sem pregão nenhum guardado.
- `portfolio`: pela cota (método de cotas). `null` sem série. `benchmark`: o
  Ibovespa, `null` sem dado.
- Métricas (`portfolio`, `benchmark`, `assets[].metrics`): `from`/`to` são a
  primeira e a última data com valor na janela; `full_window` diz se a série
  já tinha valor no fechamento de base; `returns`, quantos retornos diários
  entraram. Com menos de `limits.min_returns`, `volatility_percent`,
  `return_percent` e `drawdown` vêm `null`. `drawdown: null` com `return_percent`
  preenchido é "sem queda na janela"; `recovered: null` é "ainda não
  recuperou".
- `assets[]`: os ativos com quantidade, do maior peso para o menor.
  `weight_percent` é o peso na carteira inteira hoje. `status`: `ok`, `short`
  (menos de `min_returns` retornos), `no_series` (renda fixa por valor, preço
  manual) ou `pays_along_the_way` (título do Tesouro que paga juros ou renda no
  caminho). O ativo é medido em reais, no pé de hoje (desdobramentos
  desfeitos) e com os proventos por cota dentro.
- `risk_share_percent`: a parte do risco da carteira de hoje que vem do ativo
  (somam 100; pode ser negativa); `null` fora da conta (sem série, histórico
  curto, menos de `min_common` retornos ou série mais curta que a janela).
- `model`: a carteira de hoje medida na janela (pesos de hoje), com os pregões
  em comum que entraram e o peso coberto pela conta. `null` sem ativo na conta
  ou com menos de `min_common` pregões em comum.
- `correlation`: a matriz dos ativos com `in_correlation: true` (pelo menos
  `min_common` retornos), na ordem de `asset_ids`; `values[i][j]` é `null` no
  par com menos de `min_common` pregões em comum. `top_pairs`: os 5 maiores
  valores fora da diagonal, do maior para o menor.
- `drawdown_series`: a queda de cada pregão da janela em relação ao maior nível
  visto desde o fechamento de base, em % (0 no pico, negativo abaixo), um ponto
  por pregão. É a conta da queda máxima, data a data: **o menor valor de
  `portfolio` é o `portfolio.drawdown.depth_percent`**, e o do `benchmark`, o do
  `benchmark.drawdown`. Cada lado é `null` onde a série não existe (a carteira
  mais nova que a janela) e em toda a série que tem menos de `min_returns`
  retornos (como a queda máxima). Só as datas em que ao menos um lado existe;
  vazia sem série nenhuma.
- `rolling_volatility`: a volatilidade dos últimos `limits.rolling_days` (63)
  pregões que terminam em cada data, anualizada, em %, pelo mesmo desvio-padrão
  do `volatility_percent`. O primeiro ponto é o 63º pregão depois do
  fechamento de base (ou depois do começo da série, na carteira nova); retorno
  que falta dentro da janela (série que parou) é pulado, com no mínimo 60 dos
  63, senão o ponto é `null`. **A ponta da linha é a volatilidade dos últimos 63
  pregões, não a da janela inteira do topo**: as duas coincidem só quando a
  janela tem 63 retornos. Vazia (ou só com o `benchmark`) quando a série não
  tem 63 pregões na janela.

### `GET /api/v1/risk/diversification`

A **diversificação do risco** nas cinco janelas de uma vez: a correlação média
dos pares de ativos em cada janela e os pares que menos andam juntos. Uma
leitura do banco (a da janela mais longa) e a conta de cada janela sobre ela,
a mesma de `GET /risk?window=`: a `average` de cada janela é a média simples
dos valores fora da diagonal da matriz daquele `/risk`, e `lowest_pairs[0]` é
o menor deles. Não busca nada na hora. Método em [`risco.md`](risco.md).

```json
{
  "to": "2026-11-26",
  "min_common": 60,
  "rebuilding_since": null,
  "windows": [
    {
      "window": "12m", "assets": 7, "pairs": 21, "average": 0.34,
      "lowest_pairs": [
        { "a": "…", "b": "…", "a_label": "IVVB11", "b_label": "Tesouro Selic 2029", "value": -0.21, "days": 249 }
      ]
    }
  ]
}
```

- `windows`: sempre as cinco (`6m`, `12m`, `24m`, `36m`, `60m`), da menor para
  a maior. `assets`: os ativos na matriz da janela (com pelo menos `min_common`
  pregões nela: a janela longa só conta quem já existia). `pairs`: os pares com
  número. `average`: a média simples da correlação, 3 casas; `null` sem nenhum
  par. `lowest_pairs`: até 5 pares, do menor valor para o maior (negativo =
  anda em sentido oposto), com o nome dos dois ativos.
- Nenhum valor em reais.

### `POST /api/v1/imports/b3/preview`

Lê as planilhas `.xlsx` que a Área do Investidor da B3 exporta, confronta com
a carteira da pessoa e devolve a **prévia** com o **plano**: o que entra, o
que já existe e o que conflita. **Só lê: não grava nada.** Formato das
planilhas, mapeamento e regras em [`importacao-b3.md`](importacao-b3.md).

`multipart/form-data` com um ou mais arquivos (qualquer nome de campo com
`filename`; a tela usa `files`) e, opcional, uma parte de texto `decisions`
com as escolhas da pessoa, em JSON (até 256 KiB):

```json
{
  "assets": {
    "KNRI11": { "asset_class": "br_reits" },
    "HGLG11": { "opening": { "quantity": 5, "unit_price": 100 } },
    "BOVV11": { "skip": true }
  }
}
```

- a chave é o `key` do ativo na prévia;
- `asset_class`: a classe de um ativo **novo** da B3 (num ativo que já existe
  e no Tesouro, ignorada). Com `class_basis: "code"`, a gravação exige esta
  confirmação;
- `opening`: o saldo inicial que a pessoa escolheu no lugar do sugerido
  (`quantity` 0 = sem saldo inicial; `unit_price` nulo = custo desconhecido);
  de 0 a 10^15;
- `skip`: deixa o ativo inteiro (lançamentos e proventos) de fora.

Limites: **10 MiB** no corpo todo (estas são as únicas rotas acima do teto
geral de 64 KiB), até **10 arquivos**. Os arquivos ficam só na memória do
pedido; nada do conteúdo vai para log nem para mensagem de erro.

Datas desta rota são datas de calendário `aaaa-mm-dd` (não RFC 3339); dinheiro
e quantidade são número JSON.

```json
{
  "files": [
    {
      "index": 0, "name": "negociacao.xlsx", "status": "read",
      "kinds": ["trades"], "problem": null, "message": null, "missing_columns": [],
      "rows": 5, "accepted": 4, "unrecognized": 1, "ignored": 0
    }
  ],
  "assets": [
    {
      "key": "PETR4",
      "name": "PETROLEO BRASILEIRO S.A. PETROBRAS",
      "suggested_class": "br_stocks",
      "class_basis": "name",
      "listed_on_b3": true,
      "treasury": false,
      "totals": {
        "bought_quantity": 105, "sold_quantity": 50,
        "bought_value": 3150.5, "sold_value": 1700, "net_quantity": 55,
        "income_received": 213.75, "income_provisioned": 216
      },
      "trades": [
        {
          "external_ref": "b3:v1:trade:3f2a...", "date": "2026-01-05", "side": "buy",
          "market": "fractional", "code": "PETR4", "institution": "CORRETORA EXEMPLO S/A",
          "quantity": 5, "unit_price": 30.1, "total": 150.5, "line": 3
        }
      ],
      "events": [
        {
          "external_ref": "b3:v1:event:...", "date": "2026-03-20", "kind": "bonus",
          "direction": "credit", "code": "PETR4", "product": "PETR4 - PETROLEO ...",
          "quantity": 10, "unit_price": null, "value": null, "institution": null,
          "description": "Bonificação em Ativos", "treasury": false,
          "source": "movements", "line": 6
        }
      ],
      "income": [
        {
          "external_ref": "b3:v1:income:...", "kind": "jcp", "status": "received",
          "date": "2025-12-18", "code": "PETR4", "product": "PETR4 - PETROLEO ...",
          "quantity": 150, "unit_price": 0.5, "net_amount": 63.75,
          "institution": null, "source": "movements", "line": 3
        }
      ]
    }
  ],
  "unrecognized": [
    {
      "file": 0, "sheet": "Negociação", "line": 6,
      "reason_code": "unsupported_market",
      "reason": "mercado ainda nao suportado (opcoes, termo, futuro)",
      "text": "05/03/2026 | Compra | Opção de Compra sobre Ações | ..."
    }
  ],
  "ignored": [
    { "reason_code": "settlement", "reason": "compra ou venda liquidada: vem da planilha de Negociacao", "count": 3 }
  ],
  "summary": {
    "assets": 1, "trades": 2, "events": 1, "income": 2, "unrecognized": 1, "ignored": 3,
    "first_date": "2025-12-18", "last_date": "2026-04-02"
  },
  "plan": {
    "digest": "9c1f0a3b5d7e9f11a2b4c6d8e0f1a3b5",
    "ready": true,
    "assets": [
      {
        "key": "PETR4", "action": "update", "asset_id": "0b6c…", "symbol": "PETR4",
        "display_name": "Petrobras", "asset_class": "br_stocks", "class_basis": "name",
        "listed_on_b3": true, "treasury": false,
        "class_editable": false, "class_needs_confirmation": false,
        "current_quantity": 120, "final_quantity": 125,
        "opening": {
          "date": "2026-01-04", "quantity": 70, "unit_price": null,
          "suggested_quantity": 70, "suggested_unit_price": null,
          "basis": "keeps_quantity", "chosen": false
        },
        "replaced": [ { "kind": "opening", "date": "2026-05-01", "quantity": 120, "unit_price": null } ],
        "conflict": null,
        "counts": {
          "new_transactions": 2, "existing_transactions": 0, "new_income": 1,
          "replaced_income": 0, "existing_income": 0, "not_imported": 1
        }
      }
    ],
    "lines": {
      "b3:v1:trade:3f2a...": { "status": "new", "reason_code": null },
      "b3:v1:income:...": { "status": "existing", "reason_code": "same_ref" }
    },
    "summary": {
      "assets_created": 0, "assets_updated": 1, "assets_skipped": 0,
      "transactions_new": 2, "transactions_existing": 0,
      "income_new": 1, "income_replaced": 0, "income_existing": 0,
      "openings": 1, "not_imported": 1, "conflicts": 0, "needs_confirmation": 0
    }
  }
}
```

- `files[].status`: `read`, `unknown_format` (abriu, mas não é nenhuma planilha
  conhecida ou o layout mudou) ou `unreadable` (não abriu como `.xlsx`).
  `problem` diz por quê: `unknown_format`, `missing_columns` (com
  `missing_columns`), `position_sheet`, `not_xlsx`, `legacy_xls`, `corrupt`,
  `too_large`. `kinds`: `trades`, `movements`, `income_received`,
  `income_provisioned`. Um arquivo que não foi lido não derruba o envio: os
  outros seguem.
- `assets[]`, ordenado por `key`. Ativo de renda fixa do Tesouro Direto tem
  `treasury: true`, `suggested_class: "fixed_income"`, `listed_on_b3: false` e
  `key` com o nome do título (não tem código); o preço é da frente do Tesouro.
- `suggested_class` e `listed_on_b3` são sugestão pelas regras de
  `GET /symbols`; `class_basis` diz a base: `name` (nome do produto), `code`
  (só o código — a Negociação não traz nome; a tela pede para conferir) ou
  `treasury`.
- `external_ref` é estável (`b3:v1:<trade|event|income>:<hash>`): o mesmo
  negócio em dois arquivos de períodos que se sobrepõem tem a mesma chave. Linha
  repetida entre arquivos do mesmo envio entra uma vez; a outra vai para
  `ignored` como `duplicate_in_request`.
- `trades[].market`: `spot` ou `fractional` (o `F` do código já saiu).
  `events[].kind`: `split`, `reverse_split`, `bonus`, `fraction_in_kind`,
  `amortization`, `redemption`, `maturity`, `treasury_movement`.
  `income[].kind`: `dividend`, `jcp`, `yield`, `reimbursement`,
  `fraction_auction`; `net_amount` é sempre o líquido. `status`: `received` ou
  `provisioned` (`date` pode ser `null` neste).
- `unrecognized[]` são linhas que o Prumo não soube ler (`reason_code`:
  `invalid_date`, `invalid_number`, `unknown_side`, `unsupported_market`,
  `invalid_code`, `unknown_direction`, `unknown_movement`, `update`,
  `subscription`, `no_code`, `missing_value`, `missing_quantity`,
  `unknown_income_type`, `income_debit`). `ignored[]` são linhas entendidas e
  deixadas de fora de propósito (`settlement`, `custody_transfer`,
  `transferred`, `lending`, `duplicate_in_request`), contadas por motivo.
  `reason` é texto do servidor (sem acento); a tela escolhe o dela pelo
  `reason_code`.
- `plan` é o que a gravação faria com estes arquivos, estas decisões e a
  carteira de agora:
  - `plan.lines` dá, por `external_ref`, o destino de cada linha de `assets[]`:
    `status` `new` (entra), `existing` (já está no livro ou na Renda),
    `conflict` (o livro recusaria) ou `not_imported` (fica de fora), e o
    `reason_code`: `same_ref` (já importada), `same_entry` (é o lançamento
    digitado igual: mesmo ativo, tipo, data, quantidade e preço até 2% —
    o "Já comprei"), `same_income`, `replaces_provisioned` (entra no lugar do
    provento a receber), `replaces_automatic` (entra no lugar do provento
    automático do mesmo pagamento e valor), `superseded_by_received`, `provisioned_without_date`,
    `asset_skipped`, `treasury_unidentified`, `treasury_interest`,
    `fraction_in_kind`, `event_debit`, `reverse_split_unclear`,
    `missing_quantity`, `missing_value`, `exceeds_position`, `unit`, `invalid`.
  - `plan.assets[]`, por `key`: `action` `create` (o ativo nasce), `update`
    (já existe e ganha lançamento ou provento), `skip` (a pessoa deixou de
    fora) ou `nothing`; o símbolo que será gravado (o título do Tesouro já como
    `TD-<tipo>-<vencimento>`); a classe (num ativo que já existe, a dele;
    `class_editable` só em ativo novo da B3; `class_needs_confirmation` trava a
    gravação até vir `asset_class` nas decisões); `current_quantity` e
    `final_quantity` (depois de gravar; nulo com conflito ou sem lançamento
    novo); `opening`, o saldo inicial do ativo depois da importação (datado na
    véspera do primeiro lançamento; `basis` `covers_sales`, `keeps_quantity`
    ou `none`; `chosen` quando veio das decisões); `replaced`, os saldos
    iniciais e ajustes digitados que ele substitui; e `conflict`
    (`reason_code` `exceeds_position`, `invalid_opening`, `unit`, `invalid`;
    `detail` é texto do servidor, com número — a tela usa o dela).
  - `plan.ready`: sem conflito e sem classe por confirmar (ativo deixado de
    fora não trava). `plan.digest` resume tudo o que seria gravado; a gravação
    pede o mesmo.

**Várias carteiras: cada corretora numa carteira** (resposta 3 do dono). O
extrato da B3 é do CPF inteiro. As linhas vão para as carteiras pela coluna
"Instituição": com uma carteira (ativa) só, tudo vai para ela; senão vale a
escolha da tela (`decisions.institutions`), depois a ligação gravada
([`/imports/b3/institutions`](#ligações-de-corretora-apiv1importsb3institutions)),
e a corretora sem nenhuma das duas fica **por escolher** e trava a gravação.
A rota é de uma carteira (`all` é `422 portfolio_required`): é a sugestão da
tela para a corretora nova. Cada carteira tem o próprio plano. A resposta
ganha:

```json
{
  "plan": { "...": "o plano da carteira da rota (com uma carteira só, o plano inteiro)" },
  "plans": [
    { "portfolio_id": "…", "name": "Minha carteira", "plan": { "...": "como plan" } },
    { "portfolio_id": "…", "name": "Reserva", "plan": { "...": "como plan" } }
  ],
  "institutions": [
    { "key": "corretora ficticia s.a.", "name": "CORRETORA FICTÍCIA S.A.", "lines": 12,
      "portfolio_id": "…", "source": "link" },
    { "key": "outra dtvm", "name": "OUTRA DTVM", "lines": 3, "portfolio_id": null, "source": null }
  ],
  "needs_portfolio": 1,
  "digest": "…",
  "ready": false
}
```

- `institutions[].key`: o texto da planilha sem acento, caixa nem espaço a
  mais (vazio = linhas sem corretora, que não viram ligação). `source`:
  `only_portfolio`, `choice` ou `link`; `null` = por escolher.
- `plans`: a carteira da rota primeiro (sempre, mesmo sem linhas), depois as
  outras que recebem linhas. `plan` é `plans[0].plan`.
- `digest`: o que a gravação confere. Com só a carteira da rota recebendo
  linhas, é `plan.digest` (o de sempre); senão, o resumo dos planos e dos
  destinos.
- `ready`: todos os planos prontos e `needs_portfolio` zero.
- Linha já gravada noutra carteira da pessoa (a corretora mudou de carteira
  depois) aparece como `existing` (`same_ref`): não duplica. Para mudar
  posição de carteira, use a [transferência](#post-apiv1transfers).

Decisões a mais:

```json
{
  "institutions": {
    "outra dtvm": { "portfolio_id": "…", "remember": true }
  },
  "portfolios": {
    "<id da carteira>": { "assets": { "WEGE3": { "opening": { "quantity": 5 } } } }
  }
}
```

`institutions`: a carteira de cada corretora neste envio (carteira que não é
da pessoa ou arquivada é `422`); `remember: true` grava a ligação junto com a
importação (a linha sem corretora não vira ligação: `422`). `portfolios`: as
decisões de uma carteira por cima das de `assets` (o saldo inicial do mesmo
papel em duas carteiras é de cada uma).

Erros: `401` sem credencial; `413 payload_too_large` acima de 10 MiB; `422`
sem arquivo, com mais de 10 arquivos, fora de `multipart/form-data` ou com
`decisions` inválidas; `422 unreadable_file` se a leitura de um arquivo entrar
em pânico (o arquivo é entrada não confiável; o erro cita só o nome dele, e
nada de dentro).

### `POST /api/v1/imports/b3/commit`

Grava o plano conferido, **tudo ou nada**. O servidor não guarda nada entre a
prévia e a gravação: a tela reenvia **os mesmos arquivos e as mesmas
decisões** da última prévia, mais o `digest` dela na parte `decisions`:

```json
{ "digest": "9c1f0a3b5d7e9f11a2b4c6d8e0f1a3b5", "assets": { "KNRI11": { "asset_class": "br_reits" } } }
```

O servidor relê os arquivos, trava cada carteira do envio
(`b3_import:{carteira}`), refaz os planos ali dentro e grava só se o `digest`
for o mesmo (o `digest` do envio, não o de um plano). Numa transação: cria os ativos
novos, troca os saldos iniciais e ajustes digitados pelo saldo inicial do
plano, grava os lançamentos (`source: "b3_import"`, `external_ref` da linha)
e refaz a posição de cada ativo, dá o `external_ref` ao lançamento digitado
que bateu com a linha, grava os proventos (`source: "b3_import"`) e troca o
provisionado pelo recebido. Qualquer erro desfaz tudo. Reimportar os mesmos
arquivos grava zero.

```json
{
  "summary": { "assets_created": 3, "assets_updated": 1, "transactions_new": 6, "income_new": 3, "income_replaced": 1, "...": "como plan.summary, somado" },
  "portfolios": [ { "portfolio_id": "…", "summary": { "...": "o da carteira" } } ],
  "not_imported": [ { "portfolio_id": "…", "key": "WEGE3", "external_ref": "b3:v1:income:...", "reason_code": "provisioned_without_date" } ],
  "skipped_assets": ["BOVV11"],
  "unrecognized": 2,
  "ignored": 4,
  "linked_institutions": 1
}
```

Depois de gravar: a série de desempenho fica marcada para refazer desde o
lançamento ou provento mais antigo que a gravação escreveu ou apagou (os
gatilhos da série, ver [Desempenho](#desempenho)), e a tarefa de
reconstrução a refaz inteira dali em diante; os ativos novos buscam cotação e
histórico de dividendos em segundo plano. O caixa (`GET /cash`) só conta o que
é de `cash_since` em diante: importar anos de histórico não o enche de
proventos e vendas antigos. A resposta sai com `Cache-Control: no-store`.

Erros: os de `preview`; `422 validation_failed` sem `digest`;
`409 preview_stale` quando o plano refeito não é o conferido (nada gravado:
confira a prévia de novo); `422 import_blocked` com conflito, classe por
confirmar ou corretora sem carteira (nada gravado); `409 asset_already_exists`
se outro pedido criou o mesmo ativo no meio (nada gravado).

### Ligações de corretora: `/api/v1/imports/b3/institutions`

Rota da pessoa (sem prefixo de carteira: o extrato é do CPF).

`GET` — as corretoras ligadas, pela chave:

```json
{ "institutions": [ { "institution": "outra dtvm", "portfolio_id": "…" } ] }
```

`PUT` — liga (ou troca) uma corretora; `portfolio_id: null` desliga.
Responde a lista nova.

```json
{ "institution": "OUTRA DTVM", "portfolio_id": "…" }
```

`institution` vira a chave (sem acento, caixa nem espaço a mais); vazia é
`422`. Carteira que não é da pessoa ou está arquivada: `422`.

## Lançamentos

Toda mudança de quantidade é um **lançamento** datado no livro do ativo, e a
quantidade do ativo é a soma do livro — uma fonte da verdade só. Do livro
saem o **preço médio**, o **custo**, o **lucro realizado** e a
**rentabilidade** de cada posição. A regra é a da Receita: custo médio
ponderado, com as taxas da compra somadas ao custo; a venda não muda o preço
médio. O código é `backend/src/domain/ledger.rs`.

### Tipos (`kind`)

| `kind` | Quantidade | Preço (`unit_price`) | Efeito no custo |
|---|---|---|---|
| `opening` | soma | opcional — sem ele, custo **desconhecido** | soma `qtd × preço + taxas` |
| `buy` | soma | obrigatório | soma `qtd × preço + taxas` |
| `sell` | tira (não passa da posição) | obrigatório | sai o custo médio do que saiu; lucro = `qtd × preço − taxas − custo que saiu` |
| `redemption` | tira | obrigatório | igual à venda (resgate de renda fixa, Tesouro) |
| `split` | soma as cotas novas | — | igual (desdobramento preserva o custo total) |
| `reverse_split` | tira as cotas que deixam de existir; não zera | — | igual |
| `bonus` | soma | opcional: custo atribuído por cota | soma `qtd × preço` (zero sem preço) |
| `amortization` | igual (`quantity` = cotas que receberam) | obrigatório: valor por cota | cai `qtd × preço`; o que passar do custo é lucro realizado |
| `adjustment` | soma, **com sinal** | — | igual; zera se a posição zerar |
| `transfer_out` | tira (não passa da posição) | o custo médio da origem na data (o livro escreve) | sai o custo médio do que saiu; **nada é realizado** |
| `transfer_in` | soma | o mesmo da perna de saída; `null` = custo desconhecido | soma `qtd × preço` |

- **Ordem do livro:** data do negócio (`trade_date`) e, no mesmo dia, a ordem
  em que o lançamento entrou. É ela que decide "a posição naquela data".
- **A venda não passa da posição** em nenhuma data — nem ao gravar, nem ao
  editar ou apagar um lançamento antigo (que muda tudo depois dele). O que
  deixaria a quantidade negativa em alguma data volta `422 exceeds_position`
  e nada é gravado. Grupamento não pode zerar a posição e amortização não pode
  contar mais cotas do que havia.
- **`adjustment`** é a correção manual: muda a quantidade e não mexe no custo.
  É o que a edição da quantidade na folha do ativo grava (`PATCH
  /assets/{id}` com `quantity` ou `amount`). Em renda fixa por valor é a
  atualização do saldo — o rendimento, que não é custo.
- **Custo desconhecido** é diferente de zero. Um `opening` sem preço deixa o
  custo desconhecido até a posição zerar: `average_price`, `cost_basis`,
  `unrealized_gain` e `return_percent` saem `null`, e a tela pede "informe o
  preço médio". Venda feita nesse meio-tempo deixa `realized_gain` `null`.
  Informar o preço do saldo inicial refaz o livro do começo e tudo aparece.
- **Renda fixa por valor** (`fixed_income`/`intl_fixed_income` sem B3): a
  quantidade é o saldo em reais e o preço é sempre 1 (mande só `quantity`; o
  servidor preenche). Os tipos são `opening`, `buy` (aplicação), `redemption`
  (resgate) e `adjustment` (atualização do saldo). Não há preço médio, só
  custo (o aplicado).
- **Unidade:** onde a cota é inteira (B3 e EUA), a quantidade de todo
  lançamento é inteira; no título do Tesouro, em centésimos (0,01 vale, 0,001
  é `422`); cripto fora da B3 aceita fração. As mesmas regras valem em `POST
  /assets`, no `PATCH` da quantidade e no "Já comprei". O título é por
  unidade: tem preço médio, compra e venda como uma ação.
- **Moeda:** `unit_price` e `fees` estão na moeda do lançamento (`currency`,
  padrão `BRL`). Em outra moeda, `fx_rate` (reais por 1 unidade da moeda, no
  dia) é obrigatório quando há preço. O custo, o preço médio e o lucro saem
  **em reais**, cada compra pelo câmbio dela: o preço médio de uma ação
  americana é o que a pessoa pagou em reais, e o ganho de hoje (`valor de hoje
  em reais − custo em reais`) inclui o câmbio. Em `BRL`, `fx_rate` é `null`.
- **Data** no futuro é `422`. O que o Prumo grava sozinho (saldo inicial do
  cadastro, ajuste da edição, "Já comprei") leva a data de hoje em Brasília.
- **`source`:** `manual` (digitado), `plan` (o "Já comprei", com
  `contribution_id`), `b3_import` (importação, com `external_ref` único por
  pessoa — reimportar não duplica) ou `migration` (criado pela migração 0010 a
  partir dos dados de antes do livro).
- **Ativo removido:** o livro dele fica como histórico, com `asset_id: null` e
  a foto de `symbol`, `asset_class` e `display_name`. Lançamento de ativo
  removido só pode ser apagado.
- **Transferência entre carteiras** (`transfer_out`/`transfer_in`): só por
  [`POST /transfers`](#post-apiv1transfers); `POST`/`PATCH /transactions` com
  esses tipos é `422`. As duas pernas têm o mesmo `transfer_id`.

### `GET /api/v1/transactions?asset_id=…&from=AAAA-MM-DD&to=AAAA-MM-DD`

Os lançamentos da carteira (em "Todas", de todas, cada um com o
`portfolio_id`), do mais novo para o mais antigo (data, depois ordem de
entrada), até 5.000. Todos os filtros são opcionais; as datas incluem as
pontas. `from` depois de `to` é `422`.

```json
[
  {
    "id": "…",
    "portfolio_id": "…",
    "asset_id": "…",
    "symbol": "KNRI11",
    "display_name": "Kinea Renda Imobiliária",
    "asset_class": "br_reits",
    "kind": "buy",
    "trade_date": "2026-03-02",
    "quantity": 10,
    "unit_price": 120.0,
    "fees": 10.0,
    "currency": "BRL",
    "fx_rate": null,
    "source": "manual",
    "external_ref": null,
    "contribution_id": null,
    "transfer_id": null,
    "created_at": "2026-03-02T14:10:00Z"
  }
]
```

### `POST /api/v1/transactions`

```json
{ "asset_id": "…", "kind": "buy", "trade_date": "2026-03-02", "quantity": 10, "unit_price": 120, "fees": 10 }
```

Ativo em dólar:

```json
{ "asset_id": "…", "kind": "buy", "trade_date": "2026-03-03", "quantity": 2, "unit_price": 180, "fees": 1, "currency": "USD", "fx_rate": 5.0 }
```

`unit_price`, `fees` (padrão 0), `currency` (padrão `BRL`) e `fx_rate` seguem
a tabela acima. Responde `201` com o lançamento; a posição do ativo já vem
refeita no próximo `GET /portfolio`. Ativo que não é da carteira da rota (de
outra carteira ou de outra pessoa): `404`.

### `PATCH /api/v1/transactions/{id}`

Qualquer subconjunto de `kind`, `trade_date`, `quantity`, `unit_price`,
`fees`, `currency` e `fx_rate`; `null` em `unit_price`/`fx_rate` limpa. O
ativo não muda. O livro inteiro é refeito; `422 exceeds_position` se a
edição deixar alguma data negativa. Responde `200` com o lançamento.

Numa perna de transferência só `trade_date` e `quantity` mudam, e mudam **nas
duas pernas** (os dois ativos são refeitos); qualquer outro campo é `422`.
Responde com a perna pedida.

### `DELETE /api/v1/transactions/{id}`

`204`. Apagar a compra que sustenta uma venda posterior é `422
exceeds_position`. Apagar uma perna de transferência apaga as duas; se o
destino já vendeu o que recebeu, `422 exceeds_position` e nada muda.

### `POST /api/v1/transfers`

Transfere cotas de um ativo da carteira da rota (a origem; sem prefixo, a
carteira 1; `all` é `422 portfolio_required`) para outra carteira da mesma
pessoa, **mantendo o custo médio** (resposta 1 do dono). Não é venda (nada é
realizado; o IR não vê evento) nem aporte/retirada em "Todas".

```json
{ "asset_id": "…", "to_portfolio_id": "…", "trade_date": "2026-03-10", "quantity": 5 }
```

- `quantity`: cotas (inteiras na B3 e nos EUA, centésimos no Tesouro) ou, na
  renda fixa por valor, o saldo em reais que muda de carteira.
- O papel no destino é o ativo da mesma classe e símbolo (sem símbolo, o mesmo
  nome); sem ele, o ativo é criado com o cadastro da origem (nome, marca da B3,
  preço manual, nota, teto, instrumento do IR e as respostas dos checklists).
- O preço das duas pernas é o custo médio por unidade da origem na data (8
  casas), e o livro o mantém em dia: editar um lançamento antigo da origem
  refaz o preço e o destino.

`201`:

```json
{
  "transfer_id": "…",
  "out": { "id": "…", "portfolio_id": "<origem>", "kind": "transfer_out", "quantity": 5, "unit_price": 110.0, "transfer_id": "…", "…": "…" },
  "in":  { "id": "…", "portfolio_id": "<destino>", "kind": "transfer_in",  "quantity": 5, "unit_price": 110.0, "transfer_id": "…", "…": "…" },
  "to_asset_id": "…",
  "created_asset": true
}
```

| Recusa | Resposta |
|---|---|
| ativo que não é da carteira da rota | `404 not_found` |
| quantidade além da posição na data (ou antes da compra) | `422 exceeds_position` |
| destino = origem, carteira que não é da pessoa, arquivada; data no futuro; quantidade fora da unidade; o mesmo papel no destino em outro mercado | `422 validation_failed` |

### Custo da leitura

`assets.quantity`, `assets.cost_basis` e `assets.realized_gain` são **cache**
da posição: toda escrita no livro trava o ativo, grava, refaz a posição a
partir do livro inteiro dele e atualiza o cache **na mesma transação**. A
leitura da carteira — e o stream ao vivo, que a recalcula a cada preço que
muda — só lê o cache, numa consulta indexada por pessoa, e não refaz o livro.

Medido em 25/11/2026 (build de depuração, Postgres 17 em contêiner na mesma
máquina; carteira fictícia de 40 ativos e 20.080 lançamentos):

| | mediana |
|---|---|
| `GET /portfolio` (o que o stream faz por evento) | 6,9–7,8 ms |
| … dos quais a leitura do cache da posição | 1,4 ms |
| a mesma carteira refazendo o livro a cada leitura | 159–188 ms |
| uma escrita no livro (ativo com 500 lançamentos) | 9,4–10,3 ms |

O custo da leitura não cresce com o tamanho do livro; o da escrita cresce com
o livro **daquele ativo**, que a escrita refaz inteiro.

### De antes do livro (migração 0010)

A migração é a `0010`, depois da `0008` (título do Tesouro), de propósito: a
conta separa renda fixa por valor de título do Tesouro pela coluna
`assets.treasury`, que só existe a partir da 0008. O sqlx aplica uma versão
pendente menor que a última aplicada (há teste disso: é o caso da 0006, 0007 e
0009, que entram em produção depois da 0008), mas com número 0004 a migração
do livro rodaria antes da 0008 num banco novo e depois dela em produção, com
esquemas diferentes; com 0010 ela vê o mesmo esquema nos dois. O teste da
migração monta o banco como está no ar (0001–0003 e 0008), põe dados
fictícios e roda o resto como o próximo deploy roda.

Antes do livro, a quantidade vinha do que a pessoa digitou e do "Já comprei"
(`contribution_items`). A migração separa os dois, na mesma transação:

1. Cada item de aporte vira um `buy` (`source: "plan"`, com o
   `contribution_id`), na data do aporte em Brasília e com o preço do item.
   Em renda fixa por valor, o valor do item a preço 1; título do Tesouro é
   por unidade (centésimos), como ação. Item de ativo já
   removido não vira lançamento (não há posição) e continua no histórico de
   aportes.
2. A diferença `d = quantidade atual − Σ compras dos aportes` é o que a pessoa
   digitou:
   - `d > 0` → `opening` de `d` com **custo desconhecido** (`source:
     "migration"`), datado no cadastro do ativo (ou no primeiro aporte, se
     vier antes) e antes das compras no livro;
   - `d = 0` → nenhum saldo inicial; o custo é o das compras;
   - `d < 0` → a pessoa baixou a quantidade à mão depois de comprar: um
     `adjustment` de `d`, datado no dia da migração, depois das compras. O
     custo fica o das compras (zero se zerou); trocar o ajuste por uma venda
     com preço, na folha do ativo, acerta o lucro realizado.
3. O cache de custo sai das mesmas regras, e a migração termina conferindo
   que a soma do livro é a quantidade de **todo** ativo — se não for, ela
   falha e nada muda.

Na prática: depois da migração, todo ativo que tinha quantidade digitada
aparece com "informe o preço médio"; os que só receberam pelo "Já comprei"
já mostram preço médio e rentabilidade.

## Renda

Proventos são o dinheiro que a carteira paga: dividendo, JCP, rendimento de FII
e amortização. Cada um é um **evento** com data de pagamento; recebido ou a
receber **não é gravado**, sai da `pay_date` contra o dia de hoje (pagamento
hoje já é recebido). Tudo é filtrado pela pessoa dona; id de outra pessoa é
`404`.

### O evento (`IncomeEvent`)

```json
{
  "id": "…",
  "portfolio_id": "…",
  "asset_id": "8f0c…",
  "symbol": "ITSA4",
  "display_name": "Itaúsa",
  "kind": "jcp",
  "ex_date": "2026-11-10",
  "pay_date": "2026-11-30",
  "amount_per_unit": 0.5,
  "quantity": 200,
  "gross": 100.0,
  "withholding": 15.0,
  "net": 85.0,
  "status": "upcoming",
  "source": "manual",
  "external_ref": null
}
```

- `portfolio_id`: a carteira do provento (em "Todas", de qual delas veio).
- `kind`: `dividend`, `jcp`, `reit_income`, `amortization`, `other` ou
  `interest` (juro de título: o cupom do Treasury americano).
- **Amortização não é renda.** Ela devolve capital: continua no livro (`GET
  /income`, a lista da tela, onde aparece como "devolução de capital"), mas
  fica fora de toda soma de renda recebida: o recebido do objetivo de renda, o
  resumo (`total_12m`, `months`, `by_payer`, `years`, `upcoming_total`, a
  meta), o histórico e o mapa de calor, o yield on cost e as regras de renda da
  Saúde e da Análise (`domain::income::IncomeKind::is_income`).
- `gross = amount_per_unit × quantity` (centavos). `withholding` é o IR retido
  na fonte: **no JCP, 15% do bruto até 2025 e 17,5% desde 2026** (pela
  `pay_date`; LC 224/2025); **no dividendo de ação e no rendimento de REIT dos
  EUA (`Market::Us`), 30% do bruto** retidos lá, e **nada no juro de Treasury**
  (Renda Fixa Internacional: "portfolio interest exemption"; regra por tipo de
  rendimento em `domain/income/withholding.rs`, [ir.md](ir.md) § 10.6); zero nos
  demais (dividendo e rendimento de FII brasileiros são isentos para pessoa
  física, e o BDR já paga o valor líquido da depositária); **no juro do
  Treasury americano (`interest`), zero** — "portfolio interest", isento para
  não residente ([`treasuries.md`](treasuries.md#renda-e-agenda));
  `net = gross − withholding`.
- `status`: `received` ou `upcoming`, pela `pay_date`.
- `source`: `manual` (lançado pela pessoa), `b3_import` (extrato da B3),
  `b3_announcement` (o **automático**: anúncio da B3 × livro na data com, ver
  [Proventos automáticos](#proventos-automáticos)), `us_treasury` (o cupom do
  Treasury: o calendário do título × livro na véspera do pagamento, refeito a
  cada rodada como o automático; `external_ref` `ust:<CUSIP>:<pagamento>`) ou
  `estimate`. Só `manual`
  se edita; `external_ref` é único por pessoa (a importação repetida não
  duplica; no automático é `b3a:<isin>:<rótulo>:<data com>:<valor>`, com
  `:2`, `:3`... no fim da segunda parcela em diante).
- `asset_id` vira `null` se o ativo for apagado da carteira; o evento guarda
  `symbol` e `display_name`, e a renda passada continua de pé.

### `GET /api/v1/income`

Lista do pagamento mais novo para o mais velho (`pay_date desc, created_at
desc, id`). Filtros, todos opcionais: `from` e `to` (`AAAA-MM-DD`, na
`pay_date`, inclusivos), `status` (`received` ou `upcoming`), `asset` (id do
ativo) e `limit` (1 a 1000, padrão 200). Filtro inválido é `422`.

`sort` e `direction` ([Ordenar no servidor](#ordenar-no-servidor)): os filtros
valem antes, a ordem vale sobre tudo o que passou e o `limit` corta depois.

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `pay_date` | a data de pagamento | `desc`; com `status=upcoming`, `asc` (do mais próximo) |
| `name` | `symbol`, ou `display_name` sem símbolo (texto) | `asc` |
| `kind` | posição em `amortization, dividend, jcp, interest, other, reit_income` (a ordem A–Z de Amortização, Dividendo, JCP, Juros, Outro, Rendimento) | `asc` |
| `status` | a receber (`pay_date` depois de hoje) antes de recebido | `asc` |
| `value` | `net` | `desc` |

Empate: a ordem de sem `sort`; com `status=upcoming`, `pay_date, created_at,
id` (do mais próximo, a ordem de `summary.upcoming`). Os "Próximos
pagamentos" da tela leem `?status=upcoming&limit=20&sort=…`; `summary.upcoming`
não muda.

### `POST /api/v1/income`

Lança um provento à mão.

```json
{ "asset_id": "…", "kind": "reit_income", "pay_date": "2026-11-14", "amount_per_unit": 1.1, "quantity": 10 }
```

- Obrigatórios: `asset_id` (da pessoa), `kind`, `pay_date`, `amount_per_unit`.
- Opcionais: `quantity`, `ex_date` (não pode passar da `pay_date`) e
  `withholding` (substitui o padrão do tipo e do mercado, e `0` vale; entre 0 e
  o bruto). Sem ele, o padrão acima é gravado na hora; os lançamentos já
  gravados não mudam.
- **Sem `quantity`, vale a posição do livro na data com** — não a de hoje. A
  data com é o dia anterior à `ex_date` (o último em que comprar dava direito); sem
  `ex_date`, o dia da `pay_date` (no máximo hoje). A posição é o replay do livro
  até essa data (`domain/entitlement.rs`):
  - lançamento datado na `ex_date` ou depois não conta (comprou no dia da data
    ex: sem direito; comprou na data com: com direito);
  - **desdobramento e grupamento anteriores à data com já estão na quantidade**
    (100 cotas que viraram 200 em março valem 200 num provento de junho);
  - o **saldo inicial** (`opening`) vale desde sempre: a data dele é a do
    cadastro, não a da compra, e as cotas já existiam antes do livro. Compras,
    vendas e ajustes valem na data deles;
  - quem não tinha cota na data com recebe `422` ("Voce nao tinha cotas desse
    ativo na data com…") e pode lançar mesmo assim informando `quantity`;
  - renda fixa por valor não tem cota: o valor recebido é "1 × valor", como
    antes.
  A `quantity` do corpo sempre vale mais que o livro.

### `GET /api/v1/income/entitlement?asset=…&ex_date=AAAA-MM-DD&pay_date=AAAA-MM-DD`

As cotas que o servidor usaria, para a tela mostrar antes de lançar. `asset`
é obrigatório (de outra pessoa é `404`); `ex_date` e `pay_date` são opcionais
(sem as duas, vale hoje).

```json
{ "quantity": 15.0, "record_date": "2026-03-09" }
```

`record_date` é a data com usada; `quantity`, a posição do livro nela.
- `pay_date` entre 2000 e 2100; valor por cota e quantidade maiores que zero; o
  bruto precisa chegar a um centavo. Responde `201` com o evento.

### `PATCH /api/v1/income/{id}`

Qualquer subconjunto de `kind`, `ex_date` (`null` limpa), `pay_date`,
`amount_per_unit`, `quantity` e `withholding`. Os valores são recalculados; sem
`withholding` no corpo, o IR volta ao padrão do tipo e do mercado do ativo. Sem `quantity` no corpo, a
quantidade **continua a do evento** — o `PATCH` não a recalcula pelo livro, nem
quando muda a data. Só evento `manual`:
os de extrato respondem `422`. `200` com o evento.

### `DELETE /api/v1/income/{id}`

`204`. Apaga qualquer evento da pessoa (um evento importado volta se o extrato
for importado de novo). O automático apagado **não volta**: o `external_ref`
dele fica lembrado e a rodada não o recria.

### `GET /api/v1/income/summary`

O que a tela Renda precisa, numa chamada.

```json
{
  "today": "2026-11-25",
  "total_12m": 1620.0,
  "total_prev_12m": 1350.0,
  "monthly_average": 135.0,
  "upcoming_total": 90.0,
  "months": [{ "month": "2025-12", "received": 120.0, "upcoming": 0.0 }],
  "by_payer": [{
    "asset_id": "…", "label": "KNRI11", "total": 972.0, "percent": 60.0,
    "yield_on_cost": { "income_12m": 972.0, "basis": "received", "cost": 9000.0, "percent": 10.8, "gap": null, "message": null }
  }],
  "years": [{ "year": 2026, "months": [0, 125, 130, 0, 140, 145, 0, 155, 160, 0, 170, 240], "total": 1265.0 }],
  "upcoming": [],
  "estimate": {
    "monthly": 410.5,
    "monthly_gross": 431.2,
    "above_usual_monthly": 18.25,
    "updated_at": "2026-11-25T11:00:00Z",
    "assets": [
      {
        "asset_id": "…", "symbol": "ABCD4", "display_name": "Empresa Ficticia", "quantity": 120,
        "source": "b3",
        "per_unit_12m": 1.825, "per_unit_12m_gross": 2.0,
        "monthly": 18.25, "monthly_gross": 20.0,
        "usual": { "years": 5, "per_unit_year": 1.095, "per_unit_year_gross": 1.2, "monthly": 10.95, "monthly_gross": 12.0 },
        "above_usual": true,
        "trailing_12m": 220.98,
        "last_payment": { "per_unit": 0.765, "per_unit_gross": 0.8, "record_date": "2026-10-15",
                          "ex_date": "2026-10-16", "pay_date": "2026-11-10" }
      },
      {
        "asset_id": "…", "symbol": "KNRI11", "display_name": "Kinea", "quantity": 10,
        "source": "b3",
        "per_unit_12m": 12.6, "per_unit_12m_gross": 12.6, "monthly": 10.5, "monthly_gross": 10.5,
        "usual": null, "above_usual": false, "trailing_12m": 126.0,
        "last_payment": { "per_unit": 1.05, "per_unit_gross": 1.05, "record_date": "2026-10-31",
                          "ex_date": "2026-11-03", "pay_date": "2026-11-14" }
      }
    ],
    "missing": ["XPTO3"]
  },
  "yield_on_cost": {
    "income_12m": 972.0, "basis": "received", "cost": 9000.0, "percent": 10.8, "gap": null, "message": null,
    "partial": true, "unknown_cost": ["WEGE3"]
  },
  "goal": null,
  "goal_steps": []
}
```

- `goal`: a meta que a tela mostra, como em `/income/goal` (o próximo degrau).
  `goal_steps`: todas as metas de renda do alcance, da menor para a maior,
  `{ id, target, mode, achieved_at }`.

- `months`: os 12 meses civis que terminam no mês de hoje, do mais velho ao
  atual. `received` é o líquido com `pay_date` até hoje; `upcoming`, o líquido
  do mesmo mês que ainda vai cair (só o mês corrente pode ter).
- `total_12m`: soma do **recebido** nos 12 meses. `monthly_average = total_12m
  ÷ 12`. `upcoming_total`: tudo que ainda vai cair, de qualquer mês.
- `total_prev_12m`: soma do recebido nos **12 meses civis imediatamente antes**
  dos de `total_12m` (com hoje em novembro de 2026, de dezembro de 2024 a
  novembro de 2025), pela mesma data de pagamento e o mesmo líquido. São os "12
  anteriores" do histórico da tela ([renda.md](renda.md#2-barras)). `null`
  quando o livro não cobre essa janela inteira — o primeiro provento do livro
  cai depois do primeiro mês dela: meia janela não se compara. Coberta e sem
  nada recebido nela, é `0`. Regra em `domain::income::previous_12m`.
- `by_payer`: o recebido nos 12 meses por ativo, do maior para o menor, com a
  parte (`percent`, soma 100) de cada um e o seu `yield_on_cost` (abaixo).
- `years`: todos os anos com evento, do mais novo ao mais velho; `months` vai de
  janeiro a dezembro e soma recebido e a receber.
- `upcoming`: até 20 eventos com pagamento depois de hoje, do mais perto ao
  mais longe.
- `goal`: a meta de renda com o progresso (ver abaixo), ou `null`.

#### `estimate`: a renda estimada da carteira

**É estimativa, não extrato.** Para cada ativo cotado na B3 ou nos EUA,
`per_unit_12m` é o que a cota pagou nos últimos 365 dias **pela data ex**,
**líquido do IR retido na fonte**: o do JCP (15% pago até 2025, 17,5% desde
2026, pela data de pagamento; "a definir" usa a de hoje) e, em ação e REIT dos
EUA, os 30% retidos lá; em reais e na base de cotas de
hoje, e `monthly = per_unit_12m × quantity ÷ 12`, com a quantidade **de hoje**:
é o ritmo da carteira atual, e o plano soma o que o aporte compra por cima dele.
Os `_gross` são os mesmos números brutos. `monthly` (o total) e
`monthly_gross` somam os centavos de cada ativo. A regra inteira (janela, borda
de FII mensal, bonificação, limiar) está em
[proventos-automaticos.md](proventos-automaticos.md#9-estimativa-da-carteira-de-hoje).

- `source`: de onde veio o valor por cota.
  - `"b3"`: os anúncios da B3 que os proventos automáticos guardam
    (`b3_cash_announcements`), para **ações e FIIs da B3** (`br_stocks`,
    `br_reits`). O rótulo da B3 separa o JCP; cada parcela conta pelo próprio
    valor; o valor da época é levado à cota de hoje dividindo pelas
    bonificações, desdobramentos e grupamentos com data com no mesmo dia ou
    depois (`b3_stock_announcements`).
  - `"yahoo"`: o histórico de dividendo por cota do Yahoo (`chart` com
    `events=div`, data ex e valor bruto, já ajustado por desdobramento e
    bonificação). É a fonte de EUA, BDR e ETF e a **reserva** das ações e FIIs
    quando a B3 não tem o ativo (ISIN não resolvido, emissor nunca buscado) ou
    está fora do ar (última busca do emissor há mais de 3 dias e há Yahoo em
    cache). O Yahoo não separa o JCP: numa ação da B3, ali líquido = bruto.
    Valores em dólar usam o câmbio da carteira, e ação e REIT dos EUA perdem
    no líquido os **30%** retidos lá na fonte (não há tratado Brasil × EUA); o
    BDR não, porque o valor dele já é o repassado pela depositária.
  - `"us_treasury"`: o **calendário do Treasury americano**. O cupom é
    contrato: `per_unit_12m` são os cupons dos **próximos** 12 meses por lote
    (no TIPS, com o index ratio mais recente), em reais pelo câmbio de hoje,
    sem retenção lá fora; `usual: null`. O Bill não paga cupom e fica de fora.
- `usual`: a média anual do que o ativo costuma pagar, por cota de hoje, em até
  5 janelas de 365 dias; a de agora são os 12 meses da própria fonte, as
  anteriores vêm do Yahoo, e uma janela velha só entra inteira (com pagamento
  conhecido de antes do começo dela). `years` diz quantas entraram (2 a 5);
  com menos de 2, `usual` é `null`. `per_unit_year` e `monthly` são líquidos
  aproximados (a parte de JCP dos 12 meses do ativo, porque o Yahoo não
  separa); os `_gross`, brutos.
- `above_usual`: `true` quando os 12 meses passam de **1,5 ×** `usual`
  (bruto) e há cotas hoje (ativo com quantidade zero nunca é marcado). É só uma marca: nada é cortado. `above_usual_monthly` é a parte do
  `monthly` total que vem de ativos marcados.
- `last_payment`: o **último pagamento** dos mesmos 12 meses, por cota de hoje:
  `{ per_unit, per_unit_gross, record_date, ex_date, pay_date }`, da mesma
  fonte e com a mesma regra de IR de `per_unit_12m` (`per_unit` líquido,
  `per_unit_gross` bruto). `per_unit_12m` é a **soma** do ano — um fundo que
  paga R$ 0,10 por mês tem `per_unit_12m` perto de R$ 1,20 —; `last_payment` é
  o valor de **um** pagamento. É o da data ex mais nova da janela, com as linhas
  dela somadas: o JCP e o dividendo da mesma data com são um pagamento só (como
  na agenda), e as parcelas de um anúncio também, com `pay_date` da última
  parcela. Linha de valor zero não conta. `record_date` é `null` quando a fonte
  não diz (Yahoo, cupom de Treasury); `pay_date` é `null` no Yahoo (ele só tem
  a data ex) e quando alguma parcela está "a definir". No Treasury é o último
  cupom pago nos 365 dias até hoje (o dia do cupom é a data ex e a de
  pagamento), mesmo que `per_unit_12m` lá seja o contrato dos próximos 12
  meses. `null` sem pagamento na janela. Regra em
  `domain::income::estimate::last_payment`.

`trailing_12m` é a outra conta, a que olha para trás: o que a posição teria
rendido nos últimos 365 dias (em reais) com as cotas que o **livro tinha na
data com de cada provento** — não 12 meses de provento vezes a quantidade de
hoje. Pela B3 é o valor da época vezes as cotas da data com, **líquido**, cada
pagamento arredondado como o provento automático. Pelo Yahoo é **bruto**: o
histórico é ajustado por desdobramento (o dividendo antigo de uma ação que
dobrou aparece pela metade), então a quantidade da data com é levada à **base
de hoje** multiplicando pelos desdobramentos, grupamentos e bonificações
posteriores à data ex (o Yahoo trata a bonificação da B3 como desdobramento,
`102:100`, e divide os dividendos de antes por ela). Provento de um dia em que
a pessoa não tinha cota não conta.
`trailing_12m` é `null` quando o livro não fecha. É o que alimenta o yield on
cost quando ainda não há nada recebido.
Renda fixa por valor e cripto não entram. `missing` lista os papéis sem
nenhuma das duas fontes (ou sem câmbio), que ficam fora da conta.

**Nenhuma rota espera pelo provedor.** O resumo e o plano leem só o que está
guardado no banco (os anúncios da B3 e o histórico do Yahoo em
`dividend_history`, os dois compartilhados entre as carteiras); sem nenhum dos
dois, o ativo entra em `missing` e fica fora da conta (`monthly` zerado se
nenhum tiver). Os anúncios da B3 vêm da rodada dos
[proventos automáticos](#proventos-automáticos). Quem enche o cache do Yahoo é o
servidor, em segundo plano (o histórico pedido é de 10 anos, para a média do
habitual e o Bazin terem 5 anos inteiros):

- ao criar um ativo (ou trocar o mercado dele), a busca desse símbolo é
  disparada na hora, sem a resposta esperar;
- uma tarefa periódica (a primeira ao subir o processo, depois a cada hora)
  busca todo símbolo de todas as carteiras que nunca foi buscado ou tem mais de
  24 horas, no mesmo esquema do refresher de cotações. Símbolo que falhou
  descansa 10 minutos.

Gravar é idempotente (lock por símbolo e upsert), então duas réplicas buscando o
mesmo símbolo ao mesmo tempo terminam no mesmo estado. Com o provedor fora do ar
vale o que já está guardado. O que a pessoa lançou ou importou nunca é
substituído por esta estimativa.

### Yield on cost

`yield on cost = renda de 12 meses ÷ custo × 100`, onde o custo é o
`cost_basis` do livro (o que a pessoa pagou, com taxas — não o preço de hoje). A
conta é `backend/src/domain/yoc.rs`. Aparece em três lugares: em cada pagador de
`by_payer`, no `yield_on_cost` do resumo (a carteira) e em
`GET /api/v1/income/yield-on-cost` (cada ativo, para a folha dele).

```json
{ "income_12m": 972.0, "basis": "received", "cost": 9000.0, "percent": 10.8, "gap": null, "message": null }
```

- `basis: "received"`: a renda é o **líquido recebido** nos 12 meses
  (`by_payer`). Só quando nada foi recebido nesse período a renda vem de
  `trailing_12m` (estimada: líquida pela B3 e nos EUA, bruta numa ação da B3
  pelo Yahoo) e `basis` é
  `"estimate"` — o dado do livro sempre vence a estimativa, a mesma regra da
  meta de renda.
- **Custo desconhecido** (saldo inicial sem preço médio) não vira zero nem
  chute: `percent` é `null`, `gap` é `unknown_cost` e `message` é
  `"informe o preco medio"`; `cost` também é `null`. A renda continua
  aparecendo. Os outros motivos: `zero_cost` (há posição, mas o custo é zero —
  só bonificação) e `no_position` (ativo zerado ou removido, que ainda tem renda
  nos 12 meses).
- **Carteira** (`yield_on_cost` no resumo e `portfolio` no relatório): a renda dos
  ativos de custo conhecido sobre o custo deles, contando também o custo dos que
  não renderam (puxam o yield para baixo, como deve). Ativo sem posição não
  entra; ativo de custo desconhecido sai da renda **e** do custo, `partial` vira
  `true` e `unknown_cost` lista quem ficou de fora. `cost` é a soma dos custos
  que entraram. Sem nenhum ativo de custo conhecido, `percent` é `null`.
- Limite conhecido: a renda dos 12 meses é dividida pelo custo **de hoje**. Quem
  comprou mais cotas há poucos meses tem o custo cheio e a renda de uma posição
  menor; o número sai baixo até completar um ano.

### `GET /api/v1/income/yield-on-cost`

```json
{
  "portfolio": { "income_12m": 972.0, "basis": "received", "cost": 9000.0, "percent": 10.8,
                 "gap": null, "message": null, "partial": false, "unknown_cost": [] },
  "assets": [{ "asset_id": "…", "income_12m": 972.0, "basis": "received", "cost": 9000.0,
               "percent": 10.8, "gap": null, "message": null }]
}
```

Um item por ativo da carteira, na ordem dela (inclusive os que não renderam:
`income_12m` é `0`, e a tela só mostra a linha de quem rendeu).

### Histórico e mapa de calor

O livro de proventos somado do jeito que a pessoa escolhe. Método, fórmulas e
limites em [renda.md](renda.md); a regra em `backend/src/domain/income_history.rs`.

#### `GET /api/v1/income/history?interval=…&basis=…&group=…&value=…`

Todos opcionais; o padrão é `interval=month&basis=payment&group=total&value=net`.
Valor fora da lista (ou parâmetro desconhecido) é `422`.

- `interval`: `month`, `quarter`, `half_year` ou `year` (civis).
- `basis`: `payment` (data de pagamento) ou `record` (**data com**: o último
  pregão antes da data ex; sem data ex, o pagamento).
- `group`: `total`, `class`, `segment` ou `asset`.
- `value`: `net` (o líquido gravado em cada provento) ou `gross`.

```json
{
  "today": "2026-11-25",
  "interval": "month", "basis": "payment", "group": "class", "value": "net",
  "groups": [
    { "key": "class:br_reits", "kind": "class", "asset_class": "br_reits", "segment": null,
      "asset_id": null, "label": null, "total": 605.0 },
    { "key": "removed", "kind": "removed", "asset_class": null, "segment": null,
      "asset_id": null, "label": null, "total": 45.0 }
  ],
  "buckets": [
    { "start": "2026-10", "received": 0.0, "upcoming": 0.0, "groups": [] },
    { "start": "2026-11", "received": 150.0, "upcoming": 90.0,
      "groups": [{ "key": "class:br_reits", "received": 150.0, "upcoming": 90.0 }] }
  ]
}
```

- `groups`: do maior para o menor no **histórico inteiro** (recebido e a
  receber), para a ordem e a cor da legenda não mudarem com o período à vista.
  `key`: `total`, `class:<classe>`, `segment:<classe>:<segmento>` (vazio depois
  dos dois-pontos = sem segmento), `asset:<pagador>` (o id do ativo, ou o
  símbolo do ativo apagado) ou `removed` (ativo apagado da carteira, sem classe,
  no agrupamento por classe ou segmento). O segmento é o da B3 nas ações (o
  subsetor ou o setor quando falta) e o **tipo** (tijolo, papel, fundo de
  fundos, híbrido) nos FIIs; as outras classes não têm. `label` e `asset_id` só
  no agrupamento por ativo.
- `buckets`: do mais velho ao mais novo, **sem buraco**, do intervalo do
  primeiro provento ao de hoje (ou ao do último a receber, se for depois).
  `start` é o primeiro mês do intervalo (`2026-10` é o 4º trimestre). `received`
  e `upcoming` separam pela data de **pagamento** contra hoje, qualquer que seja
  a `basis`; `groups` traz só quem tem valor, na ordem de `groups` de cima.
- Livro vazio: `groups` e `buckets` vazios.

#### `GET /api/v1/income/heatmap?basis=…&value=…`

Mês × ano, com as mesmas `basis` e `value` (padrão `payment` e `net`).

```json
{
  "today": "2026-11-25", "basis": "payment", "value": "net",
  "years": [{
    "year": 2026,
    "months": [
      { "amount": 61.25, "upcoming": 0.0, "market_value": 5000.0, "dy": 0.825, "dy_partial": true,
        "cost": 5000.0, "yield_on_cost": 0.825, "yield_on_cost_partial": true }
    ],
    "total": { "amount": 71.25, "upcoming": 0.0, "market_value": 5000.0, "dy": 1.025, "dy_partial": true,
               "cost": 5000.0, "yield_on_cost": 1.025, "yield_on_cost_partial": true }
  }]
}
```

- `years`: do mais novo ao mais velho, de janeiro do ano do primeiro provento a
  dezembro do ano de hoje (ou do último a receber); `months` sempre com 12.
- `amount`: o provento do mês (recebido e a receber); `upcoming`, a parte que
  ainda vai cair.
- `dy` (em %, 4 casas) = provento do mês ÷ `market_value` × 100, onde
  `market_value` é o **patrimônio médio do mês** (média das fotos diárias de
  `portfolio_snapshots`, a carteira inteira). `null` no mês sem foto.
- `yield_on_cost` = provento do mês ÷ `cost` × 100, onde `cost` é o **custo
  médio do mês** (o `cost_basis` do livro nos dias com posição, até hoje; o
  saldo inicial vale para trás). `null` no mês sem posição.
- Fora da conta, com `*_partial: true`: provento de ativo apagado da carteira
  (nos dois) e de ativo com custo desconhecido naquele mês (no yield on cost).
- `total`: a soma do ano em `amount`; em `dy` e `yield_on_cost`, o provento dos
  meses com base (até o mês de hoje) ÷ a média da base desses meses — o DY do
  ano, não anualizado. Mês com provento e sem base deixa o total parcial.
- Livro vazio: `years` vazio.

### Meses em que o ativo costuma pagar: `GET /api/v1/income/typical-months`

Do **histórico de dividendos do mercado** por símbolo (o do Yahoo, que a
estimativa e a média de 5 anos já usam, guardado em `dividend_history`; não só o
que a pessoa recebeu), em quantos dos últimos 5 anos fechados cada mês do
calendário teve data com. Método e limites em [renda.md](renda.md#6-12-meses-móveis-e-meses-em-que-costuma-pagar).
Nenhuma requisição espera pela rede: lê o banco.

Parâmetros (tudo opcional, `deny_unknown_fields`):

- sem parâmetro: os ativos da carteira com símbolo que pagam provento (B3 e
  EUA); cripto e renda fixa ficam de fora;
- `symbol` + `asset_class` (+ `listed_on_b3=true` para ETF e BDR da B3): **um
  ativo qualquer**, na carteira ou não (a página de um ativo do mercado usa
  este). `asset_class` é obrigatório com `symbol`; `422` se faltar ou se o
  símbolo for inválido. Classe sem provento volta `unsupported`.

```json
{
  "today": "2026-11-25",
  "window_months": 60,
  "assets": [
    {
      "symbol": "FICT11", "asset_id": "…", "status": "ok",
      "history_months": 60, "payments": 60,
      "months": [
        { "month": 1, "years_paid": 5, "years_observed": 5, "typical": 0.85,
          "typical_day": 27, "last_record_date": "2026-01-29", "paid_last_12m": true }
      ],
      "cadence": { "recent_months": 12, "earlier_months": 12, "changed": false }
    }
  ]
}
```

- `status`: `ok` (pagou nos últimos 5 anos), `no_payments` (histórico buscado, sem
  pagamento), `pending` (o histórico ainda não está no banco, ou falta o câmbio:
  a resposta dispara a busca em segundo plano e a tela pergunta de novo),
  `unsupported`. Só `ok` traz `months` (janeiro a dezembro), `history_months`,
  `payments` e `cadence`.
- `years_paid` de `years_observed`: o mês é o da **data com** (na B3, o último
  pregão antes da data ex; nos EUA, a data ex). `years_observed` é 5 num ativo
  com 5 anos de histórico e menos num mais novo (conta desde o mês do primeiro
  pagamento); `history_months` diz quantos meses fechados (até 60) ele cobre.
- `typical`: mediana, por cota e em reais, da soma que o mês pagou nos anos em
  que pagou (**bruto**: a fonte não separa JCP de dividendo); `typical_day`, a
  mediana do dia da data com; `last_record_date`, a mais recente.
- `paid_last_12m`: o mês de calendário teve pagamento nos últimos 12 meses
  fechados (o ritmo de agora).
- `cadence`: meses com pagamento por ano, nos últimos 12 meses fechados contra a
  média dos anos completos anteriores; `changed` quando diferem em 3 ou mais
  (mensal para semestral). `null` com menos de 12 meses de histórico.

### Meta de renda: `/api/v1/income/goal`

A meta de renda mensal (`kind = monthly_income` na tabela `objectives`) do
alcance: a da carteira do prefixo, ou a de "Todas" (medida sobre a soma). Pode
haver várias (degraus, criados em `POST /objectives`); esta rota fala do
**próximo**: a menor meta ainda não conquistada ou, com todas conquistadas, a
maior. Nunca uma qualquer.

- `GET`: o próximo degrau com o progresso, ou `null` sem meta.
- `PUT { "target": 800 }`: cria a meta (sem nenhuma) ou troca o valor do
  próximo degrau (maior que zero) e zera a data de conquista dele; os outros
  degraus ficam. `200` com a meta.
- `DELETE`: apaga o próximo degrau. `204`; `404` sem meta.

```json
{
  "id": "…",
  "target": 800.0,
  "mode": "average",
  "achieved_at": null,
  "current_monthly": 135.0,
  "basis": "received",
  "percent": 16.88,
  "reached": false
}
```

`mode` é o que a meta mede: `average` (a média por mês, o padrão) ou `floor`
(o menor mês de 12). Ele se troca em `PATCH /objectives/{id}` (a meta de renda
é um objetivo, [abaixo](#objetivos)); o `PUT` daqui só troca o valor e mantém
o modo.

Em `average`, `current_monthly` é a média mensal do **recebido** nos 12 meses
**fechados** antes do mês de hoje (`basis: "received"`; a soma ÷ 12, sem o mês
corrente, que ainda tem pagamento por vir; o `monthly_average` do resumo
continua com ele) ou, enquanto não há nada recebido nesses meses, a
estimativa da carteira (`basis: "estimate"`, o `estimate.monthly` líquido do
resumo: os dois lados falam do líquido). Em `floor`, é o menor mês recebido
dos 12 meses **fechados** antes do mês de hoje ou, sem nada recebido neles, a
estimativa × o peso do pior mês do calendário da carteira
([`projecao.md`](projecao.md#a-meta-de-renda-é-um-objetivo)). `percent` pode
passar de 100. `reached` só vale com o recebido: a estimativa não conquista
meta. Na primeira vez que o recebido alcança a meta, `achieved_at` guarda o
instante e fica.

### Renda projetada: `GET /api/v1/income/projection`

A renda dos próximos 12 ou 24 meses em três cenários, por mês, por tipo e por
ativo. Parte da estimativa (a mesma de `estimate.monthly` no resumo) e a leva
para a frente: FII de papel com o CDI esperado, FII de tijolo com o IPCA
esperado, o resto na média do que pagou. Lê só o banco (o Focus vem da busca
diária). Método, fórmulas e limites em [`projecao.md`](projecao.md).

Consulta (tudo opcional; campo desconhecido é `422`):

| Parâmetro | Padrão | Aceita |
|---|---|---|
| `months` | `12` | `12` ou `24` |
| `spread` | `2` | amplitude dos cenários, de 0 a 20 pontos ao ano |
| `cdi` | o caminho do Focus | o CDI do período inteiro, de 0 a 50 (% ao ano) |
| `ipca` | o caminho do Focus | o IPCA do período inteiro, de −10 a 50 (% ao ano) |

```json
{
  "today": "2026-11-27",
  "estimate_monthly": 260.0,
  "reconciliation": { "start_monthly": 250.0, "usual_difference": -10.0, "unprojected_monthly": 0.0, "usual_years": 5 },
  "months": [
    { "month": "2026-12", "low": 247.7, "base": 248.1, "high": 248.5,
      "by_group": { "paper_reits": 118.4, "brick_reits": 80.3, "br_stocks": 49.4 } }
  ],
  "totals": { "low": 2925.1, "base": 2958.0, "high": 2991.2 },
  "groups": [
    { "group": "paper_reits", "driver": "cdi", "assets": 1, "monthly_start": 120.0,
      "totals": { "low": 1375.6, "base": 1389.5, "high": 1403.3 } }
  ],
  "assets": [
    { "asset_id": "…", "symbol": "PAPL11", "display_name": "PAPL11",
      "group": "paper_reits", "driver": "cdi", "basis": "trailing_12m", "usual_years": null,
      "monthly_start": 120.0, "estimate_monthly": 120.0, "totals": { "low": 1375.6, "base": 1389.5, "high": 1403.3 } }
  ],
  "premises": {
    "horizon_months": 12,
    "scenario_spread_percent": 2.0,
    "spread_source": "default",
    "cdi": { "source": "focus", "now_percent": 14.9, "trailing_percent": 14.6, "end_percent": 13.4 },
    "ipca": { "source": "focus", "annual_percent": 4.25 },
    "focus": { "survey_date": "2026-11-19", "fetched_at": "2026-11-27T09:00:00Z" }
  },
  "missing": []
}
```

(Números fictícios.)

- `months`: do mês que vem em diante; `low`, `base` e `high` são o
  pessimista, o base e o otimista do mês (líquidos, em reais); `by_group`, o
  base de cada tipo. Cada mês tem o peso que o mesmo mês teve nos últimos 12.
- `group`: `paper_reits` e `brick_reits` (o tipo do FII pelo balanço da CVM),
  `other_reits` (híbrido, de fundos ou sem tipo), `br_stocks`, `foreign`,
  `us_treasuries` (Treasury com cupom: o contrato, parado, até o mês do
  vencimento; depois, nada).
  `driver`: `cdi`, `ipca` ou `flat`.
- `basis`: `trailing_12m` (os 12 meses da estimativa) ou `usual` (a média do
  habitual, `usual_years` anos: ações e exterior que têm histórico longo).
  `monthly_start` é a partida da projeção; `estimate_monthly`, os 12 meses da
  estimativa da Renda (os dois só diferem na média do habitual, líquida pela
  mesma regra da estimativa: a parte de JCP dos 12 meses, 30% nos EUA, nada no
  BDR).
- `reconciliation` liga a estimativa à partida:
  `estimate_monthly = start_monthly − usual_difference + unprojected_monthly`.
  `usual_difference` é a média do habitual menos os 12 meses nos ativos que
  partem dela (negativa quando os 12 meses vieram acima do habitual);
  `unprojected_monthly`, a estimativa de ativos sem tipo de renda, que a
  projeção não leva; `usual_years`, a maior janela da média.
- `premises.cdi.source` e `premises.ipca.source`: `focus`, `informed` (veio na
  consulta), `measured` (sem Focus: o CDI de hoje parado; o IPCA de 12 meses),
  `fallback` (a meta de inflação de 3%) ou `missing` (sem CDI nenhum: o papel
  fica parado). `trailing_percent` é o CDI médio dos 12 meses que passaram, a
  base do FII de papel; `end_percent`, o CDI do último mês do período.
  `focus` é `null` antes da primeira busca.
- Sem ativo com estimativa, `months` vem vazio e os totais, zero.

### Proventos automáticos

O Prumo calcula os proventos de cada ativo da B3 da pessoa: o anúncio da
empresa (página pública de eventos da B3, buscada uma vez por dia em segundo
plano) vezes a quantidade do livro na data com. Cada um vira um `IncomeEvent`
com `source: "b3_announcement"`, recebido ou a receber pela `pay_date`, e conta
na Renda, no caixa, no desempenho, no IR e nos alertas como qualquer outro.
Regra inteira (fonte, data com, tipos, deduplicação, recálculo, limites) em
[proventos-automaticos.md](proventos-automaticos.md). Em resumo:

- quantidade = posição do livro no fim da data com (`lastDatePrior`), a mesma
  regra de `GET /income/entitlement`; zero, nada;
- `DIVIDENDO` → `dividend`; `JRS CAP PROPRIO` → `jcp`, com o IR retido pela
  `pay_date` (15% até 2025, 17,5% desde 2026); `RENDIMENTO` → `reit_income` em
  FII e `other` em ação ou ETF; amortização → `amortization`; o resto → `other`;
- anúncio sem data de pagamento fica guardado e só vira provento quando a
  empresa define a data;
- igual a um `manual` ou `b3_import` do mesmo ativo (tipo, data com ou de
  pagamento, valor por cota a 1%) não é criado: o da pessoa vence. O
  importado que chega depois toma o lugar do automático
  (`reason_code: replaces_automatic` na prévia);
- de hora em hora a rodada refaz os automáticos: livro mudado antes da data com
  refaz a quantidade; posição zerada ou anúncio cancelado, o automático some.

#### `GET /api/v1/income/auto`

```json
{
  "enabled": true,
  "fetched_at": "2026-11-26T09:00:00Z",
  "covered": ["ITSA4", "KNRI11"],
  "unmatched": ["XPTO11"],
  "pending_events": [
    { "asset_id": "…", "symbol": "ITSA4", "kind": "bonus", "record_date": "2025-12-18", "factor": 2.0, "quantity": 140.0 }
  ]
}
```

- `enabled`: a chave da pessoa (ligada por padrão).
- `fetched_at`: a busca mais velha entre os emissores da carteira; `null`
  antes da primeira.
- `covered`: ativos da B3 da pessoa com ISIN conhecido; `unmatched`: os sem
  (sem anúncio na B3, ou código que a regra não resolve) — ficam sem
  automático.
- `pending_events`: bonificação (`bonus`), desdobramento (`split`) e
  grupamento (`reverse_split`) que a B3 anunciou nos últimos 18 meses, com cota
  na data com, depois do saldo inicial e ainda sem o lançamento do mesmo tipo
  no livro (até 90 dias depois da data com). **Não são lançados sozinhos**
  (falta o custo atribuído): a tela pede para lançar. `factor` é como a B3
  publica: percentual na bonificação e no desdobramento (`100` = cada ação vira
  duas), multiplicador no grupamento (`0.1` = dez viram uma). `quantity` é a
  posição do livro no fim da data com.

#### `PUT /api/v1/income/auto`

`{ "enabled": false }` apaga os automáticos da pessoa na hora (os `manual` e
`b3_import` ficam); `{ "enabled": true }` os refaz na hora com os anúncios que
já estão no banco, sem ir à B3. `200` com o mesmo corpo do `GET`; campo que
não é booleano, `422`.

## Caixa

O dinheiro que a carteira gerou e a pessoa ainda não reaplicou. O campo do aporte
oferece o saldo ("+ R$ X em caixa — incluir?"); o motor do aporte **não muda**,
só o valor de entrada (ver [`alocacao.md`](alocacao.md#o-que-o-motor-não-olha)).
A conta é `backend/src/domain/cash.rs`.

**Entra:** o provento líquido recebido (`pay_date` até hoje) e o valor líquido das
vendas e resgates do livro (`quantidade × preço − taxas`, em reais; venda com taxa
maior que o valor rende zero). **Sai:** o `cash_used` de cada aporte registrado.
A amortização do livro não entra (ela devolve capital que a pessoa lança também
como provento `amortization`, e contar as duas dobraria o dinheiro); para uma
amortização virar caixa, lance-a como provento.

**Calculado, não guardado.** Não há tabela `cash_balance`: o saldo é refeito a
cada leitura, dos eventos de renda, do livro e dos aportes (`contributions.cash_used`).
Uma tabela de saldo seria uma segunda fonte da verdade, errada na primeira edição
ou exclusão de um provento ou de uma venda; o livro inteiro é refeito justamente
para isso não acontecer.

**Nunca negativo.** O replay vai em ordem de data, com as entradas antes das
saídas no mesmo dia (o provento que cai no dia do aporte já estava no caixa), e
uma saída que passa do saldo o leva a zero em vez de a negativo. Isso só acontece
quando algo que sustentava um aporte é apagado depois — um provento, uma venda: o
excesso fica em `adjustment` e **não come as entradas futuras** (o provento
seguinte vale inteiro).

**Dinheiro de fora.** O aporte tem um valor (`amount`) e uma parte que veio do caixa
(`cash_used`, no máximo o saldo e o `amount`). A diferença é dinheiro novo da pessoa
e **não passa** pelo caixa: não entra, não sai, e o saldo não muda. Aportar mais do
que o caixa, ou aportar sem incluí-lo, é sempre válido; é a pessoa quem decide, na
tela, quanto do caixa entra no aporte ("Incluir" / "Tirar").

**O caixa começa em `cash_since`.** O que entrou antes dessa data (Brasília) não é
caixa: já foi gasto, ou nunca foi do Prumo — sem isso, todo dividendo recebido na
vida da pessoa viraria "caixa" no primeiro dia, e importar anos de extrato da B3
faria o mesmo. Quem já existia começa no dia **seguinte** ao do último aporte (a
regra de "proventos desde o último aporte" que o Prumo mostrava) ou, sem aporte,
hoje; quem chega depois, no dia em que chega. A data era `users.cash_since`
(migração 0012, que também cria `contributions.cash_used`, `0` nos aportes
antigos) e, com as várias carteiras, é `portfolios.cash_since`.

**Por carteira.** Cada carteira tem o próprio caixa: os proventos e as vendas
dela, os aportes dela (o saldo de uma nunca paga o aporte de outra). "Todas" é
a soma, só para ler: cada caixa refeito na própria carteira (cortado em zero
lá) e os totais somados; `since` é o mais antigo. A transferência entre
carteiras não mexe no caixa (não é venda).

### `GET /api/v1/cash`

```json
{
  "balance": 812.0,
  "since": "2026-10-01",
  "income": { "amount": 612.0, "count": 3 },
  "sales": { "amount": 300.0, "count": 1 },
  "used": 100.0,
  "adjustment": 0.0,
  "recent": [
    { "portfolio_id": "…", "date": "2026-11-20", "kind": "sale", "label": "ITSA4", "amount": 300.0 },
    { "portfolio_id": "…", "date": "2026-11-14", "kind": "income", "label": "KNRI11", "amount": 12.0 },
    { "portfolio_id": "…", "date": "2026-11-02", "kind": "contribution", "label": "Aporte", "amount": 100.0 }
  ]
}
```

- `balance = income.amount + sales.amount − used + adjustment`, nunca negativo.
- `income` e `sales`: o que entrou desde `since` e em quantos pagamentos ou
  vendas — é "de onde veio", que a tela mostra num detalhe ("De onde vem esse
  caixa").
- `recent`: até 30 movimentos, do mais novo ao mais velho (no mesmo dia, o que
  entra antes do que sai). `amount` é sempre positivo; `kind` diz o sentido
  (`income` e `sale` entram, `contribution` sai). Em "Todas", a união das
  carteiras, cortada depois de juntar.
- `sort` e `direction` ([Ordenar no servidor](#ordenar-no-servidor)) mudam só
  `recent`: a ordem vale sobre todos os movimentos desde `since` e os 30 saem
  dela; o resto da resposta não muda. Empate: a ordem de sem `sort`. Outro
  parâmetro é `422`.

  | `sort` | o que compara | sem `direction` |
  |---|---|---|
  | `date` | `date` | `desc` |
  | `kind` | posição em `contribution, income, sale` (Aporte, Provento, Venda) | `asc` |
  | `label` | `label` (texto) | `asc` |
  | `amount` | o valor com o sinal da tela: entrada positiva, aporte negativo | `desc` |
- Registrar o aporte com `cash_used` ([`POST /contributions`](#post-apiv1contributions))
  baixa o saldo na hora; editar ou apagar um provento ou um lançamento o refaz.

## Objetivos

Patrimônio total (`net_worth`), valor numa classe (`class_value`, com
`asset_class`) e a meta de renda mensal (`monthly_income`; a tela Renda usa a
próxima pela [`/income/goal`](#meta-de-renda-apiv1incomegoal)). Pode haver
vários objetivos do mesmo tipo, também de renda: são degraus (decisão do dono,
2026-12-04). Ficam na tabela `objectives`. O nome **não** é `goals`: no Prumo, `goals`
são as metas por classe (`PUT /goals`).

Cada objetivo ativo vem com a projeção em **três cenários** (pessimista, base,
otimista), a meta lida de dois jeitos (em reais da época e em reais de hoje) e
a curva projetada, sempre com as premissas que a conta usou. Método, fórmulas,
padrões e limites em [`projecao.md`](projecao.md). É cenário, não promessa.

Objetivo é de uma carteira ou de "Todas" (resposta 5 do dono): com o prefixo de
uma carteira, as rotas leem, criam e mexem nos dela, medidos sobre ela; com
`/portfolios/all/`, nos de "Todas" (`portfolio_id` nulo), medidos sobre a soma
das carteiras. "Todas" não lista os de cada carteira. O `id` de outro alcance
(outra carteira, "Todas" ou outra pessoa) é `404`.

### `GET /api/v1/objectives`

```json
{
  "defaults": {
    "monthly_contribution": 750.0,
    "real_return_percent": 5.1, "return_source": "performance",
    "inflation_percent": 4.25, "inflation_source": "focus", "inflation_years": [2027, 2030],
    "cdi_year": null,
    "reinvest_income": true, "income_growth_percent": 0.0, "income_yield_percent": 7.9,
    "scenario_spread_percent": 2.0,
    "focus": { "survey_date": "2026-11-19", "fetched_at": "2026-11-27T09:00:00Z" }
  },
  "objectives": [
    {
      "id": "…",
      "kind": "class_value",
      "asset_class": "br_reits",
      "target": 100000.0,
      "income_mode": null,
      "premises": {
        "monthly_contribution": null, "real_return": null, "inflation": null,
        "reinvest_income": null, "income_growth": null, "income_yield": null,
        "scenario_spread": null
      },
      "current": 41200.0,
      "percent": 41.2,
      "basis": null,
      "target_date": "2030-12",
      "missing": 58800.0,
      "income_received_closed": null,
      "income_capacity": null,
      "status": "active",
      "achieved_at": null,
      "created_at": "2026-11-25T12:00:00Z",
      "assumptions": {
        "monthly_contribution": 750.0, "contribution_source": "ledger", "contribution_months": 12,
        "real_return_percent": 5.1, "return_source": "performance",
        "inflation_percent": 4.25, "inflation_source": "focus",
        "reinvest_income": true, "reinvest_source": "default",
        "income_growth_percent": 0.0, "income_growth_source": "default",
        "income_yield_percent": 8.4, "income_yield_source": "measured",
        "scenario_spread_percent": 2.0, "spread_source": "default",
        "starting_value": 41200.0, "starting_income": 288.4
      },
      "projection": { "state": "eta", "months": 52, "month": "2031-03", "ceiling": null },
      "scenarios": {
        "pessimistic": { "nominal": { "state": "eta", "months": 58, "month": "2031-09", "ceiling": null }, "today": { "state": "eta", "months": 66, "month": "2032-05", "ceiling": null } },
        "base":        { "nominal": { "state": "eta", "months": 52, "month": "2031-03", "ceiling": null }, "today": { "state": "eta", "months": 58, "month": "2031-09", "ceiling": null } },
        "optimistic":  { "nominal": { "state": "eta", "months": 47, "month": "2030-10", "ceiling": null }, "today": { "state": "eta", "months": 52, "month": "2031-03", "ceiling": null } }
      },
      "curve": {
        "measure": "value",
        "points": [
          { "months": 0, "month": "2026-11", "low": 41200.0, "base": 41200.0, "high": 41200.0,
            "low_today": 41200.0, "base_today": 41200.0, "high_today": 41200.0 }
        ]
      }
    }
  ]
}
```

(Números fictícios.)

- `current`: o patrimônio total (`total_value` do `GET /portfolio`), o valor da
  classe ou, na meta de renda, a renda do mês no modo dela (a mesma de
  `/income/goal`: o recebido, ou a estimativa com `basis: "estimate"`).
- `percent`: de 0 a 100 (passou da meta, 100); na meta de renda pode passar de
  100, como em Renda. `basis` só existe na meta de renda.
- `income_mode`: só na meta de renda, `average` ou `floor`.
- `target_date`: o prazo desejado (`AAAA-MM`) ou `null`. Com ele,
  [`GET /objectives/{id}/need`](#get-apiv1objectivesidneed) diz quanto aportar
  por mês para chegar lá.
- `missing`: quanto falta, em reais de hoje, centavo para cima. No valor e na
  classe, a meta menos `assumptions.starting_value`. Na meta de renda, por
  mês, a meta menos `income_received_closed` (o recebido, decisão do dono de
  2026-12-04: é o número que marca a conquista); o que faltaria pela previsão
  é `income_capacity.missing`, de onde saem o capital e o aporte. Zero quando
  passou da meta e no concluído.
- `income_received_closed`: só na meta de renda, no modo dela, o recebido nos
  12 meses fechados (a média por mês, ou o menor mês; `null` no piso sem nada
  recebido).
- `received_eta`: só na meta de renda ativa com o recebido abaixo da meta,
  `{ "month": "2027-05", "month_12m": "2027-09" }`: o mês em que o recebido
  nos 12 meses chega à meta só com os ativos de hoje, sem aporte, pela média
  de até 5 anos e pelos 12 meses; `null` na base em que os ativos de hoje não
  cobrem a meta ([`projecao.md`](projecao.md), "Quando o recebido chega").
- `received_at_achievement`: só na meta de renda concluída, o recebido no modo
  dela no dia da conquista, pelo livro de hoje.
- `income_capacity`: só na meta de renda ativa (`null` no resto), a capacidade
  da carteira de hoje nas duas bases, com os 12 meses ao lado (`monthly_12m`,
  `floor_12m`, `missing_12m`) e os 12 meses do calendário (`months`, de onde
  saem "meses que chegam à meta" e "abaixo da meta"). Formato em
  ["`GET /api/v1/objectives`: o que a estratégia soma"](#get-apiv1objectives-o-que-a-estratégia-soma).
- `premises`: **o que a pessoa informou** (`null` = o padrão); o que a conta
  usou está em `assumptions`, com a fonte de cada número.
- `projection`: o cenário base com a meta em reais da época (a data
  principal; também em `scenarios.base.nominal`).
- `scenarios`: a data de cada cenário nas duas leituras da meta — `nominal` (o
  número digitado, em reais da época) e `today` (com o poder de compra de
  hoje).
- `curve`: o que o objetivo mede (`value`, `income_average` ou
  `income_floor`), de hoje até um ano depois da data mais distante entre o
  base, o pessimista (nas duas leituras) e o prazo guardado (de 2 a 50 anos;
  20 sem data), com até ~120 pontos; cada
  ponto com os três cenários em reais da época (`low`, `base`, `high`) e de
  hoje (`*_today`).
- `defaults`: os padrões para quem não informou (o rendimento é o da carteira;
  no objetivo de classe, o da classe) e a pesquisa do Focus que está no banco
  (`null` antes da primeira busca). `monthly_contribution` é o aporte médio da
  carteira: o dinheiro novo dos últimos 12 meses com os proventos
  reinvestidos ([`projecao.md`](projecao.md), "As premissas e os padrões"), o
  mesmo de um objetivo de patrimônio sem aporte informado; as calculadoras
  pré-preenchem com ele.

Do mais antigo para o mais novo. Cada leitura recalcula o progresso; se o valor
chegou à meta, grava `achieved_at` (uma vez só) e o objetivo passa a
`status: "achieved"`, com `assumptions`, `scenarios` e `curve` nulos e
`projection.state: "reached"`. **Meta atingida não volta a ser ativa** se o
valor cair depois; só trocar o valor da meta (ou o modo da meta de renda) apaga
a data. A meta de renda só conquista com proventos **recebidos**, nunca pela
estimativa. A data é gravada por quem primeiro vir a meta atingida: a **tarefa
diária de desempenho** apura todos os objetivos abertos de todas as pessoas,
com o lock de job e um `update ... where achieved_at is null`, então duas
réplicas gravam uma data só e reexecutar não muda nada; as leituras de
`GET /objectives`, do Aportar e da tela Renda fazem a mesma apuração na hora.
A data pode ter, portanto, até um dia de atraso em relação ao momento em que o
valor passou da meta.

#### As premissas (`assumptions`)

| Campo | Fontes (`*_source`) |
|---|---|
| `monthly_contribution` (reais de hoje por mês) | `informed`; `ledger`: o dinheiro novo do livro nos últimos 12 meses (compras − retiradas − os proventos, quando reinveste; piso zero) ÷ os meses desde a primeira compra (de 1 a 12), da classe no objetivo de classe ([`projecao.md`](projecao.md)) |
| `real_return_percent` (% ao ano, acima da inflação) | `informed`; `performance`: a do Desempenho (cotas, 12 meses, anualizada, com 180 dias de série pelo menos) descontado o IPCA medido no período; `cdi_focus`: o CDI que o Focus espera no fim do último ano publicado (meta Selic − 0,10; o ano em `defaults.cdi_year`) menos 15% de IR, descontada a inflação padrão; `cdi_net`: o mesmo com o CDI de hoje, só sem Focus no banco; `fallback`: 4% |
| `inflation_percent` | `informed`; `focus`: a média geométrica do IPCA anual do Focus dos anos depois do de hoje (`defaults.inflation_years`); `ipca_12m`: o IPCA dos últimos 12 meses publicados; `target`: a meta de 3% |
| `reinvest_income` | `informed`; `default` (sim) |
| `income_growth_percent` (real) | `informed`; `default` (0%) |
| `income_yield_percent` | `informed`; `measured`: a renda estimada × 12 ÷ o valor de hoje |
| `scenario_spread_percent` (pontos ao ano) | `informed`; `default` (2) |

`starting_value` e `starting_income` são o ponto de partida: o valor de hoje e
a renda mensal estimada de hoje (a da Renda; da classe, no objetivo de classe).

`contribution_months`: com `contribution_source: "ledger"`, de quantos meses do
livro sai a média (de 1 a 12; 0 sem compra nenhuma); `null` com o aporte
informado. Com poucos meses a média muda rápido, e a tela avisa.

`projection.state` (e cada data de `scenarios`):

| `state` | Quando | `months` / `month` |
|---|---|---|
| `reached` | o mês de hoje já chega (na meta de renda, pela estimativa) | `null` |
| `eta` | chega em até 100 anos | meses (≥ 1) e `AAAA-MM` |
| `unreachable` | a conta estaciona abaixo da meta, ou a distância até ela não diminui em 100 anos | `null` |
| `beyond` | chega, mas depois de 100 anos | `null` |

`ceiling` (em toda data, `null` fora de `unreachable`): onde a conta estaciona,
em reais de hoje (o valor; na meta de renda, a renda por mês), abaixo da meta
([`projecao.md`](projecao.md), "A conta que estaciona"). `null` também em
`unreachable` quando a conta não tem teto (a meta em reais de hoje cresce mais
rápido que ela, com inflação negativa).

### `POST /api/v1/objectives`

```json
{ "kind": "class_value", "asset_class": "br_reits", "target": 100000,
  "monthly_contribution": 1500, "real_return": 4.5, "inflation": 4,
  "reinvest_income": false, "income_yield": 9, "scenario_spread": 3 }
```

```json
{ "kind": "monthly_income", "target": 3000, "income_mode": "floor", "income_growth": 1.5 }
```

`kind` é `net_worth`, `class_value` ou `monthly_income`. `asset_class` é
obrigatório no `class_value` e proibido nos outros; `income_mode` só na meta de
renda. `target` é maior que zero (duas casas). Premissas opcionais (% ao ano):
`monthly_contribution` (≥ 0), `real_return` (−50 a 50), `inflation` (−10 a
50), `reinvest_income` (booleano), `income_growth` (−50 a 50), `income_yield`
(0 a 50), `scenario_spread` (0 a 20). `target_date` (opcional, `AAAA-MM`) é o prazo
desejado: precisa ser depois do mês de hoje (`422` com `code:
"deadline_in_the_past"`; outro formato, `422` `validation_failed`); fica gravado
como o dia 1 do mês. Pode haver vários do mesmo tipo, também de renda (cada
um é um degrau). `201` com o objetivo, já avaliado. Erros: `422`.

### `PATCH /api/v1/objectives/{id}`

Qualquer subconjunto de `target`, `income_mode`, `target_date` e das
premissas; `null` numa premissa volta ao padrão (em `income_mode`, à média; em
`target_date`, tira o prazo). `target_date` segue a regra do `POST`. O tipo e a classe não
mudam (campo desconhecido é `422`): apague e crie outro. `income_mode` fora da
meta de renda é `422`. Trocar o valor de `target` ou o modo apaga o
`achieved_at`. `200` com o objetivo; `404` se não existe ou é de outra pessoa.

### `DELETE /api/v1/objectives/{id}`

`204`; `404` como acima. Apagar a meta de renda aqui a apaga da Renda.

### `POST /api/v1/objectives/impact`

O que um aporte faz com os objetivos de **valor** ativos (patrimônio e
classe); a tela Aportar chama depois do plano, com o que o plano compra,
somado por classe:

```json
{ "items": [{ "asset_class": "br_reits", "value": 1000 }, { "asset_class": "br_stocks", "value": 500 }] }
```

```json
{
  "objectives": [
    {
      "id": "…", "kind": "net_worth", "asset_class": null,
      "target": 1000000.0, "current": 250000.0, "after": 251500.0,
      "percent_before": 25.0, "percent_after": 25.15,
      "assumptions": { "…": "como em GET /objectives" },
      "projection": { "state": "eta", "months": 51, "month": "2031-02", "ceiling": null },
      "projection_today": { "state": "eta", "months": 57, "month": "2031-08", "ceiling": null }
    }
  ]
}
```

`projection_today` é a mesma data com a meta em reais de hoje (a leitura que o
Aportar põe no título, com a de reais da época ao lado). `after` é `current` mais o que o aporte põe no objetivo (todos os itens no
patrimônio; só os da classe no objetivo de classe). `projection` é o cenário
base, com a meta em reais da época, contado a partir de `after`, com as mesmas
premissas de `GET /objectives`. Objetivo concluído (ou que já está na meta) não
entra, nem a meta de renda (a renda que o aporte soma já está no plano,
`income.added_monthly`). `items` aceita até 200 itens e valor ≥ 0; sem itens,
`after = current`. Não grava nada.

### `GET /api/v1/objectives/{id}/need`

Quanto falta e **quanto aportar por mês para chegar no prazo** (a conta
inversa), com a tabela "e se". `?deadline=AAAA-MM` faz a conta com outro prazo
**sem gravar** (a tela troca o mês "só para ver" e grava com o `PATCH`); sem
ele, vale o prazo guardado (`target_date`); sem nenhum, só o que não depende
do prazo. Método em [`projecao.md`](projecao.md), "Quanto falta e o aporte
para o prazo".

```json
{
  "objective_id": "…",
  "measure": "value",
  "deadline": "2034-12", "deadline_source": "saved", "saved_deadline": "2034-12",
  "deadline_passed": false,
  "months": 96,
  "missing": 750000.0,
  "target_nominal_today": 694763.37,
  "missing_nominal": 444763.37,
  "required_contribution": {
    "pessimistic": { "today": { "amount": 6269.2, "already_enough": false, "reason": null },
                     "nominal": { "amount": 4100.5, "already_enough": false, "reason": null } },
    "base":        { "today": { "amount": 5335.64, "already_enough": false, "reason": null },
                     "nominal": { "amount": 3290.93, "already_enough": false, "reason": null } },
    "optimistic":  { "today": { "amount": 4447.72, "already_enough": false, "reason": null },
                     "nominal": { "amount": 2580.1, "already_enough": false, "reason": null } }
  },
  "times_average": 2.22,
  "sensitivity": {
    "lever": "real_return",
    "rows": [
      { "rate_percent": 0.0, "premise": false,
        "required_contribution": { "amount": 7812.5, "already_enough": false, "reason": null },
        "eta": { "state": "eta", "months": 313, "month": "2052-12", "ceiling": null },
        "capital": null }
    ]
  },
  "months_by_contribution": [
    { "factor": 0.5, "monthly_contribution": 1200.0,
      "eta": { "state": "eta", "months": 211, "month": "2044-07", "ceiling": null } }
  ],
  "assumptions": { "…": "como em GET /objectives" }
}
```

(Números fictícios.)

- `deadline` e `deadline_source`: o prazo da conta, o da consulta (`query`) ou
  o guardado (`saved`); `null` sem prazo. `months`: do mês de hoje até o
  prazo. `deadline_passed: true` quando o prazo **guardado** é o mês de hoje ou
  já passou: a resposta vem sem `required_contribution`, e a tela pede outro
  mês. Prazo da consulta no mês de hoje ou antes é `422` com `code:
  "deadline_in_the_past"`; outro formato (ou outro parâmetro), `422`
  `validation_failed`.
- `missing`: igual ao de `GET /objectives` (reais de hoje, o título).
  `target_nominal_today` é a meta lida como número fixo, que a inflação come
  até o prazo, trazida a reais de hoje (`meta ÷ (1 + inflação)^(meses/12)`);
  `missing_nominal`, quanto falta para ela. Só com prazo.
- `required_contribution`: o **menor aporte por mês** (reais de hoje, no
  centavo, para cima) com que a meta chega até o prazo, em cada cenário e nas
  duas leituras: `today` (a meta com o poder de compra de hoje, a do título) e
  `nominal` (o número fixo, em reais da época). Sai pela mesma simulação de
  `scenarios`: posto como premissa, o aporte do base devolve o prazo como a
  data de `scenarios.base.today`; com um centavo a menos, a data passa do
  prazo. `amount: 0` = chega no prazo sem aporte novo (ou já chegou).
  `already_enough`: o aporte das premissas já basta. Sem aporte que chegue,
  `amount: null` e `reason`: `no_yield` (meta de renda com rendimento do
  dinheiro novo zero: aporte não compra renda), `uncovered_month` (renda todo
  mês com um mês do ano que a carteira nunca paga) ou `out_of_reach` (nem
  R$ 10^15 por mês). `null` sem prazo.
- `times_average`: o aporte do base (reais de hoje) ÷ o aporte das premissas,
  duas casas; `null` sem prazo, sem conta ou com aporte zero. A tela diz "N
  vezes o seu aporte" acima de 3.
- `sensitivity`: a tabela "e se", no cenário base e com a meta em reais de
  hoje. No patrimônio e na classe varia a rentabilidade real (`lever:
  "real_return"`, 0, 2, 4, 6 e 8% e a premissa); na renda, o rendimento do
  dinheiro novo (`income_yield`, 4, 6, 8, 10 e 12% e a premissa), porque a
  rentabilidade não muda a renda. Em ordem de taxa; a da premissa tem
  `premise: true` (sem repetir quando coincide com um degrau). Cada linha: o
  aporte para o prazo (`null` sem prazo), quando chega com o aporte das
  premissas (`eta`, como as datas de `scenarios`) e, só na renda, o `capital`
  à vista para a meta (`12 × falta ÷ rendimento`, no piso pela média que põe o
  pior mês na meta; `null` com rendimento zero ou mês sem pagamento).
- `months_by_contribution`: quando a meta chega (base, reais de hoje) com
  0,5, 1, 1,5 e 2 vezes o aporte das premissas.

`200` também no objetivo concluído (a conta parte de hoje). `404` se não existe
ou é de outro alcance. Não grava nada.

## Impostos

Estimativa do IR sobre bolsa e cripto a partir do livro e dos proventos. A
regra (por ano-calendário, com a fonte de cada número), a ligação com o livro e
o que fica fora estão em [`docs/ir.md`](ir.md). Tudo **por titular** (o CPF):
o livro e os proventos de todas as carteiras dele, nunca os de outro titular
(ver [IR por titular](#ir-por-titular)). As respostas de `/tax/months`,
`/tax/irpf/{year}`, `/tax/irpf/{year}/program`, `/tax/abroad/{year}` e `/tax/carryforward` trazem
`taxpayer: { "id", "name", "is_self" }`, o titular apurado.

**Instrumento fiscal** (`tax_instrument` do ativo): `stock`, `etf`, `bdr`,
`real_estate_fund`, `agribusiness_fund`, `crypto` ou `unsupported` (renda fixa,
Tesouro, ETF de renda fixa, exterior fora de BDR: fora da conta). O padrão
(`tax_instrument_default`) sai da classe, de `listed_on_b3` e do nome: o ETF de
bitcoin da B3 é `etf`; o de IMA-B, `unsupported`.

Ano sem regra cadastrada responde `422 tax_year_not_covered`.

### `GET /api/v1/tax/months?year=2026`

Os 12 meses do ano (sem `year`, o de hoje). Apura desde o primeiro ano com
regra (ou desde o ano do saldo informado), então dezembro passa o prejuízo para
janeiro do ano seguinte.

```json
{
  "taxpayer": { "id": "…", "name": "Eu", "is_self": true },
  "year": 2026,
  "since_year": 2025,
  "covered_years": [2025, 2026],
  "today": "2026-11-25",
  "months": [
    {
      "year": 2026,
      "month": 5,
      "sales": [
        { "instrument": "stock", "common_sales": 24000.0, "day_trade_sales": 0.0, "common_result": 3000.0, "day_trade_result": 0.0 }
      ],
      "exemptions": [
        { "id": "stock_sales", "sales": 24000.0, "limit": 20000.0, "remaining": 0.0, "exempt": false, "exempt_gain": 0.0 },
        { "id": "crypto_sales", "sales": 0.0, "limit": 35000.0, "remaining": 35000.0, "exempt": true, "exempt_gain": 0.0 }
      ],
      "pools": [
        { "pool": "common", "result": 3000.0, "loss_before": 0.0, "loss_used": 0.0, "base": 3000.0, "rate": 0.15, "tax": 450.0, "loss_after": 0.0 }
      ],
      "capital_gain": { "gains": 0.0, "losses": 0.0, "exempt": true, "base": 0.0, "tax": 0.0 },
      "withholding": {
        "common_sales": 24000.0, "common_rule": 1.2, "day_trade_gains": 0.0, "day_trade_rule": 0.0,
        "informed": null, "withheld": 1.2, "carried_in": 0.0, "used": 1.2, "carried_out": 0.0
      },
      "darfs": [
        {
          "code": "6015", "regime": "exchange_net_gain", "tax": 448.8, "pending_before": 0.0,
          "total": 448.8, "payable": true, "amount": 448.8, "due_date": "2026-06-30",
          "pending_after": 0.0,
          "paid": { "amount": 448.8, "paid_at": "2026-06-20T12:00:00Z", "same_amount": true }
        },
        { "code": "4600", "regime": "capital_gain", "tax": 0.0, "pending_before": 0.0, "total": 0.0, "payable": false, "amount": 0.0, "due_date": "2026-06-30", "pending_after": 0.0, "paid": null }
      ],
      "notices": ["withholding_by_rule"],
      "doubts": []
    }
  ],
  "closing": {
    "losses": { "common": 0.0, "day_trade": 0.0, "real_estate_fund": 100.0, "agribusiness_fund": 0.0 },
    "pending_darf": { "exchange_net_gain": 0.0, "capital_gain": 0.0 }
  },
  "skipped": [
    { "subject": "KNRI11", "date": "2026-03-10", "reason": "amortization", "amount": 10.0 },
    { "subject": "FICT11", "date": "2026-07-01", "reason": "transfer_between_taxpayers", "amount": null }
  ],
  "pending_transfers": [
    { "symbol": "FICT11", "date": "2026-07-01", "quantity": 50.0, "unit_cost": 100.0,
      "direction": "out", "counterpart": "other_taxpayer", "portfolio": "Minha carteira",
      "counterpart_portfolio": "Da Ana", "counterpart_taxpayer": "Ana" }
  ],
  "doubts": ["transfer_between_taxpayers"]
}
```

- `sales` traz todo instrumento (com zero); `pools`, os quatro grupos de
  compensação (`common`, `day_trade`, `real_estate_fund`, `agribusiness_fund`).
- `darfs`: um por código (`6015` bolsa, `4600` cripto). `payable` diz se há
  DARF a pagar no mês (R$ 10 ou mais, já com o acumulado de meses abaixo do
  mínimo); `pending_after` é o que passa para o mês seguinte. `paid` é a marca
  da pessoa, com o valor de quando marcou; `same_amount: false` diz que o livro
  mudou depois.
- `withholding`: o IR retido do mês ([ir.md § 2.7](ir.md)). `common_sales` e
  `day_trade_gains` são as bases; `common_rule` (0,005%, zero quando a soma do
  mês fica em R$ 1,00 ou menos) e `day_trade_rule` (1% do lucro de cada dia),
  o que a regra manda reter; `informed`, o que a pessoa informou da nota
  (`null` = pela regra); `withheld`, o que entra na conta; `used`, o que abateu
  do imposto; `carried_out`, o que passa para o mês seguinte do mesmo ano.
- `notices`: `withholding_by_rule` (o IR retido saiu da regra: conferir na
  nota) e `capital_gain_above_first_bracket` (cripto acima de R$ 5 milhões).
- `doubts`: os pontos de `docs/ir.md` § 5 que mexem num número do mês
  (`day_trade_in_stock_exemption`, `agribusiness_separate_from_real_estate`,
  `crypto_per_sale`, `year_end`).
- `skipped`: o que ficou fora da conta. `reason`: `unsupported_instrument`,
  `unknown_opening_cost`, `redemption`, `amortization`, `adjustment` (entrou
  como no livro, com aviso), `adjustment_closes_position`,
  `event_without_position`, `conflicting_instruments` (o mesmo ticker com
  instrumentos diferentes, também em duas carteiras do titular),
  `transfer_between_taxpayers` (transferência com outro titular ou com
  carteira fora do IR: pendente, sem imposto). `date` nulo = o ativo inteiro.
- `pending_transfers`: cada perna de transferência com outro titular, de
  qualquer ano (o ticker sai da conta inteira). `direction`: `out` (saiu de
  uma carteira deste titular) ou `in`; `counterpart`: `other_taxpayer` ou
  `not_taxed` (carteira fora do IR; aí `counterpart_taxpayer` é `null`);
  `unit_cost`: o custo médio por unidade que a transferência levou;
  `portfolio`/`counterpart_portfolio`: os nomes das carteiras dos dois lados.
- `doubts` (do titular inteiro, fora dos meses): `transfer_between_taxpayers`
  quando há transferência pendente.

### `GET /api/v1/tax/irpf/{year}`

A declaração do ano-calendário.

```json
{
  "year": 2025,
  "since_year": 2025,
  "covered_years": [2025, 2026],
  "assets": [
    {
      "symbol": "WEGE3", "instrument": "stock", "quantity": 100.0, "total_cost": 2563.13,
      "average_price": 25.63125, "group": "03", "code": "01",
      "label": "Acoes (inclusive as listadas em bolsa)", "code_source": "…"
    }
  ],
  "exempt_income": [
    { "group": "isentos", "code": "09", "label": "Lucros e dividendos recebidos", "code_source": "…",
      "gross": 50.0, "withheld": 0.0, "net": 50.0,
      "by_payer": [
        { "symbols": ["WEGE3"], "cnpj": "00.000.000/0001-91", "name": "EMPRESA EXEMPLO S.A.",
          "payer_source": "cvm_company", "gross": 50.0, "withheld": 0.0, "net": 50.0, "above_threshold": [] }
      ] }
  ],
  "exclusive_income": [
    { "group": "exclusiva", "code": "10", "label": "Juros sobre capital proprio", "code_source": "…",
      "gross": 100.0, "withheld": 15.0, "net": 85.0, "by_payer": [] }
  ],
  "year_end": { "losses": { "real_estate_fund": 100.0 }, "pending_darf": {} },
  "withholding_left": 0.0,
  "darf_total": 3816.59,
  "doubts": ["irpf_codes", "interest_on_equity_net"],
  "skipped": [{ "subject": "KNRI11", "date": "2025-03-10", "reason": "income_amortization", "amount": 10.0 }]
}
```

- `assets`: Bens e Direitos, posição em 31/12 pelo **custo de aquisição** (não
  o valor de mercado).
- `exempt_income`: dividendos (`09`), FII e Fiagro (`99`), lucro isento de
  ações (`20`) e de cripto (`05`). `exclusive_income`: JCP (`10`).
- Proventos: os recebidos até hoje; estimativa (`source = estimate`) não
  entra. `skipped` soma os do ano que ficam fora: `income_amortization`,
  `income_other`, `income_from_abroad` (dividendo de BDR),
  `income_out_of_scope`.
- `by_payer`: uma linha por fonte pagadora ([ir.md § 2.10](ir.md)). `symbols`
  são os tickers que somaram (ON e PN da mesma empresa vão juntos, pelo CNPJ);
  `cnpj`, `name` e `payer_source` (`cvm_company`, cadastro de companhias abertas
  da CVM; `cvm_fund`, informe mensal de FII, do fundo que a B3 lista para o
  ticker ou do desempate de [fundamentos.md](fundamentos.md) "Ticker de FII →
  fundo"; `b3_fund`, CNPJ e nome da lista de fundos da B3, quando o fundo dela
  não está no informe) são `null` quando o Prumo não achou o cadastro. `above_threshold` (dividendos, de 2026 em diante): cada mês em que
  a mesma empresa pagou mais de R$ 50 mil, com `gross`, a retenção de 10% pela
  regra (`withholding_by_rule`) e o `withheld` que veio no provento.
- `doubts`: `irpf_codes`, `withholding_leftover`, `dividend_withholding`,
  `interest_on_equity_net` e `transfer_between_taxpayers`.
- `taxpayer` e `pending_transfers`: como em `/tax/months`; o ticker pendente
  não entra em `assets`.

### `GET /api/v1/tax/irpf/{year}/program`

A declaração **ficha a ficha**, para preencher o programa IRPF do ano seguinte
campo a campo. Não há arquivo de importação: a Receita não publica formato para
outro programa entregar bens e rendimentos ([ir.md § 9](ir.md)). Os
rendimentos vêm de `GET /tax/irpf/{year}` (a tela junta os dois).

```json
{
  "year": 2026,
  "exercise": 2027,
  "since_year": 2025,
  "assets": [
    {
      "symbol": "XMPL3", "instrument": "stock", "group": "03", "code": "01",
      "label": "Acoes (inclusive as listadas em bolsa)", "code_source": "…",
      "country_code": "105", "listed": true,
      "cnpj": "00.000.000/0001-91", "name": "EMPRESA EXEMPLO S.A.", "payer_source": "cvm_company",
      "previous": { "quantity": 2000.0, "total_cost": 19000.0, "average_price": 9.5 },
      "current": { "quantity": 2500.0, "total_cost": 25000.0, "average_price": 10.0 }
    }
  ],
  "months": [
    {
      "month": 5, "has_entries": true,
      "common": { "result": 3000.0, "loss_before": 0.0, "base": 3000.0, "loss_after": 0.0, "rate": 0.15, "tax": 450.0 },
      "day_trade": { "result": 0.0, "loss_before": 0.0, "base": 0.0, "loss_after": 0.0, "rate": 0.2, "tax": 0.0 },
      "real_estate_fund": { "result": 0.0, "loss_before": 0.0, "base": 0.0, "loss_after": 0.0, "rate": 0.2, "tax": 0.0 },
      "agribusiness_fund": { "result": 0.0, "loss_before": 0.0, "base": 0.0, "loss_after": 0.0, "rate": 0.2, "tax": 0.0 },
      "withholding": { "origin": "rule", "informed": null, "common": 1.2, "day_trade": 0.0, "real_estate_fund": 0.0, "agribusiness_fund": 0.0 },
      "fund_day_trade": false,
      "darfs": [
        { "code": "6015", "regime": "exchange_net_gain", "amount": 448.8, "due_date": "2026-06-30", "paid": null }
      ]
    }
  ],
  "doubts": ["irpf_codes", "darf_paid_sheet"]
}
```

- `assets`: todo ativo com posição em 31/12 do ano anterior **ou** do ano.
  `previous`/`current` `null` = sem posição naquela data (o vendido no ano
  entra com `current: null`, que vai como zero na ficha). Custo de aquisição,
  não valor de mercado. `country_code` é sempre `105` (Brasil); `listed` é
  `false` só na cripto. `cnpj`/`name`/`payer_source`: o emissor no cadastro da
  CVM (companhia para ação e BDR, fundo para FII e Fiagro, pelo mesmo caminho
  da fonte pagadora); `null` para ETF, cripto e emissor sem cadastro.
- `months`: os 12 meses. Cada grupo traz os campos do demonstrativo de renda
  variável: `result` (resultado líquido do mês; no `common`, já sem o lucro
  isento das ações), `loss_before` (resultado negativo até o mês anterior),
  `base`, `loss_after` (prejuízo a compensar), `rate` e `tax` (imposto
  devido). `has_entries`: o mês tem resultado, prejuízo a levar, IR retido ou
  DARF.
- `withholding`: o IR retido do mês nos campos de cada ficha. `origin: "rule"`
  separa o 0,005% pelas vendas comuns de cada ficha (`common`: ações, ETF e
  BDR; `real_estate_fund`; `agribusiness_fund`), com o centavo do
  arredondamento no maior pedaço, e põe o 1% do day trade em `day_trade`.
  `origin: "informed"`: `informed` é o total da nota; ele vai inteiro para a
  única ficha que teve venda no mês, e os campos ficam `null` quando houve
  venda em mais de uma (a nota separa).
- `fund_day_trade`: houve day trade de FII ou Fiagro (o 1% vai no campo do day
  trade das ações).
- `darfs`: os DARFs a pagar do mês (`payable`), com a marca `paid` (a mesma de
  `/tax/months`).
- `doubts`: `irpf_codes`, `agribusiness_separate_from_real_estate`,
  `spot_stocks_line` (houve ETF ou BDR), `fund_day_trade_withholding`,
  `darf_paid_sheet` (houve DARF 6015) e `transfer_between_taxpayers`.
- `taxpayer` e `pending_transfers`: como em `/tax/months`.
- Ano sem regra: `422 tax_year_not_covered`.

### `POST /api/v1/tax/darfs/{year}/{month}/paid`

```json
{ "code": "6015" }
```

Marca o DARF do mês como pago, com o valor de agora (marcar de novo atualiza o
valor). Só um DARF que o Prumo apurou a pagar (`payable`); senão `422
darf_not_due`. `code` fora de `6015`/`4600`: `422`; mês fora de 1–12: `404`.
Responde `200` com o DARF (o objeto de `darfs`, com `paid`).

`DELETE /api/v1/tax/darfs/{year}/{month}/paid?code=6015` tira a marca: `204`,
ou `404` se não havia.

### `GET /api/v1/tax/darfs/{year}/{month}/late?code=6015&pay_on=2025-09-15`

A multa e os juros do DARF do mês se pago em `pay_on` (`AAAA-MM-DD`; sem ele,
hoje em Brasília). Regra e fontes em [ir.md § 2.11](ir.md).

```json
{
  "code": "6015", "year": 2025, "month": 5,
  "principal": 448.5, "due_date": "2025-06-30", "pay_date": "2025-09-15",
  "days_late": 77, "penalty_rate": 0.2, "penalty": 89.7,
  "selic_months": [{ "year": 2025, "month": 7, "rate": 1.28 }, { "year": 2025, "month": 8, "rate": 1.16 }],
  "payment_month_rate": 0.01, "interest_rate": 0.0344, "interest": 15.43, "total": 553.63,
  "missing_selic": [],
  "rule": {
    "daily_penalty": { "value": 0.0033, "source": "Lei 9.430/1996, art. 61, …" },
    "penalty_cap": { "value": 0.2, "source": "…" },
    "payment_month_interest": { "value": 0.01, "source": "…" },
    "selic_series": { "value": "4390", "source": "Banco Central, SGS 4390 …" }
  }
}
```

- Multa: `penalty_rate` = 0,33% × `days_late` (dias corridos depois do
  vencimento), até 20%. Juros: a Selic de cada mês de `selic_months` (% no mês,
  do mês seguinte ao vencimento até o anterior ao pagamento) somada, mais
  `payment_month_rate` (1%; zero em dia ou pago no mês do vencimento), sobre o
  `principal` sem a multa.
- Mês sem Selic guardada (o mês ainda não fechou, ou a taxa não saiu) volta em
  `selic_months` com `rate: null` e em `missing_selic`; aí `interest_rate`,
  `interest` e `total` são `null`. A multa sai sempre.
- Pago até o vencimento: `days_late: 0` e `total` = `principal`.
- Só um DARF a pagar (`payable`): senão `422 darf_not_due`. `code` fora de
  `6015`/`4600` ou `pay_on` fora do formato: `422 validation_failed`; mês fora
  de 1–12: `404`; ano sem regra: `422 tax_year_not_covered`.

### IR retido do mês: `/api/v1/tax/withholding/{year}/{month}`

`PUT` grava o IR retido na fonte do mês como está na nota de corretagem (o
0,005% das vendas mais o 1% do day trade), no lugar da regra:

```json
{ "amount": 2.0 }
```

Responde `200` com `{ "year": 2025, "month": 5, "amount": 2.0 }`. Valor em
centavos e não negativo (`422`); ano sem regra: `422 tax_year_not_covered`; mês
fora de 1–12: `404`.

`DELETE` volta o mês para a regra: `204`, ou `404` se não havia valor.

### `GET /api/v1/tax/rules/{year}`

A tabela de regras do ano-calendário, cada número com a fonte
(`{ "value": …, "source": "…" }`, a fonte sem acento): `instruments` (regime,
grupos de compensação, isenção), `pools` (alíquota de cada grupo),
`exemptions` (limite, o que soma, se o day trade soma), `capital_gain_brackets`,
`exchange_darf_code`, `capital_gain_darf_code`, `darf_minimum`, `withholding`
(`common_rate`, `common_dispensed_up_to`, `day_trade_rate`,
`carry_within_year_source`), `late_payment` (o mesmo objeto `rule` do atraso),
`interest_on_equity_rate` e `dividend_withholding` (`null` antes de 2026). Ano
sem regra: `422 tax_year_not_covered`.

### Saldo de antes do Prumo: `/api/v1/tax/carryforward`

O prejuízo a compensar e o imposto abaixo do mínimo ainda não pago, como
estavam em 1º de janeiro de `year` — o primeiro ano que o Prumo apura.

`GET` (sem saldo informado: `informed: false`, zeros e o primeiro ano com
regra):

```json
{
  "taxpayer": { "id": "…", "name": "Eu", "is_self": true },
  "year": 2025,
  "informed": true,
  "covered_years": [2025, 2026],
  "common_loss": 1000.0,
  "day_trade_loss": 0.0,
  "real_estate_fund_loss": 0.0,
  "agribusiness_fund_loss": 0.0,
  "pending_exchange_darf": 0.0,
  "pending_capital_gain_darf": 0.0,
  "abroad_loss": 0.0
}
```

`PUT` troca o saldo inteiro: `year` (com regra) e os sete valores (ausente =
zero), em centavos e não negativos. Responde `200` com o `GET`.
`abroad_loss` é o prejuízo das aplicações no exterior ainda não compensado
(Lei 14.754/2023, art. 9º, § 2º; migração 0049), no mesmo 1º de janeiro.

### IR do exterior (Lei 14.754/2023)

`GET /api/v1/tax/abroad/{year}` (também com o prefixo da carteira e em
`all`, como o resto de `/tax/*`): a apuração anual das aplicações nos EUA do
titular — ações, REITs, ETFs e títulos cotados nos EUA (não na B3). Regra,
fontes e dúvidas em [ir.md](ir.md) § 10. `year` de 2024 (a lei vale desde
1/1/2024) a 2026; fora disso, `422 tax_year_not_covered`.

```json
{
  "taxpayer": { "id": "…", "name": "Eu", "is_self": true },
  "year": 2025,
  "covered_years": [2024, 2025, 2026],
  "since_year": 2024,
  "rules": {
    "rate": 0.15,
    "rate_source": "Lei 14.754/2023, art. 2º, § 1º; IN RFB 2.180/2024, art. 10",
    "items": [{ "text": "Perda compensa com rendimentos do exterior do mesmo ano…", "source": "Lei 14.754/2023, art. 9º; …" }]
  },
  "summary": {
    "gains": 1600.0, "losses": 0.0, "income": 540.0, "carried_in": 0.0,
    "base": 2140.0, "rate": 0.15, "tax_before_credit": 321.0,
    "foreign_tax_paid": 162.0, "credit": 81.0, "tax_due": 240.0, "carried_out": 0.0
  },
  "realizations": [
    { "symbol": "XMPL", "date": "2025-09-15", "kind": "sale", "quantity": 10.0,
      "foreign_proceeds": 1200.0, "currency": "USD",
      "ptax": { "day": "2025-09-15", "buy": 5.49, "sell": 5.5 },
      "proceeds": 6600.0, "cost": 5000.0, "result": 1600.0 }
  ],
  "incomes": [
    { "symbol": "XMPL", "name": "XMPL Inc.", "income": "stock_dividend", "pay_date": "2025-06-14",
      "gross": 540.0, "foreign_tax": 162.0, "credit_limit": 81.0,
      "ptax": { "day": "2025-06-13", "buy": 5.39, "sell": 5.4 } }
  ],
  "assets": [
    { "symbol": "RLTY", "name": "RLTY Inc.", "kind": "reit", "group": "03", "code": "01",
      "country_code": "249", "currency": "USD",
      "previous": { "quantity": 0.0, "cost": 0.0, "foreign_cost": 0.0 },
      "current": { "quantity": 4.0, "cost": 1100.0, "foreign_cost": 200.0 },
      "result": 0.0, "foreign_tax": 0.0, "foreign_tax_deductible": 0.0 }
  ],
  "skipped": [{ "subject": "Bond", "date": null, "reason": "value_only", "amount": null }],
  "notices": ["payment_in_reais"],
  "doubts": ["abroad_codes", "abroad_ptax_previous_day", "abroad_cost_quote", "abroad_average_cost", "abroad_foreign_tax_field"],
  "ptax_through": "2025-10-01"
}
```

- `realizations`: vendas, resgates e amortizações do ano (`kind`: `sale`,
  `redemption`, `amortization`), com o valor em dólar líquido das taxas, a
  PTAX de venda usada (`ptax.day` é o dia da cotação; outro dia = a data não
  teve PTAX) e o valor, o custo médio e o resultado em reais.
- `incomes`: dividendos e juros recebidos no ano (`income`:
  `stock_dividend`, `reit_distribution`, `treasury_interest`), em reais como
  foram lançados, com o retido lá fora, o teto da dedução (15% do bruto) e a
  PTAX de venda e de compra do dia, para conferir.
- `summary`: ganhos, perdas, dividendos e juros, o prejuízo de anos
  anteriores, a base, o imposto de 15%, o imposto pago lá fora, a dedução e o
  imposto devido. `credit` e `tax_due` são `null` quando ficam pendentes (a
  perda come parte dos rendimentos com imposto lá fora, dúvida § 5.20, ou
  retenção restituível sobre juro de Treasury).
- `assets`: os bens para Bens e Direitos no exterior (grupo, código, país 249
  e a situação em 31/12 do ano anterior e do ano pelo custo em reais, com o
  custo em dólar), e o quadro "Aplicação Financeira": `result` ("Rendimento
  ou Perda") e `foreign_tax` com `foreign_tax_deductible` ("Imposto pago no
  Exterior", dúvida § 5.21). `kind`: `stock`, `etf`, `reit`, `treasury` (o
  Treasury pelo CUSIP, [Treasury americano](#treasury-americano): `quantity`
  em lotes de US$ 100 de face).
- `skipped[].reason`: `missing_ptax` (com a `date` que falta),
  `unknown_cost`, `ledger_inconsistent`, `transfer_between_taxpayers`,
  `value_only` (renda fixa internacional por valor), `unclassified_payment`.
- `notices`: `payment_in_reais`, `opening_at_recorded_rate`,
  `adjustment_keeps_cost`, `refundable_withholding`.
- `doubts` (ir.md § 5.16 a 5.22): `abroad_codes`, `abroad_ptax_previous_day`,
  `abroad_cost_quote`, `abroad_average_cost`, `abroad_credit_with_loss`,
  `abroad_foreign_tax_field`, `abroad_accrued_interest` (juros acumulados
  pagos na compra do Treasury ficaram no custo).
- `ptax_through`: o último dia com PTAX guardada (`null` enquanto a série do
  Banco Central não chegou; a tarefa `tax_ptax` busca as séries 1 e 10813 do
  SGS em `api.bcb.gov.br`).
- Os ativos do exterior não aparecem como "não calculado" em `/tax/months` e
  `/tax/irpf/{year}`, e o provento de um deles já removido não entra como
  dividendo brasileiro.

## Alertas

Avisos fora do app, pelo Telegram, num resumo diário (como funciona, como criar
o bot e o que cada tipo avisa: [alertas.md](alertas.md)). Tudo pelo dono. Sem
`TELEGRAM_BOT_TOKEN` no servidor, a funcionalidade está desligada e nada
disto dá erro: `GET /alerts` responde com `telegram.configured: false`.

### `GET /api/v1/alerts`

```json
{
  "telegram": {
    "configured": true,
    "bot_username": "prumo_exemplo_bot",
    "linked": true,
    "linked_at": "2026-11-20T12:00:00Z"
  },
  "send_at": "08:00",
  "hide_values": false,
  "types": [
    { "kind": "income_tomorrow", "enabled": true, "available": true,
      "threshold": null, "default_threshold": null, "unit": null },
    { "kind": "class_drift", "enabled": true, "available": true,
      "threshold": 5.0, "default_threshold": 5.0, "unit": "percentage_points" },
    { "kind": "price_below_ceiling", "enabled": true, "available": true,
      "threshold": null, "default_threshold": null, "unit": null },
    { "kind": "objective_achieved", "enabled": true, "available": true,
      "threshold": null, "default_threshold": null, "unit": null },
    { "kind": "tax_exemption", "enabled": true, "available": true,
      "threshold": 80.0, "default_threshold": 80.0, "unit": "percent_of_limit" },
    { "kind": "health_warning", "enabled": true, "available": true,
      "threshold": null, "default_threshold": null, "unit": null }
  ]
}
```

- `telegram.configured`: o servidor tem o token do bot. `bot_username` (sem o
  `@`) é `null` sem token ou se o Telegram não respondeu.
- `send_at`: `HH:MM`, horário de Brasília. Padrão `08:00`.
- `hide_values`: o resumo vai sem valores em reais, só nomes e percentuais.
- `types`: sempre os seis, nesta ordem. `available: false` é um tipo que o
  servidor não pode apurar agora: hoje, só `tax_exemption`, quando o ano de hoje
  não tem regra de IR cadastrada (vem `enabled: false` e não liga).
  `unit` diz em que o limite é medido: `percentage_points` (p.p. da carteira) ou
  `percent_of_limit` (% do limite mensal); `null` nos que não têm limite.

### `PUT /api/v1/alerts`

Muda o que vier; o que ficar de fora fica como está. Ao menos um campo.

```json
{
  "send_at": "07:30",
  "hide_values": true,
  "types": {
    "class_drift": { "threshold": 7.5 },
    "health_warning": { "enabled": false }
  }
}
```

Devolve o mesmo corpo do `GET`. `422` para: hora fora de `HH:MM` (`00:00` a
`23:59`), tipo desconhecido, tipo sem `enabled` nem `threshold`, limite fora de
0–100 (exclusive o 0, até duas casas), limite num tipo que não tem, ligar um
tipo com `available: false`, campo desconhecido. Ligar um tipo, ou mudar o
limite dele, faz a próxima apuração só guardar o que já vale, sem avisar.

### `POST /api/v1/alerts/telegram`

Gera o código de vinculação (`201`):

```json
{
  "code": "K7M2QX9PTA",
  "command": "/start K7M2QX9PTA",
  "bot_username": "prumo_exemplo_bot",
  "expires_at": "2026-11-25T15:10:00Z"
}
```

A pessoa manda `command` ao bot (ou abre `https://t.me/<bot_username>?start=<code>`).
O código vale 10 minutos e uma vez; um novo invalida o anterior. O servidor lê
a mensagem por `getUpdates` e liga o `chat_id` à pessoa: a tela confere o
estado com `GET /alerts` até `telegram.linked` virar `true`. `422` se o
servidor não tem o token.

### `DELETE /api/v1/alerts/telegram`

Desvincula o chat (`204`, também quando não havia). O mesmo vale se a pessoa
mandar `/stop` ao bot, ou se o Telegram recusar um envio (bot bloqueado).

### `POST /api/v1/alerts/test`

"Enviar teste agora": manda ao chat vinculado uma mensagem curta, sem dado da
carteira, e responde `200` com `{ "sent": true }`.

| Status | Quando |
|---|---|
| `422` | sem token no servidor, ou nenhum chat vinculado |
| `429` (`too_many_requests`) | outro teste há menos de 10 segundos |
| `502` (`telegram_unavailable`) | o Telegram não aceitou a mensagem; o motivo cru vai para o log, não para a resposta |

## Fundamentos

Os indicadores da CVM de cada ativo da carteira: companhias pela DFP e pelo
ITR, FIIs pelos informes mensal e trimestral. Fontes, contas da CVM, fórmulas e
limites em [`fundamentos.md`](fundamentos.md). A tela lê o que a tarefa diária
gravou: nenhuma requisição espera a CVM.

**Medida** (`Figure`): sempre `{ "value": número | null, "gap": motivo | null }`,
exatamente um dos dois. Razões vêm como fração (`0.15` é 15%); valores em reais
(não em milhares). Os motivos (`gap`) e os de ativo sem fundamentos (`reason`)
estão em [`fundamentos.md`](fundamentos.md#motivos-gap).

### `GET /api/v1/fundamentals`

Na ordem da carteira; ativo sem símbolo (renda fixa por valor) fica fora.
Números fictícios:

```json
{
  "assets": [
    {
      "asset_id": "6f1c…",
      "symbol": "WEGE3",
      "kind": "company",
      "company": {
        "cvm_code": 99901,
        "name": "CIA FICTICIA S.A.",
        "template": "commercial",
        "holding": false,
        "judicial_recovery": false,
        "issuer_status": "FASE OPERACIONAL",
        "registration_status": "ATIVO",
        "latest_filing": { "kind": "quarterly", "reference_date": "2026-09-30", "version": 1, "scope": "consolidated", "column": "current" },
        "synced_at": "2026-11-26T15:00:00Z",
        "trailing": {
          "period_start": "2025-10-01",
          "period_end": "2026-09-30",
          "template": "commercial",
          "sources": [
            { "kind": "annual", "reference_date": "2025-12-31", "version": 1, "scope": "consolidated", "column": "current" },
            { "kind": "quarterly", "reference_date": "2026-09-30", "version": 1, "scope": "consolidated", "column": "current" },
            { "kind": "quarterly", "reference_date": "2026-09-30", "version": 1, "scope": "consolidated", "column": "previous" }
          ],
          "revenue": { "value": 1500000000.0, "gap": null },
          "net_income": { "value": 180000000.0, "gap": null },
          "equity": { "value": 1200000000.0, "gap": null },
          "equity_controlling": { "value": 1100000000.0, "gap": null },
          "gross_debt": { "value": 400000000.0, "gap": null },
          "cash": { "value": 100000000.0, "gap": null },
          "net_debt": { "value": 300000000.0, "gap": null },
          "ebit": { "value": 250000000.0, "gap": null },
          "depreciation_amortization": { "value": 50000000.0, "gap": null },
          "ebitda": { "value": 300000000.0, "gap": null },
          "operating_cash_flow": { "value": 200000000.0, "gap": null },
          "roe": { "value": 0.163636, "gap": null },
          "net_margin": { "value": 0.12, "gap": null },
          "ebitda_margin": { "value": 0.2, "gap": null },
          "net_debt_to_ebitda": { "value": 1.0, "gap": null },
          "net_debt_to_equity": { "value": 0.25, "gap": null }
        },
        "years": [
          { "year": 2021, "figures": null },
          { "year": 2022, "figures": { "…": "o mesmo formato de trailing" } }
        ],
        "profitable_years": { "positive": 4, "known": 4, "window": 5, "gap": null },
        "positive_operating_cash_years": { "positive": 4, "known": 4, "window": 5, "gap": null },
        "revenue_cagr": { "value": null, "gap": "insufficient_history" },
        "earnings_cagr": { "value": null, "gap": "insufficient_history" },
        "shares": 1000000000.0,
        "earnings_per_share": { "value": 0.18, "gap": null },
        "book_value_per_share": { "value": 1.1, "gap": null }
      },
      "fund": null,
      "reason": null
    },
    {
      "asset_id": "9a2e…",
      "symbol": "FICT11",
      "kind": "fund",
      "company": null,
      "fund": {
        "cnpj": "00.000.000/0001-91",
        "name": "FUNDO FICTICIO FII",
        "reference_date": "2026-10-01",
        "net_assets": { "value": 1000000000.0, "gap": null },
        "shares": { "value": 10000000.0, "gap": null },
        "nav_per_share": { "value": 100.0, "gap": null },
        "price": 90.0,
        "price_to_book": { "value": 0.9, "gap": null },
        "vacancy": { "value": 0.15, "gap": null },
        "vacancy_reference_date": "2026-09-30",
        "vacancy_skipped": null,
        "total_assets": { "value": 1100000000.0, "gap": null },
        "cash_share": { "value": 0.064, "gap": null },
        "market": {
          "liquidity_30d": { "value": 8400000.0, "gap": null },
          "liquidity_90d": { "value": 7900000.0, "gap": null },
          "dividend_cagr_3y": { "value": 0.052, "gap": null },
          "dividend_cagr_5y": { "value": null, "gap": "insufficient_history" },
          "price_cagr_3y": { "value": -0.018, "gap": null },
          "price_cagr_5y": { "value": 0.012, "gap": null },
          "dividend_yield_12m": { "value": 0.0929, "gap": null },
          "dividends_12m": 8.36
        },
        "synced_at": "2026-11-26T15:00:00Z"
      },
      "reason": null
    },
    { "asset_id": "c3d4…", "symbol": "BOVA11", "kind": "unsupported", "company": null, "fund": null, "reason": "no_cvm_code" }
  ],
  "rates": {
    "cdi_12m": { "percent": 14.2, "net_percent": 12.07, "from": "2025-11-19", "to": "2026-11-18", "source": "bcb_sgs_12" },
    "real_rate": { "percent": 7.12, "base_date": "2026-11-19", "bond": "Tesouro IPCA+ com Juros Semestrais 2037", "bond_symbol": "TD-IPCAJS-20370515", "source": "tesouro_transparente" }
  }
}
```

- FII completo ([fundamentos.md](fundamentos.md#fii-completo-liquidez-crescimento-e-rendimento)):
  `total_assets` e `cash_share` (caixa e aplicações de liquidez sobre o ativo
  total, em fração) vêm do informe mensal; `market` (`null` sem leitura) traz a
  liquidez média diária dos últimos 30 e 90 pregões (em reais por dia), o CAGR
  dos proventos por cota e da cota em 3 e 5 anos e o rendimento de 12 meses (em
  fração), com `dividends_12m` em reais por cota. `rates` são o CDI de 12 meses
  (com o líquido de IR de 15%) e o juro real da NTN-B de referência, as mesmas
  das referências de preço, para a tela pôr ao lado do rendimento (só
  contexto).

- `kind`: `company`, `fund` ou `unsupported` (com `reason`).
- `template`: `commercial`, `bank`, `insurer` ou `unknown`. Em banco e
  seguradora, receita, EBIT, dívida, caixa, EBITDA, margens e caixa operacional
  vêm com `gap: "financial_template"`.
- `holding`: holding de participações (setor de participações no cadastro da
  CVM e a equivalência patrimonial com pelo menos metade do lucro dos 12 meses;
  ver [`resultados.md`](resultados.md#não-se-aplica-holding-banco-e-seguradora)).
  Nela, `net_margin`, `ebitda_margin`, `net_debt_to_ebitda` (dos 12 meses e de
  cada exercício) e `revenue_cagr` vêm com `gap: "holding"`. A tela escreve "não
  se aplica" para `financial_template` e `holding`.
- `trailing`: os últimos 12 meses (exercício + acumulado do ITR − acumulado do
  ano anterior) ou, sem trimestre depois do exercício, o próprio exercício; as
  datas e `sources` dizem qual. `null` sem nenhuma DFP.
- `years`: os cinco exercícios da janela, do mais velho ao mais novo;
  `figures: null` é ano sem balanço.
- `shares`: total de ações (ON + PN) da página do emissor na B3, com as em
  tesouraria; `earnings_per_share` (LPA) e `book_value_per_share` (VPA) usam os
  12 meses de `trailing`.
- `vacancy` e `vacancy_reference_date` do FII vêm da linha trimestral de
  imóveis (a mesma de `GET /funds/{symbol}/properties`). `vacancy_skipped` é a
  data do informe trimestral mais novo quando ele foi deixado de fora (quase
  todos os imóveis com vacância de 100%, erro de preenchimento): `vacancy` é então
  a do último trimestre com número, ou `implausible` se nenhum tem; `null` no
  caso comum.
- `price` e `price_to_book` do FII usam a cotação gravada no Prumo; a tela
  recalcula o P/VP com o preço ao vivo da carteira.
- `synced_at`: a última vez que o Prumo conferiu a CVM com sucesso (empresas:
  os arquivos de DFP; FIIs: o informe mensal).

### `GET /api/v1/funds/{symbol}/properties`

Os imóveis que um FII declara no informe trimestral da CVM, pelo código de
negociação (`KNRI11`, em maiúscula ou minúscula), e a vacância física do fundo
trimestre a trimestre. Serve a seção "Imóveis" da folha do ativo e de qualquer
página de FII: o símbolo não precisa estar em carteira (basta a B3 ou o informe
mensal dizerem qual é o fundo). Símbolo que não tem forma de FII: `404`. Método,
fonte e limites em [`fundamentos.md`](fundamentos.md#imóveis-do-fii). Dados
fictícios:

```json
{
  "symbol": "KNRI11",
  "status": "ok",
  "fund_type": "brick",
  "reference_date": "2026-09-30",
  "newest_reference_date": "2026-09-30",
  "synced_at": "2026-11-28T16:10:00Z",
  "revenue": { "value": 0.9, "gap": null },
  "properties": [
    {
      "kind": "rental",
      "name": "TORRE ALFA",
      "address": "Av. Exemplo, 1000 - São Paulo - SP",
      "state": "SP",
      "area": 12000.0,
      "vacancy": 0.1,
      "delinquency": 0.0,
      "revenue_share": 0.4
    },
    {
      "kind": "land",
      "name": "Terreno",
      "address": "Rua do Terreno, 7",
      "state": null,
      "area": 8000.0,
      "vacancy": null,
      "delinquency": null,
      "revenue_share": null
    }
  ],
  "vacancy_history": [
    { "reference_date": "2026-06-30", "vacancy": { "value": 0.05, "gap": null }, "properties": 4 },
    { "reference_date": "2026-09-30", "vacancy": { "value": 0.041, "gap": null }, "properties": 4 }
  ]
}
```

- `status`: `ok` (o informe mais novo lista imóveis), `no_properties` (o informe
  existe e não lista nenhum), `no_quarterly_report` (o fundo está identificado e
  não está nos informes trimestrais lidos) ou `unknown_fund` (nem a B3 nem o
  informe mensal dizem qual é o fundo do código; as listas vêm vazias).
- `fund_type`: `brick`, `paper`, `hybrid` ou `fund_of_funds`, pelo balanço do
  informe mensal (o `sector` do FII); `null` enquanto o fundo não foi
  classificado. A tela só mostra a seção de fundo de papel ou de fundos quando
  `status` é `ok`.
- `reference_date`: o informe trimestral que `properties` mostra (o mais novo do
  fundo). `newest_reference_date`: o trimestre mais novo que **algum** fundo
  entregou; se for depois de `reference_date`, o informe deste fundo ainda não
  chegou (a tela avisa). `synced_at`: a última conferência de um arquivo de
  imóveis que deu certo.
- `properties`: na ordem do informe (os imóveis das tabelas `imovel`, depois os
  terrenos). `kind`: `rental` (para renda, acabado), `rental_construction`,
  `sale`, `sale_construction`, `land`. `name` e `address` vão **como o fundo
  escreveu** (caixa alta, abreviações; só a tela os deixa legíveis). `state`: a
  sigla da UF **lida do endereço** (a CVM não tem coluna de estado nem de
  cidade), `null` quando o endereço não a diz. `area`: m², só se positiva.
  `vacancy`, `delinquency` e `revenue_share` (frações de 0 a 1) só existem em
  `rental`, e vêm `null` quando o fundo não informou ou informou fora de 0 a 1
  (há vacância negativa no arquivo).
- `revenue`: `Figure` com a soma das `revenue_share` dos imóveis para renda
  acabados, ou o porquê de não dar para usá-las: `not_reported` (o fundo deixa
  tudo em zero: metade dos fundos) ou `implausible` (alguma parte fora de 0 a 1,
  ou soma acima de 1,05). Só com `value` a tela usa a parte da receita.
- `vacancy_history`: a vacância física do fundo (média ponderada pela área dos
  imóveis para renda acabados, a mesma conta de `vacancy` em `GET /fundamentals`)
  em cada trimestre guardado (os dois últimos anos de informe), do mais velho ao
  mais novo; `properties` é quantos imóveis entraram na média. Trimestre sem
  imóvel para renda: `{ "value": null, "gap": "no_rental_property" }`; trimestre
  em que três ou mais imóveis declaram, quase todos (80% ou mais), vacância de
  exatamente 100% (o campo preenchido com "sim"):
  `{ "value": null, "gap": "implausible" }`.

### `GET /api/v1/fundamentals/history?symbol=WEGE3&class=br_stocks`

O histórico ano a ano de **um símbolo** (não de um ativo da carteira: a folha
do ativo e a página de qualquer ativo usam a mesma rota). `class` é
`br_stocks` (padrão) ou `br_reits`; outra classe responde `kind:
"unsupported"`. Símbolo fora de 4 a 12 letras e dígitos: `422`. O balanço é o
que a tarefa dos fundamentos já gravou (as companhias das carteiras e do
universo do mercado; fora delas, `pending`); o preço e os proventos de cada ano são buscados sob
demanda no cache do comparador (uma conferência por símbolo por dia). Método,
fórmulas e limites em
[`fundamentos.md`](fundamentos.md#histórico-ano-a-ano). Números fictícios:

```json
{
  "symbol": "INDU3",
  "kind": "company",
  "company": {
    "cvm_code": 99901,
    "name": "INDUSTRIA FICTICIA S.A.",
    "template": "commercial",
    "holding": false,
    "shares_basis": "current_adjusted_by_splits",
    "current_shares": 100000000,
    "years": [
      { "year": 2013, "figures": null },
      {
        "year": 2024,
        "figures": {
          "period_start": "2024-01-01",
          "period_end": "2024-12-31",
          "source": { "kind": "annual", "reference_date": "2024-12-31", "version": 1, "scope": "consolidated", "column": "current" },
          "template": "commercial",
          "revenue": { "value": 1000000000, "gap": null },
          "net_income": { "value": 135000000, "gap": null },
          "gross_margin": { "value": 0.4, "gap": null },
          "ebit_margin": { "value": 0.2, "gap": null },
          "net_margin": { "value": 0.135, "gap": null },
          "roe": { "value": 0.135, "gap": null },
          "roic": { "value": 0.125, "gap": null },
          "net_debt_to_ebitda": { "value": 0.8, "gap": null },
          "payout": { "value": 0.4, "gap": null },
          "price_date": "2024-12-30",
          "price": { "value": 27, "gap": null },
          "shares": { "value": 10000000, "gap": null },
          "market_cap": { "value": 270000000, "gap": null },
          "price_to_earnings": { "value": 2, "gap": null },
          "price_to_book": { "value": 0.27, "gap": null },
          "dividend_yield": { "value": 0.05, "gap": null },
          "ev_to_ebit": { "value": 2.35, "gap": null }
        }
      }
    ]
  },
  "fund": null,
  "reason": null
}
```

- `kind`: `company`, `fund` ou `unsupported` (com `reason`, os mesmos de
  `GET /fundamentals`).
- `company.years`: todos os exercícios que a CVM tem (DFP de 2010 em diante;
  a de 2010 traz 2009 na comparação), do mais velho ao mais novo, sem pular
  ano: `figures: null` é ano sem balanço entre dois entregues. Razões em fração;
  `net_debt_to_ebitda`, `price_to_earnings` e `ev_to_ebit` em vezes;
  `price_to_book` como razão; valores em reais.
- `roic` vem com `gap: "tax_rate_undefined"` quando a taxa efetiva de IR da
  DRE fica fora de 0 a 100%. `payout` com `not_reported` quando a DVA não
  separa juros sobre capital e dividendos (as duas linhas em zero com lucro).
  Banco e seguradora: as contas que o plano não tem vêm `financial_template`;
  holding: margens, ROIC, dívida ÷ EBITDA e EV/EBIT vêm `holding`.
- Indicadores de mercado: `price` é o fechamento real do último pregão até o
  fim do exercício (`price_date`, até 10 dias antes; senão `no_quote`);
  `shares` são as ações daquele dia pela base `shares_basis` (as de hoje da
  B3 divididas pelos desdobramentos, grupamentos e bonificações depois da
  data); `dividend_yield` usa os proventos por ação com data ex no exercício
  (`insufficient_history` quando o histórico de proventos começa depois do
  início dele).

FII (`class=br_reits`), anos fechados até o ano passado:

```json
{
  "symbol": "FICT11",
  "kind": "fund",
  "company": null,
  "fund": {
    "cnpj": "00.000.000/0001-91",
    "name": "FUNDO FICTICIO FII",
    "years": [
      {
        "year": 2025,
        "nav_reference_date": "2025-12-01",
        "nav_per_share": { "value": 107, "gap": null },
        "price_date": "2025-12-30",
        "price": { "value": 109, "gap": null },
        "price_to_book": { "value": 1.018692, "gap": null },
        "dividends_per_share": { "value": 10.1, "gap": null },
        "dividend_yield": { "value": 0.092661, "gap": null },
        "vacancy_reference_date": "2025-12-31",
        "vacancy": { "value": 0.06, "gap": null }
      }
    ]
  },
  "reason": null
}
```

- `nav_per_share`: patrimônio ÷ cotas do informe mensal mais novo do ano
  (`nav_reference_date`); sem informe guardado do ano, `no_filing`.
- `vacancy`: a vacância física do informe trimestral mais novo do ano; sem
  ele, `no_quarterly_report`.

### `GET /api/v1/fundamentals/holding?symbol=ITSA4`

O desconto de holding de uma ação: o valor de mercado da holding contra a
soma das participações dela em companhias listadas, a diferença e a
composição. Método e limites em
[`fundamentos.md`](fundamentos.md#desconto-de-holding). Números fictícios:

```json
{
  "symbol": "HOLD4",
  "kind": "holding",
  "holding": {
    "name": "HOLDING FICTICIA S.A.",
    "stakes_reference": "2026-12-31",
    "holding_value": 80000000000,
    "stakes_value": 100000000000,
    "discount": 0.2,
    "gap": null,
    "counted": [
      {
        "investee_cnpj": "22222222000122",
        "name": "BANCO FICTICIO S.A.",
        "declared_percent": 37.5,
        "counted_percent": 37.49,
        "common": 4000000000,
        "preferred": 200000,
        "common_ticker": "BFIC3",
        "preferred_ticker": "BFIC4",
        "common_price": 22.5,
        "preferred_price": 25,
        "value": 90000000000,
        "weight": 0.9,
        "via": ["INTERMEDIARIA FICTICIA S.A."],
        "changed_on": "2026-05-19"
      }
    ],
    "outside": [
      { "investee_cnpj": "44444444000144", "name": "SANEAMENTO FICTICIO S.A.", "declared_percent": 13.27, "issue": "not_listed" }
    ]
  },
  "reason": null
}
```

- `kind`: `holding` (a companhia é holding de participações, o mesmo
  `holding` de `GET /fundamentals`), `not_holding` (tem balanço, não é
  holding) ou `unsupported` (com `reason`).
- `discount`: `1 − holding_value ÷ stakes_value`, em fração (positivo: a
  holding vale menos que as participações). `null` com `gap`:
  `no_listed_stakes`, `incomplete_stakes` (alguma participação listada ficou
  fora) ou `no_holding_value`.
- `counted`: as participações listadas que entraram, do maior valor para o
  menor: as ações ON e PN da holding na investida (posição acionária, direto e
  pelas intermediárias de `via`), a cotação de agora de cada código, o valor e
  o peso (fração do total). `declared_percent` e `counted_percent` de 0 a 100.
- `outside[].issue`: `not_listed`, `quantity_not_declared` (a posição
  acionária não traz a holding: abaixo de 5% de cada classe),
  `position_mismatch` (a soma não fecha com o declarado por mais de 0,5
  ponto), `position_unverified`, `class_not_traded` ou `no_quote`.

## Agenda

A linha do tempo dos ativos da carteira: data com e pagamento dos proventos,
provento fora do padrão, resultado entregue à CVM, fato relevante, comunicados e
avisos, dias sem pregão. Fontes (CVM IPE, índice do ITR/DFP, Fundos.NET),
regras e limites em [`agenda.md`](agenda.md). A rota só lê o banco: nenhuma
requisição espera fonte externa.

### `GET /api/v1/agenda?from=AAAA-MM-DD&to=AAAA-MM-DD`

Os eventos de `[from, to]` (os dois inclusive), do dia mais velho ao mais novo
e, no mesmo dia, pela ordem dos tipos abaixo. Sem `from`/`to`: de 30 dias atrás
a 90 dias à frente. `from` depois de `to`, período de mais de 400 dias ou
parâmetro desconhecido: `422`. Só os ativos da pessoa. Números fictícios:

```json
{
  "today": "2026-11-27",
  "from": "2026-11-01",
  "to": "2026-11-30",
  "calendar_until": 2027,
  "updated": { "cvm_documents": "2026-11-27T09:00:00Z", "fund_documents": "2026-11-27T09:05:00Z" },
  "events": [
    {
      "date": "2026-11-20",
      "type": "market_closed",
      "assets": [],
      "income": null, "unusual": null, "document": null,
      "closure": "black_consciousness"
    },
    {
      "date": "2026-11-24",
      "type": "unusual_income",
      "assets": [{ "asset_id": "…", "symbol": "FUND11", "display_name": "Fundo Fictício", "asset_class": "br_reits" }],
      "income": null, "document": null, "closure": null,
      "unusual": {
        "direction": "cut",
        "basis": "similar",
        "kind": "reit_income",
        "per_unit": 0.6,
        "installments": 1,
        "record_date": "2026-11-30",
        "ex_date": "2026-12-01",
        "approved_on": "2026-11-24",
        "pay_dates": ["2026-12-15"],
        "recent": { "usual": 0.8, "change": -0.25, "payments": 12 },
        "long": { "usual": 0.79, "change": -0.2405, "payments": 59 },
        "years": 5
      }
    },
    {
      "date": "2026-11-30",
      "type": "income_record",
      "assets": [{ "asset_id": "…", "symbol": "FUND11", "display_name": "Fundo Fictício", "asset_class": "br_reits" }],
      "unusual": null, "document": null, "closure": null,
      "income": {
        "income_id": "…",
        "kind": "reit_income",
        "record_date": "2026-11-30",
        "ex_date": "2026-12-01",
        "pay_date": "2026-12-15",
        "amount_per_unit": 0.6,
        "quantity": 100.0,
        "gross": 60.0,
        "net": 60.0,
        "state": "upcoming",
        "source": "b3_announcement",
        "unusual": {
          "direction": "cut",
          "basis": "similar",
          "kind": "reit_income",
          "recent": { "usual": 0.8, "change": -0.25, "payments": 12 },
          "long": { "usual": 0.79, "change": -0.2405, "payments": 59 },
          "years": 5
        }
      }
    },
    {
      "date": "2026-11-11",
      "type": "results",
      "assets": [{ "asset_id": "…", "symbol": "FICT3", "display_name": "Cia Fictícia", "asset_class": "br_stocks" }],
      "income": null, "unusual": null, "closure": null,
      "document": {
        "category": "results",
        "source": "cvm_filing",
        "title": null,
        "subject": null,
        "reference_date": "2026-09-30",
        "version": 1,
        "url": "https://www.rad.cvm.gov.br/ENETCONSULTA/frmDownloadDocumento.aspx?CodigoInstituicao=1&NumeroSequencialDocumento=1",
        "filing": "quarterly"
      }
    }
  ]
}
```

- `type`, na ordem do dia: `market_closed` (dia de semana sem pregão na B3),
  `income_record` (data com), `income_payment` (pagamento), `unusual_income`
  (provento anunciado fora do padrão, no dia do anúncio), `results` (resultado
  entregue), `material_fact` (fato relevante), `notice` (comunicado, aviso,
  assembleia, relatório gerencial), `maturity` (vencimento de um título da
  carteira com posição: Treasury americano ou Tesouro Direto). Exatamente um de
  `income`, `unusual`, `document`, `closure`, `maturity` vem preenchido.
- `maturity`: `quantity` (lotes de US$ 100 no Treasury, títulos no Tesouro
  Direto) e, no Treasury, `face_usd` e `principal_usd` (o principal que volta,
  em dólar; no TIPS, com o index ratio mais recente e o piso da face); `null`
  no Tesouro Direto.
- `assets`: os ativos da pessoa que o evento cita (ON e PN da mesma companhia
  recebem o mesmo documento), em ordem de código; vazio em `market_closed`.
- `income`: o provento da Renda (`income_id` é o `IncomeEvent`), com o
  **líquido** dela. `state`: `received`, `upcoming` ou `undated` — o anúncio da
  B3 ainda sem data de pagamento, só com a data com, `pay_date: null`,
  `income_id: null` e o líquido **estimado** pelas cotas do livro no fim da data
  com. `record_date`: a do anúncio no automático; o pregão antes da `ex_date` no
  resto (`null` sem data ex: aí só vem o pagamento). `amount_per_unit` é o bruto
  por cota da época.
- `unusual` (no evento e dentro de `income`): `direction` `increase` ou `cut`;
  `basis` diz contra o quê: `similar` (a média dos pagamentos parecidos do
  mesmo tipo, de metade ao dobro do valor), `regular` (a mediana do tipo: o
  pagamento ocupa o lugar do regular e ficou abaixo de todos; só corte) ou
  `largest` (o maior pagamento do período: aumento extraordinário); `kind` é o
  tipo comparado (`dividend`, `jcp`, `reit_income`) e `null` no aumento
  extraordinário, que compara o total da data com. `recent` é a referência dos
  12 meses antes da data ex e `long` a de até 5 anos, no total (`null` com menos
  de 2 anos de histórico; `years` diz quantos anos entraram, 0 sem ele). `usual`
  é a referência por cota de hoje, `change` é `valor ÷ referência − 1` e
  `payments` quantos pagamentos a formaram — **nunca menos de 2** nos 12 meses
  nem de 3 em 5 anos. No evento, `per_unit` é o valor comparado por cota de
  hoje, bruto (o do tipo, ou o total; as parcelas somadas), e `installments` em
  quantas parcelas a data com paga. Regra, mínimos e limiares (1,25 no FII, 1,5
  no resto) em [`agenda.md`](agenda.md#4-provento-fora-do-padrão).
- `document`: `category` (`material_fact`, `market_notice`,
  `shareholder_notice`, `meeting`, `results`, `management_report`), `source`
  (`cvm_ipe`, `cvm_filing` — ITR/DFP —, `fundos_net`), `title` e `subject`
  como a fonte escreve (podem vir `null`), `url` do original (RAD da CVM ou
  Fundos.NET, sempre `https`; pode faltar no ITR/DFP) e `filing` (`annual` =
  DFP, `quarterly` = ITR) no resultado da companhia.
- `closure`: `new_year`, `carnival`, `good_friday`, `tiradentes`, `labour_day`,
  `corpus_christi`, `independence`, `aparecida`, `all_souls`, `republic`,
  `black_consciousness`, `christmas_eve`, `christmas`, `year_end` (31/12).
- `calendar_until`: o último ano com calendário de pregões; depois dele, nenhum
  `market_closed`.
- `updated.cvm_documents`: a conferência mais recente do IPE (a CVM o atualiza
  uma vez por semana); `updated.fund_documents`: a busca mais velha dos FIIs da
  pessoa no Fundos.NET. `null` antes da primeira.

### `GET /api/v1/agenda/unusual-income`

As datas com **a receber** da pessoa (algum pagamento depois de hoje) que estão
fora do padrão: o selo de "Próximos pagamentos" da Renda. **Um item por ativo e
data ex**, por mais parcelas que a data com pague.

```json
{
  "items": [
    {
      "income_ids": ["…", "…"],
      "installments": 3,
      "asset_id": "…",
      "record_date": "2026-12-05",
      "ex_date": "2026-12-07",
      "per_unit": 1.2384,
      "direction": "increase",
      "basis": "largest",
      "kind": null,
      "recent": { "usual": 0.2, "change": 5.192, "payments": 6 },
      "long": null,
      "years": 0
    }
  ]
}
```

`income_ids` são os `IncomeEvent` a receber dessa data com (um por parcela, de
`GET /income/summary`, `upcoming`); `installments` conta todas as parcelas da
data com, inclusive as já pagas. Os outros campos são os de `unusual` acima.
Lista vazia quando nada está fora do padrão.

## Notícias e número mágico

As manchetes dos papéis da carteira, dos que a pessoa segue e do mercado em geral
(só título, veículo, data, link e a miniatura da capa; nunca o texto da matéria) e os
números de mercado do número mágico de um FII. As rotas só leem o
banco: nenhuma requisição espera fonte externa. Fontes, frequência, regra de ligar a
manchete ao ativo, regra do mercado, capas e limites em
[`agenda.md`](agenda.md#8-notícias); a conta do
número mágico em [`projecao.md`](projecao.md#número-mágico-de-fii).

### `GET /api/v1/news?list=holdings|follows|market&symbol=PETR4&per_symbol=2&days=30&limit=100`

As manchetes, da mais nova para a mais velha (`published_at desc, item_id`).

| Parâmetro | O que é |
|---|---|
| `list` | de quem são as manchetes; sem ele, `holdings` |
| `symbol` | um ticker qualquer da B3 (4 a 12 letras e dígitos, sem `.SA`), esteja ou não na carteira, no lugar de uma lista. Com `list` junto: `422` |
| `per_symbol` | 1 a 10: no máximo tantas manchetes por papel. Da mais nova para a mais velha, a manchete entra se nenhum papel dela já tem esse tanto. Sem ele, sem limite |
| `days` | 1 a 90, padrão 30 |
| `limit` | 1 a 200, padrão 100 |

| `list` | As manchetes | `symbols` de cada uma |
|---|---|---|
| `holdings` | as que citam os papéis da B3 da carteira do prefixo (sem prefixo, a carteira 1; em "Todas", os de todas) | os da carteira que ela cita |
| `follows` | as que citam os papéis da B3 que a pessoa segue e não tem na carteira do prefixo | os seguidos que ela cita |
| `market` | as do mercado em geral (Bolsa, juros, câmbio, economia, empresas e fundos), dos portais; uma por história, mesmo que cinco portais a contem | os que o título cita pelo código e que têm página do ativo (ações, units e FIIs do Rastreador); pode vir vazio |

Parâmetro fora disso ou desconhecido: `422`. A mesma matéria que cita dois
tickers da consulta vem numa linha só, com os dois em `symbols`. Fictício:

```json
{
  "days": 30,
  "updated": "2026-11-30T12:00:00Z",
  "total": 12,
  "by_symbol": [{ "symbol": "FICT3", "count": 9 }, { "symbol": "FUND11", "count": 3 }],
  "uncovered": ["XYZ"],
  "items": [
    {
      "published_at": "2026-11-30T09:15:00Z",
      "title": "Cia Fictícia (FICT3) divulga resultado do trimestre",
      "outlet": "Veículo Fictício",
      "url": "https://veiculo.example/mercados/cia-ficticia-resultado",
      "symbols": ["FICT3"],
      "cover": {
        "url": "/api/v1/news/covers/3f2c0a4e-6f0b-4f0e-9d51-0c5f3a1b7e21",
        "thumb_url": "/api/v1/news/covers/3f2c0a4e-6f0b-4f0e-9d51-0c5f3a1b7e21?size=thumb",
        "width": 640,
        "height": 360
      }
    }
  ]
}
```

`updated` é a busca mais velha entre os tickers da consulta (`null` se nenhuma foi
conferida); em `market`, a última leitura de um portal. `outlet` pode ser `null`.
`url` é sempre `https://`: a matéria no portal, quando o Prumo a conhece; senão, o
link do agregador. `cover` é `null` quando não há capa: o portal não mandou, a matéria
só veio pelo agregador, ainda está na fila ou já passou do prazo de guarda. `width` e
`height` são os da maior.

`uncovered`: em `holdings` e `follows`, os papéis da lista que nenhuma fonte de
notícia cobre, que são os de fora da B3 (EUA e criptomoedas). O Tesouro e o ativo
cadastrado à mão não entram, porque não têm código. Com `symbol` ou `market`, vazio.

`total` e `by_symbol` contam a janela inteira (`days`), antes do `limit`, e não
mudam com a ordem: `total` são as manchetes (a matéria de dois tickers conta
uma vez); `by_symbol`, quantas citam cada ticker, da mais citada (empate pelo
ticker). Também não mudam com `per_symbol`. Em `market`, `total` são as histórias e
`by_symbol` vem vazio.

`sort` e `direction` ([Ordenar no servidor](#ordenar-no-servidor)) ordenam a
janela inteira, já com a mesma matéria numa linha só, e o `limit` corta depois
(conta manchetes). Sem `sort`, como sempre: o `limit` conta as linhas por
ticker antes de juntar.

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `published_at` | `published_at` | `desc` |
| `title` | `title` (texto) | `asc` |
| `outlet` | `outlet` (texto; sem veículo no fim) | `asc` |

Empate: a ordem de sem `sort`.

### `GET /api/v1/news/covers/{id}?size=thumb`

A capa de uma notícia: `image/jpeg` escrito pelo Prumo, com 640 px de largura no
máximo e a proporção original; com `size=thumb`, a mesma imagem com 240 px. Outro
`size`: `422`. `404` (`no-store`) quando não há, ou quando o prazo de guarda passou.
O endereço de uma capa nunca muda de imagem: `Cache-Control: private, max-age=2592000,
immutable`. Os cabeçalhos são os dos logos (`Content-Security-Policy` que proíbe tudo,
com `sandbox`, `nosniff`, `Cross-Origin-Resource-Policy: same-origin`).

### `GET /api/v1/fii/magic-number?symbol=MXRF11`

O que a conta do número mágico precisa: a última cotação guardada, o último
rendimento por cota do histórico de proventos (bruto, em reais, da data ex mais
recente) e as cotas da pessoa. `symbol` é obrigatório (mesma regra acima); qualquer
ticker da B3 serve. Sem cotação ou histórico guardados os campos vêm `null`
(a tela deixa digitar). A conta (`⌈preço ÷ rendimento⌉`) é do navegador. Fictício:

```json
{
  "symbol": "FUND11",
  "price": 98.5,
  "price_at": "2026-11-30T17:00:00Z",
  "last_yield": 0.85,
  "last_yield_ex_date": "2026-11-28",
  "owned": 37
}
```

`owned` é `null` quando o ativo não está na carteira (a do prefixo; em "Todas",
a soma das carteiras); `price` e `last_yield` só vêm em reais (`null` para outra
moeda).

## Fundamentos dos EUA

As ações (`intl_stocks`) e os REITs (`us_reits`) negociados nos EUA, pela SEC
(EDGAR). Fontes, contas, fórmulas e limites em
[`fundamentos.md`](fundamentos.md#eua-ações-e-reits-pela-sec). Nada aqui chama
a SEC: a tarefa lê em segundo plano (com `SEC_USER_AGENT`); abrir a página, o
histórico ou o comparador de um papel dos EUA **pede** a leitura dele
(`sec_requests`), que sai em até um minuto. Até lá, `reason: "pending"`.

Os mesmos formatos da B3, com três diferenças:

- **`company.cvm_code` é `null`** (o CIK vem em `us.cik`) em `GET /fundamentals`,
  `GET /market/assets/{symbol}/fundamentals` e `GET /fundamentals/history`.
- **Os valores em dinheiro vêm na moeda do balanço** (`us.currency`, quase
  sempre `USD`; `currency` no histórico e nos resultados). Razões e múltiplos
  não têm moeda.
- **`us`**: o que só a SEC dá, ao lado de `company` (abaixo). `null` na B3.

Motivos novos: `gap` `share_classes`, `foreign_issuer`, `not_computable`;
`reason` `sec_disabled` (sem `SEC_USER_AGENT`) e `not_in_sec`.

### `GET /api/v1/market/assets/{symbol}/fundamentals?class=intl_stocks`

Com `class` `intl_stocks` ou `us_reits`, o símbolo americano (`AAPL`, `O`,
`BRK-B`, `BRK.B`; 1 a 12 letras, dígitos, ponto ou hífen, começando por letra;
outro: `404`). `{ asset, rates }` como na B3; `asset.kind` `company` (com `us`)
ou `unsupported` (`pending`, `sec_disabled`, `not_in_sec`).

```json
"us": {
  "cik": 1, "currency": "USD", "reit": false, "sic": "3571",
  "sic_description": "Electronic Computers", "annual_form": "10-K", "foreign": false,
  "latest": { "form": "10-Q", "period_end": "2026-09-26", "filed": "2026-10-30" },
  "synced_at": "2026-12-01T15:00:00Z", "stale": false, "disabled_reason": null,
  "shares": { "reported": 100, "reported_on": "2026-02-10",
              "source": "dei:EntityCommonStockSharesOutstanding", "current": 100,
              "other_classes": [], "gap": null },
  "trailing": {
    "period_start": "2025-01-01", "period_end": "2025-12-31",
    "operating_cash_flow": { "value": 1100, "gap": null },
    "capex": { "value": 350, "gap": null },
    "free_cash_flow": { "value": 750, "gap": null },
    "dividends_paid": { "value": 300, "gap": null },
    "buybacks": { "value": 200, "gap": null },
    "stock_issued": 0, "stock_issued_reported": false,
    "net_buyback": { "value": 200, "gap": null },
    "diluted_eps": { "value": null, "gap": "not_reported" },
    "diluted_shares": { "value": null, "gap": "not_reported" },
    "ffo": null
  },
  "annual_diluted_eps": { "value": 7.4, "gap": null },
  "market": {
    "price": 150, "price_currency": "USD",
    "market_cap": { "value": 15000, "gap": null },
    "market_cap_brl": { "value": 82500, "gap": null },
    "price_to_earnings": { "value": 20, "gap": null },
    "price_to_book": { "value": 3, "gap": null },
    "ev_to_ebit": { "value": 15.2, "gap": null },
    "dividend_yield": { "value": 0.02, "gap": null },
    "shareholder_yield": { "value": 0.033333, "gap": null },
    "buyback_yield": { "value": 0.013333, "gap": null },
    "fcf_yield": { "value": 0.05, "gap": null },
    "price_to_ffo": { "value": null, "gap": "not_reported" }
  },
  "usd_brl": { "rate": 5.5, "as_of": "2026-12-01T20:00:00Z" },
  "properties": null
}
```

- `trailing` são os 12 meses de `company.trailing` (os quatro trimestres mais
  novos, ou o último exercício); `trailing.diluted_eps` só sai quando os 12
  meses são o exercício. `annual_diluted_eps` é o LPA diluído reportado no
  último 10-K.
- `stock_issued_reported: false`: a empresa não declarou emissão no período, e a
  recompra líquida é a bruta.
- REIT: `trailing.ffo` = `{ net_income, depreciation, impairment,
  impairment_reported, gains, gains_reported, value, per_share,
  dividends_to_ffo, affo, reported }` (`affo` sempre `not_computable`;
  `reported`: o FFO declarado numa extensão própria do XBRL, ou `null`), e
  `market.price_to_ffo`. `properties`: `{ count, as_of }` dos imóveis
  declarados.
- `shares.gap` `share_classes` (com `other_classes`) ou `foreign_issuer`: o
  valor de mercado, os múltiplos e os yields sem número.
- `stale: true`: a última leitura da SEC falhou e os números são os de
  `synced_at`; `disabled_reason`: a leitura está desligada agora.

### `GET /api/v1/market/us/{symbol}`

O cabeçalho da página de um papel dos EUA (`#/mercado/ativo/AAPL`); pede a
leitura da SEC. `404` sem cotação nem dado da SEC.

```json
{ "symbol": "XREIT", "name": "Exemplo Imoveis Trust", "class": "us_reits",
  "sic_description": "Real Estate Investment Trusts", "reason": null,
  "asset_id": null,
  "now": { "price": 54, "currency": "USD", "as_of": "2026-12-01T20:00:00Z",
           "previous_close": 53, "previous_date": "2026-11-30", "day_change": 0.018868 },
  "usd_brl": { "rate": 5.5, "as_of": "2026-12-01T20:00:00Z" } }
```

`class` é a do ativo na carteira da pessoa; fora dela, `us_reits` pelo SIC 6798,
senão `intl_stocks`. `reason` é o estado da SEC (`pending`, `sec_disabled`,
`not_in_sec`; `null` com os fundamentos prontos). `now` vem da cotação guardada
ou, fora da carteira, do provedor na hora (sem gravar); `day_change` é sobre o
último fechamento guardado antes do dia da cotação.

### Nas outras rotas

- `GET /fundamentals` (a carteira): os papéis dos EUA vêm como `company` com
  `us`, em vez de `not_listed_on_b3`.
- `GET /fundamentals/history?symbol=AAPL&class=intl_stocks` (ou `us_reits`):
  `company` com `cvm_code: null`, `currency`, `reit` e `shares_basis:
  "cover_of_each_year"` (as ações da capa do 10-K de cada ano); cada ano ganha
  `us: { free_cash_flow, net_buyback, dividends_paid, diluted_eps, ffo,
  ffo_per_share, dividends_to_ffo, price_to_ffo }` (`null` na B3).
- `GET /results`: os papéis dos EUA da carteira entram como `company`, com os
  trimestres da SEC (`method` `reported` no trimestre que o 10-Q traz;
  `annual_less_nine_months` no 4º) e `currency: "USD"`. Na B3, `currency:
  "BRL"`.
- `GET /compare`: os papéis dos EUA recebem os fundamentos da SEC, em dólar como
  a cotação (`price_to_earnings` e `price_to_book` dividem dólar por dólar).
  Motivos novos: `share_classes`, `foreign_issuer`, `sec_disabled`,
  `not_in_sec` e `gaap_book_value` (o P/VP do REIT dos EUA não fica ao lado do
  FII: patrimônio a custo histórico). O papel dos EUA comparado fora da carteira
  fica `pending` (a leitura foi pedida), não `not_tracked`.
- Respostas automáticas: fontes `sec_annual`, `sec_registry`, `sec_filing`,
  `us_trading`; unidade `usd`; motivos `sec_disabled`, `no_sec_data`,
  `no_founding_data_us`, `no_control_data_us`, `no_occupancy_data`,
  `gaap_book_value`, `no_us_universe` (ver
  [respostas-automaticas.md](respostas-automaticas.md#eua-a-sec)).

## Resultados

Os resultados trimestrais das empresas da carteira e a série mensal dos FIIs,
dos mesmos arquivos da CVM que os fundamentos já leem (nenhuma fonte nova).
Método, contas, a variação com prejuízo e os limites em
[`resultados.md`](resultados.md). Medidas como nos fundamentos
(`{ value, gap }`).

### `GET /api/v1/results`

Ações Nacionais e FIIs da carteira (e o motivo dos que não têm dado), na
ordem da carteira. Números fictícios:

```json
{
  "assets": [
    {
      "asset_id": "6f1c…",
      "symbol": "UMUM3",
      "weight": 0.133333,
      "kind": "company",
      "company": {
        "name": "INDUSTRIA FICTICIA S.A.",
        "template": "commercial",
        "holding": false,
        "top_line": "revenue",
        "synced_at": "2026-11-26T15:00:00Z",
        "quarters": [
          {
            "fiscal_quarter": 3,
            "period_start": "2026-07-01",
            "period_end": "2026-09-30",
            "method": "year_to_date_difference",
            "top_line": { "value": 1500000.0, "gap": null },
            "net_income": { "value": 150000.0, "gap": null },
            "net_margin": { "value": 0.1, "gap": null },
            "source": { "kind": "quarterly", "reference_date": "2026-09-30", "version": 1, "scope": "consolidated", "column": "current" },
            "received_on": "2026-11-09"
          }
        ],
        "year_ago": {
          "period_end": "2025-09-30",
          "top_line": { "kind": "percent", "value": 0.25, "gap": null },
          "net_income": { "kind": "left_loss", "value": null, "gap": null },
          "net_margin_points": { "value": 0.012, "gap": null }
        },
        "previous_quarter": null
      },
      "fund": null,
      "reason": null
    },
    {
      "asset_id": "9a2e…",
      "symbol": "FICT11",
      "weight": 0.6,
      "kind": "fund",
      "company": null,
      "fund": {
        "name": "FUNDO FICTICIO FII",
        "synced_at": "2026-11-26T15:00:00Z",
        "months": [
          { "reference_date": "2026-10-01", "nav_per_share": { "value": 99.0, "gap": null }, "dividend_yield": { "value": 0.0069, "gap": null } }
        ]
      },
      "reason": null
    },
    { "asset_id": "c3d4…", "symbol": "ETFX11", "weight": 0.0, "kind": "unsupported", "company": null, "fund": null, "reason": "no_cvm_code" }
  ]
}
```

- `weight`: o peso do ativo no valor total da carteira (fração, seis casas);
  `null` com a carteira zerada. É o tamanho da bolha.
- `top_line`: o que a linha de cima é — `revenue` (receita líquida, DRE 3.01),
  `intermediation_result` (banco: resultado bruto da intermediação, 3.03),
  `insurance_result` (seguradora: resultado bruto, 3.03) ou `unknown`.
- `quarters`: até oito, do mais velho ao mais novo. `fiscal_quarter` é o
  trimestre dentro do exercício; `method`: `first_quarter` (o acumulado de 3
  meses), `year_to_date_difference` (acumulado − o do trimestre anterior) ou
  `annual_less_nine_months` (DFP − nove meses do ITR). `net_income` é o lucro
  dos controladores; `net_margin` vem com `holding` na holding e
  `financial_template` em banco e seguradora. `source` é o documento que fecha o
  trimestre e `received_on` quando a CVM o recebeu (`null` quando o acumulado
  veio da coluna de comparação de um documento posterior).
- `year_ago` / `previous_quarter`: o trimestre mais novo contra o mesmo do ano
  anterior e contra o imediatamente anterior; `null` sem o trimestre comparado.
  Cada variação tem `kind`: `percent` (com `value`, fração, só com a base
  positiva), `left_loss`, `entered_loss`, `smaller_loss`, `larger_loss`,
  `unchanged`, `no_base` (a base é zero) ou `missing` (com `gap`). Prejuízo numa
  das pontas **nunca** vira percentual. `net_margin_points` é a diferença das
  margens em fração (`0.012` = 1,2 ponto).
- `months` do FII: até doze, do mais velho ao mais novo, do informe mensal:
  `nav_per_share` (patrimônio ÷ cotas) e `dividend_yield` (o rendimento do mês
  sobre o valor patrimonial, como o fundo informou; negativo ou acima de 10% vem
  com `gap: "implausible"`). O informe mensal não traz o resultado do fundo nem
  o rendimento em reais (ver `resultados.md`).
- `kind: "unsupported"` com `reason`, como nos fundamentos (`pending` enquanto
  a primeira busca não terminou).

## Logos dos ativos

Cada ativo da B3 e dos EUA mostra o logo da empresa ou do fundo. O navegador
**nunca** fala com a fonte: o servidor busca o logo uma vez, confere (o SVG da
brapi é saneado; o PNG dos EUA é validado), guarda no banco e o serve do próprio
domínio do Prumo. Fontes: a brapi (`icons.brapi.dev`) para a B3 e a Financial
Modeling Prep (`images.financialmodelingprep.com`) para os EUA. Como funciona,
quais símbolos são buscados (o universo do mercado, os seguidos, a lista de
estudo e a carteira), a escolha de segurança e as licenças: [icones.md](icones.md).

Sem `BRAPI_TOKEN` no servidor, a busca da B3 está desligada (a dos EUA não pede
chave): o que já estiver guardado continua sendo servido e nada disto dá erro. As duas rotas pedem a mesma
autenticação do resto da API e **não** passam pela regra `Cache-Control:
no-store` (o logo tem o próprio cache).

### `GET /api/v1/icons`

Quais símbolos têm logo guardado, sem os bytes. A tela faz esta consulta uma vez
e só pede a imagem do que está na lista (em vez de bater em 404 a cada linha).

```json
{ "icons": [
  { "symbol": "ITSA4", "version": "6ae93b13c1d04f5e9a1b7c2d3e4f5a6b", "fit": "bleed", "plate": null },
  { "symbol": "XMPL", "version": "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e", "fit": "inset", "plate": "light" }
] }
```

`version` é o `ETag` do logo (sem aspas): a tela o põe na URL como `?v=` e o
navegador busca a imagem de novo quando o logo muda. `Cache-Control: no-store`.

`fit` e `plate` dizem como a tela encaixa o logo no círculo, decididos pelo
servidor **ao guardar** o logo (gravados junto, não recalculados a cada
pedido):

- `fit: "bleed"`: o logo tem fundo próprio e cobre o círculo inteiro. É o SVG
  cujo primeiro elemento que pinta cobre a `viewBox`, e o PNG com os quatro
  cantos opacos. `plate` é `null`.
- `fit: "inset"`: o logo é transparente e pousa numa placa, com margem.
  `plate` diz qual: `light` (marca escura: placa clara) ou `dark` (marca clara:
  placa escura), pela luminância média dos pixels opacos do PNG (no SVG, a das
  cores de preenchimento). A conta está em [icones.md](icones.md).

Logo guardado antes desta versão ganha os dois na primeira volta da tarefa
dos logos; até lá vem `fit: "bleed"` e `plate: null` no SVG, e `fit: "inset"`
e `plate: "light"` no PNG.

### `GET /api/v1/icons/{symbol}`

O logo do símbolo (`ITSA4`, `KNRI11`, `AAPL`, `BRK-B`; maiúsculas ou
minúsculas, até 16 letras, dígitos, ponto e hífen, começando por letra ou
dígito), do cache do banco. A chave do Tesouro (`TD-…`) e cripto de verdade não
têm logo: a tela usa o ícone próprio ou as iniciais.

| Status | Quando |
|---|---|
| `200` | há logo: corpo `image/svg+xml` já saneado (B3) ou `image/png` validado (EUA); o `Content-Type` é o guardado |
| `304` | o `If-None-Match` cobre o `ETag` (aceita `*`, lista e `W/"…"`) |
| `404` | sem logo guardado, símbolo inválido ou logo recusado no saneamento; `Cache-Control: no-store` (ele pode chegar a qualquer momento) |
| `401` | sem credencial |

Cabeçalhos do `200` e do `304`:

| Cabeçalho | Valor |
|---|---|
| `ETag` | `"<md5 dos bytes>"` |
| `Cache-Control` | `private, max-age=86400` |
| `Content-Security-Policy` | `default-src 'none'; style-src 'unsafe-inline'; sandbox` |
| `X-Content-Type-Options` | `nosniff` |
| `Content-Disposition` | `inline` |
| `Cross-Origin-Resource-Policy` | `same-origin` |

A CSP da página (`img-src 'self' data:`) não muda: a imagem é do mesmo domínio.

## Operacional (porta interna 9090)

`GET /healthz` (processo de pé), `GET /readyz` (`select 1` no Postgres),
`GET /metrics` (Prometheus). Na porta pública (8080) as três respondem 404.

## Comparador

Compara até 5 ativos lado a lado. A escolha é uma lista separada por vírgula:
`PETR4` (o ativo da carteira, ou o palpite do ticker digitado na mão), ou
`KNRI11:br_reits`, `AAPL:intl_stocks`, `AAPL34:intl_stocks:b3` (classe escrita;
`:b3` para BDR/ETF numa classe de fora da B3). Renda fixa e Tesouro dão `422`,
assim como lista vazia, mais de 5 itens e símbolo ou classe inválidos. Método,
fontes e limites em `docs/comparador.md`.

### `GET /api/v1/compare?assets=PETR4,KNRI11:br_reits`

Resposta: `{ as_of, assets, rows, rates }`.

- `assets[]`: `key` (a escolha como veio), `symbol`, `name`, `asset_class`,
  `in_portfolio`, `family` (`company`, `fund`, `other`), `currency`, `price`.
- `rows[]`: `id` (`price`, `return_12m`, `dividend_yield_12m`, `price_to_book`,
  `segment`, `price_to_earnings`, `roe`, `net_margin`, `ebitda_margin`,
  `net_debt_to_ebitda`, `net_debt_to_equity`, `revenue_cagr`, `earnings_cagr`,
  `earnings_per_share`, `book_value_per_share`, `market_cap`, `nav_per_share`,
  `vacancy`, `net_assets`, `cash_share`, `liquidity_30d`, `liquidity_90d`,
  `dividend_cagr_3y`, `dividend_cagr_5y`, `price_cagr_3y`, `price_cagr_5y`),
  `group` (`general`, `company`, `fund`), `unit`
  (`multiple`, `percent` já em %, `money`, `money_compact`, `text`),
  `direction` (`higher`, `lower`, `none`: de que lado fica o destaque) e `cells`,
  uma por ativo na ordem de `assets`.
- célula: `value`, `text` (setor ou tipo), `reason` (por que não há número:
  `not_applicable`, `not_tracked`, `no_price`, `no_price_history`,
  `short_history`, `no_dividend_history`, `no_sector`, `no_sector_source`, os
  motivos de `GET /fundamentals`, inclusive `holding`) e `mark` (`max`/`min`: o extremo da linha **entre
  ativos do mesmo tipo**, só com 2 ou mais valores; empate marca todos).
- Linha em que nenhum ativo se aplica não vem.
- `rates`: `{ cdi_12m, real_rate }`, o mesmo formato de `GET /fundamentals`: o
  CDI de 12 meses (com o líquido de IR) e o juro real, que a tela põe ao lado do
  rendimento de 12 meses, sem destaque.

Preço e proventos do ativo de fora da carteira são buscados na hora (no máximo
uma conferência por símbolo por dia). Fundamentos só vêm se já estiverem no
banco: o comparador nunca dispara a busca da CVM.

### `GET /api/v1/compare/returns?assets=…&period=12m&total_return=false&align_start=false&portfolio=true&benchmarks=cdi,ibov`

`period`: `1m`, `3m`, `6m`, `ytd`, `12m` (padrão), `3y`, `5y`, `max`.
`benchmarks`: `cdi`, `ibov` (vazio = nenhum). Resposta: `{ period, total_return,
align_start, from, to, dates, series }`. `series[]`: `key`, `kind` (`asset`,
`portfolio`, `index`), `name`, `values` (retorno acumulado em %, uma por data de
`dates`; `null` antes de a curva existir), `return_percent`, `starts_on`,
`reason` (`no_price_history`, `no_series`, `no_index_data`), `includes_income`,
`converted_to_brl`. Cada curva abre em 0% na data base; `align_start` parte da
data em que todas existem.

## Mercado

O universo de ações (inclui units) e FIIs negociados na B3 nos últimos
pregões, fora da carteira: o rastreador por critérios da pessoa, a página de
qualquer ativo, os seguidos e os filtros guardados. Nada aqui entra no aporte
nem no patrimônio. Método, fontes, fórmulas e limites em
[`mercado.md`](mercado.md). Tudo sai do que a tarefa guardou: nenhuma
requisição espera a B3 ou a CVM.

**Linha do mercado** (`MarketRow`): `symbol`, `kind` (`stock`, `unit`, `fund`),
`name` (nome de pregão da B3, ou o nome curto da série), `issuer`, `sector`,
`subsector`, `segment` (ação: setor, subsetor e segmento da B3; FII: o tipo pelo
balanço em `sector` e o segmento declarado em `segment`), `price` (fechamento do
lote padrão, por unidade), `price_date`, `liquidity` (média diária de
`sessions` pregões), `sessions`, `values` e `gaps`, `judicial_recovery`,
`followed`, `in_portfolio`, `seal`, `return_dates`, `is_benchmark` e `stale_price`. `values` traz o
número de cada indicador que existe para o papel; `gaps`, o motivo de cada um
que não existe — nunca os dois, nunca zero no lugar. Indicadores: `price`,
`liquidity`, `price_to_earnings`, `price_to_book`, `dividend_yield`, `roe`,
`net_margin`, `ebitda_margin`, `net_debt_to_ebitda`, `net_debt_to_equity`,
`revenue_cagr`, `earnings_cagr`, `market_cap` (ações); `price`, `liquidity`,
`price_to_book`, `dividend_yield`, `vacancy`, `net_assets` (FIIs); e, só no
Rastreador, nas duas tabelas, o **retorno no período** do pedido:
`price_return` (pelo preço), `total_return` (com os proventos reinvestidos) e
`excess_return` (`total_return` menos o do benchmark). Razões e retornos em
fração (`0.05` é 5%); o `excess_return` também, em pontos percentuais
(`0.04` é 4 p.p. acima). Motivos: os de `GET /fundamentals` (`gap` e
`reason`) mais `unit` (P/L, P/VP e valor de mercado de uma unit),
`no_dividend_data` (página do emissor na B3 ainda não lida), `no_trades`,
`no_price`, `no_shares`, `non_positive_base` (prejuízo ou patrimônio ≤ 0 no P/L
e no P/VP); nos retornos, os de [mercado.md](mercado.md#sem-número-os-motivos)
(`listed_after_base_date`, `no_trade_near_base_date`, `history_pending`,
`no_dividend_data`, `unadjusted_corporate_event`, `session_unavailable`) e,
só no `excess_return`,
`benchmark_unavailable` (o benchmark da classe sem número); papel sem retorno
total leva o motivo dele também no `excess_return`.

- `seal`: o Selo Prumo da linha, `{ level, reason, counts, states }`
  ([Selo Prumo](#selo-prumo)); `null` fora do Rastreador.
- `return_dates`: `{ base, end }`, os pregões efetivos da conta (o
  fechamento-base e o do fim), para dizer quando a linha foge da janela comum
  (`period.base_session` e `period.end_date`); `null` sem a base ou o fim (o
  motivo vai em `gaps`) e fora do Rastreador.
- `is_benchmark`: o papel é um dos benchmarks do pedido. Sem faixa no
  `excess_return`, ele fica na lista (com `excess_return` 0 quando é o único);
  com faixa no `excess_return` (`min` ou `max`), ele **sai do resultado**,
  antes da contagem (`total`) e da página: a diferença dele para si mesmo é 0
  e não responde "quem ficou acima (ou abaixo) dele". `false` fora do
  Rastreador.
- `stale_price`: `true` quando o fechamento (`price_date`) ficou mais de 5
  pregões atrás do pregão da tabela (`as_of` da resposta), contados pelo
  calendário de pregões da B3 (feriado e fim de semana não contam; 5 pregões
  atrás ainda é `false`). O preço e os indicadores que usam o preço são desse
  fechamento. `false` fora do Rastreador.

### `POST /api/v1/market/screen`

Corpo: `{ "criteria": Criteria, "page": 1, "page_size": 500 }` (página de 1 a
500 linhas; padrão 500). `Criteria`:

```json
{
  "universe": "stocks",
  "period": "ytd",
  "benchmark": "IBOV",
  "ranges": { "dividend_yield": { "min": 0.06 }, "liquidity": { "min": 1000000 },
              "excess_return": { "min": 0 } },
  "include_missing": ["dividend_yield"],
  "sectors": ["Utilidade Pública"],
  "segments": [],
  "exclude_judicial_recovery": false,
  "sort": "excess_return",
  "direction": "desc"
}
```

- `universe`: `stocks` ou `funds`. Faixa com indicador de outra tabela, faixa
  invertida (`min > max`), lista com mais de 60 itens ou texto com mais de 120
  caracteres: `422`.
- `period`: `ytd` (no ano) ou `12m` (padrão): o período de `price_return`,
  `total_return` e `excess_return`. Outro valor: `422 validation_failed`.
- `benchmark` **ou** `beat`, nunca os dois (`422 validation_failed`): contra o
  que o `excess_return` mede.
  - `benchmark`: um só. Um índice da B3 pelo código ou nome, sem caixa
    (`IBOV`/`Ibovespa`, `IFIX`, `SMLL`/`Small Cap`, `IDIV`, `IBXX`/`IBrX-100`),
    o `CDI`, ou o ticker de uma ação, unit, FII ou ETF da B3 (`ITUB4`,
    `BOVA11`, `IVVB11`): o retorno total dele no mesmo período e na mesma
    janela.
  - `beat`: de 1 a 6, sem repetir (o mesmo índice por dois nomes conta como
    repetido). O `excess_return` mede contra o **maior** retorno total entre
    eles: `excess_return` `min: 0` traz quem ficou acima de todos.
  - Sem os dois: o padrão da classe, `IBOV` nas ações e units, `IFIX` nos
    FIIs.
  - Escolhido e sem número: `422` com o código e o motivo em campos próprios
    (`benchmark_unknown`, `benchmark_without_return`, `benchmark_unavailable`;
    [Erros](#erros)), nunca uma lista vazia no lugar. O **padrão sem número
    não recusa**: a tabela vem, o benchmark em `benchmarks` com
    `total_return: null` e o `gap`, e o `excess_return` de toda linha sem
    número (`benchmark_unavailable`); a faixa do `excess_return` fica sem
    ninguém, a menos que ele esteja em `include_missing`.
  - Exemplo, os bancos que no ano ficaram acima do Itaú:
    `{ "universe": "stocks", "period": "ytd", "sectors": ["Financeiro"],
    "benchmark": "ITUB4", "ranges": { "excess_return": { "min": 0 } } }`.
    A ITUB4 não vem na resposta nem conta no `total`: com faixa no
    `excess_return` (`min` ou `max`), todo benchmark que é papel sai do
    resultado. Sem essa faixa (ou com ela vazia), ele vem na lista com
    `is_benchmark: true`. O índice e o CDI não são linha da tabela.
- Sem número, o papel **sai** de uma faixa, a menos que o indicador esteja em
  `include_missing`. Sem faixa, nada é cortado (não há liquidez mínima
  escondida).
- `seals`: os níveis do Selo Prumo que passam (`all_met`, `caveat`, `attention`,
  `not_met`, `incomplete`, `none`); vazia ou ausente, sem filtro. O filtro vale
  antes da contagem (`total`) e da página. Não há ordem por selo: `sort: "seal"`
  é `422`.
- `sort`: um indicador, ou `symbol`, `name`, `sector`, `segment`; padrão
  `symbol`. Sem número vai para o fim nas duas direções; empate, pelo ticker.
- `direction`: `asc` ou `desc`. Sem ela, neste pedido, a primeira direção do
  tipo da chave ([Ordenar no servidor](#ordenar-no-servidor)): indicador e
  `criteria` do maior (`desc`); `symbol`, `name`, `sector` e `segment` de A a Z
  (`asc`). O filtro guardado e o MCP (`screen_assets`) leem o critério como
  sempre: sem `direction`, `asc`.

Resposta: `{ as_of, computed_at, total, page, page_size, rows: MarketRow[],
facets: { sectors: [{name, count}], segments: [...], universe,
returns_pending, seals }, period, benchmarks }`. `as_of` é o pregão mais novo da
tabela (`null` antes da primeira montagem); `facets` são as opções da tabela
inteira do tipo (para a pessoa escolher), `universe`, quantos papéis ela tem
sem filtro, e `returns_pending`, quantos desses ainda esperam o histórico para
o `price_return` do período (`history_pending`; o aviso "N papéis ainda sem
número", antes dos critérios). `seals` conta os papéis de cada nível do Selo
Prumo da pessoa, também sem filtro ([Selo Prumo](#selo-prumo)).

```json
{
  "as_of": "2026-11-30", "total": 2,
  "rows": [{ "symbol": "CRED3", "values": { "price_return": 0.18, "total_return": 0.2,
             "excess_return": 0.1 }, "gaps": {},
             "return_dates": { "base": "2025-12-30", "end": "2026-11-30" },
             "is_benchmark": false, "...": "..." }],
  "facets": { "sectors": [], "segments": [], "universe": 361, "returns_pending": 0,
              "seals": { "all_met": 41, "caveat": 63, "attention": 88, "not_met": 97,
                         "incomplete": 60, "none": 12 } },
  "period": { "code": "ytd", "base_date": "2025-12-31", "base_session": "2025-12-30",
              "end_date": "2026-11-30" },
  "benchmarks": [{ "code": "IBOV", "label": "Ibovespa", "kind": "index",
                   "total_return": 0.1, "base_date": "2025-12-31",
                   "end_date": "2026-11-30", "value_as_of": "2026-11-30", "gap": null }]
}
```

- `period`: `code` e a janela **nominal**, a mesma de todo papel e benchmark
  (`base_date`, `end_date`: o pregão da tabela), e `base_session`, a base
  **efetiva comum** (o último pregão em ou antes de `base_date`: no ano, o
  31/12 não tem pregão). `null` antes da primeira montagem da tabela.
- `benchmarks`: os do pedido, na ordem pedida (sem escolha, o padrão da
  classe): `code` (`IBOV`, `IFIX`, `SMLL`, `IDIV`, `IBXX`, `CDI` ou o ticker),
  `label` (o nome do índice, o nome de pregão do papel ou o nome do ETF na
  lista da B3), `kind` (`index`, `rate` no CDI, `asset` no papel),
  `total_return` (fração), a janela, `value_as_of` (até quando vai o dado: o
  fechamento do fim, ou no CDI o pregão até onde as taxas rendem; antes de
  `end_date` quando a fonte ainda não publicou) e `gap` (só o padrão da classe
  sem número; senão `null`).

Recusa de benchmark (`422`):

```json
{ "type": "urn:prumo:error:benchmark_without_return", "status": 422,
  "title": "O benchmark nao tem retorno no periodo",
  "detail": "NOVO3 sem retorno total no periodo ytd: estreou na bolsa depois da data-base (listed_after_base_date).",
  "code": "benchmark_without_return", "benchmark": "NOVO3",
  "gap": "listed_after_base_date" }
```

### `GET /api/v1/market/assets/{symbol}`

A página de um papel do universo (`404` fora dele): a `MarketRow` mais `isin`,
`asset_id` (o ativo na carteira da pessoa, ou `null`), `computed_at` e `now`:

```json
{ "price": 43.0, "source": "live", "as_of": "2026-11-30T19:00:00Z",
  "previous_close": 40.0, "previous_date": "2026-11-27", "day_change": 0.075 }
```

`source: "live"` quando a cotação ao vivo do Prumo (a mesma da carteira) é do
dia do fechamento ou mais nova; então P/L, P/VP, DY e valor de mercado em
`values` são refeitos com ela, e a variação é contra o último fechamento da
série **antes** do dia da cotação. Senão `source: "close"`, com a variação entre
os dois últimos fechamentos.

Mais o movimento do último pregão: `movement` é `{ "session": "2026-12-22",
"reading": "fragile" }`, ou `null` para o papel sem leitura, e `session_state` diz se há
pregão em andamento ([Movimentos](#movimentos)).

### `GET /api/v1/market/assets/{symbol}/fundamentals?class=br_stocks`

Os fundamentos de um papel pelo símbolo, da carteira ou não (a seção da folha
do ativo e a da página de qualquer ativo): `{ asset: AssetFundamentals, rates }`,
os mesmos formatos de `GET /fundamentals` (`asset_id` nulo, `000…`, fora da
carteira). `class`: `br_stocks` ou `br_reits`; `intl_stocks` ou `us_reits` dão
os fundamentos da SEC ([Fundamentos dos EUA](#fundamentos-dos-eua)); outra
classe: `422`; sem ela, o tipo da tabela do mercado (`404` fora dela).

### Seguidos: `/api/v1/market/follows`

- `GET /market/follows` → `{ follows: [{ symbol, followed_at, asset,
  questionnaire }], computed_at }`, com `asset` no formato de `GET
  /market/assets/{symbol}` (ou `null` se o papel saiu da tabela) e
  `questionnaire` o andamento do questionário (abaixo).
  - `questionnaire`: `{ answered, total, unanswered, score_so_far,
    full_score_range: { min, max }, last_answer: { origin: "app" | "mcp", at }
    | null }` — `answered` conta as respostas de estudo da pessoa e as do dado
    público, `total` as perguntas do questionário do papel, `unanswered` as sem
    resposta. `score_so_far` é a nota (sins menos nãos das que valem) e
    `full_score_range` até onde ela pode ir com as que faltam: os mesmos
    números de `GET /market/assets/{symbol}/answers`, da mesma conta. Com
    `answered == total`, `score_so_far` é a nota completa; com `answered == 0`
    vem `0`, e a tela diz "sem respostas" (não é nota). `null` quando o papel
    está em alguma carteira (lá vale a aba Nota) ou saiu da tabela.
- `PUT /market/follows/{symbol}` → `204` (seguir de novo não muda nada). Fora do
  universo, ou mais de 200 seguidos: `422`. O símbolo passa a ser cotado na
  rodada de 15 minutos e entra na assinatura do preço ao vivo.
- `DELETE /market/follows/{symbol}` → `204`; não seguia: `404`.

### Lista de estudo dos EUA: `/api/v1/study-list`

Até **100** ações, REITs ou ETFs dos EUA por pessoa (rota da pessoa: sem o
prefixo de carteira). Cada papel da lista entra nas leituras que o Prumo já
faz, na volta seguinte de cada tarefa e dentro dos limites que elas já têm (a
SEC lê até 40 companhias por volta; nenhum pedido sai na hora de pôr): a SEC
(balanços e, no ETF, o N-PORT e o prospecto), o Yahoo (tipo do papel, cotação e
proventos), o histórico de preço (P/VP e liquidez do REIT) e as respostas
automáticas. A renda por cota é a mesma `market_income` dos EUA (`market='us'`,
líquida dos 30% retidos lá). Estar na lista não é recomendação e nunca põe o
papel num aporte; tirar da lista não toca no que é de carteira.

- `GET /study-list` →

  ```json
  {
    "limit": 100, "count": 1, "sec_disabled": false,
    "items": [{
      "symbol": "XMPL", "asset_class": "intl_stocks", "kind": "stock",
      "name": "Exemplo Corp", "added_at": "2026-12-01T12:00:00Z",
      "status": "ready", "in_portfolio": false, "asset_id": null,
      "needs_study": true,
      "price": { "price": 150, "currency": "USD", "price_brl": 825, "as_of": "…" },
      "answers": { "checklists": ["stocks"], "rules": 9, "yes": 6, "no": 1,
                   "no_data": 2, "computed_at": "…" },
      "income": { "yield_percent": 0.47, "yield_12m_percent": 0.52,
                  "unit_net": 3.85, "recent_net": 4.29,
                  "windows": [6.13, 5.5, 5.5, 5.23, 5.15], "years": 5,
                  "marks": [], "computed_at": "…" }
    }]
  }
  ```

  - `kind`: `etf` pelo tipo do Yahoo; senão `reit` (classe `us_reits`) ou `stock`.
  - `status`: `pending` (ainda não lido), `ready`, `sec_disabled` (sem
    `SEC_USER_AGENT` no servidor) ou `no_sec_data` (a SEC não tem o papel, ou
    não tem fato). Nos dois últimos o papel fica **fora da régua** e `answers`
    é `null`; preço e proventos seguem sendo lidos. `sec_disabled` no topo diz o
    mesmo para a lista inteira.
  - `answers`: o resumo da régua — as perguntas da pessoa ligadas a uma regra
    automática nos questionários que valem para o papel (`checklists`), e
    quantas o dado público respondeu sim, não ou sem dado. `null` enquanto nada
    foi calculado. O detalhe por critério (fora da régua, aderência) fica com a rota
    de critérios dos EUA, que ainda vem (Frente H de Metas).
  - `income`: `null` até o histórico de proventos ser lido, ou sem o câmbio
    do dólar. Valores em reais por cota, pelo câmbio do pedido, o mesmo do
    preço (a renda fica guardada em dólar: o rendimento não mistura o dólar
    da rodada com o de agora, conferência C-9); `windows` são as cinco janelas
    brutas de 12 meses, da mais nova para a mais velha; `marks` no formato de
    `MarkDto` de [Estratégias](#estratégias-de-aporte) (o corte vem com
    `percent` negativo). `yield_percent`/`yield_12m_percent` são `null` sem
    preço em reais, e também quando o Yahoo não tem o papel: aí `years` é 0 e
    a marca é `no_source_history` (a tela diz "sem histórico de proventos na
    fonte").
  - `needs_study`: fora da carteira (`!in_portfolio`).
  - `questionnaire`: o mesmo andamento de `GET /market/follows` (`null` na
    carteira).
- `POST /study-list` `{ "symbol": "XMPL", "asset_class": "intl_stocks" | "us_reits" }`
  → `201 { symbol, asset_class, created: true }`; já na lista →
  `200 { …, created: false }` com a classe trocada. Símbolo fora de
  `^[A-Z][A-Z0-9.-]{0,9}$` (caixa baixa vira alta) ou classe que não é dos EUA:
  `422 validation_failed`. Cheia, com símbolo novo: `422 study_list_full`.
- `DELETE /study-list/{symbol}` → `204`; não estava: `404`.

### Filtros guardados: `/api/v1/market/screens`

- `GET /market/screens` → `{ screens: [{ id, name, criteria, created_at }] }`,
  em ordem de nome.
- `POST /market/screens` com `{ name, criteria }` → `201` com o filtro. Nome de
  1 a 60 caracteres (aparado); critério inválido como no rastreador (um
  `benchmark` que não é índice, CDI nem ticker: `benchmark_unknown`; o ticker
  fora da B3 do Prumo e o benchmark sem número no período são recusados só ao
  aplicar); mais de 50 filtros: `422`. Nome repetido: `409` com
  `code: "screen_name_taken"`. O critério volta como foi guardado, com
  `period`, `benchmark` e `beat`; o filtro de antes deles abre em 12 meses e
  no padrão da classe.
- `DELETE /market/screens/{id}` → `204`; de outra pessoa ou inexistente: `404`.

## Selo Prumo

O sinal de quatro critérios de uma ação ou de um FII da B3, com os limites e as
notas de estabilidade da pessoa (na ação sem a nota dela, a que o Prumo calcula). A
regra, os campos e as listas fechadas de códigos estão em
[`selo.md`](selo.md#api): é lá que fica o contrato inteiro. Percentual vai em
percentual (`5` = 5%) em todo o selo, ao contrário do resto da API; os da nota
calculada vêm com até quatro casas, para a tela arredondar. O critério da
estabilidade tem o código `segment`. Não é por carteira: os limites e as notas valem
para a pessoa, e com prefixo de carteira estas rotas são `404`. Tudo sai do banco.

- `GET /api/v1/seal/settings` → `{ limits, grades, catalog, coverage }`: os 14
  limites com o padrão e a faixa, as notas da pessoa, os setores e segmentos que
  recebem nota (com até três exemplos e, nos da B3, a nota calculada) e quantos
  papéis já têm uma, da pessoa e calculada.
- `PATCH /api/v1/seal/settings` com `{ limits?: { chave: número | null },
  grades?: [{ scope, key, grade | null }] }` → o mesmo corpo do `GET`. Só o que
  vier muda; `null` volta ao padrão ou tira a nota da pessoa (a ação volta à
  calculada). Vale inteiro ou não vale: `422 validation_failed`.
- `POST /api/v1/seals` com `{ "symbols": [...] }` (1 a 200) → `{ computed_at,
  seals: { SÍMBOLO: Selo } }`. No corpo, não na URL.
- `GET /api/v1/seals/{symbol}` → o Selo de um ativo. O ativo sem selo também
  responde `200`, com `level: "none"` e o motivo; `404` só para o texto que não
  pode ser um código (mais de 60 caracteres).

No Rastreador, a linha traz `seal`, os critérios aceitam `seals` e `facets.seals`
conta cada nível ([`POST /market/screen`](#post-apiv1marketscreen)).

## Movimentos

De quantos negócios e de quanto volume saiu o preço de um papel num pregão, comparado
com o normal do próprio papel. A regra, os nomes e os limites estão em
[movimento.md](movimento.md). Descreve o dia: não prevê e não recomenda.

Percentual vai em pontos, em campo terminado em `_percent` (`-8.4` é −8,40%); razão
("vezes o normal"), sem sufixo; dinheiro em reais. `times_usual` e
`market_times_usual` vão sem sinal. O que falta é `null`, com o motivo no campo ao
lado: nunca zero no lugar. Tudo sai da última rodada da tarefa; só o bloco `live`
vem do preço ao vivo.

**`session_state`**, em toda resposta daqui e em `GET /market/assets/{symbol}`:

```json
{ "state": "open", "today": "2026-12-23", "closure": null,
  "last_session": "2026-12-22", "computing": null }
```

- `state`: `open` (pregão de hoje em andamento, das 10h às 18h de Brasília),
  `awaiting_file` (fechou, e a leitura de hoje ainda não saiu) ou `idle` (sem pregão
  hoje, antes da abertura, ou a leitura de hoje já saiu).
- `closure`: por que hoje não tem pregão (`weekend` ou o código do feriado, os mesmos
  da [Agenda](#agenda)); `null` em dia de pregão.
- `last_session`: o último pregão com leitura.
- `computing`: `{ "sessions_read": 34, "sessions_needed": 60 }` antes da primeira
  leitura (aí `last_session` é `null` e as listas vêm vazias); depois, `null`.

**As leituras** (`reading`): `euphoria`, `panic`, `backed`, `few_trades` e `fragile`
são as fora do comum; `with_market` e `common`, não; `no_reading` negociou e falta
base para comparar; `no_trade` não negociou. `reasons`: em `fragile`,
`few_trades_under_20` e/ou `close_far_from_average`; em `no_reading`,
`no_prior_trade`, `short_history`, `corporate_event` ou `zero_normal_volume`; vazio
nas outras.

### `GET /api/v1/market/assets/{symbol}/movement`

Os últimos 60 pregões de um papel, do mais velho ao mais novo, com os sem leitura e
os sem negócio. `200` também para o tipo sem regra, com o tipo em `coverage` e `days`
vazio; `404` só para o símbolo que o app não conhece (não está no histórico da B3, não
é ativo da pessoa e a SEC não o lista). Sem prefixo de carteira. Fictício, com um dia:

```json
{
  "symbol": "BETA3", "coverage": "covered", "group": "stocks", "kind": "stock",
  "share_class": "ON", "session_state": { "state": "open", "…": "…" },
  "sector": { "name": "Bens Industriais", "papers": 31 },
  "sibling": { "symbol": "BETA4" },
  "judicial_recovery": false,
  "typical_unusual_days": 6,
  "days": [{
    "session": "2026-12-22", "reading": "fragile",
    "reasons": ["few_trades_under_20", "close_far_from_average"],
    "last_trade_session": "2026-12-21", "sessions_since_trade": 1,
    "last_trade_price": 4.76, "valid_days": 58,
    "close": 4.36, "average_price": 4.70, "previous_close": 4.76, "adjusted_close": 4.36,
    "change_percent": -8.4034, "average_change_percent": -1.2605,
    "market_change_percent": 0.41, "market_times_usual": 0.5,
    "beyond_market_percent": -8.8134, "usual_move_percent": 2.4, "times_usual": 3.6722,
    "follow_through": 0.1895,
    "trades": 14, "normal_trades": 35,
    "volume": 38070, "normal_volume": 61000, "volume_ratio": 0.6241,
    "quantity": 8100, "normal_quantity": 12900,
    "issued_share_percent": 0.02, "normal_issued_share_percent": 0.03, "issued_gap": null,
    "sector_change_percent": -0.35, "sector_papers": 30,
    "sibling": { "change_percent": -0.9, "reading": "common" },
    "periods": {
      "5":  { "from": "2026-12-15", "change_percent": -10.2, "beyond_market_percent": -11.3,
              "times_usual": 2.1, "unusual": true, "volume_ratio": 0.9, "gap": null },
      "20": { "from": "2026-11-24", "change_percent": null, "beyond_market_percent": null,
              "times_usual": null, "unusual": null, "volume_ratio": null,
              "gap": "corporate_event" }
    },
    "notes": [{ "type": "ex_income", "amount": 0.8 }]
  }],
  "live": null
}
```

- `coverage`: `covered`, `etf`, `bdr`, `fiagro`, `crypto`, `us` ou `other`. Fora de
  `covered`, `group`, `kind`, `share_class`, `sector` e `sibling` são `null`.
- `group`: `stocks` (ações e units) ou `funds` (FIIs), o grupo cuja mediana é o
  mercado do papel. `kind`: `stock`, `unit` ou `fund`. `share_class`: a espécie da
  ação (`ON`, `PN`, `PNA`...).
- `sector.papers`: os papéis do setor que negociaram no último pregão. `sibling`: o
  outro papel mais negociado da mesma empresa.
- `typical_unusual_days`: quantos dias fora do comum o papel típico do grupo teve nos
  60 pregões.
- Do dia: `change_percent` é o retorno de quem tinha o papel, já sem o provento e o
  evento em ações que entraram na abertura (`notes`); `previous_close` é o fechamento
  cru do negócio anterior, só em dia com negócio; `adjusted_close` põe o dia na base
  do último. `valid_days`: quantos dos 60 pregões anteriores contam na oscilação
  normal. `follow_through`: quanto do movimento o preço médio do dia mostra (1: foi
  todo junto).
- `issued_gap`: por que falta a parte dos títulos emitidos: `unit`, `share_class` (PNA
  e PNB) ou `unknown`.
- `sector_change_percent` é `null` com menos de 5 papéis do setor no pregão; `sibling`,
  sem negócio do outro papel.
- `periods`: os 5 e os 20 pregões até o dia. `from` é o pregão de partida, `null` quando
  não há um (dia sem leitura, ou o papel não negociou perto do começo). `unusual`: 2
  vezes o que o papel costuma andar num período desse tamanho, ou mais. `gap`:
  `corporate_event`, `few_sessions` ou `short_history`.
- `notes[].type`: `ex_income` (com `amount`, em reais por título), `split`,
  `reverse_split` ou `bonus`.

**`live`**, só com `state` `open` ou `awaiting_file` e `coverage` `covered`. Pedir a
rota nesse período faz o papel ser [acompanhado ao vivo](mercado.md#o-papel-da-página-aberta)
por 3 minutos:

```json
{ "status": "live", "as_of": "2026-12-23T17:32:00Z", "price": 4.14,
  "change_percent": -5.0459, "previous_close": 4.36, "previous_session": "2026-12-22",
  "quantity": 20600, "normal_quantity": 12900, "usual_move_percent": 2.4,
  "issued_share_percent": 0.05, "normal_issued_share_percent": 0.03, "notes": [] }
```

- `status`: `live` (negociou hoje), `no_trade` (o preço chega, e hoje ainda não houve
  negócio: `price` e `as_of` são do último), `not_tracked` (acabou de ser pedido, ou
  há papéis demais: sem preço) ou `offline` (ninguém ouve a fonte).
- `change_percent` é contra `previous_close`, sem o provento e o evento em ações que
  entraram hoje (`notes`, como no dia); `null` sem negócio hoje.
- `quantity` é em **títulos**, os negociados até agora; `normal_quantity`, os de um dia
  inteiro comum. Não há leitura: ela precisa do número de negócios e do preço médio, que
  só saem no arquivo da B3, à noite.

### `GET /api/v1/market/movements?session=AAAA-MM-DD`

Um pregão no mercado inteiro, sem teto: filtro, contagem e ordem são da tela. Sem
`session`, o último com leitura; fora dos 60 guardados, `422 validation_failed`. O
prefixo de carteira vale para `in_portfolio` e `owned`.

```json
{
  "session_state": { "…": "…" }, "session": "2026-12-22",
  "computed_at": "2026-12-22T23:41:00Z",
  "sessions": [{ "session": "2026-12-22",
    "stocks": { "unusual_up": 10, "unusual_down": 8, "unusual_flat": 0, "euphoria": 3, "panic": 1 },
    "funds":  { "unusual_up": 12, "unusual_down": 15, "unusual_flat": 0, "euphoria": 2, "panic": 2 } }],
  "groups": [{ "group": "stocks", "papers": 332, "with_reading": 310,
    "market_change_percent": 0.41, "market_times_usual": 0.5, "volume_ratio": 1.1,
    "strong_up": 12, "strong_down": 3, "strong_base": 240, "typical_unusual": 18 }],
  "sectors": [{ "group": "stocks", "name": "Bens Industriais", "papers": 31,
    "change_percent": -0.35, "volume_ratio": 0.9, "strong_up": 1, "strong_down": 2, "unusual": 4 }],
  "rows": [{ "symbol": "BETA3", "name": "Beta Indústria", "kind": "stock", "group": "stocks",
    "sector": "Bens Industriais", "in_portfolio": false, "followed": false,
    "reading": "fragile", "reasons": ["few_trades_under_20"],
    "change_percent": -8.4034, "average_change_percent": -1.2605, "times_usual": 3.6722,
    "trades": 14, "normal_trades": 35, "volume": 38070, "normal_volume": 61000,
    "volume_ratio": 0.6241, "issued_share_percent": 0.02, "normal_issued_share_percent": 0.03,
    "issued_gap": null, "periods": { "5": { "…": "…" }, "20": { "…": "…" } } }],
  "owned": { "covered": 9, "uncovered": [{ "coverage": "etf", "count": 3 }] }
}
```

- `sessions`: os pregões guardados, do mais velho ao mais novo. O lado é o da variação
  do fechamento.
- `groups`: `strong_up` e `strong_down` são as altas e as quedas de 2 oscilações normais
  ou mais com o dobro do volume, entre os `strong_base` papéis com 100 negócios ou mais;
  não descontam o mercado. `typical_unusual` é a mediana dos fora do comum por pregão nos
  guardados.
- `volume_ratio` de `groups` e `sectors` é a mediana do volume de cada papel contra o
  normal dele, não a soma; `null` com menos de 5 papéis que tenham volume normal.
- `sectors`: os do pregão, por grupo. `change_percent` é `null` com menos de 5 papéis.
- `rows`: todo papel com negócio no pregão, em ordem de ticker, mais os da carteira e os
  seguidos que não negociaram (`no_trade`).
- `owned`: quantos ativos do alcance têm leitura e quantos são de cada tipo sem ela. O
  mesmo papel em duas carteiras conta uma vez.

### `GET /api/v1/portfolio/movement`

O último pregão nos ativos da carteira, com o prefixo dela.

```json
{ "session_state": { "…": "…" }, "session": "2026-12-22",
  "covered": 9, "uncovered": [{ "coverage": "etf", "count": 3 }], "with_market": 0,
  "market": [{ "group": "stocks", "change_percent": 0.41, "times_usual": 0.5 }],
  "items": [{ "asset_id": "…", "symbol": "BETA3", "reading": "fragile",
              "change_percent": -8.4034, "times_usual": 3.6722 }] }
```

`items` traz só os fora do comum, do mais afastado do normal para o menos; em "Todas",
o papel de duas carteiras vem uma vez, com o ativo da primeira. `with_market` conta os
que foram junto com o mercado.

As notícias e os comunicados perto de um pregão são outra rota:
[`/movement/news`](#get-apiv1marketassetssymbolmovementnewssessionaaaa-mm-ddscopeassetsectorwindownear30d).

## Página do ativo: cadastro e referências de preço

O que a página de qualquer ativo (B3 e EUA) mostra além do mercado: o cadastro
da empresa ou do fundo ("A empresa", "O fundo") e as referências de preço
(Bazin e Graham nas ações, VP e Rendimento nos FIIs), **para qualquer papel**,
na carteira ou não. Referência pública, não é recomendação: o Prumo informa e
nunca diz "comprar". Fontes, contas e limites em [mercado.md](mercado.md)
(cadastro) e [analise.md](analise.md) (referências). Tudo sai do banco: nenhuma
requisição espera a B3, a CVM, a SEC ou o Yahoo. O que ainda não foi lido vem
`status: "pending"` e **a própria leitura fica pedida**, como em
`GET /market/us/{symbol}`: a tarefa pega o pedido em até um minuto, e a B3 tem
até 90 s para responder. No cadastro, a tela pede de novo a cada 5 s, por até 3
minutos.

Datas em `aaaa-mm-dd`; instantes em RFC 3339. Campo que a fonte não traz vem
`null` (a tela diz "Não informado" se a fonte foi lida e "Não lido" se não foi,
`sources[].status`), nunca vazio nem inventado. Os códigos são estáveis; o texto
que a pessoa lê é da tela.

### `GET /api/v1/market/movers?limit=3&min_normal_volume=1000000`

As maiores altas e baixas da Bolsa no último pregão com leitura, sem o pregão inteiro.
A leitura e o `session_state` são os de `/market/movements`. Com o prefixo de uma
carteira ou em "Todas", muda só `in_portfolio`.

- `limit`: 1 a 10, padrão 3, de cada lado.
- `min_normal_volume`: em reais, inteiro, de 0 a 4294967295, padrão 1000000. Só entra
  o papel cujo `normal_volume` (o de `/market/movements`, o volume típico dele num
  pregão) é desse tamanho ou maior.

Ações, units e FIIs juntos. Fica fora quem não negociou no pregão e quem ainda não tem
volume normal. Alta é `change_percent` acima de zero, baixa é abaixo; o empate é pelo
código. Parâmetro fora disso ou desconhecido: `422`. Fictício:

```json
{
  "session": "2026-12-23",
  "session_state": {
    "state": "idle", "today": "2026-12-27", "closure": "weekend",
    "last_session": "2026-12-23", "computing": null
  },
  "min_normal_volume": 1000000,
  "papers": 212,
  "up": [
    { "symbol": "FORT3", "name": "Fábrica Forte", "kind": "stock", "change_percent": 9.41,
      "normal_volume": 4200000.0, "in_portfolio": false, "followed": true }
  ],
  "down": []
}
```

`papers`: quantos negociaram no pregão e passaram no corte. Antes da primeira leitura,
`session` é `null`, `papers` é 0 e as duas listas vêm vazias.

### `GET /api/v1/market/assets/{symbol}/movement/news?session=AAAA-MM-DD&scope=asset|sector&window=near|30d`

O que saiu perto de um pregão, do papel ou do setor dele: as manchetes e os
comunicados, em duas listas ([agenda.md](agenda.md#9-o-que-saiu-perto-de-um-pregão)).
Vale para ação, unit e FII da tabela do mercado (`404` fora dela). Fictício:

```json
{
  "from": "2026-12-21", "to": "2026-12-29",
  "headlines": {
    "status": "ready", "kept_since": "2026-11-08",
    "checked_at": "2026-12-23T17:30:00Z", "peers": [],
    "items": [
      { "published_at": "2026-12-22T14:40:00Z", "title": "Beta Indústria (BETA3) cai",
        "outlet": "Veículo Fictício", "url": "https://news.google.com/rss/articles/…",
        "symbols": ["BETA3"], "cover": null, "sessions_from": 0 }
    ]
  },
  "documents": {
    "status": "ready", "source": "cvm", "published_through": "2026-12-18",
    "items": [
      { "date": "2026-12-18", "sessions_from": -1, "type": "material_fact",
        "title": null, "subject": "Contrato de fornecimento", "symbol": "BETA3",
        "issuer": "Beta Indústria", "url": "https://www.rad.cvm.gov.br/…",
        "is_clarification": false }
    ]
  }
}
```

| Parâmetro | Valores | Sem ele |
|---|---|---|
| `session` | um pregão da B3, de 1º de janeiro do ano passado até hoje (`422` fora disso) | o último pregão da tabela do mercado |
| `scope` | `asset` (o papel) ou `sector` (o setor, sem a empresa dele) | `asset` |
| `window` | `near` (da véspera a três pregões depois) ou `30d` (os últimos 30 dias, até hoje) | `near` |

- `from` e `to`: a janela, por extenso. O que saiu em dia sem pregão antes de
  `from` conta em `from` e entra na lista.
- `sessions_from`: a quantos pregões de `session` o item saiu: −1 na véspera, 0
  no dia, 1 no pregão seguinte. Dia sem pregão conta no pregão seguinte.
- **A ordem**: em `near`, do mais perto do dia para o mais longe; em `30d`, do
  mais novo para o mais velho. No mesmo dia, manchete pela hora e comunicado pelo
  papel mais negociado. Cada lista tem no máximo 300 itens.
- **A rota não espera a fonte.** Com `searching`, a busca foi pedida e os itens
  são os que já havia: peça de novo em alguns segundos.

`headlines.status`:

| Valor | Quando |
|---|---|
| `ready` | a busca está em dia; ou a janela inteira é de antes de `kept_since`, e buscar não traria nada |
| `searching` | a busca de algum dos papéis foi pedida agora |
| `failed` | a fonte falhou há pouco, pediu espera ou está desligada |

`checked_at` é a busca mais velha entre os papéis (`null` sem nenhuma). `peers`,
só em `sector`, são os papéis consultados (até 5, os mais negociados do setor);
com `ready`, só os que responderam.

`documents.status`:

| Valor | Quando |
|---|---|
| `ready` | a fonte foi lida até `published_through` |
| `searching` | só FII: os documentos dele nunca foram lidos, e a busca foi pedida agora |
| `failed` | a fonte ainda não foi lida para este papel, ou falhou sem nada guardado |
| `not_linked` | não se sabe o código da companhia na CVM (ou o CNPJ do fundo) |

`documents.source` é `cvm` (ação e unit) ou `fundosnet` (FII).
`published_through` é o último dia **inteiro** que a fonte cobre: a CVM publica
uma vez por semana, então os últimos dias costumam faltar. `type` é
`material_fact`, `market_notice`, `shareholder_notice`, `meeting` ou `results`; em
`sector`, só `material_fact` e `results`. O resultado aparece uma vez por entrega:
a versão em inglês e a reapresentação ficam de fora. `is_clarification` marca a
resposta a um pedido de esclarecimento da B3 ou da CVM, que vem depois do
movimento. `title` e `subject` são o texto da fonte e podem ser `null`.

### `GET /api/v1/market/assets/{symbol}/profile`

O cadastro de um papel do universo do mercado (ação, unit ou FII; `404` fora
dele, como em `GET /market/assets/{symbol}`).

```json
{
  "symbol": "FORT3",
  "kind": "company",
  "status": "ready",
  "company": {
    "legal_name": "FORTE INDÚSTRIA S.A.",
    "trading_name": "FORTE IND",
    "cnpj": "12.345.678/0001-90",
    "cvm_code": 99901,
    "activity": "Fabricação de motores elétricos, compressores e equipamentos de transmissão.",
    "classification": { "sector": "Bens Industriais", "subsector": "Máquinas e Equipamentos",
                        "segment": "Motores, Compressores e Outros" },
    "listing_segment": { "code": "novo_mercado", "label": "Novo Mercado", "source_text": "NOVO MERCADO" },
    "registrar": { "common": "Banco Fictício", "preferred": null, "same": false },
    "trading_since": "2006-04-20",
    "constituted_on": "1953-10-03",
    "share_control": { "kind": "private", "holding": false, "source_text": "PRIVADO" },
    "cvm_status": "ATIVO",
    "issuer_status": "FASE OPERACIONAL",
    "situation": "operational",
    "website": "https://forteindustria.test",
    "other_codes": [{ "ticker": "FORT4", "isin": "BRFORTACNPR1" }]
  },
  "fund": null,
  "sources": [
    { "name": "b3", "status": "found", "as_of": "2026-12-09T12:00:00Z" },
    { "name": "cvm", "status": "found", "as_of": "2026-12-08T06:00:00Z" }
  ]
}
```

- `kind`: `company` (ação e unit) ou `fund` (FII); só o bloco do tipo vem
  preenchido, o outro é `null`.
- `status` da página: `pending` (a B3 ainda não foi lida para este papel: a
  leitura foi pedida agora; o que a CVM já tem vem em `company` mesmo assim),
  `ready` (ao menos uma fonte achou o cadastro) ou `unavailable` (nenhuma fonte
  tem nada). No FII não há `pending`: tudo vem do que a CVM e a B3 já
  guardaram.
- `sources[]`: `name` `b3` (cadastro de companhias da B3, `GetDetail`; no FII,
  a lista de fundos que dá o CNPJ e o nome de pregão), `cvm` (cadastro de
  companhias abertas `cad_cia_aberta`; no FII, o informe mensal) e, no FII,
  `cvm_fund` (a parte cadastral do informe mensal: administrador, público-alvo,
  prazo, site). `status`: `found`, `missing` (a fonte respondeu e não tem o
  papel), `pending` (nunca lido), `failed` (a última tentativa falhou e não há
  leitura anterior) ou `disabled` (a leitura está desligada no servidor:
  `FUNDAMENTALS_ENABLED=false`). `as_of`: quando o dado que veio foi lido
  (`null` sem dado). "Sem cadastro na B3" = `b3.status` `missing` com
  `cvm.status` `found`.
- `company`:
  - `legal_name`: a razão social da B3 (com acento); sem ela, a da CVM.
  - `activity`: a atividade principal, já normalizada no servidor (a B3 troca a
    vírgula por ponto, "Pesquisa. lavra. refinação", e às vezes manda o acento
    quebrado; texto todo em maiúsculas vira frase).
  - `classification`: os três níveis da B3 (`null` sem o dado).
  - `listing_segment.code`: `novo_mercado`, `level_2`, `level_1`,
    `bovespa_mais`, `bovespa_mais_level_2`, `basic` (Tradicional/Básico) ou
    `other`; `label` é o nome à vista ("Nível 2"; no `basic` e no `other`, o
    nome da B3 em caixa de título); `source_text`, como a B3 escreve.
  - `registrar`: o escriturador das ações ON (`common`) e PN (`preferred`);
    `same: true` quando é a mesma instituição (a tela mostra uma linha só).
  - `share_control.kind`: `state`, `private` ou `foreign` (`CONTROLE_ACIONARIO`
    da CVM); `holding: true` com "HOLDING" no texto. `null` sem o dado.
  - `cvm_status` e `issuer_status`: `SIT` e `SIT_EMISSOR` da CVM, como ela
    escreve. `situation` é o resumo: `operational`, `pre_operational`,
    `judicial_recovery`, `extrajudicial_recovery`, `liquidation`, `bankrupt`,
    `suspended`, `cancelled` ou `other` (`null` sem cadastro na CVM).
  - `website`: só `https://` com domínio válido (o servidor completa o
    `https://` quando a B3 manda só o domínio); senão `null`.
  - `other_codes`: os outros códigos de ação e unit do emissor na B3, sem o da
    página e sem debênture.
- `fund` (FII):

  ```json
  {
    "name": "FII TIJOLO LAJES", "trading_name": "TIJOLO LAJES",
    "cnpj": "12.345.678/0001-90", "type_by_balance": "brick",
    "declared_segment": "Lajes Corporativas", "mandate": null,
    "management": { "code": "active", "source_text": "Ativa" },
    "administrator": { "name": "FICTÍCIA DTVM S.A.", "cnpj": "00.000.000/0001-91" },
    "manager": null,
    "shares": { "count": 11234567, "as_of": "2026-10-31" },
    "audience": { "code": "general", "source_text": "INVESTIDORES EM GERAL" },
    "operating_since": "2012-03-15",
    "duration": { "indefinite": true, "until": null },
    "website": null
  }
  ```

  `type_by_balance`: `brick`, `paper`, `hybrid`, `fund_of_funds` (o tipo pelo
  balanço, o mesmo de `sector` na linha do mercado) ou `null`.
  `management.code`: `active`, `passive`, `defined` ou `other`.
  `audience.code`: `general`, `qualified`, `professional` ou `other`.
  `mandate`: o texto do informe (a CVM quase sempre manda vazio: `null`).
  `manager` (o gestor) vem `null` nesta versão: o informe mensal não traz o
  gestor, e o cadastro de fundos da CVM ainda não é lido para FII.

### `GET /api/v1/market/us/{symbol}/profile`

O cadastro de um papel dos EUA (`AAPL`, `O`, `BRK-B`; o mesmo formato de
símbolo de `GET /market/us/{symbol}`, outro: `404`). Pede a leitura da SEC e a
do Yahoo (a SEC nunca traz o número de funcionários e quase nunca a descrição).

```json
{
  "symbol": "XMPL",
  "status": "ready",
  "sec_disabled": false,
  "company": {
    "cik": "0000999901",
    "legal_name": "Exemplo Corp",
    "sic": "3571",
    "sic_description": "Electronic Computers",
    "exchanges": ["Nasdaq"],
    "state_of_incorporation": "CA",
    "business_location": { "city": "EXEMPLO CITY", "state": "CA" },
    "fiscal_year_end": "0928",
    "filer_category": "Large accelerated filer",
    "former_names": [{ "name": "Exemplo Computer, Inc.", "until": "2007-01-04" }],
    "website": { "url": "https://exemplo.test", "source": "yahoo" },
    "employees": { "count": 164000, "source": "yahoo", "as_of": "2026-12-09T12:00:00Z" },
    "latest_annual": { "form": "10-K", "filed": "2025-11-01" },
    "description": { "text": "Exemplo Corp designs…", "source": "yahoo", "language": "en",
                     "as_of": "2026-12-09T12:00:00Z" }
  },
  "sources": [
    { "name": "sec", "status": "found", "as_of": "2026-12-09T11:00:00Z" },
    { "name": "yahoo", "status": "found", "as_of": "2026-12-09T12:00:00Z" }
  ]
}
```

- `status`: `pending` (nem a SEC nem o Yahoo leram ainda: as duas leituras
  ficam pedidas), `ready` (ao menos uma fonte tem dado; a tela segue pedindo de
  novo enquanto a outra está `pending`) ou `unavailable`.
- `sec_disabled`: a leitura da SEC está desligada no servidor (sem
  `SEC_USER_AGENT`): só o que veio do Yahoo.
- `sources[]`: `sec` e `yahoo`, com os mesmos `status` do cadastro da B3 (o
  `sec` usa `disabled` com `sec_disabled`). O Yahoo é reserva e é lido no
  servidor uma vez por mês (o navegador nunca fala com ele); falha dele só deixa
  os campos dele `null`.
- `company`: tudo da SEC (`submissions`) quando ela tem; `website`,
  `employees` e `description` levam `source` (`sec` ou `yahoo`): a SEC vem
  primeiro, o Yahoo só preenche o que ela não tem (descrição e funcionários
  quase sempre). `description.language` é `en` (texto inteiro, sem tradução).
  `former_names[].until` é a data em que o nome deixou de valer.
  `state_of_incorporation` é o código da SEC (`CA`, `DE`; a descrição só
  quando ela não manda o código) e `business_location`, a sede como a SEC
  escreve (cidade em maiúsculas). `null` no bloco inteiro quando nenhuma fonte
  tem nada.

### `GET /api/v1/market/assets/{symbol}/references`

As referências de preço de um papel do universo (`404` fora dele), com as
entradas abertas para a tela mostrar a conta. A mesma regra da Análise
(`domain::analysis::references` e `fund_references`): o papel que está na
carteira tem **os mesmos números** de `GET /assets/{id}/references`.

```json
{
  "symbol": "FORT3",
  "kind": "stock",
  "family": "stock",
  "currency": "BRL",
  "price": 42.0,
  "price_as_of": "2026-12-09T19:00:00Z",
  "bazin_yield": 6.0,
  "in_portfolio": true,
  "asset_id": "…",
  "ceiling": { "method": "graham", "value": 44.73, "unavailable_reason": null },
  "stock": {
    "bazin": {
      "value": 35.53, "gap": null, "annual_average": 2.13, "years": 5,
      "target_yield": 6.0,
      "windows": [
        { "from": "2025-12-09", "to": "2026-12-09", "amount": 2.40 },
        { "from": "2024-12-09", "to": "2025-12-09", "amount": 2.20 },
        { "from": "2023-12-09", "to": "2024-12-09", "amount": 2.10 },
        { "from": "2022-12-09", "to": "2023-12-09", "amount": 2.05 },
        { "from": "2021-12-09", "to": "2022-12-09", "amount": 1.90 }
      ]
    },
    "graham": {
      "value": 44.73, "gap": null, "factor": 22.5,
      "eps": 3.50, "bvps": 25.40, "period_end": "2026-09-30", "shares": 1200000000
    },
    "combined": { "value": 35.53, "gap": null, "source": "bazin" }
  },
  "fund": null,
  "market": { "real_rate": { "…": "…" }, "cdi_12m": { "…": "…" }, "brick_premium": 2.5, "…": "…" }
}
```

- `kind`: `stock`, `unit` ou `fund` (o da linha do mercado); `family`: `stock`
  (Bazin e Graham, em `stock`) ou `fund` (VP e Rendimento, em `fund`); o bloco
  da outra família é `null`.
- `price` e `price_as_of`: o preço de agora de `GET /market/assets/{symbol}`
  (`now`: o ao vivo quando é do dia, senão o fechamento). `null` sem preço (a
  tela diz "sem preço de hoje para comparar"); as referências vêm mesmo assim.
- `bazin_yield`: o rendimento-alvo do Bazin da pessoa (`GET /analysis/rules`).
- `in_portfolio` e `asset_id`: o papel numa carteira da pessoa (qualquer
  uma). `ceiling`: o teto escolhido na carteira do prefixo, com o valor de hoje
  (o mesmo `CeilingDto` da Análise); `null` sem teto, fora da carteira e em
  "Todas" (o teto é de cada carteira).
- **Bazin** (`stock.bazin`): `windows` são sempre as **cinco** janelas de 12
  meses que terminam hoje, hoje − 12 meses…, da mais nova para a mais velha;
  `amount` é o dividendo bruto por ação da janela (data ex, do histórico do
  Yahoo, em reais), ou `null` na janela que **não entrou** na média (o papel
  não existia, ou o histórico não chega até ela). `years` é quantas entraram;
  `annual_average` = soma ÷ `years`; `value` = `annual_average` ÷
  `target_yield` %. `target_yield` é o `bazin_yield` (repetido para a conta).
- **Graham** (`stock.graham`): `eps` (LPA) e `bvps` (VPA) dos controladores
  dos últimos 12 meses até `period_end` (balanços da CVM), divididos por
  `shares` (ações ON + PN, da B3); `value` = √(`factor` × `eps` × `bvps`).
  As entradas vêm mesmo quando o valor não sai (o LPA negativo é o motivo à
  vista).
- **Pelas duas** (`combined`): o menor dos dois; `source` diz qual (`bazin`,
  `graham`, ou `null` sem nenhum).
- **FII** (`fund`):

  ```json
  {
    "fund_type": "brick",
    "composition": null,
    "nav": { "value": 109.82, "gap": null, "net_assets": 1234000000, "shares": 11234567,
             "as_of": "2026-10-31", "price_to_book": 0.96 },
    "fund_yield": { "value": 137.21, "gap": null, "dividends_12m": 13.20,
                    "target": { "percent": 9.62, "brick": 9.62, "paper": null,
                                "brick_weight": 1, "paper_weight": 0 } },
    "combined": { "value": 109.82, "gap": null, "source": "nav" }
  }
  ```

  `fund_type`, `composition`, `fund_yield.target` e `market` nos formatos de
  `GET /assets/{id}/references`. `nav.price_to_book` é preço ÷ VP (`null` sem
  preço ou sem VP). `combined.source`: `nav`, `fund_yield` ou `null`.
- `gap` (o motivo de "sem valor"): os de sempre (`no_dividends`,
  `no_fundamentals`, `loss`, `negative_equity`, `unit`, `unknown_fund_type`,
  `no_composition`, `no_market_rate`, `non_positive_target`, `no_reference`)
  e os desta rota:
  - `dividends_pending`: o histórico de dividendos do papel ainda não foi lido
    (a rodada do universo lê aos poucos); `no_dividends` passa a ser "lido, e
    sem pagamento nos últimos 5 anos" (no FII, "nos últimos 12 meses");
  - `fundamentals_pending`: os balanços (ou o informe do FII) ainda não foram
    lidos; `no_fundamentals`: lidos, e sem o que a conta pede.

  `unit` (Graham de uma unit: o preço é de uma cesta de ações, e o LPA é por
  ação; o Bazin da unit vale) é o mesmo motivo da Análise, de
  `GET /assets/{id}/references` e do teto.

### `GET /api/v1/market/us/{symbol}/references`

As referências de um papel dos EUA (ação ou REIT), em dólar. Pede a leitura da
SEC, como `GET /market/us/{symbol}`.

```json
{
  "symbol": "XREIT",
  "class": "us_reits",
  "currency": "USD",
  "price": 54.0,
  "price_as_of": "2026-12-09T20:00:00Z",
  "usd_brl": { "rate": 5.5, "as_of": "2026-12-09T20:00:00Z" },
  "bazin_yield_us": 3.0,
  "in_portfolio": false,
  "asset_id": null,
  "ceiling": null,
  "sec_reason": null,
  "bazin": { "value": 160.33, "gap": null, "annual_average": 4.81, "years": 5,
             "target_yield": 3.0, "windows": [{ "from": "…", "to": "…", "amount": 4.95 }] },
  "graham": { "value": null, "gap": "not_for_reit", "factor": 22.5, "eps": 1.12,
              "eps_basis": "ttm", "bvps": 27.4, "period_end": "2026-09-30", "shares": 870000000 },
  "combined": { "value": 160.33, "gap": null, "source": "bazin" }
}
```

- `class`: o da carteira; fora dela, `us_reits` pelo SIC 6798, senão
  `intl_stocks` (como `GET /market/us/{symbol}`).
- Valores em `currency` (dólar). `usd_brl` é o câmbio do dia (a tela mostra
  "≈ R$"); `null` sem ele.
- **Bazin** com a taxa própria dos EUA, `bazin_yield_us` (padrão 3% ao ano,
  editável em `PUT /analysis/rules`), sobre os dividendos **brutos** por ação do
  Yahoo (antes dos 30% retidos lá). Mesmas cinco janelas da B3.
- **Graham** pelo LPA diluído: `eps_basis` `ttm` (lucro dos controladores dos
  quatro trimestres mais novos ÷ ações diluídas médias do trimestre mais novo,
  da SEC) ou `annual` (sem os trimestres: o LPA diluído do último 10-K, como a
  empresa reporta); `bvps`: patrimônio dos controladores ÷ ações da capa do
  documento mais novo. Motivos: `not_for_reit` (REIT: a linha fica, com o
  porquê), `foreign_issuer` (20-F/40-F ou balanço em outra moeda),
  `share_classes` (mais de uma classe listada), `negative_equity`, `loss`,
  `no_fundamentals`, `fundamentals_pending` (a SEC ainda não foi lida).
- **Pelas duas** no REIT é só o Bazin.
- `ceiling`: o teto de valor próprio do papel na carteira do prefixo (nos EUA
  o teto é só por valor próprio); `null` fora da carteira e em "Todas".
- `sec_reason`: o estado da SEC (`pending`, `sec_disabled`, `not_in_sec`;
  `null` com a leitura pronta), o mesmo `reason` de `GET /market/us/{symbol}`.

## Estratégias de aporte

Os caminhos de aporte de um objetivo, a estratégia escolhida e o que o plano e
o registro do aporte ganham com ela. O método, as fórmulas e as marcas estão em
[`estrategias.md`](estrategias.md). Valem só **na carteira**: "Todas" não tem
meta por classe para dividir e responde `422 portfolio_required`. Todo valor é
em reais. Os percentuais vão de 0 a 100 e as distâncias são em pontos
percentuais. Números fictícios nos exemplos.

**A estratégia** (corpo de `PUT …/strategy` e campo `strategy` de
`POST /plans` e `POST /contributions`):

```json
{ "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100 }], "objective_id": "…" }
```

- `kind`: `balanced` (pela meta da carteira, o plano de sempre) ou `directed`
  (às classes, com a parte de cada uma). `basket` é recusado com
  `422 strategy_unavailable` (fase 2).
- `classes`: só no `directed`, de 1 a 7 classes, sem repetir. Cada `share` vai
  de 0,01 a 100, com até duas casas, e a soma dá 100.
- `objective_id`: opcional, um objetivo da carteira ou de "Todas" da mesma
  pessoa. De outro alcance ou inexistente, `404`.

Os erros respondem `422` com `code`:

- `strategy_class_required`: `directed` sem classes;
- `shares_must_sum_100`: as partes não somam 100;
- `validation_failed`: classe repetida, parte fora da faixa, ou `balanced` com
  classes;
- `strategy_unavailable`: `basket`.

A resposta devolve a estratégia normalizada:
`{ "kind", "classes": [{ "asset_class", "share" }], "objective_id" }`
(`classes` vazio no balanceado).

### `GET /api/v1/objectives/{id}/strategies`

Os caminhos lado a lado, numa chamada só. Não grava nada. O objetivo precisa
ser da carteira (`404` se não for).

Consulta (tudo opcional):

- `deadline=AAAA-MM`: o prazo da conta inversa, "só para ver" (não é gravado).
  O mês de hoje ou antes responde `422 deadline_in_the_past`; outro formato,
  `422 validation_failed`. Sem ele vale o prazo guardado no objetivo
  (`target_date`), como no `GET /objectives/{id}/need`; sem prazo nenhum,
  `required_contribution` vem `null`.
- `amount`: o aporte de hoje dos efeitos `goal_effect_once`. O padrão é o
  aporte das premissas.
- `directed=<classe>`: repetível, ou separado por vírgula, até 7. Sem ele, há
  um direcionado por classe com meta ou valor na carteira, na ordem das
  classes. Cada direcionado vai inteiro (100%) à classe.
- `mix=br_reits:60,br_stocks:40`: o sob medida, validado como acima.
- Um parâmetro desconhecido responde `422`.

```json
{
  "objective": { "id": "…", "kind": "monthly_income", "asset_class": null, "income_mode": "average", "target": 500.0, "achieved": false },
  "today": "2026-12-04", "amount": 1500.0, "deadline": "2028-12", "deadline_months": 24,
  "deadline_source": "saved", "saved_deadline": "2028-12", "deadline_passed": false,
  "assumptions": { "…": "como em GET /objectives" },
  "capacity": { "…": "como income_capacity em GET /objectives" },
  "received": 402.0,
  "received_eta": null,
  "distance_now": 1.52,
  "back_to_target_now": { "amount": 1300.0, "needs_selling": [] },
  "classes": [{ "asset_class": "br_reits", "value": 14200.0, "percent": 41.52, "target_percent": 40.0 }],
  "strategies": [
    {
      "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100.0 }], "objective_id": null,
      "custom": false, "chosen": true,
      "net_yield_percent": 0.85, "net_yield_12m_percent": 0.85,
      "capital": { "capital": 676275.01, "reason": null, "capital_12m": 676275.01, "reason_12m": null,
                   "binding_months": [], "uncovered_months": [], "unallocated": 0.0 },
      "capital_other_mode": { "capital": 695800.0, "…": "o capital no outro modo da meta de renda" },
      "bases_diverge": false,
      "eta": { "pessimistic": { "today": { "state": "eta", "months": 613, "month": "2078-01", "ceiling": null }, "nominal": { "…": "…" } },
               "base": { "…": "…" }, "optimistic": { "…": "…" } },
      "eta_12m": { "…": "…" },
      "required_contribution": { "today": { "amount": 534.73, "already_enough": true, "reason": null }, "nominal": { "…": "…" } },
      "required_contribution_12m": { "…": "…" },
      "goal_effect_once": { "…": "o efeito de um aporte de amount, abaixo" },
      "goal_effect_path": { "…": "o efeito do caminho inteiro até o capital" },
      "buys": [{ "asset_id": "…", "symbol": "KNRI11", "asset_class": "br_reits", "value_once": 1420.0, "value_path": 676275.01 }],
      "notices": [],
      "curve": [{ "months": 0, "month": "2026-12", "base": 23.75, "base_today": 23.75 },
                { "months": 6, "month": "2027-06", "base": 32.4, "base_today": 31.73 }],
      "headline": {
        "basis": "average", "capital": 676275.01, "monthly": 1500.0,
        "time": { "today": { "months": 613, "date": "2078-01", "from": "2071-05", "to": null },
                  "nominal": { "months": 640, "date": "2080-04", "from": "2073-02", "to": null } },
        "received": { "months": 624, "date": "2078-12" },
        "contributed": 919500.0, "deadline_monthly": 534.73
      }
    }
  ],
  "assets": [
    { "asset_id": "…", "symbol": "KNRI11", "asset_class": "br_reits", "price": 142.0,
      "windows": [1.2, 1.2, 1.2, 1.2, 1.2], "years": 5, "average_gross": 1.2, "recent_gross": 1.2,
      "net_factor": 1.0, "unit_income": 1.2, "unit_income_12m": 1.2,
      "yield_percent": 0.85, "yield_12m_percent": 0.85, "marks": [], "payer": "pays", "in_strategies": [0, 1] }
  ],
  "chosen": { "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100.0 }], "objective_id": "…" },
  "sources": { "income_updated_at": "…", "quotes_updated_at": "…", "tax_rule_year": 2026 },
  "sensitivity": [
    { "rate_percent": 0.85, "path": 2, "premise": false, "capital": 676275.0, "required_contribution": 534.73,
      "eta": { "state": "eta", "months": 613, "month": "2078-01", "ceiling": null } },
    { "rate_percent": 4.0, "path": null, "premise": false, "capital": 142875.0, "required_contribution": 120.5,
      "eta": { "…": "…" } }
  ]
}
```

- `deadline`, `deadline_source` (`query`, "só para ver"; `saved`, o guardado;
  `null` sem prazo), `saved_deadline` e `deadline_passed` (o prazo guardado é
  o mês de hoje ou já passou: sem conta), como no `/need`. `deadline_months`:
  os meses até o prazo (`null` sem conta).
- `strategies`: o balanceado primeiro, depois um direcionado por classe, o sob
  medida (`custom: true`) e, se não estiver no quadro, a estratégia escolhida
  (também `custom`). `chosen` marca a escolhida do objetivo.
- `net_yield_percent`: o rendimento líquido do dinheiro novo no caminho, em %
  ao ano, no caminho até o capital ou num aporte de prova (`amount`, ou
  R$ 10.000 sem aporte).
- `capital`: o capital à vista no modo do objetivo (renda média, piso ou
  valor), nas duas bases.
  - `capital_other_mode`: só na meta de renda, o capital no outro modo.
  - `binding_months` / `uncovered_months`: no piso, os meses (1 a 12) que
    decidem o capital e os que a estratégia não paga.
  - Sem capital, `capital` vem `null` e `reason` diz o motivo:
    - `no_yield`: o caminho não compra renda;
    - `nothing_to_buy`: não há o que comprar;
    - `not_reached`: nem R$ 1 bilhão chega, com `unallocated`;
    - `uncovered_months`;
    - `not_this_objective`: um direcionado que não passa pela classe da meta
      de classe.
  - `already_there` vem com `capital: 0`.
- `bases_diverge`: os capitais das duas bases diferem mais de 10%.
- `eta`: os três cenários × duas leituras da meta (`today`, reais de hoje;
  `nominal`, da época), no formato de `projection`, com o aporte das
  premissas e o rendimento do caminho. No piso, a renda tem dois calendários:
  o da carteira e o do dinheiro novo. `null` sem rendimento ou em
  `not_this_objective`.
- `required_contribution`: o aporte por mês para o prazo, no cenário base.
  Sem conta, `amount: null` e `reason` (`no_yield`, `uncovered_month`,
  `out_of_reach`), como em `GET /objectives/{id}/need`.
- `buys`: o que cada caminho compra, no aporte de hoje (`value_once`, cotas
  inteiras) e no caminho inteiro (`value_path`, sem arredondar).
- **Objetivo de renda: quem não paga provento fica fora de todo caminho.** O
  ativo cujo `payer` não é `pays` nem `young` (a regra de
  [`estrategias.md`](estrategias.md), § "Quem paga provento") nunca recebe no
  balanceado, nos direcionados, no sob medida nem na cesta, e guarda o espaço
  dele na classe (a renda de hoje não muda). A Renda Fixa sem renda por cota
  (Tesouro, CDB, LCI) não paga: o direcionado a ela vem com `capital.reason:
  no_yield` e o aviso `class_blocked` com `reason: excluded` em `notices`.
  Isso vale também com a meta já coberta pela previsão. O caminho nunca vem
  `already_there`: sai com `capital` e `capital_12m` `null`, `no_yield` nos
  dois modos, `eta` `null`, `curve` vazia e `required_contribution` com
  `reason: no_yield`. Vale igual em `POST /plans` e `POST /plans/paths` com
  `objective_id` de um objetivo de renda. Sem objetivo de renda, nada muda.
- `headline`: Valor e Tempo do caminho, já pela base do objetivo (previsão,
  cenário base). `null` só em `not_this_objective`.
  - `basis`: `average`, `floor` ou `value`, a base do objetivo.
  - `capital`: o que falta investir à vista neste caminho (o `capital.capital`
    do modo do objetivo); no patrimônio, o mesmo em todo caminho. `null` sem
    capital, com o motivo em `capital.reason`.
  - `monthly`: o aporte por mês da premissa.
  - `time`: quando a previsão chega com esse aporte, em `today` (meta em reais
    de hoje) e `nominal` (da época): `months`, `date` (`AAAA-MM`), `from` (o
    otimista) e `to` (o pessimista). `from` e `to` vêm `null` quando aquele
    cenário não chega em 100 anos; `time` vem `null` quando o base não chega
    numa das leituras, ou o caminho não tem prazo (`eta: null`).
  - `received`: só na renda, quando os 12 meses fechados **recebidos** chegam à
    meta neste caminho (`months`, `date`). A janela parte do recebido de
    verdade e cada mês novo entra com o que a simulação do caminho paga nele
    (a renda média do mês; no piso, com os dois calendários), em reais de
    hoje. Chega depois da previsão: a janela precisa se encher da renda nova.
    `null` no patrimônio e na classe, ou quando não chega em 100 anos.
  - `contributed`: `monthly × time.today.months`; `null` sem `time`.
  - `deadline_monthly`: o aporte por mês até o prazo (o
    `required_contribution.today.amount`); `null` sem prazo ou sem conta.
- `curve`: o cenário base do caminho mês a mês, com o aporte das premissas e
  o rendimento do caminho (pela média de até 5 anos): a renda média por mês, o
  menor mês dos 12 seguintes (piso, com os dois calendários) ou o valor. A
  grade de meses é a mesma em todos os caminhos: de hoje até um ano depois da
  data mais distante entre o base de cada caminho (nas duas leituras) e o
  prazo, como a `curve` de `GET /objectives`. `base` em reais da época,
  `base_today` em reais de hoje. Vazia sem rendimento ou em
  `not_this_objective`.
- `sensitivity`: o "e se", no cenário base com a meta em reais de hoje, em
  ordem de taxa. Na meta de renda, o rendimento do dinheiro novo a 4, 6, 8, 10
  e 12% ao ano (`path: null`), com o capital à vista, o aporte para o prazo e o
  prazo com o aporte das premissas (a conta do `/need`), e uma linha por
  caminho que rende (`path`: o índice em `strategies`), com os números do
  próprio caminho. No valor e na classe, a rentabilidade real a 0, 2, 4, 6 e
  8% e a da premissa (`premise: true`), sem `capital`.
  `required_contribution` vem `null` sem prazo ou sem conta.
- `assets`: o rendimento do cenário de cada ativo que paga (ou que algum
  caminho compra).
  - `windows`: o bruto por cota de hoje, da janela mais nova (os 12 meses)
    para a mais velha. `null` é uma janela sem dado; 0 é uma janela sem
    pagamento.
  - `marks`: `{ code, percent, years, window, amount, yahoo, b3 }`, com os
    códigos de [`estrategias.md`](estrategias.md).
  - `average_gross`: a média bruta das janelas inteiras; `null` sem nenhuma
    (o que nunca pagou ou paga há menos de um ano).
  - `in_strategies`: os índices em `strategies` dos caminhos que compram o
    ativo.
  - `payer`: se o ativo paga provento (`pays`, `young`, `stopped`,
    `never_paid`, `unknown`). No objetivo de renda vêm todos os ativos da
    carteira, mesmo os que não pagam (com `in_strategies` vazio), para a tela
    dizer quantos e quais ficaram fora.

**O efeito na meta da carteira** (`goal_effect`, `goal_effect_once`,
`goal_effect_path`):

```json
{
  "invested": 1420.0, "unallocated": 0.0,
  "distance_before": 1.52, "distance_after": 3.85, "verdict": "farther",
  "turning_point": null, "moves_away_from_start": true,
  "back_to_target_before": 1300.0, "back_to_target_after": 3430.0, "needs_selling_after": [],
  "largest_asset_after": { "asset_id": "…", "symbol": "KNRI11", "percent": 43.85 },
  "max_asset_percent": null, "top_payers_percent_after": 100.0,
  "income_added": 1.0, "income_added_12m": 1.0, "income_after": 24.75, "income_after_12m": 24.75,
  "floor_after": 11.0, "floor_after_12m": 11.0,
  "months_after": [11.0, 52.25, 11.0, 11.0, 52.25, 11.0, 11.0, 52.25, 11.0, 11.0, 52.25, 11.0],
  "classes": [{ "asset_class": "br_reits", "target_percent": 40.0, "percent_before": 41.52, "percent_after": 43.85, "added": 1420.0 }]
}
```

- `distance_*`: `D` em p.p. (`null` sem metas por classe). `verdict` vale
  `closer`, `farther` ou `unchanged` (abaixo de 0,05 p.p.).
- `turning_point`: só no direcionado a uma classe abaixo da meta, até quanto
  ele aproxima. `moves_away_from_start`: a classe já estava na meta ou acima.
- `back_to_target_*`: o menor aporte que leva todas as classes de volta à meta
  só comprando. `needs_selling_after`: classes com meta zero acima dela.
- `top_payers_percent_after`: a parte da renda do cenário que vem dos 3
  maiores pagadores.
- `income_*` e `floor_*`: a renda média por mês e o piso depois, nas duas
  bases. `months_after`: cada mês depois, pelo cenário.

### `PUT /api/v1/objectives/{id}/strategy` e `DELETE /api/v1/objectives/{id}/strategy`

O `PUT` guarda a estratégia escolhida do objetivo (uma por objetivo, tabela
`objective_strategies`) e responde `200` com a estratégia normalizada.
`objective_id` no corpo, se vier, precisa ser o do caminho. O `DELETE` tira a
escolha e responde `204`, mesmo sem escolha guardada. Objetivo de outro
alcance: `404`. Apagar o objetivo apaga a escolha. `GET /objectives` traz a
escolha em `strategy` (`null` sem escolha).

### `GET /api/v1/objectives`: o que a estratégia soma

- `strategy`: a estratégia escolhida, ou `null`.
- `income_capacity`: só na meta de renda.
- `received` e `received_eta` (só em Estratégias, na meta de renda): o recebido
  nos 12 meses fechados no modo da meta e quando ele chega lá só com os ativos
  de hoje, como em `GET /objectives`. Com a capacidade na meta, todo caminho
  de renda vem com capital 0 (`already_there`), `eta` `reached` e a curva,
  mesmo rendendo pouco. O direcionado a uma classe onde ninguém paga provento
  continua `no_yield` (abaixo).

  ```json
  { "monthly": 23.75, "monthly_12m": 23.75, "floor": 11.0, "floor_12m": 11.0, "floor_month": 1,
    "months": [11.0, 52.25, "…"], "months_12m": ["…"], "covered_months": 0,
    "missing": 476.25, "missing_12m": 476.25, "bases_diverge": false,
    "stopped": [], "history_pending": [], "insufficient_history": [], "never_paid": [], "no_data": [] }
  ```

  - `monthly`: a renda média por mês pela média de até 5 anos (`I0`).
  - `floor`: o mês mais fraco, e `floor_month` diz qual é (1 a 12).
  - `missing`: o que faltaria pela previsão, no modo da meta (negativo não:
    zero quando a previsão cobre a meta).
  - `stopped`, `history_pending`, `insufficient_history`, `never_paid`: os
    ativos com essas marcas (`insufficient_history` conta os 12 meses;
    `never_paid` conta zero).
  - `no_data`: os ativos que pagam provento e ficaram sem fonte nenhuma.
- Na meta de renda, `assumptions` muda assim:
  - `starting_income` passa a ser `I0`;
  - `income_yield_source` ganha `scenario`: o rendimento do dinheiro novo no
    caminho balanceado ([`projecao.md`](projecao.md), "A meta de renda pela
    média de até 5 anos");
  - entram `starting_income_12m` e `income_yield_12m_percent`, a mesma conta
    pelos 12 meses. Os dois vêm `null` fora da meta de renda.

### `POST /api/v1/plans/paths`

O mesmo valor em cada caminho, numa chamada só (o painel "O mesmo valor em
cada caminho" do Aportar). Não grava nada; "Todas" responde
`422 portfolio_required`. O assistente lê o mesmo pelo MCP (`compare_paths`).

```json
{ "amount": 1500, "mix": [{ "asset_class": "br_reits", "share": 60 }, { "asset_class": "br_stocks", "share": 40 }],
  "basket": [{ "asset_class": "br_reits", "share": 100 }], "objective_id": "…" }
```

- `amount`: de 0 a 10^15 (fora disso, `422 validation_failed`).
- `mix`: opcional, o direcionado sob medida, validado como a estratégia.
- `basket`: opcional, as classes da cesta (validadas como a estratégia). Sem
  ele, as classes que servem à cesta e têm meta ou valor, pela meta. Sem
  nenhuma, não há linha da cesta.
- `objective_id`: opcional, o objetivo do aporte. Num objetivo de renda, quem
  não paga provento fica fora de todo caminho e da cesta (ver
  `GET /objectives/{id}/strategies`). Objetivo de outra pessoa: `404`.

```json
{
  "amount": 1500.0,
  "paths": [
    { "strategy": { "kind": "balanced", "classes": [], "objective_id": null }, "custom": false,
      "goal_effect": { "…": "como em POST /plans" } },
    { "strategy": { "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100.0 }], "objective_id": null },
      "custom": false, "goal_effect": { "…": "…" } }
  ]
}
```

- `paths`: na ordem do quadro de Estratégias. Primeiro o balanceado, depois um
  direcionado por classe com meta ou valor, a cesta (`kind: "basket"`, só os
  membros da carteira recebem, com a regra da parte que não compra) e, com
  `mix`, o sob medida (`custom: true`). Cada `goal_effect` é o de `POST /plans` com aquela
  estratégia e o mesmo valor (cotas inteiras): investido, distância depois,
  veredito e a renda que entra nas duas bases.

### `POST /api/v1/plans` com `strategy`

Sem `strategy`, ou com `balanced`, os campos de sempre saem **iguais** aos do
plano do motor. O teste de contrato compara campo a campo. Com `directed`, o
plano é o do direcionado ([`alocacao.md`](alocacao.md), "Estratégias: o motor
com outra meta"). `classes[]` continua medido contra a meta de verdade. A
resposta soma quatro campos aos de sempre:

```json
{
  "…": "os campos de sempre",
  "strategy": { "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100.0 }], "objective_id": "…" },
  "goal_effect": { "…": "como acima, sobre o que o plano compra" },
  "objective_effects": [{
    "objective_id": "…", "kind": "monthly_income", "asset_class": null, "income_mode": "average", "scope": "portfolio",
    "target": 500.0, "before": 23.75, "after": 24.75, "missing_after": 475.25,
    "before_12m": 23.75, "after_12m": 24.75,
    "projection_before": { "today": { "state": "eta", "…": "…" }, "nominal": { "…": "…" } },
    "projection_after": { "today": { "…": "…" }, "nominal": { "…": "…" } }
  }],
  "study": []
}
```

- `objective_effects`: os objetivos ativos da carteira (`scope: "portfolio"`)
  e os de "Todas" (`scope: "all"`), de todo tipo, antes e depois das compras.
  - Na renda, `before` e `after` são a medida do modo pelo cenário: a média
    por mês ou o piso. `before_12m` e `after_12m` são pelos 12 meses.
  - No valor, a medida é o patrimônio ou o valor da classe.
  - `projection_*`: o cenário base, nas duas leituras.
- `study`: os membros de fora da carteira quando a estratégia é a cesta (ver
  [A cesta pelos seus critérios](#a-cesta-pelos-seus-critérios)); nos outros caminhos, vazio.

### `POST /api/v1/contributions` com `strategy`

Aceita o mesmo `strategy` (opcional). O servidor **não confia** em número do
cliente. No registro, ele lê a carteira de antes, soma os itens de fato
comprados e grava no aporte (migração `0057`): a estratégia, `objective_id`, a
distância da meta antes e depois e a medida do objetivo escolhido antes e
depois (renda média ou piso pelo cenário, ou valor).

`POST` e `GET /contributions` devolvem `strategy` em cada aporte:

```json
{ "kind": "directed", "classes": [{ "asset_class": "br_reits", "share": 100.0 }], "objective_id": "…",
  "goal_distance_before": 1.52, "goal_distance_after": 2.31, "objective_before": 23.75, "objective_after": 24.25 }
```

Os aportes sem estratégia, inclusive os de antes desta versão, vêm com
`strategy: null`. Se o objetivo for apagado depois, `objective_id` vira `null`
e o resto fica.

## A cesta pelos seus critérios

A regra está em [`estrategias.md`](estrategias.md), "A cesta pelos seus critérios". Os números saem
em JSON como números, e os percentuais vêm em %, com duas casas. As linhas vêm **pelo ticker**.
Nenhuma resposta usa "recomendado" ou "melhor". Quem está fora da carteira sempre traz
`needs_study: true`: precisa ser estudado e ter todas as perguntas respondidas antes de qualquer
aporte.

`criteria` ("Seus critérios" de um ativo, a mesma conta dentro e fora da carteira):

```json
{ "scale": "real_estate", "yes": 5, "no": 1, "no_data": 0, "out_of_scale": 0, "rules": 6, "answered": 6,
  "calculable_score": 4, "adherence_percent": 83.33, "coverage_percent": 100.0, "sufficient": true,
  "in_portfolio": false, "full_score": null, "full_score_range": { "min": -1, "max": 9 }, "questions": 11 }
```

- `scale`: `stocks`, `real_estate` ou `etf`.
- `adherence_percent` e `coverage_percent` vêm `null` sem regra na escala.
- `full_score` só vem na carteira com avaliação. `full_score_range` vem `null` com nota manual.
- Sem questionário (cripto, renda fixa), `criteria: null`.

### `GET`/`PUT /api/v1/settings/strategy`

São os números da cesta, da pessoa (sem prefixo de carteira, migração `0060`):
`{ "basket_size": 5, "min_liquidity": 1000000.0, "max_per_segment": 2 }`.

O `PUT` leva os três campos e nada mais:

- `basket_size`: de 3 a 10;
- `min_liquidity`: a partir de 0, com até 2 casas, como número ou texto;
- `max_per_segment`: de 1 a 10.

Fora disso, `422 validation`.

### `GET /api/v1/strategies/candidates?class=br_reits&objective_id=…&page=1&page_size=1000`

A régua inteira de uma classe, com candidatos de quatro origens:

1. os ativos da carteira na classe;
2. o universo da B3 (ações e units em `br_stocks`, FIIs em `br_reits`);
3. os ETFs da lista da B3 cuja classe sugerida é a pedida (`br_stocks`, `intl_stocks`,
   `fixed_income`, `crypto`; ver [`dados-etf.md`](dados-etf.md));
4. os papéis da lista de estudo dos EUA da pessoa na classe (`intl_stocks`, `us_reits`).

Detalhes:

- Aceita o prefixo de carteira e "Todas" (lá, "na carteira" é estar em alguma).
- `class` é obrigatório.
- Classe sem régua: todas as linhas vêm `excluded` com `no_calculable_score`.
- Objetivo de renda em `objective_id` liga `stopped`, `insufficient_history` e `no_income_data`
  (quem não paga provento sai da cesta, pela regra única de `payer`). Objetivo de outra pessoa ou
  de outra carteira dá 404.
- A regra "só para ver": `basket_size`, `min_liquidity` e `max_per_segment` na consulta montam a
  cesta com esses números sem gravar (`preview: true`, e `settings` traz os números usados). Os
  três vão juntos e passam pelas mesmas conferências do `PUT`; faltando um ou fora da faixa,
  `422 validation`.

Filtros, todos opcionais, combinados com E e aplicados em memória sobre a cesta montada (a cesta
não muda com eles). Parâmetro desconhecido e valor fora da lista dão `422 validation`.

| param | valores | o que mantém |
|---|---|---|
| `answers` | `all` (padrão), `without_no` | `criteria` presente e `no` zero, **ou** membro (`selected`), **ou** `in_portfolio`: o membro e o da carteira com um "Não" ficam à vista |
| `payer` | `all` (padrão), `paying` | `payer` `pays` ou `young`, sem exceção para membro ou carteira |
| `holding` | `all` (padrão), `in`, `out` | na carteira, ou fora |
| `status` | `all` (padrão), `members`, `excluded` | `members`: `selected`; `excluded`: com `excluded_reason` |
| `reason` | um código de `excluded_reason` | só os de fora por esse motivo |
| `q` | texto | contém, sem diferenciar maiúscula, no ticker ou no nome |

A ordem: `sort` e `direction` ([Ordenar no servidor](#ordenar-no-servidor)).
O `order` de antes saiu (agora é `422`, parâmetro desconhecido).

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `rule` (padrão) | a ordem da regra da cesta, abaixo | `asc` |
| `symbol` | o ticker (texto) | `asc` |
| `no` | `criteria.no` | `desc` |
| `adherence` | `criteria.adherence_percent` | `desc` |
| `full_score` | na carteira, `criteria.full_score`; fora, o máximo de `criteria.full_score_range` | `desc` |
| `yield` | `yield_percent` | `desc` |
| `yield_12m` | `yield_12m_percent` | `desc` |
| `liquidity` | `liquidity` | `desc` |

Sem o número, no fim nos dois sentidos; empate, a ordem da regra. A ordem vale
sobre a classe inteira filtrada, antes da página.

A ordem `rule` é a da regra da cesta, em quatro grupos:

1. os membros, pela posição na caminhada (`rank`);
2. os elegíveis que sobraram quando a cesta encheu (`status: eligible`);
3. os pulados pela diversificação (`skipped`);
4. os de fora (`excluded`).

Dentro de cada grupo vale a ordem fixa da caminhada: aderência ↓, cobertura ↓, quem está na carteira
antes, liquidez ↓ (sem o dado no fim), ticker ↑. Até a versão anterior, tudo depois dos membros vinha
pelo ticker.

A página (`page`, `page_size`; sem `page_size`, 1000) vem depois dos filtros e da ordem.

```json
{
  "asset_class": "br_reits", "objective_id": null, "income_objective": false,
  "settings": { "basket_size": 5, "min_liquidity": 1000000.0, "max_per_segment": 2 }, "preview": false,
  "criteria_count": 6, "total": 8, "matched": 8,
  "facets": { "total": 8, "members": 5, "in_portfolio": 1, "without_no": 7, "paying": 5,
              "answers_out": { "with_no": 1, "no_criteria": 0 },
              "answers_out_paying": { "with_no": 1, "no_criteria": 0 },
              "reasons": [{ "key": "insufficient_data", "count": 1 }, { "key": "low_liquidity", "count": 1 },
                          { "key": "negative_calculable_score", "count": 1 }],
              "scales": [{ "scale": "real_estate", "rules": 6 }] },
  "members": 5, "eligible": 5, "excluded": 3, "incomplete": false,
  "page": 1, "page_size": 1000,
  "rows": [{
    "symbol": "AAAA11", "market": "b3", "name": "FII AAAA FICTICIO", "kind": "fund", "asset_class": "br_reits",
    "in_portfolio": false, "asset_id": null, "needs_study": true, "criteria": { "…": "como acima" },
    "liquidity": 3000000.0, "price": 100.0, "price_date": "2026-12-04", "issuer": "AAAA", "segment": "Tijolo · Lajes",
    "yield_percent": 1.0, "yield_12m_percent": 1.0, "windows": [1.0, 1.0, 1.0, 1.0, 1.0], "years": 5,
    "marks": [], "income_pending": false,
    "status": "selected", "selected": true, "rank": 2, "excluded_reason": null, "skipped_reason": null,
    "weight_percent": 20.0, "payer": "pays"
  }]
}
```

- `total`: a classe inteira. `matched`: as linhas depois dos filtros, antes da página.
- `facets`: as contagens dos chips, sempre sobre a classe inteira e sem filtro nenhum. `without_no`
  e `paying` contam o que `answers=without_no` e `payer=paying` manteriam; `reasons` traz os
  motivos de fora com pelo menos uma linha, do que tem mais linhas ao que tem menos (empate pelo
  código).
- `facets.answers_out`: o que `answers=without_no` tira, separado pelo porquê. `with_no` é quem tem
  algum "Não" na régua; `no_criteria`, quem não tem régua (`criteria` nulo, sem parte calculável).
  Membro e da carteira nunca contam, porque o filtro não os tira. `with_no + no_criteria` é
  `total − without_no`.
- `facets.answers_out_paying`: o mesmo, só entre os que `payer=paying` mantém. Serve à frase do
  objetivo de renda, que conta em sequência: primeiro os que não pagam, depois as respostas.
  `answers_out` e `answers_out_paying` são campos novos; o resto da resposta não mudou.
- `facets.scales`: as réguas da classe inteira, uma por questionário (`stocks`, `real_estate`, `etf`,
  `us_stocks`, `us_reits`, `us_etf`, nessa ordem), com o máximo de regras entre as linhas medidas por
  ela. O título ("pelos seus 6 critérios calculáveis") e o chip da classe leem daqui, porque a
  página vem cortada pelos filtros e as linhas dela não dizem a régua inteira.
- `payer`: se o papel paga provento, pela regra única de [`estrategias.md`](estrategias.md) (§ "Quem
  paga provento"): `pays`, `young` (paga há menos de um ano), `stopped`, `never_paid` ou `unknown`
  (sem dado). Independe do motivo de fora: um papel `low_liquidity` ainda diz se paga.

- `kind`: `stock`, `unit`, `fund` ou `etf` na B3; `stock`, `reit` ou `etf` nos EUA; `null` só para
  ativo da carteira sem tipo conhecido.
- `market`: `b3` ou `us`. O preço vem em reais (nos EUA, a cotação guardada vezes o câmbio do dia).
- `issuer`: um papel por emissor. B3: os quatro primeiros caracteres do ticker. ETF:
  `index:<código>` quando o índice é reconhecido, senão `manager:<gestora>`, senão `etf:<sigla>`.
  EUA: `cik:<CIK da SEC>`, ou o símbolo enquanto a SEC não foi lida.
- `segment`: o teto por segmento. FII: tipo · segmento; ação: subsetor; ETF: o tipo (amplo,
  setorial, renda fixa, cripto); empresa dos EUA: `SIC` de dois dígitos; REIT e ETF dos EUA: `null`.
- `status`: `selected`, `skipped`, `eligible` (sobrou depois de encher) ou `excluded`.
- `skipped_reason`: `{ "code": "same_issuer", "same_issuer_as": "…" }`,
  `{ "code": "same_index", "same_index_as": "…" }` (outro ETF do mesmo índice já entrou) ou
  `{ "code": "segment_full", "segment": "…" }`.
- `reading` (só nos EUA, ausente quando pronta): `pending` (a primeira leitura da SEC ainda não
  terminou), `sec_disabled` (sem `SEC_USER_AGENT`) ou `no_sec_data` (a SEC não tem o papel), os
  mesmos estados de `GET /study-list`.
- `excluded_reason`: os códigos de [`estrategias.md`](estrategias.md), com `no_income_data` (no
  objetivo de renda, sem dado de provento para dizer se paga).
- `rank`: a posição na caminhada, só de quem entrou.
- `weight_percent`: a parte na classe no cenário.
- `income_pending`: a renda por cota (`market_income`) ainda não foi lida. Sem rendimento na conta,
  o papel não sai da cesta. O papel que o Yahoo não tem (a busca deu 404) não
  fica pendente: vem com a marca `no_source_history` e sem rendimento.

### Em `GET /api/v1/objectives/{id}/strategies`

Há uma entrada `kind: "basket"`, depois dos direcionados e antes do sob medida. Nas outras
entradas, `basket: null`.

- As classes vêm de `basket=classe:parte,…` na consulta (então `custom: true`), senão das da cesta
  escolhida, senão das classes com régua que têm meta ou valor, com as partes pela meta.
- O capital, o prazo e o rendimento contam os membros de fora em partes iguais.
- `buys` só tem ativos da carteira.
- `strategy.symbols` traz os membros.

```json
"basket": { "in_portfolio": 1, "outside": 4,
  "classes": [{ "asset_class": "br_reits", "share": 100.0, "total": 8, "eligible": 5, "incomplete": false,
                "members": [{ "…": "linhas como as de /strategies/candidates" }] }] }
```

### `POST /api/v1/plans` e `POST /api/v1/contributions` com `kind: "basket"`

`"strategy": { "kind": "basket", "classes": [{ "asset_class": "br_reits", "share": "100" }], "objective_id": "…" }`

As validações são as do direcionado (`strategy_class_required`, `shares_must_sum_100`).

- `items`: só membros que já estão na carteira e têm nota (o motor de sempre). Ativo de fora
  **nunca** aparece em `items`.
- `study`: os membros de fora, sem valor, no formato
  `{ "symbol", "market", "asset_class", "name", "kind", "needs_study": true, "criteria", "yield_percent", "yield_12m_percent", "windows", "years", "marks", "income_pending", "reading"? }`,
  das quatro origens (ação, unit e FII do universo, ETF da B3, papel da lista de estudo).
  Nos outros caminhos, `study` vem vazio.
- O aporte registrado grava em `strategy_params` as classes e os `symbols` do dia, e
  `GET /contributions` devolve `strategy.symbols`.
- `PUT /objectives/{id}/strategy` aceita `basket` e guarda as classes. Os membros são sempre os de
  agora.

### Em `POST /api/v1/market/screen`

- Cada linha ganha `criteria`.
- Os critérios aceitam `adherence_min` e `coverage_min`, em % de 0 a 100. Vêm vazios por padrão, e
  quem não tem o número não passa.
- `sort: "criteria"` ordena pela aderência, com quem não tem dado no fim.
- A ordem padrão continua `symbol`.
- O título é a contagem: `total` de `facets.universe`.

### `GET /api/v1/market/assets/{symbol}/criteria` e `GET /api/v1/market/us/{symbol}/criteria?class=intl_stocks|us_reits`

A ficha "Seus critérios", da pessoa (sem prefixo de carteira). Na B3, vale para ação, unit ou FII do
universo, para ETF da lista da B3 (pela régua de ETF da classe sugerida) ou para ativo da pessoa;
fora disso, 404. Nos EUA, a classe padrão é `intl_stocks`, e outra classe dá 422; o questionário é
o do mesmo papel cadastrado na classe (ETF pelo tipo do Yahoo), e `reading` vem como nas linhas
da régua.

```json
{ "symbol": "AAAA11", "market": "b3", "asset_class": "br_reits", "in_portfolio": false, "asset_id": null,
  "needs_study": true, "criteria": { "…": "como acima" },
  "questions": [{ "question_id": "…", "checklist": "real_estate", "prompt": "(o texto da pessoa)",
                  "rule": "vacancy_below_10", "rule_label": "…", "answer": true, "placement": "yes",
                  "reason": null, "evidence": { "…": "…" }, "computed_at": "…" }],
  "manual_questions": 5 }
```

`placement` é `yes`, `no`, `no_data` ou `out_of_scale`.

`off_class`, só no ETF da lista da B3 que não cabe em classe nenhuma:
`precious_metal` (ouro, prata), `commodity` (futuro de boi gordo, milho,
petróleo) ou `currency` (dólar). Ele fica fora da cesta e da régua das
classes, e `asset_class` é a do questionário (a que o nome daria). Ausente no
resto. Ver [`estrategias.md`](estrategias.md#o-etf-da-b3-na-régua).

## Respostas do questionário: estudo, histórico e Desfazer

A pessoa responde o questionário de um ativo **fora da carteira** (seguido da
B3 ou da lista de estudo dos EUA) na Página do ativo ou por um assistente de IA
([mcp.md](mcp.md)). São as **respostas de estudo**: da pessoa, por mercado e
símbolo, separadas das da carteira (que são por ativo de cada carteira e mudam a
nota do aporte). Toda resposta dada à mão, de estudo ou de carteira, entra no
**histórico**, com antes e depois, origem, cliente, nota curta e lote; qualquer
mudança e qualquer lote se desfazem. Nada apaga o histórico.

Rotas da pessoa (sem prefixo de carteira). "Na carteira" é estar em qualquer
carteira da pessoa. Nenhuma rota daqui vai à rede: as respostas do dado público
vêm do cache das respostas automáticas.

### O questionário de um ativo

- B3 (ação, unit, FII do universo do mercado, ou qualquer papel da B3 que está
  numa carteira): ação e unit usam o questionário de empresas (`stocks`), FII o
  de imóveis (`real_estate`). Fora do universo e fora da carteira: `404`.
- EUA: o da lista de estudo (ou o da carteira), pela classe: `intl_stocks`
  (padrão) ou `us_reits`, com o ETF pelo tipo do Yahoo, como em
  `GET /market/us/{symbol}/criteria?class=`. A classe guardada na lista de estudo
  vence a do pedido.
- Na carteira: o questionário do ativo (o "Trocar tipo" vale). Com o mesmo
  símbolo em mais de uma carteira, a leitura mostra o da primeira (pela ordem
  das carteiras) e a escrita do assistente grava em todas que têm a pergunta.

A pergunta respondida tem de ser da pessoa e de um checklist do questionário do
ativo; outra é `422`.

### `GET /api/v1/market/assets/{symbol}/answers` e `GET /api/v1/market/us/{symbol}/answers?class=intl_stocks|us_reits`

```json
{
  "symbol": "FORT3", "market": "b3", "asset_class": "br_stocks",
  "questionnaire": "stocks",
  "followed": true, "in_portfolio": false, "asset_id": null,
  "auto_follow_on_answer": false,
  "questions": [{
    "question_id": "…", "checklist": "stocks", "order": 1,
    "prompt": "Pergunta fictícia 1?",
    "rule": "roe_avg", "rule_label": "…",
    "auto": { "answer": true, "reason": null, "evidence": { "…": "…" }, "computed_at": "…" },
    "mine": { "answer": false, "origin": "mcp", "client_name": "Claude",
              "note": "Motivo curto em texto simples.", "at": "2026-12-09T17:32:00Z" },
    "effective": false,
    "last_event_id": "…"
  }],
  "counts": { "total": 20, "answered": 12, "mine": 4, "by_data": 8,
              "yes": 9, "no": 3, "unanswered": 8 },
  "score_so_far": 6,
  "full_score_range": { "min": -2, "max": 14 },
  "calculable": { "rules": 9, "yes": 7, "no": 1, "no_data": 1 },
  "latest_mcp_batch": { "batch_id": "…", "at": "…", "client_name": "Claude",
                        "count": 6, "undone": false, "undo_batch_id": null },
  "events_total": 9,
  "events": [ { "…": "um evento (abaixo)" } ]
}
```

- `questions`: **todas** as perguntas do questionário, na ordem da pessoa.
  `rule`/`rule_label`: a regra ligada (`null`: só a pessoa responde). `auto`: a
  resposta do dado (`answer: null` com `reason`, o mesmo `Reason` da folha de
  critérios) e a evidência como o cache guarda; `null` sem regra. `mine`: a
  resposta da pessoa (`origin`: `app` = na tela, `mcp` = via MCP; `client_name`
  `null` quando o cliente não se identificou: a tela diz só "via MCP"; `at`
  `null` em resposta de carteira de antes do histórico). `effective`: a que
  vale (a da pessoa vence a do dado). `last_event_id`: a última mudança da
  pessoa nessa pergunta (o "Desfazer" da linha).
- Na carteira (`in_portfolio: true`, `asset_id` do primeiro ativo): `mine` são
  as respostas do ativo da carteira, e as rotas de escrita daqui respondem
  `409 asset_in_portfolio` (na tela, a resposta vai pela aba Nota).
- `auto_follow_on_answer`: `true` fora da carteira e sem seguir: responder
  segue o ativo (B3) ou o põe na lista de estudo (EUA), e a tela avisa antes.
- `counts`: `answered = mine + by_data` (cada pergunta conta uma vez);
  `yes`/`no` pelas que valem. `score_so_far = yes − no`; `full_score_range` é
  `[score − unanswered, score + unanswered]`. `calculable`: a parte calculável
  (as perguntas ligadas a regra, pelo dado), como em `criteria`.
- `latest_mcp_batch`: o lote mais novo do assistente neste ativo nos últimos 7
  dias (desfeito ou não; `undo_batch_id` é o lote que o desfez, e desfazê-lo é o
  "Refazer"); `null` sem nenhum.
- `events`: as mudanças deste símbolo, de estudo e de carteira, da mais nova
  para a mais velha (até 200; `events_total` conta todas). É o que o
  questionário usa e não muda; o histórico na tela lê a rota abaixo.

### `GET /api/v1/market/assets/{symbol}/answers/events` e `GET /api/v1/market/us/{symbol}/answers/events?class=`

O histórico de respostas de um símbolo, só leitura (rota da pessoa, sem prefixo
de carteira): `{ "events": [EventDto], "events_total": 9 }`, com o evento de
baixo. Mesmo alvo e mesmas recusas de `GET …/answers` (`404` fora do universo e
da carteira; `class` dos EUA como lá).

| `sort` | o que compara | sem `direction` |
|---|---|---|
| `at` (a única; pode faltar) | `at` | `desc` |

`direction=asc` lê da mais velha (`at, id`); sem nada, da mais nova (`at desc,
id desc`), igual ao `events` de `GET …/answers`. O sentido vale sobre o
histórico inteiro, antes do teto de 200; `events_total` conta todas. Aqui
`direction` sozinho basta ([Ordenar no servidor](#ordenar-no-servidor)); outro
parâmetro é `422`.

#### O evento

```json
{
  "id": "…", "batch_id": "…", "at": "2026-12-09T17:32:00Z",
  "scope": "study", "asset_id": null, "portfolio_id": null,
  "market": "b3", "symbol": "FORT3",
  "question_id": "…", "prompt": "Pergunta fictícia 2?",
  "before": null, "after": true,
  "origin": "mcp", "action": "answer", "client_name": "Claude",
  "note": null, "undone": false
}
```

- `scope`: `study` (resposta de estudo) ou `portfolio` (resposta de um ativo de
  carteira: `asset_id` e `portfolio_id`).
- `before`/`after`: `true`, `false` ou `null` (sem resposta).
- `action`: `answer` (resposta dada), `undo` (desfeita), `clear` (limpas de uma
  vez), `from_portfolio` (veio da carteira: o ativo saiu dela), `from_study`
  (foi para a carteira ao adicionar o ativo). Com `origin` (`app` | `mcp`), as
  palavras da tela: "na tela", "via MCP · <cliente>", "desfeito na tela",
  "desfeito via MCP", "limpas na tela", "veio da carteira", "veio do estudo".
- `question_id`/`prompt` `null`: a pergunta foi apagada (a tela diz "(pergunta
  apagada)").
- `undone`: um lote posterior desfez este evento.

### `PUT /api/v1/market/assets/{symbol}/answers/{question_id}` e `PUT /api/v1/market/us/{symbol}/answers/{question_id}?class=`

`{ "answer": true | false | null }` (`null` limpa) → `200`
`{ "followed_now": false, "event_id": "…" | null, "batch_id": "…" | null }`.
Grava no toque, um lote por pedido (`origin: "app"`); a mesma resposta de antes
não cria evento (`event_id: null`). Fora da carteira e sem seguir, segue (ou põe
na lista de estudo) antes de gravar: `followed_now: true`; com 200 seguidos,
`422`; lista de estudo cheia, `422 study_list_full`. Na carteira: `409
asset_in_portfolio`. Pergunta de outro questionário: `422`.

### `POST /api/v1/market/assets/{symbol}/answers/clear` e `POST /api/v1/market/us/{symbol}/answers/clear?class=`

Limpa todas as respostas de estudo do ativo num lote (`action: "clear"`), que se
desfaz como os outros → `200 { "cleared": 12, "batch_id": "…" | null }`. Na
carteira: `409 asset_in_portfolio`.

### `POST /api/v1/market/answers/undo`

`{ "event_id": "…" }` ou `{ "batch_id": "…" }` (um dos dois) → `200
{ "undone": 6, "skipped": 0, "batch_id": "…" | null }`. Cada mudança volta ao
`before` num lote novo (`action: "undo"`, `origin: "app"`), de estudo ou de
carteira (a nota do aporte muda junto). Desfazer um lote de `undo` é o
"Refazer". No lote, a pergunta cuja resposta já mudou de novo depois, ou que um
lote mais novo do assistente (ainda não desfeito) respondeu de novo, fica como
está (`skipped`); com `event_id`, isso é `409 answer_changed`. Evento ou lote de
outra pessoa, ou inexistente: `404`. Ativo de carteira que já foi apagado:
`skipped`.

## Assistentes de IA (MCP)

O servidor MCP e as ferramentas estão em [mcp.md](mcp.md). Aqui, o que a tela
**Ajustes › Assistentes de IA** lê e controla. Rotas da pessoa. O acesso nasce
**desligado**: só a própria pessoa liga.

### `GET /api/v1/settings/assistants`

```json
{
  "server": { "enabled": true, "url": "https://<host do MCP>/mcp", "missing": [] },
  "access": { "enabled": true, "since": "2026-12-09T12:00:00Z" },
  "rate_limit_per_minute": 60,
  "access_log_days": 90,
  "clients": [{
    "id": "unknown", "name": null,
    "first_seen": "…", "last_seen": "…", "answers": 14, "blocked_at": null
  }]
}
```

- `server.enabled`: o MCP está configurado neste servidor. Desligado, `url` é
  `null` e `missing` lista as variáveis que faltam (`CF_ACCESS_MCP_AUD`,
  `MCP_PUBLIC_URL`) para a tela mostrar os passos a quem administra.
- `access`: o interruptor da pessoa. Desligado, toda chamada de ferramenta é
  recusada na hora, com qualquer token (o "Desligar o acesso" da tela).
- `rate_limit_per_minute`: escritas por minuto aceitas da pessoa (todas as
  ferramentas que gravam, somadas, nas duas réplicas).
- `clients`: quem já entrou. `id` é `oauth:<client_id>` ou `service:<id do
  token de serviço>` quando o token do Access identifica o cliente, ou
  `unknown` quando não (hoje o Access não manda o cliente OAuth: os clientes
  sem identificação ficam juntos em `unknown`, e bloqueá-lo bloqueia todos
  eles). `name`: o nome que o próprio assistente informou (`null`: a tela diz
  "assistente via MCP"). `answers`: respostas gravadas por ele.

### `PUT /api/v1/settings/assistants`

`{ "access_enabled": true | false }` → `200` com o mesmo formato do `GET`.

### `PUT /api/v1/settings/assistants/clients/{id}`

`{ "blocked": true | false }` → `200` com o cliente. Bloqueado, só ele passa a
ser recusado. Cliente que nunca entrou: `404`.

### `GET /api/v1/assistants/activity?period=7d|30d|all&view=answers|access|changes`

```json
{
  "period": "7d", "view": "answers",
  "counts": {
    "7d":  { "answers": 14, "assets": 3, "batches": 4, "accesses": 40, "changes": 2 },
    "30d": { "answers": 40, "assets": 8, "batches": 11, "accesses": 120, "changes": 5 },
    "all": { "answers": 52, "assets": 9, "batches": 14, "accesses": 160, "changes": 7 }
  },
  "batches": [{
    "batch_id": "…", "at": "…", "client_name": "Claude",
    "market": "b3", "symbol": "FORT3", "count": 6,
    "undone": false, "undo_batch_id": null,
    "events": [ { "…": "eventos no formato de cima" } ]
  }],
  "accesses": [],
  "changes": []
}
```

- Padrão: `period=7d`, `view=answers`. `counts` traz os três períodos de uma vez
  (os chips com contagem). `answers` conta respostas gravadas via MCP; `assets`,
  os ativos delas; `batches`, os lotes delas (os mesmos de `view=answers` no
  período, sem o teto de 100: o tamanho inteiro daquela lista); `accesses`, as chamadas de ferramenta (guardadas por
  `access_log_days` dias; as respostas e as ações, para sempre); `changes`, as
  ações de assistente (seguir, deixar de seguir, adicionar, teto).
- `view=answers`: `batches`, os lotes do assistente do período, do mais novo
  (até 100); `accesses` e `changes` vazios.
- `view=changes`: `changes`, as ações do período, da mais nova (até 100), no
  formato de `ChangeDto` (abaixo); `batches` e `accesses` vazios.
- `view=access`: `accesses`, do mais novo (até 200); `batches` e `changes`
  vazios:

  ```json
  { "at": "…", "client_name": "Claude", "tool": "answer_questions",
    "market": "b3", "symbol": "FORT3", "outcome": "ok", "count": 6 }
  ```

  `tool`: o nome da ferramenta MCP. `outcome`: `ok`, `refused_disabled` (acesso
  desligado), `refused_blocked` (cliente bloqueado), `refused_rate_limit`,
  `refused_not_followed` (questionário de ativo fora dos seguidos, da lista de
  estudo e da carteira), `refused_not_found` (fora do universo, carteira ou
  filtro guardado inexistente), `refused_not_held` (teto de ativo fora da
  carteira), `refused_ambiguous` (falta dizer a carteira), `refused_duplicate`
  (já na carteira), `refused_limit` (seguidos ou lista de estudo cheios),
  `refused_out_of_scope` (renda fixa por valor e Tesouro), `refused_invalid`
  (argumento ou regra da tela) ou `failed`. `count`: respostas ou ações
  gravadas ou desfeitas.
- `sort` e `direction` ([Ordenar no servidor](#ordenar-no-servidor)) valem para
  a lista da `view` pedida, sobre o período inteiro, antes do teto (100 lotes,
  200 acessos, 100 ações); `counts` não muda. Cada visão tem as suas chaves; a
  de outra visão é `422`. Empate: a ordem de sem `sort` (lotes `min(at) desc,
  batch_id`; acessos `at desc, id`; ações `at desc, id`). `client_name` nulo
  ("assistente via MCP" na tela) fica no fim nos dois sentidos.

  | `view` | `sort` | o que compara | sem `direction` |
  |---|---|---|---|
  | `answers` | `at` | o começo do lote | `desc` |
  | | `client` | `client_name` (texto) | `asc` |
  | | `symbol` | `symbol` (texto) | `asc` |
  | | `count` | `count` | `desc` |
  | `access` | `at` | `at` | `desc` |
  | | `client` | `client_name` (texto) | `asc` |
  | | `symbol` | `symbol` (texto; sem ativo no fim) | `asc` |
  | | `outcome` | posição em `failed, refused_blocked, refused_disabled, refused_rate_limit, refused_not_followed, refused_not_held, refused_ambiguous, refused_not_found, refused_invalid`, depois qualquer outro código, `ok` por último | `asc` |
  | `changes` | `at` | `at` | `desc` |
  | | `client` | `client_name` (texto) | `asc` |
  | | `symbol` | `symbol` (texto; sem ativo no fim) | `asc` |
  | | `action` | posição em `add_asset, follow, unfollow, set_ceiling, create_portfolio, update_portfolio, set_class_targets, add_transaction, update_transaction, delete_transaction, register_contribution, transfer_position, b3_import, create_objective, update_objective, delete_objective, set_objective_strategy, add_income, update_income, delete_income, set_darf_paid, set_withholding, set_carryforward, create_taxpayer, rename_taxpayer, set_asset_limit, set_analysis_rules, set_income_auto, set_alerts, set_basket_settings, set_seal, save_screen, delete_screen, add_question, update_question, delete_question` (código desconhecido no fim) | `asc` |

### `ChangeDto`: uma ação de assistente

```json
{
  "id": "…", "at": "2026-12-10T12:00:00Z", "client_name": "Claude",
  "action": "set_ceiling", "market": "b3", "symbol": "FORT3",
  "asset_class": "br_stocks",
  "portfolio": { "id": "…", "name": "Carteira" },
  "before": { "method": "manual", "value": 12.0 },
  "after": { "method": "graham", "value": null },
  "undone": null, "can_undo": true, "blocked": null
}
```

- `action`: `follow`, `unfollow`, `add_asset`, `set_ceiling`,
  `create_portfolio`, `update_portfolio`, `set_class_targets`,
  `add_transaction`, `update_transaction`, `delete_transaction`,
  `register_contribution`, `transfer_position`, `b3_import` e, desde a
  migração 0089 (as escritas do PR 2 do MCP), `create_objective`, `update_objective`, `delete_objective`,
  `set_objective_strategy`, `add_income`, `update_income`, `delete_income`,
  `set_darf_paid`, `set_withholding`, `set_carryforward`, `create_taxpayer`,
  `rename_taxpayer`, `set_asset_limit`, `set_analysis_rules`,
  `set_income_auto`, `set_alerts`, `set_basket_settings`, `set_seal` (da
  migração 0090), `save_screen`,
  `delete_screen`, `add_question`, `update_question` ou `delete_question` (a
  ordem de `sort=action`).
- `market` e `symbol`: o ativo da ação. `market` é `b3` ou `us`; nas ações do
  livro, também `crypto`, `treasury`, `us_treasury` ou `manual`, e `symbol`
  `null` na renda fixa sem código (o nome está no lançamento). Os dois são
  `null` nas ações de carteira e de metas e no aporte com mais de um ativo; na
  importação da B3, `market` é `b3` e `symbol` `null`. Nas da 0089, só os
  proventos têm ativo; as outras vêm com os dois `null`.
- `client_name`: `null` → a tela diz "assistente via MCP".
- **Ação de uma versão mais nova.** Depois de uma volta de versão, o histórico
  pode ter ações que esta versão não conhece. Elas vêm com o código como está
  no banco (`action` fora da lista acima), `market` e `symbol` como estão
  (outro mercado ou `null`), `before` e `after` `null`, `can_undo: false` e
  `blocked: "newer_version"`, e nunca se desfazem aqui. A tela as mostra com
  texto genérico ("Mudança feita por uma versão mais nova do Prumo."). Uma
  delas, aberta, num ativo segura a adição e o teto mais antigos desse ativo
  (`changed_later`).
- `asset_class`: nos EUA, a classe da lista de estudo; na adição e no teto, a
  do ativo; `null` no seguir da B3.
- `portfolio`: a carteira da ação (na transferência, a de origem; na
  importação, a carteira da importação, que leva as corretoras sem outra
  escolha); `null` no
  seguir e no deixar de seguir, e se a carteira foi apagada (ou a criação foi
  desfeita).
- `before`: só no teto, `{ "method": "none" | "manual" | "bazin" | "graham" |
  "combined" | "nav" | "fund_yield", "value": número | null }` (`value` só no
  `manual`). `after`: no teto, o mesmo formato; na adição, o saldo inicial em
  texto decimal e o teto,
  `{ "quantity": "10", "average_price": "9.5" | null, "ceiling": teto | null }`,
  com `"name"` quando o ativo não tem código (renda fixa por valor);
  `null` no seguir e no deixar de seguir. Nas outras, números em texto
  decimal:
  - `create_portfolio`: `after` `{ "name", "taxpayer_id": id | null }`.
  - `update_portfolio`: `before` e `after` só com os campos trocados, entre
    `name`, `position`, `taxpayer_id` e `archived`.
  - `set_class_targets`: `before` e `after` com o percentual de cada classe
    (`{ "br_stocks": 60, "fixed_income": 40, … }`, número).
  - `add_transaction` (`after`), `update_transaction` (`before` e `after`) e
    `delete_transaction` (`before`): o lançamento, `{ "id", "kind",
    "trade_date", "quantity", "unit_price" | null, "fees", "currency",
    "fx_rate" | null, "name" }`.
  - `register_contribution`: `after` `{ "contribution_id", "amount",
    "cash_used", "items": [{ "symbol" | null, "name", "quantity",
    "unit_price", "value" }] }`.
  - `transfer_position`: `after` `{ "transfer_id", "to_portfolio_id",
    "to_portfolio", "trade_date", "quantity", "created_asset" }`.
  - `b3_import`: `after` com as contagens do que a importação gravou, em
    número: `{ "portfolios" (carteiras com ativo criado ou atualizado),
    "assets_created", "assets_updated", "transactions" (lançamentos novos),
    "adopted" (lançamentos que já existiam, reconhecidos no extrato),
    "replaced_entries" (saldos iniciais e ajustes trocados pelo histórico),
    "income" (proventos novos), "income_replaced" (proventos atualizados),
    "linked_institutions", "created_symbols" (os códigos dos ativos criados,
    até 20, em ordem) }`. O antes para o desfazer fica no servidor, fora do
    `ChangeDto`.
  - As da 0089 (o texto de cada uma está em
    `frontend/src/features/assistants/ownChangesStory.ts`): objetivo
    `{ "name", "kind", … }` (na edição, só os campos mudados, com o nome
    sempre); estratégia `{ "objective", "kind", "params" }` ou `null` (sem
    estratégia); provento `{ "symbol", "name", "kind", "ex_date",
    "pay_date", "gross", "withholding", "net" }`; DARF `{ "taxpayer", "year",
    "month", "code", "paid", "amount" }`; IR retido `{ "taxpayer", "year",
    "month", "amount" }` (`amount` nulo: pela regra); saldo de antes do Prumo
    `{ "taxpayer", "year", … }` com os números; titular `{ "name" }`; limite
    por ativo `{ "max_asset_percent" }` (nulo: sem limite); proventos
    automáticos `{ "enabled" }` e, ao desligar, `after.deleted`; regras da
    análise, alertas e ajustes da cesta, só as chaves mexidas; filtro guardado
    `{ "name", "criteria" }`; pergunta `{ "checklist", "prompt", "auto_rule" }`
    e, ao apagar a respondida, `before.answers` (quantas respostas saíram com
    ela). O titular do IR vai só pelo nome, nunca com documento.
  - `set_seal` (0090): `before` e `after` só com as chaves mexidas,
    `limit:<chave>` (o valor em texto) e `grade:<escopo>:<chave>`
    (`perennial`, `intermediate` ou `unstable`); `null`: sem linha, o limite no
    padrão ou sem nota da pessoa.
- `undone`: `{ "at", "origin": "app" | "mcp" }` quando desfeita (pela tela ou
  pelo próprio assistente).
- `can_undo`: `false` quando já desfeita ou quando a regra do desfazer pularia
  agora; `blocked` diz por quê (só na não desfeita): `has_records` (o ativo
  adicionado já tem lançamento além do saldo inicial, aporte ou provento; a
  carteira criada já tem registros; no livro e na importação, um lançamento
  posterior depende do que a ação gravou ou apagou; o objetivo criado já tem
  estratégia ou aporte ligado, o titular criado já tem carteira ou dado do
  IR, a pergunta criada já tem resposta),
  `changed_later` (a pessoa mudou depois: o teto não é mais o escolhido; deixou
  de seguir, ou seguiu de novo pela tela depois do seguir do assistente; voltou
  a seguir; o ativo adicionado saiu ou foi editado — nome, teto, preço manual,
  saldo inicial; a carteira, as metas ou o lançamento mudaram depois; algo
  que a importação gravou mudou depois, ou um ativo criado por ela ganhou
  lançamento, provento ou aporte de outra fonte; ou uma
  ação mais nova do assistente, ainda não desfeita, mexeu no mesmo papel, no
  mesmo ativo, na mesma carteira, no mesmo lançamento ou no mesmo alvo das
  ações da 0089),
  `limit` (voltar a seguir, ou voltar o filtro guardado apagado, passaria do
  limite) ou `newer_version` (a ação é de
  uma versão mais nova do Prumo). As regras estão em
  [mcp.md](mcp.md#desfazer).

### `GET /api/v1/assistants/changes?market=b3|us&symbol=FORT3`

As ações de assistente num ativo, da mais nova (até 20), para a Página do
ativo: uma lista de `ChangeDto`. `market` fora de `b3`/`us`, ou símbolo vazio
ou com mais de 20 caracteres: `422`.

### `POST /api/v1/assistants/changes/{id}/undo`

Desfaz pela tela uma ação de assistente (origem `app`), se a regra deixa →
`200`:

```json
{ "undone": false, "reason": "changed_later", "change": { "…": "ChangeDto" } }
```

`reason`: `null` (desfeita agora), `has_records`, `changed_later`, `limit`,
`newer_version` ou `already_undone`. `change` é a ação como ficou. Ação de outra pessoa ou
inexistente: `404`. Uma transação só: confere a regra com o que a ação mudou
travado, volta e marca desfeita; pulada, nada muda. O desfazer de uma adição
tira também o saldo inicial que ela gravou.

## Ganhar de um índice

O objetivo "ganhar de um índice": o placar da carteira contra um alvo (X% do
CDI, ou um índice mais X pontos ao ano) em seis janelas, a carteira-sombra, o
retorno para empatar nos próximos 12 meses e a conta de empate por composição.
Método em [`estrategias.md`](estrategias.md#ganhar-de-um-índice). Na carteira e
em "Todas" (`/portfolios/all/…`, sobre a série de "Todas"), como os outros
objetivos; cada alcance lê só os seus. Os percentuais vão como porcentagem
(`2.16` = 2,16%), com quatro casas; dinheiro com duas. Números fictícios.

### `GET /api/v1/benchmark-objectives`

```json
{
  "indexes": [{ "code": "cdi", "label": "CDI", "since": "2011-01-03", "until": "2026-12-04" }],
  "forward": { "cdi_12m_percent": 12.6, "ipca_12m_percent": 4.3, "cdi_source": "focus",
               "ipca_source": "focus", "survey_date": "2026-11-28" },
  "fixed_share_percent": 40.0,
  "objectives": [{
    "id": "…", "index_code": "cdi", "index_label": "CDI", "rule": "percent_of", "value": 110.0,
    "main_window": "12m", "created_at": "2026-12-01T12:00:00Z",
    "status": "active", "achieved_at": null, "achievement": null,
    "series_start": "2023-03-10",
    "windows": [{
      "window": "12m", "state": "scored", "asked_from": "2025-12-06",
      "from": "2025-12-05", "to": "2026-12-05", "days": 365,
      "portfolio_return_percent": 11.2, "index_return_percent": 12.42, "index_as_of": "2026-12-04",
      "cut_to_index": false, "target_return_percent": 13.65, "excess_percent": -2.1557, "excess_annual_percent": null,
      "percent_of_index": 90.2, "verdict": "below",
      "shadow": { "start_value": 100000.0, "value": 139116.82, "market_value": 136408.39,
                  "difference": -2708.43, "exhausted_on": null },
      "catch_up_12m_percent": 15.0808
    }],
    "break_even": { "target_12m_percent": 13.94, "fixed_share_percent": 40.0, "fixed_rate_percent": 12.6,
                    "fixed_rate_informed": false, "rest_needed_percent": 14.83, "all_fixed": false, "reason": null }
  }]
}
```

- `indexes`: os cinco índices, com o primeiro e o último dia guardados (`null`
  sem dado). CDI, IPCA, Ibovespa e IFIX vêm desde 2011.
- `forward`: o alvo dos próximos 12 meses pelo caminho do Focus, com a fonte de
  cada lado (`focus`, `measured`, `fallback`, `missing`).
- `fixed_share_percent`: a fatia de Renda Fixa no valor do alcance hoje.
- `windows`: sempre as seis (`12m`, `24m`, `36m`, `60m`, `since_start`,
  `since_created`), nessa ordem. `state`:
  - `scored`: tem placar;
  - `short`: a série da carteira começa depois do começo da janela (carteira
    nova); `from`, `to` e os números vêm `null`;
  - `no_index`: o índice não cobre o começo da janela (ou não tem dado);
  - `no_series`: a carteira ainda não tem série.
- `cut_to_index`: com índice mensal (IPCA), a janela termina no último dia do
  último mês publicado, dos dois lados (carteira, índice, alvo, sombra e
  retorno para empatar na mesma data); `true` quando isso foi antes de hoje. A
  janela de 12 meses são os 12 meses até lá.
- `excess_annual_percent`: só em janela de mais de 365 dias.
  `percent_of_index`: só no CDI, com a carteira e o CDI positivos, com uma casa
  (como o `percent_of_cdi` do Desempenho). `verdict`: `above`, `tie`
  (|excesso| < 0,005 p.p.) ou `below`.
- `shadow.difference`: patrimônio no fim − sombra; com a sombra esgotada
  (retiradas maiores que o saldo), `null` e `exhausted_on` com a data.
- `catch_up_12m_percent`: só CDI e IPCA (os índices com caminho do Focus).
- `break_even.reason`: `no_forward_path` (Ibovespa, IFIX, S&P 500) ou
  `no_forward_cdi` (sem CDI no caminho); `all_fixed`: tudo em renda fixa, a
  carteira é a premissa (`rest_needed_percent: null`).
- `break_even`: `fixed_share_percent` é só a classe Renda Fixa; Treasuries e
  as outras classes estão no resto (`rest_needed_percent`).
- `status: "achieved"` com `achievement`
  `{ "at", "index_code", "index_label", "rule", "value", "window", "from", "to",
  "portfolio_return_percent", "target_return_percent", "excess_percent" }`: o
  primeiro fim de mês fechado em que a janela principal, de pelo menos 365 dias
  e terminando nele, ficou acima do alvo, com o índice publicado até lá. O alvo
  e os números são os daquele dia; `windows` segue com o placar de hoje. Só a
  tarefa diária grava; nenhuma rota daqui grava conquista.

### `GET /api/v1/benchmark-objectives/{id}?fixed_income_rate=12.5`

O objetivo, como na lista, mais `history`: a frequência histórica, uma linha por
outro índice (os quatro que não são o do objetivo) e janela móvel (12, 36, 60
meses), na ordem dos índices.

```json
{ "other": "ibov", "label": "Ibovespa", "months": 36, "windows": 132, "above": 41,
  "min_percent": -18.4, "median_percent": -4.1, "max_percent": 21.7,
  "first_end": "2014-01-31", "last_end": "2026-11-30", "since": "2011-01-03" }
```

`windows: 0` e os números `null` quando não há janela inteira. A frequência é
um fato sobre os índices desde `since`, não uma previsão.
`fixed_income_rate` (opcional, % ao ano, de 0 a 100) troca a premissa da renda
fixa na conta de empate (`fixed_rate_informed: true`); sem ele, 100% do CDI do
Focus. Fora da faixa, `422`. De outro alcance ou inexistente, `404`.

### `POST /api/v1/benchmark-objectives`

```json
{ "index_code": "ipca", "rule": "spread", "value": 6, "main_window": "since_start" }
```

Responde `201` com o objetivo (sem `history`). `422 validation_failed` quando:
`index_code` fora dos cinco; `rule` fora de `percent_of`/`spread`;
`percent_of` em índice que não é o CDI; `percent_of` fora de (0, 500];
`spread` fora de [−50, 50]; `main_window` fora das seis. O valor é guardado com
quatro casas.

### `PATCH /api/v1/benchmark-objectives/{id}`

Os mesmos campos, todos opcionais; a combinação final passa pelas mesmas
regras (trocar só o índice para IPCA num `percent_of` responde `422`).
Trocar o índice, a regra, o valor ou a janela apaga a conquista (`status`
volta a `active`) e a tarefa diária apura o alvo novo; o mesmo alvo de antes
deixa a conquista como está.

### `DELETE /api/v1/benchmark-objectives/{id}`

`204`; de outro alcance ou inexistente, `404`.

### `POST /api/v1/plans`: `benchmark_effects`

O plano ganha `benchmark_effects`, à parte de `objective_effects` (que tem os
campos de valor e de renda): os objetivos de índice da carteira
(`scope: "portfolio"`) e os de "Todas" (`scope: "all"`), com a conta de empate
antes e depois das compras. O aporte não muda o placar; muda a fatia em renda
fixa.

```json
{ "objective_id": "…", "scope": "portfolio", "index_code": "cdi", "index_label": "CDI",
  "rule": "spread", "value": 2.0,
  "break_even_before": { "target_12m_percent": 14.852, "fixed_share_percent": 40.0, "…": "…" },
  "break_even_after":  { "target_12m_percent": 14.852, "fixed_share_percent": 43.75, "…": "…" } }
```

Lista vazia sem objetivo de índice. Servidor de antes desta versão: o campo
não vem.
