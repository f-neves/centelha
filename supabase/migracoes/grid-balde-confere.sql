-- Confere `grid-balde.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de
-- ser verdadeiro em todas.
with
funcoes(assinatura, definer, da_tela) as (values
  ('public.grid_combate_da_imagem(text)', false, false),
  ('public.grid_imagem_minha(text)', true, true),
  ('public.grid_cabe_imagem(text,jsonb)', true, true),
  ('public.grid_imagem_livre(text)', true, true)),
politicas(nome, comando, usa, confere) as (values
  ('grid_pecas_le', 'SELECT', '((bucket_id = ''grid-pecas''::text) AND grid_imagem_minha(name))', null),
  ('grid_pecas_envia', 'INSERT', null, '((bucket_id = ''grid-pecas''::text) AND grid_cabe_imagem(name, metadata))'),
  ('grid_pecas_apaga', 'DELETE', '((bucket_id = ''grid-pecas''::text) AND grid_imagem_livre(name))', null))
select 'balde grid-pecas: público, só webp, até 2 MB' as item,
       coalesce((select b.public and b.file_size_limit = 2097152 and b.allowed_mime_types = array['image/webp']
                   from storage.buckets b where b.id = 'grid-pecas'), false) as ok
union all
select 'política ' || n.nome || ': a de grid-balde.sql, só de authenticated',
       coalesce((select p.cmd = n.comando and p.roles = array['authenticated']::name[] and p.permissive = 'PERMISSIVE'
                        and p.qual is not distinct from n.usa and p.with_check is not distinct from n.confere
                   from pg_policies p
                  where p.schemaname = 'storage' and p.tablename = 'objects' and p.policyname = n.nome), false)
  from politicas n
union all
select 'nenhuma outra política fala do balde grid-pecas',
       not exists (select 1 from pg_policies p
                    where p.schemaname = 'storage' and concat(p.qual, p.with_check) like '%grid-pecas%'
                      and p.policyname not in (select nome from politicas))
union all
select 'toda política de storage.objects se prende a um balde',
       not exists (select 1 from pg_policies p
                    where p.schemaname = 'storage' and p.tablename = 'objects'
                      and (coalesce(p.qual, p.with_check) is null or p.qual not like '%bucket_id = ''%'
                           or p.with_check not like '%bucket_id = ''%'))
union all
select 'storage.objects e storage.buckets com RLS',
       (select count(*) = 2 from pg_class c
         where c.oid in (to_regclass('storage.objects'), to_regclass('storage.buckets')) and c.relrowsecurity)
union all
select 'função ' || f.assinatura || ': search_path vazio' || case when f.definer then ', security definer, de dono que passa pela RLS' else '' end,
       coalesce((select p.prosecdef = f.definer and p.proconfig @> array['search_path=""']
                        and (not f.definer or r.rolbypassrls or r.rolsuper)
                   from pg_proc p join pg_roles r on r.oid = p.proowner
                  where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': PUBLIC, anon e service_role sem execute',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.privilege_type = 'EXECUTE'
            and (a.grantee = 0 or a.grantee in (select oid from pg_roles where rolname in ('anon', 'service_role'))))
  from funcoes f
union all
select 'função ' || f.assinatura || ': authenticated ' || case when f.da_tela then 'com' else 'sem' end || ' execute',
       coalesce(has_function_privilege('authenticated', to_regprocedure(f.assinatura), 'execute') = f.da_tela, false)
  from funcoes f
order by 1;
