-- Desfaz `grid-canal-do-mestre.sql`. Nenhum dado se perde: a tela do Mestre volta a conferir a cada 30 s o que o canal dos
-- jogadores não avisa. Em 5 s de espera dá erro e nada muda. Roda antes de `grid-vista-volta.sql`.
begin;
set local lock_timeout = '5s';

drop trigger if exists grid_combate_avisa_mestre on public.grid_combate;
drop policy if exists grid_ouvir_combate_mestre on realtime.messages;
drop function if exists public.grid_avisa_mestre();
drop function if exists public.grid_ouve_topico_mestre(text);

notify pgrst, 'reload schema';

commit;
