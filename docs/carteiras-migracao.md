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

Até a 0046, uma segunda carteira da mesma pessoa não gravava meta, ajuste do
aporte, regra da análise, provento importado com o mesmo `external_ref` de
outra carteira, nem IR de outro titular; por isso criar carteira só entrou com
ela.

## Canário da 0045 (50%, duas réplicas, migração no arranque)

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

O que a 0046 faz:

1. promove a chave por carteira/titular a chave primária e derruba a por
   pessoa que ficou de pé na 0045: `goals`, `allocation_settings`,
   `health_rules`, `tax_carryforward`, `tax_darf_payments`,
   `tax_withholding_informed`; e o `income_events_one_external_ref` por pessoa
   (o por carteira continua);
2. derruba os índices por pessoa das tabelas por carteira (`assets_by_user`,
   `contributions_by_user`, `transactions_by_user`, `income_events_by_pay_date`,
   `objectives_by_user`; os `*_by_portfolio` ficam);
3. tira os gatilhos `fill_*` e o padrão nil: linha sem `portfolio_id`,
   `taxpayer_id` ou `scope_id` falha alto em vez de cair na carteira 1
   (`objectives.portfolio_id` continua anulável: nulo = "Todas");
4. tira `users.cash_since`; o gatilho de `users` (que fica: garante no banco a
   carteira 1 e o titular de quem chega) começa o caixa da carteira no dia da
   chegada (Brasília);
5. `portfolio_snapshots.purchase_cost` `not null`: a foto que ainda estiver
   nula ganha zero e a série da carteira é marcada para refazer desde ela (o
   pod velho desta vez também grava a coluna, então tanto faz quem refaz); o
   `mark_missing_purchase_cost` sai do código;
