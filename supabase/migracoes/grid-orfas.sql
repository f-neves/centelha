-- =====================================================================
-- Centelha · As imagens órfãs do balde `grid-pecas`: a lista que o servidor apaga.
--
-- Só acrescenta uma função, que lê e não apaga: o Supabase não deixa apagar arquivo por SQL.
-- Quem apaga é a `mesa-intencao`, pelo serviço de arquivos, e só com o segredo `MESA_VARREDURA`.
--
-- É órfã só a imagem do combate que não existe mais (foi apagado, ou a mesa foi): o id é sorteado
-- e não volta, então ela não ganha uso entre esta lista e o apagar. A do combate que existe fica,
-- mesmo sem uso e mesmo com o Mestre fora da mesa: ele pode voltar e escolhê-la. Fica também a de
-- menos de 24 horas, e o que não tem o nome `<combate>/<uuid>.webp`.
--
-- Vem depois de `grid-balde.sql`. Idempotente, numa transação. O desfazer está em
-- `grid-orfas-volta.sql`; a conferência, em `grid-orfas-confere.sql`.
-- =====================================================================

begin;

-- O `offset 0` faz o combate de cada imagem ser lido do nome uma vez só.
create or replace function public.grid_imagens_orfas(p_limite integer)
returns text[] language sql stable security definer set search_path = '' as $$
  select coalesce(array_agg(x.name order by x.created_at, x.name), '{}')
    from (
      select i.name, i.created_at
        from (select o.name, o.created_at, public.grid_combate_da_imagem(o.name) as combate
                from storage.objects o
               where o.bucket_id = 'grid-pecas' and o.created_at < now() - interval '24 hours'
              offset 0) i
       where i.combate is not null
         and not exists (select 1 from public.grid_combate c where c.id = i.combate)
       order by i.created_at, i.name
       limit least(greatest(coalesce(p_limite, 0), 0), 100)) x;
$$;

revoke execute on function public.grid_imagens_orfas(integer) from public, anon, authenticated;
grant execute on function public.grid_imagens_orfas(integer) to service_role;

commit;

notify pgrst, 'reload schema';
