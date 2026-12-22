-- Confere `grid-anotacao.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas.
with
funcoes(assinatura, quem) as (values
  ('public.grid_definir_anotacao(uuid,uuid,bigint,text)', 'servidor'),
  ('public.grid_avisos(uuid,uuid,bigint,bigint)', 'servidor'),
  ('public.grid_anotacoes_do_mestre(uuid)', 'mestre'),
  ('public.grid_eventos_com_avisos(uuid,bigint,integer)', 'mestre'),
  ('public.grid_evento_tira_anotacao()', 'ninguem'))
select 'tabela grid_anotacao existe com a RLS ligada e sem política' as item,
       coalesce((select c.relrowsecurity from pg_class c
                  where c.oid = to_regclass('public.grid_anotacao')), false)
       and not exists (select 1 from pg_policies p
                        where p.schemaname = 'public' and p.tablename = 'grid_anotacao') as ok
union all
select 'tabela grid_anotacao: anon e authenticated sem nenhum privilégio, nem por coluna',
       coalesce((select not has_table_privilege('anon', c.oid, 'select,insert,update,delete,truncate,references,trigger')
                    and not has_table_privilege('authenticated', c.oid, 'select,insert,update,delete,truncate,references,trigger')
                    and not has_any_column_privilege('anon', c.oid, 'select,insert,update,references')
                    and not has_any_column_privilege('authenticated', c.oid, 'select,insert,update,references')
                   from pg_class c where c.oid = to_regclass('public.grid_anotacao')), false)
union all
select 'função ' || f.assinatura || ' existe', to_regprocedure(f.assinatura) is not null
  from funcoes f
union all
select 'função ' || f.assinatura || ': PUBLIC e anon sem execute',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura)
            and (a.grantee = 0 or a.grantee = (select oid from pg_roles where rolname = 'anon'))
            and a.privilege_type = 'EXECUTE')
  from funcoes f
union all
select 'função ' || f.assinatura || ': authenticated '
       || case when f.quem = 'mestre' then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute')
                = (f.quem = 'mestre'), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': service_role '
       || case when f.quem in ('servidor', 'mestre') then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('service_role', to_regprocedure(f.assinatura), 'execute')
                = (f.quem in ('servidor', 'mestre')), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'gatilho grid_evento_tira_anotacao em grid_evento (depois do insert, por linha)',
       exists (select 1 from pg_trigger
                where tgrelid = to_regclass('public.grid_evento')
                  and tgname = 'grid_evento_tira_anotacao' and not tgisinternal
                  and tgtype & 1 = 1 and tgtype & 4 = 4 and tgtype & 2 = 0)
order by 1;
