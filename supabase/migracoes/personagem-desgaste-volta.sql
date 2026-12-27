-- Desfaz `personagem-desgaste.sql`. APAGA o Desgaste marcado de todos os personagens. A página sem a tabela abre
-- sem as marcas. Espera quem grava em `personagens`; em 5 s dá erro e nada muda.
begin;
set local lock_timeout = '5s';
drop table if exists public.personagem_desgaste;
drop function if exists public.personagem_desgaste_carimbo();
notify pgrst, 'reload schema';
commit;
