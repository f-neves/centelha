-- Desfaz `grid-evento-v2.sql`: volta o CHECK de `grid_evento` ao de
-- `grid-mesa.sql` (só a versão 1). Linhas com versão 2 já gravadas não são
-- conferidas de novo (`not valid`): valem as novas.
begin;
alter table public.grid_evento drop constraint if exists grid_evento_forma;
alter table public.grid_evento add constraint grid_evento_check check (
  coalesce(jsonb_typeof(evento) = 'object', false)
  and coalesce(jsonb_typeof(evento->'v') = 'number' and evento->>'v' = '1', false)
  and coalesce(jsonb_typeof(evento->'seq') = 'number' and evento->>'seq' = seq::text, false)
  and octet_length(evento::text) <= 1048576
) not valid;
commit;
