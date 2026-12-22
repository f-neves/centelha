#!/usr/bin/env bash
# O caminho do jogador com sessões de verdade ao mesmo tempo:
#   1. vários jogadores sem N mandam a primeira intenção juntos, com o Mestre
#      listando: os N saem de 1 em diante, um por pessoa, sem buraco;
#   2. dois jogadores e o Mestre gravam no mesmo combate, cada um tentando de novo
#      no `conflito`: nada se perde, cada evento aponta quem o fez, e o mapa dos
#      jogadores anda uma vez por gravação;
#   3. o mesmo jogador manda muitos pedidos juntos: só passam os do limite;
#   4. o jogador sai da mesa enquanto a gravação dele espera a trava do combate:
#      ela não entra (a mesa se confere depois da trava, não antes);
#   5. a gravação que espera a trava e volta com `conflito` não troca o mapa dos jogadores.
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
  local quem="$M" fn=grid_anexar_com_mapa
  if [ "$1" != "0" ]; then quem=$(J "$1"); fn=grid_anexar_do_jogador; fi
  SQL <<SQLEOF | grep -v '^$' | tail -n 1
set role service_role;
with c as (select seq from public.grid_combate where id = '$COMBATE')
select case when (r->>'ok')::boolean then 'ok'
            when (r->>'conflito')::boolean then 'conflito' else 'outro' end
  from c, lateral (select public.$fn('$COMBATE', c.seq, '$quem', '$id',
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', c.seq + 1, 'tipo', 'movida', 'quem', '$quem')),
    'BAUG', '1111111111111111', false, null, null, null, '"$id"') as r) x;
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
# Cada gravação trouxe um mapa diferente: o mseq é o número delas (o conflito não o anda),
# e o texto que ficou é o da última.
ok=$(SQL -c "select g.mseq = 15 and g.texto = to_jsonb(i.id)::text
               from public.grid_mapa_jogadores g join public.grid_intencao i using (combate_id)
              where g.combate_id = '$COMBATE' and i.seq_ate = 15")
[ "$ok" = "t" ] || { echo "FALHOU: o mapa dos jogadores andou num conflito"; exit 1; }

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

# ------------------------------------------------- 4. quem sai durante a espera
# Uma sessão trava o combate, faz o comando `$1` e só confirma quando vê outra à
# espera dela. Volta com a trava já tomada, e o processo em `trava`.
segura() {
  SQL -o /dev/null <<SQLEOF &
begin;
select 1 from public.grid_combate where id = '$COMBATE' for update;
$1;
do \$\$
begin
  for i in 1..3000 loop
    if exists (select 1 from pg_locks where locktype = 'transactionid' and not granted
                 and transactionid = pg_current_xact_id()::xid) then
      return;
    end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'a outra gravação não esperou a trava do combate';
end \$\$;
commit;
SQLEOF
  trava=$!
  until [ "$(SQL -c "select count(*) from (select 1 from public.grid_combate where id = '$COMBATE' for update skip locked) x")" = "0" ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
}
# $1: a função; $2: quem; $3: o `seq` esperado; $4: o mapa, em SQL.
grava() {
  printf '%s' "public.$1('$COMBATE', $3, '$2', gen_random_uuid(),
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', $3 + 1, 'tipo', 'movida')),
    'BAUG', '1111111111111111', false, null, null, null, $4)"
}
antes=$(SQL -c "select seq from public.grid_combate where id = '$COMBATE'")
segura "delete from public.mesa_membros where mesa_id = '$MESA' and user_id = '$(J 4)'"
resposta=$(SQL -c "set role service_role" -c "select $(grava grid_anexar_do_jogador "$(J 4)" "$antes" null)" 2>&1 || true)
wait "$trava" || { echo "FALHOU: a sessão que segura a trava deu erro"; exit 1; }
depois=$(SQL -c "select seq from public.grid_combate where id = '$COMBATE'")
{ [[ "$resposta" == *sem_permissao* ]] && [ "$depois" = "$antes" ]; } \
  || { echo "FALHOU: quem saiu da mesa durante a espera gravou assim mesmo: $resposta"; exit 1; }

# --------------------------------------------- 5. o mapa de quem chegou depois
mapa() { SQL -c "select mseq, md5(texto) from public.grid_mapa_jogadores where combate_id = '$COMBATE'"; }
antes_mapa=$(mapa)
segura "select $(grava grid_anexar_com_mapa "$M" "$antes" null)"
resposta=$(SQL -c "set role service_role" -c "select $(grava grid_anexar_com_mapa "$M" "$antes" "'{\"v\":3}'")" 2>&1 || true)
wait "$trava" || { echo "FALHOU: a sessão que segura a trava deu erro"; exit 1; }
{ [[ "$resposta" == *conflito* ]] && [ "$(mapa)" = "$antes_mapa" ]; } \
  || { echo "FALHOU: a gravação em conflito mexeu no mapa dos jogadores: $resposta"; exit 1; }

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M' or id::text like 'aaaaaaaa-0000-0000-00f3-%'"
echo "fila_jogador.sh: todas as provas passaram ($passou pedidos juntos de 40, limite até $teto)"
