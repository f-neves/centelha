#!/usr/bin/env bash
# Roda a prova do banco da mesa inteira num Postgres vazio (o do ambiente:
# PGHOST, PGPORT, PGUSER, PGPASSWORD). Recria o banco `grid_teste`.
#
#   1. o molde do site e do Supabase (apoio.sql);
#   2. o resumo do catálogo do site, ANTES da migração;
#   3. as migrações (grid-mesa.sql, grid-evento-v2.sql, grid-vista.sql, grid-aparencia.sql,
#      grid-anotacao.sql, grid-mapa-jogadores.sql, grid-jogador.sql, grid-jogador-abrir.sql,
#      grid-combates.sql, grid-encerrar.sql, grid-dono.sql, grid-nome-jogador.sql e
#      grid-aviso-encerrar.sql, grid-balde.sql, grid-orfas.sql, grid-peca-origem.sql, grid-eventos-teto.sql,
#      grid-refazer-peca.sql, grid-pedido.sql, grid-ficha-do-dono.sql, grid-desenhos.sql e
#      grid-mapa-copia.sql), e o resumo DEPOIS: igual (só acrescenta);
#   4. as migrações de novo (idempotentes) e a conferência de cada uma;
#   5. as provas (banco.sql, vista.sql, aparencia.sql, nome_jogador.sql, anotacao.sql, mapa_jogadores.sql,
#      jogador.sql, abrir_jogador.sql, combates.sql, encerrar.sql, aviso_encerrar.sql, dono.sql, balde.sql, orfas.sql,
#      por_peca.sql, eventos_teto.sql, refazer.sql, pedido.sql, ficha_do_dono.sql, desenhos.sql, mapa_copia.sql), cada uma sobre a definição final de toda função, e a fila com sessões de
#      verdade (fila.sh, fila_vista.sh, fila_jogador.sh, fila_abrir.sh, fila_teto.sh,
#      fila_encerrar.sh, fila_nome.sh, fila_por_peca.sh, fila_refazer.sh, fila_pedido.sh, fila_desenhos.sh);
#   6. o desfazer (os `*-volta.sql`, na ordem inversa): nada do Grid
#      sobra e o catálogo do site volta a ser o mesmo; e as migrações entram
#      de novo;
#   7. as migrações que tocam no site, num banco próprio (site.sh).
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
P -f "$mig/grid-nome-jogador.sql"
# As cinco funções que o grid-aviso-encerrar.sql troca, inteiras e com quem as executa: a volta tem de dar nelas.
as_cinco() {
  P -At -c "select p.proname, md5(pg_get_functiondef(p.oid)), p.proacl from pg_proc p
    where p.pronamespace = 'public'::regnamespace and p.proname in ('grid_encerrar_combate', 'grid_leitura_do_jogador',
      'grid_lotes_do_jogador', 'grid_visao_atual', 'grid_eventos_com_avisos') order by 1"
}
cinco=$(as_cinco)
P -f "$mig/grid-aviso-encerrar.sql"
P -f "$mig/grid-balde.sql"
P -f "$mig/grid-orfas.sql"
P -f "$mig/grid-peca-origem.sql"
# A volta do teto tem de devolver a função que está aqui.
o_anexar() { P -At -c "select md5(pg_get_functiondef(p.oid)), p.proacl from pg_proc p where p.proname = 'grid_anexar_eventos'"; }
anexar=$(o_anexar)
P -f "$mig/grid-eventos-teto.sql"
P -f "$mig/grid-refazer-peca.sql"
P -f "$mig/grid-pedido.sql"
P -f "$mig/grid-ficha-do-dono.sql"
P -f "$mig/grid-desenhos.sql"
P -f "$mig/grid-mapa-copia.sql"
P -f "$mig/grid-guia.sql"
P -f "$mig/grid-canal-do-mestre.sql"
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
P -f "$mig/grid-nome-jogador.sql"
P -f "$mig/grid-aviso-encerrar.sql"
P -f "$mig/grid-balde.sql"
P -f "$mig/grid-orfas.sql"
P -f "$mig/grid-peca-origem.sql"
P -f "$mig/grid-eventos-teto.sql"
P -f "$mig/grid-refazer-peca.sql"
P -f "$mig/grid-pedido.sql"
P -f "$mig/grid-ficha-do-dono.sql"
P -f "$mig/grid-desenhos.sql"
P -f "$mig/grid-mapa-copia.sql"
P -f "$mig/grid-guia.sql"
P -f "$mig/grid-canal-do-mestre.sql"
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
P -At -F '|' -f "$mig/grid-nome-jogador-confere.sql" > "$aqui/../../target/confere-nome.txt"
total=$(wc -l < "$aqui/../../target/confere-nome.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-nome.txt" || true)
grep '|f$' "$aqui/../../target/confere-nome.txt" || true
echo "conferência do nome da peça de jogador: $total itens, $ruins ruins"
[ "$total" -ge 7 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do nome da peça de jogador"; exit 1; }
P -At -F '|' -f "$mig/grid-aviso-encerrar-confere.sql" > "$aqui/../../target/confere-aviso.txt"
total=$(wc -l < "$aqui/../../target/confere-aviso.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-aviso.txt" || true)
grep '|f$' "$aqui/../../target/confere-aviso.txt" || true
echo "conferência do aviso de encerrar: $total itens, $ruins ruins"
[ "$total" -ge 30 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do aviso de encerrar"; exit 1; }
P -At -F '|' -f "$mig/grid-balde-confere.sql" > "$aqui/../../target/confere-balde.txt"
total=$(wc -l < "$aqui/../../target/confere-balde.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-balde.txt" || true)
grep '|f$' "$aqui/../../target/confere-balde.txt" || true
echo "conferência do balde das peças: $total itens, $ruins ruins"
[ "$total" -ge 19 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do balde das peças"; exit 1; }
P -At -F '|' -f "$mig/grid-orfas-confere.sql" > "$aqui/../../target/confere-orfas.txt"
total=$(wc -l < "$aqui/../../target/confere-orfas.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-orfas.txt" || true)
grep '|f$' "$aqui/../../target/confere-orfas.txt" || true
echo "conferência das imagens órfãs: $total itens, $ruins ruins"
[ "$total" = 4 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência das imagens órfãs"; exit 1; }
P -At -F '|' -f "$mig/grid-peca-origem-confere.sql" > "$aqui/../../target/confere-origem.txt"
total=$(wc -l < "$aqui/../../target/confere-origem.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-origem.txt" || true)
grep '|f$' "$aqui/../../target/confere-origem.txt" || true
echo "conferência da origem da peça: $total itens, $ruins ruins"
[ "$total" -ge 52 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência da origem da peça"; exit 1; }
# A conferência pega o que não muda nome nem permissão: cada estado errado, desfeito no fim, tem de dar um item ruim.
troca() { # $1 a função, $2 o trecho, $3 o que entra no lugar
  printf '%s' "do \$do\$ declare d text; begin
    select pg_get_functiondef(oid) into d from pg_proc where pronamespace = 'public'::regnamespace and proname = '$1';
    if strpos(d, \$t\$$2\$t\$) = 0 then raise exception 'trecho ausente em $1'; end if;
    execute replace(d, \$t\$$2\$t\$, \$t\$$3\$t\$); end \$do\$;"
}
for errado in \
  "alter table public.grid_peca drop constraint grid_peca_origem_chk, add constraint grid_peca_origem_chk check (true);" \
  "$(troca grid_carregar_para_por " and p.mesa_id = (c->>'mesa')::uuid" "")" \
  "$(troca grid_anexar_peca "if f.mesa_id is distinct from" "if false and f.mesa_id is distinct from")" \
  "$(troca grid_pecas_do_mestre "or not public.grid_mestre_do_combate(p_combate)" "")" \
  "$(troca grid_evento_tira_origem "if (e->>'peca')" "if false and (e->>'peca')")"; do
  ruins=$(P -At -F '|' -c "begin" -c "$errado" -f "$mig/grid-peca-origem-confere.sql" -c "rollback" | grep -c '|f$' || true)
  [ "$ruins" = 1 ] || { echo "FALHOU: a conferência da origem da peça deu $ruins itens ruins com: $errado"; exit 1; }
done
echo "conferência da origem da peça: pega os cinco estados errados"
P -At -F '|' -f "$mig/grid-eventos-teto-confere.sql" > "$aqui/../../target/confere-teto.txt"
total=$(wc -l < "$aqui/../../target/confere-teto.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-teto.txt" || true)
grep '|f$' "$aqui/../../target/confere-teto.txt" || true
echo "conferência do teto de eventos: $total itens, $ruins ruins"
[ "$total" = 3 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do teto de eventos"; exit 1; }
P -At -F '|' -f "$mig/grid-refazer-peca-confere.sql" > "$aqui/../../target/confere-refazer.txt"
total=$(wc -l < "$aqui/../../target/confere-refazer.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-refazer.txt" || true)
grep '|f$' "$aqui/../../target/confere-refazer.txt" || true
echo "conferência do refazer: $total itens, $ruins ruins"
[ "$total" = 14 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do refazer"; exit 1; }
for errado in \
  "grant select on public.grid_peca_guardada to authenticated;" \
  "alter table public.grid_evento disable trigger grid_evento_descarta_peca;" \
  "$(troca grid_evento_guarda_peca " skip locked" "")"; do
  ruins=$(P -At -F '|' -c "begin" -c "$errado" -f "$mig/grid-refazer-peca-confere.sql" -c "rollback" | grep -c '|f$' || true)
  [ "$ruins" = 1 ] || { echo "FALHOU: a conferência do refazer deu $ruins itens ruins com: $errado"; exit 1; }
done
echo "conferência do refazer: pega os três estados errados"
P -At -F '|' -f "$mig/grid-pedido-confere.sql" > "$aqui/../../target/confere-pedido.txt"
total=$(wc -l < "$aqui/../../target/confere-pedido.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-pedido.txt" || true)
grep '|f$' "$aqui/../../target/confere-pedido.txt" || true
echo "conferência do pedido: $total itens, $ruins ruins"
[ "$total" = 54 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência do pedido"; exit 1; }
for errado in \
  "grant select (texto) on public.grid_pedido to authenticated;" \
  "alter table public.grid_pedido drop constraint grid_pedido_coerente;" \
  "drop index public.grid_pedido_um_aberto;" \
  "alter table public.grid_evento disable trigger grid_evento_cancela_pedido;" \
  "grant execute on function public.grid_responder_pedido(uuid, uuid, text, integer, integer[], text) to anon;" \
  "grant execute on function public.grid_pecas_da_vista(uuid) to public;" \
  "$(troca grid_anexar_do_pedido "if not public.grid_peca_do_jogador(pecas, p.numero, meu)" "if false")"; do
  ruins=$(P -At -F '|' -c "begin" -c "$errado" -f "$mig/grid-pedido-confere.sql" -c "rollback" | grep -c '|f$' || true)
  [ "$ruins" = 1 ] || { echo "FALHOU: a conferência do pedido deu $ruins itens ruins com: $errado"; exit 1; }
done
echo "conferência do pedido: pega os sete estados errados"
P -At -F '|' -f "$mig/grid-ficha-do-dono-confere.sql" > "$aqui/../../target/confere-ficha.txt"
total=$(wc -l < "$aqui/../../target/confere-ficha.txt")
ruins=$(grep -c '|f$' "$aqui/../../target/confere-ficha.txt" || true)
grep '|f$' "$aqui/../../target/confere-ficha.txt" || true
echo "conferência da ficha do dono: $total itens, $ruins ruins"
[ "$total" = 12 ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência da ficha do dono"; exit 1; }
for errado in \
  "grant execute on function public.grid_ficha_da_peca(uuid, bigint) to anon;" \
  "grant execute on function public.grid_numero_do_motor(bytea, bigint) to authenticated;" \
  "alter function public.grid_ficha_da_peca(uuid, bigint) volatile;" \
  "$(troca grid_ficha_da_peca "and public.grid_eh_jogador(c.mesa_id, j.usuario)" "")" \
  "$(troca grid_peca_do_jogador ", 'dono', p_n" "")"; do
  ruins=$(P -At -F '|' -c "begin" -c "$errado" -f "$mig/grid-ficha-do-dono-confere.sql" -c "rollback" | grep -c '|f$' || true)
  [ "$ruins" = 1 ] || { echo "FALHOU: a conferência da ficha do dono deu $ruins itens ruins com: $errado"; exit 1; }
done
echo "conferência da ficha do dono: pega os cinco estados errados"
for par in desenhos:23 mapa-copia:7 guia:23 canal-do-mestre:10; do
  nome=${par%:*}
  P -At -F '|' -f "$mig/grid-$nome-confere.sql" > "$aqui/../../target/confere-$nome.txt"
  total=$(wc -l < "$aqui/../../target/confere-$nome.txt")
  ruins=$(grep -c '|f$' "$aqui/../../target/confere-$nome.txt" || true)
  grep '|f$' "$aqui/../../target/confere-$nome.txt" || true
  echo "conferência de grid-$nome: $total itens, $ruins ruins"
  [ "$total" = "${par#*:}" ] && [ "$ruins" = "0" ] || { echo "FALHOU: a conferência de grid-$nome"; exit 1; }
done
# $1: a migração; $2: o estado errado, desfeito no fim. Tem de dar um item ruim.
pega() {
  ruins=$(P -At -F '|' -c "begin" -c "$2" -f "$mig/grid-$1-confere.sql" -c "rollback" | grep -c '|f$' || true)
  [ "$ruins" = 1 ] || { echo "FALHOU: a conferência de grid-$1 deu $ruins itens ruins com: $2"; exit 1; }
}
pega desenhos "grant select (nome) on public.grid_desenho to authenticated;"
pega desenhos "alter table public.grid_desenho disable row level security;"
pega desenhos "alter table public.grid_desenho drop constraint grid_desenho_texto_check;"
pega desenhos "alter table public.grid_desenho drop constraint grid_desenho_mesa_id_fkey;"
pega desenhos "alter table public.grid_desenho add column resumo text;"
pega desenhos "grant execute on function public.grid_ler_desenho(uuid) to anon;"
pega desenhos "$(troca grid_apagar_desenho " and public.grid_sou_mestre(d.mesa_id)" "")"
pega mapa-copia "grant execute on function public.grid_guardar_mapa(uuid, text, text) to public;"
pega mapa-copia "alter table public.grid_mapa disable trigger grid_mapa_teto;"
pega mapa-copia "$(troca grid_teto_dos_mapas "52428800" "524288000")"
echo "conferência dos desenhos e da cópia: pega os dez estados errados"
pega guia "update storage.buckets set public = true where id = 'mapas-guia';"
pega guia "create policy guia_aberta on storage.objects for select using (bucket_id = 'mapas-guia');"
pega guia "create policy tudo_aberto on storage.objects for select using (true);"
pega guia "alter policy grid_guia_apaga on storage.objects using (bucket_id = 'mapas-guia' and public.grid_guia_minha(name));"
pega guia "grant select on public.grid_guia to authenticated;"
pega guia "alter table public.grid_guia add constraint grid_guia_mesa_fk foreign key (mesa_id) references public.mesas on delete cascade;"
pega guia "grant execute on function public.grid_guia_minha(text) to anon;"
pega guia "$(troca grid_reservar_guia "n >= 20" "n >= 200")"
echo "conferência da imagem-guia: pega os oito estados errados"
pega canal-do-mestre "alter policy grid_ouvir_combate_mestre on realtime.messages using (realtime.messages.extension = 'broadcast');"
pega canal-do-mestre "create policy grid_fala on realtime.messages for insert to authenticated with check (true);"
pega canal-do-mestre "alter table public.grid_combate disable trigger grid_combate_avisa_mestre;"
pega canal-do-mestre "grant execute on function public.grid_ouve_topico_mestre(text) to anon;"
pega canal-do-mestre "$(troca grid_avisa_mestre "'s', new.seq" "'s', new.seq, 'h', new.hash")"
echo "conferência do canal do Mestre: pega os cinco estados errados"
v2=$(P -At -F '|' -f "$mig/grid-evento-v2-confere.sql")
echo "conferência do evento v2: $v2"
[ "$(echo "$v2" | grep -c '|t$')" = "1" ] || { echo "FALHOU: a conferência do evento v2"; exit 1; }

echo "== as provas"
# Cada bateria roda sobre a definição que as migrações deixam no fim. Algumas aplicam uma migração antiga de
# novo, que traz de volta função que outra trocou: antes de cada uma entram de novo as que trocam função de outra,
# e tudo tem de ser igual ao que ficou depois das migrações. Quem precisa delas no meio usa `\i :finais`.
finais="$aqui/../../target/finais.sql"
cat "$mig/grid-aparencia.sql" "$mig/grid-jogador-abrir.sql" "$mig/grid-encerrar.sql" "$mig/grid-nome-jogador.sql" \
  "$mig/grid-aviso-encerrar.sql" "$mig/grid-eventos-teto.sql" "$mig/grid-mapa-copia.sql" > "$finais"
definicoes() {
  P -At -c "select p.oid::regprocedure, md5(pg_get_functiondef(p.oid)),
      (select string_agg(a::text, ',' order by a::text) from unnest(p.proacl) a)
    from pg_proc p where p.pronamespace = 'public'::regnamespace and p.proname like 'grid\\_%' order by p.oid::regprocedure::text" \
    -c "select md5(pg_get_triggerdef(t.oid)), t.tgname, t.tgenabled from pg_trigger t
    where t.tgname like 'grid\\_%' and not t.tgisinternal order by 2, 1"
}
definicoes > "$aqui/../../target/definicoes.txt"
[ "$(wc -l < "$aqui/../../target/definicoes.txt")" -gt 60 ] || { echo "FALHOU: a lista das definições veio curta"; exit 1; }
bateria() {
  P -f "$finais"
  definicoes | diff "$aqui/../../target/definicoes.txt" - || { echo "FALHOU: uma função não é a do fim das migrações"; exit 1; }
  P -o /dev/null -v finais="$finais" "$@"
}
bateria -f "$aqui/banco.sql"
bateria -v vista="$mig/grid-vista.sql" -f "$aqui/vista.sql"
bateria -v vista="$mig/grid-vista.sql" -v aparencia="$mig/grid-aparencia.sql" -f "$aqui/aparencia.sql"
bateria -v aparencia_sql="$mig/grid-aparencia.sql" -v nome_sql="$mig/grid-nome-jogador.sql" -v volta_sql="$mig/grid-nome-jogador-volta.sql" -f "$aqui/nome_jogador.sql"
bateria -v anotacao="$mig/grid-anotacao.sql" -f "$aqui/anotacao.sql"
bateria -v mapa_sql="$mig/grid-mapa-jogadores.sql" -f "$aqui/mapa_jogadores.sql"
bateria -v jogador_sql="$mig/grid-jogador.sql" -f "$aqui/jogador.sql"
bateria -v abrir_sql="$mig/grid-jogador-abrir.sql" -v volta_sql="$mig/grid-jogador-abrir-volta.sql" \
  -v jogador_sql="$mig/grid-jogador.sql" -f "$aqui/abrir_jogador.sql"
bateria -v combates_sql="$mig/grid-combates.sql" -v encerrar_sql="$mig/grid-encerrar.sql" -f "$aqui/combates.sql"
bateria -v encerrar_sql="$mig/grid-encerrar.sql" -v volta_sql="$mig/grid-encerrar-volta.sql" \
  -v combates_sql="$mig/grid-combates.sql" -f "$aqui/encerrar.sql"
bateria -v aviso_sql="$mig/grid-aviso-encerrar.sql" -v volta_sql="$mig/grid-aviso-encerrar-volta.sql" -f "$aqui/aviso_encerrar.sql"
bateria -v canal_sql="$mig/grid-canal-do-mestre.sql" -v volta_sql="$mig/grid-canal-do-mestre-volta.sql" -f "$aqui/canal_mestre.sql"
bateria -v dono_sql="$mig/grid-dono.sql" -v volta_sql="$mig/grid-dono-volta.sql" -f "$aqui/dono.sql"
bateria -v balde_sql="$mig/grid-balde.sql" -v volta_sql="$mig/grid-balde-volta.sql" -f "$aqui/balde.sql"
bateria -v orfas_sql="$mig/grid-orfas.sql" -v volta_sql="$mig/grid-orfas-volta.sql" -f "$aqui/orfas.sql"
bateria -v origem_sql="$mig/grid-peca-origem.sql" -v volta_sql="$mig/grid-peca-origem-volta.sql" -f "$aqui/por_peca.sql"
bateria -v teto_sql="$mig/grid-eventos-teto.sql" -v volta_sql="$mig/grid-eventos-teto-volta.sql" -f "$aqui/eventos_teto.sql"
bateria -v refazer_sql="$mig/grid-refazer-peca.sql" -v volta_sql="$mig/grid-refazer-peca-volta.sql" -f "$aqui/refazer.sql"
bateria -v pedido_sql="$mig/grid-pedido.sql" -v volta_sql="$mig/grid-pedido-volta.sql" -f "$aqui/pedido.sql"
bateria -v ficha_sql="$mig/grid-ficha-do-dono.sql" -v volta_sql="$mig/grid-ficha-do-dono-volta.sql" \
  -v vetor="$(cat "$aqui/../../crates/centelha-grid/tests/fixtures/mesa/numero/vetor.json")" -f "$aqui/ficha_do_dono.sql"
bateria -v desenhos_sql="$mig/grid-desenhos.sql" -v volta_sql="$mig/grid-desenhos-volta.sql" -f "$aqui/desenhos.sql"
bateria -v copia_sql="$mig/grid-mapa-copia.sql" -v volta_sql="$mig/grid-mapa-copia-volta.sql" -f "$aqui/mapa_copia.sql"
bateria -v guia_sql="$mig/grid-guia.sql" -v volta_sql="$mig/grid-guia-volta.sql" -v contar_sql="$mig/grid-guia-contar.sql" -f "$aqui/guia.sql"
P -o /dev/null -f "$mig/grid-desenhos-contar.sql"
P -f "$finais"
bash "$aqui/fila.sh"
bash "$aqui/fila_vista.sh"
bash "$aqui/fila_jogador.sh"
bash "$aqui/fila_abrir.sh"
bash "$aqui/fila_teto.sh"
bash "$aqui/fila_encerrar.sh"
bash "$aqui/fila_nome.sh"
bash "$aqui/fila_por_peca.sh"
bash "$aqui/fila_refazer.sh"
bash "$aqui/fila_pedido.sh"
bash "$aqui/fila_desenhos.sh"
bash "$aqui/fila_guia.sh"

echo "== o desfazer"
P -f "$mig/grid-guia-volta.sql"
P -f "$mig/grid-canal-do-mestre-volta.sql"
P -f "$mig/grid-mapa-copia-volta.sql"
P -f "$mig/grid-desenhos-volta.sql"
P -f "$mig/grid-ficha-do-dono-volta.sql"
P -f "$mig/grid-pedido-volta.sql"
P -f "$mig/grid-refazer-peca-volta.sql"
P -f "$mig/grid-eventos-teto-volta.sql"
[ -n "$anexar" ] && [ "$(o_anexar)" = "$anexar" ] || { echo "FALHOU: a volta do teto de eventos não devolve a função de antes"; exit 1; }
P -f "$mig/grid-peca-origem-volta.sql"
P -f "$mig/grid-orfas-volta.sql"
P -f "$mig/grid-balde-volta.sql"
P -f "$mig/grid-aviso-encerrar-volta.sql"
[ "$(wc -l <<< "$cinco")" = 5 ] && [ "$(as_cinco)" = "$cinco" ] || { echo "FALHOU: a volta do aviso de encerrar não devolve as funções de antes"; exit 1; }
P -f "$mig/grid-nome-jogador-volta.sql"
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
politicas=$(P -At -c "select count(*) from pg_policies where schemaname in ('realtime', 'storage') and policyname like 'grid\\_%'")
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
P -f "$mig/grid-nome-jogador.sql"
P -f "$mig/grid-aviso-encerrar.sql"
P -f "$mig/grid-balde.sql"
P -f "$mig/grid-orfas.sql"
P -f "$mig/grid-peca-origem.sql"
P -f "$mig/grid-eventos-teto.sql"
P -f "$mig/grid-refazer-peca.sql"
P -f "$mig/grid-pedido.sql"
P -f "$mig/grid-ficha-do-dono.sql"
P -f "$mig/grid-desenhos.sql"
P -f "$mig/grid-mapa-copia.sql"
P -f "$mig/grid-guia.sql"
P -f "$mig/grid-canal-do-mestre.sql"
# As que tocam no site, num banco à parte.
bash "$aqui/site.sh"
echo "rodar.sh: tudo passou"
