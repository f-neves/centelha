-- =====================================================================
-- Centelha · O jogador na mesa do Grid: o número dele e o caminho da intenção
-- (ADR 0017 e ADR 0018, item 11).
--
-- SÓ ACRÉSCIMOS e prefixo `grid_`. Vem depois de `grid-mapa-jogadores.sql`. Nada do site é
-- tocado (`mesa_membros` só é lida) e nenhuma função das migrações anteriores é
-- trocada: as novas chamam `grid_carregar_com_mapa`, `grid_anexar_com_mapa` e
-- `grid_visao_jogador` por dentro. O caminho do Mestre é o mesmo de antes.
-- Idempotente, numa transação. O desfazer está em `grid-jogador-volta.sql`; a
-- conferência, em `grid-jogador-confere.sql`.
--
--   grid_jogador   por mesa: o N de cada jogador (o `jogador:N` do motor), dado
--                  pelo banco e NUNCA reaproveitado: a linha fica quando a pessoa
--                  sai da mesa ou apaga a conta, e só some com a mesa. Quem volta
--                  tem o mesmo N. Leva também o limite de pedidos.
--   grid_jogada    por combate: a intenção que veio de um jogador, com os `seq`
--                  dos eventos dela. A coluna `grid_evento.autor` leva o Mestre do
--                  combate (a gravação é a dele); quem jogou de verdade está aqui.
--
-- Ninguém lê as duas direto, nem o servidor: só as funções abaixo.
-- =====================================================================

begin;

-- ---------------------------------------------------------------- tabelas

create table if not exists public.grid_jogador (
  mesa_id   uuid   not null references public.mesas(id) on delete cascade,
  -- De 1 em diante, dentro do `u32` do motor.
  n         bigint not null check (n between 1 and 4294967295),
  -- Sem chave para `auth.users`: a conta apagada não pode soltar o N.
  usuario   uuid   not null,
  criado_em timestamptz not null default now(),
  -- O limite de pedidos: o que sobra, e quando foi contado.
  fichas    double precision not null default 10 check (fichas between 0 and 10),
  fichas_em timestamptz not null default now(),
  primary key (mesa_id, n),
  unique (mesa_id, usuario)
);

create table if not exists public.grid_jogada (
  combate_id uuid   not null,
  -- O identificador da intenção, o mesmo de `grid_intencao`.
  id         uuid   not null,
  seq_de     bigint not null check (seq_de >= 1),
  seq_ate    bigint not null check (seq_ate >= seq_de),
  n          bigint not null check (n between 1 and 4294967295),
  usuario    uuid   not null,
  primary key (combate_id, id),
  unique (combate_id, seq_de),
  foreign key (combate_id, id)
    references public.grid_intencao (combate_id, id) on delete cascade
);

alter table public.grid_jogador enable row level security;
alter table public.grid_jogada  enable row level security;
revoke all on table public.grid_jogador, public.grid_jogada
  from public, anon, authenticated, service_role;

-- ------------------------------------- por dentro (ninguém executa direto)

