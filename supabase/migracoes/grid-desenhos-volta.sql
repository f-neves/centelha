-- Desfaz `grid-desenhos.sql`. Com um desenho guardado que seja, dá erro, diz quantos são e não muda nada: o texto só
-- existe aqui. Antes, rode `grid-desenhos-contar.sql`. Apagá-los é decisão à parte, num comando à parte.
-- Nenhum combate depende dos desenhos. Em 5 s de espera dá erro e nada muda. Roda antes de `grid-mesa-volta.sql`.
begin;
set local lock_timeout = '5s';

do $$
declare n bigint; m bigint;
begin
  if to_regclass('public.grid_desenho') is not null then
    -- Ninguém guarda um desenho entre a conta e o apagar.
    lock table public.grid_desenho in access exclusive mode;
    select count(*), count(distinct mesa_id) into n, m from public.grid_desenho;
    if n > 0 then
      raise exception 'ha_desenhos: % em % mesas; a volta os apagaria', n, m using errcode = '55000';
    end if;
  end if;
end $$;

drop function if exists public.grid_apagar_desenho(uuid);
drop function if exists public.grid_renomear_desenho(uuid, text);
drop function if exists public.grid_salvar_desenho(uuid, bigint, text);
drop function if exists public.grid_criar_desenho(uuid, uuid, text, text);
drop function if exists public.grid_ler_desenho(uuid);
drop function if exists public.grid_desenhos_da_mesa(uuid);
drop table if exists public.grid_desenho;

notify pgrst, 'reload schema';

commit;
