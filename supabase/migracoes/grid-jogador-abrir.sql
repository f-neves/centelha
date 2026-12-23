-- =====================================================================
-- Centelha · O jogador ganha o N ao abrir o combate (ADR 0018, item 11).
--
-- Vem depois de `grid-jogador.sql` e troca uma função só dele,
-- `grid_abrir_do_jogador`: a mesma assinatura e a mesma resposta. Quem é `jogador`
-- da mesa e ainda não tem N ganha o dele ali, e `eu` nulo passa a querer dizer "não
-- é jogador da mesa". Antes, quem abria antes de o Mestre listar os jogadores lia o
-- mesmo nulo do Mestre que só assiste.
--
-- Aplicar `grid-jogador.sql` de novo traz a função antiga: este vem sempre depois.
-- Idempotente, numa transação. O desfazer está em `grid-jogador-abrir-volta.sql`; a
-- conferência, em `grid-jogador-abrir-confere.sql`.
-- =====================================================================

begin;

-- A leitura (ninguém executa direto): `grid_visao_jogador` (o mesmo erro a quem não é
-- da mesa) mais `eu` e `mapa`. É `stable`, e quem a chama numa consulta só recebe tudo
-- da mesma foto do banco: a vista, o mapa e o N.
create or replace function public.grid_leitura_do_jogador(p_combate uuid)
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

revoke execute on function public.grid_leitura_do_jogador(uuid)
  from public, anon, authenticated, service_role;

-- O que o jogador lê ao abrir. Só escreve uma vez por jogador e mesa, e só para quem é
-- `jogador` dela: quem pede é sempre o `auth.uid()`. Por escrever é `volatile`, e cada
-- consulta daqui de dentro vê um momento do banco: a leitura tem de ser uma só.
create or replace function public.grid_abrir_do_jogador(p_combate uuid)
returns jsonb language plpgsql volatile security definer set search_path = '' as $$
begin
  perform public.grid_dar_numeros(c.mesa_id, auth.uid())
     from public.grid_combate c
    where c.id = p_combate and public.grid_eh_jogador(c.mesa_id, auth.uid());
  return public.grid_leitura_do_jogador(p_combate);
end;
$$;

-- O PostgREST guarda se a função é `stable`, e essa ele roda em transação só de leitura.
notify pgrst, 'reload schema';

commit;
