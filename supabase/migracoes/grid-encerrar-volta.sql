-- Desfaz `grid-encerrar.sql`: apaga o encerrar e o reabrir e devolve as três funções de
-- `grid-combates.sql`. O combate encerrado volta a aceitar gravação e a contar no teto; a
-- data em `encerrado_em` fica, e aplicar o `grid-encerrar.sql` de novo o encerra outra vez.
--
-- Roda ANTES de `grid-combates-volta.sql`.
begin;

drop trigger if exists grid_anotacao_encerrado on public.grid_anotacao;
drop trigger if exists grid_aparencia_encerrado on public.grid_aparencia;
drop trigger if exists grid_combate_encerrado on public.grid_combate;
drop function if exists public.grid_so_no_aberto();
drop function if exists public.grid_recusa_encerrado();
drop function if exists public.grid_encerrar_combate(uuid, boolean);

create or replace function public.grid_combates_da_mesa(p_mesa uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.mesa_membros m
                  where m.mesa_id = p_mesa and m.user_id = auth.uid()
                    and m.papel in ('mestre', 'jogador')) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object('id', s.combate_id, 'nome', s.nome, 'desde', s.mostrado_em)
                     order by s.mostrado_em desc, s.combate_id)
      from public.grid_combate_mostrado s where s.mesa_id = p_mesa), '[]'::jsonb);
end;
$$;

create or replace function public.grid_mostrar_combate(p_combate uuid, p_nome text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare r jsonb;
begin
  if not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if p_nome is null then
    delete from public.grid_combate_mostrado where combate_id = p_combate;
    return null;
  end if;
  insert into public.grid_combate_mostrado as s (combate_id, mesa_id, nome)
  select c.id, c.mesa_id, p_nome from public.grid_combate c where c.id = p_combate
  on conflict (combate_id) do update set nome = excluded.nome
  returning jsonb_build_object('nome', s.nome, 'desde', s.mostrado_em) into r;
  return r;
end;
$$;

create or replace function public.grid_teto_da_mesa()
returns trigger language plpgsql security definer set search_path = '' as $$
declare m uuid; n bigint;
begin
  for m in select distinct x.mesa_id from novas x order by 1 loop
    perform pg_advisory_xact_lock(hashtextextended(tg_table_name || ':' || m::text, 0));
    if tg_table_name = 'grid_mapa' then
      select count(*) into n from public.grid_mapa where mesa_id = m;
    else
      select count(*) into n from public.grid_combate where mesa_id = m;
    end if;
    if n > tg_argv[0]::bigint then
      raise exception '%', tg_argv[1] using errcode = tg_argv[2];
    end if;
  end loop;
  return null;
end;
$$;

alter table public.grid_combate_mostrado drop column if exists encerrado;

notify pgrst, 'reload schema';

commit;