create or replace function public.grid_eh_jogador(p_mesa uuid, p_usuario uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (
    select 1 from public.mesa_membros m
     where m.mesa_id = p_mesa and m.user_id = p_usuario and m.papel = 'jogador'
  );
$$;

-- Dá o N a quem é `jogador` da mesa e ainda não tem, por ordem de entrada: a
-- todos, ou só a `p_usuario`. O N novo é o maior da mesa mais 1 (nenhuma linha se
-- apaga, então ele nunca volta), com uma trava por mesa para dois pedidos juntos.
create or replace function public.grid_dar_numeros(p_mesa uuid, p_usuario uuid)
returns void language plpgsql security definer set search_path = '' as $$
begin
  if not exists (
    select 1 from public.mesa_membros m
     where m.mesa_id = p_mesa and m.papel = 'jogador'
       and (p_usuario is null or m.user_id = p_usuario)
       and not exists (select 1 from public.grid_jogador j
                        where j.mesa_id = p_mesa and j.usuario = m.user_id)) then
    return;
  end if;
  perform pg_advisory_xact_lock(hashtextextended('grid_jogador:' || p_mesa::text, 0));
  -- Depois da trava: o que o outro pedido gravou já se vê.
  insert into public.grid_jogador (mesa_id, n, usuario)
  select p_mesa,
         (select coalesce(max(j.n), 0) from public.grid_jogador j where j.mesa_id = p_mesa)
           + row_number() over (order by m.entrou_em, m.user_id),
         m.user_id
    from public.mesa_membros m
   where m.mesa_id = p_mesa and m.papel = 'jogador'
     and (p_usuario is null or m.user_id = p_usuario)
     and not exists (select 1 from public.grid_jogador j
                      where j.mesa_id = p_mesa and j.usuario = m.user_id);
end;
$$;

-- Conta um pedido do jogador: até 10 de uma vez, e voltam 2 por segundo (números
-- ainda sem medida). Falso quando passou do limite, sem gravar nada.
create or replace function public.grid_contar_pedido(p_mesa uuid, p_usuario uuid)
returns boolean language plpgsql security definer set search_path = '' as $$
declare j record; agora timestamptz; tem double precision;
begin
  select * into j from public.grid_jogador
   where mesa_id = p_mesa and usuario = p_usuario for update;
  if not found then return false; end if;
  agora := clock_timestamp();
  tem := least(10, j.fichas + 2 * greatest(0, extract(epoch from agora - j.fichas_em)));
  if tem < 1 then return false; end if;
  update public.grid_jogador set fichas = tem - 1, fichas_em = agora
   where mesa_id = p_mesa and n = j.n;
  return true;
end;
$$;

-- A intenção `p_intencao` já foi gravada por este jogador? Se o identificador é
-- de outra pessoa, é erro: a resposta dela não é dele.
create or replace function public.grid_jogada_feita(p_combate uuid, p_usuario uuid, p_intencao uuid)
returns boolean language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.grid_intencao
                  where combate_id = p_combate and id = p_intencao) then
    return false;
  end if;
  if not exists (select 1 from public.grid_jogada
                  where combate_id = p_combate and id = p_intencao and usuario = p_usuario) then
    raise exception 'intencao_de_outro' using errcode = '23505';
  end if;
  return true;
end;
$$;

revoke execute on function
  public.grid_eh_jogador(uuid, uuid),
  public.grid_dar_numeros(uuid, uuid),
  public.grid_contar_pedido(uuid, uuid),
  public.grid_jogada_feita(uuid, uuid, uuid)
  from public, anon, authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- O estado para a intenção de um jogador. Nulo se o combate não existe, se a
