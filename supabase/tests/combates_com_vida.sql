-- Os combates que a função `mesa-intencao` de antes da Vida e das condições não lê (ADR 0021, "A volta à função anterior"). Só lê.
-- A versão do instantâneo é o quarto byte, depois de `CGB`: a 7 só existe enquanto há Vida, condição ou a Vida dos inimigos à vista.
-- O que foi desfeito conta: o evento continua no histórico.
select c.id, c.encerrado_em is not null as encerrado
  from public.grid_combate c
 where substring(c.instantaneo from 4 for 1) >= '\x07'::bytea
    or exists (select 1 from public.grid_base b where b.combate_id = c.id and substring(b.instantaneo from 4 for 1) >= '\x07'::bytea)
    or exists (select 1 from public.grid_evento e where e.combate_id = c.id
                and (e.evento ->> 'tipo' in ('vida', 'nao_desmaia', 'condicao', 'vida_dos_inimigos')
                     or (e.evento ->> 'tipo' = 'colocada' and e.evento -> 'corpo' ? 'vida')
                     or (e.evento ->> 'tipo' = 'peca_devolvida' and e.evento -> 'estado' ?| array['vida', 'nao_desmaia', 'condicoes'])))
 order by c.criado_em
