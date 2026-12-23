-- =====================================================================
-- Centelha · Encerrar e reabrir um combate da mesa.
--
-- Vem depois de `grid-combates.sql` e troca três coisas dele: `grid_combates_da_mesa`
-- (o item ganha `encerrado`), `grid_mostrar_combate` (recusa o encerrado) e o gatilho
-- `grid_combate_teto` (100 abertos e 1000 no total). Aplicar aquele de novo traz as três
-- antigas: este vem sempre depois. Idempotente, numa transação. O desfazer está em
-- `grid-encerrar-volta.sql`; a conferência, em `grid-encerrar-confere.sql`.
--
-- O combate encerrado se lê como antes, e nada se grava nele: `PT409`
-- (`combate_encerrado`), que o PostgREST e a função `mesa-intencao` devolvem como 409.
-- Só passam o reabrir e o tirar da lista dos jogadores. Quem recusa são gatilhos: as
-- funções que gravam não mudam, e já conferiram antes quem pede. Todas elas travam a
-- linha do combate (`for update`), a mesma que o encerrar trava: o que chega depois dele
-- espera e já o vê encerrado.
-- =====================================================================

begin;

-- ------------------------------------------------- nada se grava no encerrado

create or replace function public.grid_recusa_encerrado()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  raise exception 'combate_encerrado' using errcode = 'PT409';
end;
$$;

-- O lance e o desfazer, do Mestre ou de um jogador: todos andam o `seq`. No combate
-- aberto a função nem é chamada.
drop trigger if exists grid_combate_encerrado on public.grid_combate;
create trigger grid_combate_encerrado
  before update of seq on public.grid_combate
  for each row when (old.encerrado_em is not null)
  execute function public.grid_recusa_encerrado();

-- O nome, a arte e a anotação de uma peça, e o `grid_peca`, que a tela do Mestre grava
-- direto. A trava espera o encerrar que estiver no meio, e a conta vem depois dela.
-- Apagar a mesa ou o combate leva estas linhas com ele já fora do banco, e por isso passa.
create or replace function public.grid_so_no_aberto()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  perform 1 from public.grid_combate where id in (new.combate_id, old.combate_id) order by id for key share;
  if exists (select 1 from public.grid_combate c
              where c.id in (new.combate_id, old.combate_id) and c.encerrado_em is not null) then
    raise exception 'combate_encerrado' using errcode = 'PT409';
  end if;
  return null;
end;
$$;
drop trigger if exists grid_aparencia_encerrado on public.grid_aparencia;
create trigger grid_aparencia_encerrado
  after insert or update or delete on public.grid_aparencia
  for each row execute function public.grid_so_no_aberto();
drop trigger if exists grid_anotacao_encerrado on public.grid_anotacao;
create trigger grid_anotacao_encerrado
  after insert or update or delete on public.grid_anotacao
  for each row execute function public.grid_so_no_aberto();
drop trigger if exists grid_peca_encerrado on public.grid_peca;
create trigger grid_peca_encerrado
  after insert or delete on public.grid_peca
  for each row execute function public.grid_so_no_aberto();
-- A mudança que só solta a ficha passa: é a que o banco faz quando alguém apaga a ficha no
-- site, e um combate encerrado não pode impedir isso.
drop trigger if exists grid_peca_muda_encerrado on public.grid_peca;
create trigger grid_peca_muda_encerrado
  after update on public.grid_peca
  for each row when (new.ficha_id is not null
    or (old.combate_id, old.peca, old.nome, old.ilustracao, old.enquadramento, old.criatura)
       is distinct from (new.combate_id, new.peca, new.nome, new.ilustracao, new.enquadramento, new.criatura))
  execute function public.grid_so_no_aberto();

revoke execute on function public.grid_recusa_encerrado(), public.grid_so_no_aberto()
  from public, anon, authenticated, service_role;

-- ------------------------------------------------------- a lista dos jogadores

