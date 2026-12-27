-- =====================================================================
-- Centelha · "Outra coisa…": o pedido que o jogador escreve e o Mestre responde.
--
-- O jogador diz o que a peça dele quer tentar. O Mestre recusa, deixa de graça ou põe um preço em
-- Ticks; com preço, a ação só se declara quando o jogador confirma. Só os dois leem o pedido: nada
-- dele vai ao canal, a um evento ou à vista. O grupo vê a ação declarada, como qualquer outra.
--
--   grid_pedido   por combate: o texto, o ponto, a resposta e o estado. Um aberto por peça. Ninguém
--                 lê nem escreve a tabela direto, nem o servidor: só as funções abaixo.
--
-- As travas têm uma ordem só, o combate e depois o pedido. Responder e cancelar travam só o pedido.
--
-- Precisa de `grid-jogador.sql`, `grid-mapa-jogadores.sql` e `grid-encerrar.sql`. SÓ ACRÉSCIMOS (nenhuma
-- função existente muda), idempotente, numa transação. Entra antes da função que tem as ações `pedir` e
-- `confirmar`; a de antes segue funcionando. O desfazer está em `grid-pedido-volta.sql`; a conferência,
-- em `grid-pedido-confere.sql`.
-- =====================================================================

begin;

-- Pôr gatilho em `grid_evento` e em `grid_combate` espera quem grava, e quem grava depois fica na fila atrás
-- desta; quem só lê não espera. Por isso os gatilhos entram por `create or replace`: o `drop trigger`, até com
-- `if exists` e sem gatilho nenhum, pararia também as leituras. Em 5 s dá erro e nada é aplicado: rode de novo.
set local lock_timeout = '5s';

-- ---------------------------------------------------------------- a tabela

-- O preço: a Preparação de 1 em diante, um Tick de Ação só (a regra do motor), a Recuperação de 0 em
-- diante, e até 60 no total (o motor vai até 1.000).
create or replace function public.grid_regua_do_pedido(p_regua integer[])
returns boolean language sql immutable security definer set search_path = '' as $$
  select coalesce(array_ndims(p_regua) = 1 and array_lower(p_regua, 1) = 1 and cardinality(p_regua) = 3
    and p_regua[1] >= 1 and p_regua[2] = 1 and p_regua[3] >= 0
    and p_regua[1]::bigint + p_regua[2] + p_regua[3] <= 60, false);
$$;

-- Tem algo além de espaço? Os espaços são os do `\s` do JavaScript, um por um: o `[:space:]` daqui muda com o
-- servidor, e a função aceitaria um texto que a tabela recusa.
create or replace function public.grid_texto_diz_algo(p_texto text)
returns boolean language sql immutable security definer set search_path = '' as $$
  select coalesce(p_texto ~ '[^\u0009-\u000d\u0020\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000\ufeff]', false);
$$;

-- De 1 a 300 letras, com quebra de linha e tabulação, sem outro caractere de controle e não só espaço.
create or replace function public.grid_texto_do_pedido(p_texto text)
returns boolean language sql immutable security definer set search_path = '' as $$
  select coalesce(char_length(p_texto) between 1 and 300
    and p_texto !~ '[\u0001-\u0008\u000b-\u001f\u007f-\u009f]' and public.grid_texto_diz_algo(p_texto), false);
$$;

create table if not exists public.grid_pedido (
  combate_id uuid    not null references public.grid_combate(id) on delete cascade,
  -- Vem do navegador: repetir o pedido devolve a mesma linha.
  id         uuid    not null,
  -- Quem pediu, e o N dele. Sem chave para a conta, como em `grid_jogador`.
  usuario    uuid    not null,
  n          bigint  not null check (n between 1 and 4294967295),
  -- O número de verdade, para o Mestre e o motor, e o que os jogadores veem, para quem pediu.
  peca       bigint  not null check (peca between 0 and 4294967295),
  numero     bigint  not null check (numero between 0 and 4294967295),
  -- O ponto do mapa, em centímetros.
  x          integer not null,
  y          integer not null,
  texto      text    not null check (public.grid_texto_do_pedido(texto)),
  estado     text    not null default 'esperando'
             check (estado in ('esperando', 'proposto', 'aceito', 'recusado', 'cancelado')),
  -- O que o Mestre escreve a quem pediu, o teste também.
  resposta   text    check (resposta is null or public.grid_texto_do_pedido(resposta)),
  regua      integer[] check (regua is null or public.grid_regua_do_pedido(regua)),
  -- Anda 1 cada vez que o Mestre põe, troca ou retira o preço. O jogador confirma a que ele leu, e o Mestre
  -- responde à que ele leu: o gesto atrasado, de antes da última troca, não vale.
  proposta   integer not null default 0 check (proposta >= 0),
  -- Com que a declaração se grava. É do banco, e nunca sai daqui: com o `id` do navegador, o jogador
  -- poderia repetir o de uma jogada dele, e nada se declararia.
  intencao   uuid    not null default gen_random_uuid(),
  -- O do evento da declaração. Nulo no que é de graça.
  seq        bigint  check (seq >= 1),
  criado_em  timestamptz not null default now(),
  mudou_em   timestamptz not null default now(),
  primary key (combate_id, id),
  constraint grid_pedido_coerente check (case estado
    when 'esperando' then regua is null and resposta is null and seq is null
    when 'proposto' then regua is not null and proposta >= 1 and seq is null
    when 'aceito' then (regua is null) = (seq is null)
    when 'recusado' then regua is null and seq is null
    else seq is null end)
);

