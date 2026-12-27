#!/usr/bin/env bash
# O pedido de "Outra coisa…" com sessões de verdade ao mesmo tempo. Uma segura a trava até a outra
# esperar por ela, nas duas ordens. Quem chega depois lê o estado novo:
#   1. confirmar contra cancelar, retirar, outro preço, encerrar, fechar o Tick e a peça tirada;
#   2. dois confirmar iguais: um grava, e o outro recebe feito; dois gestos do Mestre: só o primeiro vale;
#   3. dois pedir pela mesma peça: um entra;
#   4. uma rajada de tudo junto: ninguém trava ninguém (nenhum impasse), cada aceite com preço tem
#      a sua declaração, e nunca há dois abertos na mesma peça;
#   5. a migração, nova ou de novo: não espera quem só lê, e diante de quem grava desiste em 5 s.
# Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
set -euo pipefail

SQL() { psql -X -q -v ON_ERROR_STOP=1 -At "$@"; }
falhou() { echo "FALHOU: $1"; exit 1; }

mig="${GRID_MIGRACOES:-$(cd "$(dirname "$0")/../migracoes" && pwd)}"
M=aaaaaaaa-0000-0000-0000-0000000000f7
J=aaaaaaaa-0000-0000-0000-0000000001f7
MESA=bbbbbbbb-0000-0000-0000-0000000000f7
MAPA=cccccccc-0000-0000-0000-0000000000f7
C=dddddddd-0000-0000-0000-0000000000f7
pasta="$(mktemp -d)"
trap 'rm -rf "${pasta:?}"' EXIT
P() { printf 'f7000000-0000-0000-0000-%012d' "$1"; }

# As peças 1 a 9 são do jogador 1, e na vista têm o número 100 + peça.
SQL -o /dev/null <<SQLEOF
insert into auth.users (id) values ('$M'), ('$J');
insert into public.mesas (id, nome, mestre_id) values ('$MESA', 'Mesa do pedido', '$M');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('$MESA', '$M', 'mestre'), ('$MESA', '$J', 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values ('$MAPA', '$MESA', 'Sala', '{}', '$M');
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values ('$C', '$MESA', '$MAPA', 'pgr', '$M', 0, '\x010203', '0123456789abcdef');
select public.grid_dar_numeros('$MESA', '$J');
update public.grid_vista set hash_visao = 'aaaaaaaaaaaaaaaa', vista = jsonb_build_object('pecas', (
  select jsonb_agg(jsonb_build_object('peca', 100 + g, 'dono', 1)) from generate_series(1, 9) g))::text where combate_id = '$C';
SQLEOF

COMO_SERVIDOR="set role service_role"
como() { printf '%s' "set role authenticated; select set_config('request.jwt.claims', '{\"sub\":\"$1\"}', false)"; }
pede() { printf '%s' "$COMO_SERVIDOR; select public.grid_gravar_pedido('$C', '$J', '$(P "$1")', $2, 100 + $2, 0, 0, 'x')"; }
# $1: o pedido; $2: o gesto; $3: a régua, em SQL; $4: a proposta que o Mestre leu, em SQL.
responde() { printf '%s' "$(como "$M"); select public.grid_responder_pedido('$C', '$(P "$1")', '$2', ${4:-0}, $3)"; }
cancela() { printf '%s' "$(como "$J"); select public.grid_cancelar_pedido('$C', '$(P "$1")')"; }
encerra() { printf '%s' "$(como "$M"); select public.grid_encerrar_combate('$C', $1)"; }
# $1: o pedido; $2: a proposta; $3: o `seq` esperado, em SQL.
confirma() {
  printf '%s' "$COMO_SERVIDOR; select public.grid_anexar_do_pedido('$C', e, '$J', '$(P "$1")', $2,
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', e + 1, 'tipo', 'relogio', 'evento', 'declarar', 'peca', 1)),
    'BAUG', '1111111111111111', false, null, null, null, null) from (select $3::bigint as e) x"
}
do_mestre() {
  printf '%s' "$COMO_SERVIDOR; select public.grid_anexar_com_mapa('$C', e, '$M', gen_random_uuid(),
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', e + 1, 'tipo', '$1', 'peca', 1)),
    'BAUG', '1111111111111111', false, null, null, null, null) from (select $2::bigint as e) x"
}
seq_de_agora() { SQL -c "select seq from public.grid_combate where id = '$C'"; }
AGORA="(select seq from public.grid_combate where id = '$C')"
estado() { SQL -c "select estado || ' ' || proposta || ' ' || coalesce(seq::text, '-') from public.grid_pedido where combate_id = '$C' and id = '$(P "$1")'"; }

