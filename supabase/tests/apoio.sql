-- O MOLDE do projeto real, só para o teste: o mínimo do que `grid-mesa.sql`
-- toca no Supabase e no site atual. Não é o esquema do site (que vive no
-- projeto real); só as colunas e os papéis de que as tabelas novas dependem,
-- no formato do site (`mesas`, `mesa_membros`, `personagens`).
--
-- O que o Supabase põe e o teste repete de propósito: os papéis, o esquema
-- `auth` com `auth.uid()`, e os PRIVILÉGIOS PADRÃO do esquema `public` (tudo
-- para `anon`, `authenticated` e `service_role` em tabela e função nova). É
-- com eles que o `revoke` de `grid-mesa.sql` se prova.

do $$
begin
  if not exists (select 1 from pg_roles where rolname = 'anon') then
    create role anon nologin noinherit;
  end if;
  if not exists (select 1 from pg_roles where rolname = 'authenticated') then
    create role authenticated nologin noinherit;
  end if;
  if not exists (select 1 from pg_roles where rolname = 'service_role') then
    create role service_role nologin noinherit bypassrls;
  end if;
end $$;

create schema if not exists auth;
create table if not exists auth.users (id uuid primary key);

-- A mesma definição do Supabase.
create or replace function auth.uid() returns uuid language sql stable as $$
  select coalesce(
    nullif(current_setting('request.jwt.claim.sub', true), ''),
    (nullif(current_setting('request.jwt.claims', true), '')::jsonb ->> 'sub')
  )::uuid
$$;

grant usage on schema public to anon, authenticated, service_role;
grant usage on schema auth to anon, authenticated, service_role;
grant execute on function auth.uid() to anon, authenticated, service_role;

alter default privileges in schema public grant all on tables to anon, authenticated, service_role;
alter default privileges in schema public grant all on sequences to anon, authenticated, service_role;
alter default privileges in schema public grant all on functions to anon, authenticated, service_role;

-- pgcrypto no esquema `extensions`, como no Supabase (o `gen_random_bytes` da
-- chave do combate vive lá).
create schema if not exists extensions;
grant usage on schema extensions to anon, authenticated, service_role;
create extension if not exists pgcrypto with schema extensions;

-- O Realtime, só o que o Grid usa: a tabela `realtime.messages` (RLS ligada, como
-- no Supabase), o `realtime.topic()` (o tópico em que o cliente entrou; aqui, uma
-- variável de sessão que o teste ajusta) e o `realtime.send` (que no Supabase
-- grava a mensagem na mesma transação; aqui só grava na tabela, com o `id` que o
-- de verdade acrescenta ao payload). Não é o servidor
-- do Realtime: prova a lógica das políticas e que a mensagem só existe se a
-- transação passa. O resto fica para a prova real.
create schema if not exists realtime;
grant usage on schema realtime to anon, authenticated, service_role;
create table if not exists realtime.messages (
  id          uuid primary key default gen_random_uuid(),
  topic       text not null,
  extension   text not null,
  event       text,
  payload     jsonb,
  private     boolean default false,
  inserted_at timestamptz not null default now(),
  -- Só do molde: a ordem de saída das mensagens de uma transação.
  ordem       bigint generated always as identity
);
alter table realtime.messages enable row level security;
grant select, insert on realtime.messages to authenticated;

create or replace function realtime.topic() returns text language sql stable as $$
  select nullif(current_setting('realtime.topic', true), '')::text
$$;

create or replace function realtime.send(payload jsonb, event text, topic text, private boolean default true)
returns void language plpgsql as $$
declare novo uuid := gen_random_uuid();
begin
  -- Como o do Supabase (lido no projeto real em 20/12/2026): o payload que é
  -- objeto e não traz `id` ganha um, o da linha.
  insert into realtime.messages (id, topic, extension, event, payload, private)
  values (novo, topic, 'broadcast', event,
          case when jsonb_typeof(payload) <> 'object' or payload ? 'id' then payload
               else jsonb_set(payload, '{id}', to_jsonb(novo)) end,
          private);
end $$;

