-- Desfaz `grid-orfas.sql`. Antes, desligue `MESA_VARREDURA` na função `mesa-intencao`: ligada, ela
-- só registraria a falha a cada combate novo. O que a varredura já apagou não volta.
--
-- Roda ANTES de `grid-balde-volta.sql`.
begin;
drop function if exists public.grid_imagens_orfas(integer);
commit;

notify pgrst, 'reload schema';
