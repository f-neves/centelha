-- =====================================================================
-- Centelha · O nome e a arte que os jogadores veem das peças do Mestre
-- (ADR 0018, item 10; DECISOES de 20/12/2026).
--
-- SÓ ACRÉSCIMOS e prefixo `grid_`. Vem depois de `grid-vista.sql`, que deixou
-- dois pontos de extensão (`grid_aparencias_atuais` e `grid_atualizar_aparencias`)
-- que este arquivo preenche. Nada do site é tocado, e nenhuma função de
-- `grid-mesa.sql` ou `grid-vista.sql` é trocada além desses dois pontos.
-- Idempotente, numa transação. O desfazer está em `grid-aparencia-volta.sql`; a
-- conferência, em `grid-aparencia-confere.sql`.
--
-- A decisão do autor: por peça do Mestre, ele escolhe o nome que os jogadores
-- veem (oculto, o do bestiário ou um nome próprio) e a arte (oculta, a do
-- bestiário ou outra imagem). O padrão é OCULTO (a peça vai sem nome e com a
-- silhueta genérica, que é da tela). O servidor não conhece o bestiário: quem
-- escolhe "bestiário" é a tela do Mestre, que manda o texto e a referência já
-- resolvidos; o servidor guarda o modo (para a tela lembrar) e o resultado.
--
--   grid_aparencia    a ESCOLHA do Mestre, por peça do motor. Só a função do
--                     servidor escreve; o Mestre lê por `grid_aparencias_do_mestre`.
--                     Nunca é lida por um jogador, e nenhuma função de jogador a
--                     devolve: o que o jogador vê sai da tabela seguinte.
--   grid_vista_peca   o que o jogador VÊ, por audiência, no NÚMERO DA AUDIÊNCIA: só
--                     as peças que estão na vista dele (e as marcas, com o que o
--                     grupo viu). Filtrada na gravação do lote, na mesma transação:
--                     o que não está na vista não existe aqui.
--
-- O endereço da arte do bestiário traz o nome da criatura (`aboleth_criatura.webp`):
-- por isso a arte "do bestiário" só vale junto com o nome do bestiário (CHECK). Com
-- nome oculto ou próprio, a tela copia a imagem para um armazenamento com nome
-- aleatório, e o modo da arte é "outra".
-- =====================================================================

begin;

-- ---------------------------------------------------------------- tabelas

create table if not exists public.grid_aparencia (
  combate_id       uuid   not null references public.grid_combate(id) on delete cascade,
  peca             bigint not null check (peca between 0 and 4294967295),
  -- O número que a audiência `jogadores` vê para a peça (`numero(chave, ...)` do
  -- motor), guardado ao gravar a escolha: a chave não muda.
  numero_jogadores bigint not null check (numero_jogadores between 0 and 4294967295),
  nome_modo        text   not null default 'oculto' check (nome_modo in ('oculto', 'bestiario', 'proprio')),
  nome_texto       text   check (char_length(nome_texto) between 1 and 80 and nome_texto !~ '[[:cntrl:]]'),
  arte_modo        text   not null default 'oculta' check (arte_modo in ('oculta', 'bestiario', 'outra')),
  arte_ref         text   check (char_length(arte_ref) between 1 and 1000 and arte_ref !~ '[[:cntrl:][:space:]]'),
  atualizado_em    timestamptz not null default now(),
  primary key (combate_id, peca),
  unique (combate_id, numero_jogadores),
  check ((nome_modo = 'oculto') = (nome_texto is null)),
  check ((arte_modo = 'oculta') = (arte_ref is null)),
  -- A arte do bestiário entrega o nome da criatura pelo endereço.
  check (arte_modo <> 'bestiario' or nome_modo = 'bestiario')
);

create table if not exists public.grid_vista_peca (
  combate_id uuid   not null,
  audiencia  text   not null,
  numero     bigint not null check (numero between 0 and 4294967295),
  nome       text   check (char_length(nome) between 1 and 80),
  arte       text   check (char_length(arte) between 1 and 1000),
  primary key (combate_id, audiencia, numero),
  foreign key (combate_id, audiencia)
    references public.grid_vista (combate_id, audiencia) on delete cascade,
  -- Sem nome e sem arte, a linha não existe: a ausência já diz "oculto".
  check (nome is not null or arte is not null)
);

alter table public.grid_aparencia   enable row level security;
alter table public.grid_vista_peca  enable row level security;
revoke all on table public.grid_aparencia, public.grid_vista_peca
  from public, anon, authenticated;