-- A marca copiada, para a lista do jogador continuar sem ler `grid_combate`. Quem a muda
-- é o encerrar e o reabrir, na mesma transação.
alter table public.grid_combate_mostrado add column if not exists encerrado boolean not null default false;
update public.grid_combate_mostrado s set encerrado = c.encerrado_em is not null
  from public.grid_combate c
 where c.id = s.combate_id and s.encerrado <> (c.encerrado_em is not null);

create or replace function public.grid_combates_da_mesa(p_mesa uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.mesa_membros m
                  where m.mesa_id = p_mesa and m.user_id = auth.uid()
                    and m.papel in ('mestre', 'jogador')) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object('id', s.combate_id, 'nome', s.nome, 'desde', s.mostrado_em,
                                        'encerrado', s.encerrado)
                     order by s.mostrado_em desc, s.combate_id)
      from public.grid_combate_mostrado s where s.mesa_id = p_mesa), '[]'::jsonb);
end;
$$;

create or replace function public.grid_mostrar_combate(p_combate uuid, p_nome text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; r jsonb;
begin
  if not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if p_nome is null then
    delete from public.grid_combate_mostrado where combate_id = p_combate;
    return null;
  end if;
  select mesa_id, encerrado_em into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if c.encerrado_em is not null then
    raise exception 'combate_encerrado' using errcode = 'PT409';
  end if;
  insert into public.grid_combate_mostrado as s (combate_id, mesa_id, nome)
  values (p_combate, c.mesa_id, p_nome)
  on conflict (combate_id) do update set nome = excluded.nome
  returning jsonb_build_object('nome', s.nome, 'desde', s.mostrado_em) into r;
  return r;
end;
$$;

-- ------------------------------------------------------- o teto dos combates

-- Os dois números, só aqui, sem medida e a rever com o uso: 100 abertos, e 1000 com os
-- encerrados (sem o total, abrir e encerrar sem parar encheria o banco). Confere a mesa
-- como ela ficou, depois de abrir ou de reabrir: a trava é por mesa, a mesma do teto de
-- antes, e a conta vem depois dela, já com o que o outro gravou.
create or replace function public.grid_confere_teto_dos_combates(p_mesa uuid, p_codigo text)
returns void language plpgsql security definer set search_path = '' as $$
begin
  perform pg_advisory_xact_lock(hashtextextended('grid_combate:' || p_mesa::text, 0));
  if (select count(*) filter (where encerrado_em is null) > 100 or count(*) > 1000
        from public.grid_combate where mesa_id = p_mesa) then
    raise exception 'combates_demais' using errcode = p_codigo;
  end if;
end;
$$;

-- Ao abrir, o código é `54000`, que a função `mesa-intencao` traduz.
create or replace function public.grid_teto_ao_abrir()
returns trigger language plpgsql security definer set search_path = '' as $$
declare m uuid;
begin
  for m in select distinct x.mesa_id from novas x order by 1 loop
    perform public.grid_confere_teto_dos_combates(m, '54000');
  end loop;
  return null;
end;
$$;
drop trigger if exists grid_combate_teto on public.grid_combate;
create trigger grid_combate_teto
  after insert on public.grid_combate referencing new table as novas
  for each statement execute function public.grid_teto_ao_abrir();

revoke execute on function public.grid_confere_teto_dos_combates(uuid, text), public.grid_teto_ao_abrir()
  from public, anon, authenticated, service_role;

-- --------------------------------------------------------- encerrar e reabrir

-- Encerra (`true`) ou reabre (`false`), e devolve `{"encerrado_em"}`, nulo no aberto. Só o
-- Mestre do combate. Pedir o que já está não muda nada, nem a hora. Reabrir só limpa a
-- data. Com a mesa no teto dos abertos, reabrir é recusado: 413 `combates_demais`.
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
revoke execute on function public.grid_encerrar_combate(uuid, boolean)
  from public, anon, authenticated, service_role;
grant execute on function public.grid_encerrar_combate(uuid, boolean) to authenticated;

notify pgrst, 'reload schema';

commit;
