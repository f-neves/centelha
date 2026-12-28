-- Desfaz `admin-dona.sql`: a marca se APAGA, e TODO admin volta a trocar a senha de qualquer conta, a da dona também.
-- Com mais de um admin, confira `admins` antes. A `admin_definir_senha` volta ao corpo de antes, letra por letra.
-- Espera quem usa `admins`, até para ler; em 5 s dá erro e nada muda.
begin;
set local lock_timeout = '5s';
create or replace function public.admin_definir_senha(p_uid uuid, p_senha text)
returns void language plpgsql security definer set search_path = public, extensions as $$
begin
  if not public.eh_admin() then raise exception 'nao permitido'; end if;
  if length(coalesce(p_senha, '')) < 6 then raise exception 'senha curta (min. 6)'; end if;
  update auth.users
     set encrypted_password = crypt(p_senha, gen_salt('bf', 10)),
         updated_at = now()
   where id = p_uid;
  if not found then raise exception 'conta nao encontrada'; end if;
end; $$;
drop function if exists public.admin_conta_dona();
drop trigger if exists admins_dona on public.admins;
drop function if exists public.admins_dona();
drop index if exists public.admins_uma_dona;
alter table public.admins drop column if exists dona;
notify pgrst, 'reload schema';
commit;
