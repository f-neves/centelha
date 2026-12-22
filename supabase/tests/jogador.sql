-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do caminho do jogador (grid-jogador.sql), depois das outras migrações e
-- do `aparencia.sql` (usa as funções `t.*` de lá). Roda com
-- `psql -v ON_ERROR_STOP=1 -v jogador_sql=<caminho do grid-jogador.sql>` como dono.
--
-- Ordem: as concessões, o N (quando nasce, quem sai e volta, a conta apagada), o que
-- cada um lê, o carregar, o limite de pedidos, a gravação e o registro de quem
-- jogou, a repetição, o identificador de outro, quem sai no meio, a migração de
-- novo e apagar a mesa.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-4444-0000-0000-000000000001'''
\set ja       '''aaaaaaaa-4444-0000-0000-000000000002'''
\set jb       '''aaaaaaaa-4444-0000-0000-000000000003'''
\set jc       '''aaaaaaaa-4444-0000-0000-000000000005'''
\set jd       '''aaaaaaaa-4444-0000-0000-000000000006'''
\set je       '''aaaaaaaa-4444-0000-0000-000000000008'''
\set outro    '''aaaaaaaa-4444-0000-0000-000000000004'''
\set mestre2  '''aaaaaaaa-4444-0000-0000-000000000007'''
\set mesaa    '''bbbbbbbb-4444-0000-0000-00000000000a'''
\set mesab    '''bbbbbbbb-4444-0000-0000-00000000000b'''
\set mapaa    '''cccccccc-4444-0000-0000-00000000000a'''
\set mapab    '''cccccccc-4444-0000-0000-00000000000b'''
\set c1       '''dddddddd-4444-0000-0000-000000000001'''
\set c2       '''dddddddd-4444-0000-0000-000000000002'''
\set cb       '''dddddddd-4444-0000-0000-00000000000b'''
\set nada     '''dddddddd-4444-0000-0000-0000000000ff'''
\set i1       '''eeeeeeee-4444-0000-0000-000000000001'''
\set i2       '''eeeeeeee-4444-0000-0000-000000000002'''
\set i3       '''eeeeeeee-4444-0000-0000-000000000003'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:ja), (:jb), (:jc), (:outro), (:mestre2);
insert into public.mesas (id, nome, mestre_id) values (:mesaa, 'Mesa A', :mestre), (:mesab, 'Mesa B', :outro);
-- O jogador B entrou ANTES do A: o N segue a entrada.
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values
  (:mesaa, :mestre, 'mestre', '2026-01-01'), (:mesaa, :jb, 'jogador', '2026-01-02'),
  (:mesaa, :ja, 'jogador', '2026-01-03'), (:mesaa, :mestre2, 'mestre', '2026-01-04'),
  (:mesab, :outro, 'mestre', '2026-01-01'), (:mesab, :ja, 'jogador', '2026-01-02');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapaa, :mesaa, 'Sala A', '{"v":1}', :mestre), (:mapab, :mesab, 'Sala B', '{"v":1}', :outro);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c1, :mesaa, :mapaa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef'),
  (:c2, :mesaa, :mapaa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef'),
  (:cb, :mesab, :mapab, 'pgr', :outro, 0, '\x010203', '0123456789abcdef');

create or replace function t.carrega(p_combate uuid, p_usuario uuid,
  p_intencao uuid default gen_random_uuid(), p_conta boolean default false)
returns jsonb language sql as $$
  select public.grid_carregar_jogador(p_combate, p_usuario, p_intencao, p_conta)
$$;
-- Uma gravação do servidor em nome de um jogador, no combate 1.
create or replace function t.joga(p_usuario uuid, p_esperado bigint, p_intencao uuid,
  p_vista text default null, p_eventos integer default 1)
returns jsonb language sql as $$
  select public.grid_anexar_do_jogador('dddddddd-4444-0000-0000-000000000001', p_esperado,
    p_usuario, p_intencao,
    (select jsonb_agg(jsonb_build_object('v', 1, 'seq', p_esperado + g, 'tipo', 'movida', 'peca', 1) order by g)
       from generate_series(1, p_eventos) g),
    'BAUG', '1111111111111111', false,
    case when p_vista is null then null else '{"v":1,"tipo":"vista"}' end, p_vista,
    case when p_vista is null then null else 'aaaaaaaaaaaaaaaa' end, null)
$$;

-- ------------------------------------------------------------- as concessões
-- As tabelas: ninguém, nem o servidor. As funções: cada uma com quem é dela.
create or replace function t.nega(p_navegador boolean, p_servidor boolean) returns void
language plpgsql as $$
declare cmd text;
begin
  foreach cmd in array array[
    'select * from public.grid_jogador', 'select * from public.grid_jogada',
    'update public.grid_jogador set n = 9', 'delete from public.grid_jogada',
    'insert into public.grid_jogador (mesa_id, n, usuario) values (gen_random_uuid(), 1, gen_random_uuid())',
    'select public.grid_eh_jogador(gen_random_uuid(), gen_random_uuid())',
    'select public.grid_dar_numeros(gen_random_uuid(), null)',
    'select public.grid_contar_pedido(gen_random_uuid(), gen_random_uuid())',
    'select public.grid_jogada_feita(gen_random_uuid(), gen_random_uuid(), gen_random_uuid())']
  loop
    perform t.erro(cmd, '42501');
  end loop;
  if not p_navegador then
    perform t.erro('select public.grid_jogadores_da_mesa(gen_random_uuid())', '42501');
    perform t.erro('select public.grid_abrir_do_jogador(gen_random_uuid())', '42501');
  end if;
  if not p_servidor then
    perform t.erro('select t.carrega(gen_random_uuid(), gen_random_uuid())', '42501');
    perform t.erro('select t.joga(gen_random_uuid(), 0, gen_random_uuid())', '42501');
  end if;
end $$;
set role anon;          select t.nega(false, false); reset role;
set role authenticated; select t.jwt(:mestre); select t.nega(true, false);
select t.jwt(:ja);      select t.nega(true, false); reset role;
select t.jwt(null);
set role service_role;  select t.nega(false, true); reset role;

-- --------------------------------------------------------------------- o N
-- O jogador que abre antes de ter N: `eu` nulo, e abrir não dá N a ninguém.
set role authenticated; select t.jwt(:ja);
select public.grid_abrir_do_jogador(:c1) as abriu \gset
reset role;
select t.ok(:'abriu'::jsonb ? 'eu' and :'abriu'::jsonb->'eu' = 'null'
  and (select count(*) from public.grid_jogador) = 0, 'sem N, `eu` é nulo, e ler não dá N');

-- Só o Mestre da mesa lista, e listar dá o N a todos, na ordem de entrada.
set role authenticated;
select t.jwt(:ja);
select t.erro($$select public.grid_jogadores_da_mesa('bbbbbbbb-4444-0000-0000-00000000000a')$$, 'P0002');
select t.mensagem($$select public.grid_jogadores_da_mesa('bbbbbbbb-4444-0000-0000-00000000000a')$$) as m1 \gset
select t.jwt(:outro);
select t.erro($$select public.grid_jogadores_da_mesa('bbbbbbbb-4444-0000-0000-00000000000a')$$, 'P0002');
select t.jwt(null);
select t.erro($$select public.grid_jogadores_da_mesa('bbbbbbbb-4444-0000-0000-00000000000a')$$, 'P0002');
select t.jwt(:mestre);
select t.mensagem($$select public.grid_jogadores_da_mesa('bbbbbbbb-4444-0000-0000-0000000000ff')$$) as m2 \gset
select t.ok(:'m1' = :'m2', 'a mesa de outro e a mesa que não existe dão a mesma mensagem');
select public.grid_jogadores_da_mesa(:mesaa) as lista \gset
select t.jwt(:mestre2);
select public.grid_jogadores_da_mesa(:mesaa) as lista2 \gset
reset role;
select t.ok(:'lista'::jsonb = jsonb_build_array(
    jsonb_build_object('n', 1, 'usuario', :jb, 'na_mesa', true),
    jsonb_build_object('n', 2, 'usuario', :ja, 'na_mesa', true))
  and :'lista2' = :'lista', 'o N segue a entrada, os Mestres não entram, e listar de novo dá o mesmo');

-- Quem sai fica com a linha; quem chega depois ganha um número novo; quem volta tem o seu.
delete from public.mesa_membros where mesa_id = :mesaa and user_id = :ja;
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values (:mesaa, :jc, 'jogador', '2025-01-01');
set role authenticated; select t.jwt(:mestre);
select public.grid_jogadores_da_mesa(:mesaa) as lista \gset
reset role;
select t.ok(:'lista'::jsonb = jsonb_build_array(
    jsonb_build_object('n', 1, 'usuario', :jb, 'na_mesa', true),
    jsonb_build_object('n', 2, 'usuario', :ja, 'na_mesa', false),
    jsonb_build_object('n', 3, 'usuario', :jc, 'na_mesa', true)),
  'o N de quem saiu não vai para quem chegou, mesmo com entrada mais antiga');
-- O último número também não se reaproveita, nem com a conta apagada.
delete from auth.users where id = :jc;
insert into auth.users (id) values (:jd), (:je);
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values
  (:mesaa, :je, 'jogador', '2026-02-02'), (:mesaa, :jd, 'jogador', '2026-02-01'),
  (:mesaa, :ja, 'jogador', '2026-03-01');
set role authenticated;
select public.grid_jogadores_da_mesa(:mesaa) as lista \gset
reset role;
select t.ok((select jsonb_agg(jsonb_build_array(x->'n', x->'na_mesa')) from jsonb_array_elements(:'lista'::jsonb) x)
    = '[[1, true], [2, true], [3, false], [4, true], [5, true]]'
  and :'lista'::jsonb->1->>'usuario' = :ja and :'lista'::jsonb->3->>'usuario' = :jd,
  'a conta apagada deixa o número gasto, e quem volta tem o mesmo');
-- O papel que muda: o jogador que vira Mestre sai da lista dos que jogam, com o N guardado.
update public.mesa_membros set papel = 'mestre' where mesa_id = :mesaa and user_id = :jb;
set role authenticated;
select public.grid_jogadores_da_mesa(:mesaa) as lista \gset
select t.jwt(:jb);
select public.grid_abrir_do_jogador(:c1) as abriu \gset
reset role;
select t.ok(:'lista'::jsonb->0->'na_mesa' = 'false' and :'abriu'::jsonb->'eu' = 'null', 'quem virou Mestre não é jogador');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesaa and user_id = :jb;

-- ------------------------------------------------------- o que cada um lê
set role authenticated;
select t.jwt(:ja);
select public.grid_abrir_do_jogador(:c1) as a \gset
select public.grid_visao_jogador(:c1) as v \gset
select public.grid_abrir_do_jogador(:cb)->'eu' as eua_b \gset
select t.jwt(:jb);
select public.grid_abrir_do_jogador(:c1)->'eu' as eub \gset
select t.jwt(:mestre);
select public.grid_abrir_do_jogador(:c1)->'eu' as eum \gset
select t.ok(:'a'::jsonb = :'v'::jsonb || '{"eu": 2, "mapa": null}' and :'eub' = '1' and :'eum' = 'null' and :'eua_b' = 'null',
  'cada um lê só o seu N, o desta mesa; o resto é a vista de sempre');
select t.jwt(:outro);
select t.mensagem($$select public.grid_abrir_do_jogador('dddddddd-4444-0000-0000-000000000001')$$) as m1 \gset
select t.mensagem($$select public.grid_abrir_do_jogador('dddddddd-4444-0000-0000-0000000000ff')$$) as m2 \gset
select t.ok(:'m1' = :'m2' and :'m1' like 'P0002%', 'quem não é da mesa recebe o erro do combate que não existe');
reset role;

-- -------------------------------------------------------------- o carregar
set role service_role; select t.jwt(null);
select t.ok(t.carrega(:nada, :ja) is null and t.carrega(:c1, :outro) is null
  and t.carrega(:c1, :mestre) is null and t.carrega(:c1, :mestre2) is null
  and t.carrega(:c1, :jc) is null and t.carrega(:cb, :jb) is null,
  'combate que não existe, quem é de fora, os dois Mestres, quem saiu e o jogador de outra mesa: nulo');
select t.erro($$select t.carrega(null, gen_random_uuid())$$, '22004');
select t.erro($$select t.carrega(gen_random_uuid(), null)$$, '22004');
select t.erro($$select t.carrega(gen_random_uuid(), gen_random_uuid(), null)$$, '22004');
select t.erro($$select t.carrega(gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), null)$$, '22004');
select t.carrega(:c1, :ja) as cj \gset
select public.grid_carregar_com_mapa(:c1, :mestre, null) as cm \gset
select t.ok(:'cj'::jsonb = :'cm'::jsonb || '{"papel": "jogador:2"}'
  and t.carrega(:c1, :jb)->>'papel' = 'jogador:1', 'a carga é a do Mestre com o papel do jogador');
