-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da anotação do Mestre na peça (grid-anotacao.sql), depois das outras
-- migrações e do `aparencia.sql` (usa as funções `t.*` de lá). Roda com
-- `psql -v ON_ERROR_STOP=1 -v anotacao=<caminho do grid-anotacao.sql>` como dono.
--
-- Ordem: as restrições do texto, o acesso, o teto, a gravação que não deixa
-- rastro, o aviso do esbarrão, a anotação que nasceu depois, a peça nova e a
-- retirada, o que o jogador lê, a migração de novo e apagar a mesa.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-3333-0000-0000-000000000001'''
\set jogador  '''aaaaaaaa-3333-0000-0000-000000000002'''
\set outro    '''aaaaaaaa-3333-0000-0000-000000000004'''
\set mestre2  '''aaaaaaaa-3333-0000-0000-000000000007'''
\set mesaa    '''bbbbbbbb-3333-0000-0000-00000000000a'''
\set mesab    '''bbbbbbbb-3333-0000-0000-00000000000b'''
\set mapaa    '''cccccccc-3333-0000-0000-00000000000a'''
\set mapab    '''cccccccc-3333-0000-0000-00000000000b'''
\set c1       '''dddddddd-3333-0000-0000-000000000001'''
\set cb       '''dddddddd-3333-0000-0000-00000000000b'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:jogador), (:outro), (:mestre2);
insert into public.mesas (id, nome, mestre_id) values (:mesaa, 'Mesa A', :mestre), (:mesab, 'Mesa B', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesaa, :mestre, 'mestre'), (:mesaa, :jogador, 'jogador'), (:mesaa, :mestre2, 'mestre'),
  (:mesab, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapaa, :mesaa, 'Sala A', '{"v":1}', :mestre), (:mapab, :mesab, 'Sala B', '{"v":1}', :outro);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c1, :mesaa, :mapaa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef'),
  (:cb, :mesab, :mapab, 'pgr', :outro, 0, '\x010203', '0123456789abcdef');

-- Uma gravação do servidor no combate 1, com o evento dado (versão 2, como o
-- `esbarrou`) e sem lote, salvo se vier a vista.
create or replace function t.poe(p_esperado bigint, p_evento jsonb, p_vista text default null)
returns jsonb language sql as $$
  select public.grid_anexar_com_vista('dddddddd-3333-0000-0000-000000000001', p_esperado,
    'aaaaaaaa-3333-0000-0000-000000000001', gen_random_uuid(),
    jsonb_build_array(p_evento || jsonb_build_object('v', 2, 'seq', p_esperado + 1)),
    'BAUG', '1111111111111111', false,
    case when p_vista is null then null else '{"v":1,"tipo":"vista"}' end, p_vista,
    case when p_vista is null then null else 'aaaaaaaaaaaaaaaa' end)
$$;
create or replace function t.anota(p_peca bigint, p_texto text)
returns jsonb language sql as $$
  select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001',
    'aaaaaaaa-3333-0000-0000-000000000001', p_peca, p_texto)
$$;

-- ------------------------------------------------------ as restrições do texto
set role service_role;
select t.erro($$select t.anota(4, '')$$, '23514');                       -- vazio (apagar é nulo)
select t.erro($$select t.anota(4, E' \n\t ')$$, '23514');                -- só espaço
select t.erro($$select t.anota(4, repeat('é', 2001))$$, '23514');        -- 2.001 letras
select t.erro($$select t.anota(4, E'a\rb')$$, '23514');                  -- caractere de controle
select t.erro($$select t.anota(4, E'a\u0085b')$$, '23514');              -- controle C1
select t.erro($$select t.anota(-1, 'x')$$, '23514');
select t.erro($$select t.anota(4294967296, 'x')$$, '23514');
select t.erro($$select t.anota(null, 'x')$$, '22004');
select t.erro($$select public.grid_definir_anotacao(null, 'aaaaaaaa-3333-0000-0000-000000000001', 4, 'x')$$, '22004');
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001', null, 4, 'x')$$, '22004');
reset role;
select t.ok((select count(*) from public.grid_anotacao) = 0, 'nenhuma anotação torta entrou');
set role service_role;
select t.anota(4, repeat('é', 2000));
select t.anota(5, E'Ataca\tquem encostar.\nDepois foge.');
reset role;
select t.ok((select count(*) from public.grid_anotacao) = 2, '2.000 letras com acento, tabulação e quebra de linha passam');
delete from public.grid_anotacao;

