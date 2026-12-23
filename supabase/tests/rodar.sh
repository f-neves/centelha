#!/usr/bin/env bash
# Roda a prova do banco da mesa inteira num Postgres vazio (o do ambiente:
# PGHOST, PGPORT, PGUSER, PGPASSWORD). Recria o banco `grid_teste`.
#
#   1. o molde do site e do Supabase (apoio.sql);
#   2. o resumo do catálogo do site, ANTES da migração;
#   3. as migrações (grid-mesa.sql, grid-evento-v2.sql, grid-vista.sql, grid-aparencia.sql,
#      grid-anotacao.sql, grid-mapa-jogadores.sql, grid-jogador.sql, grid-jogador-abrir.sql,
#      grid-combates.sql, grid-encerrar.sql, grid-dono.sql e grid-aviso-encerrar.sql), e o resumo
#      DEPOIS: igual (só acrescenta);
#   4. as migrações de novo (idempotentes) e a conferência de cada uma;
#   5. as provas (banco.sql, vista.sql, aparencia.sql, anotacao.sql, mapa_jogadores.sql,
#      jogador.sql, abrir_jogador.sql, combates.sql, encerrar.sql, aviso_encerrar.sql, dono.sql) e a fila com sessões de
#      verdade (fila.sh, fila_vista.sh, fila_jogador.sh, fila_abrir.sh, fila_teto.sh,
#      fila_encerrar.sh);
#   6. o desfazer (os `*-volta.sql`, na ordem inversa): nada do Grid
#      sobra e o catálogo do site volta a ser o mesmo; e as migrações entram
#      de novo.
set -euo pipefail

aqui="$(cd "$(dirname "$0")" && pwd)"
mig="${GRID_MIGRACOES:-$aqui/../migracoes}"
# Antes de qualquer `drop database`: só um servidor desta máquina.
bash "$aqui/so_local_teste.sh" || exit 1
. "$aqui/so_local.sh"
so_local_nome || exit 1
export PGDATABASE=grid_teste
export PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning"
so_local_servidor || exit 1
ADMIN=postgres
psql -X -q -v ON_ERROR_STOP=1 -d "$ADMIN" \
  -c "drop database if exists $PGDATABASE with (force)" -c "create database $PGDATABASE"

P() { psql -X -q -v ON_ERROR_STOP=1 "$@"; }
resumo() { P -At -f "$aqui/catalogo.sql"; }

echo "== molde do site e do Supabase"
P -f "$aqui/apoio.sql"
mkdir -p "$aqui/../../target"
resumo > "$aqui/../../target/catalogo-antes.txt"
antes="$aqui/../../target/catalogo-antes.txt"
depois="$aqui/../../target/catalogo-depois.txt"
[ "$(wc -l < "$antes")" -gt 20 ] || { echo "FALHOU: o resumo do catálogo veio vazio"; exit 1; }

echo "== as migrações: só acrescentam"
P -f "$mig/grid-mesa.sql"
P -f "$mig/grid-evento-v2.sql"
P -f "$mig/grid-vista.sql"
P -f "$mig/grid-aparencia.sql"
P -f "$mig/grid-anotacao.sql"
P -f "$mig/grid-mapa-jogadores.sql"
P -f "$mig/grid-jogador.sql"
P -f "$mig/grid-jogador-abrir.sql"
P -f "$mig/grid-combates.sql"
P -f "$mig/grid-encerrar.sql"
P -f "$mig/grid-dono.sql"
# As cinco funções que o grid-aviso-encerrar.sql troca, inteiras e com quem as executa: a volta tem de dar nelas.
as_cinco() {
  P -At -c "select p.proname, md5(pg_get_functiondef(p.oid)), p.proacl from pg_proc p
    where p.pronamespace = 'public'::regnamespace and p.proname in ('grid_encerrar_combate', 'grid_leitura_do_jogador',
      'grid_lotes_do_jogador', 'grid_visao_atual', 'grid_eventos_com_avisos') order by 1"
}
cinco=$(as_cinco)
P -f "$mig/grid-aviso-encerrar.sql"
resumo > "$depois"
diff "$antes" "$depois" && echo "o catálogo do site é o mesmo antes e depois ($(wc -l < "$antes") itens)"

echo "== as migrações de novo (idempotentes)"
P -f "$mig/grid-mesa.sql"
P -f "$mig/grid-evento-v2.sql"
P -f "$mig/grid-vista.sql"
P -f "$mig/grid-aparencia.sql"
P -f "$mig/grid-anotacao.sql"
P -f "$mig/grid-mapa-jogadores.sql"
P -f "$mig/grid-jogador.sql"
P -f "$mig/grid-jogador-abrir.sql"
P -f "$mig/grid-combates.sql"
P -f "$mig/grid-encerrar.sql"
P -f "$mig/grid-dono.sql"
P -f "$mig/grid-aviso-encerrar.sql"
resumo > "$depois"
diff "$antes" "$depois"

