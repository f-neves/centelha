#!/usr/bin/env bash
# Refazer o pôr enquanto o site mexe na mesma ficha, com sessões de verdade:
#   1. alguém está apagando a ficha, e depois vai ao combate (é a ordem de apagar a mesa): o refazer
#      não espera por ele, e a peça volta sem o vínculo;
#   2. o refazer na frente: o apagar espera, e a peça fica sem o vínculo;
#   3. o Mestre está mudando o nome da peça: o desfazer espera, e guarda o nome novo;
#   4. uma rajada de pôr, desfazer e refazer contra quem apaga a ficha de cada peça no meio: nenhum impasse;
#   5. a migração e a volta com uma leitura aberta em `grid_evento`: em 5 s desistem, e nada muda.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }
falhou() { echo "FALHOU: $*"; exit 1; }

M=aaaaaaaa-0000-0000-0000-0000000000f9
mig="${GRID_MIGRACOES:-$(cd "$(dirname "$0")/../migracoes" && pwd)}"
MESA=bbbbbbbb-0000-0000-0000-0000000000f9
MAPA=cccccccc-0000-0000-0000-0000000000f9
C=dddddddd-0000-0000-0000-0000000000f9
VEZES=40
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

F() { printf 'eeeeeeee-0000-0000-0009-%012d' "$1"; }
SQL -o /dev/null <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa do refazer', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values ('$C', '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef');
insert into public.personagens (id, nome, dono_id, mesa_id)
  select ('eeeeeeee-0000-0000-0009-' || lpad(i::text, 12, '0'))::uuid, 'Ficha', '$M', '$MESA'
    from generate_series(1, $((VEZES + 3))) i;
SQLEOF

# Um evento no `seq` em que o combate estiver, e a peça $1 pela ficha $2.
grava() {
  printf '%s' "select public.grid_anexar_com_mapa('$C', s.seq, '$M', gen_random_uuid(),
    jsonb_build_array('$1'::jsonb || jsonb_build_object('v', 1, 'seq', s.seq + 1)),
    'BAUG', '1111111111111111', false, null, null, null, null)
    from public.grid_combate s where s.id = '$C'"
}
marca() { grava "{\"tipo\":\"$1\",\"evento\":$2}"; }
poe() {
  printf '%s' "select public.grid_anexar_peca('$C', s.seq, '$M', gen_random_uuid(),
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', s.seq + 1, 'tipo', 'colocada', 'peca', $1,
      'corpo', jsonb_build_object('dono', 'mestre'))),
    'BAUG', '1111111111111111', false, null, null, null, null, 'Guarda', 'ficha', '$2', null, '{\"raio\": 23}')
    from public.grid_combate s where s.id = '$C'"
}
linha() { SQL -c "select nome || '|' || coalesce(ficha_id::text, 'sem ficha') || '|' || numeros from public.grid_peca where combate_id = '$C' and peca = $1"; }
entrou() { grep -q '"ok": true' "$1" || falhou "$2: $(cat "$1")"; }

# Uma sessão aberta, que recebe um comando por vez: `abre`, `diz <comando>` (espera a resposta) e `fecha`.
abre() {
  coproc OUTRA { exec psql -X -q -At -v ON_ERROR_STOP=1 > "$pasta/sai" 2>&1; }
  outra=$OUTRA_PID
  exec 7>&"${OUTRA[1]}"
  eval "exec ${OUTRA[1]}>&-"
  vez=0
}
diz() {
  vez=$((vez + 1))
  printf '%s;\n\\echo feito-%s\n' "$1" "$vez" >&7
  until grep -q "feito-$vez" "$pasta/sai"; do
    kill -0 "$outra" 2>/dev/null || falhou "a outra sessão caiu: $(cat "$pasta/sai")"
    sleep 0.05
  done
}
fecha() { exec 7>&-; wait "$outra" || falhou "a outra sessão deu erro: $(cat "$pasta/sai")"; }
# Espera a sessão do nome `fila_refazer` parar na trava de outra.
ate_parar() {
  for _ in $(seq 1 600); do
    [ "$(SQL -c "select count(*) from pg_stat_activity where application_name = 'fila_refazer' and wait_event_type = 'Lock'")" = 0 ] || return 0
    sleep 0.05
  done
  falhou "$1"
}

