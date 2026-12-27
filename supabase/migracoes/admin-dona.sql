-- A conta dona do site: um admin que nenhum outro tira, apaga nem troca a senha.
--
-- `admins.dona` marca no máximo uma. Só o SQL do dono do banco a põe ou tira: `admins` segue sem política de escrita,
-- e nenhuma função muda a marca. Quem é marcado aqui é o único admin que houver, e o arquivo não diz quem é. Com
-- mais de um admin e nenhuma dona, ou sem admin nenhum, a migração dá erro e nada muda.
--
-- Muda uma função do site: a `admin_definir_senha`, que passava para qualquer admin, passa só para a conta dona. É
-- a que o botão "Definir senha" do site em Astro chama.
--
-- Roda numa transação e pode rodar de novo: com a dona já marcada, a marca fica onde está. Espera quem usa `admins`,
-- até para ler (o `eh_admin` lê). Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `admin-dona-volta.sql`. Confere: `admin-dona-confere.sql`.

begin;
set local lock_timeout = '5s';

alter table public.admins add column if not exists dona boolean not null default false;
create unique index if not exists admins_uma_dona on public.admins (dona) where dona;

do $$
begin
  if not exists (select 1 from public.admins where dona) then
    if (select count(*) from public.admins) <> 1 then
      raise exception 'sem dona e com % admins: marque a dona por SQL, com esta migração parada', (select count(*) from public.admins);
    end if;
    update public.admins set dona = true;
  end if;
end $$;

-- Recusa apagar a linha da dona, por qualquer caminho: tirar o admin, apagar a conta, o painel do Supabase. A própria
-- dona também não se apaga: antes, por SQL, passe a marca a outra conta ou a tire.
create or replace function public.admins_dona()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  if old.dona then
    raise exception 'conta_dona' using errcode = 'PT409';
  end if;
  return old;
end; $$;
revoke all on function public.admins_dona() from public, anon, authenticated, service_role;
create or replace trigger admins_dona before delete on public.admins
  for each row execute function public.admins_dona();

-- Qual é a conta dona, para a tela dizer por que o botão está apagado. Só responde a um admin: aos outros, nulo.
create or replace function public.admin_conta_dona()
returns uuid language sql stable security definer set search_path = '' as $$
  select user_id from public.admins where dona and public.eh_admin();
$$;
revoke all on function public.admin_conta_dona() from public, anon, authenticated, service_role;
grant execute on function public.admin_conta_dona() to authenticated;

-- A de sempre, com uma recusa a mais.
create or replace function public.admin_definir_senha(p_uid uuid, p_senha text)
returns void language plpgsql security definer set search_path = public, extensions as $$
begin
  if not public.eh_admin() then raise exception 'nao permitido'; end if;
  if not exists (select 1 from public.admins where user_id = auth.uid() and dona) then
    raise exception 'só a conta dona do site define a senha de outra conta';
  end if;
  if length(coalesce(p_senha, '')) < 6 then raise exception 'senha curta (min. 6)'; end if;
  update auth.users
     set encrypted_password = crypt(p_senha, gen_salt('bf', 10)),
         updated_at = now()
   where id = p_uid;
  if not found then raise exception 'conta nao encontrada'; end if;
end; $$;

notify pgrst, 'reload schema';
commit;