# Roda $1 numa transação, e só a confirma quando outra sessão espera por ela; $2 é a outra. As respostas
# ficam em $pasta/a e $pasta/b.
corrida() {
  SQL -o "$pasta/a" <<SQLEOF 2> "$pasta/a.erro" &
begin;
$1;
reset role;
insert into t.vez values (1);
do \$\$
begin
  for i in 1..3000 loop
    if exists (select 1 from pg_locks where not granted and transactionid = pg_current_xact_id()::xid) then return; end if;
    perform pg_sleep(0.01);
  end loop;
  raise exception 'a outra sessão não esperou';
end \$\$;
commit;
SQLEOF
  local a=$!
  # A primeira já tem a trava quando o insert dela, que vem depois, também tem a sua.
  until [ "$(SQL -c "select count(*) from pg_locks where relation = 't.vez'::regclass and mode = 'RowExclusiveLock' and granted")" != 0 ]; do
    kill -0 "$a" 2>/dev/null || break
    sleep 0.02
  done
  SQL -c "$2" > "$pasta/b" 2>&1 || true
  wait "$a" || falhou "$3: $(cat "$pasta/a.erro")"
}
SQL -c "create table if not exists t.vez (n int)"
novo() { # $1: o pedido, na peça 1, já com o preço 1
  SQL -o /dev/null -c "$(pede "$1" 1)"
  SQL -o /dev/null -c "$(responde "$1" preco "'{2,1,1}'")"
  [ "$(estado "$1")" = "proposto 1 -" ] || falhou "o pedido $1 ficou assim: $(estado "$1")"
}
tem() { grep -q "$1" "$pasta/$2" || falhou "$3: $(cat "$pasta/$2")"; }

# ------------------------------------------------- 1. confirmar contra cada um
novo 1; n=$(seq_de_agora)
corrida "$(cancela 1)" "$(confirma 1 1 "$n")" "cancelar na frente"
tem '"mudou": true' b "o confirmar depois do cancelar"
[ "$(estado 1) $(seq_de_agora)" = "cancelado 1 - $n" ] || falhou "cancelado, e assim mesmo: $(estado 1)"

novo 2; n=$(seq_de_agora)
corrida "$(confirma 2 1 "$n")" "$(cancela 2)" "confirmar na frente do cancelar"
tem '"aceito"' b "o cancelar depois do confirmar"
[ "$(estado 2)" = "aceito 1 $((n + 1))" ] || falhou "confirmado, e assim mesmo: $(estado 2)"

novo 3; n=$(seq_de_agora)
corrida "$(responde 3 retirar null 1)" "$(confirma 3 1 "$n")" "retirar na frente"
tem '"mudou": true' b "o confirmar depois do retirar"
[ "$(estado 3) $(seq_de_agora)" = "esperando 2 - $n" ] || falhou "retirado, e assim mesmo: $(estado 3)"
SQL -o /dev/null -c "$(cancela 3)"

novo 4; n=$(seq_de_agora)
corrida "$(confirma 4 1 "$n")" "$(responde 4 retirar null 1)" "confirmar na frente do retirar"
tem '"aceito"' b "o retirar depois do confirmar"

novo 5; n=$(seq_de_agora)
corrida "$(responde 5 preco "'{6,1,4}'" 1)" "$(confirma 5 1 "$n")" "outro preço na frente"
tem '"mudou": true' b "o confirmar depois do outro preço"; tem '\[6, 1, 4\]' b "e o jogador lê o preço novo"
[ "$(estado 5) $(seq_de_agora)" = "proposto 2 - $n" ] || falhou "com outro preço, e assim mesmo: $(estado 5)"

corrida "$(encerra true)" "$(confirma 5 2 "$n")" "encerrar na frente"
tem '"mudou": true' b "o confirmar depois do encerrar"
[ "$(estado 5) $(seq_de_agora)" = "cancelado 2 - $n" ] || falhou "encerrado, e assim mesmo: $(estado 5)"
SQL -o /dev/null -c "$(encerra false)"

