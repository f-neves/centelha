-- Desfaz `grid-jogador.sql`: apaga o que ele criou, com os números dos jogadores e
-- o registro de quem jogou. ATENÇÃO: aplicar de novo depois dá números novos, e a
-- peça que já tem dono pode passar a ser de outra pessoa. Nenhum objeto do site
-- nem das outras migrações do Grid é tocado.
--
-- Roda ANTES de `grid-mapa-jogadores-volta.sql` e de `grid-vista-volta.sql`.
begin;

drop function if exists public.grid_abrir_do_jogador(uuid);
drop function if exists public.grid_jogadores_da_mesa(uuid);
drop function if exists public.grid_anexar_do_jogador(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text);
drop function if exists public.grid_carregar_jogador(uuid, uuid, uuid, boolean);
drop function if exists public.grid_jogada_feita(uuid, uuid, uuid);
drop function if exists public.grid_contar_pedido(uuid, uuid);
drop function if exists public.grid_dar_numeros(uuid, uuid);
drop function if exists public.grid_eh_jogador(uuid, uuid);

drop table if exists public.grid_jogada;
drop table if exists public.grid_jogador;

commit;
