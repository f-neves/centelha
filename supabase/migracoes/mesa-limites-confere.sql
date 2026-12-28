-- Só leitura: confere `mesa-limites.sql`. Cada linha termina em `t`.
with k as (
  select pg_get_constraintdef(oid) as def, convalidated from pg_constraint
   where conrelid = 'public.mesas'::regclass and conname = 'mesas_limites_criacao_check'
), c as (
  select format_type(atttypid, atttypmod) as tipo, attnotnull, atthasdef, attacl from pg_attribute
   where attrelid = 'public.mesas'::regclass and attname = 'limites_criacao' and not attisdropped
)
select 'a coluna é jsonb, nula e sem padrão' as item, exists (select 1 from c where tipo = 'jsonb' and not attnotnull and not atthasdef) as ok
union all select 'sem concessão só dela', exists (select 1 from c where attacl is null)
union all select 'a restrição', exists (select 1 from k where convalidated and md5(def) = '4bc1b024a212cad049e980a09bd299ba')
union all select 'as políticas de mesas ligadas', (select relrowsecurity from pg_class where oid = 'public.mesas'::regclass)
-- As do site, como em 27/12/2026: lê quem é da mesa, grava quem é Mestre dela. Uma política nova aqui muda quem
-- grava o limite.
union all select 'lê só quem é da mesa', (select count(*) = 1 and bool_and(pg_get_expr(polqual, polrelid) ~ 'mestre_id = .*auth\.uid\(\)' and pg_get_expr(polqual, polrelid) ~ 'OR (public\.)?eh_membro\(id\)')
    from pg_policy where polrelid = 'public.mesas'::regclass and polcmd in ('r', '*'))
union all select 'grava só o Mestre', (select count(*) = 1 and bool_and(pg_get_expr(polqual, polrelid) ~ '^(public\.)?eh_mestre\(id\)$' and polroles = array['authenticated'::regrole::oid])
    from pg_policy where polrelid = 'public.mesas'::regclass and polcmd in ('w', '*'))
order by 1;
