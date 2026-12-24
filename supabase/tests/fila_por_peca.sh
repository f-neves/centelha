#!/usr/bin/env bash
# Pôr a peça pela ficha enquanto o site mexe na mesma ficha, com sessões de verdade. Uma segura
# as travas até a outra esperar por ela, nas duas ordens:
#   1. a ficha muda de mesa na frente: o pôr que esperava recusa (`ficha_desconhecida`), e nada
#      dele fica;
#   2. a ficha é apagada na frente: o mesmo;
#   3. o pôr na frente: a peça entra, e o apagar vem depois, sem travar um ao outro, com a peça
#      na mesa e sem o vínculo;
#   4. uma rajada de pôr, apagar e trocar de mesa: nenhum impasse, e nenhuma peça com ficha de
#      outra mesa no momento em que entrou;
#   5. o pôr e quem trava a ficha e depois mexe no combate (apagar a mesa) ou na peça posta por ela
#      (apagar a ficha), passo a passo: nenhum impasse. Trave o combate antes da ficha, e dá;
#   6. a migração e a volta com uma leitura aberta em `grid_peca`: em 5 s desistem, e nada muda.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f8
O=aaaaaaaa-0000-0000-0000-0000000001f8
mig="${GRID_MIGRACOES:-$(cd "$(dirname "$0")/../migracoes" && pwd)}"
MESA=bbbbbbbb-0000-0000-0000-0000000000f8
OUTRA=bbbbbbbb-0000-0000-0000-0000000001f8
MAPA=cccccccc-0000-0000-0000-0000000000f8
C=dddddddd-0000-0000-0000-0000000000f8
VEZES=40
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

F() { printf 'eeeeeeee-0000-0000-0008-%012d' "$1"; }
SQL -o /dev/null <<SQLEOF
insert into auth.users (id) values ('$M'), ('$O');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa das fichas', '$M'), ('$OUTRA', 'Outra', '$O');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre'), ('$OUTRA', '$O', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values ('$C', '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef');
insert into public.personagens (id, nome, dono_id, mesa_id)
  select ('eeeeeeee-0000-0000-0008-' || lpad(i::text, 12, '0'))::uuid, 'Ficha', '$M', '$MESA'
    from generate_series(1, $((VEZES + 4))) i;
SQLEOF

# Põe a peça $2 pela ficha $1, no `seq` em que o combate estiver (como o dono do banco, que lê o `seq`; a permissão se
# prova em por_peca.sql).
poe() {
  printf '%s' "select public.grid_anexar_peca('$C', s.seq, '$M', gen_random_uuid(),
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', s.seq + 1, 'tipo', 'colocada', 'peca', $2,
      'corpo', jsonb_build_object('dono', 'mestre'))),
    'BAUG', '1111111111111111', false, null, null, null, null, 'Guarda', 'ficha', '$1', null, '{\"raio\": 23}')
    from public.grid_combate s where s.id = '$C'"
}
# Quem espera uma linha espera a transação que a tem, ou a vez de esperar por ela.
NA_LINHA="select count(distinct pid) from pg_locks where not granted
  and (transactionid = pg_current_xact_id()::xid
    or locktype = 'tuple' and database = (select oid from pg_database where datname = current_database()))"

