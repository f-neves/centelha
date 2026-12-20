-- =====================================================================
-- Centelha · O banco da vista dos jogadores (ADR 0018, "Consequências").
--
-- SÓ ACRÉSCIMOS. Vem depois de `grid-mesa.sql` (usa as tabelas dele). Nada do
-- site atual é alterado: tabelas, funções e o gatilho começam por `grid_`, e a
-- única coisa fora do prefixo de tabela é UMA política em `realtime.messages`
-- (tabela da plataforma, não do site), com nome `grid_`. Nenhuma função ou
-- tabela de `grid-mesa.sql` é trocada: as novas chamam as velhas por dentro.
--
-- Idempotente. Roda inteiro numa transação: ou entra tudo ou nada.
-- O desfazer está em `grid-vista-volta.sql`; a conferência, em
-- `grid-vista-confere.sql`. A prova (matriz de acesso, gravação, canal, fila)
-- está em `supabase/tests/`.
--
-- O que cada tabela guarda:
--   grid_chave   a chave de 128 bits do combate (`gen_random_bytes(16)`), que
--                permuta o número das peças por audiência (ADR 0018, item 13).
--                Tabela à parte, sem concessão para ninguém, nem para
--                `service_role`: só `grid_carregar_vista` a lê. Uma coluna em
--                `grid_combate` vazaria com qualquer `grant select` ou
--                `to_jsonb(c)` futuro.
--   grid_vista   por combate e audiência: o `aseq`, o `nseq` (versão do nome e da
--                arte), a vista de agora em TEXTO (os bytes do motor) e o
--                `hash_visao`. Hoje só a audiência `jogadores` (a TV usa a mesma).
--   grid_lote    por combate, audiência e `aseq`: o lote em TEXTO e o
--                `hash_visao`. Sem o `seq` do motor e sem a hora: o `seq` conta os
--                eventos escondidos, e a hora denuncia o que o Mestre fez longe.
--
-- Quem lê o quê: o jogador não lê tabela nenhuma. Lê pelas funções
-- `grid_visao_jogador` e `grid_lotes_desde`, e escuta o tópico privado
-- `combate:<id>:jogadores`, que o banco alimenta por `realtime.send` na mesma
-- transação da gravação.
--
-- A POLÍTICA DE `realtime.messages` (a única linha fora de `grid_*`):
--
--   create policy grid_ouvir_combate_jogadores on realtime.messages
--     for select to authenticated
--     using (realtime.messages.extension = 'broadcast'
--            and public.grid_ouve_topico((select realtime.topic())));
--
-- Só `for select` (ninguém envia em `combate:`: só o banco), restrita ao padrão
-- do nosso tópico: `grid_ouve_topico` devolve falso para qualquer outro tópico,
-- sem levantar exceção, então as políticas do site (hoje o canal `mesa:` é
-- público e não passa por aqui) não mudam. A política vale só para canal
-- PRIVADO: a mensagem do banco com `private = true` só alcança quem entra com
-- `private: true`.
-- =====================================================================

begin;

-- ---------------------------------------------------------------- tabelas

create table if not exists public.grid_chave (
  combate_id uuid primary key references public.grid_combate(id) on delete cascade,
  chave      bytea not null check (octet_length(chave) = 16)
);

create table if not exists public.grid_vista (
  combate_id uuid   not null references public.grid_combate(id) on delete cascade,
  audiencia  text   not null check (audiencia in ('jogadores')),
  aseq       bigint not null default 0 check (aseq >= 0),
  nseq       bigint not null default 0 check (nseq >= 0),
  -- 4 MiB: o teto da leitura da vista no motor (`MAX_VIEW_BYTES`).
  vista      text   check (octet_length(vista) between 2 and 4194304),
  hash_visao text   check (hash_visao ~ '^[0-9a-f]{16}$'),
  primary key (combate_id, audiencia),
  -- A vista e o hash andam juntos: os dois, ou nenhum (ainda não houve lote).
  check ((vista is null) = (hash_visao is null))
);

create table if not exists public.grid_lote (
  combate_id uuid   not null,
  audiencia  text   not null,
  aseq       bigint not null check (aseq >= 1),
  -- 8 MiB: o teto da leitura do lote no motor.
  lote       text   not null check (octet_length(lote) between 2 and 8388608),
  hash_visao text   not null check (hash_visao ~ '^[0-9a-f]{16}$'),
  primary key (combate_id, audiencia, aseq),
  foreign key (combate_id, audiencia)
    references public.grid_vista (combate_id, audiencia) on delete cascade
);

-- ------------------------------------------------- o combate nasce com chave