6. o código perde a trava `taxpayer_unavailable` (carteira de outro titular
   vale) e ganha `POST /portfolios` e `PATCH /portfolios/{id}`
   ([api.md](api.md#post-apiv1portfolios)).

### Sequência de publicação

O pod velho do canário da 0046 é a versão **N'** (A, B e C das carteiras, sem a
0046), não a `main` de antes das carteiras: a `main` grava sem `portfolio_id` e
quebraria sem os gatilhos. O N' foi conferido contra a 0046:

- todo `insert` nas tabelas por carteira, por titular e em `alert_seen` manda
  `portfolio_id`/`taxpayer_id`/`scope_id`;
- nenhum `on conflict` cita chave por pessoa de tabela por carteira (os que
  sobram são de tabela da pessoa: `alert_settings`, `alert_types`,
  `analysis_settings`, `portfolio_b3_institutions`);
- ninguém lê `users.cash_since`, **com uma exceção que foi corrigida**: o
  `ensure_first_portfolio` do N' copiava o caixa de `users.cash_since` (a
  primeira requisição de uma pessoa nova daria 500 num pod N' sobre a 0046).
  O commit `fix(carteiras): carteira nova não lê users.cash_since` troca por
  "hoje (Brasília)" e vale com a 0045 e com a 0046;
- **e o arranque**: o sqlx recusava subir com uma migração no banco que o
  binário não conhece, então uma réplica do N' que reiniciasse depois da 0046
  (ou o rollback) ficaria em crash loop — o ensaio mostrou. O commit
  `fix(banco): versão anterior volta a subir sobre migração mais nova` faz o
  arranque ignorar a migração desconhecida (seguro porque toda migração segue
  expandir → contrair);
- o resto do N' que a 0046 mexe se ajusta sozinho: a trava
  `taxpayer_unavailable` lê o catálogo e some quando as chaves do IR saem; o
  `mark_missing_purchase_cost` não acha mais foto nula.

Ordem segura:

1. **N''** = o ramo das fatias (`o5-c-ir`) + os dois commits de `fix` acima. Sem
   migração nova (a 0045 já está no ar) e sem criar carteira. Canário com a
   `main` atual de velho, como o das fatias. Publicar e esperar o rollout
   inteiro (nenhum pod da `main` de antes).
2. **N+1** = este ramo inteiro (0046, `POST`/`PATCH /portfolios`, sem a trava).
   Canário com o N'' de velho: a 0046 roda no arranque do pod novo, e o N''
   continua certo em cima dela (a suíte inteira roda com a 0046 aplicada, e o
   ensaio abaixo prova os dois binários no mesmo banco).

Publicar o N+1 direto sobre a `main` de antes das fatias **não** é seguro.

## Ensaio sobre dump

Quem integra roda **antes de publicar a N+1**, com a cópia de produção (já com
a 0045), numa pasta fora do repositório, e apaga tudo no fim. Nenhum número do
ensaio vai para commit, issue ou log público. O script é
[`scripts/portfolios-rehearsal.sh`](../scripts/portfolios-rehearsal.sh) (sem
dado; captura, compara e confere).

**Pré-requisitos:** Docker, `curl`, `jq` (ou `JQ="docker run --rm -i
ghcr.io/jqlang/jq:1.7.1"`), o binário do **N''** (VELHO) e o do **N+1** (NOVO).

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

# 3. VELHO (N''): série inteira refeita (base comparável), depois a captura
./prumo-velho & VELHO=$!
docker exec prumo-ensaio psql -U postgres -d prumo -c \
  "select performance_mark_dirty(portfolio_id, min(trade_date)) from transactions group by portfolio_id"
scripts/portfolios-rehearsal.sh wait-rebuild
DONO=$(curl -s http://127.0.0.1:18510/api/v1/portfolios | jq -r '.portfolios[0].id')
scripts/portfolios-rehearsal.sh capture "$ENSAIO/velho"
scripts/portfolios-rehearsal.sh capture "$ENSAIO/velho-todas" "/portfolios/all"
scripts/portfolios-rehearsal.sh sql-save
kill $VELHO; wait $VELHO

# 4. NOVO (N+1): aplica a 0046 no arranque, captura sem prefixo, na carteira 1 e em "Todas"
./prumo-novo & NOVO=$!
scripts/portfolios-rehearsal.sh wait-rebuild
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo"
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo-carteira1" "/portfolios/$DONO"
scripts/portfolios-rehearsal.sh capture "$ENSAIO/novo-todas" "/portfolios/all"

# 5. diferença zero: a API e as tabelas
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho" "$ENSAIO/novo"
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho" "$ENSAIO/novo-carteira1"
scripts/portfolios-rehearsal.sh compare "$ENSAIO/velho-todas" "$ENSAIO/novo-todas"
scripts/portfolios-rehearsal.sh sql-check
docker exec prumo-ensaio psql -U postgres -d prumo -c \
  "select count(*) from portfolio_snapshots where purchase_cost is null"   # 0 (a coluna nem aceita mais)

# 6. o canário: o NOVO cria uma segunda carteira; o VELHO grava, apaga e lê nela e em "Todas"
OUTRA=$(curl -s -X POST -H 'content-type: application/json' -d '{"name":"Ensaio"}' \
  http://127.0.0.1:18510/api/v1/portfolios | jq -r '.id')
PORT=18520 OPERATIONAL_PORT=18521 ./prumo-velho & VELHO=$!
until curl -s -o /dev/null http://127.0.0.1:18520/api/v1/info; do sleep 1; done
scripts/portfolios-rehearsal.sh old-writes-check http://127.0.0.1:18520/api/v1 "$OUTRA"
kill $VELHO $NOVO; wait

# 7. limpeza
docker rm -f prumo-ensaio
rm -rf "$ENSAIO"
```

O que cada passo prova:

- **3 → 5, sem prefixo e com a carteira 1:** o N+1 sobre o banco contraído
  responde o mesmo que o N'' sobre o banco de antes, em cada uma das ~40
  leituras da tela (status e corpo; campos `*_at` fora, chaves ordenadas; uma
  recusa de regra, como o `422` de um ano antes do saldo do IR, conta como
  resposta e também tem de ser igual). "Todas" compara com o "Todas" do velho.
- **`sql-check`:** fotos (inclusive a cota), ativos, livro, proventos,
  aportes, carteiras (com o caixa) e pessoas iguais à cópia.
- **6:** o N'' sobe sobre o banco já contraído (a réplica velha reiniciada no
  meio do canário), grava (ativo, lançamento, provento, objetivo) e apaga sem
  erro no banco sem os gatilhos e sem as chaves por pessoa, e lê a carteira que
  o N+1 criou e "Todas" com ela.

Diferença em `portfolio_snapshots` sem diferença nas rotas costuma ser a foto
de hoje (o ensaio cruzou a meia-noite ou o `SNAPSHOT_AT`): rode de novo no
mesmo dia. Qualquer outra diferença: não publique; o relatório do ensaio diz a
rota e o campo, nunca o valor.

O ensaio da 0045 (velho = `main` de antes das carteiras) já foi feito antes de
ela ir ao ar; o roteiro dele está no histórico deste arquivo.
