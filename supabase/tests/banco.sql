-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do banco da mesa (grid-mesa.sql) contra o esquema de apoio.
-- Roda com `psql -v ON_ERROR_STOP=1` como dono do banco; cada seção troca de
-- papel (`set role`) e de usuário (`request.jwt.claims`) como o PostgREST faz.
-- Qualquer falha derruba o script. Ordem: dados, mapa, combate, gravação, bases,
-- leitura, peças, apagar a mesa.

\set ON_ERROR_STOP on

create schema if not exists t;
grant usage on schema t to public;

create or replace function t.ok(cond boolean, msg text) returns void
language plpgsql as $$
begin
  if cond is not true then raise exception 'FALHOU: %', msg; end if;
end $$;

-- Espera o erro com este SQLSTATE (e nenhum outro, e não a ausência de erro).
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

-- A mensagem do erro, para comparar duas recusas.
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

-- ---------------------------------------------------------------- dados
-- Os usuários: um Mestre (da mesa A), um jogador da mesa A, o Mestre de outra
-- mesa (B) e uma conta de fora de tudo (a do administrador, que o banco não
-- trata de modo especial).
\set mestre   '''aaaaaaaa-0000-0000-0000-000000000001'''
\set jogador  '''aaaaaaaa-0000-0000-0000-000000000002'''
\set outro    '''aaaaaaaa-0000-0000-0000-000000000003'''
\set fora     '''aaaaaaaa-0000-0000-0000-000000000004'''
\set mestre2  '''aaaaaaaa-0000-0000-0000-000000000005'''
\set mesaa    '''bbbbbbbb-0000-0000-0000-00000000000a'''
\set mesab    '''bbbbbbbb-0000-0000-0000-00000000000b'''
\set mapaa    '''cccccccc-0000-0000-0000-00000000000a'''
\set combate  '''dddddddd-0000-0000-0000-000000000001'''
\set ficha    '''eeeeeeee-0000-0000-0000-000000000001'''

reset role;
select t.jwt(null);

insert into auth.users (id) values (:mestre), (:jogador), (:outro), (:fora), (:mestre2);
insert into public.mesas (id, nome, mestre_id) values
  (:mesaa, 'Mesa A', :mestre), (:mesab, 'Mesa B', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesaa, :mestre, 'mestre'), (:mesaa, :jogador, 'jogador'), (:mesab, :outro, 'mestre'),
  (:mesaa, :mestre2, 'mestre');   -- um segundo Mestre da mesa, que não abriu o combate
insert into public.personagens (id, dono_id, mesa_id, nome) values
  (:ficha, :jogador, :mesaa, 'Ficha do jogador');

-- ----------------------------------------------------------------- mapa
select t.jwt(:mestre); set role authenticated;
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por)
  values (:mapaa, :mesaa, 'Sala', '{"v":1}', :mestre);
select t.ok((select count(*) from public.grid_mapa) = 1, 'o Mestre lê o mapa que pôs');
select t.erro($$update public.grid_mapa set nome = 'x'$$, '42501');          -- sem update
select t.erro($$insert into public.grid_mapa (mesa_id, nome, texto, criado_por)
  values ('bbbbbbbb-0000-0000-0000-00000000000b', 'x', '{}', 'aaaaaaaa-0000-0000-0000-000000000001')$$, '42501'); -- mesa de outro
select t.erro($$insert into public.grid_mapa (mesa_id, nome, texto, criado_por)
  values ('bbbbbbbb-0000-0000-0000-00000000000a', 'x', '{}', 'aaaaaaaa-0000-0000-0000-000000000002')$$, '42501'); -- em nome de outro

select t.jwt(:jogador); set role authenticated;
select t.ok((select count(*) from public.grid_mapa) = 0, 'o jogador não lê mapa');
select t.erro($$insert into public.grid_mapa (mesa_id, nome, texto, criado_por)
  values ('bbbbbbbb-0000-0000-0000-00000000000a', 'x', '{}', 'aaaaaaaa-0000-0000-0000-000000000002')$$, '42501');
