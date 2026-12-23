-- Desfaz `grid-combates.sql`: apaga as listas, o que o Mestre mostrou (os nomes) e o
-- teto por mesa. Os mapas e os combates ficam.
--
-- Roda depois de `grid-encerrar-volta.sql` e ANTES de todos os outros `*-volta.sql`.
begin;

drop trigger if exists grid_combate_teto on public.grid_combate;
drop trigger if exists grid_mapa_teto on public.grid_mapa;
drop function if exists public.grid_teto_da_mesa();

drop function if exists public.grid_mostrar_combate(uuid, text);
drop function if exists public.grid_combates_do_mestre(uuid);
drop function if exists public.grid_combates_da_mesa(uuid);

drop table if exists public.grid_combate_mostrado;

notify pgrst, 'reload schema';

commit;
