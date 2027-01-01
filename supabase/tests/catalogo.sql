-- O resumo (md5) do catálogo do SITE ATUAL: colunas, restrições, índices,
-- gatilhos, políticas, concessões e o corpo das funções de tudo no esquema
-- `public` que NÃO é do Grid, e as políticas de `realtime.messages` e do `storage`, com os
-- baldes, que não são do Grid. Antes e depois de `grid-mesa.sql` e `grid-vista.sql` o resultado tem de ser
-- igual: é a prova de que a migração só acrescenta.
--
-- Não entram os objetos do Grid (tudo o que é nosso começa por `grid_`), nem os gatilhos internos
-- (`tgisinternal`): a chave estrangeira de uma tabela nova para `mesas` cria o
-- gatilho interno de integridade em `mesas`, o que o Postgres faz sozinho e
-- não muda coluna, política, concessão nem função do site.
with
tabelas as (
  select c.oid, c.relname, c.relkind, c.relrowsecurity, c.relforcerowsecurity,
         c.relacl::text as acl, pg_get_userbyid(c.relowner) as dono
    from pg_class c join pg_namespace n on n.oid = c.relnamespace
   where n.nspname = 'public' and c.relkind in ('r', 'v', 'm', 'p', 'S')
     and c.relname not like 'grid\_%' escape '\'
),
itens as (
  select 'tabela ' || relname as chave,
         concat_ws('|', relkind, relrowsecurity, relforcerowsecurity, acl, dono) as valor
    from tabelas
  union all
  select 'coluna ' || t.relname || '.' || a.attname,
         concat_ws('|', format_type(a.atttypid, a.atttypmod), a.attnotnull,
                   pg_get_expr(d.adbin, d.adrelid), a.attacl::text)
    from tabelas t
    join pg_attribute a on a.attrelid = t.oid and a.attnum > 0 and not a.attisdropped
    left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum
  union all
  select 'restrição ' || t.relname || '.' || k.conname, pg_get_constraintdef(k.oid)
    from tabelas t join pg_constraint k on k.conrelid = t.oid
  union all
  select 'índice ' || t.relname || '.' || i.indexrelid::regclass::text,
         pg_get_indexdef(i.indexrelid)
    from tabelas t join pg_index i on i.indrelid = t.oid
  union all
  select 'gatilho ' || t.relname || '.' || g.tgname, pg_get_triggerdef(g.oid)
    from tabelas t join pg_trigger g on g.tgrelid = t.oid and not g.tgisinternal
  union all
  select 'política ' || p.tablename || '.' || p.policyname,
         concat_ws('|', p.cmd, p.roles::text, p.qual, p.with_check, p.permissive)
    from pg_policies p
   where p.schemaname = 'public' and p.tablename not like 'grid\_%' escape '\'
  union all
  select 'função ' || p.oid::regprocedure::text,
         concat_ws('|', pg_get_functiondef(p.oid), p.proacl::text, pg_get_userbyid(p.proowner))
    from pg_proc p join pg_namespace n on n.oid = p.pronamespace
   where n.nspname = 'public'
     and p.proname not like 'grid\_%' escape '\'
  union all
  -- O que o Grid toca fora do `public`: só uma política em `realtime.messages`
  -- (as do Grid começam por `grid_`). As outras, e a tabela, têm de ficar iguais.
  select 'realtime política ' || p.policyname,
         concat_ws('|', p.cmd, p.roles::text, p.qual, p.with_check, p.permissive)
    from pg_policies p
   where p.schemaname = 'realtime' and p.tablename = 'messages'
     and p.policyname not like 'grid\_%' escape '\'
  union all
  select 'realtime tabela messages',
         concat_ws('|', c.relrowsecurity, c.relforcerowsecurity, c.relacl::text)
    from pg_class c where c.oid = to_regclass('realtime.messages')
  union all
  -- E seis políticas em `storage.objects`, três por balde.
  select 'storage política ' || p.tablename || '.' || p.policyname,
         concat_ws('|', p.cmd, p.roles::text, p.qual, p.with_check, p.permissive)
    from pg_policies p
   where p.schemaname = 'storage' and p.policyname not like 'grid\_%' escape '\'
  union all
  select 'storage tabela ' || c.relname,
         concat_ws('|', c.relrowsecurity, c.relforcerowsecurity, c.relacl::text)
    from pg_class c where c.oid in (to_regclass('storage.objects'), to_regclass('storage.buckets'))
  union all
  select 'storage balde ' || b.id, concat_ws('|', b.name, b.public, b.file_size_limit, b.allowed_mime_types::text)
    from storage.buckets b where b.id not in ('grid-pecas', 'mapas-guia')
)
select chave || ' => ' || md5(coalesce(valor, '')) as linha from itens order by chave;
