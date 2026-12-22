-- Confere `grid-mapa-jogadores.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas.
with
tabelas(nome) as (values ('grid_mapa_jogadores')),
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
funcoes(assinatura, quem) as (values
  ('public.grid_mapa_de_agora(uuid)', 'ninguem'),
  ('public.grid_abrir_combate(uuid,uuid,uuid,text,text,text,text,text,text)', 'servidor'),
  ('public.grid_carregar_com_mapa(uuid,uuid,uuid)', 'servidor'),
  ('public.grid_anexar_com_mapa(uuid,bigint,uuid,uuid,jsonb,text,text,boolean,text,text,text,text)', 'servidor'),
  ('public.grid_lotes_do_jogador(uuid,bigint,bigint,bigint,integer)', 'navegador'))
select 'tabela ' || t.nome || ' existe com a RLS ligada e sem política' as item,
       coalesce((select c.relrowsecurity from pg_class c
                  where c.oid = to_regclass('public.' || t.nome)), false)
       and not exists (select 1 from pg_policies p
                        where p.schemaname = 'public' and p.tablename = t.nome) as ok
  from tabelas t
union all
select 'tabela ' || t.nome || ': ' || p.papel || ' sem nenhum privilégio, nem por coluna',
       coalesce((select not has_table_privilege(p.papel, c.oid, 'select,insert,update,delete,truncate,references,trigger')
                    and not has_any_column_privilege(p.papel, c.oid, 'select,insert,update,references')
                   from pg_class c where c.oid = to_regclass('public.' || t.nome)), false)
  from tabelas t cross join papeis p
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
       || case when f.quem = 'navegador' then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute')
                = (f.quem = 'navegador'), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': service_role '
       || case when f.quem = 'servidor' then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('service_role', to_regprocedure(f.assinatura), 'execute')
                = (f.quem = 'servidor'), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
