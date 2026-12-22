-- Desfaz `grid-jogador-abrir.sql`: devolve a `grid_abrir_do_jogador` de
-- `grid-jogador.sql`, que só lê, e apaga a leitura separada. Os números já dados ficam.
--
-- Roda ANTES de `grid-jogador-volta.sql`.
begin;

create or replace function public.grid_abrir_do_jogador(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  return public.grid_visao_jogador(p_combate) || jsonb_build_object(
    'mapa', public.grid_mapa_de_agora(p_combate), 'eu', (
    select j.n from public.grid_jogador j
      join public.grid_combate c on c.mesa_id = j.mesa_id
     where c.id = p_combate and j.usuario = auth.uid()
       and public.grid_eh_jogador(c.mesa_id, auth.uid())));
end;
$$;

drop function if exists public.grid_leitura_do_jogador(uuid);

notify pgrst, 'reload schema';

commit;
