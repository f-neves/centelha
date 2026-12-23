#!/usr/bin/env bash
# Aplicar `grid-nome-jogador.sql` com o Mestre gravando um nome ao mesmo tempo, com sessões de
# verdade: a escolha que já corria com a função antiga aparece ao aplicar, e não depois.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

aqui="$(cd "$(dirname "$0")" && pwd)"
mig="$aqui/../migracoes"
[ -z "${GRID_MIGRACOES:-}" ] || mig="$GRID_MIGRACOES"
SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f7
MESA=bbbbbbbb-0000-0000-0000-0000000000f7
MAPA=cccccccc-0000-0000-0000-0000000000f7
C=dddddddd-0000-0000-0000-0000000000f7

SQL -f "$mig/grid-nome-jogador-volta.sql"
SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa do nome', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values ('$C', '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef');
update public.grid_vista set vista = '{"v":1,"pecas":[{"peca":10,"dono":1}],"marcas":[]}', hash_visao = '0123456789abcdef'
 where combate_id = '$C';
SQLEOF

# O Mestre grava e só confirma quando a migração espera por ele.
SQL -o /dev/null <<SQLEOF &
begin;
set local role service_role;
select public.grid_definir_aparencia('$C', '$M', 1, 10, 'proprio', 'Kael', 'oculta', null);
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
until [ "$(SQL -c "select 1 - count(*) from (select 1 from public.grid_combate where id = '$C' for update skip locked) x")" != "0" ]; do
  kill -0 "$grava" 2>/dev/null || break
  sleep 0.05
done
SQL -f "$mig/grid-nome-jogador.sql"
wait "$grava" || { echo "FALHOU: a migração não esperou a gravação que corria"; exit 1; }
ok=$(SQL -c "select v.nseq = 1 and (select count(*) = 1 and min(r.nome) = 'Kael' from public.grid_vista_peca r where r.combate_id = v.combate_id)
  from public.grid_vista v where v.combate_id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: o nome gravado durante a migração não apareceu ao aplicar"; exit 1; }

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M'"
echo "fila_nome.sh: todas as provas passaram (o nome que corria com a migração aparece ao aplicar)"
