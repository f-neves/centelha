#!/usr/bin/env bash
# A fila do grid_anexar_com_vista com sessões de verdade: várias sessões gravam
# no mesmo combate ao mesmo tempo, cada uma tentando de novo quando recebe
# `conflito` (como a função do servidor), e no fim o `aseq` tem de ser de 1 em 1,
# sem buraco e sem repetição, com um lote e uma mensagem para cada um.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
# Precisa de PGHOST, PGPORT, PGUSER, PGPASSWORD (se houver) e PGDATABASE no
# ambiente, com o esquema de apoio e as duas migrações já aplicados.
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f2
MESA=bbbbbbbb-0000-0000-0000-0000000000f2
MAPA=cccccccc-0000-0000-0000-0000000000f2

SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa da fila da vista', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{"v":1}', '$M');
SQLEOF

COMBATE=$(SQL <<SQLEOF
set role service_role;
select public.grid_criar_combate('$M', '$MESA', '$MAPA', 'pgr', 'AQID', '0123456789abcdef')->>'id';
SQLEOF
)
COMBATE=$(echo "$COMBATE" | tail -n 1)

# Uma tentativa: lê o seq, grava com ele. Escreve `ok` ou `conflito`.
# $1 é o número da intenção; $2 diz se leva lote (1) ou não (0).
tenta() {
  local n; n=$(printf '%012d' "$1")
  SQL <<SQLEOF | grep -v '^$' | tail -n 1
set role service_role;
with c as (select seq from public.grid_combate where id = '$COMBATE')
select case when (r->>'ok')::boolean then 'ok'
            when (r->>'conflito')::boolean then 'conflito' else 'outro' end
  from c, lateral (select public.grid_anexar_com_vista('$COMBATE', c.seq, '$M',
    'f4000000-0000-0000-0000-$n',
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', c.seq + 1, 'tipo', 'colocada')),
    'BAUG', '1111111111111111', false,
    case when $2 = 1 then '{"i":$1}' end,
    case when $2 = 1 then '{"v":1,"i":$1}' end,
    case when $2 = 1 then '0123456789abcdef' end) as r) x;
SQLEOF
}

# Um trabalhador: três intenções, cada uma repetida até gravar.
trabalha() { # trabalhador
  local w=$1 k i r
  for k in 1 2 3; do
    i=$((w * 10 + k))
    local lote=$(( i % 2 ))   # as pares não levam lote: não andam o aseq
    until [ "$(tenta "$i" "$lote")" = "ok" ]; do sleep 0.0$((RANDOM % 9)); done
  done
}

for w in 1 2 3 4 5 6 7 8; do
  ( trabalha "$w" ) &
done
wait

total=24
com_lote=$(SQL -c "select count(*) from public.grid_lote where combate_id = '$COMBATE'")
echo "$total intenções, $com_lote com lote"
seq=$(SQL -c "select seq from public.grid_combate where id = '$COMBATE'")
[ "$seq" = "$total" ] || { echo "FALHOU: seq $seq, eram $total"; exit 1; }
n=$(SQL -c "select count(*) from public.grid_evento where combate_id = '$COMBATE'")
[ "$n" = "$total" ] || { echo "FALHOU: $n eventos, eram $total"; exit 1; }
# Cada trabalhador gravou três intenções: i = w*10+k, com lote quando i é ímpar.
esperados=$(python -c "print(sum(1 for w in range(1, 9) for k in (1, 2, 3) if (w * 10 + k) % 2 == 1))")
[ "$com_lote" = "$esperados" ] || { echo "FALHOU: $com_lote lotes, eram $esperados"; exit 1; }
# O aseq vai de 1 até o número de lotes, sem buraco e sem repetição.
ok=$(SQL -c "select count(*) = $esperados and min(aseq) = 1 and max(aseq) = $esperados and count(distinct aseq) = $esperados
               from public.grid_lote where combate_id = '$COMBATE'")
[ "$ok" = "t" ] || { echo "FALHOU: o aseq tem buraco ou repetição"; exit 1; }
vista=$(SQL -c "select aseq from public.grid_vista where combate_id = '$COMBATE'")
[ "$vista" = "$esperados" ] || { echo "FALHOU: aseq da vista $vista, era $esperados"; exit 1; }
# Uma mensagem por lote, com o mesmo aseq, e a vista é a do último lote gravado.
ok=$(SQL -c "select count(*) = $esperados and count(distinct (payload->>'a')::int) = $esperados
                    and min((payload->>'a')::int) = 1 and max((payload->>'a')::int) = $esperados
               from realtime.messages where topic = 'combate:$COMBATE:jogadores'")
[ "$ok" = "t" ] || { echo "FALHOU: as mensagens não casam com os lotes"; exit 1; }
ok=$(SQL -c "select v.vista = l.lote_vista from public.grid_vista v
               join (select '{\"v\":1,\"i\":' || (regexp_match(lote, '\"i\":([0-9]+)'))[1] || '}' as lote_vista
                       from public.grid_lote where combate_id = '$COMBATE' order by aseq desc limit 1) l on true
              where v.combate_id = '$COMBATE'")
[ "$ok" = "t" ] || { echo "FALHOU: a vista guardada não é a do último lote"; exit 1; }

SQL -c "delete from realtime.messages where topic = 'combate:$COMBATE:jogadores'; delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M'"
echo "fila_vista.sh: todas as provas passaram"
