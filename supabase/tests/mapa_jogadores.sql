-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do mapa dos jogadores (grid-mapa-jogadores.sql), depois do `aparencia.sql`
-- (usa as funções `t.*` de lá) e com o `grid-jogador.sql` já aplicado. Roda com
-- `psql -v ON_ERROR_STOP=1 -v mapa_sql=<caminho do grid-mapa-jogadores.sql>` como dono.
--
-- Ordem: as concessões, abrir o combate com a vista e o mapa, o que cada um lê, a
-- gravação (o mapa novo, o igual, o que não vem), a mensagem e a ordem dela, a
-- repetição, o conflito, o erro no meio, o combate de antes, o teto da mensagem, a
-- migração de novo e apagar a mesa.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-5555-0000-0000-000000000001'''
\set ja       '''aaaaaaaa-5555-0000-0000-000000000002'''
\set outro    '''aaaaaaaa-5555-0000-0000-000000000003'''
\set mesa     '''bbbbbbbb-5555-0000-0000-000000000001'''
\set mapa     '''cccccccc-5555-0000-0000-000000000001'''
\set antigo   '''dddddddd-5555-0000-0000-000000000001'''
\set i1       '''eeeeeeee-5555-0000-0000-000000000001'''
-- O texto com espaço e acento: volta com os mesmos bytes.
\set m1       '''{"v":3,  "x":"é"}'''
\set m2       '''{"v":4,  "x":"é"}'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do mapa', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :ja, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Sala', '{"v":4,"secreta":true}', :mestre);
-- Um combate como os de antes desta migração: sem vista e sem mapa.
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:antigo, :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef');

create or replace function t.abre(p_usuario uuid, p_vista text default '{"v":1,"pecas":[]}',
  p_hv text default 'aaaaaaaaaaaaaaaa', p_mapa text default '{"v":3}')
returns jsonb language sql as $$
  select public.grid_abrir_combate(p_usuario, 'bbbbbbbb-5555-0000-0000-000000000001',
    'cccccccc-5555-0000-0000-000000000001', 'pgr', 'AQID', '0123456789abcdef', p_vista, p_hv, p_mapa)
$$;
-- Uma gravação do Mestre, com lote ou sem, e com o texto do mapa ou sem.
create or replace function t.grava(p_combate uuid, p_esperado bigint, p_mapa text, p_lote boolean default true,
  p_intencao uuid default gen_random_uuid(), p_autor uuid default 'aaaaaaaa-5555-0000-0000-000000000001',
  p_vista text default '{"v":1,"pecas":[]}')
returns jsonb language sql as $$
  select public.grid_anexar_com_mapa(p_combate, p_esperado, p_autor, p_intencao,
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', p_esperado + 1, 'tipo', 'porta')),
    'BAUG', '1111111111111111', false,
    case when p_lote then '{"v":1,"tipo":"vista"}' end, case when p_lote then p_vista end,
    case when p_lote then 'aaaaaaaaaaaaaaaa' end, p_mapa)
$$;
create or replace function t.guardado(p_combate uuid) returns jsonb language sql as $$
  select jsonb_build_array(mseq, aseq, texto) from public.grid_mapa_jogadores where combate_id = p_combate
$$;
-- As mensagens do combate, na ordem em que saíram.
create or replace function t.canal(p_combate uuid) returns jsonb language sql as $$
  select coalesce(jsonb_agg(jsonb_build_array(event, payload - 'id') order by ordem), '[]'::jsonb)
    from realtime.messages where topic = 'combate:' || p_combate || ':jogadores' and private
$$;

