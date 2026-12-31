-- O dano que o personagem leva de um combate para o outro: a tabela `personagem_dano`, uma linha por personagem, com as três
-- marcas do livro (ADR 0021, item 8). Sem linha, ele está inteiro.
--
-- Fica fora da ficha porque a aprovada só o Mestre edita. Leem e gravam o dono do personagem, em qualquer estado da ficha e
-- também sem mesa, e o Mestre da mesa em que ele está. O colega não a lê, nem quando lê a ficha, e a recusa dele é a mesma
-- com linha e sem linha. Gravar troca as três marcas. A linha sai com o personagem.
--
-- Só acrescenta. Roda numa transação e pode rodar de novo. A chave estrangeira espera quem grava em `personagens`;
-- quem lê não espera. Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `personagem-dano-volta.sql`. Confere: `personagem-dano-confere.sql`.

begin;
set local lock_timeout = '5s';

-- O teto de cada marca é o do motor (`MARK_MAX` do `centelha-grid`): todo dano do combate cabe, e toda linha entra nele.
create table if not exists public.personagem_dano (
  personagem_id uuid primary key references public.personagens(id) on delete cascade,
  nao_letal     integer not null constraint personagem_dano_nao_letal_check check (nao_letal between 0 and 100000),
  letal         integer not null constraint personagem_dano_letal_check check (letal between 0 and 100000),
  agravado      integer not null constraint personagem_dano_agravado_check check (agravado between 0 and 100000),
  definido_por  uuid references auth.users(id) on delete set null,
  atualizado_em timestamptz not null default now()
);
comment on table public.personagem_dano is
  'As marcas de dano do personagem fora do combate. Sem linha, nenhuma. `definido_por` e `atualizado_em` são do banco.';

-- Quem gravou e quando é o banco que diz. Só nas marcas: apagar a conta de quem gravou esvazia o `definido_por`,
-- e um gatilho em toda mudança poria a conta de volta.
create or replace function public.personagem_dano_carimbo()
returns trigger language plpgsql set search_path = '' as $$
begin
  new.definido_por := auth.uid();
  new.atualizado_em := now();
  return new;
end; $$;
revoke all on function public.personagem_dano_carimbo() from public, anon, authenticated, service_role;

create or replace trigger personagem_dano_carimbo before insert or update of nao_letal, letal, agravado on public.personagem_dano
  for each row execute function public.personagem_dano_carimbo();

alter table public.personagem_dano enable row level security;
revoke all on public.personagem_dano from public, anon, authenticated;
-- O `personagem_id` entra no `update` porque o upsert do PostgREST o repete.
grant select, insert (personagem_id, nao_letal, letal, agravado), update (personagem_id, nao_letal, letal, agravado)
  on public.personagem_dano to authenticated;

drop policy if exists dano_select on public.personagem_dano;
create policy dano_select on public.personagem_dano for select to authenticated
  using (public.dono_do_personagem(personagem_id) = (select auth.uid()) or public.eh_mestre(public.mesa_do_personagem(personagem_id)));
drop policy if exists dano_insert on public.personagem_dano;
create policy dano_insert on public.personagem_dano for insert to authenticated
  with check (public.dono_do_personagem(personagem_id) = (select auth.uid()) or public.eh_mestre(public.mesa_do_personagem(personagem_id)));
drop policy if exists dano_update on public.personagem_dano;
create policy dano_update on public.personagem_dano for update to authenticated
  using (public.dono_do_personagem(personagem_id) = (select auth.uid()) or public.eh_mestre(public.mesa_do_personagem(personagem_id)));

-- Só da função do servidor, ao pôr a peça: as marcas do personagem, zeradas se não há linha. Nulo se ele não é da mesa ou não existe.
create or replace function public.personagem_dano_na_mesa(p_mesa uuid, p_personagem uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
  select jsonb_build_object('nao_letal', coalesce(d.nao_letal, 0), 'letal', coalesce(d.letal, 0), 'agravado', coalesce(d.agravado, 0))
    from public.personagens p left join public.personagem_dano d on d.personagem_id = p.id
   where p.id = p_personagem and p.mesa_id = p_mesa;
$$;
revoke all on function public.personagem_dano_na_mesa(uuid, uuid) from public, anon, authenticated;
grant execute on function public.personagem_dano_na_mesa(uuid, uuid) to service_role;

notify pgrst, 'reload schema';
commit;
