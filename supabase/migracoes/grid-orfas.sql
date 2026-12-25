-- =====================================================================
-- Centelha · As imagens órfãs do balde `grid-pecas`: a lista que o servidor apaga.
--
-- Só acrescenta uma função, que lê e não apaga: o Supabase não deixa apagar arquivo por SQL.
-- Quem apaga é a `mesa-intencao`, pelo serviço de arquivos, e só com o segredo `MESA_VARREDURA`.
--
-- É órfã a imagem que ninguém mais alcança:
--   1. a do combate que não existe mais (foi apagado, ou a mesa foi);
--   2. a do combate que quem o abriu já não mestra, se nenhuma peça a usa e o grupo não a vê.
-- Fica a imagem sem uso do combate vivo, encerrado ou não, que ainda tem o seu Mestre: ele pode
-- escolhê-la de novo, e pode apagá-la. Fica também a de menos de 24 horas, e o que não tem o
-- nome `<combate>/<uuid>.webp`.
--
-- Vem depois de `grid-balde.sql`. Idempotente, numa transação. O desfazer está em
-- `grid-orfas-volta.sql`; a conferência, em `grid-orfas-confere.sql`.
-- =====================================================================

begin;

-- O Mestre se confere uma vez por combate, e não por imagem. O combate apagado vem nulo da junção:
-- não tem Mestre, escolha nem vista, e passa nas três condições. O nome fora da forma não tem
-- combate, e a junção final o deixa de fora.
create or replace function public.grid_imagens_orfas(p_limite integer)
returns text[] language sql stable security definer set search_path = '' as $$
  with imagens as materialized (
    select i.name, i.created_at, public.grid_combate_da_imagem(i.name) as combate
      from storage.objects i
     where i.bucket_id = 'grid-pecas' and i.created_at < now() - interval '24 hours'),
  sem_mestre as materialized (
    select d.combate
      from (select distinct combate from imagens) d
      left join public.grid_combate c on c.id = d.combate
     where not public.grid_eh_mestre(c.mesa_id, c.mestre_id))
  select coalesce(array_agg(x.name order by x.created_at, x.name), '{}')
    from (
      select o.name, o.created_at
        from imagens o join sem_mestre s on s.combate = o.combate
       where not exists (select 1 from public.grid_aparencia a
                          where a.combate_id = o.combate and a.arte_ref = o.name)
         and not exists (select 1 from public.grid_vista_peca v
                          where v.combate_id = o.combate and v.arte = o.name)
       order by o.created_at, o.name
       limit least(greatest(coalesce(p_limite, 0), 0), 100)) x;
$$;

revoke execute on function public.grid_imagens_orfas(integer) from public, anon, authenticated;
grant execute on function public.grid_imagens_orfas(integer) to service_role;

commit;

notify pgrst, 'reload schema';
