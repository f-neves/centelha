-- A imagem-guia do Mestre (ADR 0023, parte 6): o balde privado `mapas-guia` e a tabela `grid_guia`, dos lugares nele.
--
-- O caminho é `<mesa>/<arquivo>.webp`, com dois uuid. O desenho guarda o do arquivo; o banco não lê o desenho, só procura
-- esse uuid no texto dele antes de deixar apagar.
--   ler, listar   os Mestres da mesa. Ninguém assina um endereço, que valeria também para quem o recebesse.
--   enviar        o Mestre que pediu o lugar em `grid_reservar_guia`, pelo envio comum, em até 10 minutos.
--   trocar        ninguém: imagem nova, nome novo.
--   apagar        os Mestres da mesa, e só o que nenhum desenho dela usa.
-- A mesa apagada não leva os arquivos: só quem enviou os lê, lista e apaga. Eles seguem contando no teto da conta.
--
-- **Por que o lugar se pede antes.** A política não consegue contar direito os envios que chegam juntos: o serviço de arquivos
-- a confere numa transação que desfaz, e grava depois. Aqui quem conta é a reserva, com trava, e cada uma vale um nome, que só
-- entra uma vez. O envio entra em até 10 minutos, e o lugar sem arquivo só
-- deixa de contar aos 11: nenhum escapa da conta.
--
-- Depois de `grid-desenhos.sql`. Só acrescenta: os outros baldes e as políticas deles ficam como estão. Roda numa transação e
-- pode rodar de novo. Em 5 s de espera dá erro e nada é aplicado: rode de novo.
-- Volta: `grid-guia-volta.sql`, que se recusa com arquivo no balde. Conta: `grid-guia-contar.sql`. Confere: `grid-guia-confere.sql`.

begin;
set local lock_timeout = '5s';

insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('mapas-guia', 'mapas-guia', false, 3145728, array['image/webp'])
on conflict (id) do update
  set public = excluded.public,
      file_size_limit = excluded.file_size_limit,
      allowed_mime_types = excluded.allowed_mime_types;

create table if not exists public.grid_guia (
  arquivo   uuid primary key,
  -- Sem chave para `mesas`: com ela, apagar a mesa tiraria a linha e o arquivo sairia da conta de quem enviou.
  mesa_id   uuid not null,
  dono      uuid not null,
  -- O que o envio disse que teria. O arquivo maior que isto não entra.
  bytes     integer not null constraint grid_guia_bytes_check check (bytes between 1 and 3145728),
  criado_em timestamptz not null default now()
);
create index if not exists grid_guia_mesa_idx on public.grid_guia (mesa_id);
create index if not exists grid_guia_dono_idx on public.grid_guia (dono);
comment on table public.grid_guia is
  'Os lugares no balde `mapas-guia`: um por arquivo enviado ou por enviar. Só as funções `grid_*_guia` a leem e gravam.';

alter table public.grid_guia enable row level security;
revoke all on table public.grid_guia from public, anon, authenticated, service_role;

-- A mesa do caminho, ou nulo se ele não tem a forma certa.
create or replace function public.grid_mesa_da_guia(p_nome text)
returns uuid language sql immutable set search_path = '' as $$
  select case when p_nome ~ '^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\.webp$'
              then left(p_nome, 36)::uuid end;
$$;

-- Pede o lugar de um arquivo e devolve o caminho do envio. O mesmo pedido de novo devolve o mesmo caminho e renova o prazo.
-- As travas são da mesa e da conta, sempre nesta ordem: dos pedidos que chegam juntos, cada um conta já com os outros.
create or replace function public.grid_reservar_guia(p_mesa uuid, p_arquivo uuid, p_bytes integer)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare eu uuid := auth.uid(); n bigint; dela bigint; da_conta bigint;
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  if p_arquivo is null or p_bytes is null or p_bytes < 1 then
    raise exception 'guia_invalida' using errcode = '22023';
  end if;
  if p_bytes > 3145728 then
    raise exception 'guia_grande' using errcode = 'PT413';
  end if;
  perform pg_advisory_xact_lock(hashtextextended('grid_guia:' || p_mesa::text, 0));
  perform pg_advisory_xact_lock(hashtextextended('grid_guia:conta:' || eu::text, 0));

  -- O lugar vencido e sem arquivo se perde. O minuto a mais é do envio aceito no fim do prazo, que ainda se grava.
  delete from public.grid_guia g
   where (g.mesa_id = p_mesa or g.dono = eu) and g.criado_em <= now() - interval '11 minutes'
     and not exists (select 1 from storage.objects o
                      where o.bucket_id = 'mapas-guia' and o.name = g.mesa_id || '/' || g.arquivo || '.webp');

  update public.grid_guia g set criado_em = now()
   where g.arquivo = p_arquivo and g.mesa_id = p_mesa and g.dono = eu and g.bytes = p_bytes;
  if not found then
    select count(*), coalesce(sum(g.bytes), 0) into n, dela from public.grid_guia g where g.mesa_id = p_mesa;
    select coalesce(sum(g.bytes), 0) into da_conta from public.grid_guia g where g.dono = eu;
    if n >= 20 then
      raise exception 'guias_demais' using errcode = 'PT413';
    elsif dela + p_bytes > 40 * 1048576 then
      raise exception 'mesa_cheia' using errcode = 'PT413';
    elsif da_conta + p_bytes > 100 * 1048576 then
      raise exception 'conta_cheia' using errcode = 'PT413';
    end if;
    insert into public.grid_guia (arquivo, mesa_id, dono, bytes) values (p_arquivo, p_mesa, eu, p_bytes)
      on conflict (arquivo) do nothing;
    if not found then
      raise exception 'id_recusado' using errcode = 'PT409';
    end if;
  end if;
  return jsonb_build_object('caminho', p_mesa || '/' || p_arquivo || '.webp');
