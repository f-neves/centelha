-- Desfaz `admin-promover.sql`: a função sai e o histórico se APAGA. Quem foi promovido SEGUE admin: confira `admins`
-- antes e tire por SQL quem não deve ficar.
begin;
set local lock_timeout = '5s';
drop function if exists public.admin_definir_admin(uuid, boolean);
drop table if exists public.admin_mudancas;
notify pgrst, 'reload schema';
commit;
