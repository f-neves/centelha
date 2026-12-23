-- Desfaz `grid-aviso-encerrar.sql`: as cinco funções voltam ao que eram, e o encerrar não
-- avisa ninguém. Nada gravado muda.
--
-- Roda ANTES de `grid-encerrar-volta.sql`.
begin;

create or replace function public.grid_encerrar_combate(p_combate uuid, p_encerrar boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; quando timestamptz;
begin
  if not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if p_encerrar is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, encerrado_em into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if p_encerrar = (c.encerrado_em is not null) then
    return jsonb_build_object('encerrado_em', c.encerrado_em);
  end if;

  if p_encerrar then quando := now(); end if;
  update public.grid_combate set encerrado_em = quando where id = p_combate;
  update public.grid_combate_mostrado set encerrado = p_encerrar where combate_id = p_combate;
  if not p_encerrar then
    perform public.grid_confere_teto_dos_combates(c.mesa_id, 'PT413');
  end if;
  return jsonb_build_object('encerrado_em', quando);
end;
$$;

create or replace function public.grid_leitura_do_jogador(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  return public.grid_visao_jogador(p_combate) || jsonb_build_object(
    'mapa', public.grid_mapa_de_agora(p_combate), 'eu', (
    select j.n from public.grid_jogador j
      join public.grid_combate c on c.mesa_id = j.mesa_id
     where c.id = p_combate and j.usuario = auth.uid()
       and public.grid_eh_jogador(c.mesa_id, auth.uid())));
end;
$$;

create or replace function public.grid_lotes_do_jogador(
  p_combate uuid, p_aseq bigint, p_nseq bigint default null, p_mseq bigint default null,
  p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare r jsonb; mapa jsonb;
begin
  r := public.grid_lotes_desde(p_combate, p_aseq, p_nseq, p_limite);
  mapa := public.grid_mapa_de_agora(p_combate);
  return r || jsonb_build_object('mseq', mapa->'m',
    'mapa', case when (mapa->>'m')::bigint is distinct from p_mseq then mapa end);
end;
$$;

create or replace function public.grid_visao_atual(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare c record;
begin
  select * into c from public.grid_combate where id = p_combate;
  if not found or not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  return jsonb_build_object(
    'combate', jsonb_build_object(
      'id', c.id, 'mesa', c.mesa_id, 'mapa', c.mapa_id,
      'sistema', c.sistema, 'seq', c.seq),
    'hash', c.hash,
    'instantaneo', translate(encode(c.instantaneo, 'base64'), E'\n', '')
  );
end;
$$;

create or replace function public.grid_eventos_com_avisos(
  p_combate uuid, p_seq bigint, p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare r jsonb;
begin
  r := public.grid_eventos_desde(p_combate, p_seq, p_limite);
  return r || jsonb_build_object('avisos', public.grid_avisos(
    p_combate, auth.uid(), coalesce(p_seq, 0) + 1, (r->>'ate')::bigint));
end;
$$;

drop function if exists public.grid_esta_encerrado(uuid);

commit;
