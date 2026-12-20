-- =====================================================================
-- Centelha · O banco da mesa do Grid (ADR 0017, "O que o servidor recebe").
--
-- SÓ ACRÉSCIMOS. Nenhuma tabela, coluna, política, função, gatilho ou
-- concessão do site atual é alterada: tudo o que este arquivo cria começa por
-- `grid_` (tabelas, funções, gatilho, políticas, índices), e o desfazer só toca
-- em `grid_`. O que o site atual tem e este arquivo só LÊ: as tabelas `mesas`,
-- `mesa_membros` e `personagens`.
--
-- Idempotente. Roda inteiro numa transação: ou entra tudo ou nada.
-- O desfazer está em `grid-mesa-volta.sql`; a conferência, em
-- `grid-mesa-confere.sql`. A prova (esquema de apoio, matriz de acesso, fila,
-- bases, apagar a mesa) está em `supabase/tests/`.
--
-- O que cada tabela guarda:
--   grid_mapa       o `mapa.json` do Mestre, em TEXTO (o `jsonb` reordena as
--                   chaves e o hash do mapa confere os bytes).
--   grid_combate    o combate: mesa, mapa, sistema, Mestre, o último `seq`, o
--                   instantâneo de agora (cache) e o hash dele.
--   grid_evento     a verdade inteira: os eventos em ordem de `seq`, só
--                   acréscimo. O `jsonb` serve: a leitura da versão 1 aceita a
--                   grafia que o Postgres devolve.
--   grid_base       os instantâneos para refazer e desfazer sem ler tudo.
--   grid_peca       nome e arte das peças, fora do formato do motor.
--   grid_intencao   o identificador do cliente: a repetição pela rede devolve
--                   os mesmos eventos em vez de reabrir a validação.
--
-- Quem lê o quê (ADR 0017): o jogador não lê evento, base, instantâneo nem
-- hash. Até a frente 3 nem o Mestre lê as tabelas de evento direto: lê pelas
-- funções `grid_visao_atual` e `grid_eventos_desde`.
-- =====================================================================

begin;

-- ---------------------------------------------------------------- tabelas

create table if not exists public.grid_mapa (
  id         uuid primary key default gen_random_uuid(),
  mesa_id    uuid not null references public.mesas(id) on delete cascade,
  nome       text not null check (char_length(nome) between 1 and 120),
  -- 4 MiB: o teto do `mapa.json` (`map::MAX_BYTES`).
  texto      text not null check (octet_length(texto) between 2 and 4194304),
  -- Sem chave para `auth.users`: o site apaga a conta e a chave tocaria na linha.
  criado_por uuid not null,
  criado_em  timestamptz not null default now(),
  -- Para a chave composta do combate: o mapa tem de ser da mesma mesa.
  unique (id, mesa_id)
);
create index if not exists grid_mapa_mesa_idx on public.grid_mapa (mesa_id);

create table if not exists public.grid_combate (
  id          uuid primary key default gen_random_uuid(),
  mesa_id     uuid not null references public.mesas(id) on delete cascade,
  mapa_id     uuid not null,
  sistema     text not null check (sistema in ('pgr', 'simplificado')),
  -- Quem abriu o combate (o Mestre). Sem chave para `auth.users`, como acima.
  mestre_id   uuid not null,
  -- O último evento gravado, e o estado dele (o cache do instantâneo).
  seq         bigint not null default 0 check (seq >= 0),
  instantaneo bytea not null check (octet_length(instantaneo) between 1 and 4194304),
  hash        text not null check (hash ~ '^[0-9a-f]{16}$'),
  criado_em   timestamptz not null default now(),
  encerrado_em timestamptz,
  -- NO ACTION (e não RESTRICT): apagar a mesa leva o mapa e o combate juntos, e
  -- a conferência acontece no fim do comando, quando os dois já saíram.
  foreign key (mapa_id, mesa_id) references public.grid_mapa (id, mesa_id)
);
create index if not exists grid_combate_mesa_idx on public.grid_combate (mesa_id);
-- Para o `on delete` do mapa conferir sem varrer a tabela.
create index if not exists grid_combate_mapa_idx on public.grid_combate (mapa_id, mesa_id);

