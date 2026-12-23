-- Desfaz `grid-balde.sql`: ninguém mais lista, envia nem apaga, e o balde vira privado, então
-- nenhum endereço abre. As imagens ficam guardadas.
--
-- O balde não sai por aqui: o Supabase não deixa apagar arquivo nem balde por SQL. Para
-- tirá-lo, esvazie e apague `grid-pecas` no painel, e só depois confira que ele não existe.
-- Aplicar a migração de novo devolve tudo.
--
-- Roda ANTES de `grid-aviso-encerrar-volta.sql`.
begin;
set local lock_timeout = '5s';

drop policy if exists grid_pecas_le on storage.objects;
drop policy if exists grid_pecas_envia on storage.objects;
drop policy if exists grid_pecas_apaga on storage.objects;
drop function if exists public.grid_imagem_livre(text, text);
drop function if exists public.grid_cabe_imagem(text);
drop function if exists public.grid_imagem_minha(text, text);
drop function if exists public.grid_combate_da_imagem(text);
update storage.buckets set public = false where id = 'grid-pecas';

commit;
