-- Confere `grid-vista.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas. Serve na máquina de teste e no projeto
-- real, e nomeia só o que o arquivo define.
with
tabelas(nome) as (values ('grid_chave'), ('grid_vista'), ('grid_lote')),
funcoes(assinatura, quem) as (values
  ('public.grid_carregar_vista(uuid,uuid,uuid)', 'servidor'),
  ('public.grid_anexar_com_vista(uuid,bigint,uuid,uuid,jsonb,text,text,boolean,text,text,text)', 'servidor'),
  ('public.grid_visao_jogador(uuid)', 'jogador'),
  ('public.grid_lotes_desde(uuid,bigint,bigint,integer)', 'jogador'),
  ('public.grid_ouve_topico(text)', 'canal'),
  ('public.grid_membro_do_combate(uuid)', 'ninguem'),
  ('public.grid_combate_nasce()', 'ninguem'),
  ('public.grid_aparencias_atuais(uuid,text)', 'ninguem'),
  ('public.grid_atualizar_aparencias(uuid,text,text)', 'ninguem'))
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
select 'grid_chave: nem service_role tem privilégio, nem por coluna',
       not has_table_privilege('service_role', 'public.grid_chave', 'select,insert,update,delete,truncate,references,trigger')
       and not has_any_column_privilege('service_role', 'public.grid_chave', 'select,insert,update,references')
union all
select 'função ' || f.assinatura || ' existe',
       to_regprocedure(f.assinatura) is not null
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
       || case when f.quem in ('jogador', 'canal') then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute')
                = (f.quem in ('jogador', 'canal')), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': service_role '
       || case when f.quem in ('servidor', 'jogador') then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('service_role', to_regprocedure(f.assinatura), 'execute')
                = (f.quem in ('servidor', 'jogador')), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'gatilho grid_combate_nasce em grid_combate (depois do insert, por linha)',
       exists (select 1 from pg_trigger
                where tgrelid = to_regclass('public.grid_combate')
                  and tgname = 'grid_combate_nasce' and not tgisinternal
                  and tgtype & 1 = 1 and tgtype & 4 = 4 and tgtype & 2 = 0)
union all
-- Só `for select`, só `authenticated`, só o padrão do nosso tópico.
select 'política grid_ouvir_combate_jogadores em realtime.messages: só select, só authenticated',
       exists (select 1 from pg_policies p
                where p.schemaname = 'realtime' and p.tablename = 'messages'
                  and p.policyname = 'grid_ouvir_combate_jogadores'
                  and p.cmd = 'SELECT' and p.roles = array['authenticated']::name[]
                  and p.qual like '%grid_ouve_topico%'
                  and p.qual like '%broadcast%'
                  and p.with_check is null and p.permissive = 'PERMISSIVE')
union all
select 'nenhuma política do Grid em realtime.messages além das de leitura dos dois canais',
       not exists (select 1 from pg_policies p
                    where p.schemaname = 'realtime' and p.tablename = 'messages'
                      and p.policyname like 'grid\_%' escape '\'
                      and p.policyname not in ('grid_ouvir_combate_jogadores', 'grid_ouvir_combate_mestre'))
union all
select 'todo combate tem a chave e a linha da vista',
       not exists (select 1 from public.grid_combate c
                    where not exists (select 1 from public.grid_chave k where k.combate_id = c.id)
                       or not exists (select 1 from public.grid_vista v
                                       where v.combate_id = c.id and v.audiencia = 'jogadores'))
order by 1;
