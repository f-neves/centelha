-- Desfaz `grid-vista.sql`: apaga só o que ele criou (o prefixo `grid_`, e a
-- política `grid_ouvir_combate_jogadores` de `realtime.messages`). Nenhum objeto
-- do site atual e nenhuma outra política do Realtime é tocada. Apaga também os
-- dados da vista (a chave, a vista e os lotes).
--
-- Roda ANTES de `grid-mesa-volta.sql` (as tabelas daqui apontam para
-- `grid_combate`). Se `grid-aparencia.sql` entrou, o desfazer dela roda antes.
begin;

drop policy if exists grid_ouvir_combate_jogadores on realtime.messages;

drop function if exists public.grid_anexar_com_vista(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text);
drop function if exists public.grid_carregar_vista(uuid, uuid, uuid);
drop function if exists public.grid_lotes_desde(uuid, bigint, bigint, integer);
drop function if exists public.grid_visao_jogador(uuid);

drop trigger if exists grid_combate_nasce on public.grid_combate;
drop function if exists public.grid_combate_nasce();

drop table if exists public.grid_lote;
drop table if exists public.grid_vista;
drop table if exists public.grid_chave;

drop function if exists public.grid_ouve_topico(text);
drop function if exists public.grid_membro_do_combate(uuid);
drop function if exists public.grid_atualizar_aparencias(uuid, text, text);
drop function if exists public.grid_aparencias_atuais(uuid, text);

commit;
