#!/usr/bin/env bash
# O jogador que abre o combate, com sessões de verdade ao mesmo tempo:
#   1. vários jogadores sem N abrem juntos, cada um em duas sessões: um N por pessoa,
#      sem buraco, e as duas leem o que ficou gravado;
#   2. uma gravação entra no meio da leitura de quem abre: a vista e o mapa que ele
#      recebe são os dois de antes dela, nunca um de cada.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f4
MESA=bbbbbbbb-0000-0000-0000-0000000000f4
MAPA=cccccccc-0000-0000-0000-0000000000f4
J() { printf 'aaaaaaaa-0000-0000-00f4-%012d' "$1"; }
JUNTOS=8
pasta="$(mktemp -d)"
trap 'rm -rf "$pasta"' EXIT

{
  echo "insert into auth.users (id) values ('$M');"
  echo "insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa de abrir juntos', '$M');"
  echo "insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');"
  echo "insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{\"v\":1}', '$M');"
  for i in $(seq 1 $((JUNTOS + 2))); do
    echo "insert into auth.users (id) values ('$(J "$i")');"
    echo "insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$(J "$i")', 'jogador');"
  done
} | SQL
COMBATE=$(SQL -c "set role service_role" -c "select public.grid_abrir_combate('$M', '$MESA', '$MAPA', 'pgr', 'AQID',
  '0123456789abcdef', '{\"vista\":0}', 'aaaaaaaaaaaaaaaa', '{\"mapa\":0}')->>'id'" | tail -n 1)

# O jogador `$1` abre o combate; a resposta fica em `$pasta/$1`, ou em `$pasta/$2`.
abre() {
  SQL -c "set role authenticated" -c "select set_config('request.jwt.claims', '{\"sub\":\"$(J "$1")\"}', false)" \
    -c "select public.grid_abrir_do_jogador('$COMBATE')" | tail -n 1 > "$pasta/${2:-$1}"
}
# Em SQL: espera até `$1` sessões pararem numa trava consultiva deste banco.
espera() {
  cat <<SQLEOF
do \$\$
begin
  for i in 1..3000 loop
    if (select count(*) from pg_locks where locktype = 'advisory' and not granted
          and database = (select oid from pg_database where datname = current_database())) >= $1 then
      return;
    end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava $1 sessões paradas na trava';
end \$\$;
SQLEOF
}
# Espera a sessão que segura a trava tomá-la (ou morrer).
segurou() {
  until [ "$(SQL -c "select count(*) from pg_locks where locktype = 'advisory' and granted
                       and database = (select oid from pg_database where datname = current_database())")" != "0" ]; do
    kill -0 "$1" 2>/dev/null || break
    sleep 0.05
  done
}

# ------------------------------------------------------------- 1. juntos
# Uma sessão segura a trava dos números até todos estarem à espera dela.
{ echo "begin; select pg_advisory_xact_lock(hashtextextended('grid_jogador:$MESA', 0));"; espera $((2 * JUNTOS)); echo "commit;"; } \
  | SQL -o /dev/null &