create table if not exists public.grid_evento (
  combate_id uuid   not null references public.grid_combate(id) on delete cascade,
  seq        bigint not null check (seq >= 1),
  evento     jsonb  not null,
  autor      uuid   not null,
  criado_em  timestamptz not null default now(),
  primary key (combate_id, seq),
  -- O evento é o do motor: objeto, versão 1, com o `seq` igual ao da linha.
  -- O teto de 1 MiB é folga sobre os 256 KiB do motor: o `jsonb` espaça o texto.
  -- `coalesce`: um CHECK que dá nulo passa, e o campo que falta daria nulo.
  -- `v` e `seq` são NÚMEROS: o texto "1" tem o mesmo `->>` e não passa.
  check (
    coalesce(jsonb_typeof(evento) = 'object', false)
    and coalesce(jsonb_typeof(evento->'v') = 'number' and evento->>'v' = '1', false)
    and coalesce(jsonb_typeof(evento->'seq') = 'number' and evento->>'seq' = seq::text, false)
    and octet_length(evento::text) <= 1048576
  )
);

create table if not exists public.grid_base (
  combate_id  uuid   not null references public.grid_combate(id) on delete cascade,
  seq         bigint not null check (seq >= 0),
  instantaneo bytea  not null check (octet_length(instantaneo) between 1 and 4194304),
  hash        text   not null check (hash ~ '^[0-9a-f]{16}$'),
  criado_em   timestamptz not null default now(),
  primary key (combate_id, seq)
);

create table if not exists public.grid_peca (
  combate_id    uuid   not null references public.grid_combate(id) on delete cascade,
  peca          bigint not null check (peca between 0 and 4294967295),
  nome          text   not null check (char_length(nome) between 1 and 80),
  -- Caminho no armazenamento do site ou endereço; o enquadramento fica à parte.
  ilustracao    text check (char_length(ilustracao) <= 1000),
  enquadramento jsonb  not null default '{}'::jsonb,
  -- A ficha apagada deixa a peça sem ficha (SET NULL), nunca impede apagar.
  ficha_id      uuid references public.personagens(id) on delete set null,
  criatura      text check (char_length(criatura) <= 80),
  primary key (combate_id, peca),
  check (ficha_id is null or criatura is null)
);
-- Para apagar uma ficha do site (set null) sem varrer a tabela.
create index if not exists grid_peca_ficha_idx on public.grid_peca (ficha_id);

create table if not exists public.grid_intencao (
  combate_id uuid   not null references public.grid_combate(id) on delete cascade,
  id         uuid   not null,
  seq_de     bigint not null check (seq_de >= 1),
  seq_ate    bigint not null check (seq_ate >= seq_de),
  hash       text   not null check (hash ~ '^[0-9a-f]{16}$'),
  criado_em  timestamptz not null default now(),
  primary key (combate_id, id)
);

-- O evento é só acréscimo: nada o reescreve. Apagar fica para o `cascade` do
-- combate (que roda como dono e não passa por este gatilho).
create or replace function public.grid_evento_so_acrescimo()
returns trigger language plpgsql set search_path = '' as $$
begin
  raise exception 'grid_evento_so_acrescimo' using errcode = '42501';
end;
$$;

-- Ninguém chama a função do gatilho: o Postgres não confere o `execute` ao
-- disparar. O Supabase daria `execute` a anon, authenticated e service_role.
revoke execute on function public.grid_evento_so_acrescimo()
  from public, anon, authenticated, service_role;

drop trigger if exists grid_evento_sem_update on public.grid_evento;
create trigger grid_evento_sem_update
  before update on public.grid_evento
  for each row execute function public.grid_evento_so_acrescimo();

-- --------------------------------------------------------------- acesso
--
-- O Supabase dá a `anon`, `authenticated` e `service_role` tudo nas tabelas e
-- funções novas (privilégios padrão do esquema `public`), e o Postgres dá
-- `execute` a `PUBLIC` em toda função. Por isso o `revoke` vem primeiro e as
-- concessões depois, uma a uma.

