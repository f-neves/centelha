-- Confere `grid-orfas.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de
-- ser verdadeiro em todas.
with f as (select p.*, r.rolbypassrls or r.rolsuper as passa_da_rls
             from pg_proc p join pg_roles r on r.oid = p.proowner
            where p.oid = to_regprocedure('public.grid_imagens_orfas(integer)'))
select 'grid_imagens_orfas: search_path vazio, security definer, de dono que passa pela RLS' as item,
       coalesce((select prosecdef and proconfig @> array['search_path=""'] and passa_da_rls from f), false) as ok
union all
select 'grid_imagens_orfas: só lê',
       coalesce((select provolatile = 's' from f), false)
union all
select 'grid_imagens_orfas: só o servidor executa',
       coalesce((select has_function_privilege('service_role', oid, 'execute')
                        and not has_function_privilege('anon', oid, 'execute')
                        and not has_function_privilege('authenticated', oid, 'execute') from f), false)
union all
select 'grid_imagens_orfas: só o balde das peças, 24 horas, e até 100 por vez',
       coalesce((select prosrc like '%i.bucket_id = ''grid-pecas'' and i.created_at < now() - interval ''24 hours''%'
                        and prosrc like '%limit least(greatest(coalesce(p_limite, 0), 0), 100)%' from f), false)
order by 1;
