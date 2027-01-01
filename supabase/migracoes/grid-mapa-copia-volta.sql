-- Desfaz `grid-mapa-copia.sql`: o teto volta a 50 mapas por mesa, sem soma, e a função sai. Nenhum mapa se apaga: a mesa
-- com mais de 50 fica com todos e só não grava outro. A página que já chama a função passa a receber o erro da que não
-- existe. Roda antes de `grid-combates-volta.sql`. Em 5 s de espera dá erro e nada muda.
begin;
set local lock_timeout = '5s';

drop function if exists public.grid_guardar_mapa(uuid, text, text);

-- O gatilho de `grid-combates.sql`.
drop trigger if exists grid_mapa_teto on public.grid_mapa;
create trigger grid_mapa_teto
  after insert on public.grid_mapa referencing new table as novas
  for each statement execute function public.grid_teto_da_mesa('50', 'mapas_demais', 'PT413');
drop function if exists public.grid_teto_dos_mapas();

notify pgrst, 'reload schema';

commit;
