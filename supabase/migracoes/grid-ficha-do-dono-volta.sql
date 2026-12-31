-- Desfaz `grid-ficha-do-dono.sql`: as duas funções saem, e nenhum dado se perde. A página que já pede a ficha
-- passa a receber o erro da função que não existe. Roda antes de `grid-pedido-volta.sql`.
begin;

drop function if exists public.grid_ficha_da_peca(uuid, bigint);
drop function if exists public.grid_numero_do_motor(bytea, bigint);

notify pgrst, 'reload schema';

commit;