-- Na outra mesa ninguém tem N: a primeira intenção do jogador A dá o dele, e só o dele.
reset role;
insert into public.mesa_membros (mesa_id, user_id, papel, entrou_em) values (:mesab, :jd, 'jogador', '2026-01-01');
set role service_role;
select t.ok(t.carrega(:cb, :ja)->>'papel' = 'jogador:1', 'a primeira intenção dá o N, por mesa');
reset role;
select t.ok((select count(*) from public.grid_jogador where mesa_id = :mesab) = 1
  and (select count(*) from public.grid_jogador where mesa_id = :mesaa) = 5, 'e quem não mandou, ou foi recusado, não ganhou N');
-- O Mestre que abriu o combate e deixou de ser Mestre: ninguém joga nele.
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesab and user_id = :outro;
set role service_role;
select t.ok(t.carrega(:cb, :ja) is null, 'o combate sem o Mestre dele não aceita jogada');
reset role;
update public.mesa_membros set papel = 'mestre' where mesa_id = :mesab and user_id = :outro;

-- ---------------------------------------------------------------- o limite
create or replace function t.pede(p_usuario uuid, p_vezes integer, p_conta boolean default true)
returns integer language plpgsql as $$
declare k integer := 0;
begin
  for i in 1..p_vezes loop
    if not (t.carrega('dddddddd-4444-0000-0000-000000000001', p_usuario, gen_random_uuid(), p_conta) ? 'limite') then
      k := k + 1;
    end if;
  end loop;
  return k;
