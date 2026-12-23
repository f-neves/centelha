-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do N ao abrir (grid-jogador-abrir.sql), depois do `jogador.sql` (usa as
-- funções `t.*` do `aparencia.sql`). Roda como dono, com `-v` em `abrir_sql`,
-- `volta_sql` e `jogador_sql`, os caminhos dos três arquivos.
--
-- Ordem: o desfazer devolve a função antiga, as respostas de antes, a migração, as
-- mesmas perguntas (iguais byte a byte a quem não é jogador), o N de quem abre, o que
-- o pedido não escolhe e as concessões. Duas sessões juntas: `fila_abrir.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-6666-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-6666-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-6666-0000-0000-000000000003'''
\set jb       '''aaaaaaaa-6666-0000-0000-000000000004'''
\set jn       '''aaaaaaaa-6666-0000-0000-000000000005'''
\set saiu     '''aaaaaaaa-6666-0000-0000-000000000006'''
\set outro    '''aaaaaaaa-6666-0000-0000-000000000007'''
\set mesa     '''bbbbbbbb-6666-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-6666-0000-0000-000000000002'''
\set mapa     '''cccccccc-6666-0000-0000-000000000001'''
\set antigo   '''dddddddd-6666-0000-0000-000000000001'''
\set nada     '''dddddddd-6666-0000-0000-0000000000ff'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:jb), (:jn), (:saiu), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa de abrir', :mestre), (:mesab, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values
  (:mesa, :mestre, 'mestre', '2026-01-01'), (:mesa, :mestre2, 'mestre', '2026-01-02'),
  (:mesa, :jn, 'jogador', '2026-01-03'), (:mesa, :saiu, 'jogador', '2026-01-04'),
  (:mesab, :outro, 'mestre', '2026-01-01'), (:mesab, :ja, 'jogador', '2026-01-02');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
-- Um combate de antes da vista e do mapa, e um aberto como hoje.
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:antigo, :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef');
select public.grid_abrir_combate(:mestre, :mesa, :mapa, 'pgr', 'AQID', '0123456789abcdef',
  '{"v":1,  "x":"é"}', 'aaaaaaaaaaaaaaaa', '{"v":3,  "x":"é"}')->>'id' as cid \gset
-- Dois já têm N (1 e 2), e um deles saiu da mesa.
select public.grid_dar_numeros(:mesa, null);
delete from public.mesa_membros where mesa_id = :mesa and user_id = :saiu;
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values
  (:mesa, :ja, 'jogador', '2026-01-06'), (:mesa, :jb, 'jogador', '2026-01-05');

-- A resposta em texto, ou o erro, como a pessoa a recebe.
create or replace function t.resposta_com(p_claims text, p_combate uuid) returns text language plpgsql as $$
declare r text;
begin
  perform set_config('request.jwt.claims', p_claims, true);
  perform set_config('role', 'authenticated', true);
  begin
    r := public.grid_abrir_do_jogador(p_combate)::text;
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform set_config('request.jwt.claims', '', true);
  return r;
end $$;
create or replace function t.resposta(p_usuario uuid, p_combate uuid) returns text language sql as $$
  select t.resposta_com(coalesce(json_build_object('sub', p_usuario)::text, ''), p_combate)
$$;
create or replace function t.numeros() returns text language sql as $$
  select coalesce(string_agg(j::text, '|' order by j.mesa_id, j.n), '') from public.grid_jogador j
$$;
create or replace function t.definicao() returns text language sql as $$
  select pg_get_functiondef(p.oid) || p.proacl::text from pg_proc p
   where p.oid = 'public.grid_abrir_do_jogador(uuid)'::regprocedure
$$;

-- ------------------------------------------------- o desfazer, e o de antes
\i :volta_sql
select t.definicao() as volta \gset
\i :jogador_sql
select t.ok(t.definicao() = :'volta' and to_regprocedure('public.grid_leitura_do_jogador(uuid)') is null,
  'o desfazer devolve a função de `grid-jogador.sql`, com as mesmas concessões');

create table t.antes as
  select q.quem, q.usuario, c.combate, t.resposta(q.usuario, c.combate) as resposta
    from (values ('mestre', :mestre::uuid), ('mestre2', :mestre2), ('com N', :jn), ('saiu', :saiu),
                 ('de fora', :outro), ('sem conta', null)) q(quem, usuario),
         (values (:'cid'::uuid), (:antigo), (:nada), (null)) c(combate);
select t.ok((select count(*) from t.antes where resposta like 'P0002: %') = 18
  and (select count(*) from t.antes where resposta like '{%' and resposta::jsonb->'eu' = 'null') = 4
  and (select count(*) from t.antes where resposta like '{%' and resposta::jsonb->'eu' = '1') = 2,
  'as respostas de antes têm os três casos: o erro, o `eu` nulo e o N');
select t.resposta(:ja, :'cid') as ja_antes \gset
select t.ok(:'ja_antes'::jsonb->'eu' = 'null', 'antes, o jogador sem N lia o nulo do Mestre');

\i :abrir_sql

-- ------------------------------------------ a quem não é jogador, nada muda
select t.numeros() as numeros \gset
select t.ok(not exists (select 1 from t.antes a where t.resposta(a.usuario, a.combate) is distinct from a.resposta),
  'os Mestres, quem saiu, quem é de fora, o sem conta e quem já tem N: a mesma resposta, byte a byte');
select t.ok(t.numeros() = :'numeros', 'e nenhum deles gravou linha');
-- Com as migrações de depois, a mesma resposta, mais a marca de encerrado. Daqui em diante, tudo é com elas.
\i :finais
update t.antes set resposta = (resposta::jsonb || '{"encerrado": false}')::text where resposta like '{%';
select t.ok(not exists (select 1 from t.antes a where t.resposta(a.usuario, a.combate) is distinct from a.resposta),
  'e no fim das migrações só a marca de encerrado entra');

-- --------------------------------------------------------- o N de quem abre
select t.ok(t.resposta(:ja, :nada) = 'P0002: combate_inexistente' and t.numeros() = :'numeros',
  'o jogador no combate que não existe não ganha N');
select t.resposta(:ja, :'cid') as ja1 \gset
select t.ok(:'ja1' = (:'ja_antes'::jsonb || '{"eu": 3, "encerrado": false}')::text, 'quem abre primeiro ganha o N seguinte, e o resto é o de antes');
select t.ok((select count(*) = 3 and bool_and(j.usuario <> :jb and j.fichas = 10) from public.grid_jogador j where j.mesa_id = :mesa)
  and not exists (select 1 from public.grid_jogador where mesa_id = :mesab),
  'só ele, só nesta mesa, e sem gastar pedido do limite');
select t.numeros() as numeros \gset
select t.ok(t.resposta(:ja, :'cid') = :'ja1' and t.resposta(:ja, :antigo)::jsonb->'eu' = '3' and t.numeros() = :'numeros',
  'abrir de novo, ou outro combate da mesa, não muda nada');
select t.ok(t.resposta(:jb, :'cid')::jsonb->'eu' = '4', 'o segundo a abrir ganha o seguinte');
select t.jwt(:mestre);
select t.ok((select jsonb_agg(jsonb_build_array(x->'n', x->'usuario')) from jsonb_array_elements(public.grid_jogadores_da_mesa(:mesa)) x)
  = jsonb_build_array(jsonb_build_array(1, :jn), jsonb_build_array(2, :saiu), jsonb_build_array(3, :ja), jsonb_build_array(4, :jb)),
  'a lista do Mestre traz os mesmos números');
select t.jwt(null);

-- ---------------------------------------------- o que o pedido não escolhe
select t.numeros() as numeros \gset
select t.ok(not exists (
    select 1 from t.antes a
     where t.resposta_com(jsonb_build_object('sub', a.usuario, 'n', 9, 'eu', 9, 'papel', 'jogador', 'mesa_id', :mesa,
             'user_metadata', '{"n": 9, "papel": "jogador"}'::jsonb)::text, a.combate) is distinct from a.resposta)
  and t.numeros() = :'numeros', 'um N ou um papel escrito na sessão não valem nada');
select t.ok((select count(*) = 1 and bool_and(pg_get_function_arguments(oid) = 'p_combate uuid')
               from pg_proc where proname = 'grid_abrir_do_jogador'), 'a função só recebe o combate');
select t.erro(format('select public.grid_abrir_do_jogador(p_combate => %L::uuid, %s)', :'cid', x), '42883')
  from (values ('n => 9'), ('eu => 9'), ('papel => ''jogador'''), ('p_usuario => gen_random_uuid()')) v(x);

-- ------------------------------------------------------------- as concessões
set role anon;
select t.erro('select public.grid_leitura_do_jogador(gen_random_uuid())', '42501');
select t.erro('select public.grid_abrir_do_jogador(gen_random_uuid())', '42501');
reset role; set role authenticated; select t.jwt(:ja);
select t.erro('select public.grid_leitura_do_jogador(gen_random_uuid())', '42501');
select t.jwt(null); reset role; set role service_role;
select t.erro('select public.grid_leitura_do_jogador(gen_random_uuid())', '42501');
select t.erro('select public.grid_abrir_do_jogador(gen_random_uuid())', '42501');
reset role;

drop table t.antes;
delete from public.mesas where id in (:mesa, :mesab);
delete from auth.users where id::text like 'aaaaaaaa-6666-%';

\echo 'abrir_jogador.sql: todas as provas passaram'
