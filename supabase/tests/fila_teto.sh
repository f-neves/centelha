#!/usr/bin/env bash
# O teto de mapas e de combates por mesa, com sessões de verdade ao mesmo tempo: falta um
# lugar, vários pedidos chegam juntos e só um entra. E a mesa que espera não segura a outra.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f5
MESA=bbbbbbbb-0000-0000-0000-0000000000f5
OUTRA=bbbbbbbb-0000-0000-0000-0000000001f5
MAPA=cccccccc-0000-0000-0000-0000000000f5
MAPA2=cccccccc-0000-0000-0000-0000000001f5
JUNTOS=6
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa quase cheia', '$M'), ('$OUTRA', 'Outra', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre'), ('$OUTRA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  ('$MAPA', '$MESA', 'Sala', '{}', '$M'), ('$MAPA2', '$OUTRA', 'Sala', '{}', '$M');
insert into public.grid_mapa (mesa_id, nome, texto, criado_por)
  select '$MESA', 'm', '{}', '$M' from generate_series(1, 198);
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  select '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef' from generate_series(1, 99);
SQLEOF

# Um pedido como o de quem chama: o mapa pelo Mestre, o combate pelo servidor. $1: a
# tabela; $2: a mesa; $3: o mapa. Escreve `entrou`, ou o erro.
pede() {
  if [ "$1" = grid_mapa ]; then
    SQL -c "set role authenticated" -c "select set_config('request.jwt.claims', '{\"sub\":\"$M\"}', false)" \
      -c "insert into public.grid_mapa (mesa_id, nome, texto, criado_por) values ('$2', 'junto', '{}', '$M')" \
      -c "select 'entrou'" 2>&1 || true
  else
    SQL -c "set role service_role" -c "select 'entrou' where public.grid_abrir_combate('$M', '$2', '$3', 'pgr', 'AQID',
      '0123456789abcdef', '{}', 'aaaaaaaaaaaaaaaa', '{}') is not null" 2>&1 || true
  fi
}

# $1: a tabela; $2: o teto; $3: a mensagem. Uma sessão segura a trava da mesa até todos
# esperarem por ela e o pedido da outra mesa ter entrado.
corrida() {
  local saidas="$pasta/$1-$2" antes trava pids=() p entraram recusados total
  mkdir "$saidas"
  antes=$(SQL -c "select count(*) from public.$1 where mesa_id = '$OUTRA'")
  SQL -o /dev/null <<SQLEOF &
begin;
select pg_advisory_xact_lock(hashtextextended('$1:$MESA', 0));
do \$\$
begin
  for i in 1..3000 loop
    if (select count(*) from pg_locks where locktype = 'advisory' and not granted
          and database = (select oid from pg_database where datname = current_database())) >= $JUNTOS
       and (select count(*) from public.$1 where mesa_id = '$OUTRA') > $antes then
      return;
    end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava $JUNTOS pedidos parados na trava da mesa, e o da outra mesa gravado';
end \$\$;
commit;
SQLEOF
  trava=$!
  until [ "$(SQL -c "select count(*) from pg_locks where locktype = 'advisory' and granted
                       and database = (select oid from pg_database where datname = current_database())")" != "0" ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
  for i in $(seq 1 "$JUNTOS"); do pede "$1" "$MESA" "$MAPA" > "$saidas/$i" & pids+=($!); done
  pede "$1" "$OUTRA" "$MAPA2" > /dev/null & pids+=($!)
  wait "$trava" || { echo "FALHOU: $1: a trava do teto"; exit 1; }
  for p in "${pids[@]}"; do wait "$p"; done
  entraram=$(cat "$saidas"/* | grep -c '^entrou$' || true)
  recusados=$(cat "$saidas"/* | grep -c "$3" || true)
  total=$(SQL -c "select count(*) from public.$1 where mesa_id = '$MESA'")
  { [ "$entraram" = 1 ] && [ "$recusados" = $((JUNTOS - 1)) ] && [ "$total" = "$2" ]; } \
    || { echo "FALHOU: $1: $entraram entraram e $recusados recusados com $3; a mesa ficou com $total de $2"; exit 1; }
}
corrida grid_mapa 200 mapas_demais
corrida grid_combate 100 combates_demais
# O teto do total: 999 combates, só 5 abertos, para o dos abertos não segurar no lugar dele.
SQL <<SQLEOF
update public.grid_combate set encerrado_em = now() where mesa_id = '$MESA'
  and id not in (select id from public.grid_combate where mesa_id = '$MESA' order by id limit 5);
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash, encerrado_em)
  select '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef', now() from generate_series(1, 899);
SQLEOF
corrida grid_combate 1000 combates_demais

SQL -c "delete from public.mesas where id in ('$MESA', '$OUTRA'); delete from auth.users where id = '$M'"
echo "fila_teto.sh: todas as provas passaram ($JUNTOS juntos por um lugar: 1 entrou, nos mapas, nos combates abertos e no total)"
