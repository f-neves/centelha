-- O que falta ao molde (`apoio.sql`) para as migrações que tocam no site: os admins, o `xp_inicial` e as políticas
-- de `mesas` e de `personagens`, com as mesmas definições do projeto real (lidas em 27/12/2026). Só para o teste.
alter table public.mesas add column xp_inicial integer not null default 0;

create function public.eh_membro(m uuid) returns boolean language sql security definer stable set search_path = public as $$
  select exists (select 1 from public.mesa_membros where mesa_id = m and user_id = auth.uid());
$$;
create function public.eh_mestre(m uuid) returns boolean language sql security definer stable set search_path = public as $$
  select exists (select 1 from public.mesa_membros where mesa_id = m and user_id = auth.uid() and papel = 'mestre');
$$;
create policy mesas_select on public.mesas for select using (mestre_id = (select auth.uid()) or public.eh_membro(id));
create policy mesas_update on public.mesas for update to authenticated using (public.eh_mestre(id));
create policy mesas_delete on public.mesas for delete using (mestre_id = (select auth.uid()));

create function public.dono_do_personagem(p uuid) returns uuid language sql security definer stable set search_path = public as $$
  select dono_id from public.personagens where id = p;
$$;
create function public.mesa_do_personagem(p uuid) returns uuid language sql security definer stable set search_path = public as $$
  select mesa_id from public.personagens where id = p;
$$;
create policy pers_select on public.personagens for select using (dono_id = (select auth.uid())
  or (mesa_id is not null and public.eh_mestre(mesa_id)) or (mesa_id is not null and vaga is not null and public.eh_membro(mesa_id)));
create policy pers_update on public.personagens for update
  using ((dono_id = (select auth.uid()) and status = 'rascunho') or (mesa_id is not null and public.eh_mestre(mesa_id)))
  with check ((dono_id = (select auth.uid()) and status = 'rascunho') or (mesa_id is not null and public.eh_mestre(mesa_id)));
create policy pers_delete on public.personagens for delete using (dono_id = (select auth.uid()) or (mesa_id is not null and public.eh_mestre(mesa_id)));

create table public.admins (user_id uuid primary key references auth.users(id) on delete cascade);
alter table public.admins enable row level security;
create policy admins_select on public.admins for select using (user_id = (select auth.uid()));
create function public.eh_admin() returns boolean language sql security definer stable set search_path = public as $$
  select exists (select 1 from public.admins where user_id = auth.uid());
$$;
-- Sem o nome e o e-mail, que o `auth.users` do molde não tem.
create function public.admin_listar_contas() returns table (id uuid, is_admin boolean) language sql security definer set search_path = public as $$
  select u.id, exists (select 1 from public.admins a where a.user_id = u.id) from auth.users u where public.eh_admin();
$$;
create function public.admin_excluir_conta(p_uid uuid) returns void language plpgsql security definer set search_path = public as $$
begin
  if not public.eh_admin() then raise exception 'nao permitido'; end if;
  delete from auth.users where id = p_uid;
end; $$;
alter table auth.users add column encrypted_password text, add column updated_at timestamptz;
create function public.admin_definir_senha(p_uid uuid, p_senha text) returns void language plpgsql security definer set search_path = public, extensions as $$
begin
  if not public.eh_admin() then raise exception 'nao permitido'; end if;
  if length(coalesce(p_senha, '')) < 6 then raise exception 'senha curta (min. 6)'; end if;
  update auth.users
     set encrypted_password = crypt(p_senha, gen_salt('bf', 10)),
         updated_at = now()
   where id = p_uid;
  if not found then raise exception 'conta nao encontrada'; end if;
end; $$;
create function public.excluir_minha_conta() returns void language plpgsql security definer set search_path = public as $$
begin
  if auth.uid() is null then raise exception 'nao autenticado'; end if;
  delete from auth.users where id = auth.uid();
end; $$;

create schema t;
create function t.ok(p boolean, p_o_que text) returns void language plpgsql as $$
begin if p is not true then raise exception 'FALHOU: %', p_o_que; end if; end $$;
-- As contas: 1 e 2, ..., pelo fim do uuid.
create function t.u(n int) returns uuid language sql immutable as $$
  select ('aaaaaaaa-0000-0000-0000-' || lpad(n::text, 12, '0'))::uuid $$;
-- Roda um comando como a conta `n` (0 é quem não entrou) e devolve o primeiro valor, ou "código: mensagem".
create function t.de(n int, p_sql text) returns text language plpgsql as $$
declare r text;
begin
  perform set_config('request.jwt.claims', case when n = 0 then '' else json_build_object('sub', t.u(n))::text end, true);
  execute 'set local role ' || case when n = 0 then 'anon' else 'authenticated' end;
  begin
    execute p_sql into r;
  exception when others then r := sqlstate || ': ' || sqlerrm;
  end;
  reset role;
  perform set_config('request.jwt.claims', '', true);
  return r;
end $$;
