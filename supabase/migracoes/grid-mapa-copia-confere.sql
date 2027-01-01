-- Confere `grid-mapa-copia.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser verdadeiro em todas.
with
-- `quem` é quem executa, além do dono. O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o
-- `rodar.sh` acusa).
funcoes(assinatura, quem, corpo) as (values
  ('public.grid_teto_dos_mapas()', '', 'bd41aa8685483b943f8110fc58e0b5af'),
  ('public.grid_guardar_mapa(uuid,text,text)', 'authenticated', '53b7be21fca88908039173cd8eab01ca'))
select 'função ' || f.assinatura || ': ' || case f.quem when '' then 'ninguém executa direto' else 'só ' || f.quem || ' executa' end as item,
       to_regprocedure(f.assinatura) is not null and coalesce((
         select string_agg(a.grantee::regrole::text, ',')
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner), '') = f.quem as ok
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio, security definer',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""'] and p.provolatile = 'v'
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'gatilho grid_mapa_teto: ligado, e é o do teto novo',
       exists (select 1 from pg_trigger g where g.tgrelid = to_regclass('public.grid_mapa') and g.tgname = 'grid_mapa_teto'
                 and g.tgenabled = 'O' and pg_get_triggerdef(g.oid) like
                 '%AFTER INSERT ON public.grid_mapa REFERENCING NEW TABLE AS novas FOR EACH STATEMENT EXECUTE FUNCTION %grid_teto_dos_mapas()')
order by 1;
