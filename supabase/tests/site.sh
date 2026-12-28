#!/usr/bin/env bash
# A prova das migrações que tocam no SITE, e não no Grid (mesa-limites.sql, admin-promover.sql,
# admin-ultimo.sql e personagem-desgaste.sql), num banco próprio, `grid_site`, que este script recria: a do Grid (rodar.sh) prova que o site não muda, e estas o mudam de propósito.
#   1. o molde (apoio.sql e site_apoio.sql) e o resumo do catálogo;
#   2. as migrações, duas vezes, e o que mudou no catálogo: só os objetos delas;
#   3. a conferência de cada uma, e que ela pega o que se estraga de propósito;
#   4. as provas (limites.sql, admin.sql, desgaste.sql e fila_admin.sh);
#   5. o desfazer: o catálogo volta a ser o mesmo; e as migrações entram de novo.
set -euo pipefail
aqui="$(cd "$(dirname "$0")" && pwd)"
mig="$aqui/../migracoes"
. "$aqui/so_local.sh"
so_local_nome || exit 1
export PGDATABASE=grid_site
export PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning"
so_local_servidor || exit 1
P() { psql -X -q -v ON_ERROR_STOP=1 "$@"; }
falhou() { echo "FALHOU: $*"; exit 1; }
P -d postgres -c "drop database if exists $PGDATABASE with (force)" -c "create database $PGDATABASE"
P -f "$aqui/apoio.sql"
P -f "$aqui/site_apoio.sql"
resumo() { P -At -f "$aqui/catalogo.sql"; }
aplica() { P -f "$mig/mesa-limites.sql"; P -f "$mig/admin-promover.sql"; P -f "$mig/admin-ultimo.sql"; P -f "$mig/personagem-desgaste.sql"; }
# $1: a migração; $2: quantos itens. Diz os que não conferem.
confere() {
  local s; s=$(P -At -F '|' -f "$mig/$1-confere.sql")
  [ "$(wc -l <<< "$s")" = "$2" ] || { echo "a conferência de $1 tem $(wc -l <<< "$s") itens"; return 0; }
  grep -v '|t$' <<< "$s" || true
}
antes=$(resumo)
P -c "insert into auth.users values (t.u(9)); insert into public.admins values (t.u(9)); insert into public.mesas (nome, mestre_id) values ('De antes', t.u(9))"

echo "== site: as migrações, duas vezes"
aplica; depois=$(resumo); aplica
[ "$(resumo)" = "$depois" ] || falhou "de novo, as migrações do site mudam o catálogo"
# Nada sai, e o que entra é só delas.
saiu=$(comm -23 <(LC_ALL=C sort <<< "$antes") <(LC_ALL=C sort <<< "$depois"))
fora=$(comm -13 <(LC_ALL=C sort <<< "$antes") <(LC_ALL=C sort <<< "$depois") | grep -v 'mesas.limites_criacao\|mesas.mesas_limites_criacao_check\|admin_mudancas\|admin_definir_admin\|admins_ultimo\|personagem_desgaste' || true)
[ -z "$saiu$fora" ] || falhou "as migrações do site mexeram noutra coisa: $saiu $fora"
[ "$(P -At -c "select limites_criacao is null from public.mesas where nome = 'De antes'")" = t ] || falhou "a mesa de antes ganhou limite"

echo "== site: a conferência"
r="$(confere mesa-limites 6)$(confere admin-promover 19)$(confere admin-ultimo 5)$(confere personagem-desgaste 15)"; [ -z "$r" ] || falhou "$r"
# $1: a migração; $2: o que se estraga. A conferência tem de acusar.
pega() {
  local m=$1 s
  s=$( { echo "begin; $2;"; sed 's/^begin;$//; s/^commit;$//' "$mig/$m-confere.sql"; echo "rollback;"; } | P -At -F '|' | grep -c '|f$' || true)
  [ "$s" -ge 1 ] || falhou "a conferência de $m não acusou: $2"
}
pega mesa-limites "alter table public.mesas drop constraint mesas_limites_criacao_check"
pega mesa-limites "alter table public.mesas alter limites_criacao set default '{}'"
pega mesa-limites "create policy outra on public.mesas for update to authenticated using (true)"
pega mesa-limites "alter table public.mesas disable row level security"
pega admin-promover "grant execute on function public.admin_definir_admin(uuid, boolean) to anon"
pega admin-promover "grant execute on function public.admin_definir_admin(uuid, boolean) to public"
pega admin-promover "alter function public.admin_definir_admin(uuid, boolean) reset search_path"
pega admin-promover "alter function public.admin_definir_admin(uuid, boolean) security invoker"
pega admin-promover "create policy escreve on public.admins for insert to authenticated with check (true)"
pega admin-promover "alter table public.admins disable row level security"
pega admin-promover "grant insert on public.admin_mudancas to authenticated"
pega admin-promover "grant select on public.admin_mudancas to anon"
pega admin-promover "alter policy admin_mudancas_select on public.admin_mudancas using (true)"
pega admin-ultimo "alter table public.admins disable trigger admins_ultimo"
pega admin-ultimo "drop trigger admins_ultimo on public.admins"
pega admin-ultimo "grant execute on function public.admins_ultimo() to authenticated"
D=public.personagem_desgaste
pega personagem-desgaste "alter table $D disable row level security"
pega personagem-desgaste "alter table $D drop constraint personagem_desgaste_degrau_check"
pega personagem-desgaste "alter table $D drop constraint personagem_desgaste_personagem_id_fkey"
pega personagem-desgaste "alter table $D disable trigger personagem_desgaste_carimbo"
pega personagem-desgaste "create or replace trigger personagem_desgaste_carimbo before insert or update on $D for each row execute function public.personagem_desgaste_carimbo()"
pega personagem-desgaste "create policy outra on $D for delete to authenticated using (true)"
pega personagem-desgaste "alter policy desgaste_select on $D using (true)"
pega personagem-desgaste "alter policy desgaste_insert on $D with check (true)"
pega personagem-desgaste "alter policy desgaste_update on $D using (true)"
pega personagem-desgaste "alter policy desgaste_update on $D with check (true)"
pega personagem-desgaste "alter policy desgaste_select on $D to public"
pega personagem-desgaste "grant select on $D to anon"
pega personagem-desgaste "grant delete on $D to authenticated"
pega personagem-desgaste "grant update (definido_por) on $D to authenticated"
pega personagem-desgaste "alter table public.personagens disable row level security"

echo "== site: as provas"
P -f "$aqui/limites.sql" > /dev/null; echo "limites.sql: todas as provas passaram"
P -f "$aqui/admin.sql" > /dev/null; echo "admin.sql: todas as provas passaram"
bash "$aqui/fila_admin.sh"
P -f "$aqui/desgaste.sql" > /dev/null; echo "desgaste.sql: todas as provas passaram"

echo "== site: o desfazer"
P -f "$mig/personagem-desgaste-volta.sql"; P -f "$mig/admin-ultimo-volta.sql"; P -f "$mig/admin-promover-volta.sql"; P -f "$mig/mesa-limites-volta.sql"
[ "$(resumo)" = "$antes" ] || falhou "o desfazer das migrações do site não devolve o catálogo"
aplica
[ "$(resumo)" = "$depois" ] || falhou "as migrações do site não entram de novo depois da volta"
echo "site.sh: tudo passou"