-- O Storage, só o que o Grid usa, com as colunas, as concessões, o gatilho que barra apagar
-- por SQL e as políticas do site, como no projeto real (lido em 23/12/2026). Não é o serviço
-- de arquivos: prova a lógica das políticas. O limite de tamanho e o tipo quem confere é o
-- serviço, e ficam para a prova real.
create schema if not exists storage;
grant usage on schema storage to anon, authenticated, service_role;
create table if not exists storage.buckets (
  id                 text primary key,
  name               text not null unique,
  public             boolean default false,
  file_size_limit    bigint,
  allowed_mime_types text[]
);
create table if not exists storage.objects (
  id         uuid primary key default gen_random_uuid(),
  bucket_id  text references storage.buckets(id),
  name       text,
  owner_id   text,
  metadata   jsonb,
  created_at timestamptz default now(),
  unique (bucket_id, name)
);
alter table storage.buckets enable row level security;
alter table storage.objects enable row level security;
grant all on storage.buckets, storage.objects to anon, authenticated, service_role;
create or replace function storage.foldername(name text) returns text[] language sql immutable as $$
  select (string_to_array(name, '/'))[1 : array_length(string_to_array(name, '/'), 1) - 1]
$$;
create or replace function storage.protect_delete() returns trigger language plpgsql as $$
begin
  if coalesce(current_setting('storage.allow_delete_query', true), 'false') != 'true' then
    raise exception 'Direct deletion from storage tables is not allowed. Use the Storage API instead.'
      using errcode = '42501';
  end if;
  return null;
end $$;
create or replace trigger protect_objects_delete before delete on storage.objects
  for each statement execute function storage.protect_delete();
create or replace trigger protect_buckets_delete before delete on storage.buckets
  for each statement execute function storage.protect_delete();
insert into storage.buckets (id, name, public, file_size_limit) values
  ('itens', 'itens', true, 2097152), ('mesa', 'mesa', false, null) on conflict do nothing;
drop policy if exists itens_leitura on storage.objects;
create policy itens_leitura on storage.objects for select using (bucket_id = 'itens');
drop policy if exists itens_envio on storage.objects;
create policy itens_envio on storage.objects for insert to authenticated
  with check (bucket_id = 'itens' and (storage.foldername(name))[1] = auth.uid()::text);

-- Só para os testes da função: o que o canal dos jogadores recebeu (o PostgREST
-- não expõe o esquema `realtime`). Não existe no projeto real.
create or replace function public.teste_canal(p_combate uuid) returns jsonb
language sql stable security definer as $$
  select coalesce(jsonb_agg(jsonb_build_object(
           'topico', m.topic, 'evento', m.event, 'privado', m.private, 'payload', m.payload)
           order by m.ordem), '[]'::jsonb)
    from realtime.messages m
   where m.topic like '%' || p_combate::text || '%' and m.topic not like '%:mestre'
$$;

-- Também só para os testes da função: um comando como o dono do banco, para pôr o
-- estado que o servidor não pode pôr (o N das fixtures, a chave do combate) e ler o
-- que ele não pode ler. Só o `service_role` a executa. Não existe no projeto real.
create or replace function public.teste_sql(p_comando text) returns jsonb
language plpgsql security definer as $$
declare r jsonb;
begin
  if p_comando ~* '^\s*select' then
    execute 'select coalesce(jsonb_agg(to_jsonb(x)), ''[]''::jsonb) from (' || p_comando || ') x' into r;
    return r;
  end if;
  execute p_comando;
  return null;
end $$;
revoke execute on function public.teste_sql(text) from public, anon, authenticated;

-- O site atual (formato de migracao.sql).
create table if not exists public.mesas (
  id        uuid primary key default gen_random_uuid(),
  nome      text not null,
  mestre_id uuid not null references auth.users(id) on delete cascade,
  criado_em timestamptz not null default now()
);

create table if not exists public.mesa_membros (
  mesa_id   uuid not null references public.mesas(id) on delete cascade,
  user_id   uuid not null references auth.users(id) on delete cascade,
  papel     text not null check (papel in ('mestre', 'jogador')),
  entrou_em timestamptz not null default now(),
  primary key (mesa_id, user_id)
);

create table if not exists public.personagens (
  id      uuid primary key default gen_random_uuid(),
  dono_id uuid not null references auth.users(id) on delete cascade,
  mesa_id uuid references public.mesas(id) on delete set null, -- como no site: a ficha sobrevive à mesa
  nome    text not null default '',
  ficha   jsonb not null default '{}'::jsonb,
  status  text not null default 'rascunho',
  vaga    text
);

-- O site atual guarda leitura própria em `mesas` e `mesa_membros` por RLS; a
-- das tabelas novas não depende dela (as funções são `security definer`).
alter table public.mesas enable row level security;
alter table public.mesa_membros enable row level security;
alter table public.personagens enable row level security;