end;
$$;

-- Ler e listar: o Mestre da mesa ou, com ela já apagada, quem enviou. A resposta é a mesma, falso, para o arquivo que não
-- existe e para o dos outros.
create or replace function public.grid_guia_minha(p_nome text)
returns boolean language sql stable security definer set search_path = '' as $$
  select coalesce(
    coalesce(current_setting('storage.operation', true), '') not like 'storage.object.sign%'
    and (public.grid_sou_mestre(i.mesa)
      or (exists (select 1 from public.grid_guia g
                   where g.mesa_id = i.mesa and g.arquivo = substr(p_nome, 38, 36)::uuid and g.dono = auth.uid())
          and not exists (select 1 from public.mesas m where m.id = i.mesa))), false)
    from (select public.grid_mesa_da_guia(p_nome) as mesa) i
   where i.mesa is not null;
$$;

-- Enviar. `p_dados` é o `metadata` da linha: o tipo vem sempre, e o tamanho só falta na conferência de antes de o arquivo
-- chegar. Só o envio comum, como em `grid_cabe_imagem`: a cópia, o endereço assinado, o envio retomável e o do protocolo S3
-- não passam pelas conferências daqui nem do balde.
create or replace function public.grid_cabe_guia(p_nome text, p_dados jsonb)
returns boolean language plpgsql stable security definer set search_path = '' as $$
declare m uuid := public.grid_mesa_da_guia(p_nome);
begin
  if m is null or not public.grid_sou_mestre(m)
     or current_setting('storage.operation', true) is distinct from 'storage.object.upload'
     or p_dados->>'mimetype' is distinct from 'image/webp' then
    return false;
  end if;
  return exists (
    select 1 from public.grid_guia g
     where g.mesa_id = m and g.arquivo = substr(p_nome, 38, 36)::uuid and g.dono = auth.uid()
       and g.criado_em > now() - interval '10 minutes'
       and coalesce((p_dados->>'size')::bigint, 0) <= g.bytes);
end;
$$;

-- Apagar: posso ler, e nenhum desenho da mesa traz o uuid dele. O texto não se interpreta: na dúvida, o arquivo fica.
create or replace function public.grid_guia_livre(p_nome text)
returns boolean language sql stable security definer set search_path = '' as $$
  select public.grid_guia_minha(p_nome)
     and not exists (select 1 from public.grid_desenho d
                      where d.mesa_id = public.grid_mesa_da_guia(p_nome) and strpos(d.texto, substr(p_nome, 38, 36)) > 0);
$$;

revoke execute on function public.grid_mesa_da_guia(text), public.grid_reservar_guia(uuid, uuid, integer),
  public.grid_guia_minha(text), public.grid_cabe_guia(text, jsonb), public.grid_guia_livre(text)
  from public, anon, authenticated, service_role;
-- As políticas rodam como quem pede.
grant execute on function public.grid_reservar_guia(uuid, uuid, integer), public.grid_guia_minha(text),
  public.grid_cabe_guia(text, jsonb), public.grid_guia_livre(text) to authenticated;

drop policy if exists grid_guia_le on storage.objects;
create policy grid_guia_le on storage.objects
  for select to authenticated
  using (bucket_id = 'mapas-guia' and public.grid_guia_minha(name));

drop policy if exists grid_guia_envia on storage.objects;
create policy grid_guia_envia on storage.objects
  for insert to authenticated
  with check (bucket_id = 'mapas-guia' and public.grid_cabe_guia(name, metadata));

drop policy if exists grid_guia_apaga on storage.objects;
create policy grid_guia_apaga on storage.objects
  for delete to authenticated
  using (bucket_id = 'mapas-guia' and public.grid_guia_livre(name));

notify pgrst, 'reload schema';

commit;