-- conta não é `jogador` da mesa dele, ou se quem o abriu já não é Mestre da mesa
-- (a função responde igual nos três). Senão, um destes:
--   {"limite": true}   passou do limite de pedidos;
--   {"feita": true}    este jogador já gravou esta intenção (a repetição da rede);
--   o `grid_carregar_com_mapa` de sempre, com `papel` `jogador:N`.
-- `p_conta` falso é a volta depois de um conflito: o mesmo pedido, já contado.
create or replace function public.grid_carregar_jogador(
  p_combate uuid, p_usuario uuid, p_intencao uuid, p_conta boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; r jsonb; numero bigint;
begin
  if p_combate is null or p_usuario is null or p_intencao is null or p_conta is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, mestre_id into c from public.grid_combate where id = p_combate;
  if not found or not public.grid_eh_jogador(c.mesa_id, p_usuario) then
    return null;
  end if;

  perform public.grid_dar_numeros(c.mesa_id, p_usuario);
  if p_conta and not public.grid_contar_pedido(c.mesa_id, p_usuario) then
    return jsonb_build_object('limite', true);
  end if;
  if public.grid_jogada_feita(p_combate, p_usuario, p_intencao) then
    return jsonb_build_object('feita', true);
  end if;

  r := public.grid_carregar_com_mapa(p_combate, c.mestre_id, null);
  if r is null then return null; end if;
  select n into strict numero from public.grid_jogador
   where mesa_id = c.mesa_id and usuario = p_usuario;
  return r || jsonb_build_object('papel', 'jogador:' || numero);
end;
$$;

-- A gravação da intenção de um jogador: `grid_anexar_com_mapa` em nome do Mestre
-- do combate, e a linha de `grid_jogada` na MESMA transação, com os `seq` dos
-- eventos. Sob a trava do combate, confere de novo que a conta é `jogador` da
-- mesa: quem saiu entre o carregar e o gravar não grava. Conflito volta como lá;
-- a repetição volta sem os eventos, que não são do jogador.
create or replace function public.grid_anexar_do_jogador(
  p_combate uuid, p_esperado bigint, p_usuario uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean,
  p_lote text, p_vista text, p_hash_visao text, p_mapa text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; r jsonb; numero bigint;
begin
  if p_combate is null or p_usuario is null or p_intencao is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, mestre_id into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select j.n into numero from public.grid_jogador j
   where j.mesa_id = c.mesa_id and j.usuario = p_usuario;
  if numero is null or not public.grid_eh_jogador(c.mesa_id, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  if public.grid_jogada_feita(p_combate, p_usuario, p_intencao) then
    return jsonb_build_object('ok', true, 'repetida', true);
  end if;

  r := public.grid_anexar_com_mapa(
    p_combate, p_esperado, c.mestre_id, p_intencao, p_eventos, p_instantaneo, p_hash,
    p_base, p_lote, p_vista, p_hash_visao, p_mapa);
  if (r->>'ok')::boolean then
    insert into public.grid_jogada (combate_id, id, seq_de, seq_ate, n, usuario)
    values (p_combate, p_intencao, (r->>'seq_de')::bigint, (r->>'seq_ate')::bigint, numero, p_usuario);
  end if;
  return r;
end;
$$;

revoke execute on function
  public.grid_carregar_jogador(uuid, uuid, uuid, boolean),
  public.grid_anexar_do_jogador(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text)
  from public, anon, authenticated;
grant execute on function
  public.grid_carregar_jogador(uuid, uuid, uuid, boolean),
  public.grid_anexar_do_jogador(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text)
  to service_role;

-- --------------------------------------------------- leitura (do navegador)

-- Os jogadores da mesa com o N de cada um, para o Mestre escolher o dono de uma
-- peça. É aqui que o N nasce. Quem saiu continua na lista, com `na_mesa` falso.
-- Mesa que não existe e mesa de outro dão o mesmo erro.
create or replace function public.grid_jogadores_da_mesa(p_mesa uuid)
returns jsonb language plpgsql security definer set search_path = '' as $$
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  perform public.grid_dar_numeros(p_mesa, null);
  return coalesce((
    select jsonb_agg(jsonb_build_object(
             'n', j.n, 'usuario', j.usuario,
             'na_mesa', public.grid_eh_jogador(p_mesa, j.usuario)) order by j.n)
      from public.grid_jogador j where j.mesa_id = p_mesa), '[]'::jsonb);
end;
$$;

-- O que o jogador lê ao abrir: `grid_visao_jogador` (o mesmo erro a quem não é da
-- mesa) mais `eu`, o N dele (nulo se ele ainda não tem N, ou se não é `jogador`), e
-- `mapa`, o mapa dos jogadores de agora, da mesma foto do banco que a vista.
create or replace function public.grid_abrir_do_jogador(p_combate uuid)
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

revoke execute on function
  public.grid_jogadores_da_mesa(uuid),
  public.grid_abrir_do_jogador(uuid)
  from public, anon, service_role;
grant execute on function
  public.grid_jogadores_da_mesa(uuid),
  public.grid_abrir_do_jogador(uuid)
  to authenticated;

commit;
