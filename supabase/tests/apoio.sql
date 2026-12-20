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
  mesa_id uuid not null references public.mesas(id) on delete cascade,
  nome    text not null default ''
);

-- O site atual guarda leitura própria em `mesas` e `mesa_membros` por RLS; a
-- das tabelas novas não depende dela (as funções são `security definer`).
alter table public.mesas enable row level security;
alter table public.mesa_membros enable row level security;
alter table public.personagens enable row level security;
