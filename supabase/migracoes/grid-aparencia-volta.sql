-- Desfaz `grid-aparencia.sql`: apaga o que ele criou e devolve os dois pontos de
-- extensão de `grid-vista.sql` ao que eram ("nenhuma aparência": `[]` e nenhuma
-- mudança). Nenhum objeto do site é tocado. Apaga também as escolhas e o que os
-- jogadores viam de nome e arte.
--
-- Roda ANTES de `grid-vista-volta.sql`.
begin;

drop trigger if exists grid_evento_nova_peca on public.grid_evento;
drop function if exists public.grid_evento_nova_peca();

drop function if exists public.grid_aparencias_do_mestre(uuid);
drop function if exists public.grid_definir_aparencia(uuid, uuid, bigint, bigint, text, text, text, text);
drop function if exists public.grid_chave_do_mestre(uuid, uuid);

drop table if exists public.grid_vista_peca;
drop table if exists public.grid_aparencia;

-- Os pontos de extensão voltam ao de `grid-vista.sql`.
create or replace function public.grid_aparencias_atuais(p_combate uuid, p_audiencia text)
returns jsonb language sql stable security definer set search_path = '' as
$b$ select '[]'::jsonb $b$;
create or replace function public.grid_atualizar_aparencias(
  p_combate uuid, p_audiencia text, p_vista text)
returns boolean language sql security definer set search_path = '' as
$b$ select false $b$;

commit;
