-- Desfaz `mesa-limites.sql`. APAGA os limites que os Mestres puseram. Antes dela, a página que pede a coluna pelo
-- nome sai do ar. Espera quem usa `mesas`, até para ler; em 5 s dá erro e nada muda.
begin;
set local lock_timeout = '5s';
alter table public.mesas drop column if exists limites_criacao;
notify pgrst, 'reload schema';
commit;