-- ---------------------------------------------------------------- o acesso
-- Ninguém lê a tabela direto, nem o Mestre; as funções do servidor são só dele.
set role authenticated; select t.jwt(:mestre);
select t.erro($$select * from public.grid_anotacao$$, '42501');
select t.erro($$insert into public.grid_anotacao (combate_id, peca, texto, desde_seq)
  values ('dddddddd-3333-0000-0000-000000000001', 4, 'x', 0)$$, '42501');
select t.erro($$select t.anota(4, 'x')$$, '42501');
select t.erro($$select public.grid_avisos('dddddddd-3333-0000-0000-000000000001',
  'aaaaaaaa-3333-0000-0000-000000000001', 1, 10)$$, '42501');
select t.jwt(:jogador);
select t.erro($$select * from public.grid_anotacao$$, '42501');
reset role; set role anon; select t.jwt(null);
select t.erro($$select * from public.grid_anotacao$$, '42501');
select t.erro($$select public.grid_anotacoes_do_mestre('dddddddd-3333-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_eventos_com_avisos('dddddddd-3333-0000-0000-000000000001', 0)$$, '42501');
-- Só o Mestre do combate anota: o jogador, o outro Mestre da mesa e o de outra mesa, não.
reset role; set role service_role;
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001',
  'aaaaaaaa-3333-0000-0000-000000000002', 4, 'x')$$, '42501');
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001',
  'aaaaaaaa-3333-0000-0000-000000000007', 4, 'x')$$, '42501');
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001',
  'aaaaaaaa-3333-0000-0000-000000000004', 4, 'x')$$, '42501');
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-0000000000ff',
  'aaaaaaaa-3333-0000-0000-000000000001', 4, 'x')$$, 'P0002');
reset role;
select t.ok((select count(*) from public.grid_anotacao) = 0, 'nenhuma recusa deixou anotação');
-- Nem para apagar: a anotação que existe fica.
set role service_role;
select t.anota(4, 'fica');
select t.erro($$select public.grid_definir_anotacao('dddddddd-3333-0000-0000-000000000001',
  'aaaaaaaa-3333-0000-0000-000000000002', 4, null)$$, '42501');
reset role;
select t.ok((select texto = 'fica' from public.grid_anotacao where peca = 4), 'o jogador não apaga a anotação');
delete from public.grid_anotacao;

-- ------------------------------------------------------------------ o teto
insert into public.grid_anotacao (combate_id, peca, texto, desde_seq)
select :c1, g, 'n', 0 from generate_series(1, 1024) g;
set role service_role;
select t.erro($$select t.anota(5000, 'Demais')$$, '54000');
select t.anota(1, 'Ainda vale');
select t.anota(2, null);
select t.anota(5000, 'Cabe');
reset role;
select t.ok((select count(*) from public.grid_anotacao) = 1024
  and (select texto = 'Ainda vale' from public.grid_anotacao where peca = 1)
  and (select count(*) from public.grid_anotacao where peca = 2) = 0,
  'no teto, trocar vale, a peça nova não entra, e apagar uma abre a vaga');
delete from public.grid_anotacao;

-- ------------------------------------------------ a gravação não deixa rastro
set role service_role;
select t.poe(0, '{"tipo":"movida","peca":1}', t.vista(array[100], array[100], array[]::int[]));
reset role;
select t.mensagens(:c1) as msgs \gset
select to_jsonb(v)::text as vista_antes from public.grid_vista v where combate_id = :c1 \gset
set role service_role;
select t.anota(4, 'CANARIO-ANOTACAO: ataca quem encostar');
select t.anota(9, 'CANARIO-ANOTACAO: foge');
reset role;
select t.ok((select to_jsonb(v)::text = :'vista_antes' from public.grid_vista v where combate_id = :c1)
  and (select seq = 1 from public.grid_combate where id = :c1)
  and (select count(*) from public.grid_evento where combate_id = :c1) = 1
  and t.mensagens(:c1) = :msgs,
  'anotar não grava evento, não anda seq, aseq nem nseq e não manda mensagem');

