-- Os combates que a função `mesa-intencao` de antes dos objetos não lê (ADR 0019, "Voltar à função anterior"). Só lê.
-- A versão do instantâneo é o quarto byte, depois de `CGB`.
select c.id, c.encerrado_em is not null as encerrado
  from public.grid_combate c
  join public.grid_mapa m on m.id = c.mapa_id
 where m.texto ~ '"version"\s*:\s*([6-9]|[1-9][0-9])'
    or substring(c.instantaneo from 4 for 1) >= '\x05'::bytea
    or exists (select 1 from public.grid_base b where b.combate_id = c.id and substring(b.instantaneo from 4 for 1) >= '\x05'::bytea)
    or exists (select 1 from public.grid_evento e where e.combate_id = c.id and e.evento ->> 'tipo' in ('objeto', 'objeto_golpeado'))
    or exists (select 1 from public.grid_vista v where v.combate_id = c.id and v.vista like '%"objetos":[%')
 order by c.criado_em
