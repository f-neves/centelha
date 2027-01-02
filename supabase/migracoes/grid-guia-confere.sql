-- Confere `grid-guia.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser verdadeiro em todas.
with
-- O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o `rodar.sh` acusa).
funcoes(assinatura, volatil, definer, da_tela, corpo) as (values
  ('public.grid_mesa_da_guia(text)', 'i', false, false, 'a52d3355a551d57e1181586c17e02e7c'),
  ('public.grid_reservar_guia(uuid,uuid,integer)', 'v', true, true, '3a9f80b1e9158e3936e7f78786d0bbda'),
  ('public.grid_guia_minha(text)', 's', true, true, '9918a14a3581ac83ef5c5fa4b2886144'),
  ('public.grid_cabe_guia(text,jsonb)', 's', true, true, '1056de58a8fbc8f6bd3acf20f1c97227'),
  ('public.grid_guia_livre(text)', 's', true, true, 'c118f006dea046820cb799f0784d194e')),
politicas(nome, comando, usa, confere) as (values
  ('grid_guia_le', 'SELECT', '((bucket_id = ''mapas-guia''::text) AND grid_guia_minha(name))', null),
  ('grid_guia_envia', 'INSERT', null, '((bucket_id = ''mapas-guia''::text) AND grid_cabe_guia(name, metadata))'),
  ('grid_guia_apaga', 'DELETE', '((bucket_id = ''mapas-guia''::text) AND grid_guia_livre(name))', null))
select 'balde mapas-guia: privado, só webp, até 3 MB' as item,
       coalesce((select not b.public and b.file_size_limit = 3145728 and b.allowed_mime_types = array['image/webp']
                   from storage.buckets b where b.id = 'mapas-guia'), false) as ok
union all
select 'política ' || n.nome || ': a de grid-guia.sql, só de authenticated',
       coalesce((select p.cmd = n.comando and p.roles = array['authenticated']::name[] and p.permissive = 'PERMISSIVE'
                        and p.qual is not distinct from n.usa and p.with_check is not distinct from n.confere
                   from pg_policies p
                  where p.schemaname = 'storage' and p.tablename = 'objects' and p.policyname = n.nome), false)
  from politicas n
union all
select 'nenhuma outra política fala do balde mapas-guia, e toda política de storage.objects se prende a um balde',
       not exists (select 1 from pg_policies p
                    where p.schemaname = 'storage' and p.policyname not in (select nome from politicas)
                      and (concat(p.qual, p.with_check) like '%mapas-guia%'
                           or (p.tablename = 'objects'
                               and (coalesce(p.qual, p.with_check) is null or p.qual not like '%bucket_id = ''%'
                                    or p.with_check not like '%bucket_id = ''%'))))
union all
select 'storage.objects e storage.buckets com RLS',
       (select count(*) = 2 from pg_class c
         where c.oid in (to_regclass('storage.objects'), to_regclass('storage.buckets')) and c.relrowsecurity)
union all
select 'tabela grid_guia: RLS ligada, sem política, e só o dono tem privilégio, nem por coluna',
       coalesce((select c.relrowsecurity from pg_class c where c.oid = to_regclass('public.grid_guia')), false)
       and not exists (select 1 from pg_policies where schemaname = 'public' and tablename = 'grid_guia')
       and not exists (select 1 from pg_class c, lateral aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) a
                        where c.oid = to_regclass('public.grid_guia') and a.grantee <> c.relowner)
       and not exists (select 1 from pg_attribute t where t.attrelid = to_regclass('public.grid_guia') and t.attacl is not null)
union all
select 'tabela grid_guia: as colunas, o limite dos bytes, e nenhuma chave para outra tabela',
       (select string_agg(t.attname || ' ' || format_type(t.atttypid, t.atttypmod) || case when t.attnotnull then '' else ' nulo' end,
                          ', ' order by t.attnum)
          from pg_attribute t where t.attrelid = to_regclass('public.grid_guia') and t.attnum > 0 and not t.attisdropped)
       is not distinct from 'arquivo uuid, mesa_id uuid, dono uuid, bytes integer, criado_em timestamp with time zone'
       and exists (select 1 from pg_constraint k where k.conrelid = to_regclass('public.grid_guia') and k.contype = 'c'
                      and k.convalidated and pg_get_constraintdef(k.oid) like '%bytes >= 1%bytes <= 3145728%')
       and exists (select 1 from pg_constraint k where k.conrelid = to_regclass('public.grid_guia') and k.contype = 'p'
                      and pg_get_constraintdef(k.oid) = 'PRIMARY KEY (arquivo)')
       and not exists (select 1 from pg_constraint k where k.conrelid = to_regclass('public.grid_guia') and k.contype = 'f')
union all
select 'função ' || f.assinatura || ': ' || case when f.da_tela then 'só authenticated executa' else 'ninguém de fora executa' end,
       to_regprocedure(f.assinatura) is not null and (
         select string_agg(a.grantee::regrole::text, ',')
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner)
         is not distinct from case when f.da_tela then 'authenticated' end
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio' || case when f.definer then ', security definer, de dono que passa pela RLS' else '' end,
       coalesce((select p.prosecdef = f.definer and p.proconfig @> array['search_path=""'] and p.provolatile::text = f.volatil
                        and (not f.definer or r.rolbypassrls or r.rolsuper)
                   from pg_proc p join pg_roles r on r.oid = p.proowner
                  where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
