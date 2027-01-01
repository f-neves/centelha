-- Confere `grid-desenhos.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser verdadeiro em
-- todas.
with
-- O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o `rodar.sh` acusa).
funcoes(assinatura, volatil, corpo) as (values
  ('public.grid_desenhos_da_mesa(uuid)', 's', 'd03dd7a1913294756a3c44d4e6f25add'),
  ('public.grid_ler_desenho(uuid)', 's', '83dbfa8fc976bcda748e5c18c52c3d69'),
  ('public.grid_criar_desenho(uuid,uuid,text,text)', 'v', 'a45b5461cebd41de9f01ed587e4166d7'),
  ('public.grid_salvar_desenho(uuid,bigint,text)', 'v', 'a027111b0104634099f9abdf3dc29c6c'),
  ('public.grid_renomear_desenho(uuid,text)', 'v', 'e11cd7c9abfe3cc8d30c4dafb217a8e0'),
  ('public.grid_apagar_desenho(uuid)', 'v', 'f3729cc4e04850f4ce832e6b4b17cf40'))
select 'tabela grid_desenho: RLS ligada e sem política' as item,
       coalesce((select c.relrowsecurity from pg_class c where c.oid = to_regclass('public.grid_desenho')), false)
       and not exists (select 1 from pg_policies where schemaname = 'public' and tablename = 'grid_desenho') as ok
union all
select 'tabela grid_desenho: só o dono tem privilégio, nem por coluna',
       to_regclass('public.grid_desenho') is not null
       and not exists (select 1 from pg_class c, lateral aclexplode(coalesce(c.relacl, acldefault('r', c.relowner))) a
                        where c.oid = to_regclass('public.grid_desenho') and a.grantee <> c.relowner)
       and not exists (select 1 from pg_attribute t where t.attrelid = to_regclass('public.grid_desenho') and t.attacl is not null)
union all
select 'tabela grid_desenho: as colunas',
       (select string_agg(t.attname || ' ' || format_type(t.atttypid, t.atttypmod) || case when t.attnotnull then '' else ' nulo' end,
                          ', ' order by t.attnum)
          from pg_attribute t where t.attrelid = to_regclass('public.grid_desenho') and t.attnum > 0 and not t.attisdropped)
       is not distinct from 'id uuid, mesa_id uuid, nome text, texto text, versao bigint, '
         || 'criado_em timestamp with time zone, mudado_em timestamp with time zone'
union all
select 'tabela grid_desenho: os limites do nome, do texto e da versão',
       (select count(*) from pg_constraint k where k.conrelid = to_regclass('public.grid_desenho') and k.contype = 'c' and k.convalidated
          and ((k.conname = 'grid_desenho_nome_check' and pg_get_constraintdef(k.oid) like '%<= 120%[[:cntrl:]]%[^[:space:]]%')
            or (k.conname = 'grid_desenho_texto_check' and pg_get_constraintdef(k.oid) like '%octet_length(texto) <= 1048576%')
            or (k.conname = 'grid_desenho_versao_check' and pg_get_constraintdef(k.oid) like '%versao >= 1%'))) = 3
union all
select 'tabela grid_desenho: sai com a mesa, e nada mais a liga a outra tabela',
       (select count(*) = 1 and bool_and(k.conrelid = to_regclass('public.grid_desenho')
                 and k.confrelid = to_regclass('public.mesas') and k.confdeltype = 'c')
          from pg_constraint k where k.contype = 'f'
           and to_regclass('public.grid_desenho') in (k.conrelid, k.confrelid))
union all
select 'função ' || f.assinatura || ': só authenticated executa',
       to_regprocedure(f.assinatura) is not null and (
         select string_agg(a.grantee::regrole::text, ',')
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner) is not distinct from 'authenticated'
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio, security definer'
         || case f.volatil when 's' then ', só lê' else '' end,
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""'] and p.provolatile::text = f.volatil
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
