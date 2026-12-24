-- Confere `grid-mesa.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas. Serve na máquina de teste e no projeto
-- real, e nomeia só o que o arquivo define.
with
tabelas(nome) as (values
  ('grid_mapa'), ('grid_combate'), ('grid_evento'), ('grid_base'),
  ('grid_peca'), ('grid_intencao')),
funcoes(assinatura, so_servidor) as (values
  ('public.grid_anexar_eventos(uuid,bigint,uuid,uuid,jsonb,text,text,boolean)', true),
  ('public.grid_carregar(uuid,uuid,uuid)', true),
  ('public.grid_mapa_do_mestre(uuid,uuid,uuid)', true),
  ('public.grid_historico(uuid,bigint)', true),
  ('public.grid_criar_combate(uuid,uuid,uuid,text,text,text)', true),
  ('public.grid_eh_mestre(uuid,uuid)', true),
  ('public.grid_visao_atual(uuid)', false),
  ('public.grid_eventos_desde(uuid,bigint,integer)', false),
  ('public.grid_sou_mestre(uuid)', false),
  ('public.grid_mestre_do_combate(uuid)', false))
select 'tabela ' || t.nome || ' existe com a RLS ligada' as item,
       coalesce((select c.relrowsecurity from pg_class c
                  where c.oid = to_regclass('public.' || t.nome)), false) as ok
  from tabelas t
union all
select 'tabela ' || t.nome || ': anon sem nenhum privilégio',
       not (has_table_privilege('anon', 'public.' || t.nome, 'select,insert,update,delete,truncate,references,trigger'))
  from tabelas t
union all
select 'tabela ' || t.nome || ': authenticated sem escrita fora da lista',
       case t.nome
         when 'grid_mapa'
           then has_table_privilege('authenticated', 'public.grid_mapa', 'select')
            and has_table_privilege('authenticated', 'public.grid_mapa', 'insert')
            and has_table_privilege('authenticated', 'public.grid_mapa', 'delete')
            and not has_table_privilege('authenticated', 'public.grid_mapa', 'update')
         when 'grid_peca'
           then has_table_privilege('authenticated', 'public.grid_peca', 'select')
            and has_any_column_privilege('authenticated', 'public.grid_peca', 'insert')
            and has_any_column_privilege('authenticated', 'public.grid_peca', 'update')
            and has_table_privilege('authenticated', 'public.grid_peca', 'delete')
         else not has_table_privilege('authenticated', 'public.' || t.nome, 'select,insert,update,delete,truncate,references,trigger')
       end
  from tabelas t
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
       || case when f.so_servidor then 'sem' else 'com' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute')
                <> f.so_servidor, false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': service_role com execute',
       coalesce(has_function_privilege('service_role', to_regprocedure(f.assinatura), 'execute'), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'gatilho que recusa update em grid_evento',
       exists (select 1 from pg_trigger
                where tgrelid = to_regclass('public.grid_evento')
                  and tgname = 'grid_evento_sem_update' and not tgisinternal)
union all
select 'função grid_evento_so_acrescimo: ninguém executa (nem PUBLIC, anon, authenticated, service_role)',
       coalesce(not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure('public.grid_evento_so_acrescimo()')
            and a.privilege_type = 'EXECUTE'
            and (a.grantee = 0 or a.grantee in (select oid from pg_roles
                  where rolname in ('anon', 'authenticated', 'service_role')))), false)
union all
select 'índice ' || i.nome,
       to_regclass('public.' || i.nome) is not null
  from (values ('grid_combate_mesa_idx'), ('grid_combate_mapa_idx'), ('grid_peca_ficha_idx'),
               ('grid_mapa_mesa_idx')) as i(nome)
order by 1;
