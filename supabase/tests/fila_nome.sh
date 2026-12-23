#!/usr/bin/env bash
# Aplicar `grid-nome-jogador.sql` com o Mestre gravando um nome ao mesmo tempo, com sessões de
# verdade:
#   1. com uma transação que não solta o combate, a migração e a volta desistem, a função fica como
#      estava, e quem grava noutro combate não fica preso;
#   2. a escolha que já corria com a função antiga aparece ao aplicar, e não depois.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

aqui="$(cd "$(dirname "$0")" && pwd)"
mig="$aqui/../migracoes"
[ -z "${GRID_MIGRACOES:-}" ] || mig="$GRID_MIGRACOES"
SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f7
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

MESA=bbbbbbbb-0000-0000-0000-0000000000f7
MAPA=cccccccc-0000-0000-0000-0000000000f7
C=dddddddd-0000-0000-0000-0000000000f7
C2=dddddddd-0000-0000-0000-0000000001f7

SQL -f "$mig/grid-nome-jogador-volta.sql"
SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa do nome', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  select id::uuid, '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef' from unnest(array['$C', '$C2']) id;
update public.grid_vista set vista = '{"v":1,"pecas":[{"peca":10,"dono":1}],"marcas":[]}', hash_visao = '0123456789abcdef'
 where combate_id = '$C';
SQLEOF

nomeia() { printf '%s' "select public.grid_definir_aparencia('$1', '$M', 1, 10, 'proprio', '$2', 'oculta', null)"; }
TRAVADO="select 1 - count(*) from (select 1 from public.grid_combate where id = '$C' for update skip locked) x"
ate_travar() {
  until [ "$(SQL -c "$TRAVADO")" != "0" ]; do
    kill -0 "$1" 2>/dev/null || break
    sleep 0.05
  done
}
FUNCAO="select md5(prosrc) from pg_proc where oid = 'public.grid_atualizar_aparencias(uuid,text,text)'::regprocedure"

# ------------------------------------------------- 1. a transação que não solta
# $1: o arquivo; $2: o nome que o outro combate recebe no meio da espera.
desiste() {
  local antes; antes=$(SQL -c "$FUNCAO")
  PGAPPNAME=fila_nome_segura SQL -o /dev/null -c "begin; select 1 from public.grid_combate where id = '$C' for update; select pg_sleep(60)" 2>/dev/null &
  local segura=$!
  ate_travar "$segura"
  SQL -f "$mig/$1" > "$pasta/aplica" 2>&1 &
  local aplica=$!
  until [ "$(SQL -c "select count(*) from pg_locks where not granted and relation = 'public.grid_combate'::regclass")" != "0" ]; do
    kill -0 "$aplica" 2>/dev/null || break
    sleep 0.05
  done
  # Chega depois da migração, fica na fila atrás dela, e entra assim que ela desiste.
  SQL -o /dev/null -c "set statement_timeout = '20s'; set role service_role; $(nomeia "$C2" "$2")" \
    || { echo "FALHOU: $1 prendeu a gravação de outro combate"; exit 1; }
  kill -0 "$segura" 2>/dev/null || { echo "FALHOU: a transação que segurava o combate acabou antes da hora"; exit 1; }
  if wait "$aplica"; then echo "FALHOU: $1 entrou com o combate travado"; exit 1; fi
  grep -qi 'lock timeout\|tempo limite' "$pasta/aplica" || { echo "FALHOU: $1 não desistiu pela espera: $(cat "$pasta/aplica")"; exit 1; }
  SQL -o /dev/null -c "select pg_terminate_backend(pid) from pg_stat_activity where application_name = 'fila_nome_segura'"
  wait "$segura" 2>/dev/null || true
  [ "$(SQL -c "$FUNCAO")" = "$antes" ] || { echo "FALHOU: $1 desistiu e a função mudou"; exit 1; }
}
desiste grid-nome-jogador.sql Lia
[ "$(SQL -c "select nome_texto from public.grid_aparencia where combate_id = '$C2'")" = Lia ] || { echo "FALHOU: a gravação do outro combate se perdeu"; exit 1; }

# ------------------------------------------- 2. a gravação que já corria
# O Mestre grava e só confirma quando a migração espera por ele.
SQL -o /dev/null <<SQLEOF &
begin;
set local role service_role;
$(nomeia "$C" Kael);
reset role;
do \$\$
begin
  for i in 1..1000 loop
    if exists (select 1 from pg_locks where not granted and relation = 'public.grid_combate'::regclass) then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'a migração não esperou a gravação que corria';
end \$\$;
commit;
SQLEOF
grava=$!
ate_travar "$grava"
SQL -f "$mig/grid-nome-jogador.sql"
wait "$grava" || { echo "FALHOU: a migração não esperou a gravação que corria"; exit 1; }
ok=$(SQL -c "select v.nseq = 1 and (select count(*) = 1 and min(r.nome) = 'Kael' from public.grid_vista_peca r where r.combate_id = v.combate_id)
  from public.grid_vista v where v.combate_id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: o nome gravado durante a migração não apareceu ao aplicar"; exit 1; }
desiste grid-nome-jogador-volta.sql Nina

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M'"
echo "fila_nome.sh: todas as provas passaram (com o combate preso, a migração e a volta desistem em 5 s; o nome que corria aparece ao aplicar)"