-- ------------------------------------------------------------------ o aviso
-- 2: esbarra na 4 (anotada). 3: numa porta de número 4. 4: na 7, sem anotação.
-- 5: outro evento que cita a 4. 6: na 9 (anotada).
set role service_role;
select t.poe(1, '{"tipo":"esbarrou","peca":1,"em":{"peca":4},"pos":[250,380]}');
select t.poe(2, '{"tipo":"esbarrou","peca":1,"em":{"muro":4},"pos":[250,380]}');
select t.poe(3, '{"tipo":"esbarrou","peca":1,"em":{"peca":7},"pos":[250,380]}');
select t.poe(4, '{"tipo":"escondida","peca":4,"em":{"peca":4}}');
select t.poe(5, '{"tipo":"esbarrou","peca":1,"em":{"peca":9},"pos":[250,380]}');
select public.grid_avisos(:c1, :mestre, 1, 6) as av \gset
select public.grid_avisos(:c1, :mestre, 3, 5) as av_meio \gset
select t.ok(public.grid_avisos(:c1, :jogador, 1, 6) = '[]' and public.grid_avisos(:c1, :mestre2, 1, 6) = '[]'
  and public.grid_avisos(:c1, :outro, 1, 6) = '[]' and public.grid_avisos(:c1, null, 1, 6) = '[]'
  and public.grid_avisos('dddddddd-3333-0000-0000-0000000000ff', :mestre, 1, 6) = '[]',
  'jogador, outro Mestre da mesa, Mestre de outra mesa, ninguém e combate que não existe: nenhum aviso');
reset role;
select t.ok(:'av'::jsonb = jsonb_build_array(
    jsonb_build_object('seq', 2, 'peca', 4, 'texto', 'CANARIO-ANOTACAO: ataca quem encostar'),
    jsonb_build_object('seq', 6, 'peca', 9, 'texto', 'CANARIO-ANOTACAO: foge')),
  'só o esbarrou numa peça anotada tem aviso (nem porta, nem peça sem anotação, nem outro evento)');
select t.ok(:'av_meio'::jsonb = '[]', 'só os eventos da faixa pedida');

-- O texto editado vale para o esbarrão que já houve; a anotação que nasce depois dele, não.
set role service_role;
select t.anota(4, 'CANARIO-ANOTACAO: texto novo');
select t.anota(7, 'CANARIO-ANOTACAO: nasceu depois');
select public.grid_avisos(:c1, :mestre, 1, 6) as av2 \gset
select t.poe(6, '{"tipo":"esbarrou","peca":1,"em":{"peca":7},"pos":[250,380]}');
select public.grid_avisos(:c1, :mestre, 7, 7) as av3 \gset
reset role;
select t.ok((:'av2'::jsonb->0->>'texto') = 'CANARIO-ANOTACAO: texto novo' and jsonb_array_length(:'av2'::jsonb) = 2,
  'o aviso leva o texto de agora, e a anotação nova não vale para o esbarrão antigo');
select t.ok((:'av3'::jsonb->0->>'texto') = 'CANARIO-ANOTACAO: nasceu depois', 'e vale para o seguinte');

-- ------------------------------------------------ o que o Mestre lê
set role authenticated; select t.jwt(:mestre);
select public.grid_eventos_desde(:c1, 0) as ed \gset
select public.grid_eventos_com_avisos(:c1, 0) as ea \gset
select public.grid_eventos_com_avisos(:c1, 2, 3) as ea_pag \gset
select public.grid_eventos_com_avisos(:c1, null) as ea_nulo \gset
select public.grid_eventos_com_avisos(:c1, 7) as ea_dia \gset
select public.grid_anotacoes_do_mestre(:c1) as am \gset
reset role;
select t.ok((:'ea'::jsonb - 'avisos') = :'ed'::jsonb || '{"encerrado": false}' and jsonb_array_length(:'ea'::jsonb->'avisos') = 3,
  'grid_eventos_com_avisos é o grid_eventos_desde mais os avisos e a marca de encerrado');
select t.ok((:'ea_pag'::jsonb->>'ate') = '5' and (:'ea_pag'::jsonb->'avisos') = '[]',
  'os avisos são só os dos eventos da página');