end $$;
-- Quantos de `p_vezes` pedidos passam, `p_espera` depois de o limite zerar. Num
-- comando só: o tempo entre um comando e outro não entra na conta.
create or replace function t.recarga(p_usuario uuid, p_espera interval, p_vezes integer)
returns integer language plpgsql as $$
declare k integer;
begin
  update public.grid_jogador set fichas = 0, fichas_em = clock_timestamp() - p_espera
   where mesa_id = 'bbbbbbbb-4444-0000-0000-00000000000a' and usuario = p_usuario;
  perform set_config('role', 'service_role', true);
  k := t.pede(p_usuario, p_vezes);
  perform set_config('role', 'none', true);
  return k;
end $$;
update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() + interval '1 hour';
set role service_role;
select t.ok(t.pede(:ja, 10) = 10, 'dez de uma vez');
reset role;
update public.grid_jogador set fichas_em = clock_timestamp() + interval '1 hour' where mesa_id = :mesaa and usuario = :ja;
set role service_role;
select t.ok(t.pede(:ja, 5) = 0, 'o décimo primeiro não passa, e o relógio que anda para trás não devolve pedido');
select t.ok(t.carrega(:c1, :ja, gen_random_uuid(), true) = '{"limite": true}', 'a recusa só diz que é o limite');
select t.ok(t.pede(:ja, 20, false) = 20, 'a volta do conflito não conta');
select t.ok(t.pede(:jb, 3) = 3, 'o limite é de cada um');
reset role;
select t.ok((select fichas = 10 from public.grid_jogador where mesa_id = :mesab and usuario = :ja), 'e de cada mesa');
-- A recarga é de 2 por segundo, nem mais nem menos; dez minutos não dão mais que dez.
select t.ok(t.recarga(:ja, interval '400 milliseconds', 5) = 0, 'quatro décimos de segundo não devolvem pedido');
select t.ok(t.recarga(:ja, interval '500 milliseconds', 5) = 1, 'meio segundo devolve um');
select t.ok(t.recarga(:ja, interval '1 second', 5) = 2, 'um segundo devolve exatamente dois');
update public.grid_jogador set fichas = 0, fichas_em = clock_timestamp() - interval '10 minutes'
 where mesa_id = :mesaa and usuario = :ja;
