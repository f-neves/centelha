-- =====================================================================
-- Centelha · Os combates da mesa: a lista do Mestre, a dos jogadores, e o teto de
-- mapas e de combates por mesa.
--
-- SÓ ACRÉSCIMOS e prefixo `grid_`: nenhuma função ou tabela existente é trocada (os
-- dois gatilhos do teto entram em `grid_mapa` e `grid_combate`). Vem por último, e só
-- precisa de `grid-mesa.sql`. Idempotente, numa transação. O desfazer está em
-- `grid-combates-volta.sql`; a conferência, em `grid-combates-confere.sql`.
--
--   grid_combate_mostrado   o combate que o Mestre pôs na lista dos jogadores, com o
--                           nome que ele deu para eles. O que não está aqui não existe
--                           para o jogador: nem a contagem.
-- =====================================================================

begin;

create table if not exists public.grid_combate_mostrado (
  combate_id  uuid primary key references public.grid_combate(id) on delete cascade,
  -- Repetida aqui para a lista do jogador não ler `grid_combate`: o que ela faz, e o
  -- tempo que leva, não dependem dos combates que ele não vê.
  mesa_id     uuid not null references public.mesas(id) on delete cascade,
  nome        text not null check (char_length(nome) between 1 and 80
                                   and nome ~ '[^[:space:]]' and nome !~ '[[:cntrl:]]'),
  -- A hora em que foi mostrado, a única que o jogador lê.
  mostrado_em timestamptz not null default now()
);
create index if not exists grid_combate_mostrado_mesa_idx on public.grid_combate_mostrado (mesa_id);

alter table public.grid_combate_mostrado enable row level security;
revoke all on table public.grid_combate_mostrado from public, anon, authenticated, service_role;

-- ------------------------------------------------------------ as listas

-- Os combates mostrados da mesa, `[{"id", "nome", "desde"}]`, do mais novo ao mais
-- antigo. Qualquer membro: o Mestre vê aqui o que os jogadores veem. Quem não é da
-- mesa recebe o erro da mesa que não existe. Só lê `mesa_membros` e a tabela acima.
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

-- Todos os combates da mesa, para qualquer Mestre dela. `mostrado` é o que os jogadores
-- leem (`{"nome", "desde"}`), ou nulo; `meu`, se é quem pede que o conduz.
create or replace function public.grid_combates_do_mestre(p_mesa uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object(
             'id', c.id, 'mapa', jsonb_build_object('id', m.id, 'nome', m.nome),
             'sistema', c.sistema, 'criado_em', c.criado_em, 'encerrado_em', c.encerrado_em,
             'mostrado', case when s.combate_id is null then null
                              else jsonb_build_object('nome', s.nome, 'desde', s.mostrado_em) end,
             'meu', c.mestre_id = auth.uid()) order by c.criado_em desc, c.id)
      from public.grid_combate c
      join public.grid_mapa m on m.id = c.mapa_id
      left join public.grid_combate_mostrado s on s.combate_id = c.id
     where c.mesa_id = p_mesa), '[]'::jsonb);
end;
$$;

-- Põe o combate na lista dos jogadores com o nome dado, ou troca o nome (a hora fica);
-- nome nulo o tira. Só o Mestre do combate. Devolve o `mostrado` de agora. O nome que
-- não vale é `23514`.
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

revoke execute on function public.grid_combates_da_mesa(uuid),
  public.grid_combates_do_mestre(uuid), public.grid_mostrar_combate(uuid, text)
  from public, anon, authenticated, service_role;
grant execute on function public.grid_combates_da_mesa(uuid),
  public.grid_combates_do_mestre(uuid), public.grid_mostrar_combate(uuid, text)
  to authenticated;

-- ------------------------------------------------------- o teto por mesa

-- O teto, a mensagem e o código da recusa vêm do gatilho (`tg_argv`). O do mapa, que a
-- tela grava direto, é `PT413`: o PostgREST o devolve como 413, e o `54000` sairia como
-- 500, igual ao servidor quebrado. O do combate é `54000`, que a função `mesa-intencao`
-- traduz.
--
-- DEPOIS do insert de propósito: a política de `grid_mapa` já passou, e quem não é o
-- Mestre recebe a recusa de sempre, sem saber se a mesa está cheia. Dois pedidos juntos
-- na mesma mesa: a trava é por mesa e por tabela e vai até o fim da transação, e a conta
-- vem depois dela, já com o que o outro gravou. Abaixo do teto, nada muda.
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
revoke execute on function public.grid_teto_da_mesa() from public, anon, authenticated, service_role;

-- Números sem medida, a rever com o uso. O dos mapas, `grid-mapa-copia.sql` troca por 200.
drop trigger if exists grid_mapa_teto on public.grid_mapa;
create trigger grid_mapa_teto
  after insert on public.grid_mapa referencing new table as novas
  for each statement execute function public.grid_teto_da_mesa('50', 'mapas_demais', 'PT413');
drop trigger if exists grid_combate_teto on public.grid_combate;
create trigger grid_combate_teto
  after insert on public.grid_combate referencing new table as novas
  for each statement execute function public.grid_teto_da_mesa('100', 'combates_demais', '54000');

notify pgrst, 'reload schema';

commit;
