-- =====================================================================
-- Centelha · O mapa dos jogadores no banco do Grid (ADR 0018, item 12).
--
-- O mapa do combate (`grid_mapa`) é só do Mestre: tem as portas secretas. O motor
-- faz dele o mapa dos jogadores (`mapa_jogadores`), em que a secreta não revelada
-- é muro. A função do servidor o manda gravar aqui, em TEXTO (os bytes do motor),
-- e o jogador o lê junto com a vista.
--
-- SÓ ACRÉSCIMOS e prefixo `grid_`. Vem depois de `grid-anotacao.sql` e antes de
-- `grid-jogador.sql`. Nada do site é tocado e nenhuma função anterior é trocada:
-- as novas chamam `grid_carregar_vista`, `grid_criar_combate`,
-- `grid_anexar_com_vista` e `grid_lotes_desde` por dentro. Idempotente, numa
-- transação. O desfazer está em `grid-mapa-jogadores-volta.sql`; a conferência, em
-- `grid-mapa-jogadores-confere.sql`.
--
--   grid_mapa_jogadores  por combate: o texto de agora, o `mseq` (anda de 1 em 1
--                        só quando o TEXTO muda: o Mestre que abre uma secreta sem
--                        revelar não deixa rastro) e o `aseq` da vista a partir da
--                        qual ele vale.
--
-- Ninguém lê a tabela direto, nem o servidor: só as funções abaixo.
-- =====================================================================

begin;

create table if not exists public.grid_mapa_jogadores (
  combate_id uuid   primary key references public.grid_combate(id) on delete cascade,
  mseq       bigint not null check (mseq >= 1),
  aseq       bigint not null check (aseq >= 0),
  -- 4 MiB: o teto da leitura do mapa no motor, que o navegador do jogador também tem.
  texto      text   not null check (octet_length(texto) between 2 and 4194304)
);

alter table public.grid_mapa_jogadores enable row level security;
revoke all on table public.grid_mapa_jogadores from public, anon, authenticated, service_role;

-- ------------------------------------- por dentro (ninguém executa direto)

