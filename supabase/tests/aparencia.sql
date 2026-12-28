-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do nome e da arte que os jogadores veem (grid-aparencia.sql), depois
-- de `grid-mesa.sql`, `grid-evento-v2.sql` e `grid-vista.sql`. Roda com
-- `psql -v ON_ERROR_STOP=1 -v aparencia=<caminho do grid-aparencia.sql>
-- -v vista=<caminho do grid-vista.sql>` como dono do banco.
--
-- Ordem: as restrições da escolha, o acesso, a escolha sem peça à vista, a peça
-- que entra na vista, o grupo que não entra, a escolha que muda o que se vê (e
-- manda a mensagem), a marca que guarda o que o grupo viu, a peça nova que
-- começa oculta, o que o jogador lê, e as migrações de novo.

\set ON_ERROR_STOP on
\encoding UTF8

create schema if not exists t;
grant usage on schema t to public;

create or replace function t.ok(cond boolean, msg text) returns void
language plpgsql as $$
begin
  if cond is not true then raise exception 'FALHOU: %', msg; end if;
end $$;

create or replace function t.erro(cmd text, esperado text) returns void
language plpgsql as $$
begin
  execute cmd;
  raise exception 'FALHOU-SEM-ERRO: esperava % e nada deu: %', esperado, cmd;
exception when others then
  if sqlerrm like 'FALHOU%' then raise; end if;
  if sqlstate <> esperado then
    raise exception 'FALHOU: esperava % e veio % (%): %', esperado, sqlstate, sqlerrm, cmd;
  end if;
end $$;

create or replace function t.mensagem(cmd text) returns text
language plpgsql as $$
begin
  execute cmd;
  return null;
exception when others then
  return sqlstate || ': ' || sqlerrm;
end $$;

create or replace function t.jwt(sub uuid) returns void language sql as $$
  select set_config('request.jwt.claims',
    case when sub is null then '' else json_build_object('sub', sub, 'role', 'authenticated')::text end,
    false)
$$;

create or replace function t.uid(n bigint) returns uuid language sql immutable as $$
  select ('f5000000-0000-0000-0000-' || lpad(n::text, 12, '0'))::uuid
$$;

-- Uma gravação como o servidor faz, com a vista dada (e um lote qualquer): o evento
-- `colocada` da peça `p_peca` (o que o gatilho olha), ou outro tipo.
create or replace function t.grava(
  p_combate uuid, p_esperado bigint, p_intencao uuid, p_evento jsonb,
  p_vista text, p_hv text default 'aaaaaaaaaaaaaaaa')
returns jsonb language sql as $$
  select public.grid_anexar_com_vista(p_combate, p_esperado,
    'aaaaaaaa-2222-0000-0000-000000000001', p_intencao,
    jsonb_build_array(p_evento || jsonb_build_object('v', 1, 'seq', p_esperado + 1)),
    'BAUG', '1111111111111111', false,
    case when p_vista is null then null else '{"v":1,"tipo":"vista"}' end, p_vista,
    case when p_vista is null then null else p_hv end)
$$;

create or replace function t.mensagens(p_combate uuid) returns bigint language sql as $$
  select count(*) from realtime.messages where topic = 'combate:' || p_combate::text || ':jogadores'
$$;

-- A vista com as peças (números da audiência) e as marcas dadas. `grupo`: peças com `dono` numérico.
create or replace function t.vista(pecas int[], grupo int[], marcas int[]) returns text language sql as $$
  select jsonb_build_object('v', 1, 'audiencia', 'jogadores', 'tick', 1,
    'pecas', coalesce((select jsonb_agg(
                jsonb_build_object('peca', p) ||
                case when p = any(grupo) then jsonb_build_object('dono', 7) else '{}'::jsonb end
                order by p) from unnest(pecas) p), '[]'::jsonb),
    'portas', '[]'::jsonb,
    'marcas', coalesce((select jsonb_agg(jsonb_build_object('peca', m, 'pos', jsonb_build_array(1, 1), 'tick', 0)
                order by m) from unnest(marcas) m), '[]'::jsonb))::text
$$;

