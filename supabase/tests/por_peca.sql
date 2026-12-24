-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da peça posta pela ficha, pela criatura ou improvisada (grid-peca-origem.sql),
-- depois do `encerrar.sql` (usa as funções `t.*` de lá). Roda como dono, com `-v` em
-- `origem_sql` e `volta_sql`, os caminhos dos dois arquivos.
--
-- Ordem: a ficha que se lê, pôr, a repetição e o conflito, o que não entra, a peça que sai e a
-- que volta, o que o Mestre lê e grava, o que o jogador não vê, a ficha apagada, o encerrado, e a
-- migração de novo e a volta. A ficha que muda no meio: `fila_por_peca.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-9999-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-9999-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-9999-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-9999-0000-0000-000000000005'''
\set mesa     '''bbbbbbbb-9999-0000-0000-000000000001'''
\set mesa2    '''bbbbbbbb-9999-0000-0000-000000000002'''
\set mapa     '''cccccccc-9999-0000-0000-000000000001'''
\set c1       '''dddddddd-9999-0000-0000-000000000001'''
\set c2       '''dddddddd-9999-0000-0000-000000000002'''
\set nada     '''dddddddd-9999-0000-0000-0000000000ff'''
\set kael     '''eeeeeeee-9999-0000-0000-000000000001'''
\set vaga     '''eeeeeeee-9999-0000-0000-000000000002'''
\set longa    '''eeeeeeee-9999-0000-0000-000000000003'''
\set alheia   '''eeeeeeee-9999-0000-0000-000000000004'''
\set semficha '''eeeeeeee-9999-0000-0000-0000000000ff'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa das fichas', :mestre), (:mesa2, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa2, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:c1, :mesa, :mapa, :mestre);
select t.combate(:c2, :mesa, :mapa, :mestre);
insert into public.personagens (id, nome, dono_id, mesa_id, ficha, vaga) values
  (:kael, 'CANARIO-FICHA', :ja, :mesa, '{"atributos": {"destreza": 3}}', null),
  (:vaga, 'Vaga', :mestre, :mesa, '{"atributos": {}}', 'Guerreiro'),
  (:longa, 'Longa', :ja, :mesa, jsonb_build_object('historia', repeat('a', 524288)), null),
  (:alheia, 'Alheia', :outro, :mesa2, '{"segredo": 1}', null);

create or replace function t.le(p_ficha uuid, p_intencao uuid default gen_random_uuid(),
  p_quem uuid default 'aaaaaaaa-9999-0000-0000-000000000001') returns jsonb language sql as $$
  select t.do_servidor(format('public.grid_carregar_para_por(%L, %L, %L, %L)',
    'dddddddd-9999-0000-0000-000000000001', p_quem, p_intencao, p_ficha))::jsonb
$$;
-- Põe a peça `p_peca` no lance `p_seq` do combate 1.
create or replace function t.poe(p_seq bigint, p_id uuid, p_peca bigint, p_origem text, p_ficha uuid default null,
  p_criatura text default null, p_dono text default '"mestre"', p_eventos jsonb default null, p_nome text default 'Peça',
  p_quem uuid default 'aaaaaaaa-9999-0000-0000-000000000001', p_numeros text default '{"raio":23}') returns text language sql as $$
  select t.do_servidor(format('public.grid_anexar_peca(%L, %s, %L, %L, %L, ''BAUG'', ''1111111111111111'', false,
      null, null, null, null, %L, %L, %L, %L, %L)',
    'dddddddd-9999-0000-0000-000000000001', p_seq - 1, p_quem, p_id,
    coalesce(p_eventos, jsonb_build_array(jsonb_build_object('v', 1, 'seq', p_seq, 'tipo', 'colocada', 'peca', p_peca,
      'corpo', jsonb_build_object('dono', p_dono::jsonb)))),
    p_nome, p_origem, p_ficha, p_criatura, p_numeros))
$$;
create or replace function t.anda(p_seq bigint, p_evento jsonb) returns text language sql as $$
  select t.do_servidor(format('public.grid_anexar_com_mapa(%L, %s, %L, gen_random_uuid(), %L, ''BAUG'', ''1111111111111111'',
      false, null, null, null, null)', 'dddddddd-9999-0000-0000-000000000001', p_seq - 1,
    'aaaaaaaa-9999-0000-0000-000000000001', jsonb_build_array(p_evento || jsonb_build_object('v', 1, 'seq', p_seq))))
$$;
create or replace function t.as_pecas() returns jsonb language sql as $$
  select t.pergunta('aaaaaaaa-9999-0000-0000-000000000001',
    'public.grid_pecas_do_mestre(''dddddddd-9999-0000-0000-000000000001'')')::jsonb
$$;

-- ------------------------------------------------------------ a ficha que se lê
select t.ok(t.le(:kael)->'ficha' = jsonb_build_object('vaga', false, 'texto', '{"atributos": {"destreza": 3}}'),
  'a ficha da mesa vem com o texto');
select t.ok(t.le(:vaga)#>'{ficha,vaga}' = 'true', 'a vaga vem marcada');
select t.ok(t.le(:longa)->'ficha' = '{"vaga": false, "texto": null}', 'a longa demais vem sem o texto');
select t.ok((t.le(:alheia) = t.le(:semficha)) and t.le(:alheia)->'ficha' = 'null' and t.le(:alheia)->>'seq' = '0',
  'a de outra mesa e a que não existe dão a mesma resposta');
select t.ok(t.le(null)->'ficha' = 'null', 'sem ficha pedida, nula');
select t.ok(t.le(:kael, gen_random_uuid(), :ja) is null and t.le(:kael, gen_random_uuid(), :mestre2) is null
  and t.le(:kael, gen_random_uuid(), :outro) is null, 'só o Mestre do combate carrega');

-- ------------------------------------------------------------------------ pôr
select t.ok((t.pergunta(:ja, format('public.grid_abrir_do_jogador(%L)', :c1))::jsonb)->'eu' = '1', 'o jogador abre e tem o N 1');
select t.poe(1, t.uid(9901), 1, 'ficha', :kael, null, '1', null, 'Kael') as r \gset
select t.ok(:'r'::jsonb->'ok' = 'true' and :'r'::jsonb->'peca' = jsonb_build_object('peca', 1, 'nome', 'Kael', 'origem', 'ficha',
    'ficha', :kael, 'criatura', null, 'numeros', '{"raio": 23}'::jsonb), 'a peça da ficha entra, com os números');
select t.ok(t.poe(2, t.uid(9902), 2, 'criatura', null, 'CANARIO-lobo')::jsonb#>>'{peca,criatura}' = 'CANARIO-lobo', 'a da criatura');
select t.ok(t.poe(3, t.uid(9903), 3, 'improvisada')::jsonb#>>'{peca,origem}' = 'improvisada', 'a improvisada');
select t.ok(t.poe(4, t.uid(9904), 4, 'ficha', :vaga)::jsonb#>>'{peca,ficha}' = :vaga, 'a vaga entra como peça do Mestre');
select t.ok((select array_agg((p->>'peca')::int) = '{1,2,3,4}' from jsonb_array_elements(t.as_pecas()) p), 'o Mestre lê as quatro');

-- ------------------------------------------------------ a repetição e o conflito
select t.poe(1, t.uid(9901), 1, 'ficha', :kael, null, '1', null, 'Outro nome') as r2 \gset
select t.ok(:'r2'::jsonb->'repetida' = 'true' and :'r2'::jsonb->'peca' = :'r'::jsonb->'peca', 'a repetição devolve a peça gravada');
select t.ok(t.le(:kael, t.uid(9901))->'peca' = :'r'::jsonb->'peca' and t.le(:kael, t.uid(9901))->'ficha' = 'null',
  'e a leitura da repetição também');
select t.ok(t.poe(2, gen_random_uuid(), 9, 'improvisada')::jsonb->>'ok' = 'false', 'o conflito não grava');
select t.ok(jsonb_array_length(t.as_pecas()) = 4, 'nem deixa linha');

-- --------------------------------------------------------------- o que não entra
select t.ok((select count(distinct r) = 1 and min(r) = '23503: ficha_desconhecida' from (values
    (t.poe(5, gen_random_uuid(), 5, 'ficha', :alheia)), (t.poe(5, gen_random_uuid(), 5, 'ficha', :semficha))) v(r)),
  'a ficha de outra mesa e a que não existe: a mesma recusa');
select t.ok(t.poe(5, gen_random_uuid(), 5, 'ficha', :vaga, null, '1') = '23503: vaga_sem_jogador', 'a vaga com dono jogador');
select t.ok((select bool_and(r like '22004: %') from (values
    (t.poe(5, gen_random_uuid(), 5, null)), (t.poe(5, gen_random_uuid(), 5, 'ficha')),
    (t.poe(5, gen_random_uuid(), 5, 'criatura', :kael, 'lobo')),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, null)),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, 'x', :mestre, null))) v(r)), 'o argumento que falta');
select t.ok((select bool_and(r like '23514: %') from (values
    (t.poe(5, gen_random_uuid(), 5, 'criatura')), (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, 'lobo')),
    (t.poe(5, gen_random_uuid(), 5, 'outra')),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, 'x', :mestre, '[]')),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, 'x', :mestre,
      jsonb_build_object('a', repeat('a', 32768))::text))) v(r)), 'a origem sem par e os números fora da forma');
select t.ok((select bool_and(r = '22023: esperava_uma_colocada') from (values
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, null, '[{"v":1,"seq":5,"tipo":"movida","peca":5}]')),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, null,
      '[{"v":1,"seq":5,"tipo":"colocada","peca":5},{"v":1,"seq":6,"tipo":"colocada","peca":6}]'))) v(r)), 'nenhuma ou duas peças');
select t.ok((select bool_and(r like '42501: %') from (values
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, 'x', :ja)),
    (t.poe(5, gen_random_uuid(), 5, 'improvisada', null, null, '"mestre"', null, 'x', :mestre2))) v(r)), 'só o Mestre do combate põe');
select t.ok((select seq from public.grid_combate where id = :c1) = 4 and jsonb_array_length(t.as_pecas()) = 4,
  'e nada do que foi recusado ficou, nem o evento');

-- ----------------------------------------------- a peça que sai e a que volta
select t.ok(t.entrou(t.anda(5, '{"tipo":"retirada","peca":2}')) and jsonb_array_length(t.as_pecas()) = 4, 'tirar deixa a linha');
select t.ok(t.entrou(t.anda(6, '{"tipo":"desfeito","evento":5}')) and jsonb_array_length(t.as_pecas()) = 4,
  'desfazer a retirada traz a peça com os números');
select t.ok(t.entrou(t.anda(7, '{"tipo":"retirada","peca":2}'))
  and t.poe(8, t.uid(9908), 2, 'criatura', null, 'rato')::jsonb#>>'{peca,criatura}' = 'rato', 'o número reusado fica com os da nova');
select t.ok(t.poe(2, t.uid(9902), 2, 'criatura', null, 'CANARIO-lobo')::jsonb->'peca' = 'null',
  'a repetição da que saiu não devolve a da outra');
select t.ok(t.entrou(t.anda(9, '{"tipo":"desfeito","evento":8}'))
  and jsonb_array_length(t.as_pecas()) = 3 and not t.as_pecas() @> '[{"peca": 2}]', 'desfazer o pôr tira a linha');
select t.ok(t.entrou(t.anda(10, '{"tipo":"desfeito","evento":7}'))
  and jsonb_array_length(t.as_pecas()) = 3 and not t.as_pecas() @> '[{"peca": 2}]', 'e a de antes volta sem os números da outra');
select t.ok(t.entrou(t.anda(11, '{"tipo":"colocada"}')) and jsonb_array_length(t.as_pecas()) = 3, 'o evento sem número não derruba nada');
select t.ok(t.entrou(t.anda(12, '{"tipo":"colocada","peca":3}')) and jsonb_array_length(t.as_pecas()) = 2,
  'a peça posta pelo caminho de antes apaga a linha da velha');

-- -------------------------------------------------- o que o Mestre lê e grava
select t.ok(t.direto(:mestre, format('update public.grid_peca set nome = ''Kael, o velho'', ilustracao = ''x.webp'',
    enquadramento = ''{"x":1}'' where combate_id = %L and peca = 1', :c1)) = '1'
  and t.as_pecas()->0->>'nome' = 'Kael, o velho', 'o Mestre muda o nome, a ilustração e o enquadramento');
select t.ok(t.direto(:mestre, format('insert into public.grid_peca (combate_id, peca, nome, ilustracao) values (%L, 20, ''Solta'', ''y'')', :c1)) = '1'
  and jsonb_array_length(t.as_pecas()) = 2, 'e põe a linha sem origem, que não vem na lista');
select t.ok((select bool_and(t.direto(:mestre, format('update public.grid_peca set %s where combate_id = %L and peca = 1', x, :c1)) like '42501: %')
    from unnest(array['origem = null', 'numeros = ''{}''', 'seq = 1', 'ficha_id = null', 'criatura = ''x''', 'peca = 8',
      'combate_id = gen_random_uuid()']) x), 'e não muda o que é do servidor');
select t.ok((select bool_and(t.direto(:mestre, format('insert into public.grid_peca (combate_id, peca, nome, %s) values (%L, 21, ''x'', %s)', c, :c1, v)) like '42501: %')
    from (values ('ficha_id', 'gen_random_uuid()'), ('criatura', '''x'''), ('origem', '''improvisada'''), ('numeros', '''{}'''), ('seq', '1')) x(c, v)),
  'nem ao pôr a linha');
select t.ok(t.direto(:mestre, format('delete from public.grid_peca where combate_id = %L and peca = 20', :c1)) = '1', 'e apaga a dele');
select t.ok((select count(distinct r) = 1 and min(r) = 'P0002: combate_inexistente' from (values
    (t.pergunta(:ja, format('public.grid_pecas_do_mestre(%L)', :c1))), (t.pergunta(:mestre2, format('public.grid_pecas_do_mestre(%L)', :c1))),
    (t.pergunta(:outro, format('public.grid_pecas_do_mestre(%L)', :c1))), (t.pergunta(:mestre, format('public.grid_pecas_do_mestre(%L)', :nada))),
    (t.pergunta(:mestre, 'public.grid_pecas_do_mestre(null)'))) v(r)), 'quem não é o Mestre do combate recebe um erro só');
select t.ok(t.pergunta(:mestre, format('public.grid_pecas_do_mestre(%L)', :c2)) = '[]', 'combate sem peça: lista vazia');

-- ------------------------------------------------------ o que o jogador não vê
select t.ok((select count(*) = 4 and bool_and(r not like '%CANARIO%' and r not like '%improvisada%' and r not like '%"numeros"%') from (values
    (t.pergunta(:ja, format('public.grid_abrir_do_jogador(%L)', :c1))), (t.pergunta(:ja, format('public.grid_leitura_do_jogador(%L)', :c1))),
    (t.pergunta(:ja, format('public.grid_lotes_do_jogador(%L, 0)', :c1))), (t.pergunta(:ja, format('public.grid_combates_da_mesa(%L)', :mesa)))) v(r)),
  'nada da origem nas leituras do jogador');
select t.ok(not exists (select 1 from realtime.messages where topic like 'combate:dddddddd-9999-%'
    and (payload::text like '%CANARIO%' or payload::text like '%numeros%' or payload::text like '%origem%')), 'nem nos avisos');
select t.jwt(:ja); set role authenticated;
select t.ok((select count(*) from public.grid_peca) = 0, 'nem na tabela');
reset role; select t.jwt(null);

-- ---------------------------------------------------------- a ficha que mudou
update public.personagens set mesa_id = :mesa2 where id = :kael;
select t.ok(t.poe(1, t.uid(9901), 1, 'ficha', :kael, null, '1')::jsonb#>>'{peca,peca}' = '1', 'a repetição vale com a ficha em outra mesa');
delete from public.personagens where id = :kael;
select t.ok(t.as_pecas()->0 @> '{"peca": 1, "origem": "ficha", "ficha": null, "numeros": {"raio": 23}}',
  'a ficha apagada deixa a peça, com os números');
delete from public.personagens where id = :semficha;

-- -------------------------------------------------------------- o encerrado
select t.encerra(:mestre, :c1, true) as e \gset
select t.ok(t.poe(13, gen_random_uuid(), 5, 'improvisada') = 'PT409: combate_encerrado', 'o encerrado não recebe peça');
select t.ok(t.poe(1, t.uid(9901), 1, 'ficha', :semficha, null, '1')::jsonb#>>'{peca,peca}' = '1', 'mas responde a repetição');
select t.ok(jsonb_array_length(t.as_pecas()) = 2, 'e a lista se lê');

-- ------------------------------------------------- a migração de novo e a volta
select t.as_pecas() as antes \gset
\i :origem_sql
select t.ok(t.as_pecas() = :'antes'::jsonb, 'de novo, a migração não muda as peças');
\i :volta_sql
select t.ok((select count(*) from public.grid_peca where combate_id = :c1) = 2
  and not exists (select 1 from information_schema.columns where table_name = 'grid_peca' and column_name in ('origem', 'numeros', 'seq'))
  and has_table_privilege('authenticated', 'public.grid_peca', 'insert')
  and has_table_privilege('authenticated', 'public.grid_peca', 'update'), 'a volta deixa as linhas e devolve a gravação ao Mestre');
\i :origem_sql
select t.ok(t.as_pecas() = '[]', 'e a ida de novo entra, sem inventar origem');
\echo 'por_peca.sql: todas as provas passaram'