delete from public.grid_mapa;                                                   -- zero linhas: a RLS esconde
select t.jwt(:outro); set role authenticated;
select t.ok((select count(*) from public.grid_mapa) = 0, 'o Mestre de outra mesa não lê o mapa');
delete from public.grid_mapa;
select t.jwt(:fora); set role authenticated;
select t.ok((select count(*) from public.grid_mapa) = 0, 'quem é de fora não lê o mapa');
reset role; select t.jwt(null); set role anon;
select t.erro($$select * from public.grid_mapa$$, '42501');
reset role;
select t.ok((select count(*) from public.grid_mapa) = 1, 'ninguém além do Mestre apagou o mapa');

-- ---------------------------------------------------------- o combate
-- Só a função do servidor abre.
set role authenticated; select t.jwt(:mestre);
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000001',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a', 'pgr', 'AQID', '0123456789abcdef')$$, '42501');
reset role; set role anon;
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000001',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a', 'pgr', 'AQID', '0123456789abcdef')$$, '42501');
reset role; set role service_role;
-- O jogador não abre; o Mestre de outra mesa também não.
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000002',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a', 'pgr', 'AQID', '0123456789abcdef')$$, '42501');
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000003',
  'bbbbbbbb-0000-0000-0000-00000000000b', 'cccccccc-0000-0000-0000-00000000000a', 'pgr', 'AQID', '0123456789abcdef')$$, '23503'); -- mapa de outra mesa
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000001',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a', 'xx', 'AQID', '0123456789abcdef')$$, '23514'); -- sistema
select t.erro($$select public.grid_criar_combate('aaaaaaaa-0000-0000-0000-000000000001',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a', 'pgr', 'AQID', 'HASH')$$, '23514');
select (public.grid_criar_combate(:mestre, :mesaa, :mapaa, 'pgr', 'AQID', '0123456789abcdef')->>'id') as combate_novo \gset
reset role;
-- Fixa o id para o resto do roteiro (só o teste, como dono, sem as chaves).
set session_replication_role = replica;
update public.grid_combate set id = :combate where id = :'combate_novo';
update public.grid_base set combate_id = :combate where combate_id = :'combate_novo';
update public.grid_chave set combate_id = :combate where combate_id = :'combate_novo';
update public.grid_vista set combate_id = :combate where combate_id = :'combate_novo';
set session_replication_role = origin;

select t.ok((select count(*) from public.grid_base where combate_id = :combate and seq = 0) = 1,
  'o combate novo nasce com o base 0');
select t.erro($$delete from public.grid_mapa where id = 'cccccccc-0000-0000-0000-00000000000a'$$, '23503'); -- mapa em uso

-- O texto do mapa só vai para o Mestre da mesa, e só o mapa dela.
set role service_role;
select t.ok(public.grid_mapa_do_mestre(:mestre, :mesaa, :mapaa) = '{"v":1}', 'o Mestre recebe o texto do mapa');
select t.ok(public.grid_mapa_do_mestre(:jogador, :mesaa, :mapaa) is null
  and public.grid_mapa_do_mestre(:outro, :mesaa, :mapaa) is null
  and public.grid_mapa_do_mestre(:outro, :mesab, :mapaa) is null
  and public.grid_mapa_do_mestre(:mestre, :mesab, :mapaa) is null
  and public.grid_mapa_do_mestre(:mestre, :mesaa, 'cccccccc-0000-0000-0000-0000000000ff') is null,
  'jogador, outro Mestre, mesa trocada e mapa que não existe recebem nulo');
reset role;
set role authenticated; select t.jwt(:mestre);
select t.erro($$select public.grid_mapa_do_mestre('aaaaaaaa-0000-0000-0000-000000000001',
  'bbbbbbbb-0000-0000-0000-00000000000a', 'cccccccc-0000-0000-0000-00000000000a')$$, '42501');
reset role;

-- ------------------------------------------------------- a gravação
set role service_role;
\set e1 '[{"v":1,"seq":1,"tipo":"colocada"}]'

select t.ok((public.grid_anexar_eventos(:combate, 0, :mestre, 'f0000000-0000-0000-0000-000000000001',
  :'e1', 'BAUG', '1111111111111111', false)->>'ok')::boolean, 'a primeira gravação entra');
select t.ok((select seq = 1 and hash = '1111111111111111' and instantaneo = '\x040506'::bytea
  from public.grid_combate where id = :combate), 'o combate leva o seq, o hash e o instantâneo novos');

-- A repetição da rede: os mesmos eventos, nada gravado de novo.
select t.ok((public.grid_anexar_eventos(:combate, 0, :mestre, 'f0000000-0000-0000-0000-000000000001',
  :'e1', 'BAUG', '1111111111111111', false)->>'repetida')::boolean, 'a mesma intenção volta repetida');
select t.ok(jsonb_array_length(public.grid_anexar_eventos(:combate, 0, :mestre, 'f0000000-0000-0000-0000-000000000001',
  :'e1', 'BAUG', '1111111111111111', false)->'eventos') = 1, 'e devolve os eventos que gravou');
select t.ok((select count(*) from public.grid_evento where combate_id = :combate) = 1, 'sem evento a mais');

-- O seq esperado errado: conflito, nada gravado.
select t.ok((public.grid_anexar_eventos(:combate, 0, :mestre, 'f0000000-0000-0000-0000-000000000002',
  :'e1', 'BAUG', '2222222222222222', false)->>'conflito')::boolean, 'seq esperado velho dá conflito');
select t.ok((select count(*) from public.grid_evento where combate_id = :combate) = 1
  and (select seq from public.grid_combate where id = :combate) = 1, 'o conflito não grava');

-- Buraco, repetição e seq torto: a transação desfaz.
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":3,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":2,"tipo":"colocada"},{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":2,"tipo":"colocada"},{"v":1,"seq":4,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');          -- sem a versão
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":100,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');    -- versão fora de 1 a 99 (a 2 vale: grid-evento-v2.sql)
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[3]', 'BAUG', '3333333333333333', false)$$, '23514');                                    -- não é objeto
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[]', 'BAUG', '3333333333333333', false)$$, '22023');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '{"seq":2}', 'BAUG', '3333333333333333', false)$$, '22023');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', 'nao-e-hash', false)$$, '23514');          -- hash torto
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', '***', '3333333333333333', false)$$, '22023');   -- base64 torto
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', null,
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '22004');   -- argumento nulo
select t.ok((select count(*) from public.grid_evento where combate_id = :combate) = 1
  and (select seq from public.grid_combate where id = :combate) = 1
  and (select count(*) from public.grid_intencao where combate_id = :combate) = 1,
  'nenhuma recusa deixou rastro: a transação desfez tudo');