select t.ok(:'ea_nulo'::jsonb = :'ea'::jsonb and (:'ea_dia'::jsonb->'avisos') = '[]', 'seq nulo é do começo; em dia, nada');
select t.ok(jsonb_array_length(:'am'::jsonb) = 3 and (:'am'::jsonb->0) =
  jsonb_build_object('peca', 4, 'texto', 'CANARIO-ANOTACAO: texto novo'), 'o Mestre lê as anotações dele, em ordem de peça');

-- ------------------------------------------------- o que o jogador não lê
select t.mensagem($$select public.grid_visao_atual('dddddddd-3333-0000-0000-0000000000ff')$$) as fantasma \gset
set role authenticated;
select t.jwt(:jogador);
select t.ok(t.mensagem($$select public.grid_anotacoes_do_mestre('dddddddd-3333-0000-0000-000000000001')$$) = :'fantasma'
  and t.mensagem($$select public.grid_eventos_com_avisos('dddddddd-3333-0000-0000-000000000001', 0)$$) = :'fantasma',
  'o jogador recebe o erro do combate que não existe');
select t.jwt(:outro);
select t.ok(t.mensagem($$select public.grid_anotacoes_do_mestre('dddddddd-3333-0000-0000-000000000001')$$) = :'fantasma'
  and t.mensagem($$select public.grid_eventos_com_avisos('dddddddd-3333-0000-0000-000000000001', 0)$$) = :'fantasma',
  'o Mestre de outra mesa também');
select t.jwt(:mestre2);
select t.ok(t.mensagem($$select public.grid_anotacoes_do_mestre('dddddddd-3333-0000-0000-000000000001')$$) = :'fantasma'
  and t.mensagem($$select public.grid_eventos_com_avisos('dddddddd-3333-0000-0000-000000000001', 0)$$) = :'fantasma',
  'e o outro Mestre da mesa (o combate é de quem o abriu)');
-- O canário, com um lote novo no canal: nada do que o jogador alcança traz o texto.
reset role; set role service_role;
select t.poe(7, '{"tipo":"movida","peca":4}', t.vista(array[100, 400], array[100], array[]::int[]));
reset role; set role authenticated; select t.jwt(:jogador);
select (public.grid_visao_jogador(:c1))::text || (public.grid_lotes_desde(:c1, 0))::text as tudo \gset
reset role;
select t.ok(:'tudo' not like '%CANARIO%' and t.mensagens(:c1) = :msgs + 1
  and (select count(*) from realtime.messages where payload::text like '%CANARIO%') = 0,
  'a anotação não chega ao jogador nem ao canal, com um lote novo');
select t.ok((select count(*) from public.grid_evento where evento::text like '%CANARIO%') = 0, 'nem ao evento gravado');

-- ------------------------------------------ a retirada, a peça nova e apagar
set role service_role;
select t.poe(8, '{"tipo":"retirada","peca":4}');
reset role;
select t.ok((select count(*) from public.grid_anotacao where peca = 4) = 1, 'a retirada não apaga (o desfazer a traz de volta)');
set role service_role;
select t.poe(9, '{"tipo":"colocada","peca":4}');
reset role;
select t.ok((select count(*) from public.grid_anotacao where peca = 4) = 0
  and (select count(*) from public.grid_anotacao) = 2, 'a peça nova apaga só a anotação do número dela');
set role service_role;
select t.anota(4, 'da peça nova');
select public.grid_avisos(:c1, :mestre, 1, 10) as av4 \gset
select t.anota(9, null);
select t.anota(9, null) as de_novo \gset
reset role;
select t.ok((select bool_and((x->>'peca') <> '4') from jsonb_array_elements(:'av4'::jsonb) x),
  'a anotação da peça nova não aparece no esbarrão da peça antiga de mesmo número');
select t.ok((select count(*) from public.grid_anotacao where peca = 9) = 0 and (:'de_novo'::jsonb->>'ok')::boolean,
  'texto nulo apaga, e apagar o que não existe vale');

-- ------------------------------------------------- a migração de novo
\i :anotacao
select t.ok((select count(*) from public.grid_anotacao) = 2, 'rodar a migração de novo não toca nas linhas');

-- ------------------------------------------------------- apagar a mesa
delete from public.mesas where id in (:mesaa, :mesab);
select t.ok((select count(*) from public.grid_anotacao) = 0, 'apagar a mesa leva as anotações');
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-3333-%';

\echo 'anotacao.sql: todas as provas passaram'
