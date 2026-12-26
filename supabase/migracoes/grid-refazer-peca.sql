-- =====================================================================
-- Centelha · O refazer do Mestre: a linha da peça e os bases.
--
-- Desfazer o pôr apaga a linha de `grid_peca` (nome, arte, origem e números). Aqui ela passa a ficar
-- guardada até o próximo evento comum, do Mestre ou de jogador, e o `restaurado` do pôr a devolve
-- igual. O `restaurado` apaga também os bases de `seq` maior ou igual ao do evento refeito, como o
-- `desfeito`: o que ficou gravado entre os dois é de um estado que não vale mais.
--
-- Nada disto chega a alguém: a tabela é só dos gatilhos daqui.
--
-- Precisa de `grid-peca-origem.sql`. SÓ ACRÉSCIMOS (nenhuma função existente muda), idempotente, numa
-- transação. Entra antes da função que aceita `restaurar`; a de antes segue funcionando. O desfazer
-- está em `grid-refazer-peca-volta.sql`; a conferência, em `grid-refazer-peca-confere.sql`.
-- =====================================================================

begin;

-- Pôr gatilho em `grid_evento` espera quem grava, e quem chega depois fica na fila atrás desta. Em
-- 5 s dá erro e nada é aplicado: rode de novo.
set local lock_timeout = '5s';

-- `seq` é o do evento `colocada`: dois pôr desfeitos com o mesmo número de peça não se confundem.
-- Sem chave estrangeira para a ficha: conferi-la aqui, com o combate travado, daria impasse com quem
-- apaga a ficha.
create table if not exists public.grid_peca_guardada (
  combate_id uuid   not null references public.grid_combate(id) on delete cascade,
  seq        bigint not null check (seq > 0),
  linha      jsonb  not null,
  primary key (combate_id, seq)
);
alter table public.grid_peca_guardada enable row level security;
revoke all on table public.grid_peca_guardada from public, anon, authenticated, service_role;

-- ------------------------------------------------------ o `desfeito` e o `restaurado`

-- Os gatilhos de um evento rodam na ordem do nome: este vem antes do `grid_evento_tira_origem`, que
-- acha a linha já fora.
create or replace function public.grid_evento_guarda_peca()
returns trigger language plpgsql security definer set search_path = '' as $$
declare alvo bigint; e jsonb; l jsonb; f uuid;
begin
  if jsonb_typeof(new.evento->'evento') is distinct from 'number'
     or (new.evento->>'evento') !~ '^[1-9][0-9]{0,14}$'
     or (new.evento->>'evento')::bigint >= new.seq then
    -- O `desfeito` torto é o `grid_anexar_eventos` que recusa.
    if new.evento->>'tipo' = 'desfeito' then return null; end if;
    raise exception 'restaurado_invalido' using errcode = '22023';
  end if;
  alvo := (new.evento->>'evento')::bigint;

  if new.evento->>'tipo' = 'restaurado' then
    delete from public.grid_base where combate_id = new.combate_id and seq >= alvo;
    delete from public.grid_peca_guardada
     where combate_id = new.combate_id and seq = alvo returning linha into l;
    if l is null then return null; end if;
    -- O vínculo só volta com a ficha ainda na mesa do combate. A que alguém está apagando agora conta
    -- como apagada: esperar por ela daria impasse.
    select p.id into f from public.personagens p
      join public.grid_combate c on c.id = new.combate_id and c.mesa_id = p.mesa_id
     where p.id = (l->>'ficha_id')::uuid for key share of p skip locked;
    delete from public.grid_peca where combate_id = new.combate_id and peca = (l->>'peca')::bigint;
    insert into public.grid_peca
    select r.* from jsonb_populate_record(null::public.grid_peca, l || jsonb_build_object('ficha_id', f)) r;
    return null;
  end if;

  select g.evento into e from public.grid_evento g
   where g.combate_id = new.combate_id and g.seq = alvo and g.evento->>'tipo' = 'colocada';
  if (e->>'peca') ~ '^[0-9]{1,10}$' then
    delete from public.grid_peca p
     where p.combate_id = new.combate_id and p.peca = (e->>'peca')::bigint returning to_jsonb(p) into l;
    if l is not null then
      insert into public.grid_peca_guardada (combate_id, seq, linha) values (new.combate_id, alvo, l)
      on conflict (combate_id, seq) do update set linha = excluded.linha;
    end if;
  end if;
  return null;
end;
$$;

drop trigger if exists grid_evento_guarda_peca on public.grid_evento;
create trigger grid_evento_guarda_peca
  after insert on public.grid_evento
  for each row when (new.evento->>'tipo' in ('desfeito', 'restaurado'))
  execute function public.grid_evento_guarda_peca();

-- ------------------------------------------------------------------ o descarte

-- Depois de um evento comum não há o que refazer. Uma vez por gravação, não por evento.
create or replace function public.grid_evento_descarta_peca()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  delete from public.grid_peca_guardada g
   where g.combate_id in (select n.combate_id from novos n
                           where n.evento->>'tipo' not in ('desfeito', 'restaurado'));
  return null;
end;
$$;

drop trigger if exists grid_evento_descarta_peca on public.grid_evento;
create trigger grid_evento_descarta_peca
  after insert on public.grid_evento
  referencing new table as novos
  for each statement execute function public.grid_evento_descarta_peca();

revoke execute on function public.grid_evento_guarda_peca(), public.grid_evento_descarta_peca()
  from public, anon, authenticated, service_role;

notify pgrst, 'reload schema';

commit;
