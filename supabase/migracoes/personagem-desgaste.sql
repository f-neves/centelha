-- O Desgaste de cada personagem, de 0 a 4: a tabela `personagem_desgaste`, uma linha por personagem.
--
-- Fica fora da ficha porque muda durante a sessão, e a ficha aprovada só o Mestre edita. Sem linha vale 0.
-- Lê quem já lê a ficha: a política pergunta à de `personagens`, e muda junto com ela. Grava o dono do personagem,
-- em qualquer estado da ficha e também sem mesa, e o Mestre da mesa em que ele está. A linha sai com o personagem.
--
-- Só acrescenta. Roda numa transação e pode rodar de novo. A chave estrangeira espera quem grava em `personagens`;
-- quem lê não espera. Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `personagem-desgaste-volta.sql`. Confere: `personagem-desgaste-confere.sql`.

begin;
set local lock_timeout = '5s';

create table if not exists public.personagem_desgaste (
  personagem_id uuid primary key references public.personagens(id) on delete cascade,
  degrau        integer not null constraint personagem_desgaste_degrau_check check (degrau between 0 and 4),
  definido_por  uuid references auth.users(id) on delete set null,
  atualizado_em timestamptz not null default now()
);
comment on table public.personagem_desgaste is
  'O Desgaste do personagem, de 0 a 4. Sem linha vale 0. `definido_por` e `atualizado_em` são do banco.';

-- Quem gravou e quando é o banco que diz. Só no `degrau`: apagar a conta de quem marcou esvazia o `definido_por`,
-- e um gatilho em toda mudança poria a conta de volta.
create or replace function public.personagem_desgaste_carimbo()
returns trigger language plpgsql set search_path = '' as $$
begin
  new.definido_por := auth.uid();
  new.atualizado_em := now();
  return new;
end; $$;
revoke all on function public.personagem_desgaste_carimbo() from public, anon, authenticated, service_role;

create or replace trigger personagem_desgaste_carimbo before insert or update of degrau on public.personagem_desgaste
  for each row execute function public.personagem_desgaste_carimbo();

alter table public.personagem_desgaste enable row level security;
revoke all on public.personagem_desgaste from public, anon, authenticated;
-- O `personagem_id` entra no `update` porque o upsert do PostgREST o repete.
grant select, insert (personagem_id, degrau), update (personagem_id, degrau) on public.personagem_desgaste to authenticated;

drop policy if exists desgaste_select on public.personagem_desgaste;
create policy desgaste_select on public.personagem_desgaste for select to authenticated
  using (exists (select 1 from public.personagens p where p.id = personagem_id));
drop policy if exists desgaste_insert on public.personagem_desgaste;
create policy desgaste_insert on public.personagem_desgaste for insert to authenticated
  with check (public.dono_do_personagem(personagem_id) = (select auth.uid()) or public.eh_mestre(public.mesa_do_personagem(personagem_id)));
drop policy if exists desgaste_update on public.personagem_desgaste;
create policy desgaste_update on public.personagem_desgaste for update to authenticated
  using (public.dono_do_personagem(personagem_id) = (select auth.uid()) or public.eh_mestre(public.mesa_do_personagem(personagem_id)));

notify pgrst, 'reload schema';
commit;
