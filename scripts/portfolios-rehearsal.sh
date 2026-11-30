#!/usr/bin/env bash
# Ensaio das migrações das carteiras (0045, 0046) sobre uma CÓPIA local do banco de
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
#   scripts/portfolios-rehearsal.sh old-writes-check <api-do-velho> [carteira]
#       O binário velho em cima do banco já migrado (o canário): grava e apaga
#       um ativo, um lançamento, um provento e um objetivo fictícios, e lê a
#       carteira dada (criada pelo novo) e "Todas"; sai com 1 se algo falhar.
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
  local route="$1"
  printf '%s' "$route" | sed -e 's#^/##' -e 's#[/?&=]#_#g'
}

capture() {
  local dir="$1" prefix="${2:-}"
  mkdir -p "$dir"
  local routes=("${ROUTES[@]}")
  if [[ "$prefix" != "/portfolios/all" ]]; then
    routes+=("${ONE_PORTFOLIO_ROUTES[@]}")
  fi
  if [[ -z "$prefix" ]]; then
    routes+=("${PERSON_ROUTES[@]}")
  fi
  local failed=0
  for route in "${routes[@]}"; do
    local out
    out="$dir/$(file_for "$route").json"
    local status
    status=$(curl -sS -o "$out.raw" -w '%{http_code}' "$API$prefix$route")
    # Recusa de regra (um 422 de ano sem regra de IR, por exemplo) é resposta e
    # entra na comparação com o status; erro do servidor ou sem resposta, não.
    if [[ "$status" == 000 || "$status" == 5* ]]; then
      echo "falhou: $status $prefix$route" >&2
      failed=1
      rm -f "$out.raw"
      continue
    fi
    $JQ -S --argjson status "$status" "{status: \$status, body: ($NORMALIZE)}" < "$out.raw" > "$out"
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
    if [[ ! -f "$a/$name" ]]; then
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
  if [[ "$different" = 0 ]]; then
    echo "iguais: $a = $b"
  fi
  return "$different"
}

wait_rebuild() {
  local tries=0
  until [[ "$($PSQL -c 'select count(*) from performance_rebuilds')" = "0" ]]; do
    tries=$((tries + 1))
    if [[ "$tries" -gt 120 ]]; then
      echo "a fila de series a refazer nao esvaziou em 10 minutos" >&2
      return 1
    fi
    sleep 5
  done
  echo "nenhuma serie a refazer"
}

# As colunas de antes da 0045: a mesma consulta vale antes e depois dela.
SNAPSHOT_COLS="user_id, portfolio_id, date, market_value, net_flow, income, quota_value, quotas, positions::text"
ASSET_COLS="id, user_id, portfolio_id, asset_class, symbol, display_name, quantity, cost_basis, realized_gain, manual_price, max_price, ceiling_method, listed_on_b3, treasury, tax_instrument"
TRANSACTION_COLS="id, user_id, portfolio_id, asset_id, kind, trade_date, quantity, unit_price, fees, currency, fx_rate, source, external_ref, contribution_id"
PORTFOLIO_COLS="id, user_id, name, position, taxpayer_id, cash_since, archived_at"
INCOME_COLS="id, user_id, portfolio_id, asset_id, kind, ex_date, pay_date, amount_per_unit, quantity, gross, withholding, net, source, external_ref, provisional"

sql_save() {
  $PSQL <<SQL
drop schema if exists rehearsal cascade;
create schema rehearsal;
create table rehearsal.portfolio_snapshots as select $SNAPSHOT_COLS from portfolio_snapshots;
create table rehearsal.assets as select $ASSET_COLS from assets;
create table rehearsal.transactions as select $TRANSACTION_COLS from transactions;
create table rehearsal.income_events as select $INCOME_COLS from income_events;
create table rehearsal.contributions as select id, user_id, portfolio_id, amount, cash_used, created_at from contributions;
create table rehearsal.users as select id, email, income_auto from users;
create table rehearsal.portfolios as select $PORTFOLIO_COLS from portfolios;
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
  (select id, user_id, portfolio_id, amount, cash_used, created_at from rehearsal.contributions
   except select id, user_id, portfolio_id, amount, cash_used, created_at from contributions)
  union all
  (select id, user_id, portfolio_id, amount, cash_used, created_at from contributions
   except select id, user_id, portfolio_id, amount, cash_used, created_at from rehearsal.contributions)) d
union all
select 'users', count(*) from (
  (select id, email, income_auto from rehearsal.users
   except select id, email, income_auto from users)
  union all
  (select id, email, income_auto from users
   except select id, email, income_auto from rehearsal.users)) d
union all
select 'portfolios', count(*) from (
  (select $PORTFOLIO_COLS from rehearsal.portfolios except select $PORTFOLIO_COLS from portfolios)
  union all
  (select $PORTFOLIO_COLS from portfolios except select $PORTFOLIO_COLS from rehearsal.portfolios)) d;
SQL
)
  echo "$wrong"
  if echo "$wrong" | grep -qv '|0$'; then
    echo "as tabelas mudaram" >&2
    return 1
  fi
  echo "tabelas iguais a copia"
}

# Um pedido à API do velho que tem de dar 2xx; imprime o corpo.
must() {
  local method="$1" url="$2" body="${3:-}" out status
  out=$(mktemp)
  if [[ -n "$body" ]]; then
    status=$(curl -sS -o "$out" -w '%{http_code}' -X "$method" -H 'content-type: application/json' -d "$body" "$url")
  else
    status=$(curl -sS -o "$out" -w '%{http_code}' -X "$method" "$url")
  fi
  cat "$out"
  rm -f "$out"
  if [[ "$status" != 2* ]]; then
    echo "falhou: $status $method $url" >&2
    return 1
  fi
}

old_writes_check() {
  local api="$1" other="${2:-}" asset income objective today
  today=$(date +%F)
  asset=$(must POST "$api/assets"     '{"asset_class":"fixed_income","display_name":"Ensaio CDB ficticio","amount":100,"score_override":1}'     | $JQ -r '.id')
  must POST "$api/transactions"     "{\"asset_id\":\"$asset\",\"kind\":\"adjustment\",\"trade_date\":\"$today\",\"quantity\":5}" > /dev/null
  income=$(must POST "$api/income"     "{\"asset_id\":\"$asset\",\"kind\":\"other\",\"pay_date\":\"$today\",\"amount_per_unit\":1,\"quantity\":1}"     | $JQ -r '.id')
  objective=$(must POST "$api/objectives" '{"kind":"net_worth","target":123456}' | $JQ -r '.id')
  must DELETE "$api/objectives/$objective" > /dev/null
  must DELETE "$api/income/$income" > /dev/null
  must DELETE "$api/assets/$asset" > /dev/null
  must GET "$api/portfolios/all/portfolio" > /dev/null
  if [[ -n "$other" ]]; then
    must GET "$api/portfolios/$other/portfolio" > /dev/null
    must GET "$api/portfolios/$other/transactions" > /dev/null
  fi
  echo "o binario velho grava, apaga e le no banco migrado"
}

case "${1:-}" in
  capture) capture "${2:?pasta}" "${3:-}" ;;
  compare) compare "${2:?pasta a}" "${3:?pasta b}" ;;
  wait-rebuild) wait_rebuild ;;
  sql-save) sql_save ;;
  sql-check) sql_check ;;
  old-writes-check) old_writes_check "${2:?api do velho}" "${3:-}" ;;
  *)
    sed -n '2,30p' "$0"
    exit 2
    ;;
esac
