-- Os combates que a função `mesa-intencao` de antes do cair e do levantar-se não lê (ADR 0020, "Voltar à função anterior"). Só lê.
-- A versão do instantâneo é o quarto byte, depois de `CGB`: a 6 só existe enquanto alguém se levanta. O combate só com peça que
-- entrou caída não conta: aquela função o lê. Conta também quem caiu do alto e ficou Caído (o `despencou` com `caida`).
select c.id, c.encerrado_em is not null as encerrado
  from public.grid_combate c
 where substring(c.instantaneo from 4 for 1) >= '\x06'::bytea
    or exists (select 1 from public.grid_base b where b.combate_id = c.id and substring(b.instantaneo from 4 for 1) >= '\x06'::bytea)
    or exists (select 1 from public.grid_evento e where e.combate_id = c.id
                and e.evento::text ~ '"tipo"\s*:\s*"(caida|de_pe|levantar)"|"caida"\s*:\s*true|"levantaram"|"sem_lugar"')
 order by c.criado_em