-- Quem grava é o Mestre do combate.
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000002', 'f0000000-0000-0000-0000-000000000004',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');   -- jogador
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000003', 'f0000000-0000-0000-0000-000000000004',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');   -- Mestre de outra mesa
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-0000000000ff', 0,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000004',
  '[{"v":1,"seq":1,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, 'P0002');   -- combate que não existe

-- Versão e seq são NÚMEROS no evento: o texto "1" tem o mesmo `->>` e não passa.
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000007',
  '[{"v":"1","seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000007',
  '[{"v":1,"seq":"2","tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000007',
  '[{"v":1.0,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000007',
  '[{"v":1,"seq":2.0,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '23514');

-- A versão do evento é 1 ou 2 (a fatia d do Grid trouxe eventos de versão 2: o
-- CHECK de `grid-mesa.sql` só aceitava a 1, e `grid-evento-v2.sql` o relaxa). A verdadeira
-- conferência da versão é do motor. A aceita é desfeita no fim (o roteiro segue em seq 1).
reset role;
create or replace function t.versao_aceita(v text) returns void language plpgsql as $f$
begin
  perform public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
    'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-0000000000a9',
    ('[{"v":' || v || ',"seq":2,"tipo":"escondida"}]')::jsonb, 'BAUG', '3333333333333333', false);
  raise exception 'aceita';
end $f$;
set role service_role;
select t.erro($$select t.versao_aceita('2')$$, 'P0001');     -- a nossa exceção 'aceita': entrou, e foi desfeita
select t.erro($$select t.versao_aceita('1')$$, 'P0001');
select t.erro($$select t.versao_aceita('3')$$, '23514');      -- a próxima versão do motor pede migração
select t.erro($$select t.versao_aceita('99')$$, '23514');
select t.erro($$select t.versao_aceita('0')$$, '23514');
select t.erro($$select t.versao_aceita('100')$$, '23514');
select t.erro($$select t.versao_aceita('-1')$$, '23514');
select t.erro($$select t.versao_aceita('"2"')$$, '23514');
select t.erro($$select t.versao_aceita('2.0')$$, '23514');
select t.erro($$select t.versao_aceita('null')$$, '23514');
select t.erro($$select t.versao_aceita('[2]')$$, '23514');
select t.ok((select seq from public.grid_combate where id = :combate) = 1
  and (select count(*) from public.grid_evento where combate_id = :combate) = 1,
  'nenhuma das versões deixou evento: o roteiro segue em seq 1');

