-- Desfaz `grid-mapa-jogadores.sql`: apaga o que ele criou. O mapa dos jogadores sai
-- do mapa do combate, que fica: aplicar de novo o refaz na próxima intenção. Nenhum
-- objeto do site nem das outras migrações do Grid é tocado.
--
-- Roda DEPOIS de `grid-jogador-volta.sql` e ANTES de `grid-vista-volta.sql`.
begin;

drop function if exists public.grid_lotes_do_jogador(uuid, bigint, bigint, bigint, integer);
drop function if exists public.grid_anexar_com_mapa(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text);
drop function if exists public.grid_carregar_com_mapa(uuid, uuid, uuid);
drop function if exists public.grid_abrir_combate(uuid, uuid, uuid, text, text, text, text, text, text);
drop function if exists public.grid_mapa_de_agora(uuid);

drop table if exists public.grid_mapa_jogadores;

commit;