-- ------------------------------------------------------------- as concessões
create or replace function t.nega_mapa(p_navegador boolean, p_servidor boolean) returns void
language plpgsql as $$
declare cmd text;
begin
  foreach cmd in array array[
    'select * from public.grid_mapa_jogadores', 'delete from public.grid_mapa_jogadores',
    'update public.grid_mapa_jogadores set mseq = 9',
    'select public.grid_mapa_de_agora(gen_random_uuid())']
  loop
    perform t.erro(cmd, '42501');
  end loop;
  if not p_navegador then
    perform t.erro('select public.grid_lotes_do_jogador(gen_random_uuid(), 0)', '42501');
  end if;
  if not p_servidor then
    perform t.erro('select t.abre(gen_random_uuid())', '42501');
    perform t.erro('select t.grava(gen_random_uuid(), 0, null)', '42501');
    perform t.erro('select public.grid_carregar_com_mapa(gen_random_uuid(), gen_random_uuid())', '42501');
  end if;
end $$;
set role anon;          select t.nega_mapa(false, false); reset role;
set role authenticated; select t.jwt(:mestre); select t.nega_mapa(true, false);
select t.jwt(:ja);      select t.nega_mapa(true, false); reset role;
select t.jwt(null);
set role service_role;  select t.nega_mapa(false, true); reset role;

-- ----------------------------------------------------------- abrir o combate
set role service_role;
select t.erro($$select t.abre('aaaaaaaa-5555-0000-0000-000000000002')$$, '42501');
select t.erro($$select t.abre('aaaaaaaa-5555-0000-0000-000000000001', null)$$, '22004');
select t.erro($$select t.abre('aaaaaaaa-5555-0000-0000-000000000001', '{"v":1}', null)$$, '22004');
select t.erro($$select t.abre('aaaaaaaa-5555-0000-0000-000000000001', '{"v":1}', 'aaaaaaaaaaaaaaaa', null)$$, '22004');
-- O mapa que o banco recusa não deixa o combate para trás.
select t.erro($$select t.abre('aaaaaaaa-5555-0000-0000-000000000001', '{"v":1}', 'aaaaaaaaaaaaaaaa', '{')$$, '23514');
reset role;
select t.ok((select count(*) from public.grid_combate where mesa_id = :mesa) = 1, 'nada do que falhou ficou');
set role service_role;
select t.abre(:mestre, '{"v":1,"pecas":[]}', 'aaaaaaaaaaaaaaaa', :m1) as aberto \gset
reset role;
select :'aberto'::jsonb->>'id' as cid \gset
select t.ok(:'aberto'::jsonb = jsonb_build_object('id', :'cid', 'seq', 0, 'hash', '0123456789abcdef')
  and t.guardado(:'cid') = jsonb_build_array(1, 0, :m1)
  and (select vista = '{"v":1,"pecas":[]}' and hash_visao = 'aaaaaaaaaaaaaaaa' and aseq = 0
         from public.grid_vista where combate_id = :'cid')
  and (select vista is null from public.grid_vista where combate_id = :antigo),
  'abrir guarda a vista e o mapa deste combate, e só dele');
select t.ok(t.canal(:'cid') = '[]' and not exists (select 1 from public.grid_lote where combate_id = :'cid'),
  'sem mensagem e sem lote');

-- -------------------------------------------------------- o que cada um lê
set role authenticated;
select t.jwt(:ja);
select public.grid_abrir_do_jogador(:'cid') as abriu \gset
select public.grid_lotes_do_jogador(:'cid', 0) as l0 \gset
select public.grid_lotes_do_jogador(:'cid', 0, 0, 1) as l1 \gset
select public.grid_lotes_do_jogador(:'cid', 0, 0, 7) as l7 \gset
select public.grid_lotes_desde(:'cid', 0, 0) as desde \gset
select t.jwt(:mestre);
select public.grid_lotes_do_jogador(:'cid', 0) as lm \gset
select t.jwt(:outro);
select t.mensagem(format('select public.grid_lotes_do_jogador(%L, 0)', :'cid')) as m1x \gset
select t.mensagem($$select public.grid_lotes_do_jogador('dddddddd-5555-0000-0000-0000000000ff', 0)$$) as m2x \gset
reset role;
select t.jwt(null);
select t.ok(:'abriu'::jsonb->'mapa' = jsonb_build_object('m', 1, 'a', 0, 't', :m1)
  and :'abriu'::jsonb->>'vista' = '{"v":1,"pecas":[]}' and :'abriu'::jsonb->'aseq' = '0',
  'quem entra antes da primeira intenção já tem a vista e o mapa, com os mesmos bytes');