-- Um `desfeito` torto desfaz o lote inteiro e não apaga base nenhum.
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito"}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- sem o campo evento
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":-1}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento negativo
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":0}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento zero
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":"1"}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento em texto
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":1.5}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento fracionário
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":null}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento nulo
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":2}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento é o próprio seq
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":9}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento no futuro
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000008',
  '[{"v":1,"seq":2,"tipo":"desfeito","evento":99999999999999999999}]', 'BAUG', '3333333333333333', true)$$, '22023'); -- evento enorme
select t.ok((select array_agg(seq order by seq) from public.grid_base where combate_id = 'dddddddd-0000-0000-0000-000000000001') = array[0]::bigint[]
  and (select seq from public.grid_combate where id = 'dddddddd-0000-0000-0000-000000000001') = 1
  and (select count(*) from public.grid_evento where combate_id = 'dddddddd-0000-0000-0000-000000000001') = 1,
  'o desfeito torto não grava nem apaga base');

-- Outro Mestre da mesma mesa não grava no combate de quem o abriu.
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000005', 'f0000000-0000-0000-0000-000000000009',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');

-- O evento é só acréscimo.
reset role;
select t.erro($$update public.grid_evento set autor = autor$$, '42501');

-- ------------------------------------------- quem executa o grid_anexar_eventos
select t.jwt(:mestre);
set role authenticated;
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000005',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');
select t.erro($$select public.grid_carregar('dddddddd-0000-0000-0000-000000000001', 'aaaaaaaa-0000-0000-0000-000000000001', null)$$, '42501');
select t.erro($$select public.grid_historico('dddddddd-0000-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_eh_mestre('bbbbbbbb-0000-0000-0000-00000000000a', 'aaaaaaaa-0000-0000-0000-000000000001')$$, '42501');
reset role; set role anon;
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000005',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');
reset role;

-- ------------------------------------------------ as tabelas fechadas
select t.jwt(:mestre);
set role authenticated;
select t.erro($$select * from public.grid_evento$$, '42501');
select t.erro($$select * from public.grid_base$$, '42501');
select t.erro($$select * from public.grid_combate$$, '42501');
select t.erro($$select * from public.grid_intencao$$, '42501');
select t.erro($$insert into public.grid_evento (combate_id, seq, evento, autor)
  values ('dddddddd-0000-0000-0000-000000000001', 9, '{"v":1,"seq":9}', 'aaaaaaaa-0000-0000-0000-000000000001')$$, '42501');
reset role; set role anon;
select t.erro($$select * from public.grid_evento$$, '42501');
select t.erro($$select * from public.grid_combate$$, '42501');
reset role;

-- ---------------------------------------------------- a leitura do Mestre
select t.jwt(:mestre); set role authenticated;
select t.ok((public.grid_visao_atual(:combate)->>'hash') = '1111111111111111'
  and (public.grid_visao_atual(:combate)->>'instantaneo') = 'BAUG'
  and (public.grid_visao_atual(:combate)->'combate'->>'seq')::int = 1, 'grid_visao_atual do Mestre');
select t.ok((public.grid_eventos_desde(:combate, 0)->>'seq')::int = 1
  and jsonb_array_length(public.grid_eventos_desde(:combate, 0)->'eventos') = 1
  and not (public.grid_eventos_desde(:combate, 0)->>'mais')::boolean, 'grid_eventos_desde do Mestre');
select t.ok(jsonb_array_length(public.grid_eventos_desde(:combate, 1)->'eventos') = 0, 'nada depois do último');

-- Quem não é o Mestre do combate, e o combate que não existe, recebem a MESMA recusa.
select t.ok(t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-0000000000ff')$$) like 'P0002:%', 'inexistente: P0002');
reset role;
select t.jwt(:jogador); set role authenticated;
select t.ok(t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-000000000001')$$)
  = t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-0000000000ff')$$), 'jogador: igual ao inexistente');
select t.ok(t.mensagem($$select public.grid_eventos_desde('dddddddd-0000-0000-0000-000000000001', 0)$$)
  = t.mensagem($$select public.grid_eventos_desde('dddddddd-0000-0000-0000-0000000000ff', 0)$$), 'jogador: grid_eventos_desde igual ao inexistente');
reset role;
select t.jwt(:outro); set role authenticated;
select t.ok(t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-000000000001')$$)
  = t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-0000000000ff')$$), 'Mestre de outra mesa: igual ao inexistente');
reset role;
select t.jwt(:fora); set role authenticated;
select t.ok(t.mensagem($$select public.grid_eventos_desde('dddddddd-0000-0000-0000-000000000001', 0)$$) like 'P0002:%', 'de fora: P0002');
reset role;
-- O outro Mestre da mesa não é o Mestre DESTE combate (quem o abriu).
select t.jwt(:mestre2); set role authenticated;
select t.ok(t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-000000000001')$$)
  = t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-0000000000ff')$$), 'o outro Mestre da mesa: igual ao inexistente');
select t.ok((select count(*) from public.grid_peca) = 0, 'e não lê as peças');
reset role;
-- Quem abriu o combate e deixou de ser Mestre da mesa perde o acesso.
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesaa and user_id = :mestre;
select t.jwt(:mestre); set role authenticated;
select t.ok(t.mensagem($$select public.grid_visao_atual('dddddddd-0000-0000-0000-000000000001')$$) like 'P0002:%', 'rebaixado: sem acesso');
reset role;
set role service_role;
select t.ok(public.grid_carregar(:combate, :mestre) is null, 'rebaixado: o grid_carregar também nega');
select t.erro($$select public.grid_anexar_eventos('dddddddd-0000-0000-0000-000000000001', 1,
  'aaaaaaaa-0000-0000-0000-000000000001', 'f0000000-0000-0000-0000-000000000006',
  '[{"v":1,"seq":2,"tipo":"colocada"}]', 'BAUG', '3333333333333333', false)$$, '42501');
reset role;
update public.mesa_membros set papel = 'mestre' where mesa_id = :mesaa and user_id = :mestre;
-- O grid_carregar só entrega o combate ao Mestre dele.
set role service_role;
select t.ok(public.grid_carregar(:combate, :mestre) is not null, 'o Mestre do combate carrega');
select t.ok(public.grid_carregar(:combate, :mestre)->'repetida' = 'null'::jsonb
  and public.grid_carregar(:combate, :mestre, 'f0000000-0000-0000-0000-0000000000aa')->'repetida' = 'null'::jsonb,
  'sem intenção gravada não há repetida');
select t.ok((public.grid_carregar(:combate, :mestre, 'f0000000-0000-0000-0000-000000000001')->'repetida'->>'seq_de')::int = 1
  and jsonb_array_length(public.grid_carregar(:combate, :mestre, 'f0000000-0000-0000-0000-000000000001')->'repetida'->'eventos') = 1
  and public.grid_carregar(:combate, :mestre, 'f0000000-0000-0000-0000-000000000001')->'repetida'->>'hash' = '1111111111111111',
  'a intenção gravada volta como repetida, com os eventos e o hash');
select t.ok(public.grid_carregar(:combate, :jogador) is null and public.grid_carregar(:combate, :outro) is null
  and public.grid_carregar(:combate, :mestre2) is null and public.grid_carregar(:combate, :fora) is null
  and public.grid_carregar('dddddddd-0000-0000-0000-0000000000ff', :mestre) is null, 'os outros recebem nulo');
reset role;
select t.jwt(null); set role anon;
select t.erro($$select public.grid_visao_atual('dddddddd-0000-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_eventos_desde('dddddddd-0000-0000-0000-000000000001', 0)$$, '42501');
reset role;

-- ------------------------------------------------------------ os bases
-- Cinco gravações com base: o base 0 fica, mais os dois mais novos.
set role service_role;
select t.ok((public.grid_anexar_eventos(:combate, s - 1, :mestre,
  ('f1000000-0000-0000-0000-00000000000' || s)::uuid,
  jsonb_build_array(jsonb_build_object('v', 1, 'seq', s, 'tipo', 'tick')),
  'BAUG', lpad(s::text, 16, '0'), true)->>'ok')::boolean, 'base no seq ' || s)
  from generate_series(2, 6) as s;
reset role;
select t.ok((select array_agg(seq order by seq) from public.grid_base where combate_id = :combate) = array[0, 5, 6]::bigint[],
  'ficam o base 0 e os dois mais novos');

-- O desfazer apaga os bases a partir do evento desfeito (ele leva o efeito dentro).
set role service_role;
select t.ok((public.grid_anexar_eventos(:combate, 6, :mestre, 'f2000000-0000-0000-0000-000000000001',
  '[{"v":1,"seq":7,"tipo":"desfeito","evento":6}]', 'BAUG', '7777777777777777', false)->>'ok')::boolean, 'desfaz o 6');
reset role;
select t.ok((select array_agg(seq order by seq) from public.grid_base where combate_id = :combate) = array[0, 5]::bigint[],
  'o base do evento desfeito sai, o anterior vira o mais novo');
set role service_role;
select t.ok((public.grid_carregar(:combate, :mestre)->>'base')::int = 5, 'grid_carregar mostra o base 5 como o mais novo');
select t.ok((public.grid_historico(:combate)->'base'->>'seq')::int = 5
  and jsonb_array_length(public.grid_historico(:combate)->'eventos') = 2, 'historico: base 5 e os eventos 6 e 7');
select t.ok(public.grid_historico(:combate, 0)->'bases' = '[5, 0]'::jsonb
  and jsonb_array_length(public.grid_historico(:combate, 0)->'eventos') = 7, 'historico do base 0 traz tudo');
select t.ok(public.grid_historico(:combate, 3) is null, 'base que não existe: nulo');
select t.ok((public.grid_anexar_eventos(:combate, 7, :mestre, 'f2000000-0000-0000-0000-000000000002',
  '[{"v":1,"seq":8,"tipo":"desfeito","evento":5}]', 'BAUG', '8888888888888888', false)->>'ok')::boolean, 'desfaz o 5');
select t.ok((public.grid_anexar_eventos(:combate, 8, :mestre, 'f2000000-0000-0000-0000-000000000003',
  '[{"v":1,"seq":9,"tipo":"desfeito","evento":1}]', 'BAUG', '9999999999999999', false)->>'ok')::boolean, 'desfaz o 1');
reset role;
select t.ok((select array_agg(seq order by seq) from public.grid_base where combate_id = :combate) = array[0]::bigint[],
  'o base 0 nunca se apaga, nem desfazendo o primeiro evento');
set role service_role;
select t.ok((public.grid_carregar(:combate, :mestre)->>'base')::int = 0, 'sobra sempre o base 0');
-- Um lote com o desfeito e o base juntos: o base novo é o estado depois do desfazer.
select t.ok((public.grid_anexar_eventos(:combate, 9, :mestre, 'f2000000-0000-0000-0000-000000000004',
  '[{"v":1,"seq":10,"tipo":"desfeito","evento":8}]', 'BAUG', 'aaaaaaaaaaaaaaaa', true)->>'ok')::boolean, 'desfaz o 8 e grava base');
reset role;
select t.ok((select array_agg(seq order by seq) from public.grid_base where combate_id = :combate) = array[0, 10]::bigint[],
  'o base do mesmo lote fica');

-- Paginação: 10 eventos, 4 por pedido.
select t.jwt(:mestre); set role authenticated;
select t.ok(jsonb_array_length(public.grid_eventos_desde(:combate, 0, 4)->'eventos') = 4
  and (public.grid_eventos_desde(:combate, 0, 4)->>'mais')::boolean
  and (public.grid_eventos_desde(:combate, 0, 4)->>'ate')::int = 4, 'grid_eventos_desde pagina por 4');
select t.ok(jsonb_array_length(public.grid_eventos_desde(:combate, 8, 4)->'eventos') = 2
  and not (public.grid_eventos_desde(:combate, 8, 4)->>'mais')::boolean, 'a última página');
select t.ok(jsonb_array_length(public.grid_eventos_desde(:combate, 0, 0)->'eventos') = 1
  and jsonb_array_length(public.grid_eventos_desde(:combate, 0, 100000)->'eventos') = 10, 'o limite se corta de 1 a 200');
reset role;

-- Instantâneo grande: o base64 do banco não pode ter quebra de linha (o `encode`
-- do Postgres quebra a cada 76 caracteres) e os bytes voltam iguais.
set role service_role;
select t.ok((public.grid_anexar_eventos(:combate, 10, :mestre, 'f4000000-0000-0000-0000-000000000001',
  '[{"v":1,"seq":11,"tipo":"colocada"}]',
  translate(encode(decode(repeat('ab', 300), 'hex'), 'base64'), E'\n', ''), '1212121212121212', false)->>'ok')::boolean,
  'grava um instantâneo de 300 bytes');
reset role;
select t.ok((select instantaneo = decode(repeat('ab', 300), 'hex') from public.grid_combate where id = :combate),
  'o instantâneo grande fica com os mesmos bytes');
select t.jwt(:mestre); set role authenticated;
select t.ok(position(E'\n' in public.grid_visao_atual(:combate)->>'instantaneo') = 0
  and decode(public.grid_visao_atual(:combate)->>'instantaneo', 'base64') = decode(repeat('ab', 300), 'hex'),
  'a grid_visao_atual devolve o base64 sem quebra de linha');
reset role;
set role service_role;
select t.ok(position(E'\n' in public.grid_carregar(:combate, :mestre)->>'instantaneo') = 0
  and decode(public.grid_historico(:combate, 0)->'base'->>'instantaneo', 'base64') = '\x010203'::bytea,
  'o grid_carregar e o grid_historico também');
reset role;

-- ------------------------------------------------------------- as peças
-- A ficha e a criatura são do servidor (`grid-peca-origem.sql`); aqui entram pelo dono do banco.
insert into public.grid_peca (combate_id, peca, nome, ficha_id) values (:combate, 1, 'Kael', :ficha);
select t.erro($$insert into public.grid_peca (combate_id, peca, nome, ficha_id, criatura)
  values ('dddddddd-0000-0000-0000-000000000001', 3, 'X', 'eeeeeeee-0000-0000-0000-000000000001', 'lobo')$$, '23514');
select t.jwt(:mestre); set role authenticated;
insert into public.grid_peca (combate_id, peca, nome) values (:combate, 2, 'Lobo');
select t.ok((select count(*) from public.grid_peca) = 2, 'o Mestre lê as peças');
update public.grid_peca set nome = 'Kael, o velho' where peca = 1;
select t.erro($$insert into public.grid_peca (combate_id, peca, nome) values ('dddddddd-0000-0000-0000-000000000001', 4294967296, 'X')$$, '23514');
select t.erro($$insert into public.grid_peca (combate_id, peca, nome) values ('dddddddd-0000-0000-0000-000000000001', 3, '')$$, '23514');
reset role;
select t.jwt(:jogador); set role authenticated;
select t.ok((select count(*) from public.grid_peca) = 0, 'o jogador não lê as peças');
select t.erro($$insert into public.grid_peca (combate_id, peca, nome) values ('dddddddd-0000-0000-0000-000000000001', 5, 'X')$$, '42501');
update public.grid_peca set nome = 'invadido';
reset role;
select t.ok((select count(*) from public.grid_peca where nome = 'invadido') = 0, 'o jogador não muda peça (zero linhas)');
select t.jwt(:outro); set role authenticated;
select t.ok((select count(*) from public.grid_peca) = 0, 'o Mestre de outra mesa não lê as peças');
delete from public.grid_peca;
reset role;
select t.ok((select count(*) from public.grid_peca) = 2, 'e não apaga');
select t.jwt(null);

-- A ficha apagada deixa a peça sem ficha.
delete from public.personagens where id = :ficha;
select t.ok((select ficha_id is null from public.grid_peca where peca = 1), 'ficha apagada: a peça fica, sem ficha');

-- -------------------------------------------------- apagar a mesa e a conta
-- Nada do Grid impede o site de apagar uma mesa, nem uma conta.
select t.ok((select count(*) from public.grid_evento) > 0 and (select count(*) from public.grid_base) > 0
  and (select count(*) from public.grid_intencao) > 0 and (select count(*) from public.grid_peca) > 0
  and (select count(*) from public.grid_mapa) > 0 and (select count(*) from public.grid_combate) > 0,
  'há dado em todas as seis tabelas antes de apagar');
delete from public.mesas where id = :mesaa;
select t.ok((select count(*) from public.grid_evento) = 0 and (select count(*) from public.grid_base) = 0
  and (select count(*) from public.grid_intencao) = 0 and (select count(*) from public.grid_peca) = 0
  and (select count(*) from public.grid_mapa) = 0 and (select count(*) from public.grid_combate) = 0,
  'apagar a mesa leva as seis tabelas (mapa e combate juntos)');

-- A conta: o Mestre da mesa C é apagado e a mesa, o combate e os eventos vão com ele.
insert into auth.users (id) values ('aaaaaaaa-0000-0000-0000-0000000000c1');
insert into public.mesas (id, nome, mestre_id) values ('bbbbbbbb-0000-0000-0000-0000000000c1', 'Mesa C', 'aaaaaaaa-0000-0000-0000-0000000000c1');
insert into public.mesa_membros (mesa_id, user_id, papel) values ('bbbbbbbb-0000-0000-0000-0000000000c1', 'aaaaaaaa-0000-0000-0000-0000000000c1', 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por)
  values ('cccccccc-0000-0000-0000-0000000000c1', 'bbbbbbbb-0000-0000-0000-0000000000c1', 'Sala C', '{"v":1}', 'aaaaaaaa-0000-0000-0000-0000000000c1');
set role service_role;
select (public.grid_criar_combate('aaaaaaaa-0000-0000-0000-0000000000c1', 'bbbbbbbb-0000-0000-0000-0000000000c1',
  'cccccccc-0000-0000-0000-0000000000c1', 'simplificado', 'AQID', '0123456789abcdef')->>'id') as combate_c \gset
select public.grid_anexar_eventos(:'combate_c'::uuid, 0, 'aaaaaaaa-0000-0000-0000-0000000000c1',
  'f3000000-0000-0000-0000-000000000001', '[{"v":1,"seq":1,"tipo":"colocada"}]', 'BAUG', '1111111111111111', true);
reset role;
select t.ok((select count(*) from public.grid_evento) = 1, 'o combate C gravou');

-- O teto de 200 eventos por resposta, com 250 gravados (só o teste, como dono).
insert into public.grid_evento (combate_id, seq, evento, autor)
select :'combate_c'::uuid, s, jsonb_build_object('v', 1, 'seq', s, 'tipo', 'x'),
       'aaaaaaaa-0000-0000-0000-0000000000c1'
  from generate_series(2, 251) as s;
update public.grid_combate set seq = 251 where id = :'combate_c'::uuid;
select t.jwt('aaaaaaaa-0000-0000-0000-0000000000c1'); set role authenticated;
select t.ok(jsonb_array_length(public.grid_eventos_desde(:'combate_c'::uuid, 0, 100000)->'eventos') = 200
  and (public.grid_eventos_desde(:'combate_c'::uuid, 0, 100000)->>'mais')::boolean, 'no máximo 200 eventos por resposta');
reset role; select t.jwt(null);
delete from public.grid_evento where combate_id = :'combate_c'::uuid and seq > 1;

-- O corte de 8 MiB por resposta: dez eventos de 900 KB, e a resposta leva nove
-- deles (mais o primeiro), com `mais` verdadeiro.
insert into public.grid_evento (combate_id, seq, evento, autor)
select :'combate_c'::uuid, s, jsonb_build_object('v', 1, 'seq', s, 'tipo', 'x', 'pad', repeat('a', 900000)),
       'aaaaaaaa-0000-0000-0000-0000000000c1'
  from generate_series(2, 11) as s;
update public.grid_combate set seq = 11 where id = :'combate_c'::uuid;
select t.jwt('aaaaaaaa-0000-0000-0000-0000000000c1'); set role authenticated;
select t.ok(jsonb_array_length(public.grid_eventos_desde(:'combate_c'::uuid, 0, 200)->'eventos') = 10
  and (public.grid_eventos_desde(:'combate_c'::uuid, 0, 200)->>'mais')::boolean
  and (public.grid_eventos_desde(:'combate_c'::uuid, 0, 200)->>'ate')::int = 10, 'a resposta para em 8 MiB');
select t.ok((public.grid_eventos_desde(:'combate_c'::uuid, 10, 200)->>'ate')::int = 11
  and not (public.grid_eventos_desde(:'combate_c'::uuid, 10, 200)->>'mais')::boolean, 'e a página seguinte pega o resto');
reset role; select t.jwt(null);
delete from auth.users where id = 'aaaaaaaa-0000-0000-0000-0000000000c1';
select t.ok((select count(*) from public.grid_evento) = 0 and (select count(*) from public.grid_combate) = 0
  and (select count(*) from public.grid_mapa) = 0 and (select count(*) from public.mesas where id = 'bbbbbbbb-0000-0000-0000-0000000000c1') = 0,
  'apagar a conta do Mestre leva a mesa e o Grid dela');

\echo 'banco.sql: todas as provas passaram'