-- Peça nova começa oculta: se o Mestre reaproveita um número de peça (a retirada
-- libera o número), a escolha da peça de antes não vai junto. A retirada em si
-- não apaga a escolha, para o desfazer da retirada a trazer de volta.
create or replace function public.grid_evento_nova_peca()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  if (new.evento->>'peca') ~ '^[0-9]{1,10}$' then
    delete from public.grid_aparencia
     where combate_id = new.combate_id and peca = (new.evento->>'peca')::bigint;
  end if;
  return new;
end;
$$;

revoke execute on function public.grid_evento_nova_peca()
  from public, anon, authenticated, service_role;

drop trigger if exists grid_evento_nova_peca on public.grid_evento;
create trigger grid_evento_nova_peca
  after insert on public.grid_evento
  for each row when (new.evento->>'tipo' = 'colocada')
  execute function public.grid_evento_nova_peca();

-- --------------------------------------------- os pontos de extensão (preenchidos)

-- As aparências de agora: a lista, em ordem de número da audiência.
create or replace function public.grid_aparencias_atuais(p_combate uuid, p_audiencia text)
returns jsonb language sql stable security definer set search_path = '' as $$
  select coalesce(jsonb_agg(jsonb_build_object('numero', r.numero, 'nome', r.nome, 'arte', r.arte)
                            order by r.numero), '[]'::jsonb)
    from public.grid_vista_peca r
   where r.combate_id = p_combate and r.audiencia = p_audiencia
$$;

-- Atualiza o que o jogador vê de nome e arte para a vista nova (o texto que o
-- motor escreveu) e diz se algo mudou:
--  * as peças da vista que NÃO são do grupo (sem `dono` numérico: a peça do
--    Mestre, com o `dono` "mestre" do aliado ou sem `dono`) ganham a linha da
--    escolha de agora. Sem escolha, ou oculta nos dois, sem linha;
--  * as peças do grupo não entram: o nome e a arte delas vêm da ficha, pela tela;
--  * a peça que saiu da vista e deixou marca MANTÉM a linha como estava (a marca
--    é a lembrança do grupo: se o Mestre muda depois, a marca não muda);
--  * a peça que saiu sem marca perde a linha.
create or replace function public.grid_atualizar_aparencias(
  p_combate uuid, p_audiencia text, p_vista text)
returns boolean language plpgsql security definer set search_path = '' as $$
declare v jsonb; n bigint;
begin
  v := p_vista::jsonb;
  with
    na_vista as (
      select distinct (q->>'peca')::bigint as numero
        from jsonb_array_elements(coalesce(v->'pecas', '[]'::jsonb)) q
       where jsonb_typeof(q->'dono') is distinct from 'number'),
    marcas as (
      select distinct (m->>'peca')::bigint as numero
        from jsonb_array_elements(coalesce(v->'marcas', '[]'::jsonb)) m),
    alvo as (
      select s.numero, a.nome_texto as nome, a.arte_ref as arte
        from na_vista s
        join public.grid_aparencia a
          on a.combate_id = p_combate and a.numero_jogadores = s.numero
       where a.nome_texto is not null or a.arte_ref is not null
      union all
      select r.numero, r.nome, r.arte
        from public.grid_vista_peca r
       where r.combate_id = p_combate and r.audiencia = p_audiencia
         and r.numero in (select numero from marcas)
         and r.numero not in (select numero from na_vista)),
    apaga as (
      delete from public.grid_vista_peca r
       where r.combate_id = p_combate and r.audiencia = p_audiencia
         and r.numero not in (select numero from alvo)
      returning 1),
    poe as (
      insert into public.grid_vista_peca as r (combate_id, audiencia, numero, nome, arte)
      select p_combate, p_audiencia, numero, nome, arte from alvo
      on conflict (combate_id, audiencia, numero) do update
        set nome = excluded.nome, arte = excluded.arte
        where (r.nome, r.arte) is distinct from (excluded.nome, excluded.arte)
      returning 1)
  select (select count(*) from apaga) + (select count(*) from poe) into n;
  return n > 0;
end;
$$;

revoke execute on function public.grid_aparencias_atuais(uuid, text),
  public.grid_atualizar_aparencias(uuid, text, text)
  from public, anon, authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- A chave do combate, em hexadecimal, só ao Mestre dele (nulo a quem não é). A
