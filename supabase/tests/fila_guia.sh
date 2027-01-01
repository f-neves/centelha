#!/usr/bin/env bash
# O lugar da imagem-guia com sessões de verdade ao mesmo tempo: o último da mesa, os últimos bytes da conta em mesas
# diferentes, e o mesmo pedido repetido. Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-000000001600
JUNTOS=6
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT
mesa() { echo "bbbbbbbb-0000-0000-0000-00000000160$1"; }

SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) select ('bbbbbbbb-0000-0000-0000-00000000160' || n)::uuid, 'Mesa', '$M' from generate_series(0, $JUNTOS) n;
insert into public.mesa_membros (mesa_id, user_id, papel) select ('bbbbbbbb-0000-0000-0000-00000000160' || n)::uuid, '$M', 'mestre' from generate_series(0, $JUNTOS) n;
insert into public.grid_guia (arquivo, mesa_id, dono, bytes) select gen_random_uuid(), '$(mesa 0)', '$M', 1 from generate_series(1, 18);
SQLEOF

# Um pedido como o Mestre: o caminho, ou o erro.
pede() {
  SQL -c "set role authenticated" -c "select set_config('request.jwt.claims', '{\"sub\":\"$M\"}', false) is null" \
    -c "select public.grid_reservar_guia($1)->>'caminho'" 2>&1 | grep -v '^f$' || true
}

# $1: o nome; $2: a trava que segura todos; o resto: um pedido por sessão. Só se solta quando todos esperam por ela.
corrida() {
  local saidas="$pasta/$1" segura="$2" trava pids=() p n=0
  shift 2
  mkdir "$saidas"
  SQL -o /dev/null <<SQLEOF &
set application_name = 'segura';
begin;
select pg_advisory_xact_lock(hashtextextended('$segura', 0));
do \$\$
begin
  for i in 1..3000 loop
    perform pg_stat_clear_snapshot();
    if (select count(*) from pg_stat_activity where datname = current_database() and wait_event_type = 'Lock') >= $# then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava $# pedidos parados na trava';
end \$\$;
commit;
SQLEOF
  trava=$!
  until [ "$(SQL -c "select count(*) from pg_stat_activity where datname = current_database()
                       and application_name = 'segura' and wait_event = 'PgSleep'")" != 0 ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
  for p in "$@"; do n=$((n + 1)); pede "$p" > "$saidas/$n" & pids+=($!); done
  wait "$trava" || { echo "FALHOU: $(basename "$saidas"): a trava"; exit 1; }
  for p in "${pids[@]}"; do wait "$p"; done
}
# $1: a corrida; $2: o trecho; $3: em quantas respostas ele tem de estar.
tem() {
  local n
  n=$(cat "$pasta/$1"/* | grep -c -- "$2" || true)
  [ "$n" = "$3" ] || { echo "FALHOU: $1: $n respostas com '$2', e não $3"; cat "$pasta/$1"/*; exit 1; }
}
conta() { [ "$(SQL -c "$1")" = "$2" ] || { echo "FALHOU: $3"; exit 1; }; }

# Faltam dois lugares na mesa. O mesmo pedido repetido ocupa um só.
pedidos=()
for i in $(seq 1 "$JUNTOS"); do pedidos+=("'$(mesa 0)', 'eeeeeeee-0000-0000-0000-000000001600', 1"); done
corrida repetido "grid_guia:$(mesa 0)" "${pedidos[@]}"
tem repetido '\.webp$' "$JUNTOS"
conta "select count(*) from public.grid_guia where mesa_id = '$(mesa 0)'" 19 "o pedido repetido ocupou mais de um lugar"
# Falta um.
pedidos=()
for i in $(seq 1 "$JUNTOS"); do pedidos+=("'$(mesa 0)', gen_random_uuid(), 1"); done
corrida mesa "grid_guia:$(mesa 0)" "${pedidos[@]}"
tem mesa '\.webp$' 1
tem mesa guias_demais $((JUNTOS - 1))
conta "select count(*) from public.grid_guia where mesa_id = '$(mesa 0)'" 20 "a mesa não ficou com 20 lugares"
# A conta com 97 MB: cabe mais um arquivo de 3, e cada pedido vem de uma mesa.
SQL -c "delete from public.grid_guia" -c "insert into public.grid_guia (arquivo, mesa_id, dono, bytes)
  select gen_random_uuid(), gen_random_uuid(), '$M', 1048576 from generate_series(1, 97)"
pedidos=()
for i in $(seq 1 "$JUNTOS"); do pedidos+=("'$(mesa "$i")', gen_random_uuid(), 3145728"); done
corrida conta "grid_guia:conta:$M" "${pedidos[@]}"
tem conta '\.webp$' 1
tem conta conta_cheia $((JUNTOS - 1))
conta "select sum(bytes) from public.grid_guia where dono = '$M'" 104857600 "a conta não parou em 100 MB"

SQL -c "delete from public.grid_guia; delete from public.mesas where mestre_id = '$M'; delete from auth.users where id = '$M'"
echo "fila_guia.sh: todas as provas passaram ($JUNTOS sessões juntas em cada corrida)"
