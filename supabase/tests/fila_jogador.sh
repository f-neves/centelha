#!/usr/bin/env bash
# O caminho do jogador com sessões de verdade ao mesmo tempo:
#   1. vários jogadores sem N mandam a primeira intenção juntos, com o Mestre
#      listando: os N saem de 1 em diante, um por pessoa, sem buraco;
#   2. dois jogadores e o Mestre gravam no mesmo combate, cada um tentando de novo
#      no `conflito`: nada se perde, e cada evento aponta quem o fez;
#   3. o mesmo jogador manda muitos pedidos juntos: só passam os do limite.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f3
MESA=bbbbbbbb-0000-0000-0000-0000000000f3
MAPA=cccccccc-0000-0000-0000-0000000000f3
J() { printf 'aaaaaaaa-0000-0000-00f3-%012d' "$1"; }
JOGADORES=12

{
  echo "insert into auth.users (id) values ('$M');"
  echo "insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa da fila do jogador', '$M');"
  echo "insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');"
  echo "insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{\"v\":1}', '$M');"
  for i in $(seq 1 $JOGADORES); do
    echo "insert into auth.users (id) values ('$(J "$i")');"
    echo "insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$(J "$i")', 'jogador');"
  done
} | SQL
COMBATE=$(SQL <<SQLEOF | tail -n 1
set role service_role;
select public.grid_criar_combate('$M', '$MESA', '$MAPA', 'pgr', 'AQID', '0123456789abcdef')->>'id';
SQLEOF
)

# ------------------------------------------------------------- 1. os números
pids=()
for i in $(seq 1 $JOGADORES); do
  SQL -o /dev/null -c "set role service_role" \
    -c "select public.grid_carregar_jogador('$COMBATE', '$(J "$i")', gen_random_uuid(), true)" &
  pids+=($!)
done
for _ in 1 2; do
  SQL -o /dev/null -c "set role authenticated" \
    -c "select set_config('request.jwt.claims', '{\"sub\":\"$M\"}', false)" \
    -c "select public.grid_jogadores_da_mesa('$MESA')" &
  pids+=($!)
done
falhas=0
for p in "${pids[@]}"; do wait "$p" || falhas=$((falhas + 1)); done
[ "$falhas" = "0" ] || { echo "FALHOU: $falhas sessões deram erro ao pedir o N"; exit 1; }
ok=$(SQL -c "select count(*) = $JOGADORES and min(n) = 1 and max(n) = $JOGADORES and count(distinct usuario) = $JOGADORES
               from public.grid_jogador where mesa_id = '$MESA'")
[ "$ok" = "t" ] || { echo "FALHOU: os números têm buraco, repetição ou falta"; exit 1; }

# ------------------------------------------------------------ 2. a gravação
# $1: 0 é o Mestre, senão o jogador; $2: o número da intenção.
tenta() {
  local id; id=$(printf 'f5000000-0000-0000-0000-%012d' "$2")
  local quem="$M" fn=grid_anexar_com_vista
  if [ "$1" != "0" ]; then quem=$(J "$1"); fn=grid_anexar_do_jogador; fi
  SQL <<SQLEOF | grep -v '^$' | tail -n 1
set role service_role;
with c as (select seq from public.grid_combate where id = '$COMBATE')
select case when (r->>'ok')::boolean then 'ok'
            when (r->>'conflito')::boolean then 'conflito' else 'outro' end
  from c, lateral (select public.$fn('$COMBATE', c.seq, '$quem', '$id',
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', c.seq + 1, 'tipo', 'movida', 'quem', '$quem')),
    'BAUG', '1111111111111111', false, null, null, null) as r) x;
SQLEOF
}
for w in 0 1 2; do
  (
    for k in 1 2 3 4 5; do
      until [ "$(tenta "$w" $((w * 10 + k)))" = "ok" ]; do sleep 0.0$((RANDOM % 9)); done
    done
  ) &
done
wait
ok=$(SQL -c "select count(*) = 15 and count(j.usuario) = 10
                    and bool_and(e.evento->>'quem' = coalesce(j.usuario::text, '$M'))
               from public.grid_evento e
               left join public.grid_jogada j
                 on j.combate_id = e.combate_id and e.seq between j.seq_de and j.seq_ate
              where e.combate_id = '$COMBATE'")
[ "$ok" = "t" ] || { echo "FALHOU: alguma jogada se perdeu ou aponta outra pessoa"; exit 1; }

# -------------------------------------------------------------- 3. o limite
# Enquanto os 40 correm, o limite devolve 2 por segundo: o teto conta esse tempo.
SQL -c "update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() where mesa_id = '$MESA'"
inicio=$(SQL -c "select extract(epoch from clock_timestamp())")
saida="$(mktemp -d)"
for i in $(seq 1 40); do
  SQL -c "set role service_role" \
    -c "select not (public.grid_carregar_jogador('$COMBATE', '$(J 3)', gen_random_uuid(), true) ? 'limite')" > "$saida/$i" &
done
wait
respostas=$(cat "$saida"/* | grep -c '^[tf]$' || true)
passou=$(cat "$saida"/* | grep -c '^t$' || true)
rm -rf "$saida"
[ "$respostas" = "40" ] || { echo "FALHOU: só $respostas respostas de 40 pedidos juntos"; exit 1; }
teto=$(SQL -c "select 10 + ceil(2 * (extract(epoch from clock_timestamp()) - $inicio))")
{ [ "$passou" -ge 10 ] && [ "$passou" -le "$teto" ]; } \
  || { echo "FALHOU: passaram $passou pedidos de 40 juntos, o limite dava até $teto"; exit 1; }

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M' or id::text like 'aaaaaaaa-0000-0000-00f3-%'"
echo "fila_jogador.sh: todas as provas passaram ($passou pedidos juntos de 40, limite até $teto)"
