-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da cópia do mapa e do teto novo (grid-mapa-copia.sql), depois do `combates.sql` (usa `t.poe_mapas`) e do
-- `desenhos.sql` (usa `t.como`). Roda como dono do banco, com `-v` em `copia_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set m    '''aaaaaaaa-1531-0000-0000-000000000001'''
\set ja   '''aaaaaaaa-1531-0000-0000-000000000002'''
\set mo   '''aaaaaaaa-1531-0000-0000-000000000003'''
\set mesa '''bbbbbbbb-1531-0000-0000-000000000001'''
\set outra '''bbbbbbbb-1531-0000-0000-000000000002'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:m), (:ja), (:mo);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa das cópias', :m), (:outra, 'Outra', :mo);
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :m, 'mestre'), (:mesa, :ja, 'jogador'), (:outra, :mo, 'mestre');
create or replace function t.guarda(p_quem uuid, p_mesa uuid, p_nome text, p_texto text) returns text language sql as $$
  select t.como('authenticated', p_quem, format('public.grid_guardar_mapa(%L, %L, %L)', p_mesa, p_nome, p_texto))
$$;

-- ------------------------------------------------------------------- a cópia
select t.guarda(:m, :mesa, 'Covil', '{"v":4}') as a \gset
select t.ok((select mesa_id = :mesa and nome = 'Covil' and texto = '{"v":4}' and criado_por = :m from public.grid_mapa where id = :'a'),
  'o texto novo entra, com quem gravou');
select t.ok(t.guarda(:m, :mesa, 'Covil', '{"v":4}') = :'a' and t.guarda(:m, :mesa, 'Outro nome', '{"v":4}') = :'a'
  and (select count(*) = 1 and min(nome) = 'Covil' from public.grid_mapa where mesa_id = :mesa), 'o mesmo texto é o mesmo mapa, com o nome que tinha');
select t.ok(t.guarda(:m, :mesa, 'Covil', '{"v":5}') <> :'a' and t.guarda(:m, :mesa, 'Covil', '{"v":4} ') <> :'a', 'um byte de diferença é outro');
select t.ok(t.guarda(:mo, :outra, 'Covil', '{"v":4}') <> :'a', 'e a cópia de outra mesa não serve');
-- Duas iguais, gravadas direto: a do mesmo nome.
insert into public.grid_mapa (mesa_id, nome, texto, criado_por, criado_em) values (:mesa, 'Ponte', '{"v":4}', :m, '2030-01-01') returning id as b \gset
select t.ok(t.guarda(:m, :mesa, 'Ponte', '{"v":4}') = :'b' and t.guarda(:m, :mesa, 'Sem par', '{"v":4}') = :'a',
  'com mais de uma igual, a do mesmo nome, ou a mais antiga');
select t.ok(bool_and(t.como(p.papel, p.quem, format('public.grid_guardar_mapa(%L, ''x'', ''{"v":4}'')', p.mesa)) like p.esperado), 'só o Mestre da mesa')
  from (values ('authenticated', :ja::uuid, :mesa::uuid, 'P0002: mesa_inexistente'), ('authenticated', :mo, :mesa, 'P0002: mesa_inexistente'),
    ('authenticated', :m, 'bbbbbbbb-1531-0000-0000-0000000000ff', 'P0002: mesa_inexistente'), ('authenticated', null, :mesa, 'P0002: mesa_inexistente'),
    ('anon', :m, :mesa, '42501: permission denied%'), ('service_role', :m, :mesa, '42501: permission denied%')) p(papel, quem, mesa, esperado);
select t.ok(t.guarda(:m, :mesa, 'g', repeat('x', 4194305)) = 'PT413: mapa_grande' and t.guarda(:m, :mesa, 'g', '') like '23514: %'
  and t.guarda(:m, :mesa, '', '{"novo":1}') like '23514: %' and t.guarda(:m, :mesa, 'g', null) like '23502: %', 'os limites de grid_mapa');

-- -------------------------------------------------------------- o teto de 200
delete from public.grid_mapa where mesa_id in (:mesa, :outra);
select t.guarda(:m, :mesa, 'Covil', '{"v":4}') as a \gset
select t.ok(t.poe_mapas(198, :mesa, :m) = 'entrou' and t.guarda(:m, :mesa, 'n', '{"n":200}') like '________-%'
  and t.guarda(:m, :mesa, 'n', '{"n":201}') = 'PT413: mapas_demais' and t.poe_mapas(1, :mesa, :m) = 'PT413: mapas_demais', 'o mapa 200 entra, o 201 não');
select t.ok(t.guarda(:m, :mesa, 'n', '{"v":4}') = :'a', 'na mesa cheia, a cópia que existe ainda serve');

-- --------------------------------------------------------------- a soma de 50 MiB
delete from public.grid_mapa where mesa_id = :mesa;
select t.guarda(:m, :mesa, 'grande ' || g, rpad(g::text, 4194304, 'x')) from generate_series(11, 22) g;
select t.ok((select count(*) = 12 and sum(octet_length(texto)) = 50331648 from public.grid_mapa where mesa_id = :mesa), 'doze de 4 MiB entram');
select t.ok(t.guarda(:m, :mesa, 'passa', repeat('y', 2097153)) = 'PT413: mapas_sem_espaco'
  and t.guarda(:m, :mesa, 'justo', repeat('y', 2097152)) like '________-%' and t.poe_mapas(1, :mesa, :m) = 'PT413: mapas_sem_espaco',
  'até 50 MiB entra, e mais um byte não, pela função ou direto');
-- A mesa que já passava da soma: fica com tudo, reaproveita, apaga, e só não grava novo.
alter table public.grid_mapa disable trigger grid_mapa_teto;
insert into public.grid_mapa (mesa_id, nome, texto, criado_por) select :mesa, 'antigo', rpad('a' || g, 4194304, 'x'), :m from generate_series(1, 3) g;
alter table public.grid_mapa enable trigger grid_mapa_teto;
select t.ok(t.guarda(:m, :mesa, 'n', '{"novo":1}') = 'PT413: mapas_sem_espaco'
  and t.guarda(:m, :mesa, 'antigo', rpad('a2', 4194304, 'x')) = (select id::text from public.grid_mapa where mesa_id = :mesa and texto like 'a2%')
  and (select count(*) from public.grid_mapa where mesa_id = :mesa) = 16, 'a mesa acima da soma não perde nada e reaproveita');
select t.ok(t.guarda(:mo, :outra, 'n', '{"novo":1}') like '________-%', 'e a outra mesa não é atrapalhada');

-- ------------------------------------------------------------- de novo e a volta
delete from public.grid_mapa where mesa_id = :mesa;
select t.poe_mapas(60, :mesa, :m);
create temp table mapas as select * from public.grid_mapa;
\i :copia_sql
\i :volta_sql
\i :volta_sql
select t.ok(not exists (select * from mapas except select * from public.grid_mapa) and to_regprocedure('public.grid_guardar_mapa(uuid,text,text)') is null
  and to_regprocedure('public.grid_teto_dos_mapas()') is null and t.poe_mapas(1, :mesa, :m) = 'PT413: mapas_demais'
  and t.poe_mapas(48, :outra, :mo) = 'entrou' and t.poe_mapas(2, :outra, :mo) = 'PT413: mapas_demais',
  'a volta deixa os 60 mapas e devolve o teto de 50');
\i :copia_sql
select t.ok(t.poe_mapas(1, :mesa, :m) = 'entrou', 'e a migração entra de novo');
delete from public.mesas where id in (:mesa, :outra);
delete from auth.users where id in (:m, :ja, :mo);

\echo 'mapa_copia.sql: todas as provas passaram'
