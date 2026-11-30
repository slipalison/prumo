#!/usr/bin/env bash
# Ensaio da migração das carteiras (0045) sobre uma CÓPIA local do banco de
# produção. Passo a passo em docs/carteiras-migracao.md, "Ensaio sobre dump".
#
# Este script não tem dado nenhum: ele captura as respostas da API e as tabelas
# de um banco local, compara duas capturas e confere a gravação do binário
# velho. O dump, as capturas e o banco ficam FORA do repositório (pasta
# temporária) e são apagados no fim do ensaio.
#
#   scripts/portfolios-rehearsal.sh capture <pasta> [prefixo]
#       GET de cada rota de ROUTES em $API, normalizado, um arquivo por rota.
#       prefixo: vazio, "/portfolios/<id da pessoa>" ou "/portfolios/all".
#   scripts/portfolios-rehearsal.sh compare <pasta-a> <pasta-b>
#       Diferença entre duas capturas; sai com 1 se houver qualquer uma.
#   scripts/portfolios-rehearsal.sh wait-rebuild
#       Espera a fila de séries a refazer (performance_rebuilds) esvaziar.
#   scripts/portfolios-rehearsal.sh sql-save
#       Copia as tabelas de dado da pessoa para o esquema `rehearsal`.
#   scripts/portfolios-rehearsal.sh sql-check
#       `except` nos dois sentidos contra a cópia; sai com 1 se algo mudou.
#   scripts/portfolios-rehearsal.sh old-writes-check
#       Depois de gravar pelo binário velho com a 0045 aplicada: confere que
#       toda linha está na carteira 1 e que a foto sem custo da compra marcou.
#
# Variáveis:
#   API   base da API (padrão http://127.0.0.1:18510/api/v1)
#   PSQL  como chamar o psql no banco do ensaio, saída crua (padrão: o
#         contêiner `prumo-ensaio`, banco `prumo`)
#   JQ    como chamar o jq (padrão `jq`; sem jq instalado:
#         JQ="docker run --rm -i ghcr.io/jqlang/jq:1.7.1")
set -euo pipefail

API="${API:-http://127.0.0.1:18510/api/v1}"
PSQL="${PSQL:-docker exec -i prumo-ensaio psql -U postgres -d prumo -v ON_ERROR_STOP=1 -At}"
JQ="${JQ:-jq}"

# As leituras que a tela faz, com os parâmetros que mudam a conta. O stream
# (`/portfolio/stream`) fica fora: é a mesma carteira de `/portfolio` com o
# preço do momento.
ROUTES=(
  "/portfolio"
  "/portfolio/month"
  "/portfolio/day-reference"
  "/contributions"
  "/transactions"
  "/income"
  "/income/summary"
  "/income/yield-on-cost"
  "/income/projection"
  "/income/history"
  "/income/history?interval=year&group=asset&value=gross"
  "/income/heatmap"
  "/income/typical-months"
  "/income/goal"
  "/cash"
  "/analysis"
  "/health"
  "/history/net-worth?period=all"
  "/history/allocation?period=all"
  "/performance?period=all"
  "/performance?period=12m"
  "/performance/classes?period=all"
  "/performance/attribution?period=12m"
  "/risk?window=12m"
  "/risk/diversification"
  "/agenda"
  "/agenda/unusual-income"
  "/results"
  "/objectives"
  "/tax/months?year=2025"
  "/tax/months?year=2026"
  "/tax/irpf/2025"
  "/tax/carryforward"
)

# Regras e ajustes de uma carteira: sem prefixo e com o prefixo de uma
# carteira; em "Todas" são 422 `portfolio_required` de propósito.
ONE_PORTFOLIO_ROUTES=(
  "/analysis/rules"
  "/health/rules"
  "/settings/allocation"
)

# Rotas da pessoa: só sem prefixo (com prefixo são 404 de propósito).
PERSON_ROUTES=(
  "/me"
  "/income/auto"
  "/alerts"
  "/market/follows"
  "/market/screens"
  "/fundamentals"
)

