-- Confere `grid-eventos-teto.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de
-- ser verdadeiro em todas.
with f as (select p.* from pg_proc p
            where p.oid = to_regprocedure('public.grid_anexar_eventos(uuid,bigint,uuid,uuid,jsonb,text,text,boolean)'))
select 'grid_anexar_eventos aceita de 1 a 1.100 eventos' as item,
       coalesce((select prosrc like '%if n < 1 or n > 1100 then%' and prosrc not like '%256%' from f), false) as ok
union all
select 'grid_anexar_eventos: security definer, search_path vazio',
       coalesce((select prosecdef and proconfig @> array['search_path=""'] from f), false)
union all
select 'grid_anexar_eventos: só o servidor executa',
       coalesce((select has_function_privilege('service_role', oid, 'execute')
                        and not has_function_privilege('anon', oid, 'execute')
                        and not has_function_privilege('authenticated', oid, 'execute') from f), false)
order by 1;