-- ---------------------------------------------------------------- dados
\set mestre   '''aaaaaaaa-2222-0000-0000-000000000001'''
\set jogador  '''aaaaaaaa-2222-0000-0000-000000000002'''
\set outro    '''aaaaaaaa-2222-0000-0000-000000000004'''
\set fora     '''aaaaaaaa-2222-0000-0000-000000000006'''
\set mestre2  '''aaaaaaaa-2222-0000-0000-000000000007'''
\set mesaa    '''bbbbbbbb-2222-0000-0000-00000000000a'''
\set mesab    '''bbbbbbbb-2222-0000-0000-00000000000b'''
\set mapaa    '''cccccccc-2222-0000-0000-00000000000a'''
\set mapab    '''cccccccc-2222-0000-0000-00000000000b'''
\set c1       '''dddddddd-2222-0000-0000-000000000001'''
\set cb       '''dddddddd-2222-0000-0000-00000000000b'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:jogador), (:outro), (:fora), (:mestre2);
insert into public.mesas (id, nome, mestre_id) values (:mesaa, 'Mesa A', :mestre), (:mesab, 'Mesa B', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesaa, :mestre, 'mestre'), (:mesaa, :jogador, 'jogador'), (:mesaa, :mestre2, 'mestre'),
  (:mesab, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapaa, :mesaa, 'Sala A', '{"v":1}', :mestre), (:mapab, :mesab, 'Sala B', '{"v":1}', :outro);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c1, :mesaa, :mapaa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef'),
  (:cb, :mesab, :mapab, 'pgr', :outro, 0, '\x010203', '0123456789abcdef');

-- ------------------------------------------------------ as restrições da escolha
-- (como dono, direto na tabela)
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'oculto', 'x', 'oculta', null)$$, '23514');   -- oculto com texto
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'proprio', null, 'oculta', null)$$, '23514');  -- próprio sem texto
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'oculto', null, 'outra', null)$$, '23514');   -- arte outra sem ref
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'oculto', null, 'oculta', 'a.webp')$$, '23514'); -- arte oculta com ref
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'oculto', null, 'bestiario', 'bestiario/aboleth_criatura.webp')$$, '23514'); -- a arte do bestiário entrega o nome
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'proprio', 'Sombra', 'bestiario', 'bestiario/aboleth_criatura.webp')$$, '23514'); -- nem com nome próprio
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'automatico', 'x', 'oculta', null)$$, '23514'); -- modo que não existe
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'proprio', repeat('x', 81), 'oculta', null)$$, '23514'); -- 81 letras
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'proprio', E'a\nb', 'oculta', null)$$, '23514'); -- caractere de controle
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, 'oculto', null, 'outra', 'a b.webp')$$, '23514'); -- espaço no endereço
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', -1, 11, 'oculto', null, 'oculta', null)$$, '23514');  -- peça negativa
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 4294967296, 'oculto', null, 'oculta', null)$$, '23514'); -- passa do u32
-- A da galeria entrega o nome do mesmo jeito, e a miniatura também.
select t.erro(format($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 1, 11, %L, %L, 'bestiario', %L)$$, n.modo, n.texto, r.ref), '23514')
  from (values ('oculto', null), ('proprio', 'Sombra')) n(modo, texto),
       (values ('bestiario-galeria/aboleth_01.webp'), ('bestiario-galeria/aboleth_01_mini.webp')) r(ref);
select t.ok((select count(*) from public.grid_aparencia) = 0, 'nenhuma escolha torta entrou');
-- Uma nome com 80 letras e acento passa; o bestiário com o nome do bestiário passa.
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values (:c1, 1, 11, 'proprio', repeat('é', 80), 'oculta', null),
         (:c1, 2, 12, 'bestiario', 'Aboleth', 'bestiario', 'bestiario/aboleth_criatura.webp'),
         (:c1, 3, 13, 'bestiario', 'Aboleth', 'bestiario', 'bestiario-galeria/aboleth_01.webp'),
         (:c1, 4, 14, 'bestiario', 'Aboleth', 'bestiario', 'bestiario-galeria/aboleth_01_mini.webp');
select t.erro($$insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto, arte_modo, arte_ref)
  values ('dddddddd-2222-0000-0000-000000000001', 3, 11, 'proprio', 'outra com o mesmo número', 'oculta', null)$$, '23505'); -- o número da audiência é de uma peça só
delete from public.grid_aparencia;

-- ---------------------------------------------------------------- o acesso
set role authenticated; select t.jwt(:mestre);
select t.erro($$select * from public.grid_aparencia$$, '42501');
select t.erro($$select * from public.grid_vista_peca$$, '42501');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '42501');
select t.erro($$select public.grid_chave_do_mestre('dddddddd-2222-0000-0000-000000000001', 'aaaaaaaa-2222-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_aparencias_atuais('dddddddd-2222-0000-0000-000000000001', 'jogadores')$$, '42501');
select t.erro($$select public.grid_atualizar_aparencias('dddddddd-2222-0000-0000-000000000001', 'jogadores', '{}')$$, '42501');
reset role; set role anon; select t.jwt(null);
select t.erro($$select * from public.grid_aparencia$$, '42501');
select t.erro($$select public.grid_aparencias_do_mestre('dddddddd-2222-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '42501');
reset role; set role service_role;
select t.erro($$select public.grid_aparencias_atuais('dddddddd-2222-0000-0000-000000000001', 'jogadores')$$, '42501');
-- A chave só ao Mestre do combate: o jogador, o outro Mestre da mesa, o de outra mesa, e o combate que não existe, recebem nulo.
select public.grid_chave_do_mestre(:c1, :mestre) as k \gset
select t.ok(:'k' ~ '^[0-9a-f]{32}$', 'o Mestre do combate recebe a chave em hexadecimal');
select t.ok(public.grid_chave_do_mestre(:c1, :jogador) is null and public.grid_chave_do_mestre(:c1, :mestre2) is null
  and public.grid_chave_do_mestre(:c1, :outro) is null and public.grid_chave_do_mestre(:c1, :fora) is null
  and public.grid_chave_do_mestre('dddddddd-2222-0000-0000-0000000000ff', :mestre) is null,
  'jogador, outro Mestre da mesa, Mestre de outra mesa, de fora e combate que não existe: nulo');
-- Só o Mestre do combate escolhe.
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000002', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '42501');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000007', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '42501');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000004', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '42501');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-0000000000ff',
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, 'P0002');
select t.erro($$select public.grid_definir_aparencia(null,
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, 'proprio', 'Sombra', 'oculta', null)$$, '22004');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, null, 'Sombra', 'oculta', null)$$, '22004');
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000001', 10, 100, 'oculto', 'x', 'oculta', null)$$, '23514');   -- a restrição da tabela vale na função
reset role;
select t.ok((select count(*) from public.grid_aparencia) = 0, 'nenhuma recusa deixou escolha');

-- O teto de 1.024 escolhas por combate: a peça nova passa do teto e é recusada; a que já tem escolha sempre vale.
insert into public.grid_aparencia (combate_id, peca, numero_jogadores)
select :c1, g, 100000 + g from generate_series(1, 1024) g;
set role service_role;
select t.erro($$select public.grid_definir_aparencia('dddddddd-2222-0000-0000-000000000001',
  'aaaaaaaa-2222-0000-0000-000000000001', 5000, 6000, 'proprio', 'Demais', 'oculta', null)$$, '54000');
select public.grid_definir_aparencia(:c1, :mestre, 1, 100001, 'proprio', 'Ainda vale', 'oculta', null) as rteto \gset
reset role;
select t.ok((:'rteto'::jsonb->>'ok')::boolean and (select nome_texto = 'Ainda vale' from public.grid_aparencia where peca = 1)
  and (select count(*) from public.grid_aparencia) = 1024, 'no teto, trocar a escolha de uma peça que já tem vale, e a peça nova não entra');
delete from public.grid_aparencia where peca = 1;
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 5000, 6000, 'proprio', 'Cabe', 'oculta', null) as rteto2 \gset
reset role;
select t.ok((:'rteto2'::jsonb->>'ok')::boolean, 'abrindo uma vaga, a peça nova entra');
delete from public.grid_aparencia;

-- ----------------------------------- a escolha antes de a peça estar à vista
-- Nenhuma vista ainda: a escolha grava, e nada muda para os jogadores (sem nseq, sem mensagem).
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 10, 100, 'proprio', 'Sombra', 'outra',
  'c1/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.webp') as r1 \gset
reset role;
select t.ok((:'r1'::jsonb->>'ok')::boolean and not (:'r1'::jsonb->>'mudou')::boolean and (:'r1'::jsonb->>'nseq') = '0',
  'sem vista ainda: a escolha grava e nada muda');
select t.ok((select count(*) from public.grid_vista_peca) = 0 and t.mensagens(:c1) = 0, 'sem linha para o jogador e sem mensagem');
select t.ok((select numero_jogadores = 100 and nome_modo = 'proprio' and nome_texto = 'Sombra' and arte_modo = 'outra'
               from public.grid_aparencia where combate_id = :c1 and peca = 10), 'a escolha guardada');

-- ---------------------------------------------------- a peça entra na vista
-- A vista com: 100 (a de Sombra), 200 (sem escolha), 300 (do grupo, dono numérico).
set role service_role;
select t.grava(:c1, 0, t.uid(1), '{"tipo":"movida","peca":10}'::jsonb,
  t.vista(array[100, 200, 300], array[300], array[]::int[])) as g1 \gset
reset role;
select t.ok((select count(*) = 1 and min(numero) = 100 and min(nome) = 'Sombra'
                and min(arte) = 'c1/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.webp'
               from public.grid_vista_peca where combate_id = :c1),
  'só a peça da vista que tem escolha ganha linha: as sem escolha não');
select t.ok((:'g1'::jsonb->>'nseq') = '1' and (select nseq = 1 from public.grid_vista where combate_id = :c1),
  'a aparência que chegou com o lote andou o nseq');
select t.ok((select payload->>'n' = '1' and payload->>'a' = '1' from realtime.messages
              where topic = 'combate:dddddddd-2222-0000-0000-000000000001:jogadores'),
  'e a mensagem do lote leva o nseq novo');

-- ---------------------------------------- a escolha que muda o que se vê
-- 200 está à vista sem escolha: o Mestre escolhe o bestiário.
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 20, 200, 'bestiario', 'Lobo', 'bestiario',
  'bestiario/lobo_criatura.webp') as r3 \gset
reset role;
select t.ok((:'r3'::jsonb->>'mudou')::boolean and (:'r3'::jsonb->>'nseq') = '2', 'a escolha sobre peça à vista muda e anda o nseq');
select t.ok((select nome = 'Lobo' and arte = 'bestiario/lobo_criatura.webp'
               from public.grid_vista_peca where combate_id = :c1 and numero = 200), 'a linha do jogador é a escolha');
select t.ok((select count(*) = 1 and bool_and(payload = jsonb_build_object('n', 2, 'id', id) and event = 'aparencia' and private)
               from realtime.messages
              where topic = 'combate:dddddddd-2222-0000-0000-000000000001:jogadores' and event = 'aparencia'),
  'a mensagem de nome e arte leva só o nseq (e o id do Realtime), num evento próprio, no tópico privado');
select t.ok(t.mensagens(:c1) = 2, 'e a do lote');
-- A mesma escolha de novo: nada muda, nada sai.
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 20, 200, 'bestiario', 'Lobo', 'bestiario',
  'bestiario/lobo_criatura.webp') as r4 \gset
reset role;
select t.ok(not (:'r4'::jsonb->>'mudou')::boolean and (:'r4'::jsonb->>'nseq') = '2' and t.mensagens(:c1) = 2,
  'a mesma escolha não anda o nseq e não manda mensagem');
-- Só o nome muda: a arte fica.
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 20, 200, 'proprio', 'Lobo cinzento', 'outra',
  'c1/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000002.webp') as r5 \gset
reset role;
select t.ok((:'r5'::jsonb->>'mudou')::boolean and (:'r5'::jsonb->>'nseq') = '3'
  and (select nome = 'Lobo cinzento' and arte like 'c1/%0002.webp' from public.grid_vista_peca where numero = 200),
  'trocar o nome e a arte muda a linha');
-- Voltar a oculto nos dois: a linha some (a ausência diz oculto).
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 20, 200, 'oculto', null, 'oculta', null) as r6 \gset
reset role;
select t.ok((:'r6'::jsonb->>'mudou')::boolean and (select count(*) from public.grid_vista_peca where numero = 200) = 0,
  'oculto nos dois: a linha some');
select t.ok((select nome_modo = 'oculto' and arte_modo = 'oculta' from public.grid_aparencia where peca = 20),
  'e a escolha guardada diz oculto');

-- --------------------------------------- a marca guarda o que o grupo viu
-- 400 (peça 40) à vista com "Fantasma"; depois sai da vista e deixa a marca; o Mestre muda a escolha.
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 40, 400, 'proprio', 'Fantasma', 'oculta', null) as r7 \gset
select t.grava(:c1, 1, t.uid(2), '{"tipo":"movida","peca":40}'::jsonb,
  t.vista(array[100, 200, 300, 400], array[300], array[]::int[]), 'bbbbbbbbbbbbbbbb') as g2 \gset
reset role;
select t.ok((select nome = 'Fantasma' from public.grid_vista_peca where numero = 400), '400 à vista tem a linha');
set role service_role;
select t.grava(:c1, 2, t.uid(3), '{"tipo":"movida","peca":40}'::jsonb,
  t.vista(array[100, 200, 300], array[300], array[400]), 'cccccccccccccccc') as g3 \gset
reset role;
select t.ok((select nome = 'Fantasma' from public.grid_vista_peca where numero = 400), 'saiu da vista e deixou marca: a linha fica');
select nseq as nseq_antes from public.grid_vista where combate_id = :c1 \gset
select t.mensagens(:c1) as msgs_antes \gset
set role service_role;
select public.grid_definir_aparencia(:c1, :mestre, 40, 400, 'proprio', 'Outro nome', 'oculta', null) as r8 \gset
reset role;
select t.ok(not (:'r8'::jsonb->>'mudou')::boolean and (select nome = 'Fantasma' from public.grid_vista_peca where numero = 400)
  and (select nseq = :nseq_antes from public.grid_vista where combate_id = :c1) and t.mensagens(:c1) = :msgs_antes,
  'o Mestre muda a escolha de peça que só deixou marca: a marca não muda, sem nseq e sem mensagem');
-- Volta à vista: a linha vira a escolha de agora.
set role service_role;
select t.grava(:c1, 3, t.uid(4), '{"tipo":"movida","peca":40}'::jsonb,
  t.vista(array[100, 200, 300, 400], array[300], array[]::int[]), 'dddddddddddddddd') as g4 \gset
reset role;
select t.ok((select nome = 'Outro nome' from public.grid_vista_peca where numero = 400), 'a peça volta à vista com a escolha de agora');
-- Sai da vista sem marca: a linha some.
set role service_role;
select t.grava(:c1, 4, t.uid(5), '{"tipo":"retirada","peca":40}'::jsonb,
  t.vista(array[100, 200, 300], array[300], array[]::int[]), 'eeeeeeeeeeeeeeee') as g5 \gset
reset role;
select t.ok((select count(*) from public.grid_vista_peca where numero = 400) = 0, 'saiu sem marca: a linha some');
select t.ok((select count(*) from public.grid_aparencia where peca = 40) = 1,
  'a retirada não apaga a escolha (o desfazer da retirada a traz de volta)');

-- Lote nulo: nenhuma chamada ao gancho, nada muda.
select nseq as nseq_antes from public.grid_vista where combate_id = :c1 \gset
set role service_role;
select t.grava(:c1, 5, t.uid(6), '{"tipo":"movida","peca":99}'::jsonb, null) as g6 \gset
reset role;
select t.ok((select nseq = :nseq_antes from public.grid_vista where combate_id = :c1), 'lote nulo: o nseq fica');

-- ----------------------------------------------- a peça nova começa oculta
-- O Mestre reaproveita o número 40 numa peça NOVA (evento `colocada`): a escolha antiga não vai junto.
set role service_role;
select t.grava(:c1, 6, t.uid(7), '{"tipo":"colocada","peca":40}'::jsonb, null) as g7 \gset
reset role;
select t.ok((select count(*) from public.grid_aparencia where peca = 40) = 0 and
  (select count(*) from public.grid_aparencia where peca in (10, 20)) = 2,
  'a peça nova apaga só a escolha do número dela');

-- ------------------------------------------------- o que o jogador lê
set role authenticated; select t.jwt(:jogador);
select public.grid_visao_jogador(:c1) as vj \gset
select public.grid_lotes_desde(:c1, 0, (:'vj'::jsonb->>'nseq')::bigint) as ld_em_dia \gset
select public.grid_lotes_desde(:c1, 0, null) as ld_novo \gset
reset role;
-- Só o que está na vista dele, no número da audiência: 100 (Sombra). O 200 voltou a oculto; o 300 é do grupo.
select t.ok((:'vj'::jsonb->'aparencias') = jsonb_build_array(jsonb_build_object(
    'numero', 100, 'nome', 'Sombra', 'arte', 'c1/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.webp')),
  'o jogador lê só a aparência das peças da vista dele, no número da audiência');
select t.ok(not (:'vj'::jsonb->'aparencias'->0 ? 'peca') and not (:'vj'::jsonb->'aparencias'->0 ? 'nome_modo')
  and (select count(*) from jsonb_object_keys(:'vj'::jsonb->'aparencias'->0)) = 3,
  'e só numero, nome e arte: nem o número do motor, nem os modos');
select t.ok((:'ld_em_dia'::jsonb->'aparencias') = 'null'::jsonb, 'quem está com o nseq em dia não recebe as aparências de novo');
select t.ok((:'ld_novo'::jsonb->'aparencias') = (:'vj'::jsonb->'aparencias'), 'quem não manda o nseq recebe as de agora');
-- O jogador, o Mestre de outra mesa e quem é de fora não leem as escolhas do Mestre.
select t.mensagem($$select public.grid_aparencias_do_mestre('dddddddd-2222-0000-0000-0000000000ff')$$) as erro_fantasma \gset
set role authenticated;
select t.jwt(:jogador);
select t.ok(t.mensagem($$select public.grid_aparencias_do_mestre('dddddddd-2222-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o jogador não lê as escolhas do Mestre (o erro é o do combate que não existe)');
select t.jwt(:outro);
select t.ok(t.mensagem($$select public.grid_aparencias_do_mestre('dddddddd-2222-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o Mestre de outra mesa também não');
select t.jwt(:mestre2);
select t.ok(t.mensagem($$select public.grid_aparencias_do_mestre('dddddddd-2222-0000-0000-000000000001')$$) = :'erro_fantasma',
  'nem o outro Mestre da mesa (o combate é de quem o abriu)');
select t.jwt(:mestre);
select public.grid_aparencias_do_mestre(:c1) as am \gset
reset role;
select t.ok(jsonb_array_length(:'am'::jsonb) = 2 and (:'am'::jsonb->0->>'peca') = '10' and (:'am'::jsonb->0->'nome'->>'modo') = 'proprio'
  and (:'am'::jsonb->0->'arte'->>'modo') = 'outra' and (:'am'::jsonb->1->>'peca') = '20'
  and (:'am'::jsonb->1->'nome'->>'modo') = 'oculto', 'o Mestre lê as escolhas dele, com os modos');
-- O nome verdadeiro (grid_peca) nunca chega ao jogador: um canário em grid_peca.
insert into public.grid_peca (combate_id, peca, nome, ilustracao) values (:c1, 10, 'CANARIO-NOME-VERDADEIRO', 'bestiario/CANARIO_criatura.webp');
set role authenticated; select t.jwt(:jogador);
select (public.grid_visao_jogador(:c1))::text || (public.grid_lotes_desde(:c1, 0))::text as tudo \gset
reset role;
select t.ok(:'tudo' not like '%CANARIO%', 'o nome e a ilustração verdadeiros da peça não chegam ao jogador');
select t.ok((select count(*) from realtime.messages where payload::text like '%CANARIO%') = 0, 'nem ao canal');

-- ------------------------------------------- o que o jogador não lê (as tabelas)
set role authenticated; select t.jwt(:jogador);
select t.erro($$select * from public.grid_aparencia$$, '42501');
select t.erro($$select * from public.grid_vista_peca$$, '42501');
reset role;

-- ------------------------------------------------- as migrações de novo
\i :vista
\i :aparencia
select t.ok((select count(*) from public.grid_vista_peca) = 1 and (select min(nome) from public.grid_vista_peca) = 'Sombra'
  and (select count(*) from public.grid_aparencia) = 2, 'rodar as migrações de novo não toca nas linhas');
select t.ok(pg_get_functiondef(to_regprocedure('public.grid_atualizar_aparencias(uuid,text,text)')) like '%grid_vista_peca%',
  'rodar grid-vista.sql depois de grid-aparencia.sql não desfaz o ponto de extensão');

-- ------------------------------------------------------- apagar a mesa
delete from public.mesas where id in (:mesaa, :mesab);
select t.ok((select count(*) from public.grid_aparencia) = 0 and (select count(*) from public.grid_vista_peca) = 0,
  'apagar a mesa leva as escolhas e o que o jogador via');
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-2222-%';

\echo 'aparencia.sql: todas as provas passaram'
