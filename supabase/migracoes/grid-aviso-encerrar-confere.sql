-- Confere `grid-aviso-encerrar.sql` sem mudar nada (só `select`): uma linha por item, e `ok`
-- tem de ser verdadeiro em todas.
with
funcoes(assinatura, trecho, da_tela, do_servidor) as (values
  ('public.grid_esta_encerrado(uuid)', '%encerrado_em is not null%', false, false),
  ('public.grid_encerrar_combate(uuid,boolean)', '%nseq = nseq + 1%realtime.send(%''combate''%', true, false),
  ('public.grid_leitura_do_jogador(uuid)', '%''encerrado''%', false, false),
  ('public.grid_lotes_do_jogador(uuid,bigint,bigint,bigint,integer)', '%''encerrado''%', true, false),
  ('public.grid_visao_atual(uuid)', '%''encerrado''%', true, true),
  ('public.grid_eventos_com_avisos(uuid,bigint,integer)', '%''encerrado''%', true, true))
select 'função ' || f.assinatura || ': a de grid-aviso-encerrar.sql' as item,
       coalesce((select p.prosrc like f.trecho from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false) as ok
  from funcoes f
union all
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': PUBLIC e anon sem execute',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.privilege_type = 'EXECUTE'
            and (a.grantee = 0 or a.grantee = (select oid from pg_roles where rolname = 'anon')))
  from funcoes f
union all
select 'função ' || f.assinatura || ': authenticated ' || case when f.da_tela then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute') = f.da_tela, false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': service_role ' || case when f.do_servidor then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('service_role', to_regprocedure(f.assinatura), 'execute') = f.do_servidor, false)
  from funcoes f
order by 1;
