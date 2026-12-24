-- Desfaz `grid-peca-origem.sql`: devolve ao Mestre a gravação de `grid_peca` inteira e apaga a
-- origem e os números das peças. A linha, com o nome, a ficha e a criatura, fica. Nenhum objeto
-- do site é tocado.
--
-- Tire antes a função `mesa-intencao` que usa `?acao=por_peca`. Roda antes das outras voltas.
begin;

-- Trocar a tabela espera quem a lê ou grava, e quem chega depois fica na fila atrás desta. Em 5 s
-- dá erro e nada é aplicado: rode de novo.
set local lock_timeout = '5s';

drop function if exists public.grid_pecas_do_mestre(uuid);
drop function if exists public.grid_anexar_peca(uuid, bigint, uuid, uuid, jsonb, text, text, boolean,
  text, text, text, text, text, text, uuid, text, jsonb);
drop function if exists public.grid_carregar_para_por(uuid, uuid, uuid, uuid);
drop function if exists public.grid_peca_da_intencao(uuid, bigint, bigint);
drop function if exists public.grid_peca_em_json(public.grid_peca);

drop trigger if exists grid_evento_tira_origem on public.grid_evento;
drop function if exists public.grid_evento_tira_origem();

alter table public.grid_peca drop constraint if exists grid_peca_origem_chk;
alter table public.grid_peca
  drop column if exists origem, drop column if exists numeros, drop column if exists seq;

revoke insert (combate_id, peca, nome, ilustracao, enquadramento), update (nome, ilustracao, enquadramento)
  on public.grid_peca from authenticated;
grant insert, update on public.grid_peca to authenticated;

notify pgrst, 'reload schema';

commit;