select t.ok(:'l0'::jsonb->'mapa' = :'abriu'::jsonb->'mapa' and :'l7'::jsonb->'mapa' = :'abriu'::jsonb->'mapa'
  and :'l1'::jsonb = :'desde'::jsonb || '{"mapa": null, "mseq": 1, "encerrado": false}' and :'lm'::jsonb = :'l0'::jsonb,
  'o mapa só vem a quem não tem o de agora; o resto é o `grid_lotes_desde`');
select t.ok(:'m1x' = :'m2x' and :'m1x' like 'P0002%', 'quem não é da mesa recebe o erro do combate que não existe');
select t.ok(position('secreta' in :'abriu') = 0 and position('secreta' in :'l0') = 0, 'o mapa do Mestre não sai');

-- -------------------------------------------------------------- a gravação
set role service_role;
select t.ok(public.grid_carregar_com_mapa(:'cid', :mestre)
  = public.grid_carregar_vista(:'cid', :mestre) || '{"tem_mapa": true}'
  and public.grid_carregar_com_mapa(:antigo, :mestre)->'tem_mapa' = 'false'
  and public.grid_carregar_com_mapa(:'cid', :ja) is null, 'a carga é a de sempre, e diz se há mapa');
select t.grava(:'cid', 0, null) as g1 \gset
select t.grava(:'cid', 1, :m1) as g2 \gset
reset role;
select t.ok(:'g1'::jsonb->'seq' = '1' and :'g2'::jsonb->'seq' = '2' and t.guardado(:'cid') = jsonb_build_array(1, 0, :m1)
  and (select jsonb_agg(x->0) from jsonb_array_elements(t.canal(:'cid')) x) = '["lote", "lote"]',
  'sem mapa, ou com o mesmo texto, nada anda e só o lote sai');
set role service_role;
select t.grava(:'cid', 2, :m2, true, :i1) as g3 \gset
reset role;
select t.ok(:'g3'::jsonb->'aseq' = '3' and t.guardado(:'cid') = jsonb_build_array(2, 3, :m2)
  and t.canal(:'cid')->2 = jsonb_build_array('mapa', jsonb_build_object('m', 2, 'a', 3, 't', :m2))
  and t.canal(:'cid')->3->0 = '"lote"' and t.canal(:'cid')->3->1->'a' = '3'
  and jsonb_array_length(t.canal(:'cid')) = 4,
  'o texto novo anda o mseq, e a mensagem sai antes do lote, com o aseq dele');
-- Com lotes gravados, os quatro pedidos do jogador chegam inteiros ao `grid_lotes_desde`: de onde, os nomes e o limite.
set role authenticated;
select t.jwt(:ja);
select bool_and(public.grid_lotes_do_jogador(:'cid', a, n, 0, l) - 'mapa' - 'mseq' - 'encerrado' = public.grid_lotes_desde(:'cid', a, n, l)) as iguais,
       min(jsonb_array_length(public.grid_lotes_do_jogador(:'cid', a, n, 0, l)->'lotes')) as menos
  from (values (0, null::bigint, 1), (0, 0, 2), (1, 9, 1), (1, null, 200)) x(a, n, l) \gset
