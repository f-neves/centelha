-- Só leitura: confere `admin-dona.sql`. Cada linha termina em `t`. Antes da migração, a coluna não existe, e esta
-- consulta dá erro.
with f(assinatura, busca, volatil, soma) as (values
  ('public.admins_dona()', 'search_path=""', 'v', 'a55dff2799681f50a4e6bcf041666167'),
  ('public.admin_conta_dona()', 'search_path=""', 's', '56e6ab340165470a5a28ef85fca26682'),
  ('public.admin_definir_senha(uuid,text)', 'search_path=public, extensions', 'v', '8bc88b271f6c9426b64bfdeeb028b34b')
), p as (select f.*, q.* from f left join pg_proc q on q.oid = to_regprocedure(f.assinatura))
select assinatura || ': como o dono, com o caminho de busca' as item, coalesce(prosecdef and proconfig = array[busca] and provolatile::text = volatil and proowner = 'postgres'::regrole, false) as ok from p
union all select assinatura || ': o corpo', coalesce(md5(replace(prosrc, E'\r', '')) = soma, false) from p
union all select 'ninguém do site executa a do gatilho', exists (select 1 from p where proname = 'admins_dona' and not exists (select 1 from aclexplode(proacl) where grantee <> proowner))
union all select 'só quem entrou pergunta qual é a dona', exists (select 1 from p where proname = 'admin_conta_dona' and has_function_privilege('authenticated', oid, 'execute')
    and not has_function_privilege('anon', oid, 'execute') and not has_function_privilege('service_role', oid, 'execute'))
union all select 'a coluna', exists (select 1 from pg_attribute a join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
    where a.attrelid = 'public.admins'::regclass and a.attname = 'dona' and a.atttypid = 'boolean'::regtype and a.attnotnull and pg_get_expr(d.adbin, d.adrelid) = 'false')
union all select 'no máximo uma', exists (select 1 from pg_index where indexrelid = to_regclass('public.admins_uma_dona') and indrelid = 'public.admins'::regclass and indisunique and indisvalid
    and pg_get_indexdef(indexrelid) ~ '\(dona\) WHERE dona$')
union all select 'há uma dona', (select count(*) = 1 from public.admins where dona)
union all select 'o gatilho, ligado', (select count(*) = 1 and bool_and(tgenabled = 'O' and pg_get_triggerdef(oid) ~ 'BEFORE DELETE ON (public\.)?admins FOR EACH ROW EXECUTE FUNCTION (public\.)?admins_dona\(\)')
    from pg_trigger where tgrelid = 'public.admins'::regclass and tgname = 'admins_dona')
union all select 'admins: só a política de leitura', (select count(*) = 1 and bool_and(polcmd = 'r') from pg_policy where polrelid = 'public.admins'::regclass)
order by 1;
