-- Desfaz `grid-guia.sql`. Com um arquivo que seja no balde, dá erro, diz quantos são e não muda nada. Antes, rode
-- `grid-guia-contar.sql`. Esvaziar o balde é decisão à parte, pelo serviço de arquivos: por SQL o Supabase não deixa.
--
-- O balde fica, vazio, privado e sem política: ninguém lê nem envia. Para tirá-lo, apague `mapas-guia` no painel.
-- Em 5 s de espera dá erro e nada muda. Roda antes de `grid-desenhos-volta.sql`.
begin;
set local lock_timeout = '5s';

-- Sem a política, nenhum envio novo entra depois da conta.
drop policy if exists grid_guia_envia on storage.objects;
do $$
declare n bigint;
begin
  select count(*) into n from storage.objects where bucket_id = 'mapas-guia';
  if n > 0 then
    raise exception 'ha_guias: % arquivos no balde', n using errcode = '55000';
  end if;
end $$;

drop policy if exists grid_guia_le on storage.objects;
drop policy if exists grid_guia_apaga on storage.objects;
drop function if exists public.grid_guia_livre(text);
drop function if exists public.grid_cabe_guia(text, jsonb);
drop function if exists public.grid_guia_minha(text);
drop function if exists public.grid_reservar_guia(uuid, uuid, integer);
drop function if exists public.grid_mesa_da_guia(text);
drop table if exists public.grid_guia;

notify pgrst, 'reload schema';

commit;
