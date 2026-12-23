-- Confere `grid-dono.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de
-- ser verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role'))
select 'função grid_confere_dono: security definer com search_path vazio' as item,
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure('public.grid_confere_dono()')), false) as ok
union all
select 'função grid_confere_dono: PUBLIC sem execute',
       to_regprocedure('public.grid_confere_dono()') is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure('public.grid_confere_dono()') and a.grantee = 0 and a.privilege_type = 'EXECUTE')
union all
select 'função grid_confere_dono: ' || p.papel || ' sem execute',
       coalesce(not has_function_privilege(p.papel, to_regprocedure('public.grid_confere_dono()'), 'execute'), false)
  from papeis p
union all
select 'gatilho grid_evento_confere_dono: ligado, antes do insert, só na peça nova de jogador',
       exists (select 1 from pg_trigger g
                where g.tgrelid = to_regclass('public.grid_evento') and g.tgname = 'grid_evento_confere_dono'
                  and g.tgenabled = 'O' and g.tgtype = 7
                  and pg_get_triggerdef(g.oid) like '%''colocada''%{corpo,dono}%''number''%grid_confere_dono()')
order by 1;