-- Todo combate, por qualquer caminho, nasce com a chave e com a linha da vista.
-- Só o gatilho a chama: o Postgres não confere o `execute` ao disparar.
create or replace function public.grid_combate_nasce()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  insert into public.grid_chave (combate_id, chave)
  values (new.id, extensions.gen_random_bytes(16));
  insert into public.grid_vista (combate_id, audiencia) values (new.id, 'jogadores');
  return new;
end;
$$;

revoke execute on function public.grid_combate_nasce()
  from public, anon, authenticated, service_role;

drop trigger if exists grid_combate_nasce on public.grid_combate;
create trigger grid_combate_nasce
  after insert on public.grid_combate
  for each row execute function public.grid_combate_nasce();

-- Os combates que já existem ganham a chave e a linha da vista (no projeto real
-- de hoje não há nenhum). Sem vista ainda: a primeira intenção manda a inteira.
insert into public.grid_chave (combate_id, chave)
select c.id, extensions.gen_random_bytes(16) from public.grid_combate c
on conflict do nothing;
insert into public.grid_vista (combate_id, audiencia)
select c.id, 'jogadores' from public.grid_combate c
on conflict do nothing;

-- --------------------------------------------------------------- acesso
-- Como em `grid-mesa.sql`: o Supabase dá tudo a `anon`, `authenticated` e
-- `service_role` nas tabelas novas, então o `revoke` vem primeiro. As três
-- tabelas ficam com a RLS ligada, sem política e sem concessão: leitura só
-- pelas funções abaixo. A chave perde também o acesso de `service_role`.

alter table public.grid_chave enable row level security;
alter table public.grid_vista enable row level security;
alter table public.grid_lote  enable row level security;

revoke all on table public.grid_chave, public.grid_vista, public.grid_lote
  from public, anon, authenticated;
revoke all on table public.grid_chave from service_role;

-- ----------------------------------------------- pontos de extensão (nome e arte)
-- O nome e a arte que o jogador vê (ADR 0018, item 10) chegam na migração
-- seguinte (`grid-aparencia.sql`), que troca estas duas funções. Aqui valem
-- "nenhuma aparência": `[]` e nenhuma mudança. Só criadas se não existem, para
-- rodar esta migração de novo depois da outra não desfazer a outra.
do $ganchos$
begin
  if to_regprocedure('public.grid_aparencias_atuais(uuid,text)') is null then
    execute $f$
      create function public.grid_aparencias_atuais(p_combate uuid, p_audiencia text)
      returns jsonb language sql stable security definer set search_path = '' as
      $b$ select '[]'::jsonb $b$
    $f$;
  end if;
  if to_regprocedure('public.grid_atualizar_aparencias(uuid,text,text)') is null then
    execute $f$
      create function public.grid_atualizar_aparencias(
        p_combate uuid, p_audiencia text, p_vista text)
      returns boolean language sql security definer set search_path = '' as
      $b$ select false $b$
    $f$;
  end if;
end
$ganchos$;

revoke execute on function public.grid_aparencias_atuais(uuid, text),
  public.grid_atualizar_aparencias(uuid, text, text)
  from public, anon, authenticated, service_role;

-- ----------------------------------------------------- funções auxiliares