set role service_role;
select t.pede(:ja, 1);
reset role;
select t.ok((select fichas = 9 from public.grid_jogador where mesa_id = :mesaa and usuario = :ja), 'o que sobra não passa de dez');
update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp();

-- -------------------------------------------------------------- a gravação
set role service_role;
-- Quem não é jogador da mesa não grava, e o combate que não existe é outro erro.
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000001', 0, gen_random_uuid())$$, '42501'); -- o Mestre
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000004', 0, gen_random_uuid())$$, '42501'); -- de fora
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000005', 0, gen_random_uuid())$$, '42501'); -- saiu, com N
select t.erro($$select public.grid_anexar_do_jogador('dddddddd-4444-0000-0000-0000000000ff', 0,
  'aaaaaaaa-4444-0000-0000-000000000002', gen_random_uuid(), '[]', 'BAUG', '1111111111111111', false, null, null, null, null)$$, 'P0002');
select t.erro($$select t.joga(null, 0, gen_random_uuid())$$, '22004');
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000002', 0, null)$$, '22004');
select t.joga(:ja, 0, :i1, t.vista(array[100], array[100], array[]::int[]), 2) as g1 \gset
select t.joga(:jb, 0, :i2) as conflito \gset
select t.joga(:jb, 2, :i2) as g2 \gset
reset role;
select t.ok(:'g1'::jsonb->>'ok' = 'true' and :'g1'::jsonb->>'repetida' = 'false' and :'g1'::jsonb->>'aseq' = '1'
  and :'conflito'::jsonb = '{"ok": false, "conflito": true, "seq": 2}', 'grava, projeta, e o conflito volta como no Mestre');
