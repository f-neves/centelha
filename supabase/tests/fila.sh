#!/usr/bin/env bash
# A fila do grid_anexar_eventos com sessões de verdade: uma trava a linha do combate
# e as outras esperam; quem chega com o seq velho recebe `conflito`.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
# Precisa de PGHOST, PGPORT, PGUSER, PGPASSWORD (se houver) e PGDATABASE no
# ambiente, com o esquema de apoio e o grid-mesa.sql já aplicados.
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-0000000000f1
MESA=bbbbbbbb-0000-0000-0000-0000000000f1
MAPA=cccccccc-0000-0000-0000-0000000000f1

SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa da fila', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{"v":1}', '$M');
SQLEOF

COMBATE=$(SQL <<SQLEOF
set role service_role;
select public.grid_criar_combate('$M', '$MESA', '$MAPA', 'pgr', 'AQID', '0123456789abcdef')->>'id';
SQLEOF
)
COMBATE=$(echo "$COMBATE" | tail -n 1)

# Uma gravação do evento `seq` com esperado `seq-1`; $3 é o tempo de espera
# dentro da transação (para segurar a trava).
grava() { # intencao seq espera
  local n; n=$(printf '%012d' "$1")
  SQL <<SQLEOF
begin;
set local role service_role;
select (public.grid_anexar_eventos('$COMBATE', $2 - 1, '$M', 'f9000000-0000-0000-0000-$n',
  jsonb_build_array(jsonb_build_object('v', 1, 'seq', $2, 'tipo', 'colocada')),
  'BAUG', '1111111111111111', false))::text;
select pg_sleep($3);
commit;
SQLEOF
}

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

# 1. Uma segura a trava por 2 s; a outra chega logo depois com o mesmo esperado.
( grava 1 1 2 | grep -v '^$' > "$dir/a" ) &
sleep 0.5
inicio=$(date +%s.%N)
( grava 2 1 0 | grep -v '^$' > "$dir/b" ) &
wait
fim=$(date +%s.%N)
espera=$(python -c "print(round($fim - $inicio, 2))")
echo "a: $(cat "$dir/a")"
echo "b: $(cat "$dir/b")"
echo "a segunda sessão esperou ${espera} s pela primeira"

grep -q '"ok": true' "$dir/a" || { echo "FALHOU: a primeira não gravou"; exit 1; }
grep -q '"conflito": true' "$dir/b" || { echo "FALHOU: a segunda não recebeu conflito"; exit 1; }
python -c "import sys; sys.exit(0 if $espera >= 1.0 else 1)" \
  || { echo "FALHOU: a segunda não esperou a trava (${espera} s)"; exit 1; }
n=$(SQL -c "select count(*) from public.grid_evento where combate_id = '$COMBATE'")
[ "$n" = "1" ] || { echo "FALHOU: eram para ser 1 evento e são $n"; exit 1; }

# 2. Oito sessões ao mesmo tempo com o mesmo esperado (1): uma ganha.
for i in 1 2 3 4 5 6 7 8; do
  ( grava $((10 + i)) 2 0.3 | grep -v '^$' > "$dir/p$i" ) &
done
wait
ganhou=$(cat "$dir"/p* | grep -c '"ok": true' || true)
perdeu=$(cat "$dir"/p* | grep -c '"conflito": true' || true)
echo "oito ao mesmo tempo: $ganhou gravou, $perdeu em conflito"
[ "$ganhou" = "1" ] && [ "$perdeu" = "7" ] || { echo "FALHOU: era 1 e 7"; exit 1; }
n=$(SQL -c "select count(*) from public.grid_evento where combate_id = '$COMBATE'")
[ "$n" = "2" ] || { echo "FALHOU: eram para ser 2 eventos e são $n"; exit 1; }
seq=$(SQL -c "select seq from public.grid_combate where id = '$COMBATE'")
[ "$seq" = "2" ] || { echo "FALHOU: seq do combate $seq"; exit 1; }

# 3. Quem perdeu recarrega e entra na vez seguinte: a fila anda.
r=$(grava 30 3 0)
echo "$r" | grep -q '"ok": true' || { echo "FALHOU: a fila não andou: $r"; exit 1; }

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id = '$M'"
echo "fila.sh: todas as provas passaram"