-- Quem pode ver a vista dos jogadores deste combate: os membros da mesa dele
-- (o jogador, que a recebe, e o Mestre, que não tem segredo contra ela). Sem
-- usuário (`auth.uid()` nulo), falso.
create or replace function public.grid_membro_do_combate(p_combate uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (
    select 1 from public.grid_combate c
      join public.mesa_membros m on m.mesa_id = c.mesa_id
     where c.id = p_combate
       and m.user_id = auth.uid()
       and m.papel in ('mestre', 'jogador')
  );
$$;

-- A política do canal: `combate:<uuid minúsculo>:jogadores` de um combate do
-- qual o usuário é membro. Qualquer outro tópico (o `mesa:` do site, o
-- `combate:<id>:mestre`, o reservado `combate:<id>:j:<membro>`, texto torto,
-- nulo) dá falso SEM exceção: uma exceção aqui derrubaria a leitura de todo
-- canal privado, também o dos outros.
create or replace function public.grid_ouve_topico(p_topico text)
returns boolean language plpgsql stable security definer set search_path = '' as $$
begin
  if p_topico is null
     or p_topico !~ '^combate:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}:jogadores$' then
    return false;
  end if;
  return public.grid_membro_do_combate(substring(p_topico from 9 for 36)::uuid);
end;
$$;

revoke execute on function public.grid_membro_do_combate(uuid),
  public.grid_ouve_topico(text) from public, anon, authenticated, service_role;
-- O Realtime avalia a política com o papel do usuário: precisa executar esta.
grant execute on function public.grid_ouve_topico(text) to authenticated;

-- --------------------------------------------------------------- a política

drop policy if exists grid_ouvir_combate_jogadores on realtime.messages;
create policy grid_ouvir_combate_jogadores on realtime.messages
  for select to authenticated
  using (realtime.messages.extension = 'broadcast'
         and public.grid_ouve_topico((select realtime.topic())));

-- ------------------------------------------------ leitura (do jogador)

-- A vista de agora: o `aseq` dela, o `nseq` do nome e da arte, o texto da vista
-- (nulo se ainda não houve lote), o hash e as aparências. Combate que não
-- existe e combate de outra mesa dão o mesmo erro.
create or replace function public.grid_visao_jogador(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare v record;
begin
  if not public.grid_membro_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select * into v from public.grid_vista
   where combate_id = p_combate and audiencia = 'jogadores';
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  return jsonb_build_object(
    'combate', p_combate,
    'aseq', v.aseq,
    'nseq', v.nseq,
    'vista', v.vista,
    'hash_visao', v.hash_visao,
    'aparencias', public.grid_aparencias_atuais(p_combate, 'jogadores')
  );
end;
$$;

-- Os lotes depois de `p_aseq`, em ordem, até 200 e até 8 MiB por resposta.
-- `mais` diz se ainda há; `aseq` é o último gravado. `recomecar` quando o
-- chamador está fora do que a tabela guarda (a poda guarda os 256 mais novos, ou
-- ele está à frente do servidor): ele pede a vista inteira. As aparências vêm
-- quando o `nseq` do chamador é menor que o de agora (ou não vem).
create or replace function public.grid_lotes_desde(
  p_combate uuid, p_aseq bigint, p_nseq bigint default null, p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare
  v record;
  lim integer := least(greatest(coalesce(p_limite, 200), 1), 200);
  a bigint := coalesce(p_aseq, 0);
  lista jsonb := '[]'::jsonb;
  ultimo bigint := a;
  recomecar boolean := false;
begin
  if not public.grid_membro_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select * into v from public.grid_vista
   where combate_id = p_combate and audiencia = 'jogadores';
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;

  if a < 0 or a > v.aseq then
    recomecar := true;
  elsif a < v.aseq and not exists (
      select 1 from public.grid_lote
       where combate_id = p_combate and audiencia = 'jogadores' and aseq = a + 1) then
    recomecar := true;
  elsif a < v.aseq then
    with pagina as (
      select aseq, lote, hash_visao
        from public.grid_lote
       where combate_id = p_combate and audiencia = 'jogadores' and aseq > a
       order by aseq
       limit lim
    ), soma as (
      select aseq, lote, hash_visao,
             sum(octet_length(lote)) over (order by aseq) as acumulado
        from pagina
    )
    select coalesce(jsonb_agg(jsonb_build_object(
                      'aseq', aseq, 'lote', lote, 'hash_visao', hash_visao) order by aseq),
                    '[]'::jsonb),
           coalesce(max(aseq), a)
      into lista, ultimo
      from soma where acumulado <= 8388608;
  end if;

  return jsonb_build_object(
    'aseq', v.aseq,
    'nseq', v.nseq,
    'ate', ultimo,
    'mais', ultimo < v.aseq and not recomecar,
    'recomecar', recomecar,
    'lotes', lista,
    'aparencias', case when p_nseq is null or p_nseq < v.nseq
                       then public.grid_aparencias_atuais(p_combate, 'jogadores') end
  );
end;
$$;

revoke execute on function public.grid_visao_jogador(uuid),
  public.grid_lotes_desde(uuid, bigint, bigint, integer) from public, anon;
grant execute on function public.grid_visao_jogador(uuid) to authenticated, service_role;
grant execute on function public.grid_lotes_desde(uuid, bigint, bigint, integer) to authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- `grid_carregar` mais o que a projeção pede: a chave (32 dígitos hexadecimais
-- minúsculos), a vista que o servidor guardou (nula se ainda não houve) e o
-- `aseq`. Uma ida só, na mesma foto do banco. Com `repetida` (a repetição da
-- rede, que a função responde sem motor) a chave e a vista nem saem: ela não
-- precisa delas. Nulo a quem não é o Mestre do combate, como `grid_carregar`.
create or replace function public.grid_carregar_vista(
  p_combate uuid, p_usuario uuid, p_intencao uuid default null)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare c jsonb; k bytea; v record;
begin
  c := public.grid_carregar(p_combate, p_usuario, p_intencao);
  if c is null then return null; end if;
  if c->'repetida' is not null and c->'repetida' <> 'null'::jsonb then
    return c || jsonb_build_object('chave', null, 'vista', null, 'aseq', null);
  end if;
  select chave into k from public.grid_chave where combate_id = p_combate;
  select * into v from public.grid_vista
   where combate_id = p_combate and audiencia = 'jogadores';
  if k is null or not found then
    raise exception 'combate_sem_chave' using errcode = 'XX000';
  end if;
  return c || jsonb_build_object(
    'chave', encode(k, 'hex'), 'vista', v.vista, 'aseq', v.aseq);
end;
$$;

-- `grid_anexar_eventos` mais a projeção, na mesma transação e sob a mesma
-- trava. Os três últimos argumentos são o que o `filtrar` do motor devolveu:
--  * lote nulo (e vista e hash nulos): só os eventos entram. Nada se grava da
--    vista, o `aseq` não anda, nenhuma mensagem sai, a vista guardada fica a
--    mesma, byte a byte. O que o Mestre faz longe da vista não deixa rastro;
--  * lote presente: o `aseq` anda de 1 em 1, o lote e a vista novos entram, as
--    aparências se atualizam, a poda guarda os 256 lotes mais novos, e
--    `realtime.send` manda `{a: aseq, h: hash_visao, n: nseq, l: lote}` ao
--    tópico privado dos jogadores. Acima de 128 KiB a mensagem vai sem `l`
--    (o Broadcast do plano gratuito aceita 256 KB): o cliente busca o lote.
--    O lote vai como CADEIA, para chegar com os mesmos bytes (o payload é jsonb).
-- Repetição e conflito voltam como no `grid_anexar_eventos`, sem tocar na vista.
-- Qualquer erro desfaz tudo: o evento, o instantâneo, a vista, o lote e a mensagem.
create or replace function public.grid_anexar_com_vista(
  p_combate uuid, p_esperado bigint, p_autor uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean,
  p_lote text, p_vista text, p_hash_visao text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare
  r jsonb; novo_aseq bigint; novo_nseq bigint; mudou boolean; mensagem jsonb;
begin
  if (p_lote is null) <> (p_vista is null) or (p_lote is null) <> (p_hash_visao is null) then
    raise exception 'lote_vista_e_hash_andam_juntos' using errcode = '22023';
  end if;

  r := public.grid_anexar_eventos(
    p_combate, p_esperado, p_autor, p_intencao, p_eventos, p_instantaneo, p_hash, p_base);
  if not coalesce((r->>'ok')::boolean, false)
     or coalesce((r->>'repetida')::boolean, false)
     or p_lote is null then
    return r;
  end if;

  -- A linha da vista já está travada: `grid_anexar_eventos` travou o combate.
  update public.grid_vista
     set aseq = aseq + 1, vista = p_vista, hash_visao = p_hash_visao
   where combate_id = p_combate and audiencia = 'jogadores'
  returning aseq into novo_aseq;
  if novo_aseq is null then
    raise exception 'combate_sem_vista' using errcode = 'XX000';
  end if;

  insert into public.grid_lote (combate_id, audiencia, aseq, lote, hash_visao)
  values (p_combate, 'jogadores', novo_aseq, p_lote, p_hash_visao);
  delete from public.grid_lote
   where combate_id = p_combate and audiencia = 'jogadores' and aseq <= novo_aseq - 256;

  mudou := public.grid_atualizar_aparencias(p_combate, 'jogadores', p_vista);
  if mudou then
    update public.grid_vista set nseq = nseq + 1
     where combate_id = p_combate and audiencia = 'jogadores'
    returning nseq into novo_nseq;
  else
    select nseq into novo_nseq from public.grid_vista
     where combate_id = p_combate and audiencia = 'jogadores';
  end if;

  mensagem := jsonb_build_object('a', novo_aseq, 'h', p_hash_visao, 'n', novo_nseq);
  if octet_length(p_lote) <= 131072 then
    mensagem := mensagem || jsonb_build_object('l', p_lote);
  end if;
  perform realtime.send(mensagem, 'lote', 'combate:' || p_combate::text || ':jogadores', true);

  return r || jsonb_build_object('aseq', novo_aseq, 'nseq', novo_nseq);
end;
$$;

revoke execute on function
  public.grid_carregar_vista(uuid, uuid, uuid),
  public.grid_anexar_com_vista(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text)
  from public, anon, authenticated;
grant execute on function
  public.grid_carregar_vista(uuid, uuid, uuid),
  public.grid_anexar_com_vista(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text)
  to service_role;

commit;
