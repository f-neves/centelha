#!/usr/bin/env bash
# Encerrar e gravar ao mesmo tempo, com sessões de verdade. Uma segura a trava do combate
# até as outras esperarem por ela, nas duas ordens:
#   1. o encerrar na frente: o lance do Mestre, a jogada, o nome, a anotação e o mostrar que
#      já esperavam são recusados, e nada deles fica;
#   2. o lance na frente: ele entra, e o encerrar vem depois, com o lance gravado;
#   3. reabrir com um lugar só na mesa: vários juntos, um consegue.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f6
J=aaaaaaaa-0000-0000-0000-0000000001f6
MESA=bbbbbbbb-0000-0000-0000-0000000000f6
MAPA=cccccccc-0000-0000-0000-0000000000f6
C=dddddddd-0000-0000-0000-0000000000f6
JUNTOS=6
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

SQL -o /dev/null <<SQLEOF
insert into auth.users (id) values ('$M'), ('$J');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa do encerrar', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre'), ('$MESA', '$J', 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values ('$C', '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef');
select public.grid_dar_numeros('$MESA', '$J');
SQLEOF

COMO_MESTRE="set role authenticated; select set_config('request.jwt.claims', '{\"sub\":\"$M\"}', false)"
COMO_SERVIDOR="set role service_role"
encerra() { printf '%s' "$COMO_MESTRE; select public.grid_encerrar_combate('$1', $2)"; }
# $1: a função que grava; $2: quem.
lance() {
  printf '%s' "$COMO_SERVIDOR; select public.$1('$C', 0, '$2', gen_random_uuid(),
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', 1, 'tipo', 'movida')),
    'BAUG', '1111111111111111', false, null, null, null, null)"
}
# Quem espera a linha do combate espera a transação que a tem, ou a vez de esperar por ela.
NA_LINHA="select count(distinct pid) from pg_locks where not granted
  and (transactionid = pg_current_xact_id()::xid
    or locktype = 'tuple' and database = (select oid from pg_database where datname = current_database()))"
NA_MESA="select count(*) from pg_locks where locktype = 'advisory' and not granted
  and database = (select oid from pg_database where datname = current_database())"

# Roda $1 numa transação e só a confirma quando $3 sessões esperam (a conta é $2).
segura() {
  SQL -o /dev/null <<SQLEOF &
begin;
$1;
reset role;
do \$\$
begin
  for i in 1..3000 loop
    if ($2) >= $3 then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava $3 sessões paradas na trava';
end \$\$;
commit;
SQLEOF
  trava=$!
}
ate_travar() {
  until [ "$(SQL -c "$1")" != "0" ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
}
COMBATE_TRAVADO="select 1 - count(*) from (select 1 from public.grid_combate where id = '$C' for update skip locked) x"
MESA_TRAVADA="select count(*) from pg_locks where locktype = 'advisory' and granted
  and database = (select oid from pg_database where datname = current_database())"
pids=()
manda() { SQL -c "$2" > "$pasta/$1" 2>&1 & pids+=($!); }
espera() { for p in "${pids[@]}"; do wait "$p" || true; done; pids=(); }

# ------------------------------------------------- 1. o encerrar na frente
segura "$(encerra "$C" true)" "$NA_LINHA" 5
ate_travar "$COMBATE_TRAVADO"
manda mestre "$(lance grid_anexar_com_mapa "$M")"
manda jogada "$(lance grid_anexar_do_jogador "$J")"
manda nome "$COMO_SERVIDOR; select public.grid_definir_aparencia('$C', '$M', 1, 1, 'proprio', 'x', 'oculta', null)"
manda anotacao "$COMO_SERVIDOR; select public.grid_definir_anotacao('$C', '$M', 1, 'x')"
manda mostrar "$COMO_MESTRE; select public.grid_mostrar_combate('$C', 'x')"
wait "$trava" || { echo "FALHOU: a sessão que encerra deu erro"; exit 1; }
espera
for q in mestre jogada nome anotacao mostrar; do
  grep -q combate_encerrado "$pasta/$q" || { echo "FALHOU: $q esperou o encerrar e não foi recusado: $(cat "$pasta/$q")"; exit 1; }
done
ok=$(SQL -c "select c.seq = 0 and c.encerrado_em is not null
    and not exists (select 1 from public.grid_evento e where e.combate_id = c.id)
    and not exists (select 1 from public.grid_aparencia a where a.combate_id = c.id)
    and not exists (select 1 from public.grid_anotacao a where a.combate_id = c.id)
    and not exists (select 1 from public.grid_combate_mostrado s where s.combate_id = c.id)
  from public.grid_combate c where c.id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: ficou algo gravado no combate encerrado"; exit 1; }

# --------------------------------------------------- 2. o lance na frente
SQL -o /dev/null -c "$(encerra "$C" false)"
segura "$(lance grid_anexar_com_mapa "$M")" "$NA_LINHA" 1
ate_travar "$COMBATE_TRAVADO"
SQL -o /dev/null -c "$(encerra "$C" true)" || { echo "FALHOU: o encerrar que esperou o lance deu erro"; exit 1; }
wait "$trava" || { echo "FALHOU: a sessão do lance deu erro"; exit 1; }
ok=$(SQL -c "select seq = 1 and encerrado_em is not null from public.grid_combate where id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: o lance que chegou antes se perdeu, ou o combate não encerrou"; exit 1; }

# -------------------------------------------------- 3. reabrir no último lugar
E() { printf 'eeeeeeee-0000-0000-0000-0000000000%02d' "$1"; }
SQL <<SQLEOF
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  select '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef' from generate_series(1, 99);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash, encerrado_em)
  select ('eeeeeeee-0000-0000-0000-0000000000' || lpad(i::text, 2, '0'))::uuid, '$MESA', '$MAPA', 'pgr', '$M', 0,
         '\x010203', '0123456789abcdef', now()
    from generate_series(1, $JUNTOS) i;
SQLEOF
segura "select pg_advisory_xact_lock(hashtextextended('grid_combate:$MESA', 0))" "$NA_MESA" "$JUNTOS"
ate_travar "$MESA_TRAVADA"
for i in $(seq 1 "$JUNTOS"); do manda "reabre$i" "$(encerra "$(E "$i")" false)"; done
wait "$trava" || { echo "FALHOU: o reabrir não passa pela trava da mesa"; exit 1; }
espera
abriram=$(cat "$pasta"/reabre* | grep -c '"encerrado_em": null' || true)
recusados=$(cat "$pasta"/reabre* | grep -c 'combates_demais' || true)
abertos=$(SQL -c "select count(*) from public.grid_combate where mesa_id = '$MESA' and encerrado_em is null")
{ [ "$abriram" = 1 ] && [ "$recusados" = $((JUNTOS - 1)) ] && [ "$abertos" = 100 ]; } \
  || { echo "FALHOU: $abriram reabriram e $recusados recusados; a mesa ficou com $abertos abertos"; exit 1; }

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id in ('$M', '$J')"
echo "fila_encerrar.sh: todas as provas passaram (5 gravações à espera do encerrar, todas recusadas; o lance que chega antes fica; $JUNTOS reabrindo juntos por um lugar: 1)"