trava=$!
segurou "$trava"
pids=()
for i in $(seq 1 "$JUNTOS"); do abre "$i" & pids+=($!); abre "$i" "$i-outra" & pids+=($!); done
falhas=0
wait "$trava" || falhas=$((falhas + 1))
for p in "${pids[@]}"; do wait "$p" || falhas=$((falhas + 1)); done
[ "$falhas" = "0" ] || { echo "FALHOU: $falhas sessões deram erro ao abrir juntas"; exit 1; }
ok=$(SQL -c "select count(*) = $JUNTOS and min(n) = 1 and max(n) = $JUNTOS and count(distinct usuario) = $JUNTOS
               from public.grid_jogador where mesa_id = '$MESA'")
[ "$ok" = "t" ] || { echo "FALHOU: quem abriu junto ficou com número repetido, faltando ou com buraco"; exit 1; }
for i in $(seq 1 "$JUNTOS"); do
  ok=$(SQL -v r="$(cat "$pasta/$i")" -v o="$(cat "$pasta/$i-outra")" \
    <<< "select (:'r'::jsonb->>'eu')::bigint = n and (:'o'::jsonb->>'eu')::bigint = n from public.grid_jogador
                                           where mesa_id = '$MESA' and usuario = '$(J "$i")'")
  [ "$ok" = "t" ] || { echo "FALHOU: o jogador $i leu um N que não é o dele"; exit 1; }
done

# ------------------------------------------- 2. a gravação no meio da leitura
# $1: a resposta; $2: o `aseq` esperado, que é também o número da vista e do mapa; $3: o N.
foto() {
  SQL -v r="$1" <<< "select r->>'vista' = '{\"vista\":$2}' and r->'aseq' = '$2' and r->'eu' = '$3'
    and r->'mapa' = jsonb_build_object('m', $2 + 1, 'a', $2, 't', '{\"mapa\":$2}') from (select :'r'::jsonb as r) x"
}
# A função `$1` (argumentos `$2`, passados como `$3`) é uma das que a leitura chama por
# dentro. Neste trecho ela espera uma trava antes de ler, e a sessão que a segura grava (e
# confirma) uma vista e um mapa novos antes de soltar. Quem abre é o jogador `$4`, que
# ainda não tem N; a gravação é a de número `$5`.
no_meio() {
  SQL <<SQLEOF
begin;
alter function public.$1($2) rename to $1_real;
create function public.$1($2) returns jsonb language plpgsql stable security definer set search_path = '' as \$\$
begin
  perform pg_advisory_xact_lock(20261222);
  return public.$1_real($3);
end \$\$;
commit;
SQLEOF
  {
    echo "select pg_advisory_lock(20261222);"
    espera 1
    echo "select public.grid_anexar_com_mapa('$COMBATE', $5 - 1, '$M', gen_random_uuid(),
            '[{\"v\":1,\"seq\":$5,\"tipo\":\"porta\"}]', 'BAUG', '1111111111111111', false, '{\"v\":1}',
            '{\"vista\":$5}', 'bbbbbbbbbbbbbbbb', '{\"mapa\":$5}');"
    echo "select pg_advisory_unlock(20261222);"
  } | SQL -o /dev/null &
  trava=$!
  segurou "$trava"
  abre "$4" || { echo "FALHOU: abrir durante a gravação deu erro"; exit 1; }
  wait "$trava" || { echo "FALHOU: a gravação no meio da leitura deu erro"; exit 1; }
  SQL <<SQLEOF
begin;
drop function public.$1($2);
alter function public.$1_real($2) rename to $1;
commit;
SQLEOF
  [ "$(foto "$(cat "$pasta/$4")" $(($5 - 1)) "$4")" = "t" ] \
    || { echo "FALHOU: a vista e o mapa de quem abriu não são do mesmo momento ($1): $(cat "$pasta/$4")"; exit 1; }
  abre "$4"
  [ "$(foto "$(cat "$pasta/$4")" "$5" "$4")" = "t" ] \
    || { echo "FALHOU: a gravação do meio não apareceu ao abrir de novo ($1): $(cat "$pasta/$4")"; exit 1; }
}
# A primeira é o fim da leitura da vista; a segunda, a do mapa.
no_meio grid_aparencias_atuais "p_combate uuid, p_audiencia text" "p_combate, p_audiencia" $((JUNTOS + 1)) 1
no_meio grid_mapa_de_agora "p_combate uuid" "p_combate" $((JUNTOS + 2)) 2

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M' or id::text like 'aaaaaaaa-0000-0000-00f4-%'"
echo "fila_abrir.sh: todas as provas passaram ($JUNTOS abrindo juntos, em duas sessões cada, e uma gravação no meio de cada leitura)"
