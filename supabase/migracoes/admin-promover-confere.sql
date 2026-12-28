-- Só leitura: confere `admin-promover.sql`, e que mais ninguém escreve em `admins`. Cada linha termina em `t`.
with f as (select * from pg_proc where oid = to_regprocedure('public.admin_definir_admin(uuid,boolean)')),
t as (select * from pg_class where oid = to_regclass('public.admin_mudancas')),
papeis(p) as (values ('anon'), ('authenticated'), ('service_role')),
atos(a) as (values ('insert'), ('update'), ('delete'), ('truncate'), ('references'), ('trigger'))
select 'a função: como o dono, sem caminho de busca' as item, exists (select 1 from f where prosecdef and proconfig = array['search_path=""'] and provolatile = 'v' and proowner = 'postgres'::regrole) as ok
union all select 'o corpo da função', exists (select 1 from f where md5(replace(prosrc, E'\r', '')) = '150e14b33fb35d6c508333b14bea6cd4')
union all select 'uma só com esse nome', (select count(*) = 1 from pg_proc where pronamespace = 'public'::regnamespace and proname = 'admin_definir_admin')
union all select 'executa a função: ' || p, exists (select 1 from f where has_function_privilege(p, oid, 'execute')) = (p = 'authenticated') from papeis
union all select 'a função não é de todos', exists (select 1 from f where not exists (select 1 from aclexplode(proacl) where grantee = 0))
union all select 'o histórico: colunas', (select string_agg(attname || ' ' || format_type(atttypid, atttypmod) || ' ' || attnotnull, ', ' order by attnum)
    from pg_attribute where attrelid = (select oid from t) and attnum > 0 and not attisdropped)
    is not distinct from 'id bigint true, feito_por uuid true, conta uuid true, virou_admin boolean true, em timestamp with time zone true'
union all select 'o histórico: políticas ligadas', exists (select 1 from t where relrowsecurity)
union all select 'o histórico: só o admin lê', (select count(*) = 1 and bool_and(polname = 'admin_mudancas_select' and polcmd = 'r' and polroles = array['authenticated'::regrole::oid]
    and pg_get_expr(polqual, polrelid) ~ '^\( SELECT (public\.)?eh_admin\(\) AS eh_admin\)$') from pg_policy where polrelid = (select oid from t))
union all select 'o histórico: ' || p || ' não escreve', exists (select 1 from t where not exists (select 1 from atos where has_table_privilege(p, t.oid, a))) from papeis
union all select 'o histórico: leitura de ' || p, exists (select 1 from t where has_table_privilege(p, oid, 'select')) = (p = 'authenticated') from papeis
union all select 'admins: políticas ligadas', (select relrowsecurity from pg_class where oid = 'public.admins'::regclass)
union all select 'admins: só a política de leitura', (select count(*) = 1 and bool_and(polcmd = 'r') from pg_policy where polrelid = 'public.admins'::regclass)
-- As três primeiras são do site e desta migração; as outras, de `admin-ultimo.sql` e `admin-dona.sql`.
union all select 'só as funções conhecidas citam admins', (select array_agg(proname::text) from pg_proc where pronamespace = 'public'::regnamespace and prosrc ~ '\madmins\M')
    <@ array['admin_definir_admin', 'admin_listar_contas', 'eh_admin', 'admins_ultimo', 'admin_conta_dona', 'admin_definir_senha']
order by 1;
