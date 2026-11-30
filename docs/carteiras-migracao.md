# Várias carteiras: a migração (expandir → contrair) e o ensaio

O contrato da API e do código está em [`api.md`](api.md#carteiras). Aqui fica
como o banco passa de "uma carteira por pessoa" para "várias", sem parar o
Prumo e sem o pod velho do canário gravar errado, e o roteiro do ensaio que
quem publica roda com a cópia do banco de produção antes de publicar.

## A ideia

A carteira 1 de cada pessoa tem **o mesmo id da pessoa** (`portfolios.id =
users.id`); o titular "Eu" também (`taxpayers.id = users.id`). Com isso:

- o preenchimento é `portfolio_id = user_id`, sem tabela de correspondência;
- o código velho, que filtra `user_id`, vê exatamente as mesmas linhas
  enquanto só existe a carteira 1;
- os locks por pessoa (`cash:{id}`, `b3_import:{id}`, a renda automática) têm a
  mesma chave nos pods velhos e novos;
- a rota sem prefixo é a carteira 1, para sempre.

## Versão N — `0045_portfolios.sql` (expandir)

Não tira nada de que o código velho dependa; ele continua certo em cima dela (a suíte inteira de
integração roda com a 0045 aplicada, e `tests/portfolios.rs` grava como o
código velho grava).

| O quê | Como |
|---|---|
| `taxpayers`, `portfolios` | carteira 1 "Minha carteira" e titular "Eu" de cada pessoa, com o id dela; `portfolios.cash_since` copiado de `users.cash_since`; a carteira 1 nunca é arquivada |
| pessoa nova | gatilho `after insert on users` cria carteira 1 e titular (vale para o pod velho); o `ensure_user` novo cria também |
| `portfolio_id` | nas 12 tabelas por carteira, padrão nil, preenchido com `user_id`, chave estrangeira composta `(portfolio_id, user_id) → portfolios (id, user_id)` |
| `objectives.portfolio_id` | anulável: nulo = objetivo de "Todas" |
| `taxpayer_id` | nas três do IR, chave composta para `taxpayers` |
| `alert_seen.scope_id` | carteira ou titular; chave primária `(user_id, scope_id, kind, key)` |
| gatilhos do canário | `fill_portfolio_id`, `fill_taxpayer_id`, `fill_scope_id`: trocam o nil (coluna fora do insert = código velho) pelo `user_id`. Nulo escolhido não é trocado |
| ativo da mesma carteira | `transactions`/`income_events`: `(asset_id, portfolio_id) → assets (id, portfolio_id) on delete set null (asset_id)` |
| chaves novas | por carteira; as antigas que o código velho NÃO cita em `on conflict` saem já (ver abaixo) |
| série suja | `performance_mark_dirty(p_portfolio, p_since)`, mesma assinatura; os gatilhos do livro, dos proventos e do ativo marcam a carteira |
| custo da compra | `portfolio_snapshots.purchase_cost numeric(20,2)`, nulo = foto de antes; o código novo marca para refazer toda carteira com foto assim (`Store::mark_missing_purchase_cost`, a cada rodada da reconstrução) |
| transferência | tipos `transfer_out`/`transfer_in` e `transfer_id` no livro (uma perna de cada por transferência, em reais) |
| importação da B3 | `portfolio_b3_institutions (user_id, institution) → portfolio_id` |
| confere | bloco `do $$` falha (e nada muda) se alguma pessoa ficar sem carteira 1 ou titular, ou alguma linha fora da carteira 1 |

**Por que nil e não nulo no padrão.** Em `objectives`, nulo é escolha
("Todas"). O gatilho só pode distinguir "a coluna não veio" (código velho, que
cai na carteira 1) de "veio nula" (código novo, "Todas") se o padrão for outra
coisa. O nil nunca fica gravado: o gatilho troca, e a chave estrangeira recusa
um nil que escape.

**Por que a marca do custo da compra mora no dado.** Uma linha em
`performance_rebuilds` gravada pela migração seria consumida pelo pod velho,
que refaria a série sem a coluna nova e apagaria a marca. A foto com
`purchase_cost` nulo continua sendo a marca até um pod novo refazê-la.

### Chaves antigas: as que saem já e as que ficam até a 0046

O Postgres acha o alvo de um `on conflict (colunas)` pelas colunas exatas.
Então fica de pé, ao lado da nova, toda chave antiga que o código velho cita
num `on conflict`:

- `goals` (`user_id, asset_class`), `allocation_settings` (`user_id`),
  `health_rules` (`user_id, rule`);
- `income_events_one_external_ref` (`user_id, external_ref`, parcial);
- `tax_carryforward` (`user_id`), `tax_darf_payments`
  (`user_id, year, month, code`), `tax_withholding_informed`
  (`user_id, year, month`).

As que o código velho só usa para recusar duplicado (pelo código 23505, que a
chave nova dá igual) saem já, trocadas pela nova: `assets_one_symbol_per_class`,
`transactions_one_external_ref` e as chaves primárias de `portfolio_snapshots`,
`performance_rebuilds`, `income_auto_dismissed`, `goal_history` e `alert_seen`.

Consequência para as fatias: até a 0046, uma segunda carteira da mesma pessoa
não grava meta, ajuste do aporte, regra da análise, provento importado com o
mesmo `external_ref` de outra carteira, nem IR de outro titular. O teste que
precisa disso chama `common::release_person_keys(&db.url)` (derruba exatamente
essas sete, como a 0046 fará) e `common::add_portfolio(...)`.

## Canário (50%, duas réplicas, migração no arranque)

- O pod novo aplica a 0045 ao subir; o velho continua atendendo.
- Pod velho lê com `where user_id = $1`: certo, só existe a carteira 1.
- Pod velho grava sem `portfolio_id`/`taxpayer_id`/`scope_id`: o gatilho põe a
  carteira 1 (ou o titular "Eu").
- Pod velho grava com `on conflict (user_id, …)`: a chave antiga está de pé.
- Pod velho cria pessoa: o gatilho de `users` cria carteira 1 e titular.
- Pod velho chama `performance_mark_dirty(user_id, …)`: a carteira 1.
- Pod velho refaz série: grava foto sem `purchase_cost`; o pod novo remarca.
- `users.cash_since` continua (o pod velho lê o caixa dali); o novo lê
  `portfolios.cash_since`. Ninguém escreve nele depois de criado.
- Criar a segunda carteira fica **desligado na N** (não há `POST
  /portfolios`): enquanto o pod velho existir, só há a carteira 1.

## Versão N+1 — `0046_portfolios_contract.sql` (contrair)

Só depois de a N inteira no ar (nenhum pod velho):

1. derrubar as sete chaves antigas acima e o índice `*_by_user` de cada tabela
   por carteira (os novos `*_by_portfolio` já existem);
2. tirar os gatilhos `fill_*` e o padrão nil das colunas (`portfolio_id` sem
   valor passa a falhar alto em vez de cair na carteira 1);
3. tirar `users.cash_since`;
4. `purchase_cost` `not null` (se nenhuma foto nula sobrar) e o
   `mark_missing_purchase_cost` sai do código;
5. só então `POST /portfolios` e o seletor visível.
6. tirar a trava `taxpayer_unavailable` de `PUT /tax/taxpayer` e
   `Store::person_tax_keys_released` (com as chaves do IR por pessoa fora,
   carteira de outro titular passa a valer; `docs/ir.md` § 7.5).

## Ensaio sobre dump

Quem integra roda **antes de publicar a N**, com a cópia de produção, numa
pasta fora do repositório, e apaga tudo no fim. Nenhum número do ensaio vai
para commit, issue ou log público. O script é
[`scripts/portfolios-rehearsal.sh`](../scripts/portfolios-rehearsal.sh) (sem
dado; captura, compara e confere).

**Pré-requisitos:** Docker, `curl`, `jq` (ou `JQ="docker run --rm -i
ghcr.io/jqlang/jq:1.7.1"`), o binário da `main` atual (VELHO) e o do ramo com a
0045 (NOVO).

```bash
ENSAIO=$(mktemp -d)                      # tudo do ensaio mora aqui
# 1. banco: cópia de produção num Postgres 17 local
pg_dump -Fc "$DATABASE_URL_PRODUCAO" > "$ENSAIO/prumo.dump"   # pelo túnel de sempre
docker run -d --name prumo-ensaio -e POSTGRES_PASSWORD=ensaio -p 55510:5432 postgres:17-alpine
docker exec prumo-ensaio createdb -U postgres prumo
docker exec -i prumo-ensaio pg_restore -U postgres -d prumo --no-owner < "$ENSAIO/prumo.dump"

# 2. ambiente comum aos dois binários: sem fonte externa, sem Telegram
export DATABASE_URL=postgres://postgres:ensaio@127.0.0.1:55510/prumo
export AUTH_MODE=dev DEV_USER_EMAIL='<e-mail do dono, só nesta máquina>'
export QUOTES_ENABLED=false QUOTES_STREAM=false SECTORS_ENABLED=false FUNDAMENTALS_ENABLED=false
export SNAPSHOT_AT=19:00 PORT=18510 OPERATIONAL_PORT=18511
unset TELEGRAM_BOT_TOKEN BRAPI_TOKEN

# 3. VELHO: série inteira refeita pelo algoritmo atual (base comparável), depois a captura
./prumo-velho & VELHO=$!
docker exec prumo-ensaio psql -U postgres -d prumo -c \
  "select performance_mark_dirty(user_id, min(trade_date)) from transactions group by user_id"
scripts/portfolios-rehearsal.sh wait-rebuild
scripts/portfolios-rehearsal.sh capture "$ENSAIO/velho"
scripts/portfolios-rehearsal.sh sql-save
kill $VELHO; wait $VELHO

# 4. NOVO: aplica a 0045 no arranque, refaz as séries (custo da compra), captura de três jeitos
./prumo-novo & NOVO=$!
scripts/portfolios-rehearsal.sh wait-rebuild
DONO=$(curl -s http://127.0.0.1:18510/api/v1/portfolios | jq -r '.portfolios[0].id')
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo"
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo-carteira1" "/portfolios/$DONO"
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo-todas" "/portfolios/all"

# 5. diferença zero: API sem prefixo, com a carteira 1, com "Todas" (= carteira 1), e as tabelas
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho" "$ENSAIO/novo"
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho" "$ENSAIO/novo-carteira1"
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho" "$ENSAIO/novo-todas"
scripts/portfolios-rehearsal.sh sql-check
docker exec prumo-ensaio psql -U postgres -d prumo -c \
  "select count(*) from portfolio_snapshots where purchase_cost is null"   # 0

# 6. dois binários no mesmo banco (o canário): gravar pelo VELHO, conferir a carteira 1
PORT=18520 OPERATIONAL_PORT=18521 ./prumo-velho & VELHO=$!
#   pela API do velho (porta 18520): um ativo fictício, um lançamento, um provento,
#   um aporte, uma meta e um objetivo; depois apagar os mesmos
scripts/portfolios-rehearsal.sh old-writes-check
kill $VELHO $NOVO; wait

# 7. limpeza
docker rm -f prumo-ensaio
rm -rf "$ENSAIO"
```

O que cada passo prova:

- **3 → 5, sem prefixo:** o código novo sobre o banco migrado responde o mesmo
  que o velho sobre o banco de antes, em cada uma das ~40 leituras da tela
  (campos `*_at` fora, chaves ordenadas).
- **com a carteira 1 e com "Todas":** o prefixo não muda nada enquanto só há a
  carteira 1 — a invariante "Todas = carteira 1".
- **`sql-check`:** fotos (inclusive a cota), ativos, livro, proventos, aportes
  e pessoas iguais à cópia, pelas colunas de antes. A série refeita por causa do
  custo da compra dá a mesma cota.
- **6:** a gravação do pod velho cai na carteira 1 (gatilhos) e acha as chaves
  dos `on conflict` dele.

Diferença em `portfolio_snapshots` sem diferença nas rotas costuma ser a foto
de hoje (o ensaio cruzou a meia-noite ou o `SNAPSHOT_AT`): rode de novo no
mesmo dia. Qualquer outra diferença: não publique; o relatório do ensaio diz a
rota e o campo, nunca o valor.

Repetir o ensaio inteiro com a 0046 antes de publicar a N+1.
