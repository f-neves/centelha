#!/usr/bin/env bash
# Roda a prova do banco da mesa inteira num Postgres vazio (o do ambiente:
# PGHOST, PGPORT, PGUSER, PGPASSWORD). Recria o banco `grid_teste`.
#
#   1. o molde do site e do Supabase (apoio.sql);
#   2. o resumo do catálogo do site, ANTES da migração;
#   3. a migração, e o resumo DEPOIS: igual (só acrescenta);
#   4. a migração de novo (idempotente) e a conferência;
#   5. as provas (banco.sql) e a fila com sessões de verdade (fila.sh);
#   6. o desfazer (grid-mesa-volta.sql): nada do Grid sobra e o catálogo do
#      site volta a ser o mesmo; e a migração entra de novo.
set -euo pipefail

aqui="$(cd "$(dirname "$0")" && pwd)"
mig="${GRID_MIGRACOES:-$aqui/../migracoes}"
# Antes de qualquer `drop database`: só um servidor desta máquina.
bash "$aqui/so_local_teste.sh" || exit 1
. "$aqui/so_local.sh"
so_local_nome || exit 1
export PGDATABASE=grid_teste
export PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning"
so_local_servidor || exit 1
ADMIN=postgres
psql -X -q -v ON_ERROR_STOP=1 -d "$ADMIN" \
  -c "drop database if exists $PGDATABASE with (force)" -c "create database $PGDATABASE"

P() { psql -X -q -v ON_ERROR_STOP=1 "$@"; }
resumo() { P -At -f "$aqui/catalogo.sql"; }

echo "== molde do site e do Supabase"
P -f "$aqui/apoio.sql"
mkdir -p "$aqui/../../target"
resumo > "$aqui/../../target/catalogo-antes.txt"
antes="$aqui/../../target/catalogo-antes.txt"
depois="$aqui/../../target/catalogo-depois.txt"
[ "$(wc -l < "$antes")" -gt 20 ] || { echo "FALHOU: o resumo do catálogo veio vazio"; exit 1; }

echo "== a migração: só acrescenta"
P -f "$mig/grid-mesa.sql"
resumo > "$depois"
diff "$antes" "$depois" && echo "o catálogo do site é o mesmo antes e depois ($(wc -l < "$antes") itens)"

echo "== a migração de novo (idempotente)"
P -f "$mig/grid-mesa.sql"
resumo > "$depois"
diff "$antes" "$depois"

echo "== a conferência"
P -At -F '|' -f "$mig/grid-mesa-confere.sql" > "$aqui/../../target/confere.txt"
total=$(wc -l < "$aqui/../../target/confere.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere.txt" || true)
grep '|f$' "$aqui/../../target/confere.txt" || true
echo "conferência: $total itens, $ruins ruins"
[ "$total" -ge 74 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência"; exit 1; }

echo "== as provas"
P -o /dev/null -f "$aqui/banco.sql"
bash "$aqui/fila.sh"

echo "== o desfazer"
P -f "$mig/grid-mesa-volta.sql"
resumo > "$depois"
diff "$antes" "$depois"
sobrou=$(P -At -c "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace where n.nspname = 'public' and c.relname like 'grid\\_%'")
funcoes=$(P -At -c "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace where n.nspname = 'public' and p.proname like 'grid\\_%'")
echo "depois do desfazer: $sobrou tabelas e $funcoes funções do Grid"
[ "$sobrou" = "0" ] && [ "$funcoes" = "0" ] || { echo "FALHOU: o desfazer deixou objeto"; exit 1; }
P -f "$mig/grid-mesa.sql"
echo "rodar.sh: tudo passou"
