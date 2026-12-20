-- Desfaz `grid-mesa.sql`: apaga só o que ele criou (tudo com o prefixo `grid_`,
-- mais `anexar_eventos`, `visao_atual` e `eventos_desde`). Nenhum objeto do
-- site atual é tocado. Apaga também os dados do Grid (combates, eventos).
begin;

drop function if exists public.anexar_eventos(uuid, bigint, uuid, uuid, jsonb, text, text, boolean);
drop function if exists public.visao_atual(uuid);
drop function if exists public.eventos_desde(uuid, bigint, integer);
drop function if exists public.grid_carregar(uuid, uuid, uuid);
drop function if exists public.grid_mapa_do_mestre(uuid, uuid, uuid);
drop function if exists public.grid_historico(uuid, bigint);
drop function if exists public.grid_criar_combate(uuid, uuid, uuid, text, text, text);

-- As políticas saem junto com as tabelas.
drop table if exists public.grid_intencao;
drop table if exists public.grid_peca;
drop table if exists public.grid_base;
drop table if exists public.grid_evento;
drop table if exists public.grid_combate;
drop table if exists public.grid_mapa;

drop function if exists public.grid_evento_so_acrescimo();
drop function if exists public.grid_mestre_do_combate(uuid);
drop function if exists public.grid_sou_mestre(uuid);
drop function if exists public.grid_eh_mestre(uuid, uuid);

commit;
