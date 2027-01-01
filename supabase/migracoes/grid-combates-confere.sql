-- Confere `grid-combates.sql` sem mudar nada (só `select`): uma linha por item, e `ok`
-- tem de ser verdadeiro em todas. O gatilho do teto dos combates pode ser já o de
-- `grid-encerrar.sql`, que o confere inteiro.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
funcoes(assinatura, quem) as (values
  ('public.grid_combates_da_mesa(uuid)', 'authenticated'),
  ('public.grid_combates_do_mestre(uuid)', 'authenticated'),
  ('public.grid_mostrar_combate(uuid,text)', 'authenticated'),
  ('public.grid_teto_da_mesa()', 'ninguem')),
tetos(tabela, gatilho, chamada) as (values
  ('grid_mapa', 'grid_mapa_teto', 'grid_teto_da_mesa(''50'', ''mapas_demais'', ''PT413'')'),
  ('grid_combate', 'grid_combate_teto', 'grid_teto_da_mesa(''100'', ''combates_demais'', ''54000'')'))
select 'tabela grid_combate_mostrado existe com a RLS ligada e sem política' as item,
       coalesce((select c.relrowsecurity from pg_class c
                  where c.oid = to_regclass('public.grid_combate_mostrado')), false)
       and not exists (select 1 from pg_policies p
                        where p.schemaname = 'public' and p.tablename = 'grid_combate_mostrado') as ok
union all
select 'tabela grid_combate_mostrado: ' || p.papel || ' sem nenhum privilégio, nem por coluna',
       coalesce((select not has_table_privilege(p.papel, c.oid, 'select,insert,update,delete,truncate,references,trigger')
                    and not has_any_column_privilege(p.papel, c.oid, 'select,insert,update,references')
                   from pg_class c where c.oid = to_regclass('public.grid_combate_mostrado')), false)
  from papeis p
union all
select 'função ' || f.assinatura || ': PUBLIC sem execute',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee = 0 and a.privilege_type = 'EXECUTE')
  from funcoes f
union all
select 'função ' || f.assinatura || ': ' || p.papel
       || case when f.quem = p.papel then ' com' else ' sem' end || ' execute',
       coalesce(has_function_privilege(p.papel, to_regprocedure(f.assinatura), 'execute') = (f.quem = p.papel), false)
  from funcoes f cross join papeis p
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'gatilho ' || t.gatilho || ': depois do insert, por comando, com o teto dele',
       exists (select 1 from pg_trigger g
                where g.tgrelid = to_regclass('public.' || t.tabela) and g.tgname = t.gatilho
                  and g.tgenabled = 'O' and g.tgtype = 4
                  and (pg_get_triggerdef(g.oid) like '%' || t.chamada
                    or (t.tabela = 'grid_mapa' and pg_get_triggerdef(g.oid) like '%grid_teto_dos_mapas()')
                    or (t.tabela = 'grid_combate' and pg_get_triggerdef(g.oid) like '%grid_teto_ao_abrir()')))
  from tetos t
order by 1;
