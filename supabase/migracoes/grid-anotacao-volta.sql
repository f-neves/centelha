-- Desfaz `grid-anotacao.sql`: apaga o que ele criou, com as anotações. Nenhum
-- objeto do site nem das outras migrações do Grid é tocado.
--
-- Roda ANTES de `grid-vista-volta.sql`.
begin;

drop function if exists public.grid_eventos_com_avisos(uuid, bigint, integer);
drop function if exists public.grid_anotacoes_do_mestre(uuid);
drop function if exists public.grid_avisos(uuid, uuid, bigint, bigint);
drop function if exists public.grid_definir_anotacao(uuid, uuid, bigint, text);

drop trigger if exists grid_evento_tira_anotacao on public.grid_evento;
drop function if exists public.grid_evento_tira_anotacao();

drop table if exists public.grid_anotacao;

commit;
