#!/usr/bin/env bash
# Os desenhos e as cópias de mapa com sessões de verdade ao mesmo tempo: vários pedidos juntos por um lugar só, a
# mesma criação repetida, o mesmo id em duas mesas, as abas que salvam juntas, e o mesmo texto guardado junto.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }

M=aaaaaaaa-0000-0000-0000-000000001530
MESA=bbbbbbbb-0000-0000-0000-000000001530
OUTRA=bbbbbbbb-0000-0000-0000-000000001531
D=eeeeeeee-0000-0000-0000-000000001530
JUNTOS=6
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT

SQL <<SQLEOF
insert into auth.users (id) values ('$M');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa quase cheia', '$M'), ('$OUTRA', 'Outra', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre'), ('$OUTRA', '$M', 'mestre');
insert into public.grid_desenho (id, mesa_id, nome, texto) values ('$D', '$MESA', 'Aberto', 'v1');
insert into public.grid_desenho (id, mesa_id, nome, texto) select gen_random_uuid(), '$MESA', 'n', '{}' from generate_series(1, 47);
SQLEOF

# Uma chamada como o Mestre: o que devolveu, ou o erro.
chama() {
  SQL -c "set role authenticated" -c "select set_config('request.jwt.claims', '{\"sub\":\"$M\"}', false) is null" \
    -c "select $1" 2>&1 | grep -v '^f$' || true
}

# $1: o nome da corrida; $2: o que segura os pedidos (um comando, numa transação aberta); o resto: uma chamada por sessão.
# A transação só acaba quando todos os pedidos esperam por uma trava.
corrida() {
  local saidas="$pasta/$1" segura="$2" trava pids=() p n=0
  shift 2
  mkdir "$saidas"
  SQL -o /dev/null <<SQLEOF &
set application_name = 'segura';
begin;
$segura;
do \$\$
begin
  for i in 1..3000 loop
    perform pg_stat_clear_snapshot();
    if (select count(*) from pg_stat_activity where datname = current_database() and wait_event_type = 'Lock') >= $# then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'esperava $# pedidos parados na trava';
end \$\$;
commit;
SQLEOF
  trava=$!
  until [ "$(SQL -c "select count(*) from pg_stat_activity where datname = current_database()
                       and application_name = 'segura' and wait_event = 'PgSleep'")" != 0 ]; do
    kill -0 "$trava" 2>/dev/null || break
    sleep 0.05
  done
  for p in "$@"; do n=$((n + 1)); chama "$p" > "$saidas/$n" & pids+=($!); done
  wait "$trava" || { echo "FALHOU: $(basename "$saidas"): a trava"; exit 1; }
  for p in "${pids[@]}"; do wait "$p"; done
}
# $1: a corrida; $2: o trecho; $3: em quantas respostas ele tem de estar.
tem() {
  local n
  n=$(cat "$pasta/$1"/* | grep -c -- "$2" || true)
  [ "$n" = "$3" ] || { echo "FALHOU: $1: $n respostas com '$2', e não $3"; cat "$pasta/$1"/*; exit 1; }
}
conta() { [ "$(SQL -c "$1")" = "$2" ] || { echo "FALHOU: $3"; exit 1; }; }
trava() { echo "select pg_advisory_xact_lock(hashtextextended('$1:$MESA', 0))"; }
vezes() { local i; for i in $(seq 1 "$JUNTOS"); do echo "${1//@/$i}"; done; }

# Faltam dois lugares. A mesma criação repetida ocupa um só, e todas recebem a linha.
mapfile -t pedidos < <(vezes "public.grid_criar_desenho('$MESA', 'eeeeeeee-0000-0000-0000-000000001531', 'igual', '{}')")
corrida repetida "$(trava grid_desenho)" "${pedidos[@]}"
tem repetida '"versao": 1' "$JUNTOS"
conta "select count(*) from public.grid_desenho where mesa_id = '$MESA'" 49 "a criação repetida ocupou mais de um lugar"
# Falta um lugar.
mapfile -t pedidos < <(vezes "public.grid_criar_desenho('$MESA', gen_random_uuid(), 'junto @', '{}')")
corrida teto "$(trava grid_desenho)" "${pedidos[@]}"
tem teto '"versao": 1' 1
tem teto desenhos_demais $((JUNTOS - 1))
conta "select count(*) from public.grid_desenho where mesa_id = '$MESA'" 50 "a mesa não ficou com 50 desenhos"

# O mesmo id ao mesmo tempo noutra mesa: quem chega depois recebe a recusa de sempre.
SQL -c "delete from public.grid_desenho where mesa_id = '$MESA' and nome = 'igual'"
Y=eeeeeeee-0000-0000-0000-000000001533
corrida id_duas_mesas "insert into public.grid_desenho (id, mesa_id, nome, texto) values ('$Y', '$OUTRA', 'x', '{}')" \
  "public.grid_criar_desenho('$MESA', '$Y', 'x', '{}')"
tem id_duas_mesas id_recusado 1

# As abas abriram na versão 1 e salvam juntas: uma grava, as outras recebem a versão dela.
mapfile -t pedidos < <(vezes "public.grid_salvar_desenho('$D', 1, 'da aba @')")
corrida abas "select 1 from public.grid_desenho where id = '$D' for update" "${pedidos[@]}"
tem abas '"ok": true' 1
tem abas '"recusa": "versao_velha"' $((JUNTOS - 1))
tem abas '"versao": 2' "$JUNTOS"
conta "select versao from public.grid_desenho where id = '$D'" 2 "a versão subiu mais de uma vez"
# A mesma aba que repete o pedido: todas recebem a versão 3.
mapfile -t pedidos < <(vezes "public.grid_salvar_desenho('$D', 2, 'repetido')")
corrida abas_iguais "select 1 from public.grid_desenho where id = '$D' for update" "${pedidos[@]}"
tem abas_iguais '"ok": true' "$JUNTOS"
tem abas_iguais '"versao": 3' "$JUNTOS"
# Apagado enquanto se salva.
corrida apagado "delete from public.grid_desenho where id = '$D'" "public.grid_salvar_desenho('$D', 3, 'tarde')"
tem apagado desenho_inexistente 1

# O mesmo texto guardado junto dá um mapa só.
mapfile -t pedidos < <(vezes "'id ' || public.grid_guardar_mapa('$MESA', 'nome @', '{\"junto\":1}')")
corrida copia "$(trava grid_mapa)" "${pedidos[@]}"
tem copia "id $(SQL -c "select id from public.grid_mapa where mesa_id = '$MESA'")" "$JUNTOS"

SQL -c "delete from public.mesas where id in ('$MESA', '$OUTRA'); delete from auth.users where id = '$M'"
echo "fila_desenhos.sh: todas as provas passaram ($JUNTOS sessões juntas em cada corrida)"