# Ordena as chaves e tira todo campo de instante (`*_at`: `fetched_at`,
# `taken_at`, `quote_updated_at`…), que muda de uma rodada para a outra sem
# mudar a conta.
NORMALIZE='walk(if type == "object" then with_entries(select(.key | endswith("_at") | not)) else . end)'
# Campos que a versão nova só acrescenta, sem mudar a conta: o IR por titular
# (`taxpayer`, `pending_transfers` e as dúvidas do titular em `/tax/months`,
# o único com `closing`). Saem das duas capturas (no velho, não existem).
NORMALIZE="$NORMALIZE"' | if type == "object" then del(.taxpayer, .pending_transfers) | (if has("closing") then del(.doubts) else . end) else . end'

file_for() {
  printf '%s' "$1" | sed -e 's#^/##' -e 's#[/?&=]#_#g'
}

capture() {
  local dir="$1" prefix="${2:-}"
  mkdir -p "$dir"
  local routes=("${ROUTES[@]}")
  if [ "$prefix" != "/portfolios/all" ]; then
    routes+=("${ONE_PORTFOLIO_ROUTES[@]}")
  fi
  if [ -z "$prefix" ]; then
    routes+=("${PERSON_ROUTES[@]}")
  fi
  local failed=0
  for route in "${routes[@]}"; do
    local out
    out="$dir/$(file_for "$route").json"
    local status
    status=$(curl -sS -o "$out.raw" -w '%{http_code}' "$API$prefix$route")
    if [ "$status" != "200" ]; then
      echo "falhou: $status $prefix$route" >&2
      failed=1
    fi
    $JQ -S "$NORMALIZE" < "$out.raw" > "$out"
    rm -f "$out.raw"
  done
  echo "capturadas ${#routes[@]} rotas em $dir"
  return "$failed"
}

