-- =====================================================================
-- Centelha · A anotação do Mestre na peça (ADR 0018, item 11; decisão do autor
-- de 20/12/2026: a "ação pronta" da peça escondida só avisa o Mestre).
--
-- SÓ ACRÉSCIMOS e prefixo `grid_`. Vem depois de `grid-vista.sql`. Nada do site é
-- tocado e nenhuma função das migrações anteriores é trocada: a leitura nova
-- (`grid_eventos_com_avisos`) chama `grid_eventos_desde` por dentro.
-- Idempotente, numa transação. O desfazer está em `grid-anotacao-volta.sql`; a
-- conferência, em `grid-anotacao-confere.sql`.
--
-- O Mestre escreve um texto livre numa peça ("ataca quem encostar"). Quando a
-- peça de um jogador esbarra nela, o motor grava o evento `esbarrou`, com a peça
-- em `em`, e o Mestre recebe um AVISO com o texto. O Grid não dispara nada
-- sozinho: o Mestre decide na hora.
--
--   grid_anotacao   por combate e peça do motor: o texto e o `seq` do combate
--                   quando a anotação nasceu. NUNCA chega a um jogador: tabela
--                   própria (e não um campo de `grid_aparencia`, que alimenta o
--                   que o jogador lê), sem concessão, sem política, e nenhuma
--                   função de jogador a lê.
--
-- O aviso não é gravado: junta-se na leitura, do evento com a anotação de agora.
-- Gravar uma anotação não gera evento, não anda `seq`, `aseq` nem `nseq` e não
-- manda mensagem: o jogador não tem o que perceber.
-- =====================================================================

begin;

-- ---------------------------------------------------------------- tabela

create table if not exists public.grid_anotacao (
  combate_id    uuid   not null references public.grid_combate(id) on delete cascade,
  peca          bigint not null check (peca between 0 and 4294967295),
  -- Texto livre, com quebra de linha e tabulação; nenhum outro caractere de
  -- controle, e não só espaço (apagar é tirar a linha).
  texto         text   not null check (
    char_length(texto) between 1 and 2000
    and texto !~ '[\u0001-\u0008\u000b-\u001f\u007f-\u009f]'
    and texto ~ '[^[:space:]]'),
  -- O `seq` do combate quando a anotação nasceu (editar o texto não o muda): o
  -- aviso só vale para o `esbarrou` que veio depois.
  desde_seq     bigint not null check (desde_seq >= 0),
  atualizado_em timestamptz not null default now(),
  primary key (combate_id, peca)
);

alter table public.grid_anotacao enable row level security;
revoke all on table public.grid_anotacao from public, anon, authenticated;

-- Peça nova começa sem anotação: o número que a retirada liberou pode ser de
-- outra peça. A retirada em si não apaga, para o desfazer dela trazer a anotação
-- de volta (como a escolha de nome e arte).
create or replace function public.grid_evento_tira_anotacao()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  if (new.evento->>'peca') ~ '^[0-9]{1,10}$' then
    delete from public.grid_anotacao
     where combate_id = new.combate_id and peca = (new.evento->>'peca')::bigint;
  end if;
  return new;
end;
$$;

revoke execute on function public.grid_evento_tira_anotacao()
  from public, anon, authenticated, service_role;

drop trigger if exists grid_evento_tira_anotacao on public.grid_evento;
create trigger grid_evento_tira_anotacao
  after insert on public.grid_evento
  for each row when (new.evento->>'tipo' = 'colocada')
  execute function public.grid_evento_tira_anotacao();

-- ------------------------------------- só da função do servidor (service_role)