novo 6; n=$(seq_de_agora)
corrida "$(confirma 6 1 "$n")" "$(encerra true)" "confirmar na frente do encerrar"
[ "$(estado 6)" = "aceito 1 $((n + 1))" ] || falhou "o aceite que chegou antes do encerrar se perdeu: $(estado 6)"
SQL -o /dev/null -c "$(encerra false)"

novo 7; n=$(seq_de_agora)
corrida "$(do_mestre tick "$n")" "$(confirma 7 1 "$n")" "fechar o Tick na frente"
tem '"conflito": true' b "o confirmar que leu o estado de antes do Tick"
[ "$(estado 7) $(seq_de_agora)" = "proposto 1 - $((n + 1))" ] || falhou "o conflito mexeu no pedido: $(estado 7)"
corrida "$(confirma 7 1 "$((n + 1))")" "$(do_mestre tick "$((n + 1))")" "confirmar na frente do Tick"
tem '"conflito": true' b "o Tick que leu o estado de antes do confirmar"
[ "$(estado 7)" = "aceito 1 $((n + 2))" ] || falhou "confirmado, e assim mesmo: $(estado 7)"

novo 8; n=$(seq_de_agora)
corrida "$(do_mestre colocada "$n")" "$(confirma 8 1 "$n")" "outra peça com o número na frente"
tem '"mudou": true' b "o confirmar depois de a peça ser outra"
[ "$(estado 8)" = "cancelado 1 -" ] || falhou "o pedido passou à peça nova: $(estado 8)"

# ------------------------------------------------------ 2. dois confirmar iguais
novo 9; n=$(seq_de_agora)
corrida "$(confirma 9 1 "$n")" "$(confirma 9 1 "$n")" "dois confirmar"
tem '"feito": true' b "o segundo confirmar"; tem '"feito": true' a "o primeiro confirmar"
[ "$(seq_de_agora)" = "$((n + 1))" ] || falhou "os dois confirmar gravaram"

# Dois gestos do Mestre lidos na mesma proposta (duas abas, ou a rede que entrega de novo): só o primeiro vale.
SQL -o /dev/null -c "$(pede 12 1)"
corrida "$(responde 12 preco "'{2,1,1}'")" "$(responde 12 recusar null)" "dois gestos do Mestre"
[ "$(estado 12)" = "proposto 1 -" ] || falhou "o recusar atrasado valeu: $(estado 12)"
corrida "$(responde 12 retirar null 1)" "$(responde 12 preco "'{6,1,4}'" 1)" "retirar, e o preço atrasado"
[ "$(estado 12)" = "esperando 2 -" ] || falhou "o preço atrasado voltou: $(estado 12)"
SQL -o /dev/null -c "$(cancela 12)"

# -------------------------------------------------- 3. dois pedir na mesma peça
corrida "$(pede 10 1)" "$(pede 11 1)" "dois pedir"
tem '"esperando"' a "o primeiro pedir"; tem '"aberto": true' b "o segundo pedir"
SQL -o /dev/null -c "$(cancela 10)"

# -------------------------------------------------------- 4. a rajada de tudo
antes=$(seq_de_agora)
# São 160 pedidos: abaixo do teto de 200, que apagaria um aceite antes da conta.
for w in 1 2 3 4 5 6; do
  for k in $(seq 1 80); do
    id=$((w % 2 * 1000 + k + 100)) # três sessões em cada pedido, e as seis nas mesmas peças
    case $(((w + k) % 6)) in
      0) pede "$id" $((k % 9 + 1)) ;;
      1) responde "$id" preco "'{2,1,$((w % 3))}'" ;;
      2) confirma "$id" 1 "$AGORA" ;;
      3) cancela "$id" ;;
      4) do_mestre "$([ $((k % 5)) = 0 ] && echo colocada || echo tick)" "$AGORA" ;;
      5) printf '%s; %s; %s' "$(pede "$id" $((k % 9 + 1)))" "reset role; $(responde "$id" preco "'{1,1,1}'")" \
        "reset role; $(for _ in 1 2 3 4 5; do printf '%s; ' "$(confirma "$id" 1 "$AGORA")"; done) reset role; $(cancela "$id")" ;; # cinco voltas, como a função
    esac
    printf ';\nreset role;\n'
    # O de seis passos atrás se cancela, para a peça não ficar presa num aberto.
    printf '%s;\nreset role;\n' "$(cancela $((id - 6)))"
  done > "$pasta/rajada$w.sql"
