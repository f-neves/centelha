-- Confere `grid-canal-do-mestre.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser verdadeiro em todas.
with
-- O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o `rodar.sh` acusa).
funcoes(assinatura, volatil, quem, corpo) as (values
  ('public.grid_ouve_topico_mestre(text)', 's', 'authenticated', '8721de042fc52e29101bb98fe4d7628b'),
  ('public.grid_avisa_mestre()', 'v', null, 'e22c13826bd4c139453eb51866181d36'))
select 'política grid_ouvir_combate_mestre: só ler, só authenticated, só o tópico do Mestre' as item,
       exists (select 1 from pg_policies p
                where p.schemaname = 'realtime' and p.tablename = 'messages' and p.policyname = 'grid_ouvir_combate_mestre'
                  and p.cmd = 'SELECT' and p.roles = array['authenticated']::name[] and p.permissive = 'PERMISSIVE'
                  and p.qual like '((extension = ''broadcast''::text) AND grid_ouve_topico_mestre((%realtime.topic()%)))'
                  and p.with_check is null) as ok
union all
select 'a política do canal dos jogadores segue a dela',
       exists (select 1 from pg_policies p
                where p.schemaname = 'realtime' and p.tablename = 'messages' and p.policyname = 'grid_ouvir_combate_jogadores'
                  and p.cmd = 'SELECT' and p.qual like '%grid_ouve_topico(%' and p.qual not like '%mestre%')
union all
select 'realtime.messages com RLS, e nenhuma política do Grid deixa enviar',
       coalesce((select c.relrowsecurity from pg_class c where c.oid = to_regclass('realtime.messages')), false)
       and not exists (select 1 from pg_policies p
                        where p.schemaname = 'realtime' and p.tablename = 'messages' and p.policyname like 'grid\_%' escape '\'
                          and p.cmd <> 'SELECT')
union all
select 'gatilho grid_combate_avisa_mestre: ligado, depois de mudar o seq, por linha',
       exists (select 1 from pg_trigger g
                where g.tgrelid = to_regclass('public.grid_combate') and g.tgname = 'grid_combate_avisa_mestre' and g.tgenabled = 'O'
                  and g.tgfoid = to_regprocedure('public.grid_avisa_mestre()')
                  and pg_get_triggerdef(g.oid) like '% AFTER UPDATE OF seq ON public.grid_combate FOR EACH ROW WHEN ((old.seq IS DISTINCT FROM new.seq)) %')
union all
select 'função ' || f.assinatura || ': ' || coalesce('só ' || f.quem || ' executa', 'ninguém de fora executa'),
       to_regprocedure(f.assinatura) is not null and (
         select string_agg(a.grantee::regrole::text, ',')
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner) is not distinct from f.quem
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio, security definer',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""'] and p.provolatile::text = f.volatil
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
