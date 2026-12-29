-- Os combates que a função `mesa-intencao` de antes dos objetos não lê (ADR 0019, "Voltar à função anterior"). Só lê.
-- A versão do instantâneo é o quarto byte, depois de `CGB`.
select c.id, c.encerrado_em is not null as encerrado
  from public.grid_combate c
  join public.grid_mapa m on m.id = c.mapa_id
 where (m.texto::jsonb ->> 'version')::int >= 6
    or get_byte(c.instantaneo, 3) >= 5
    or exists (select 1 from public.grid_base b where b.combate_id = c.id and get_byte(b.instantaneo, 3) >= 5)
    or exists (select 1 from public.grid_evento e where e.combate_id = c.id and e.evento ->> 'tipo' = 'objeto')
    or exists (select 1 from public.grid_vista v where v.combate_id = c.id and v.vista like '%"objetos":[%')
 order by c.criado_em