echo "== a conferência"
P -At -F '|' -f "$mig/grid-mesa-confere.sql" > "$aqui/../../target/confere.txt"
total=$(wc -l < "$aqui/../../target/confere.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere.txt" || true)
grep '|f$' "$aqui/../../target/confere.txt" || true
echo "conferência: $total itens, $ruins ruins"
[ "$total" -ge 74 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência"; exit 1; }
P -At -F '|' -f "$mig/grid-vista-confere.sql" > "$aqui/../../target/confere-vista.txt"
total=$(wc -l < "$aqui/../../target/confere-vista.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-vista.txt" || true)
grep '|f$' "$aqui/../../target/confere-vista.txt" || true
echo "conferência da vista: $total itens, $ruins ruins"
[ "$total" -ge 38 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência da vista"; exit 1; }
P -At -F '|' -f "$mig/grid-aparencia-confere.sql" > "$aqui/../../target/confere-aparencia.txt"
total=$(wc -l < "$aqui/../../target/confere-aparencia.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-aparencia.txt" || true)
grep '|f$' "$aqui/../../target/confere-aparencia.txt" || true
echo "conferência do nome e da arte: $total itens, $ruins ruins"
[ "$total" -ge 30 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do nome e da arte"; exit 1; }
P -At -F '|' -f "$mig/grid-anotacao-confere.sql" > "$aqui/../../target/confere-anotacao.txt"
total=$(wc -l < "$aqui/../../target/confere-anotacao.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-anotacao.txt" || true)
grep '|f$' "$aqui/../../target/confere-anotacao.txt" || true
echo "conferência da anotação: $total itens, $ruins ruins"
[ "$total" -ge 28 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência da anotação"; exit 1; }
P -At -F '|' -f "$mig/grid-mapa-jogadores-confere.sql" > "$aqui/../../target/confere-mapa.txt"
total=$(wc -l < "$aqui/../../target/confere-mapa.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-mapa.txt" || true)
grep '|f$' "$aqui/../../target/confere-mapa.txt" || true
echo "conferência do mapa dos jogadores: $total itens, $ruins ruins"
[ "$total" -ge 29 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do mapa dos jogadores"; exit 1; }
P -At -F '|' -f "$mig/grid-jogador-confere.sql" > "$aqui/../../target/confere-jogador.txt"
total=$(wc -l < "$aqui/../../target/confere-jogador.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-jogador.txt" || true)
grep '|f$' "$aqui/../../target/confere-jogador.txt" || true
echo "conferência do jogador: $total itens, $ruins ruins"
[ "$total" -ge 49 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do jogador"; exit 1; }
P -At -F '|' -f "$mig/grid-jogador-abrir-confere.sql" > "$aqui/../../target/confere-abrir.txt"
total=$(wc -l < "$aqui/../../target/confere-abrir.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-abrir.txt" || true)
grep '|f$' "$aqui/../../target/confere-abrir.txt" || true
echo "conferência do N ao abrir: $total itens, $ruins ruins"
[ "$total" -ge 12 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do N ao abrir"; exit 1; }
P -At -F '|' -f "$mig/grid-combates-confere.sql" > "$aqui/../../target/confere-combates.txt"
total=$(wc -l < "$aqui/../../target/confere-combates.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-combates.txt" || true)
grep '|f$' "$aqui/../../target/confere-combates.txt" || true
echo "conferência dos combates da mesa: $total itens, $ruins ruins"
[ "$total" -ge 26 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência dos combates da mesa"; exit 1; }
P -At -F '|' -f "$mig/grid-encerrar-confere.sql" > "$aqui/../../target/confere-encerrar.txt"
total=$(wc -l < "$aqui/../../target/confere-encerrar.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-encerrar.txt" || true)
grep '|f$' "$aqui/../../target/confere-encerrar.txt" || true
echo "conferência do encerrar: $total itens, $ruins ruins"
[ "$total" -ge 49 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do encerrar"; exit 1; }
P -At -F '|' -f "$mig/grid-dono-confere.sql" > "$aqui/../../target/confere-dono.txt"
total=$(wc -l < "$aqui/../../target/confere-dono.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-dono.txt" || true)
grep '|f$' "$aqui/../../target/confere-dono.txt" || true
echo "conferência do dono: $total itens, $ruins ruins"
[ "$total" -ge 6 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do dono"; exit 1; }
P -At -F '|' -f "$mig/grid-aviso-encerrar-confere.sql" > "$aqui/../../target/confere-aviso.txt"
total=$(wc -l < "$aqui/../../target/confere-aviso.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-aviso.txt" || true)
grep '|f$' "$aqui/../../target/confere-aviso.txt" || true
echo "conferência do aviso de encerrar: $total itens, $ruins ruins"
[ "$total" -ge 24 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do aviso de encerrar"; exit 1; }
v2=$(P -At -F '|' -f "$mig/grid-evento-v2-confere.sql")
echo "conferência do evento v2: $v2"
[ "$(echo "$v2" | grep -c '|t$')" = "1" ] || { echo "FALHOU: a conferência do evento v2"; exit 1; }

echo "== as provas"
# As provas até o encerrar.sql são com as funções de antes do aviso; depois delas entram as novas.
P -f "$mig/grid-aviso-encerrar-volta.sql"
[ "$(wc -l <<< "$cinco")" = 5 ] && [ "$(as_cinco)" = "$cinco" ] || { echo "FALHOU: a volta do aviso de encerrar não devolve as funções de antes"; exit 1; }
P -o /dev/null -f "$aqui/banco.sql"
P -o /dev/null -v vista="$mig/grid-vista.sql" -f "$aqui/vista.sql"
# O vista.sql troca os pontos de extensão para provar que sobrevivem; a migração do nome e da arte os põe de volta.
P -f "$mig/grid-aparencia.sql"
P -o /dev/null -v vista="$mig/grid-vista.sql" -v aparencia="$mig/grid-aparencia.sql" -f "$aqui/aparencia.sql"
P -o /dev/null -v anotacao="$mig/grid-anotacao.sql" -f "$aqui/anotacao.sql"
P -o /dev/null -v mapa_sql="$mig/grid-mapa-jogadores.sql" -f "$aqui/mapa_jogadores.sql"
P -o /dev/null -v jogador_sql="$mig/grid-jogador.sql" -f "$aqui/jogador.sql"
# O jogador.sql aplica o grid-jogador.sql de novo, que traz a função antiga de abrir.
P -f "$mig/grid-jogador-abrir.sql"
P -o /dev/null -v abrir_sql="$mig/grid-jogador-abrir.sql" -v volta_sql="$mig/grid-jogador-abrir-volta.sql" \
  -v jogador_sql="$mig/grid-jogador.sql" -f "$aqui/abrir_jogador.sql"
P -o /dev/null -v combates_sql="$mig/grid-combates.sql" -v encerrar_sql="$mig/grid-encerrar.sql" -f "$aqui/combates.sql"
P -o /dev/null -v encerrar_sql="$mig/grid-encerrar.sql" -v volta_sql="$mig/grid-encerrar-volta.sql" \
  -v combates_sql="$mig/grid-combates.sql" -f "$aqui/encerrar.sql"
P -f "$mig/grid-aviso-encerrar.sql"
P -o /dev/null -v aviso_sql="$mig/grid-aviso-encerrar.sql" -v volta_sql="$mig/grid-aviso-encerrar-volta.sql" -f "$aqui/aviso_encerrar.sql"
P -o /dev/null -v dono_sql="$mig/grid-dono.sql" -v volta_sql="$mig/grid-dono-volta.sql" -f "$aqui/dono.sql"
bash "$aqui/fila.sh"
bash "$aqui/fila_vista.sh"
bash "$aqui/fila_jogador.sh"
bash "$aqui/fila_abrir.sh"
bash "$aqui/fila_teto.sh"
bash "$aqui/fila_encerrar.sh"

echo "== o desfazer"
P -f "$mig/grid-aviso-encerrar-volta.sql"
P -f "$mig/grid-dono-volta.sql"
P -f "$mig/grid-encerrar-volta.sql"
P -f "$mig/grid-combates-volta.sql"
P -f "$mig/grid-jogador-abrir-volta.sql"
P -f "$mig/grid-jogador-volta.sql"
P -f "$mig/grid-mapa-jogadores-volta.sql"
P -f "$mig/grid-anotacao-volta.sql"
P -f "$mig/grid-aparencia-volta.sql"
P -f "$mig/grid-vista-volta.sql"
P -f "$mig/grid-evento-v2-volta.sql"
P -f "$mig/grid-mesa-volta.sql"
resumo > "$depois"
diff "$antes" "$depois"
sobrou=$(P -At -c "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace where n.nspname = 'public' and c.relname like 'grid\\_%'")
funcoes=$(P -At -c "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace where n.nspname = 'public' and p.proname like 'grid\\_%'")
politicas=$(P -At -c "select count(*) from pg_policies where schemaname = 'realtime' and policyname like 'grid\\_%'")
echo "depois do desfazer: $sobrou tabelas, $funcoes funções e $politicas políticas do Grid"
[ "$sobrou" = "0" ] && [ "$funcoes" = "0" ] && [ "$politicas" = "0" ] || { echo "FALHOU: o desfazer deixou objeto"; exit 1; }
P -f "$mig/grid-mesa.sql"
P -f "$mig/grid-evento-v2.sql"
P -f "$mig/grid-vista.sql"
P -f "$mig/grid-aparencia.sql"
P -f "$mig/grid-anotacao.sql"
P -f "$mig/grid-mapa-jogadores.sql"
P -f "$mig/grid-jogador.sql"
P -f "$mig/grid-jogador-abrir.sql"
P -f "$mig/grid-combates.sql"
P -f "$mig/grid-encerrar.sql"
P -f "$mig/grid-dono.sql"
P -f "$mig/grid-aviso-encerrar.sql"
echo "rodar.sh: tudo passou"