# Roda $1 numa transação e só a confirma quando outra sessão espera por ela. Com $2, roda-o depois da espera e desfaz tudo.
segura() {
  SQL -o "$pasta/segura" <<SQLEOF &
begin;
$1;
reset role;
do \$\$
begin
  for i in 1..3000 loop
    if ($NA_LINHA) >= 1 then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava uma sessão parada na trava';
end \$\$;
${2:-};
$([ $# = 1 ] && echo commit || echo rollback);
SQLEOF
  trava=$!
}
ate_travar() {
  until [ "$(SQL -c "select count(*) from (select 1 from public.personagens where id = '$1' for update skip locked) x")" = 0 ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
}
NADA="select seq = 0 and not exists (select 1 from public.grid_evento where combate_id = '$C')
  and not exists (select 1 from public.grid_intencao where combate_id = '$C')
  and not exists (select 1 from public.grid_peca where combate_id = '$C') from public.grid_combate where id = '$C'"

# ------------------------------------------- 1 e 2. a ficha muda ou some na frente
for i in 1 2; do
  f=$(F "$i")
  if [ "$i" = 1 ]; then muda="update public.personagens set mesa_id = '$OUTRA' where id = '$f'"
  else muda="delete from public.personagens where id = '$f'"; fi
  segura "$muda"
  # A linha apagada ou mudada, ainda por confirmar, está travada.
  ate_travar "$f"
  if SQL -c "$(poe "$f" 1)" > "$pasta/poe" 2>&1; then echo "FALHOU: a peça entrou com a ficha que saiu ($i)"; exit 1; fi
  wait "$trava" || { echo "FALHOU: o pôr não esperou a ficha ($i)"; exit 1; }
  grep -q ficha_desconhecida "$pasta/poe" || { echo "FALHOU: $(cat "$pasta/poe")"; exit 1; }
  [ "$(SQL -c "$NADA")" = t ] || { echo "FALHOU: a recusa deixou algo gravado ($i)"; exit 1; }
done

# ----------------------------------------------------------- 3. o pôr na frente
f=$(F 3)
segura "$(poe "$f" 1)"
ate_travar "$f"
SQL -c "delete from public.personagens where id = '$f'" || { echo "FALHOU: o apagar que esperou o pôr deu erro"; exit 1; }
wait "$trava" || { echo "FALHOU: a sessão do pôr deu erro"; exit 1; }
ok=$(SQL -c "select c.seq = 1 and p.ficha_id is null and p.origem = 'ficha' and p.numeros = '{\"raio\": 23}'
  from public.grid_combate c join public.grid_peca p on p.combate_id = c.id and p.peca = 1 where c.id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: a peça posta antes do apagar não ficou, ou guardou o vínculo"; exit 1; }

# ---------------------------------------------------------------- 4. a rajada
# Seis sessões disputam as mesmas fichas: três põem, uma troca de mesa, uma apaga e uma apaga
# a peça da mesa com a ficha ainda lá (o `on delete` da ficha mexe na linha da peça).
for s in 1 2 3; do
  for i in $(seq 4 $((VEZES + 3))); do printf '%s;\n' "$(poe "$(F "$i")" "$((s * 1000 + i))")"; done > "$pasta/poe$s.sql"
done
for i in $(seq 4 $((VEZES + 3))); do echo "update public.personagens set mesa_id = '$OUTRA' where id = '$(F "$i")' and $i % 2 = 0;"; done > "$pasta/troca.sql"
for i in $(seq 4 $((VEZES + 3))); do echo "delete from public.personagens where id = '$(F "$i")' and $i % 2 = 1;"; done > "$pasta/apaga.sql"
pids=()
for a in poe1 poe2 poe3 troca apaga; do
  psql -X -q -At -f "$pasta/$a.sql" > "$pasta/$a.txt" 2>&1 & pids+=($!)
done
for p in "${pids[@]}"; do wait "$p" || true; done
if grep -liE "deadlock|impasse" "$pasta"/*.txt; then echo "FALHOU: impasse na rajada"; exit 1; fi
# O que não entrou foi só pela ficha.
outros=$(cat "$pasta"/*.txt | grep -E "ERR" | grep -vc ficha_desconhecida || true)
[ "$outros" = 0 ] || { echo "FALHOU: outro erro na rajada: $(cat "$pasta"/*.txt | grep ERR | grep -v ficha_desconhecida | head -3)"; exit 1; }
ok=$(SQL -c "select c.seq = (select count(*) from public.grid_evento e where e.combate_id = c.id)
    and c.seq = (select count(*) from public.grid_peca p where p.combate_id = c.id)
    and not exists (select 1 from public.grid_peca p where p.combate_id = c.id and p.origem is null)
  from public.grid_combate c where c.id = '$C'")
[ "$ok" = t ] || { echo "FALHOU: na rajada, eventos e linhas de peça não batem"; exit 1; }
entraram=$(SQL -c "select seq from public.grid_combate where id = '$C'")

# ------------------------------------------------------------ 5. a ordem das travas
f=$(F $((VEZES + 4)))
SQL -o /dev/null -c "$(poe "$f" 9001)"
for passos in "update public.personagens set mesa_id = null where id = '$f'|delete from public.grid_combate where id = '$C'" \
  "select 1 from public.personagens where id = '$f' for update|delete from public.personagens where id = '$f'"; do
  segura "${passos%%|*}" "${passos#*|}"
  ate_travar "$f"
  SQL -o /dev/null -c "$(poe "$f" 9001)" > "$pasta/poe" 2>&1 || { echo "FALHOU: o pôr contra '${passos#*|}': $(cat "$pasta/poe")"; exit 1; }
  wait "$trava" || { echo "FALHOU: '${passos#*|}' contra o pôr deu erro"; exit 1; }
done

# ----------------------------------------------- 6. a migração com uma leitura aberta
OBJETOS="select string_agg(md5(prosrc), ',' order by proname) || (select count(*) from pg_attribute where attrelid = 'public.grid_peca'::regclass and not attisdropped)
  from pg_proc where pronamespace = 'public'::regnamespace and proname like 'grid\_%'"
antes=$(SQL -c "$OBJETOS")
for m in grid-peca-origem grid-peca-origem-volta; do
  PGAPPNAME=fila_por_peca_le SQL -o /dev/null -c "begin; select count(*) from public.grid_peca; select pg_sleep(60)" 2>/dev/null & le=$!
  until [ "$(SQL -c "select count(*) from pg_locks where granted and relation = 'public.grid_peca'::regclass and pid in (select pid from pg_stat_activity where application_name = 'fila_por_peca_le')")" != 0 ]; do
    kill -0 "$le" 2>/dev/null || break
    sleep 0.05
  done
  if SQL -f "$mig/$m.sql" > "$pasta/aplica" 2>&1; then echo "FALHOU: $m entrou com a leitura aberta"; exit 1; fi
  grep -qi 'lock timeout\|tempo limite' "$pasta/aplica" || { echo "FALHOU: $m não desistiu pela espera: $(cat "$pasta/aplica")"; exit 1; }
  SQL -o /dev/null -c "select pg_terminate_backend(pid) from pg_stat_activity where application_name = 'fila_por_peca_le'"
  wait "$le" 2>/dev/null || true
  [ "$(SQL -c "$OBJETOS")" = "$antes" ] || { echo "FALHOU: $m desistiu e deixou mudança"; exit 1; }
done

SQL -c "delete from public.mesas where id in ('$MESA', '$OUTRA'); delete from auth.users where id in ('$M', '$O')"
echo "fila_por_peca.sh: todas as provas passaram (a ficha que sai na frente recusa o pôr; o pôr na frente fica sem o vínculo; na rajada, $entraram peças, sem impasse; as duas ordens de apagar passam; a migração desiste em 5 s)"
