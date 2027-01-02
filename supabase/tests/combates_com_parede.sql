-- Os combates que a função `mesa-intencao` de antes da parede e do teto não lê (ADR 0024). Só lê.
-- O mapa da versão 7 tem teto. A versão do instantâneo é o quarto byte, depois de `CGB`: a 8 só existe enquanto há quem escale.
-- O que foi desfeito conta: o evento continua no histórico.
select c.id, c.encerrado_em is not null as encerrado
  from public.grid_combate c join public.grid_mapa m on m.id = c.mapa_id
 where m.texto ~ '"version"\s*:\s*([7-9]|[1-9][0-9])'
    or substring(c.instantaneo from 4 for 1) >= '\x08'::bytea
    or exists (select 1 from public.grid_base b where b.combate_id = c.id and substring(b.instantaneo from 4 for 1) >= '\x08'::bytea)
    or exists (select 1 from public.grid_evento e where e.combate_id = c.id
                and ((e.evento ->> 'tipo' = 'colocada' and e.evento -> 'corpo' ? 'escalada')
                     or (e.evento ->> 'tipo' = 'peca_devolvida' and e.evento -> 'estado' ? 'escalada')))
 order by c.criado_em
