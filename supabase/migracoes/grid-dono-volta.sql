-- Desfaz `grid-dono.sql`: a peça volta a entrar com qualquer dono. Nada gravado muda.
--
-- Roda ANTES de `grid-jogador-volta.sql`.
begin;

drop trigger if exists grid_evento_confere_dono on public.grid_evento;
drop function if exists public.grid_confere_dono();

commit;
