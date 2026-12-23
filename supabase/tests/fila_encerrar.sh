#!/usr/bin/env bash
# Encerrar e gravar ao mesmo tempo, com sessões de verdade. Uma segura a trava do combate
# até as outras esperarem por ela, nas duas ordens:
#   1. o encerrar na frente: o lance do Mestre, a jogada, o nome, a anotação, o mostrar e a
#      peça que já esperavam são recusados, e nada deles fica; um segundo encerrar não muda
#      a hora do primeiro;
#   2. o lance na frente: ele entra, e o encerrar vem depois, com o lance gravado;
#   3. uma rajada de encerrar e reabrir: a marca da lista nunca se separa da data, e os avisos
#      no canal alternam pela ordem do contador, com o último igual ao que ficou;
#   4. reabrir com um lugar só na mesa: vários juntos, um consegue.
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
insert into public.grid_peca (combate_id, peca, nome) values ('$C', 1, 'Guarda');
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
  SQL -o "$pasta/segura" <<SQLEOF &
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
segura "$(encerra "$C" true)" "$NA_LINHA" 7
ate_travar "$COMBATE_TRAVADO"
manda mestre "$(lance grid_anexar_com_mapa "$M")"
manda jogada "$(lance grid_anexar_do_jogador "$J")"
manda nome "$COMO_SERVIDOR; select public.grid_definir_aparencia('$C', '$M', 1, 1, 'proprio', 'x', 'oculta', null)"
manda anotacao "$COMO_SERVIDOR; select public.grid_definir_anotacao('$C', '$M', 1, 'x')"
manda mostrar "$COMO_MESTRE; select public.grid_mostrar_combate('$C', 'x')"
manda peca "$COMO_MESTRE; update public.grid_peca set nome = 'x' where combate_id = '$C'"
manda encerrar "$(encerra "$C" true)"
wait "$trava" || { echo "FALHOU: a sessão que encerra deu erro"; exit 1; }
espera
for q in mestre jogada nome anotacao mostrar peca; do
  grep -q combate_encerrado "$pasta/$q" || { echo "FALHOU: $q esperou o encerrar e não foi recusado: $(cat "$pasta/$q")"; exit 1; }
done
ok=$(SQL -c "select c.seq = 0 and c.encerrado_em is not null
    and not exists (select 1 from public.grid_evento e where e.combate_id = c.id)
    and exists (select 1 from public.grid_peca p where p.combate_id = c.id and p.nome = 'Guarda')
    and not exists (select 1 from public.grid_aparencia a where a.combate_id = c.id)
    and not exists (select 1 from public.grid_anotacao a where a.combate_id = c.id)
    and not exists (select 1 from public.grid_combate_mostrado s where s.combate_id = c.id)
  from public.grid_combate c where c.id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: ficou algo gravado no combate encerrado"; exit 1; }
hora=$(grep '"encerrado_em": "' "$pasta/segura")
{ [ -n "$hora" ] && [ "$(grep encerrado_em "$pasta/encerrar")" = "$hora" ] \
  && [ "$(SQL -c "select jsonb_build_object('encerrado_em', encerrado_em) from public.grid_combate where id = '$C'")" = "$hora" ]; } \
  || { echo "FALHOU: dois encerrar juntos, e a hora não ficou a do primeiro"; exit 1; }

# --------------------------------------------------- 2. o lance na frente
SQL -o /dev/null -c "$(encerra "$C" false)"
segura "$(lance grid_anexar_com_mapa "$M")" "$NA_LINHA" 1
ate_travar "$COMBATE_TRAVADO"
SQL -o /dev/null -c "$(encerra "$C" true)" || { echo "FALHOU: o encerrar que esperou o lance deu erro"; exit 1; }
wait "$trava" || { echo "FALHOU: a sessão do lance deu erro"; exit 1; }
ok=$(SQL -c "select seq = 1 and encerrado_em is not null from public.grid_combate where id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: o lance que chegou antes se perdeu, ou o combate não encerrou"; exit 1; }

# ------------------------------------------- 3. a rajada de encerrar e reabrir
SQL -o /dev/null -c "$(encerra "$C" false); select public.grid_mostrar_combate('$C', 'A ponte')"
: > "$pasta/vezes.sql"
for i in $(seq 1 25); do printf '%s;\n%s;\n' "$(encerra "$C" true)" "$(encerra "$C" false)" >> "$pasta/vezes.sql"; done
for i in $(seq 1 "$JUNTOS"); do SQL -o /dev/null -f "$pasta/vezes.sql" > "$pasta/vez$i" 2>&1 & pids+=($!); done
SEPARADAS="select count(*) from public.grid_combate_mostrado s join public.grid_combate c on c.id = s.combate_id
  where c.id = '$C' and s.encerrado <> (c.encerrado_em is not null)"
for i in $(seq 1 200); do echo "$SEPARADAS;"; done > "$pasta/olha.sql"
separadas=$(SQL -f "$pasta/olha.sql" | sort -u)
for p in "${pids[@]}"; do wait "$p" || { echo "FALHOU: a rajada deu erro: $(cat "$pasta"/vez*)"; exit 1; }; done
pids=()
{ [ "$separadas" = 0 ] && [ "$(SQL -c "$SEPARADAS")" = 0 ]; } || { echo "FALHOU: a marca da lista se separou da data"; exit 1; }
ok=$(SQL -c "with a as (
    select (payload->>'e')::boolean e, (payload->>'n')::bigint n,
           lag((payload->>'e')::boolean) over (order by (payload->>'n')::bigint) antes
      from realtime.messages where event = 'combate' and topic = 'combate:$C:jogadores')
  select count(*) >= 4 and count(distinct n) = count(*) and bool_and(antes is distinct from e)
     and (array_agg(e order by n desc))[1] = (select encerrado_em is not null from public.grid_combate where id = '$C')
     and max(n) = (select nseq from public.grid_vista where combate_id = '$C') from a")
[ "$ok" = t ] || { echo "FALHOU: os avisos da rajada saíram fora de ordem ou não batem com o combate"; exit 1; }
SQL -o /dev/null -c "$(encerra "$C" true)"

# -------------------------------------------------- 4. reabrir no último lugar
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
echo "fila_encerrar.sh: todas as provas passaram (6 gravações à espera do encerrar, todas recusadas; dois encerrar com a mesma hora; o lance que chega antes fica; a marca bate com a data em $((JUNTOS * 50)) trocas; $JUNTOS reabrindo juntos por um lugar: 1)"
