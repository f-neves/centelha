-- Só leitura, só contagens: o que há no balde `mapas-guia` e o que sobrou de mesa apagada. Limpar é decisão à parte.
with arquivos as (
  select o.name, left(o.name, 36) as mesa, coalesce((o.metadata->>'size')::bigint, 0) as bytes,
         not exists (select 1 from public.mesas m where m.id::text = left(o.name, 36)) as sem_mesa,
         exists (select 1 from public.grid_desenho d
                  where d.mesa_id::text = left(o.name, 36) and strpos(d.texto, substr(o.name, 38, 36)) > 0) as em_uso
    from storage.objects o where o.bucket_id = 'mapas-guia')
select 'arquivos' as item, count(*) as n from arquivos
union all select 'bytes', coalesce(sum(bytes), 0)::bigint from arquivos
union all select 'arquivos na mesa mais cheia (até 20)', coalesce(max(c.n), 0) from (select count(*) as n from arquivos group by mesa) c
union all select 'arquivos que nenhum desenho usa, com a mesa de pé', count(*) from arquivos where not em_uso and not sem_mesa
union all select 'arquivos de mesa apagada', count(*) from arquivos where sem_mesa
union all select 'bytes de mesa apagada', coalesce(sum(bytes), 0)::bigint from arquivos where sem_mesa
union all select 'lugares sem arquivo', count(*) from public.grid_guia g
  where not exists (select 1 from arquivos a where a.name = g.mesa_id || '/' || g.arquivo || '.webp')
union all select 'arquivos sem lugar (tem de ser 0)', count(*) from arquivos a
  where not exists (select 1 from public.grid_guia g where a.name = g.mesa_id || '/' || g.arquivo || '.webp')
union all select 'bytes de todos os baldes', coalesce(sum((o.metadata->>'size')::bigint), 0)::bigint from storage.objects o;
