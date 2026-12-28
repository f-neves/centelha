-- Desfaz `admin-ultimo.sql`: o único admin volta a poder apagar a própria conta e deixar o site sem nenhum.
-- Espera quem usa `admins`, até para ler; em 5 s dá erro e nada muda.
begin;
set local lock_timeout = '5s';
drop trigger if exists admins_ultimo on public.admins;
drop function if exists public.admins_ultimo();
notify pgrst, 'reload schema';
commit;
