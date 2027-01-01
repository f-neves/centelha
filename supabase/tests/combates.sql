-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas dos combates da mesa (grid-combates.sql, com o grid-encerrar.sql por cima),
-- depois do `aparencia.sql` (usa as funções `t.*` de lá). Roda como dono, com `-v` em
-- `combates_sql` e `encerrar_sql`, os caminhos dos dois arquivos.
--
-- Ordem: as concessões, o que o jogador lê (nada do que não foi mostrado), mostrar e
-- tirar, a lista do Mestre, os tetos, a migração de novo e apagar. Vários pedidos juntos
-- no teto: `fila_teto.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-7777-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-7777-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-7777-0000-0000-000000000003'''
\set saiu     '''aaaaaaaa-7777-0000-0000-000000000004'''
\set outro    '''aaaaaaaa-7777-0000-0000-000000000005'''
\set mesa     '''bbbbbbbb-7777-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-7777-0000-0000-000000000002'''
\set nada     '''bbbbbbbb-7777-0000-0000-0000000000ff'''
\set mapa     '''cccccccc-7777-0000-0000-000000000001'''
\set mapab    '''cccccccc-7777-0000-0000-000000000002'''
\set c1       '''dddddddd-7777-0000-0000-000000000001'''
\set c2       '''dddddddd-7777-0000-0000-000000000002'''
\set cb       '''dddddddd-7777-0000-0000-00000000000b'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:saiu), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa dos combates', :mestre), (:mesab, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesab, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Covil do lich', '{"v":4}', :mestre), (:mapab, :mesab, 'Outro', '{"v":4}', :outro);
create or replace function t.combate(p_id uuid, p_mesa uuid, p_mapa uuid, p_mestre uuid, p_em timestamptz default now())
returns void language sql as $$
  insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash, criado_em)
  values (p_id, p_mesa, p_mapa, 'pgr', p_mestre, 0, '\x010203', '0123456789abcdef', p_em)
$$;
select t.combate(:cb, :mesab, :mapab, :outro);

-- A resposta de uma chamada em texto, ou o erro, como a pessoa a recebe.
create or replace function t.pergunta(p_usuario uuid, p_cmd text) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_usuario);
  perform set_config('role', 'authenticated', true);
  begin
    execute 'select (' || p_cmd || ')::text' into r;
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform t.jwt(null);
  return r;
end $$;
create or replace function t.lista(p_usuario uuid, p_mesa uuid default 'bbbbbbbb-7777-0000-0000-000000000001')
returns text language sql as $$
  select t.pergunta(p_usuario, format('public.grid_combates_da_mesa(%L)', p_mesa))
$$;
create or replace function t.do_mestre(p_usuario uuid, p_mesa uuid default 'bbbbbbbb-7777-0000-0000-000000000001')
returns text language sql as $$
  select t.pergunta(p_usuario, format('public.grid_combates_do_mestre(%L)', p_mesa))
$$;
create or replace function t.mostra(p_usuario uuid, p_combate uuid, p_nome text) returns text language sql as $$
  select t.pergunta(p_usuario, format('public.grid_mostrar_combate(%L, %L)', p_combate, p_nome))
$$;

-- ------------------------------------------------------------- as concessões
create or replace function t.nega_combates(p_funcoes boolean) returns void language plpgsql as $$
declare cmd text;
begin
  foreach cmd in array array['select * from public.grid_combate_mostrado',
    'delete from public.grid_combate_mostrado', 'update public.grid_combate_mostrado set nome = ''x''',
    'insert into public.grid_combate_mostrado (combate_id, mesa_id, nome) values (gen_random_uuid(), gen_random_uuid(), ''x'')'] loop
    perform t.erro(cmd, '42501');
  end loop;
  if p_funcoes then
    foreach cmd in array array['select public.grid_combates_da_mesa(gen_random_uuid())',
      'select public.grid_combates_do_mestre(gen_random_uuid())',
      'select public.grid_mostrar_combate(gen_random_uuid(), null)'] loop
      perform t.erro(cmd, '42501');
    end loop;
  end if;
end $$;
set role anon;          select t.nega_combates(true); reset role;
set role service_role;  select t.nega_combates(true); reset role;
set role authenticated; select t.jwt(:mestre); select t.nega_combates(false); select t.jwt(null); reset role;

-- ------------------------------------------------------- o que o jogador lê
select t.ok(t.lista(:ja) = '[]', 'a mesa sem combate dá a lista vazia');
select t.combate(:c1, :mesa, :mapa, :mestre, '2026-01-01');
select t.combate(:c2, :mesa, :mapa, :mestre, '2026-01-02');
select t.ok(t.lista(:ja) = '[]' and t.lista(:mestre) = '[]', 'com combates que o Mestre não mostrou, a mesma lista vazia');
select t.mostra(:mestre, :c1, 'A ponte') as m \gset
select t.lista(:ja) as l \gset
select t.ok(:'l'::jsonb = jsonb_build_array(jsonb_build_object('id', :c1, 'nome', 'A ponte', 'desde', s.mostrado_em, 'encerrado', false))
  and :'m'::jsonb = jsonb_build_object('nome', 'A ponte', 'desde', s.mostrado_em)
  and s.mostrado_em > '2026-06-01', 'o mostrado sai com o id, o nome, a hora em que foi mostrado e a marca de encerrado, e só')
  from public.grid_combate_mostrado s where s.combate_id = :c1;
-- Mais combates escondidos: a resposta é a mesma, e ela nem precisa da tabela deles.
select t.combate(gen_random_uuid(), :mesa, :mapa, :mestre) from generate_series(1, 20);
select t.ok(t.lista(:ja) = :'l' and t.lista(:mestre2) = :'l', 'com 20 escondidos a mais, a mesma resposta, byte a byte');
begin;
alter table public.grid_combate rename to grid_combate_fora;
alter table public.grid_mapa rename to grid_mapa_fora;
select t.ok(t.lista(:ja) = :'l', 'a lista do jogador não lê a tabela dos combates nem a dos mapas');
rollback;
delete from public.grid_combate where mesa_id = :mesa and id not in (:c1, :c2);

-- Quem não é da mesa: o erro da mesa que não existe, na lista e na do Mestre.
select t.ok((select count(distinct r) = 1 and min(r) = 'P0002: mesa_inexistente' from (values
    (t.lista(:outro)), (t.lista(:saiu)), (t.lista(null)), (t.lista(:ja, :nada)), (t.lista(:ja, :mesab)), (t.lista(:ja, null)),
    (t.do_mestre(:ja)), (t.do_mestre(:outro)), (t.do_mestre(null)), (t.do_mestre(:mestre, :nada)), (t.do_mestre(:mestre, :mesab))) v(r)),
  'quem não pode recebe um erro só');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :saiu, 'jogador');
select t.ok(t.lista(:saiu) = :'l', 'quem entra lê');
delete from public.mesa_membros where mesa_id = :mesa and user_id = :saiu;
select t.ok(t.lista(:saiu) = 'P0002: mesa_inexistente', 'e quem sai perde na hora');

-- --------------------------------------------------------- mostrar e tirar
select t.ok((select count(distinct r) = 1 and min(r) = 'P0002: combate_inexistente' from (values
    (t.mostra(:ja, :c1, 'x')), (t.mostra(:mestre2, :c1, 'x')), (t.mostra(:outro, :c1, 'x')), (t.mostra(null, :c1, 'x')),
    (t.mostra(:mestre, :cb, 'x')), (t.mostra(:mestre, :nada, 'x')), (t.mostra(:mestre2, :c1, null))) v(r))
  and t.lista(:ja) = :'l', 'só o Mestre do combate mostra, troca o nome ou tira');
select t.ok((select bool_and(t.mostra(:mestre, :c1, n) like '23514: %')
               from (values (''), ('   '), (repeat('x', 81)), (E'a\nb')) v(n)) and t.lista(:ja) = :'l',
  'o nome vazio, em branco, com mais de 80 letras ou com quebra de linha não entra');
select t.mostra(:mestre, :c1, repeat('é', 80)) as m \gset
select t.ok(:'m'::jsonb->>'nome' = repeat('é', 80) and :'m'::jsonb->'desde' = :'l'::jsonb->0->'desde',
  'trocar o nome não muda a hora');
select t.mostra(:mestre, :c2, 'A torre');
select t.ok((select jsonb_agg(x->'id') from jsonb_array_elements(t.lista(:ja)::jsonb) x) = jsonb_build_array(:c2, :c1),
  'o mostrado por último vem primeiro');
select t.ok(t.mostra(:mestre, :c2, null) is null and t.mostra(:mestre, :c2, null) is null
  and jsonb_array_length(t.lista(:ja)::jsonb) = 1, 'o nome nulo tira, e tirar de novo não é erro');
select t.ok(t.lista(:outro, :mesab) = '[]', 'a outra mesa não vê nada disto');

-- -------------------------------------------------------- a lista do Mestre
select t.do_mestre(:mestre) as d \gset
select t.ok(:'d'::jsonb = jsonb_build_array(
    jsonb_build_object('id', c2.id, 'mapa', jsonb_build_object('id', :mapa, 'nome', 'Covil do lich'), 'sistema', 'pgr',
      'criado_em', c2.criado_em, 'encerrado_em', null, 'mostrado', null, 'meu', true),
    jsonb_build_object('id', c1.id, 'mapa', jsonb_build_object('id', :mapa, 'nome', 'Covil do lich'), 'sistema', 'pgr',
      'criado_em', c1.criado_em, 'encerrado_em', null, 'mostrado', (t.lista(:ja)::jsonb->0) - 'id' - 'encerrado', 'meu', true)),
  'o Mestre lê todos, do mais novo ao mais antigo, com o que os jogadores leem')
  from public.grid_combate c1, public.grid_combate c2 where c1.id = :c1 and c2.id = :c2;
select t.ok(t.do_mestre(:mestre2) = replace(:'d', '"meu": true', '"meu": false'), 'o segundo Mestre lê os mesmos, que não são dele');

-- ----------------------------------------------------------------- os tetos
create or replace function t.poe_mapas(p_n integer, p_mesa uuid, p_quem uuid) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_quem);
  perform set_config('role', 'authenticated', true);
  begin
    insert into public.grid_mapa (mesa_id, nome, texto, criado_por)
      select p_mesa, 'm', '{}', p_quem from generate_series(1, p_n);
    r := 'entrou';
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform t.jwt(null);
  return r;
end $$;
select t.poe_mapas(1, :mesa, :outro) as nao \gset
select t.ok(:'nao' like '42501: %' and t.poe_mapas(1, :mesa, :ja) = :'nao', 'só o Mestre põe mapa');
select t.ok(t.poe_mapas(200, :mesa, :mestre) = 'PT413: mapas_demais', 'o comando que passaria do teto não entra');
select t.ok((select count(*) from public.grid_mapa where mesa_id = :mesa) = 1, 'e não grava nada');
select t.ok(t.poe_mapas(198, :mesa, :mestre) = 'entrou' and t.poe_mapas(1, :mesa, :mestre2) = 'entrou'
  and t.poe_mapas(1, :mesa, :mestre) = 'PT413: mapas_demais', 'o mapa 200 entra, o 201 não');
select t.ok(t.poe_mapas(1, :mesa, :outro) = :'nao', 'quem não é da mesa recebe a mesma recusa com ela cheia');
select t.ok(t.poe_mapas(1, :mesab, :outro) = 'entrou', 'a mesa cheia não atrapalha a outra');
delete from public.grid_mapa where id in (select id from public.grid_mapa where mesa_id = :mesa and id <> :mapa limit 1);
select t.ok(t.poe_mapas(1, :mesa, :mestre) = 'entrou', 'apagar um abre lugar');

select t.combate(gen_random_uuid(), :mesa, :mapa, :mestre) from generate_series(1, 97);
create or replace function t.abre_outro(p_quem uuid) returns text language sql as $$
  select t.mensagem(format('select public.grid_abrir_combate(%L, %L, %L, ''pgr'', ''AQID'', ''0123456789abcdef'', ''{}'', ''aaaaaaaaaaaaaaaa'', ''{}'')',
    p_quem, 'bbbbbbbb-7777-0000-0000-000000000001', 'cccccccc-7777-0000-0000-000000000001'))
$$;
set role service_role;
select t.ok(t.abre_outro(:mestre) is null, 'o combate 100 abre');
select t.ok(t.abre_outro(:mestre) = '54000: combates_demais', 'o 101 não');
select t.ok(t.abre_outro(:ja) like '42501: %', 'quem não é Mestre recebe a recusa de sempre');
reset role;
select t.ok((select count(*) from public.grid_combate where mesa_id = :mesa) = 100, 'o recusado não deixa nada para trás');

-- ------------------------------------------ a migração de novo, e o cascade
select t.lista(:ja) as l \gset
\i :combates_sql
\i :encerrar_sql
select t.ok(t.lista(:ja) = :'l', 'a migração de novo não muda o que foi mostrado');
delete from public.grid_combate where id = :c1;
select t.ok(t.lista(:ja) = '[]', 'apagar o combate o tira da lista');
select t.mostra(:mestre, :c2, 'A torre');
delete from public.mesas where id in (:mesa, :mesab);
select t.ok((select count(*) from public.grid_combate_mostrado) = 0, 'apagar a mesa leva a lista');
delete from auth.users where id::text like 'aaaaaaaa-7777-%';

\echo 'combates.sql: todas as provas passaram'
