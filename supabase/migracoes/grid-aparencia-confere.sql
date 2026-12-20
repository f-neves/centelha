-- Confere `grid-aparencia.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas.
with
tabelas(nome) as (values ('grid_aparencia'), ('grid_vista_peca')),
funcoes(assinatura, quem) as (values
  ('public.grid_chave_do_mestre(uuid,uuid)', 'servidor'),
  ('public.grid_definir_aparencia(uuid,uuid,bigint,bigint,text,text,text,text)', 'servidor'),
  ('public.grid_aparencias_do_mestre(uuid)', 'mestre'),
  ('public.grid_aparencias_atuais(uuid,text)', 'ninguem'),
  ('public.grid_atualizar_aparencias(uuid,text,text)', 'ninguem'),
  ('public.grid_evento_nova_peca()', 'ninguem'))
select 'tabela ' || t.nome || ' existe com a RLS ligada e sem política' as item,
       coalesce((select c.relrowsecurity from pg_class c
                  where c.oid = to_regclass('public.' || t.nome)), false)
       and not exists (select 1 from pg_policies p
                        where p.schemaname = 'public' and p.tablename = t.nome) as ok
  from tabelas t
union all
select 'tabela ' || t.nome || ': anon e authenticated sem nenhum privilégio, nem por coluna',
       not has_table_privilege('anon', 'public.' || t.nome, 'select,insert,update,delete,truncate,references,trigger')
       and not has_table_privilege('authenticated', 'public.' || t.nome, 'select,insert,update,delete,truncate,references,trigger')
       and not has_any_column_privilege('anon', 'public.' || t.nome, 'select,insert,update,references')
       and not has_any_column_privilege('authenticated', 'public.' || t.nome, 'select,insert,update,references')
  from tabelas t
union all
select 'função ' || f.assinatura || ' existe', to_regprocedure(f.assinatura) is not null
  from funcoes f
union all
select 'função ' || f.assinatura || ': PUBLIC e anon sem execute',
       coalesce(not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura)
            and (a.grantee = 0 or a.grantee = (select oid from pg_roles where rolname = 'anon'))
            and a.privilege_type = 'EXECUTE'), false)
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
select 'gatilho grid_evento_nova_peca em grid_evento (depois do insert, por linha)',
       exists (select 1 from pg_trigger
                where tgrelid = to_regclass('public.grid_evento')
                  and tgname = 'grid_evento_nova_peca' and not tgisinternal
                  and tgtype & 1 = 1 and tgtype & 4 = 4 and tgtype & 2 = 0)
union all
-- Os pontos de extensão são os desta migração, não os vazios de grid-vista.sql.
select 'grid_atualizar_aparencias é a de grid-aparencia.sql',
       coalesce((select pg_get_functiondef(p.oid) like '%grid_vista_peca%'
                   from pg_proc p where p.oid = to_regprocedure('public.grid_atualizar_aparencias(uuid,text,text)')), false)
union all
select 'grid_aparencias_atuais é a de grid-aparencia.sql',
       coalesce((select pg_get_functiondef(p.oid) like '%grid_vista_peca%'
                   from pg_proc p where p.oid = to_regprocedure('public.grid_aparencias_atuais(uuid,text)')), false)
order by 1;
