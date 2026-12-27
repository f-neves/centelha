-- Desfaz `grid-pedido.sql`: os pedidos se perdem, abertos e fechados. As ações já declaradas ficam: são
-- eventos do combate, com a linha delas em `grid_jogada`. Nenhum objeto do site é tocado.
--
-- Tire antes a função `mesa-intencao` que tem `pedir` e `confirmar`: sem isto, as duas dão 500. Voltar a função
-- só vale sem nenhuma ação `outra` gravada (o `LEIA-ME.md` dela traz a contagem). Roda antes das outras voltas.
begin;

-- Tirar o gatilho espera quem lê ou grava nas duas tabelas. Em 5 s dá erro e nada muda: rode de novo.
set local lock_timeout = '5s';

drop trigger if exists grid_combate_cancela_pedidos on public.grid_combate;
drop trigger if exists grid_evento_cancela_pedido on public.grid_evento;
drop function if exists public.grid_pedidos(uuid);
drop function if exists public.grid_cancelar_pedido(uuid, uuid);
drop function if exists public.grid_responder_pedido(uuid, uuid, text, integer, integer[], text);
drop function if exists public.grid_carregar_pedir(uuid, uuid, uuid, bigint);
drop function if exists public.grid_gravar_pedido(uuid, uuid, uuid, bigint, bigint, integer, integer, text);
drop function if exists public.grid_carregar_confirmar(uuid, uuid, uuid, integer, boolean);
drop function if exists public.grid_anexar_do_pedido(uuid, bigint, uuid, uuid, integer, jsonb, text, text, boolean, text, text, text, text);
drop function if exists public.grid_pedido_ao_encerrar();
drop function if exists public.grid_pedido_ao_por();
do $$ begin
  -- O tipo do parâmetro é a tabela: sem ela, nem o nome da função se escreve.
  if to_regclass('public.grid_pedido') is not null then
    drop function if exists public.grid_pedido_lido(public.grid_pedido, boolean, jsonb);
  end if;
end $$;
drop function if exists public.grid_pecas_da_vista(uuid);
drop function if exists public.grid_peca_do_jogador(jsonb, bigint, bigint);
drop table if exists public.grid_pedido;
drop function if exists public.grid_regua_do_pedido(integer[]);
drop function if exists public.grid_texto_do_pedido(text);
drop function if exists public.grid_texto_diz_algo(text);

notify pgrst, 'reload schema';

commit;
