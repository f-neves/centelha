-- Só leitura, só contagens: o que a volta de `grid-desenhos.sql` apagaria. Ela só roda com zero desenhos.
select 'desenhos' as item, count(*) as n from public.grid_desenho
union all select 'mesas com desenho', count(distinct mesa_id) from public.grid_desenho
union all select 'desenhos na mesa mais cheia (até 50)', coalesce(max(c.n), 0)
  from (select count(*) as n from public.grid_desenho group by mesa_id) c
union all select 'desenhos já salvos de novo', count(*) from public.grid_desenho where versao > 1
union all select 'bytes de texto', coalesce(sum(octet_length(texto)), 0)::bigint from public.grid_desenho;
