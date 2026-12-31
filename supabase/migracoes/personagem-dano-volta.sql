-- Desfaz `personagem-dano.sql`. APAGA o dano marcado em todos os personagens, sem volta: para guardá-lo, copie a tabela antes.
-- Desligue antes a `MESA_VIDA`: com ela ligada e sem a tabela, a função recusa pôr peça pela ficha.
-- Espera quem grava em `personagens`; em 5 s dá erro e nada muda.
begin;
set local lock_timeout = '5s';
drop function if exists public.personagem_dano_na_mesa(uuid, uuid);
drop table if exists public.personagem_dano;
drop function if exists public.personagem_dano_carimbo();
notify pgrst, 'reload schema';
commit;