select t.ok((select jsonb_agg(jsonb_build_array(id, seq_de, seq_ate, n, usuario) order by seq_de)
               from public.grid_jogada where combate_id = :c1)
    = jsonb_build_array(jsonb_build_array(:i1, 1, 2, 2, :ja), jsonb_build_array(:i2, 3, 3, 1, :jb)),
  'cada jogada aponta os seus eventos e o seu jogador, e o conflito não deixa linha');
-- A auditoria: de cada evento sai quem o fez de verdade; o do Mestre não tem jogada.
set role service_role;
select public.grid_anexar_com_vista(:c1, 3, :mestre, :i3,
  '[{"v":1,"seq":4,"tipo":"movida","peca":1}]', 'BAUG', '1111111111111111', false, null, null, null);
reset role;
select t.ok((select jsonb_agg(j.n order by e.seq) from public.grid_evento e
               left join public.grid_jogada j on j.combate_id = e.combate_id and e.seq between j.seq_de and j.seq_ate
              where e.combate_id = :c1) = '[2, 2, 1, null]', 'o N de cada evento sai pelo seq');
-- Um erro no meio desfaz tudo: nem evento, nem jogada.
set role service_role;
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000002', 4, gen_random_uuid(), 'x')$$, '23514');
reset role;
select t.ok((select seq = 4 from public.grid_combate where id = :c1)
  and (select count(*) from public.grid_jogada where combate_id = :c1) = 2, 'o erro no meio não deixa jogada');

