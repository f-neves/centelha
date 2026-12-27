-- Promover e tirar admin: `admin_definir_admin`, e o histórico em `admin_mudancas`.
--
-- Admin é quem está em `admins`, e só `eh_admin()` responde. Até aqui a tabela só mudava por SQL; agora muda também
-- por esta função, e por mais nada: `admins` segue sem política de escrita.
--
-- Só acrescenta. Roda numa transação e pode rodar de novo; não toca em `admins` nem para ler.
-- Volta: `admin-promover-volta.sql`. Confere: `admin-promover-confere.sql`.

begin;
set local lock_timeout = '5s';

-- Quem mudou, quem foi mudado e quando. Sem chave para `auth.users`: a linha fica quando a conta se apaga.
create table if not exists public.admin_mudancas (
  id          bigint generated always as identity primary key,
  feito_por   uuid not null,
  conta       uuid not null,
  virou_admin boolean not null,
  em          timestamptz not null default now()
);
alter table public.admin_mudancas enable row level security;
-- Os privilégios padrão do Supabase dão tudo a todos: sobra só a leitura, e a política a deixa para o admin.
revoke all on table public.admin_mudancas from public, anon, authenticated, service_role;
grant select on table public.admin_mudancas to authenticated;
drop policy if exists admin_mudancas_select on public.admin_mudancas;
create policy admin_mudancas_select on public.admin_mudancas for select to authenticated
  using ((select public.eh_admin()));

-- Devolve se mudou: repetir o que já é não é erro, e não entra no histórico. As recusas:
--   sem_permissao      quem pede não é admin;
--   pedido_invalido    falta um dos dois;
--   conta_inexistente  não há conta com esse id;
--   ultimo_admin       tirar o único que há, que só pode ser quem pede;
--   a_si_mesmo         tirar-se, havendo outros.
create or replace function public.admin_definir_admin(p_uid uuid, p_admin boolean)
returns boolean language plpgsql security definer set search_path = '' as $$
declare
  eu uuid := auth.uid();
  mudou boolean;
begin
  if eu is null or not public.eh_admin() then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  if p_uid is null or p_admin is null then
    raise exception 'pedido_invalido' using errcode = '22023';
  end if;
  -- A conta antes de `admins`, na mesma ordem de quem apaga uma conta: senão os dois esperam um pelo outro.
  perform 1 from auth.users where id = p_uid for key share;
  if not found then
    raise exception 'conta_inexistente' using errcode = 'PT404';
  end if;
  -- Uma mudança por vez, e nenhuma conta de admin se apaga no meio. Quem só lê não espera.
  lock table public.admins in share row exclusive mode;
  -- De novo: quem pediu pode ter deixado de ser admin enquanto esperava.
  if not public.eh_admin() then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  if p_admin then
    insert into public.admins (user_id) values (p_uid) on conflict (user_id) do nothing;
  else
    if p_uid = eu then
      if (select count(*) from public.admins) = 1 then
        raise exception 'ultimo_admin' using errcode = 'PT409';
      end if;
      raise exception 'a_si_mesmo' using errcode = 'PT409';
    end if;
    -- Quem pede é admin e não é este: sobra sempre um.
    delete from public.admins where user_id = p_uid;
  end if;
  mudou := found;
  if mudou then
    insert into public.admin_mudancas (feito_por, conta, virou_admin) values (eu, p_uid, p_admin);
  end if;
  return mudou;
end; $$;
revoke all on function public.admin_definir_admin(uuid, boolean) from public, anon, authenticated, service_role;
grant execute on function public.admin_definir_admin(uuid, boolean) to authenticated;

notify pgrst, 'reload schema';
commit;
