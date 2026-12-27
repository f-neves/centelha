-- O último admin não sai: um gatilho em `admins` recusa apagar a única linha que há.
--
-- A `admin_definir_admin` já recusa tirar o último. Faltava a conta que se apaga: a linha de `admins` ia junto, e o
-- site ficava sem nenhum admin. Agora o apagar inteiro é recusado, com `ultimo_admin` (`PT409`), seja pela
-- `excluir_minha_conta`, pela `admin_excluir_conta` ou pelo painel do Supabase: promova outra conta antes.
--
-- Só acrescenta. Roda numa transação e pode rodar de novo. Não depende de `admin-promover.sql`. Espera quem grava em
-- `admins`; quem lê não espera. Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `admin-ultimo-volta.sql`. Confere: `admin-ultimo-confere.sql`.

begin;
set local lock_timeout = '5s';

create or replace function public.admins_ultimo()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  -- Um apagar por vez: sem isto, dois admins que apagam as contas ao mesmo tempo veem um ao outro, e os dois saem.
  perform pg_advisory_xact_lock(hashtextextended('public.admins', 0));
  if not exists (select 1 from public.admins where user_id <> old.user_id) then
    raise exception 'ultimo_admin' using errcode = 'PT409';
  end if;
  return old;
end; $$;
revoke all on function public.admins_ultimo() from public, anon, authenticated, service_role;

create or replace trigger admins_ultimo before delete on public.admins
  for each row execute function public.admins_ultimo();

notify pgrst, 'reload schema';
commit;
