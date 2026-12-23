-- =====================================================================
-- Centelha · Quem está com o combate aberto fica sabendo que ele encerrou ou reabriu.
--
-- Vem depois de `grid-encerrar.sql` e troca cinco funções, com as mesmas assinaturas:
--   * `grid_encerrar_combate` manda o evento `combate` ao canal dos jogadores, que o
--     Mestre também ouve: `{"e", "a", "n"}`, se encerrou, o último lote e o `nseq`, que
--     anda junto. Dois avisos fora de ordem: vale o de `n` maior;
--   * as leituras das duas telas ganham `encerrado`, verdadeiro ou falso, para quem abriu
--     depois ou perdeu a mensagem: o canal avisa, e quem diz é o banco.
--
-- Encerrar e gravar um lance travam a mesma linha do combate: todo lote até `a` entrou
-- antes, e nenhum entra depois, até reabrir. A tela que está atrás de `a` busca o que falta.
-- A mensagem não leva nome, hora nem quem encerrou, e só a recebe quem é da mesa, que já
-- pode abrir o combate.
--
-- Aplicar de novo `grid-mesa.sql`, `grid-anotacao.sql`, `grid-mapa-jogadores.sql`,
-- `grid-jogador-abrir.sql` ou `grid-encerrar.sql` traz a função antiga: este vem sempre
-- depois. Idempotente, numa transação. O desfazer está em `grid-aviso-encerrar-volta.sql`;
-- a conferência, em `grid-aviso-encerrar-confere.sql`.
-- =====================================================================

begin;

-- Só para as leituras daqui, que já conferiram quem pede.
create or replace function public.grid_esta_encerrado(p_combate uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select encerrado_em is not null from public.grid_combate where id = p_combate
$$;
revoke execute on function public.grid_esta_encerrado(uuid)
  from public, anon, authenticated, service_role;

-- ------------------------------------------------------------ o aviso

create or replace function public.grid_encerrar_combate(p_combate uuid, p_encerrar boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; v record; quando timestamptz;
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

  update public.grid_vista set nseq = nseq + 1
   where combate_id = p_combate and audiencia = 'jogadores'
  returning aseq, nseq into v;
  perform realtime.send(jsonb_build_object('e', p_encerrar, 'a', v.aseq, 'n', v.nseq), 'combate',
                        'combate:' || p_combate::text || ':jogadores', true);
  return jsonb_build_object('encerrado_em', quando);
end;
$$;

-- ------------------------------------------------------- o que o jogador lê

create or replace function public.grid_leitura_do_jogador(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  return public.grid_visao_jogador(p_combate) || jsonb_build_object(
    'encerrado', public.grid_esta_encerrado(p_combate),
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
  return r || jsonb_build_object('encerrado', public.grid_esta_encerrado(p_combate), 'mseq', mapa->'m',
    'mapa', case when (mapa->>'m')::bigint is distinct from p_mseq then mapa end);
end;
$$;

-- -------------------------------------------------------- o que o Mestre lê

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
    'encerrado', c.encerrado_em is not null,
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
  return r || jsonb_build_object('encerrado', public.grid_esta_encerrado(p_combate), 'avisos', public.grid_avisos(
    p_combate, auth.uid(), coalesce(p_seq, 0) + 1, (r->>'ate')::bigint));
end;
$$;

commit;