-- ------------------------------------------- a repetição e o que é de outro
set role service_role;
select t.ok(t.carrega(:c1, :ja, :i1) = '{"feita": true}' and t.joga(:ja, 0, :i1) = '{"ok": true, "repetida": true}',
  'a repetição da rede volta sem os eventos');
select t.erro($$select t.carrega('dddddddd-4444-0000-0000-000000000001', 'aaaaaaaa-4444-0000-0000-000000000003',
  'eeeeeeee-4444-0000-0000-000000000001')$$, '23505');
select t.erro($$select t.carrega('dddddddd-4444-0000-0000-000000000001', 'aaaaaaaa-4444-0000-0000-000000000002',
  'eeeeeeee-4444-0000-0000-000000000003')$$, '23505');
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000003', 4, 'eeeeeeee-4444-0000-0000-000000000001')$$, '23505');
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000002', 4, 'eeeeeeee-4444-0000-0000-000000000003')$$, '23505');
-- O mesmo identificador noutro combate é outra intenção.
select t.ok(t.carrega(:c2, :ja, :i1) ? 'instantaneo', 'o identificador vale por combate');
-- A repetição conta no limite.
reset role;
update public.grid_jogador set fichas = 1, fichas_em = clock_timestamp() + interval '1 hour' where mesa_id = :mesaa and usuario = :ja;
set role service_role;
select t.carrega(:c1, :ja, :i1, true) as r1 \gset
select t.carrega(:c1, :ja, :i1, true) as r2 \gset
select t.ok(:'r1' = '{"feita": true}' and :'r2' = '{"limite": true}', 'a repetição da rede conta');

-- ------------------------------------------------------- quem sai no meio
select t.ok(t.carrega(:c1, :jb) ? 'instantaneo', 'carregou');
reset role;
delete from public.mesa_membros where mesa_id = :mesaa and user_id = :jb;
set role service_role;
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000003', 4, gen_random_uuid())$$, '42501');
select t.erro($$select t.joga('aaaaaaaa-4444-0000-0000-000000000003', 4, 'eeeeeeee-4444-0000-0000-000000000002')$$, '42501');
reset role;
select t.ok((select seq = 4 from public.grid_combate where id = :c1), 'quem saiu entre o carregar e o gravar não grava');

-- ------------------------------------------ a migração de novo, e o cascade
select md5(string_agg(j::text, '|' order by j.mesa_id, j.n)) as antes from public.grid_jogador j \gset
\i :jogador_sql
select t.ok((select md5(string_agg(j::text, '|' order by j.mesa_id, j.n)) from public.grid_jogador j) = :'antes'
  and (select count(*) from public.grid_jogada) = 2, 'a migração de novo não muda número nem registro');
delete from public.mesas where id in (:mesaa, :mesab);
select t.ok((select count(*) from public.grid_jogador) = 0 and (select count(*) from public.grid_jogada) = 0,
  'apagar a mesa leva os números e o registro');
delete from auth.users where id::text like 'aaaaaaaa-4444-%';
delete from realtime.messages where topic like 'combate:dddddddd-4444-%';

\echo 'jogador.sql: todas as provas passaram'
