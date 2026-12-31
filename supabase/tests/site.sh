#!/usr/bin/env bash
# A prova das migrações que tocam no SITE, e não no Grid (mesa-limites.sql, admin-promover.sql, admin-ultimo.sql,
# personagem-desgaste.sql, personagem-dano.sql e admin-dona.sql), num banco próprio, `grid_site`, que este script recria: a do Grid (rodar.sh) prova que o site não muda, e estas o mudam de propósito.
#   1. o molde (apoio.sql e site_apoio.sql) e o resumo do catálogo;
#   2. as migrações, duas vezes, e o que mudou no catálogo: só os objetos delas;
#   3. a conferência de cada uma, e que ela pega o que se estraga de propósito;
#   4. as provas (limites.sql, admin.sql, desgaste.sql, dano.sql e fila_admin.sh);
#   5. a conta dona (admin-dona.sql), do mesmo jeito, com dona.sql, e as provas de admin de novo por cima dela;
#   6. o desfazer: o catálogo volta a ser o mesmo; e as migrações entram de novo.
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
aplica() { P -f "$mig/mesa-limites.sql"; P -f "$mig/admin-promover.sql"; P -f "$mig/admin-ultimo.sql"; P -f "$mig/personagem-desgaste.sql"; P -f "$mig/personagem-dano.sql"; }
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
fora=$(comm -13 <(LC_ALL=C sort <<< "$antes") <(LC_ALL=C sort <<< "$depois") | grep -v 'mesas.limites_criacao\|mesas.mesas_limites_criacao_check\|admin_mudancas\|admin_definir_admin\|admins_ultimo\|personagem_desgaste\|personagem_dano' || true)
[ -z "$saiu$fora" ] || falhou "as migrações do site mexeram noutra coisa: $saiu $fora"
[ "$(P -At -c "select limites_criacao is null from public.mesas where nome = 'De antes'")" = t ] || falhou "a mesa de antes ganhou limite"

echo "== site: a conferência"
r="$(confere mesa-limites 6)$(confere admin-promover 19)$(confere admin-ultimo 5)$(confere personagem-desgaste 15)$(confere personagem-dano 15)"; [ -z "$r" ] || falhou "$r"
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
D=public.personagem_dano
pega personagem-dano "alter table $D disable row level security"
for m in nao_letal letal agravado; do pega personagem-dano "alter table $D drop constraint personagem_dano_${m}_check"; done
pega personagem-dano "alter table $D drop constraint personagem_dano_personagem_id_fkey"
pega personagem-dano "alter table $D disable trigger personagem_dano_carimbo"
pega personagem-dano "create policy outra on $D for delete to authenticated using (true)"
pega personagem-dano "alter policy dano_select on $D using (exists (select 1 from public.personagens p where p.id = personagem_id))"
pega personagem-dano "alter policy dano_insert on $D with check (true)"
pega personagem-dano "alter policy dano_update on $D using (true)"
pega personagem-dano "grant select on $D to anon"
pega personagem-dano "grant delete on $D to authenticated"
pega personagem-dano "grant update (definido_por) on $D to authenticated"
pega personagem-dano "grant execute on function public.personagem_dano_na_mesa(uuid, uuid) to authenticated"

echo "== site: as provas"
P -f "$aqui/limites.sql" > /dev/null; echo "limites.sql: todas as provas passaram"
P -f "$aqui/admin.sql" > /dev/null; echo "admin.sql: todas as provas passaram"
bash "$aqui/fila_admin.sh"
P -f "$aqui/desgaste.sql" > /dev/null; echo "desgaste.sql: todas as provas passaram"
P -f "$aqui/dano.sql" > /dev/null; echo "dano.sql: todas as provas passaram"

echo "== site: a conta dona"
# Com dois admins, ou sem nenhum, e nenhuma dona: erro, e nada muda.
P -c "insert into auth.users (id) values (t.u(8)); insert into public.admins values (t.u(8))"
P -f "$mig/admin-dona.sql" 2>/dev/null && falhou "a dona entrou com dois admins"
P -c "delete from auth.users where id = t.u(8); alter table public.admins disable trigger admins_ultimo; delete from public.admins"
P -f "$mig/admin-dona.sql" 2>/dev/null && falhou "a dona entrou sem admin nenhum"
P -c "insert into public.admins values (t.u(9)); alter table public.admins enable trigger admins_ultimo"
[ "$(resumo)" = "$depois" ] || falhou "a dona recusada mudou o catálogo"
P -f "$mig/admin-dona.sql"; com_dona=$(resumo)
# De novo, já com outro admin: a marca fica onde está.
P -c "insert into auth.users (id) values (t.u(8)); insert into public.admins values (t.u(8))"
P -f "$mig/admin-dona.sql"
[ "$(resumo)$(P -At -c "select string_agg(right(user_id::text, 1), '') from public.admins where dona" | tr -d '\r')" = "${com_dona}9" ] || falhou "a dona, de novo, mudou alguma coisa"
P -c "delete from auth.users where id = t.u(8)"
# Do que havia, só a função da senha muda.
saiu=$(comm -23 <(LC_ALL=C sort <<< "$depois") <(LC_ALL=C sort <<< "$com_dona") | grep -v 'função admin_definir_senha' || true)
fora=$(comm -13 <(LC_ALL=C sort <<< "$depois") <(LC_ALL=C sort <<< "$com_dona") | grep -v 'admin_definir_senha\|admins_dona\|admins_uma_dona\|admin_conta_dona\|admins.dona' || true)
[ -z "$saiu$fora" ] || falhou "a dona mexeu noutra coisa: $saiu $fora"
r="$(confere admin-promover 19)$(confere admin-ultimo 5)$(confere admin-dona 13)"; [ -z "$r" ] || falhou "$r"
pega admin-dona "update public.admins set dona = false"
pega admin-dona "drop index public.admins_uma_dona"
pega admin-dona "alter table public.admins disable trigger admins_dona"
pega admin-dona "alter function public.admin_definir_senha(uuid, text) reset search_path"
pega admin-dona "grant execute on function public.admin_conta_dona() to anon"
pega admin-promover "create function public.outra() returns bigint language sql as 'select count(*) from public.admins'"
P -f "$aqui/dona.sql" > /dev/null; echo "dona.sql: todas as provas passaram"
# As de admin mexem na conta 9: sem a marca, e com as funções de agora.
P -c "update public.admins set dona = false"
P -f "$aqui/admin.sql" > /dev/null
bash "$aqui/fila_admin.sh"
P -c "update public.admins set dona = true"

echo "== site: o desfazer"
P -f "$mig/admin-dona-volta.sql"
[ "$(resumo)" = "$depois" ] || falhou "o desfazer da dona não devolve o catálogo"
P -f "$mig/personagem-dano-volta.sql"; P -f "$mig/personagem-desgaste-volta.sql"; P -f "$mig/admin-ultimo-volta.sql"; P -f "$mig/admin-promover-volta.sql"; P -f "$mig/mesa-limites-volta.sql"
[ "$(resumo)" = "$antes" ] || falhou "o desfazer das migrações do site não devolve o catálogo"
aplica
[ "$(resumo)" = "$depois" ] || falhou "as migrações do site não entram de novo depois da volta"
echo "site.sh: tudo passou"