# --------------------------------------- 1. a ficha sendo apagada na frente
SQL -c "$(poe 1 "$(F 1)")" > "$pasta/r"; entrou "$pasta/r" "o pôr"
SQL -c "$(marca desfeito 1)" > "$pasta/r"; entrou "$pasta/r" "o desfazer"
abre
diz "begin"
diz "delete from public.personagens where id = '$(F 1)'"
SQL -c "set lock_timeout = '5s'" -c "$(marca restaurado 1)" > "$pasta/r" 2>&1 || falhou "o refazer esperou a ficha que some: $(cat "$pasta/r")"
entrou "$pasta/r" "o refazer com a ficha sumindo"
[ "$(linha 1)" = 'Guarda|sem ficha|{"raio": 23}' ] || falhou "a peça voltou assim: $(linha 1)"
diz "select 1 from public.grid_combate where id = '$C' for update"
diz "commit"
fecha

# ---------------------------------------------------- 2. o refazer na frente
SQL -c "$(poe 2 "$(F 2)")" > "$pasta/r"; entrou "$pasta/r" "o pôr"
n=$(SQL -c "select seq from public.grid_combate where id = '$C'")
SQL -o /dev/null -c "$(marca desfeito "$n")"
abre
diz "begin"
diz "$(marca restaurado "$n")"
PGAPPNAME=fila_refazer SQL -c "delete from public.personagens where id = '$(F 2)'" > "$pasta/r" 2>&1 & espera=$!
ate_parar "o apagar da ficha não esperou o refazer"
diz "commit"
fecha
wait "$espera" || falhou "o apagar que esperou o refazer: $(cat "$pasta/r")"
[ "$(linha 2)" = 'Guarda|sem ficha|{"raio": 23}' ] || falhou "depois do apagar, a peça ficou assim: $(linha 2)"

# ------------------------------------------------------- 3. o nome que muda
SQL -c "$(poe 3 "$(F 3)")" > "$pasta/r"; entrou "$pasta/r" "o pôr"
n=$(SQL -c "select seq from public.grid_combate where id = '$C'")
abre
diz "begin"
diz "update public.grid_peca set nome = 'Nome novo' where combate_id = '$C' and peca = 3"
PGAPPNAME=fila_refazer SQL -c "$(marca desfeito "$n")" > "$pasta/r" 2>&1 & espera=$!
ate_parar "o desfazer não esperou o nome"
diz "commit"
fecha
wait "$espera" || falhou "o desfazer que esperou o nome: $(cat "$pasta/r")"
SQL -c "$(marca restaurado "$n")" > "$pasta/r"; entrou "$pasta/r" "o refazer"
[ "$(linha 3)" = "Nome novo|$(F 3)|{\"raio\": 23}" ] || falhou "o nome novo se perdeu: $(linha 3)"

# -------------------------------------------------------------- 4. a rajada
# Uma sessão põe, desfaz e refaz uma peça por ficha. A outra apaga cada ficha assim que o pôr dela entra, assim que ele se
# desfaz ou assim que se refaz, uma de cada jeito, com pausas de até 20 ms na primeira: a disputa é pela ficha da peça que está sendo mexida.
inicio=$(SQL -c "select seq from public.grid_combate where id = '$C'")
ULTIMO="select max(e.seq) from public.grid_evento e where e.combate_id = '$C' and e.evento->>'tipo' = 'colocada'"
for i in $(seq 4 $((VEZES + 3))); do
  printf '%s;\n' "$(poe "$i" "$(F "$i")")" "select pg_sleep(random() * 0.02)"
  # O `seq` do pôr, lido na hora.
  for tipo in desfeito restaurado; do
    printf '%s;\n' "select public.grid_anexar_com_mapa('$C', s.seq, '$M', gen_random_uuid(), jsonb_build_array(jsonb_build_object('v', 1,
      'seq', s.seq + 1, 'tipo', '$tipo', 'evento', ($ULTIMO))),
      'BAUG', '1111111111111111', false, null, null, null, null) from public.grid_combate s where s.id = '$C'"
    printf '%s;\n' "select pg_sleep(random() * 0.02)"
  done
