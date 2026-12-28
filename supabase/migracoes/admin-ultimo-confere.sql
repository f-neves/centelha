-- Só leitura: confere `admin-ultimo.sql`. Cada linha termina em `t`.
with f as (select * from pg_proc where oid = to_regprocedure('public.admins_ultimo()'))
select 'a função: como o dono, sem caminho de busca' as item, exists (select 1 from f where prosecdef and proconfig = array['search_path=""'] and provolatile = 'v' and proowner = 'postgres'::regrole) as ok
union all select 'o corpo da função', exists (select 1 from f where md5(replace(prosrc, E'\r', '')) = '00070a7eef4211ccf56301dee542538b')
union all select 'ninguém do site a executa', exists (select 1 from f where not exists (select 1 from aclexplode(proacl) where grantee <> proowner))
union all select 'o gatilho, ligado', (select count(*) = 1 and bool_and(tgenabled = 'O' and tgfoid = (select oid from f)
    and pg_get_triggerdef(oid) ~ 'BEFORE DELETE ON (public\.)?admins FOR EACH ROW EXECUTE FUNCTION') from pg_trigger where tgrelid = 'public.admins'::regclass and tgname = 'admins_ultimo')
union all select 'há algum admin', exists (select 1 from public.admins)
order by 1;