done
pids=()
# O gesto num pedido que ainda não existe é `pedido_inexistente`: a sessão segue. O resto é falha.
for w in 1 2 3 4 5 6; do psql -X -q -At -f "$pasta/rajada$w.sql" > "$pasta/saida$w" 2>&1 & pids+=($!); done
for p in "${pids[@]}"; do wait "$p" || true; done
ruins=$(cat "$pasta"/saida* | grep -E 'ERROR|ERRO' | grep -vc pedido_inexistente || true)
[ "$ruins" = 0 ] || falhou "a rajada deu $ruins erros: $(cat "$pasta"/saida* | grep -E 'ERROR|ERRO' | grep -v pedido_inexistente | sort | uniq -c | head -3)"
ok=$(SQL -c "select count(*) filter (where p.estado = 'aceito') >= 10
    and bool_and((p.estado = 'aceito') = (e.seq is not null and j.id is not null))
    and count(*) filter (where p.estado = 'aceito') = (select count(*) from public.grid_evento d
      where d.combate_id = '$C' and d.seq > $antes and d.evento->>'evento' = 'declarar')
  from public.grid_pedido p left join public.grid_evento e on e.combate_id = p.combate_id and e.seq = p.seq and e.evento->>'evento' = 'declarar'
    left join public.grid_jogada j on j.combate_id = p.combate_id and j.id = p.intencao and j.seq_de = p.seq
  where p.combate_id = '$C' and p.id >= '$(P 100)'")
[ "$ok" = t ] || falhou "na rajada, um aceite sem declaração, uma declaração sem aceite, ou menos de 10 aceites"
aceitos=$(SQL -c "select count(*) from public.grid_pedido where combate_id = '$C' and estado = 'aceito' and id >= '$(P 100)'")

# ---------------------------------------------- 5. a migração com o combate em uso
# $1: o que a outra sessão deixa aberto; $2: o arquivo. Diz se entrou, e quanto esperou, em segundos.
com_aberta() {
  PGAPPNAME=fila_pedido_aberta SQL -o /dev/null -c "begin; $1; select pg_sleep(20)" 2>/dev/null &
  local a=$! t0=$SECONDS r=entrou
  until [ "$(SQL -c "select count(*) from pg_stat_activity where application_name = 'fila_pedido_aberta' and wait_event = 'PgSleep'")" = 1 ]; do
    kill -0 "$a" 2>/dev/null || falhou "a sessão que segura o combate caiu"
    sleep 0.05
  done
  t0=$SECONDS
  SQL -f "$mig/$2" > "$pasta/aplica" 2>&1 || r=desistiu
  echo "$r $((SECONDS - t0))"
  SQL -o /dev/null -c "select pg_terminate_backend(pid) from pg_stat_activity where application_name = 'fila_pedido_aberta'"
  wait "$a" 2>/dev/null || true
}
LE="select count(*) from public.grid_evento; select count(*) from public.grid_combate"
GRAVA="update public.grid_combate set seq = seq where id = '$C'"
r=$(com_aberta "$LE" grid-pedido.sql)
[ "${r% *}" = entrou ] && [ "${r#* }" -lt 4 ] || falhou "a migração de novo esperou quem só lê ($r): $(cat "$pasta/aplica")"
SQL -f "$mig/grid-pedido-volta.sql"
r=$(com_aberta "$LE" grid-pedido.sql)
[ "${r% *}" = entrou ] && [ "${r#* }" -lt 4 ] || falhou "a migração nova esperou quem só lê ($r): $(cat "$pasta/aplica")"
r=$(com_aberta "$GRAVA" grid-pedido.sql)
[ "${r% *}" = desistiu ] && grep -qi 'lock timeout\|tempo limite' "$pasta/aplica" || falhou "a migração não desistiu diante de quem grava ($r): $(cat "$pasta/aplica")"

SQL -c "delete from public.mesas where id = '$MESA'; delete from auth.users where id in ('$M', '$J'); drop table t.vez"
echo "fila_pedido.sh: todas as provas passaram (14 corridas; na rajada de 480 gestos, $aceitos aceites, cada um com a sua declaração; a migração não espera quem só lê, e desiste em 5 s de quem grava)"