-- função do servidor a usa para achar o número que os jogadores veem da peça.
create or replace function public.grid_chave_do_mestre(p_combate uuid, p_usuario uuid)
returns text language plpgsql stable security definer set search_path = '' as $$
declare c record; k bytea;
begin
  select * into c from public.grid_combate where id = p_combate;
  if not found or c.mestre_id is distinct from p_usuario
     or not public.grid_eh_mestre(c.mesa_id, p_usuario) then
    return null;
  end if;
  select chave into k from public.grid_chave where combate_id = p_combate;
  if k is null then
    raise exception 'combate_sem_chave' using errcode = 'XX000';
  end if;
  return encode(k, 'hex');
end;
$$;

-- A escolha do Mestre para uma peça (até 1.024 por combate, como as peças do motor). Sob a trava do combate (a mesma das
-- intenções), grava a escolha e, se a peça está na vista dos jogadores, atualiza
-- o que eles veem e manda `{n: nseq}` no canal. Escolha sobre peça que ninguém vê
-- (ou que só deixou marca) não anda o `nseq` e não manda mensagem: o que o Mestre
-- faz longe da vista não deixa rastro de hora.
create or replace function public.grid_definir_aparencia(
  p_combate uuid, p_usuario uuid, p_peca bigint, p_numero bigint,
  p_nome_modo text, p_nome_texto text, p_arte_modo text, p_arte_ref text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; texto text; mudou boolean := false; novo_nseq bigint;
begin
  if p_combate is null or p_usuario is null or p_peca is null or p_numero is null
     or p_nome_modo is null or p_arte_modo is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;

  select * into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if c.mestre_id is distinct from p_usuario or not public.grid_eh_mestre(c.mesa_id, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;

  -- O teto de escolhas por combate é o das peças do motor (1.024): escolher para uma peça que já tem
  -- escolha sempre vale; uma peça nova passa do teto e é recusada (`54000`).
  if not exists (select 1 from public.grid_aparencia where combate_id = p_combate and peca = p_peca)
     and (select count(*) from public.grid_aparencia where combate_id = p_combate) >= 1024 then
    raise exception 'aparencias_demais' using errcode = '54000';
  end if;

  insert into public.grid_aparencia as a
    (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values (p_combate, p_peca, p_numero, p_nome_modo, p_nome_texto, p_arte_modo, p_arte_ref)
  on conflict (combate_id, peca) do update
    set numero_jogadores = excluded.numero_jogadores,
        nome_modo = excluded.nome_modo, nome_texto = excluded.nome_texto,
        arte_modo = excluded.arte_modo, arte_ref = excluded.arte_ref,
        atualizado_em = now();

  select vista into texto from public.grid_vista
   where combate_id = p_combate and audiencia = 'jogadores';
  if texto is not null then
    mudou := public.grid_atualizar_aparencias(p_combate, 'jogadores', texto);
  end if;

  if mudou then
    update public.grid_vista set nseq = nseq + 1
     where combate_id = p_combate and audiencia = 'jogadores'
    returning nseq into novo_nseq;
    perform realtime.send(jsonb_build_object('n', novo_nseq), 'aparencia',
                          'combate:' || p_combate::text || ':jogadores', true);
  else
    select nseq into novo_nseq from public.grid_vista
     where combate_id = p_combate and audiencia = 'jogadores';
  end if;
  return jsonb_build_object('ok', true, 'mudou', mudou, 'nseq', novo_nseq);
end;
$$;

revoke execute on function
  public.grid_chave_do_mestre(uuid, uuid),
  public.grid_definir_aparencia(uuid, uuid, bigint, bigint, text, text, text, text)
  from public, anon, authenticated;
grant execute on function
  public.grid_chave_do_mestre(uuid, uuid),
  public.grid_definir_aparencia(uuid, uuid, bigint, bigint, text, text, text, text)
  to service_role;

-- ---------------------------------------------------- leitura (do Mestre)

-- As escolhas do Mestre para o combate dele (a tela as lembra). Combate que não
-- existe e combate de outro dão o mesmo erro, como `grid_visao_atual`.
create or replace function public.grid_aparencias_do_mestre(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.grid_combate where id = p_combate)
     or not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object(
             'peca', a.peca,
             'nome', jsonb_build_object('modo', a.nome_modo, 'texto', a.nome_texto),
             'arte', jsonb_build_object('modo', a.arte_modo, 'ref', a.arte_ref))
           order by a.peca)
      from public.grid_aparencia a where a.combate_id = p_combate), '[]'::jsonb);
end;
$$;

revoke execute on function public.grid_aparencias_do_mestre(uuid) from public, anon;
grant execute on function public.grid_aparencias_do_mestre(uuid) to authenticated, service_role;

commit;