reset role;
select t.jwt(null);
select t.ok(:'iguais' and :menos = 1, 'os lotes pedidos são os do `grid_lotes_desde`, com o mesmo limite');
-- A repetição e o conflito não tocam no mapa, mesmo com outro texto.
set role service_role;
select t.grava(:'cid', 2, :m1, true, :i1) as rep \gset
select t.grava(:'cid', 3, :m1, true, :i1) as rep2 \gset
select t.grava(:'cid', 2, :m1) as con \gset
select t.erro(format($$select t.grava(%L, 3, '{"v":9}', true, gen_random_uuid(), 'aaaaaaaa-5555-0000-0000-000000000002')$$, :'cid'), '42501');
-- Um erro depois do mapa desfaz o mapa e a mensagem.
select t.erro(format($$select t.grava(%L, 3, '{"v":9}', true, gen_random_uuid(), 'aaaaaaaa-5555-0000-0000-000000000001', 'x')$$, :'cid'), '23514');
select t.erro($$select t.grava('dddddddd-5555-0000-0000-0000000000ff', 0, '{"v":9}')$$, 'P0002');
reset role;
select t.ok(:'rep'::jsonb->'repetida' = 'true' and :'rep2'::jsonb->'repetida' = 'true' and :'con'::jsonb->'conflito' = 'true'
  and t.guardado(:'cid') = jsonb_build_array(2, 3, :m2) and jsonb_array_length(t.canal(:'cid')) = 4,
  'a repetição, o conflito, quem não é o Mestre e o erro no meio não mudam o mapa nem mandam mensagem');
-- Sem lote, o mapa novo vale com a vista que já está lá.
set role service_role;
select t.grava(:'cid', 3, :m1, false) as g4 \gset
reset role;
select t.ok(t.guardado(:'cid') = jsonb_build_array(3, 3, :m1) and not (:'g4'::jsonb ? 'aseq')
  and t.canal(:'cid')->4 = jsonb_build_array('mapa', jsonb_build_object('m', 3, 'a', 3, 't', :m1)),
  'sem lote, o aseq é o de agora');
-- O combate de antes: a primeira gravação põe o mapa.
set role service_role;
select t.grava(:antigo, 0, :m1);
select t.ok(public.grid_carregar_com_mapa(:antigo, :mestre)->'tem_mapa' = 'true', 'o combate de antes ganhou o mapa');
reset role;
select t.ok(t.guardado(:antigo) = jsonb_build_array(1, 1, :m1), 'com o aseq do primeiro lote');
-- A intenção de um jogador passa pelo mesmo caminho.
set role service_role;
select public.grid_anexar_do_jogador(:'cid', 4, :ja, gen_random_uuid(), '[{"v":1,"seq":5,"tipo":"porta"}]',
  'BAUG', '1111111111111111', false, null, null, null, :m2) from (select public.grid_carregar_jogador(:'cid', :ja, gen_random_uuid(), true)) x;
reset role;
select t.ok(t.guardado(:'cid') = jsonb_build_array(4, 3, :m2), 'a gravação do jogador leva o mapa adiante');

-- ------------------------------------------------- 128 KiB: com e sem o texto
set role service_role;
select t.grava(:'cid', 5, '"' || repeat('a', 131070) || '"');
select t.grava(:'cid', 6, '"' || repeat('a', 131071) || '"');
reset role;
select t.ok((select jsonb_agg(jsonb_build_array(x->1->'m', x->1 ? 't') order by x->1->'m')
               from jsonb_array_elements(t.canal(:'cid')) x where x->>0 = 'mapa' and (x->1->>'m')::int >= 5)
    = '[[5, true], [6, false]]', 'acima de 128 KiB a mensagem vai sem o texto');
select t.ok(octet_length(t.guardado(:'cid')->>2) = 131073, 'e o banco o guarda inteiro');

-- ------------------------------------------ a migração de novo, e o cascade
select md5(string_agg(g::text, '|' order by g.combate_id)) as antes from public.grid_mapa_jogadores g \gset
\i :mapa_sql
select t.ok((select md5(string_agg(g::text, '|' order by g.combate_id)) from public.grid_mapa_jogadores g) = :'antes',
  'a migração de novo não muda nada');
delete from public.mesas where id = :mesa;
select t.ok((select count(*) from public.grid_mapa_jogadores) = 0, 'apagar a mesa leva o mapa');
delete from realtime.messages where topic in ('combate:' || :'cid' || ':jogadores', 'combate:' || :antigo || ':jogadores');
delete from auth.users where id::text like 'aaaaaaaa-5555-%';

\echo 'mapa_jogadores.sql: todas as provas passaram'
