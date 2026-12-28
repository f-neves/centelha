#!/usr/bin/env bash
# `admin_definir_admin` com sessões de verdade ao mesmo tempo. Roda no banco do ambiente, depois do site.sh o montar.
#   1. dois admins, cada um tira o outro: um só consegue, e sobra um;
#   2. três admins em roda, cada um tira o seguinte: sobra sempre pelo menos um, e quem saiu não tirou ninguém depois;
#   3. dois promovem a mesma conta: uma linha só no histórico;
#   4. promover a conta que outro está apagando: espera, e ela não existe; sem um travar o outro;
#   5. dois admins que apagam a própria conta: sai um só; e o apagar com o tirar, nas duas ordens;
#   6. a rajada: nunca zero admins.
set -euo pipefail
SQL() { psql -X -q -At -v ON_ERROR_STOP=1 "$@"; }
falhou() { echo "FALHOU: $*"; exit 1; }
pasta=$(mktemp -d); trap 'rm -rf "$pasta"' EXIT
como() { printf "set role authenticated; select set_config('request.jwt.claims', json_build_object('sub', t.u(%s))::text, false)" "$1"; }
define() { printf 'select public.admin_definir_admin(t.u(%s), %s)' "$1" "$2"; }
# O que a conta $1 recebe ao pôr $3 na conta $2, sozinha na sessão.
pede() { SQL -c "$(como "$1")" -c "$(define "$2" "$3")" 2>&1 | tail -n +2 | tr -s '\r\n' ' ' || true; }
apaga() { SQL -c "$(como "$1")" -c "select public.excluir_minha_conta()" 2>&1 | tail -n +2 | tr -s '\r\n' ' ' || true; }
pede_ou_apaga() { if [ $# = 1 ]; then apaga "$1"; else pede "$@"; fi; }
admins() { SQL -c "select coalesce(string_agg(right(user_id::text, 1), '' order by user_id), '') from public.admins"; }
poe() { SQL -c "delete from public.admin_mudancas; insert into auth.users (id) select t.u(n) from unnest(array[$1]) n on conflict do nothing;
  insert into public.admins select t.u(n) from unnest(array[$1]) n on conflict do nothing; delete from public.admins where user_id not in (select t.u(n) from unnest(array[$1]) n)"; }
SQL -c "grant usage on schema t to authenticated; insert into auth.users (id) select t.u(n) from generate_series(1, 6) n on conflict do nothing"

# Deixa a primeira parada depois de mudar, com a transação aberta, e só então solta as outras; confere que esperam.
# $1: o comando da primeira, como ela; os outros: "quem conta admin".
atras() {
  local primeira=$1 i=0 p; shift
  PGAPPNAME=fila_admin_1 SQL -c "begin; $primeira; select pg_sleep(1.5); commit" > "$pasta/0" 2>&1 & local ids=($!)
  until [ "$(SQL -c "select count(*) from pg_stat_activity where application_name = 'fila_admin_1' and wait_event = 'PgSleep'")" = 1 ]; do
    kill -0 "${ids[0]}" 2>/dev/null || falhou "a primeira sessão caiu: $(cat "$pasta/0")"; sleep 0.05
  done
  for p in "$@"; do i=$((i + 1)); PGAPPNAME=fila_admin_n pede_ou_apaga $p > "$pasta/$i" & ids+=($!); done
  sleep 0.7
  [ "$(SQL -c "select count(*) from pg_stat_activity where application_name = 'fila_admin_n' and wait_event_type = 'Lock'")" = $# ] || falhou "alguém não esperou a primeira"
  wait "${ids[@]}"
}

poe 1,2
atras "$(como 1); $(define 2 false)" "2 1 false"
[ "$(admins)" = 1 ] && grep -q sem_permissao "$pasta/1" || falhou "um tira o outro: sobrou $(admins), $(cat "$pasta/1")"
poe 1,2
atras "$(como 2); $(define 1 false)" "1 2 false" "1 1 false" "1 3 true"
[ "$(admins)" = 2 ] && [ "$(cat "$pasta"/[123] | grep -o sem_permissao | wc -l)" = 3 ] || falhou "quem saiu ainda mudou: $(admins), $(cat "$pasta"/[123])"

poe 1,2,3
atras "$(como 1); $(define 2 false)" "2 3 false" "3 1 false"
[ "$(admins)" = 3 ] && grep -q sem_permissao "$pasta/1" && grep -q '^t' "$pasta/2" || falhou "a roda de três: $(admins), $(cat "$pasta"/[12])"

poe 1,2
atras "$(como 1); $(define 4 true)" "2 4 true"
[ "$(admins)" = 124 ] && grep -q '^f' "$pasta/1" && [ "$(SQL -c 'select count(*) from public.admin_mudancas')" = 1 ] || falhou "dois promovem a mesma: $(admins), $(cat "$pasta/1")"

# A conta sendo apagada, comum e admin.
for quem in "1,2" "1,2,5"; do
  SQL -c "insert into auth.users (id) values (t.u(5)) on conflict do nothing"; poe $quem
  atras "$(como 1); select public.admin_excluir_conta(t.u(5))" "2 5 true"
  [ "$(admins)" = 12 ] && grep -q conta_inexistente "$pasta/1" || falhou "a conta que se apaga ($quem): $(admins), $(cat "$pasta/1")"
done
# E ao contrário: o apagar espera quem a promove, e leva a linha junto.
poe 1,2; SQL -c "insert into auth.users (id) values (t.u(5)) on conflict do nothing"
SQL -c "begin; $(como 1); $(define 5 true); select pg_sleep(1); commit" > /dev/null & p=$!
sleep 0.4; SQL -c "$(como 2)" -c "select public.admin_excluir_conta(t.u(5))" > /dev/null; wait $p
[ "$(admins)" = 12 ] || falhou "o apagar que esperou: $(admins)"

# Dois que apagam a própria conta, e o apagar com o tirar.
poe 1,2
atras "$(como 1); select public.excluir_minha_conta()" 2
[ "$(admins)" = 2 ] && grep -q ultimo_admin "$pasta/1" || falhou "dois apagam a conta: $(admins), $(cat "$pasta/1")"
poe 1,2
atras "$(como 1); $(define 2 false)" 2
[ "$(admins)" = 1 ] && ! grep -q ERR "$pasta/1" || falhou "tirado, e então apaga a conta: $(admins), $(cat "$pasta/1")"
poe 1,2
atras "$(como 2); select public.excluir_minha_conta()" "1 2 false"
[ "$(admins)" = 1 ] && grep -q conta_inexistente "$pasta/1" || falhou "tirar quem se apaga: $(admins), $(cat "$pasta/1")"

# A rajada: seis contas, todas tentando tirar e pôr todas.
poe 1,2,3,4,6
for n in 1 2 3 4 6; do
  { como $n; echo ";"; for i in $(seq 1 80); do define $((RANDOM % 6 + 1)) $([ $((RANDOM % 3)) = 0 ] && echo true || echo false); echo ";"; done; } > "$pasta/r$n.sql"
done
: > "$pasta/menor"
( while [ ! -e "$pasta/fim" ]; do SQL -c 'select count(*) from public.admins' >> "$pasta/menor"; done ) & vigia=$!
ids=(); for n in 1 2 3 4 6; do psql -X -q -At -f "$pasta/r$n.sql" > "$pasta/s$n" 2>&1 & ids+=($!); done
wait "${ids[@]}"; touch "$pasta/fim"; wait $vigia
grep -h ERR "$pasta"/s* | grep -v 'sem_permissao\|a_si_mesmo\|ultimo_admin\|conta_inexistente' && falhou "um erro que não é recusa"
[ "$(sort -n "$pasta/menor" | head -1)" -ge 1 ] && [ -n "$(admins)" ] || falhou "a rajada zerou os admins"
mudou=$(cat "$pasta"/s* | tr -d '\r' | grep -c '^t$' || true)
[ "$mudou" -ge 4 ] && [ "$mudou" = "$(SQL -c 'select count(*) from public.admin_mudancas')" ] || falhou "o histórico não bate: $mudou"
SQL -c "delete from public.admin_mudancas; insert into public.admins values (t.u(9)); delete from auth.users where id in (select t.u(n) from generate_series(1, 6) n)"
echo "fila_admin.sh: todas as provas passaram (na rajada de 400 pedidos, $mudou mudanças, e nunca zero admins)"