create unique index if not exists grid_pedido_um_aberto on public.grid_pedido (combate_id, peca)
  where estado in ('esperando', 'proposto');

alter table public.grid_pedido enable row level security;
revoke all on table public.grid_pedido from public, anon, authenticated, service_role;

-- ------------------------------------- por dentro (ninguém executa direto)

-- As peças da vista guardada dos jogadores, como o motor as escreveu.
create or replace function public.grid_pecas_da_vista(p_combate uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
  select v.vista::jsonb->'pecas' from public.grid_vista v
   where v.combate_id = p_combate and v.audiencia = 'jogadores';
$$;

-- A peça `p_numero` está entre elas, e é do jogador `p_n`? A que não existe, a de outro e a que o grupo não vê
-- dão o mesmo falso.
create or replace function public.grid_peca_do_jogador(p_pecas jsonb, p_numero bigint, p_n bigint)
returns boolean language sql immutable security definer set search_path = '' as $$
  select coalesce(p_pecas @> jsonb_build_array(jsonb_build_object('peca', p_numero, 'dono', p_n)), false);
$$;

-- O pedido como cada um o lê. Ao jogador, a peça no número dele, e nada que conte o que ele não vê: o
-- `seq` diria quantos eventos o combate tem. `peca_fora` só diz algo no aberto; `p_pecas` são as da vista.
create or replace function public.grid_pedido_lido(p public.grid_pedido, p_do_mestre boolean, p_pecas jsonb)
returns jsonb language sql stable security definer set search_path = '' as $$
  select jsonb_build_object(
      'id', p.id, 'peca', case when p_do_mestre then p.peca else p.numero end, 'ponto', jsonb_build_array(p.x, p.y),
      'texto', p.texto, 'estado', p.estado, 'resposta', p.resposta, 'regua', to_jsonb(p.regua), 'proposta', p.proposta,
      'peca_fora', p.estado in ('esperando', 'proposto') and not public.grid_peca_do_jogador(p_pecas, p.numero, p.n),
      'criado_em', p.criado_em, 'mudou_em', p.mudou_em)
    || case when p_do_mestre then jsonb_build_object('n', p.n, 'seq', p.seq) else '{}'::jsonb end;
$$;

-- O combate encerrado cancela os abertos, na mesma transação. Reabrir não os traz de volta.
create or replace function public.grid_pedido_ao_encerrar()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  update public.grid_pedido set estado = 'cancelado', mudou_em = now()
   where combate_id = new.id and estado in ('esperando', 'proposto');
  return null;
end;
$$;
create or replace trigger grid_combate_cancela_pedidos
  after update of encerrado_em on public.grid_combate
  for each row when (old.encerrado_em is null and new.encerrado_em is not null)
  execute function public.grid_pedido_ao_encerrar();

-- O número que a retirada liberou pode ser de outra peça: o pedido aberto não passa a ela, nem com o mesmo
-- dono. A retirada em si não cancela, para o desfazer dela trazer o pedido de volta.
create or replace function public.grid_pedido_ao_por()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  if (new.evento->>'peca') ~ '^[0-9]{1,10}$' then
    update public.grid_pedido set estado = 'cancelado', mudou_em = now()
     where combate_id = new.combate_id and peca = (new.evento->>'peca')::bigint
       and estado in ('esperando', 'proposto');
  end if;
  return null;
end;
$$;
create or replace trigger grid_evento_cancela_pedido
  after insert on public.grid_evento
  for each row when (new.evento->>'tipo' = 'colocada')
  execute function public.grid_pedido_ao_por();

revoke execute on function
  public.grid_regua_do_pedido(integer[]),
  public.grid_texto_diz_algo(text),
  public.grid_texto_do_pedido(text),
  public.grid_pecas_da_vista(uuid),
  public.grid_peca_do_jogador(jsonb, bigint, bigint),
  public.grid_pedido_lido(public.grid_pedido, boolean, jsonb),
  public.grid_pedido_ao_encerrar(),
  public.grid_pedido_ao_por()
  from public, anon, authenticated, service_role;

-- ------------------------------------- só da função do servidor (service_role)

-- Antes de gravar o pedido. Nulo a quem não é `jogador` da mesa do combate, ou se quem o abriu já não é
-- Mestre dela, como em `grid_carregar_jogador`. Senão, um destes:
--   {"limite": true}       passou do limite de pedidos, o mesmo da jogada;
--   {"pedido": {…}}        este jogador já mandou este `id` (a repetição da rede);
--   {"sem_a_peca": true}   a peça não está na vista dos jogadores como dele;
--   {"chave": "…"}         a chave do combate, que leva o número ao de verdade. Só vai ao motor.
create or replace function public.grid_carregar_pedir(
  p_combate uuid, p_usuario uuid, p_id uuid, p_numero bigint)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; p public.grid_pedido; meu bigint; pecas jsonb;
begin
  if p_combate is null or p_usuario is null or p_id is null or p_numero is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, mestre_id into c from public.grid_combate where id = p_combate;
  if not found or not public.grid_eh_jogador(c.mesa_id, p_usuario)
     or not public.grid_eh_mestre(c.mesa_id, c.mestre_id) then
    return null;
  end if;
  perform public.grid_dar_numeros(c.mesa_id, p_usuario);
  if not public.grid_contar_pedido(c.mesa_id, p_usuario) then
    return jsonb_build_object('limite', true);
  end if;
  pecas := public.grid_pecas_da_vista(p_combate);
  select * into p from public.grid_pedido where combate_id = p_combate and id = p_id;
  if found then
    if p.usuario <> p_usuario then raise exception 'pedido_de_outro' using errcode = '23505'; end if;
    return jsonb_build_object('pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  select n into strict meu from public.grid_jogador where mesa_id = c.mesa_id and usuario = p_usuario;
  if not public.grid_peca_do_jogador(pecas, p_numero, meu) then
    return jsonb_build_object('sem_a_peca', true);
  end if;
  return jsonb_build_object('chave', (
    select encode(k.chave, 'hex') from public.grid_chave k where k.combate_id = p_combate));
end;
$$;

-- Grava o pedido. Sob a trava do combate confere tudo de novo. `{"pedido"}`, `{"sem_a_peca"}` ou, se a peça
-- já tem um aberto de quem pede, `{"aberto": true}`. O aberto que um dono de antes deixou se cancela aqui.
-- Guarda até 200 por combate: saem primeiro os fechados mais velhos de quem pede, para uma rajada dele não
-- apagar os dos outros, e só depois os mais velhos de todos. Um aberto nunca sai.
create or replace function public.grid_gravar_pedido(
  p_combate uuid, p_usuario uuid, p_id uuid, p_peca bigint, p_numero bigint, p_x integer, p_y integer, p_texto text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; p public.grid_pedido; meu bigint; pecas jsonb; quantos bigint;
begin
  if p_combate is null or p_usuario is null or p_id is null or p_peca is null or p_numero is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, encerrado_em into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select n into meu from public.grid_jogador where mesa_id = c.mesa_id and usuario = p_usuario;
  if meu is null or not public.grid_eh_jogador(c.mesa_id, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  pecas := public.grid_pecas_da_vista(p_combate);
  select * into p from public.grid_pedido where combate_id = p_combate and id = p_id;
  if found then
    if p.usuario <> p_usuario then raise exception 'pedido_de_outro' using errcode = '23505'; end if;
    return jsonb_build_object('pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  if c.encerrado_em is not null then
    raise exception 'combate_encerrado' using errcode = 'PT409';
  end if;
  if not public.grid_peca_do_jogador(pecas, p_numero, meu) then
    return jsonb_build_object('sem_a_peca', true);
  end if;

  update public.grid_pedido set estado = 'cancelado', mudou_em = now()
   where combate_id = p_combate and peca = p_peca and usuario <> p_usuario and estado in ('esperando', 'proposto');
  if exists (select 1 from public.grid_pedido
              where combate_id = p_combate and peca = p_peca and estado in ('esperando', 'proposto')) then
    return jsonb_build_object('aberto', true);
  end if;
  select count(*) into quantos from public.grid_pedido where combate_id = p_combate;
  if quantos >= 200 then
    delete from public.grid_pedido where combate_id = p_combate and id in (
      select v.id from public.grid_pedido v
       where v.combate_id = p_combate and v.estado not in ('esperando', 'proposto')
       order by v.usuario <> p_usuario, v.mudou_em, v.id limit quantos - 199);
  end if;
  insert into public.grid_pedido (combate_id, id, usuario, n, peca, numero, x, y, texto)
  values (p_combate, p_id, p_usuario, meu, p_peca, p_numero, p_x, p_y, p_texto) returning * into p;
  return jsonb_build_object('pedido', public.grid_pedido_lido(p, false, pecas));
end;
$$;

-- O que falta para declarar a ação do pedido `p_id`, com o preço que o jogador leu. Nulo e `limite` como em
-- `grid_carregar_pedir` (`p_conta` falso é a volta depois de um conflito). Senão, um destes:
--   {"inexistente": true}         o pedido não existe ou é de outro;
--   {"feito": true, "pedido"}     já aceito por este mesmo gesto;
--   {"mudou": true, "pedido"}     não está proposto, ou o preço é outro: nada se declara;
--   {"sem_a_peca": true}          a peça não está na vista dos jogadores como dele;
--   a carga do Mestre (`grid_carregar_com_mapa`) com `pedido_peca` e `pedido_regua`.
create or replace function public.grid_carregar_confirmar(
  p_combate uuid, p_usuario uuid, p_id uuid, p_proposta integer, p_conta boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; p public.grid_pedido; meu bigint; pecas jsonb; r jsonb;
begin
  if p_combate is null or p_usuario is null or p_id is null or p_proposta is null or p_conta is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, mestre_id into c from public.grid_combate where id = p_combate;
  if not found or not public.grid_eh_jogador(c.mesa_id, p_usuario)
     or not public.grid_eh_mestre(c.mesa_id, c.mestre_id) then
    return null;
  end if;
  perform public.grid_dar_numeros(c.mesa_id, p_usuario);
  if p_conta and not public.grid_contar_pedido(c.mesa_id, p_usuario) then
    return jsonb_build_object('limite', true);
  end if;
  pecas := public.grid_pecas_da_vista(p_combate);
  select * into p from public.grid_pedido where combate_id = p_combate and id = p_id and usuario = p_usuario;
  if not found then return jsonb_build_object('inexistente', true); end if;
  if p.estado = 'aceito' and p.seq is not null and p.proposta = p_proposta then
    return jsonb_build_object('feito', true, 'pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  if p.estado <> 'proposto' or p.proposta <> p_proposta then
    return jsonb_build_object('mudou', true, 'pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  select n into strict meu from public.grid_jogador where mesa_id = c.mesa_id and usuario = p_usuario;
  if not public.grid_peca_do_jogador(pecas, p.numero, meu) then
    return jsonb_build_object('sem_a_peca', true);
  end if;
  r := public.grid_carregar_com_mapa(p_combate, c.mestre_id, null);
  return r || jsonb_build_object('pedido_peca', p.peca, 'pedido_regua', to_jsonb(p.regua));
end;
$$;

-- A declaração do pedido: `grid_anexar_com_mapa` em nome do Mestre, a linha de `grid_jogada` com o N de quem
-- confirmou e o pedido aceito, numa transação. O motor recebe a declaração como do Mestre e não confere o
-- dono: quem confere é daqui, sob a trava do combate e do pedido. As voltas são as de
-- `grid_carregar_confirmar`, mais o conflito, `{"conflito": true}`.
create or replace function public.grid_anexar_do_pedido(
  p_combate uuid, p_esperado bigint, p_usuario uuid, p_id uuid, p_proposta integer,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean,
  p_lote text, p_vista text, p_hash_visao text, p_mapa text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare c record; p public.grid_pedido; meu bigint; pecas jsonb; r jsonb;
begin
  if p_combate is null or p_usuario is null or p_id is null or p_proposta is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  select mesa_id, mestre_id into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select n into meu from public.grid_jogador where mesa_id = c.mesa_id and usuario = p_usuario;
  if meu is null or not public.grid_eh_jogador(c.mesa_id, p_usuario) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;
  pecas := public.grid_pecas_da_vista(p_combate);
  select * into p from public.grid_pedido where combate_id = p_combate and id = p_id and usuario = p_usuario for update;
  if not found then return jsonb_build_object('inexistente', true); end if;
  if p.estado = 'aceito' and p.seq is not null and p.proposta = p_proposta then
    return jsonb_build_object('feito', true, 'pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  if p.estado <> 'proposto' or p.proposta <> p_proposta then
    return jsonb_build_object('mudou', true, 'pedido', public.grid_pedido_lido(p, false, pecas));
  end if;
  if not public.grid_peca_do_jogador(pecas, p.numero, meu) then
    return jsonb_build_object('sem_a_peca', true);
  end if;

  r := public.grid_anexar_com_mapa(
    p_combate, p_esperado, c.mestre_id, p.intencao, p_eventos, p_instantaneo, p_hash,
    p_base, p_lote, p_vista, p_hash_visao, p_mapa);
  if not (r->>'ok')::boolean then return jsonb_build_object('conflito', true); end if;
  insert into public.grid_jogada (combate_id, id, seq_de, seq_ate, n, usuario)
  values (p_combate, p.intencao, (r->>'seq_de')::bigint, (r->>'seq_ate')::bigint, meu, p_usuario);
  update public.grid_pedido set estado = 'aceito', seq = (r->>'seq_de')::bigint, mudou_em = now()
   where combate_id = p_combate and id = p_id returning * into p;
  return jsonb_build_object('feito', true, 'pedido', public.grid_pedido_lido(p, false, pecas));
end;
$$;

revoke execute on function
  public.grid_carregar_pedir(uuid, uuid, uuid, bigint),
  public.grid_gravar_pedido(uuid, uuid, uuid, bigint, bigint, integer, integer, text),
  public.grid_carregar_confirmar(uuid, uuid, uuid, integer, boolean),
  public.grid_anexar_do_pedido(uuid, bigint, uuid, uuid, integer, jsonb, text, text, boolean, text, text, text, text)
  from public, anon, authenticated;
grant execute on function
  public.grid_carregar_pedir(uuid, uuid, uuid, bigint),
  public.grid_gravar_pedido(uuid, uuid, uuid, bigint, bigint, integer, integer, text),
  public.grid_carregar_confirmar(uuid, uuid, uuid, integer, boolean),
  public.grid_anexar_do_pedido(uuid, bigint, uuid, uuid, integer, jsonb, text, text, boolean, text, text, text, text)
  to service_role;

-- ------------------------------------------------------------- do navegador

-- Os pedidos do combate, os abertos primeiro, do mais velho ao mais novo, e depois os fechados, do último
-- ao primeiro. Ao Mestre do combate, todos os abertos e os 10 últimos fechados. Ao `jogador` da mesa, os
-- abertos dele e o último fechado dele. A qualquer outro, o erro do combate que não existe.
create or replace function public.grid_pedidos(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare mestre boolean; eu uuid := auth.uid(); pecas jsonb;
begin
  mestre := public.grid_mestre_do_combate(p_combate);
  if mestre is not true and not exists (
       select 1 from public.grid_combate c where c.id = p_combate and public.grid_eh_jogador(c.mesa_id, eu)) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  -- Ler a vista é o que custa aqui: só com pedido aberto.
  if exists (select 1 from public.grid_pedido s where s.combate_id = p_combate and s.estado in ('esperando', 'proposto')
              and (mestre or s.usuario = eu)) then
    pecas := public.grid_pecas_da_vista(p_combate);
  end if;
  return coalesce((
    select jsonb_agg(public.grid_pedido_lido(v, mestre, pecas) order by k.aberto desc,
             case when k.aberto then v.criado_em end, case when not k.aberto then v.mudou_em end desc, v.id)
      from (select s.combate_id, s.id, s.estado in ('esperando', 'proposto') as aberto,
                   row_number() over (partition by s.estado in ('esperando', 'proposto') order by s.mudou_em desc, s.id) as ordem
              from public.grid_pedido s where s.combate_id = p_combate and (mestre or s.usuario = eu)) k
      join public.grid_pedido v on v.combate_id = k.combate_id and v.id = k.id
     where k.aberto or k.ordem <= case when mestre then 10 else 1 end), '[]'::jsonb);
end;
$$;

-- Quem pediu desiste. O que já fechou volta como está.
create or replace function public.grid_cancelar_pedido(p_combate uuid, p_id uuid)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare p public.grid_pedido;
begin
  if not exists (select 1 from public.grid_combate c
                  where c.id = p_combate and public.grid_eh_jogador(c.mesa_id, auth.uid())) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  select * into p from public.grid_pedido
   where combate_id = p_combate and id = p_id and usuario = auth.uid() for update;
  if not found then
    raise exception 'pedido_inexistente' using errcode = 'P0002';
  end if;
  if p.estado in ('esperando', 'proposto') then
    update public.grid_pedido set estado = 'cancelado', mudou_em = now()
     where combate_id = p_combate and id = p_id returning * into p;
  end if;
  return public.grid_pedido_lido(p, false, public.grid_pecas_da_vista(p_combate));
end;
$$;

-- A resposta do Mestre do combate. `p_proposta` é a do pedido que a tela mostrava: se já é outra, o gesto é
-- atrasado ou repetido, e nada muda. `p_gesto`:
--   recusar    esperando vira recusado;
--   de_graca   esperando vira aceito, sem evento;
--   preco      esperando ou proposto vira proposto, com `p_regua`, e `proposta` anda 1. O mesmo preço com a
--              mesma resposta, de novo, não muda nada: o que o jogador leu segue valendo;
--   retirar    proposto volta a esperando, e `proposta` anda 1.
-- O gesto que não cabe no estado não dá erro: a linha volta como está, e a tela se acerta por ela.
create or replace function public.grid_responder_pedido(
  p_combate uuid, p_id uuid, p_gesto text, p_proposta integer, p_regua integer[] default null, p_resposta text default null)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare p public.grid_pedido; dita text := case when public.grid_texto_diz_algo(p_resposta) then p_resposta end;
begin
  if not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  if p_gesto is null or p_gesto not in ('recusar', 'de_graca', 'preco', 'retirar') then
    raise exception 'gesto_desconhecido' using errcode = '22023';
  end if;
  if p_proposta is null then
    raise exception 'proposta_invalida' using errcode = '22023';
  end if;
  if (p_gesto = 'preco') <> public.grid_regua_do_pedido(p_regua) or (p_gesto <> 'preco' and p_regua is not null) then
    raise exception 'regua_invalida' using errcode = '22023';
  end if;
  if dita is not null and (p_gesto = 'retirar' or not public.grid_texto_do_pedido(dita)) then
    raise exception 'resposta_invalida' using errcode = '22023';
  end if;
  select * into p from public.grid_pedido where combate_id = p_combate and id = p_id for update;
  if not found then
    raise exception 'pedido_inexistente' using errcode = 'P0002';
  end if;

  if p.proposta <> p_proposta then
    null;
  elsif p_gesto in ('recusar', 'de_graca') and p.estado = 'esperando' then
    update public.grid_pedido set resposta = dita, mudou_em = now(),
           estado = case p_gesto when 'recusar' then 'recusado' else 'aceito' end
     where combate_id = p_combate and id = p_id returning * into p;
  elsif p_gesto = 'preco' and (p.estado = 'esperando'
          or p.estado = 'proposto' and (p.regua, p.resposta) is distinct from (p_regua, dita)) then
    update public.grid_pedido set estado = 'proposto', regua = p_regua, resposta = dita,
           proposta = proposta + 1, mudou_em = now()
     where combate_id = p_combate and id = p_id returning * into p;
  elsif p_gesto = 'retirar' and p.estado = 'proposto' then
    update public.grid_pedido set estado = 'esperando', regua = null, resposta = null,
           proposta = proposta + 1, mudou_em = now()
     where combate_id = p_combate and id = p_id returning * into p;
  end if;
  return public.grid_pedido_lido(p, true, public.grid_pecas_da_vista(p_combate));
end;
$$;

revoke execute on function
  public.grid_pedidos(uuid),
  public.grid_cancelar_pedido(uuid, uuid),
  public.grid_responder_pedido(uuid, uuid, text, integer, integer[], text)
  from public, anon, service_role;
grant execute on function
  public.grid_pedidos(uuid),
  public.grid_cancelar_pedido(uuid, uuid),
  public.grid_responder_pedido(uuid, uuid, text, integer, integer[], text)
  to authenticated;

notify pgrst, 'reload schema';

commit;