-- O mapa de agora, `{"m", "a", "t"}`: o `mseq`, o `aseq` e o texto. Nulo no combate
-- aberto antes desta migração que ainda não gravou nada depois dela.
create or replace function public.grid_mapa_de_agora(p_combate uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
  select jsonb_build_object('m', g.mseq, 'a', g.aseq, 't', g.texto)
    from public.grid_mapa_jogadores g where g.combate_id = p_combate;
$$;

revoke execute on function public.grid_mapa_de_agora(uuid)
  from public, anon, authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- `grid_criar_combate` com a primeira vista e o primeiro mapa dos jogadores, na
-- mesma transação: quem entra antes da primeira intenção já vê a sala. A vista vale
-- com o `aseq` 0, sem lote e sem mensagem (ninguém está no canal de um combate que
-- não existia).
create or replace function public.grid_abrir_combate(
  p_usuario uuid, p_mesa uuid, p_mapa uuid, p_sistema text,
  p_instantaneo text, p_hash text,
  p_vista text, p_hash_visao text, p_mapa_jogadores text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare r jsonb;
begin
  if p_vista is null or p_hash_visao is null or p_mapa_jogadores is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  r := public.grid_criar_combate(p_usuario, p_mesa, p_mapa, p_sistema, p_instantaneo, p_hash);
  update public.grid_vista set vista = p_vista, hash_visao = p_hash_visao
   where combate_id = (r->>'id')::uuid and audiencia = 'jogadores';
  insert into public.grid_mapa_jogadores (combate_id, mseq, aseq, texto)
  values ((r->>'id')::uuid, 1, 0, p_mapa_jogadores);
  return r;
end;
$$;

-- `grid_carregar_vista` mais `tem_mapa`: falso no combate aberto antes desta
-- migração, e então a próxima intenção grava o mapa.
create or replace function public.grid_carregar_com_mapa(
  p_combate uuid, p_usuario uuid, p_intencao uuid default null)
returns jsonb language sql stable security definer set search_path = '' as $$
  select public.grid_carregar_vista(p_combate, p_usuario, p_intencao)
    || jsonb_build_object('tem_mapa', exists (
         select 1 from public.grid_mapa_jogadores g where g.combate_id = p_combate));
$$;

-- `grid_anexar_com_vista` mais o mapa dos jogadores, na mesma transação.
--  * `p_mapa` nulo: a intenção não mexe no mapa, e é a chamada de sempre;
--  * texto igual ao guardado: idem, sem andar o `mseq` e sem mensagem;
--  * texto novo: o `mseq` anda, e a mensagem `mapa`, `{m, a, t}`, sai ANTES do lote,
--    com o `aseq` que ele vai ter: o navegador troca de mapa ao aplicar esse lote.
--    Acima de 128 KiB ela vai sem `t`, e o navegador busca.
-- O mapa só entra se a gravação vai entrar (a mesma conferência de lá, sob a mesma
-- trava): a repetição e o conflito não o tocam, e qualquer erro desfaz tudo.
create or replace function public.grid_anexar_com_mapa(
  p_combate uuid, p_esperado bigint, p_autor uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean,
  p_lote text, p_vista text, p_hash_visao text, p_mapa text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare agora bigint; novo_aseq bigint; novo_mseq bigint; mensagem jsonb;
begin
  if p_mapa is not null then
    select seq into agora from public.grid_combate where id = p_combate for update;
    if agora = p_esperado and not exists (
         select 1 from public.grid_intencao where combate_id = p_combate and id = p_intencao) then
      select aseq + case when p_lote is null then 0 else 1 end into novo_aseq
        from public.grid_vista where combate_id = p_combate and audiencia = 'jogadores';
      insert into public.grid_mapa_jogadores as g (combate_id, mseq, aseq, texto)
      values (p_combate, 1, novo_aseq, p_mapa)
      on conflict (combate_id) do update
        set mseq = g.mseq + 1, aseq = excluded.aseq, texto = excluded.texto
        where g.texto <> excluded.texto
      returning g.mseq into novo_mseq;
      if novo_mseq is not null then
        mensagem := jsonb_build_object('m', novo_mseq, 'a', novo_aseq);
        if octet_length(p_mapa) <= 131072 then
          mensagem := mensagem || jsonb_build_object('t', p_mapa);
        end if;
        perform realtime.send(mensagem, 'mapa', 'combate:' || p_combate::text || ':jogadores', true);
      end if;
    end if;
  end if;
  return public.grid_anexar_com_vista(
    p_combate, p_esperado, p_autor, p_intencao, p_eventos, p_instantaneo, p_hash, p_base,
    p_lote, p_vista, p_hash_visao);
end;
$$;

revoke execute on function
  public.grid_abrir_combate(uuid, uuid, uuid, text, text, text, text, text, text),
  public.grid_carregar_com_mapa(uuid, uuid, uuid),
  public.grid_anexar_com_mapa(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text)
  from public, anon, authenticated;
grant execute on function
  public.grid_abrir_combate(uuid, uuid, uuid, text, text, text, text, text, text),
  public.grid_carregar_com_mapa(uuid, uuid, uuid),
  public.grid_anexar_com_mapa(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text)
  to service_role;

-- --------------------------------------------------- leitura (do navegador)

-- `grid_lotes_desde` (o mesmo erro a quem não é da mesa) mais o `mseq` e o `mapa`
-- de agora, que só vem quando o do chamador é outro, ou não vem.
create or replace function public.grid_lotes_do_jogador(
  p_combate uuid, p_aseq bigint, p_nseq bigint default null, p_mseq bigint default null,
  p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare r jsonb; mapa jsonb;
begin
  r := public.grid_lotes_desde(p_combate, p_aseq, p_nseq, p_limite);
  mapa := public.grid_mapa_de_agora(p_combate);
  return r || jsonb_build_object('mseq', mapa->'m',
    'mapa', case when (mapa->>'m')::bigint is distinct from p_mseq then mapa end);
end;
$$;

revoke execute on function public.grid_lotes_do_jogador(uuid, bigint, bigint, bigint, integer)
  from public, anon, service_role;
grant execute on function public.grid_lotes_do_jogador(uuid, bigint, bigint, bigint, integer)
  to authenticated;

commit;