-- Grava a anotação do Mestre numa peça; texto nulo apaga. Sob a trava do combate
-- (a mesma das intenções), para o `desde_seq` ser o de agora. Até 1.024 por
-- combate, como as peças do motor: trocar o texto de uma peça que já tem sempre
-- vale, e uma peça nova que passa do teto é recusada (`54000`).
create or replace function public.grid_definir_anotacao(
  p_combate uuid, p_usuario uuid, p_peca bigint, p_texto text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record;
begin
  if p_combate is null or p_usuario is null or p_peca is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;

  select * into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if c.mestre_id is distinct from p_usuario or not public.grid_eh_mestre(c.mesa_id, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;

  if p_texto is null then
    delete from public.grid_anotacao where combate_id = p_combate and peca = p_peca;
    return jsonb_build_object('ok', true);
  end if;

  if not exists (select 1 from public.grid_anotacao where combate_id = p_combate and peca = p_peca)
     and (select count(*) from public.grid_anotacao where combate_id = p_combate) >= 1024 then
    raise exception 'anotacoes_demais' using errcode = '54000';
  end if;

  insert into public.grid_anotacao (combate_id, peca, texto, desde_seq)
  values (p_combate, p_peca, p_texto, c.seq)
  on conflict (combate_id, peca) do update
    set texto = excluded.texto, atualizado_em = now();
  return jsonb_build_object('ok', true);
end;
$$;

-- Os avisos dos eventos de `p_de` a `p_ate`: para cada `esbarrou` numa PEÇA que
-- já tinha anotação, o `seq` do evento, a peça anotada e o texto de agora. O
-- esbarrão numa porta (`em` com `muro`) não tem aviso. Lista vazia a quem não é o
-- Mestre do combate.
create or replace function public.grid_avisos(
  p_combate uuid, p_usuario uuid, p_de bigint, p_ate bigint)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (
    select 1 from public.grid_combate c
     where c.id = p_combate and c.mestre_id = p_usuario
       and public.grid_eh_mestre(c.mesa_id, p_usuario)) then
    return '[]'::jsonb;
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object('seq', e.seq, 'peca', a.peca, 'texto', a.texto) order by e.seq)
      from public.grid_evento e
      join public.grid_anotacao a
        on a.combate_id = e.combate_id
       and a.desde_seq < e.seq
       -- O `case` garante a ordem: só o que é número inteiro chega à conversão.
       and a.peca = case when (e.evento->'em'->>'peca') ~ '^[0-9]{1,10}$'
                         then (e.evento->'em'->>'peca')::bigint end
     where e.combate_id = p_combate
       and e.seq between p_de and p_ate
       and e.evento->>'tipo' = 'esbarrou'), '[]'::jsonb);
end;
$$;

revoke execute on function
  public.grid_definir_anotacao(uuid, uuid, bigint, text),
  public.grid_avisos(uuid, uuid, bigint, bigint)
  from public, anon, authenticated;
grant execute on function
  public.grid_definir_anotacao(uuid, uuid, bigint, text),
  public.grid_avisos(uuid, uuid, bigint, bigint)
  to service_role;

-- ---------------------------------------------------- leitura (do Mestre)

-- Todas as anotações do combate, para a tela do Mestre. Combate que não existe e
-- combate de outro dão o mesmo erro, como `grid_visao_atual`.
create or replace function public.grid_anotacoes_do_mestre(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.grid_combate where id = p_combate)
     or not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object('peca', a.peca, 'texto', a.texto) order by a.peca)
      from public.grid_anotacao a where a.combate_id = p_combate), '[]'::jsonb);
end;
$$;

-- `grid_eventos_desde` (a mesma página, o mesmo erro a quem não é o Mestre do
-- combate) mais `avisos`, os dos eventos desta página.
create or replace function public.grid_eventos_com_avisos(
  p_combate uuid, p_seq bigint, p_limite integer default 200)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare r jsonb;
begin
  r := public.grid_eventos_desde(p_combate, p_seq, p_limite);
  return r || jsonb_build_object('avisos', public.grid_avisos(
    p_combate, auth.uid(), coalesce(p_seq, 0) + 1, (r->>'ate')::bigint));
end;
$$;

revoke execute on function public.grid_anotacoes_do_mestre(uuid),
  public.grid_eventos_com_avisos(uuid, bigint, integer) from public, anon;
grant execute on function public.grid_anotacoes_do_mestre(uuid) to authenticated, service_role;
grant execute on function public.grid_eventos_com_avisos(uuid, bigint, integer) to authenticated, service_role;

commit;
