-- =====================================================================
-- Centelha · O balde das ilustrações das peças (`grid-pecas`).
--
-- Só acrescenta: um balde, quatro funções e três políticas em `storage.objects`, todas
-- presas a este balde. Os baldes e as políticas do site ficam como estão.
--
-- O caminho é `<combate>/<uuid>.webp`, o mesmo que a função exige na arte "outra".
--   ler      qualquer um, pelo endereço exato (balde público). O nome é sorteado.
--   listar   só o Mestre do combate, na pasta dele: o Supabase pede a leitura da linha
--            para apagar. O jogador e quem não entrou não listam nada.
--   enviar   o Mestre do combate aberto, até o teto, só pelo envio comum. Só webp e até 2 MB:
--            o balde confere no envio, e a política, na linha.
--   trocar   ninguém: imagem nova, nome novo.
--   apagar   o Mestre do combate, e só o que nenhuma peça usa, nem a marca que o grupo vê.
--
-- "O Mestre do combate" é o da aparência: quem o abriu, enquanto for `mestre` da mesa.
-- O combate apagado não leva os arquivos: quem enviou ainda os lista e apaga.
--
-- Vem depois de `grid-aviso-encerrar.sql`. Idempotente, numa transação. O desfazer está em
-- `grid-balde-volta.sql`; a conferência, em `grid-balde-confere.sql`.
-- =====================================================================

begin;

-- A política trava a tabela dos arquivos por um instante. Se alguém a segura, em 5 s dá
-- erro e nada é aplicado: rode de novo.
set local lock_timeout = '5s';

insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('grid-pecas', 'grid-pecas', true, 2097152, array['image/webp'])
on conflict (id) do update
  set public = excluded.public,
      file_size_limit = excluded.file_size_limit,
      allowed_mime_types = excluded.allowed_mime_types;

-- O combate do caminho, ou nulo se o caminho não tem a forma certa.
create or replace function public.grid_combate_da_imagem(p_nome text)
returns uuid language sql immutable set search_path = '' as $$
  select case when p_nome ~ '^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\.webp$'
              then left(p_nome, 36)::uuid end;
$$;

-- Do Mestre do combate; ou, com o combate já apagado, de quem enviou. A imagem que não existe
-- não é de ninguém: chamada direto, a função não diz se um combate existe.
create or replace function public.grid_imagem_minha(p_nome text)
returns boolean language sql stable security definer set search_path = '' as $$
  select coalesce(
    public.grid_mestre_do_combate(i.combate)
    or (exists (select 1 from storage.objects o
                 where o.bucket_id = 'grid-pecas' and o.name = p_nome and o.owner_id = auth.uid()::text)
        and not exists (select 1 from public.grid_combate c where c.id = i.combate)), false)
    from (select public.grid_combate_da_imagem(p_nome) as combate) i
   where i.combate is not null;
$$;

-- Os tetos: 100 arquivos e 50 MB por combate, 200 MB por conta (vários combates e mesas).
-- Sem trava: os envios simultâneos veem a mesma conta e passam todos. O teto é contra abuso, e
-- o excesso só se limita pelos pedidos que chegam juntos.
--
-- `p_dados` é o `metadata` da linha. Na primeira conferência de um envio ele vem sem `size`; na
-- que grava, completo.
create or replace function public.grid_cabe_imagem(p_nome text, p_dados jsonb)
returns boolean language plpgsql stable security definer set search_path = '' as $$
declare c uuid := public.grid_combate_da_imagem(p_nome); n bigint; dele bigint; da_conta bigint;
begin
  -- Só o envio comum. O serviço diz a operação nesta variável; vazia ou desconhecida, não passa.
  -- Ficam de fora a cópia, que o balde não confere; o endereço assinado de envio, que vale por
  -- horas e, ao ser usado, não passa por esta política; o envio retomável e o do protocolo S3.
  if current_setting('storage.operation', true) is distinct from 'storage.object.upload' then
    return false;
  end if;
  if p_dados is not null and (p_dados->>'mimetype' is distinct from 'image/webp'
                              or (p_dados->>'size')::bigint > 2097152) then
    return false;
  end if;
  if c is null or not public.grid_mestre_do_combate(c) or public.grid_esta_encerrado(c) then
    return false;
  end if;
  select count(*), coalesce(sum((o.metadata->>'size')::bigint), 0) into n, dele
    from storage.objects o where o.bucket_id = 'grid-pecas' and o.name like c::text || '/%';
  select coalesce(sum((o.metadata->>'size')::bigint), 0) into da_conta
    from storage.objects o where o.bucket_id = 'grid-pecas' and o.owner_id = auth.uid()::text;
  return n < 100 and dele < 50 * 1048576 and da_conta < 200 * 1048576;
end;
$$;

-- Pode apagar: é minha, nenhuma peça do combate a escolheu, e o grupo não a vê, nem numa marca.
create or replace function public.grid_imagem_livre(p_nome text)
returns boolean language sql stable security definer set search_path = '' as $$
  select public.grid_imagem_minha(p_nome)
     and not exists (select 1 from public.grid_aparencia a
                      where a.combate_id = public.grid_combate_da_imagem(p_nome) and a.arte_ref = p_nome)
     and not exists (select 1 from public.grid_vista_peca v
                      where v.combate_id = public.grid_combate_da_imagem(p_nome) and v.arte = p_nome);
$$;

revoke execute on function public.grid_combate_da_imagem(text), public.grid_imagem_minha(text),
  public.grid_cabe_imagem(text, jsonb), public.grid_imagem_livre(text)
  from public, anon, authenticated, service_role;
-- As políticas rodam como quem pede.
grant execute on function public.grid_imagem_minha(text), public.grid_cabe_imagem(text, jsonb),
  public.grid_imagem_livre(text) to authenticated;

drop policy if exists grid_pecas_le on storage.objects;
create policy grid_pecas_le on storage.objects
  for select to authenticated
  using (bucket_id = 'grid-pecas' and public.grid_imagem_minha(name));

drop policy if exists grid_pecas_envia on storage.objects;
create policy grid_pecas_envia on storage.objects
  for insert to authenticated
  with check (bucket_id = 'grid-pecas' and public.grid_cabe_imagem(name, metadata));

drop policy if exists grid_pecas_apaga on storage.objects;
create policy grid_pecas_apaga on storage.objects
  for delete to authenticated
  using (bucket_id = 'grid-pecas' and public.grid_imagem_livre(name));

commit;