alter table public.grid_mapa      enable row level security;
alter table public.grid_combate   enable row level security;
alter table public.grid_evento    enable row level security;
alter table public.grid_base      enable row level security;
alter table public.grid_peca      enable row level security;
alter table public.grid_intencao  enable row level security;

revoke all on table public.grid_mapa, public.grid_combate, public.grid_evento,
  public.grid_base, public.grid_peca, public.grid_intencao
  from public, anon, authenticated;

-- grid_combate, grid_evento, grid_base e grid_intencao: nenhuma concessão e
-- nenhuma política. Leitura só pelas funções abaixo.

-- ----------------------------------------------------- funções auxiliares

-- O mesmo que `eh_mestre` do site (papel 'mestre' em `mesa_membros`), com o
-- usuário do pedido. Fica aqui para este arquivo não depender do corpo de uma
-- função do site.
create or replace function public.grid_sou_mestre(p_mesa uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (
    select 1 from public.mesa_membros m
     where m.mesa_id = p_mesa and m.user_id = auth.uid() and m.papel = 'mestre'
  );
$$;

-- Mestre DESTE combate: quem o abriu e que ainda é Mestre da mesa.
create or replace function public.grid_mestre_do_combate(p_combate uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (
    select 1 from public.grid_combate c
      join public.mesa_membros m on m.mesa_id = c.mesa_id
     where c.id = p_combate
       and c.mestre_id = auth.uid()
       and m.user_id = auth.uid()
       and m.papel = 'mestre'
  );
$$;

-- Com o usuário dado: só da função do servidor (o JWT já foi conferido lá).
create or replace function public.grid_eh_mestre(p_mesa uuid, p_usuario uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (
    select 1 from public.mesa_membros m
     where m.mesa_id = p_mesa and m.user_id = p_usuario and m.papel = 'mestre'
  );
$$;

revoke execute on function public.grid_sou_mestre(uuid),
  public.grid_mestre_do_combate(uuid), public.grid_eh_mestre(uuid, uuid)
  from public, anon, authenticated;
grant execute on function public.grid_sou_mestre(uuid) to authenticated;
grant execute on function public.grid_mestre_do_combate(uuid) to authenticated;
grant execute on function public.grid_eh_mestre(uuid, uuid) to service_role;

-- --------------------------------------------------------------- políticas

-- grid_mapa: do Mestre da mesa. Sem `update`: o mapa novo é uma linha nova (o
-- estado do combate guarda o hash do mapa).
grant select, insert, delete on public.grid_mapa to authenticated;

drop policy if exists grid_mapa_mestre_le on public.grid_mapa;
create policy grid_mapa_mestre_le on public.grid_mapa
  for select to authenticated using (public.grid_sou_mestre(mesa_id));

drop policy if exists grid_mapa_mestre_poe on public.grid_mapa;
create policy grid_mapa_mestre_poe on public.grid_mapa
  for insert to authenticated
  with check (public.grid_sou_mestre(mesa_id) and criado_por = auth.uid());

drop policy if exists grid_mapa_mestre_tira on public.grid_mapa;
create policy grid_mapa_mestre_tira on public.grid_mapa
  for delete to authenticated using (public.grid_sou_mestre(mesa_id));

-- grid_peca: do Mestre do combate. O jogador só chega aqui com a frente 3
-- (a projeção filtra esta tabela).
grant select, insert, update, delete on public.grid_peca to authenticated;

drop policy if exists grid_peca_mestre_le on public.grid_peca;
create policy grid_peca_mestre_le on public.grid_peca
  for select to authenticated using (public.grid_mestre_do_combate(combate_id));

drop policy if exists grid_peca_mestre_poe on public.grid_peca;
create policy grid_peca_mestre_poe on public.grid_peca
  for insert to authenticated with check (public.grid_mestre_do_combate(combate_id));

drop policy if exists grid_peca_mestre_muda on public.grid_peca;
create policy grid_peca_mestre_muda on public.grid_peca
  for update to authenticated
  using (public.grid_mestre_do_combate(combate_id))
  with check (public.grid_mestre_do_combate(combate_id));

drop policy if exists grid_peca_mestre_tira on public.grid_peca;
create policy grid_peca_mestre_tira on public.grid_peca
  for delete to authenticated using (public.grid_mestre_do_combate(combate_id));

-- ------------------------------------------------ leitura (do Mestre)

-- O estado de agora: o combate, o hash e o instantâneo (base64 sem quebra de
-- linha: o `encode` do Postgres quebra a cada 76 caracteres).
-- Combate que não existe e combate de outro dão o mesmo erro.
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

-- Os eventos depois de `p_seq`, em ordem, até 200 e até 8 MiB por resposta.
-- `mais` diz se ainda há; `seq` é o último gravado.
create or replace function public.grid_eventos_desde(
  p_combate uuid, p_seq bigint, p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare
  c record;
  lim integer := least(greatest(coalesce(p_limite, 200), 1), 200);
  lista jsonb;
  ultimo bigint;
begin
  select * into c from public.grid_combate where id = p_combate;
  if not found or not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  with pagina as (
    select seq, evento
      from public.grid_evento
     where combate_id = p_combate and seq > coalesce(p_seq, 0)
     order by seq
     limit lim
  ), soma as (
    select seq, evento,
           sum(octet_length(evento::text)) over (order by seq) as acumulado
      from pagina
  )
  select coalesce(jsonb_agg(evento order by seq), '[]'::jsonb),
         coalesce(max(seq), coalesce(p_seq, 0))
    into lista, ultimo
    from soma where acumulado <= 8388608;
  return jsonb_build_object(
    'seq', c.seq,
    'ate', ultimo,
    'mais', ultimo < c.seq,
    'eventos', lista
  );
end;
$$;

revoke execute on function public.grid_visao_atual(uuid),
  public.grid_eventos_desde(uuid, bigint, integer) from public, anon;
grant execute on function public.grid_visao_atual(uuid) to authenticated, service_role;
grant execute on function public.grid_eventos_desde(uuid, bigint, integer) to authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- O estado para a função: nulo se o combate não existe ou o usuário não é o
-- Mestre dele (a função responde igual nos dois casos). Com `p_intencao`, se
-- esse identificador já foi gravado, vem também `repetida`: os mesmos eventos
-- e o hash, para a função responder a repetição da rede SEM passar pelo
-- motor (o estado de agora já pode recusar o que antes foi aceito).
create or replace function public.grid_carregar(
  p_combate uuid, p_usuario uuid, p_intencao uuid default null)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare c record; m text; b bigint; r record; rep jsonb;
begin
  select * into c from public.grid_combate where id = p_combate;
  if not found or c.mestre_id is distinct from p_usuario
     or not public.grid_eh_mestre(c.mesa_id, p_usuario) then
    return null;
  end if;
  select texto into m from public.grid_mapa where id = c.mapa_id;
  select max(seq) into b from public.grid_base where combate_id = p_combate;
  if p_intencao is not null then
    select * into r from public.grid_intencao
     where combate_id = p_combate and id = p_intencao;
    if found then
      rep := jsonb_build_object(
        'seq_de', r.seq_de, 'seq_ate', r.seq_ate, 'hash', r.hash,
        'eventos', (select coalesce(jsonb_agg(e.evento order by e.seq), '[]'::jsonb)
                      from public.grid_evento e
                     where e.combate_id = p_combate
                       and e.seq between r.seq_de and r.seq_ate));
    end if;
  end if;
  return jsonb_build_object(
    'mesa', c.mesa_id,
    'sistema', c.sistema,
    'papel', 'mestre',
    'seq', c.seq,
    'hash', c.hash,
    'instantaneo', translate(encode(c.instantaneo, 'base64'), E'\n', ''),
    'mapa', m,
    'base', b,
    'repetida', rep
  );
end;
$$;

-- O texto do mapa para abrir o combate: nulo se o usuário não é Mestre da mesa
-- ou o mapa não é dela.
create or replace function public.grid_mapa_do_mestre(p_usuario uuid, p_mesa uuid, p_mapa uuid)
returns text language sql stable security definer set search_path = '' as $$
  select m.texto from public.grid_mapa m
   where m.id = p_mapa and m.mesa_id = p_mesa
     and public.grid_eh_mestre(p_mesa, p_usuario);
$$;

-- Um base e os eventos depois dele, para o desfazer e o refazer. Sem `p_base`,
-- o mais novo. `bases` lista, do mais novo ao mais velho, os `seq` que existem:
-- a função desce por ela quando o motor responde `base_antiga`.
create or replace function public.grid_historico(p_combate uuid, p_base bigint default null)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare b record; lista jsonb; seqs jsonb;
begin
  if p_base is null then
    select * into b from public.grid_base
     where combate_id = p_combate order by seq desc limit 1;
  else
    select * into b from public.grid_base
     where combate_id = p_combate and seq = p_base;
  end if;
  if not found then return null; end if;
  select coalesce(jsonb_agg(evento order by seq), '[]'::jsonb) into lista
    from public.grid_evento where combate_id = p_combate and seq > b.seq;
  select coalesce(jsonb_agg(seq order by seq desc), '[]'::jsonb) into seqs
    from public.grid_base where combate_id = p_combate;
  return jsonb_build_object(
    'base', jsonb_build_object(
      'seq', b.seq, 'hash', b.hash,
      'instantaneo', translate(encode(b.instantaneo, 'base64'), E'\n', '')),
    'eventos', lista,
    'bases', seqs
  );
end;
$$;

-- Abre o combate: o estado do `novo_combate` do motor, com `seq` 0, e o base 0
-- (que nunca se apaga).
create or replace function public.grid_criar_combate(
  p_usuario uuid, p_mesa uuid, p_mapa uuid, p_sistema text,
  p_instantaneo text, p_hash text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare novo uuid; inst bytea;
begin
  if not public.grid_eh_mestre(p_mesa, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  inst := decode(p_instantaneo, 'base64');
  insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values (p_mesa, p_mapa, p_sistema, p_usuario, 0, inst, p_hash)
  returning id into novo;
  insert into public.grid_base (combate_id, seq, instantaneo, hash)
  values (novo, 0, inst, p_hash);
  return jsonb_build_object('id', novo, 'seq', 0, 'hash', p_hash);
end;
$$;

-- A gravação, atômica e em fila.
--
--  1. trava a linha do combate (`for update`): quem chega depois espera;
--  2. intenção já gravada: devolve os mesmos eventos (a repetição da rede);
--  3. `seq` do combate diferente do esperado: `conflito`, nada gravado, para a
--     função recarregar e tentar de novo;
--  4. os eventos entram com `seq` esperado + 1, +2, ... (a chave e a checagem
--     da tabela recusam buraco, repetição e `seq` torto: a transação desfaz);
--  5. o combate leva o `seq`, o instantâneo e o hash novos;
--  6. um evento `desfeito` apaga os bases com `seq` >= o do evento desfeito
--     (eles levam o efeito do evento dentro do instantâneo, e o refazer pularia
--     só o `desfeito` que vem depois). O base 0 nunca é apagado;
--  7. `p_base`: o instantâneo novo vira base, e ficam o base 0 e os dois mais
--     novos. Assim sempre sobra base para o próximo desfazer.
create or replace function public.grid_anexar_eventos(
  p_combate uuid, p_esperado bigint, p_autor uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare
  c record; r record; n integer; novo bigint; inst bytea;
begin
  if p_combate is null or p_esperado is null or p_autor is null
     or p_intencao is null or p_instantaneo is null or p_hash is null
     or p_eventos is null or p_base is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;

  select * into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  -- Até a frente 3, só o Mestre do combate grava.
  if c.mestre_id is distinct from p_autor
     or not public.grid_eh_mestre(c.mesa_id, p_autor) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;

  select * into r from public.grid_intencao
   where combate_id = p_combate and id = p_intencao;
  if found then
    return jsonb_build_object(
      'ok', true, 'repetida', true, 'seq', c.seq,
      'seq_de', r.seq_de, 'seq_ate', r.seq_ate, 'hash', r.hash, 'base', false,
      'eventos', (select coalesce(jsonb_agg(e.evento order by e.seq), '[]'::jsonb)
                    from public.grid_evento e
                   where e.combate_id = p_combate
                     and e.seq between r.seq_de and r.seq_ate));
  end if;

  if c.seq <> p_esperado then
    return jsonb_build_object('ok', false, 'conflito', true, 'seq', c.seq);
  end if;

  if jsonb_typeof(p_eventos) <> 'array' then
    raise exception 'eventos_nao_e_lista' using errcode = '22023';
  end if;
  n := jsonb_array_length(p_eventos);
  if n < 1 or n > 256 then
    raise exception 'eventos_fora_da_faixa' using errcode = '22023';
  end if;

  insert into public.grid_evento (combate_id, seq, evento, autor)
  select p_combate, p_esperado + e.ord, e.valor, p_autor
    from jsonb_array_elements(p_eventos) with ordinality as e(valor, ord);
  novo := p_esperado + n;

  inst := decode(p_instantaneo, 'base64');
  update public.grid_combate
     set seq = novo, instantaneo = inst, hash = p_hash
   where id = p_combate;

  insert into public.grid_intencao (combate_id, id, seq_de, seq_ate, hash)
  values (p_combate, p_intencao, p_esperado + 1, novo, p_hash);

  -- Um `desfeito` aponta para um evento anterior: número inteiro, de 1 até o
  -- `seq` anterior ao dele. Qualquer outra coisa desfaz o lote inteiro.
  for r in
    select e.seq as proprio, e.evento->'evento' as alvo
      from public.grid_evento e
     where e.combate_id = p_combate and e.seq > p_esperado
       and e.evento->>'tipo' = 'desfeito'
  loop
    if jsonb_typeof(r.alvo) is distinct from 'number'
       or (r.alvo #>> '{}') !~ '^[1-9][0-9]{0,14}$'
       or (r.alvo #>> '{}')::bigint >= r.proprio then
      raise exception 'desfeito_invalido' using errcode = '22023';
    end if;
    delete from public.grid_base
     where combate_id = p_combate and seq >= (r.alvo #>> '{}')::bigint;
  end loop;

  if p_base then
    insert into public.grid_base (combate_id, seq, instantaneo, hash)
    values (p_combate, novo, inst, p_hash)
    on conflict (combate_id, seq) do update
      set instantaneo = excluded.instantaneo, hash = excluded.hash;
    delete from public.grid_base
     where combate_id = p_combate and seq > 0
       and seq not in (select b.seq from public.grid_base b
                        where b.combate_id = p_combate and b.seq > 0
                        order by b.seq desc limit 2);
  end if;

  return jsonb_build_object(
    'ok', true, 'repetida', false, 'seq', novo,
    'seq_de', p_esperado + 1, 'seq_ate', novo, 'hash', p_hash, 'base', p_base);
end;
$$;

revoke execute on function
  public.grid_carregar(uuid, uuid, uuid),
  public.grid_mapa_do_mestre(uuid, uuid, uuid),
  public.grid_historico(uuid, bigint),
  public.grid_criar_combate(uuid, uuid, uuid, text, text, text),
  public.grid_anexar_eventos(uuid, bigint, uuid, uuid, jsonb, text, text, boolean)
  from public, anon, authenticated;
grant execute on function
  public.grid_carregar(uuid, uuid, uuid),
  public.grid_mapa_do_mestre(uuid, uuid, uuid),
  public.grid_historico(uuid, bigint),
  public.grid_criar_combate(uuid, uuid, uuid, text, text, text),
  public.grid_anexar_eventos(uuid, bigint, uuid, uuid, jsonb, text, text, boolean)
  to service_role;

commit;