# Cada rota capturada em <pasta-b> tem de estar igual em <pasta-a> (a captura
# com prefixo tem menos rotas que a sem prefixo: a pessoa e, em "Todas", as
# regras ficam de fora).
compare() {
  local a="$1" b="$2" different=0
  for file in "$b"/*.json; do
    local name
    name=$(basename "$file")
    if [ ! -f "$a/$name" ]; then
      echo "falta em $a: $name"
      different=1
      continue
    fi
    if ! diff -q "$a/$name" "$file" > /dev/null; then
      echo "diferente: $name"
      diff "$a/$name" "$file" | head -20
      different=1
    fi
  done
  if [ "$different" = 0 ]; then
    echo "iguais: $a = $b"
  fi
  return "$different"
}

wait_rebuild() {
  local tries=0
  until [ "$($PSQL -c 'select count(*) from performance_rebuilds')" = "0" ]; do
    tries=$((tries + 1))
    if [ "$tries" -gt 120 ]; then
      echo "a fila de series a refazer nao esvaziou em 10 minutos" >&2
      return 1
    fi
    sleep 5
  done
  echo "nenhuma serie a refazer"
}

# As colunas de antes da 0045: a mesma consulta vale antes e depois dela.
SNAPSHOT_COLS="user_id, date, market_value, net_flow, income, quota_value, quotas, positions::text"
ASSET_COLS="id, user_id, asset_class, symbol, display_name, quantity, cost_basis, realized_gain, manual_price, max_price, ceiling_method, listed_on_b3, treasury, tax_instrument"
TRANSACTION_COLS="id, user_id, asset_id, kind, trade_date, quantity, unit_price, fees, currency, fx_rate, source, external_ref, contribution_id"
INCOME_COLS="id, user_id, asset_id, kind, ex_date, pay_date, amount_per_unit, quantity, gross, withholding, net, source, external_ref, provisional"

sql_save() {
  $PSQL <<SQL
drop schema if exists rehearsal cascade;
create schema rehearsal;
create table rehearsal.portfolio_snapshots as select $SNAPSHOT_COLS from portfolio_snapshots;
create table rehearsal.assets as select $ASSET_COLS from assets;
create table rehearsal.transactions as select $TRANSACTION_COLS from transactions;
create table rehearsal.income_events as select $INCOME_COLS from income_events;
create table rehearsal.contributions as select id, user_id, amount, cash_used, created_at from contributions;
create table rehearsal.users as select id, email, cash_since, income_auto from users;
SQL
  echo "copia salva no esquema rehearsal"
}

sql_check() {
  local wrong
  wrong=$($PSQL <<SQL
select 'portfolio_snapshots', count(*) from (
  (select $SNAPSHOT_COLS from rehearsal.portfolio_snapshots except select $SNAPSHOT_COLS from portfolio_snapshots)
  union all
  (select $SNAPSHOT_COLS from portfolio_snapshots except select $SNAPSHOT_COLS from rehearsal.portfolio_snapshots)) d
union all
select 'assets', count(*) from (
  (select $ASSET_COLS from rehearsal.assets except select $ASSET_COLS from assets)
  union all
  (select $ASSET_COLS from assets except select $ASSET_COLS from rehearsal.assets)) d
union all
select 'transactions', count(*) from (
  (select $TRANSACTION_COLS from rehearsal.transactions except select $TRANSACTION_COLS from transactions)
  union all
  (select $TRANSACTION_COLS from transactions except select $TRANSACTION_COLS from rehearsal.transactions)) d
union all
select 'income_events', count(*) from (
  (select $INCOME_COLS from rehearsal.income_events except select $INCOME_COLS from income_events)
  union all
  (select $INCOME_COLS from income_events except select $INCOME_COLS from rehearsal.income_events)) d
union all
select 'contributions', count(*) from (
  (select id, user_id, amount, cash_used, created_at from rehearsal.contributions
   except select id, user_id, amount, cash_used, created_at from contributions)
  union all
  (select id, user_id, amount, cash_used, created_at from contributions
   except select id, user_id, amount, cash_used, created_at from rehearsal.contributions)) d
union all
select 'users', count(*) from (
  (select id, email, cash_since, income_auto from rehearsal.users
   except select id, email, cash_since, income_auto from users)
  union all
  (select id, email, cash_since, income_auto from users
   except select id, email, cash_since, income_auto from rehearsal.users)) d;
SQL
)
  echo "$wrong"
  if echo "$wrong" | grep -qv '|0$'; then
    echo "as tabelas mudaram" >&2
    return 1
  fi
  echo "tabelas iguais a copia"
}

old_writes_check() {
  local wrong
  wrong=$($PSQL <<'SQL'
select t, n from (
  select 'assets' t, count(*) n from assets where portfolio_id <> user_id
  union all select 'transactions', count(*) from transactions where portfolio_id <> user_id
  union all select 'income_events', count(*) from income_events where portfolio_id <> user_id
  union all select 'contributions', count(*) from contributions where portfolio_id <> user_id
  union all select 'goals', count(*) from goals where portfolio_id <> user_id
  union all select 'goal_history', count(*) from goal_history where portfolio_id <> user_id
  union all select 'objectives', count(*) from objectives where portfolio_id <> user_id
  union all select 'portfolio_snapshots', count(*) from portfolio_snapshots where portfolio_id <> user_id
  union all select 'performance_rebuilds', count(*) from performance_rebuilds where portfolio_id <> user_id
  union all select 'portfolios sem dono', count(*) from users u
             where not exists (select 1 from portfolios p where p.id = u.id)
) c where n > 0;
SQL
)
  if [ -n "$wrong" ]; then
    echo "$wrong"
    echo "gravacao do binario velho fora da carteira 1" >&2
    return 1
  fi
  echo "toda gravacao do binario velho caiu na carteira 1"
}

case "${1:-}" in
  capture) capture "${2:?pasta}" "${3:-}" ;;
  compare) compare "${2:?pasta a}" "${3:?pasta b}" ;;
  wait-rebuild) wait_rebuild ;;
  sql-save) sql_save ;;
  sql-check) sql_check ;;
  old-writes-check) old_writes_check ;;
  *)
    sed -n '2,30p' "$0"
    exit 2
    ;;
esac