done > "$pasta/refaz.sql"
for i in $(seq 4 $((VEZES + 3))); do
  k=$((i % 3))
  # O pôr da peça i é o evento de número (o de antes da rajada) + 3 * (i - 4) + 1.
  printf '%s;\n' "do \$\$ begin
      for n in 1..20000 loop
        exit when (select seq from public.grid_combate where id = '$C') >= $inicio + 3 * ($i - 4) + 1 + $k;
        perform pg_sleep(0.0005);
      end loop;
    end \$\$" "delete from public.personagens where id = '$(F "$i")'" "select 'apagou', $i, clock_timestamp()"
done > "$pasta/apaga.sql"
psql -X -q -At -f "$pasta/refaz.sql" > "$pasta/refaz.txt" 2>&1 & um=$!
psql -X -q -At -f "$pasta/apaga.sql" > "$pasta/apaga.txt" 2>&1 & dois=$!
wait "$um" || true; wait "$dois" || true
if grep -hE "ERR" "$pasta/refaz.txt" "$pasta/apaga.txt" | grep .; then falhou "erro na rajada"; fi
[ "$(SQL -c "select count(*) = 0 from public.grid_peca p where p.combate_id = '$C' and p.ficha_id is not null and p.peca > 3")" = t ] \
  || falhou "uma peça ficou com o vínculo da ficha apagada"
# A disputa aconteceu: toda peça foi posta, desfeita e refeita, e há ficha apagada entre o pôr e o fim do refazer dela.
voltas=$(SQL -c "select count(*) from public.grid_evento p
  join public.grid_evento d on d.combate_id = p.combate_id and d.evento->>'tipo' = 'desfeito' and (d.evento->>'evento')::bigint = p.seq
  join public.grid_evento r on r.combate_id = p.combate_id and r.evento->>'tipo' = 'restaurado' and (r.evento->>'evento')::bigint = p.seq
 where p.combate_id = '$C' and p.evento->>'tipo' = 'colocada' and (p.evento->>'peca')::int > 3")
[ "$voltas" = "$VEZES" ] || falhou "só $voltas de $VEZES peças foram postas, desfeitas e refeitas na rajada"
no_meio=$(SQL -c "select count(*) from (values $(sed -n "s/^apagou|\([0-9]*\)|\(.*\)$/(\1, '\2'::timestamptz)/p" "$pasta/apaga.txt" | paste -sd,)) a (peca, hora)
  join public.grid_evento p on p.combate_id = '$C' and p.evento->>'tipo' = 'colocada' and (p.evento->>'peca')::int = a.peca
  join public.grid_evento r on r.combate_id = '$C' and r.evento->>'tipo' = 'restaurado' and (r.evento->>'evento')::bigint = p.seq
 where a.hora between p.criado_em and r.criado_em")
[ "$no_meio" -gt 0 ] || falhou "nenhuma ficha se apagou entre o pôr e o refazer da peça dela: não houve disputa"
echo "rajada: $voltas peças postas, desfeitas e refeitas; $no_meio fichas apagadas entre o pôr e o refazer"

# --------------------------------------- 5. a migração com uma leitura aberta
OBJETOS="select string_agg(md5(prosrc), ',' order by proname) || (select count(*) from pg_trigger where tgrelid = 'public.grid_evento'::regclass)
  from pg_proc where pronamespace = 'public'::regnamespace and proname like 'grid\_%'"
antes=$(SQL -c "$OBJETOS")
for m in grid-refazer-peca grid-refazer-peca-volta; do
  abre
  diz "begin"
  diz "select count(*) from public.grid_evento"
  if SQL -f "$mig/$m.sql" > "$pasta/aplica" 2>&1; then falhou "$m entrou com a leitura aberta"; fi
  grep -qi 'lock timeout\|tempo limite' "$pasta/aplica" || falhou "$m não desistiu pela espera: $(cat "$pasta/aplica")"
  diz "commit"
  fecha
  [ "$(SQL -c "$OBJETOS")" = "$antes" ] || falhou "$m desistiu e deixou mudança"
done

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M'"
echo "fila_refazer.sh: todas as provas passaram (o refazer não espera a ficha que some; o apagar espera o refazer; o nome novo se guarda; a rajada sem impasse; a migração desiste em 5 s)"
