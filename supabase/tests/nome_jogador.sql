-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do nome da peça de um jogador (grid-nome-jogador.sql), depois do
-- `aparencia.sql` (usa as funções `t.*` de lá, e o Mestre que elas gravam). Roda como
-- dono, com `-v` em `nome_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-2222-0000-0000-000000000001'''
\set ja       '''aaaaaaaa-2222-0000-0000-000000000002'''
\set jb       '''aaaaaaaa-2222-0000-0000-000000000003'''
\set mesa     '''bbbbbbbb-2222-0000-0000-00000000000c'''
\set mapa     '''cccccccc-2222-0000-0000-00000000000c'''
\set c1       '''dddddddd-2222-0000-0000-00000000000c'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:ja), (:jb);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do nome', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa, :jb, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":1}', :mestre);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c1, :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef');

-- O Mestre escolhe o nome da peça (o número da audiência é dez vezes o do motor); nulo, oculto.
create or replace function t.da_nome(p_peca int, p_nome text) returns jsonb language plpgsql as $$
declare r jsonb;
begin
  set local role service_role;
  r := public.grid_definir_aparencia('dddddddd-2222-0000-0000-00000000000c', 'aaaaaaaa-2222-0000-0000-000000000001',
    p_peca, p_peca * 10, case when p_nome is null then 'oculto' else 'proprio' end, p_nome, 'oculta', null);
  reset role;
  return r;
end $$;
-- Um lote com as peças 300 e 310 (de jogadores) à vista, e a 100 (do Mestre) à vista ou só na marca.
create or replace function t.lote_do_nome(p_evento jsonb, p_marca boolean default false) returns void language plpgsql as $$
declare agora bigint;
begin
  select seq into agora from public.grid_combate where id = 'dddddddd-2222-0000-0000-00000000000c';
  set local role service_role;
  perform t.grava('dddddddd-2222-0000-0000-00000000000c', agora, gen_random_uuid(), p_evento,
    t.vista(case when p_marca then array[300, 310] else array[100, 300, 310] end, array[300, 310],
      case when p_marca then array[100] else array[]::int[] end));
  reset role;
end $$;
-- Tudo o que um jogador da mesa pode ler: o que abre, os lotes desde o começo e o canal.
create or replace function t.le_tudo(p_quem uuid) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_quem);
  set local role authenticated;
  r := public.grid_visao_jogador('dddddddd-2222-0000-0000-00000000000c')::text
    || public.grid_lotes_desde('dddddddd-2222-0000-0000-00000000000c', 0)::text;
  reset role;
  perform t.jwt(null);
  return r || (select coalesce(string_agg(payload::text, ' '), '') from realtime.messages
                where topic = 'combate:dddddddd-2222-0000-0000-00000000000c:jogadores');
end $$;
create or replace function t.le_nomes(p_quem uuid) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_quem);
  set local role authenticated;
  select string_agg((a->>'numero') || '=' || (a->>'nome'), ' ' order by (a->>'numero')::int) into r
    from jsonb_array_elements(public.grid_visao_jogador('dddddddd-2222-0000-0000-00000000000c')->'aparencias') a;
  reset role;
  perform t.jwt(null);
  return coalesce(r, 'nenhum');
end $$;

-- ----------------------------------------------------- sem escolha, sem nome
-- O nome que o Mestre guarda para si (`grid_peca`) não chega a ninguém.
insert into public.grid_peca (combate_id, peca, nome) values (:c1, 30, 'CANARIO-GUARDADO');
select t.lote_do_nome('{"tipo":"movida","peca":30}');
select t.ok(t.le_nomes(:ja) = 'nenhum' and t.le_nomes(:jb) = 'nenhum', 'a peça de jogador sem escolha vai sem nome');
-- A escolha oculta desde o começo é o mesmo que nenhuma: nada muda, nada sai no canal.
select t.mensagens(:c1) as msgs \gset
select t.ok(not (t.da_nome(30, null)->>'mudou')::boolean and t.mensagens(:c1) = :msgs and t.le_nomes(:jb) = 'nenhum',
  'a escolha oculta não muda nada e não manda mensagem');

-- ------------------------------------------------------------ o nome aparece
select t.ok((t.da_nome(30, 'Kael')->>'mudou')::boolean, 'o nome da peça de jogador muda o que o grupo vê');
select t.ok(t.le_nomes(:ja) = '300=Kael' and t.le_nomes(:jb) = '300=Kael', 'o grupo inteiro o lê, só na peça dele');
select t.ok((select event = 'aparencia' and private and payload - 'id' = jsonb_build_object('n', v.nseq)
               from realtime.messages m, public.grid_vista v
              where m.topic = 'combate:dddddddd-2222-0000-0000-00000000000c:jogadores' and v.combate_id = :c1
              order by (m.payload->>'n')::int desc limit 1), 'a mensagem leva só o contador, sem o nome');
select t.da_nome(10, 'Sombra');
select t.lote_do_nome('{"tipo":"movida","peca":31}');
select t.ok(t.le_nomes(:jb) = '100=Sombra 300=Kael', 'o lote seguinte mantém os nomes, e a peça sem escolha segue sem nome');

-- ------------------------------------------------------- esconder de novo o nome
select t.da_nome(31, 'CANARIO-ANTES');
select t.da_nome(31, null);
select t.lote_do_nome('{"tipo":"movida","peca":31}');
select t.ok(t.le_nomes(:jb) = '100=Sombra 300=Kael', 'o nome que voltou a oculto sai da leitura');
select t.ok(t.le_tudo(:ja) not like '%CANARIO%' and t.le_tudo(:jb) not like '%CANARIO%'
  and t.le_tudo(:jb) like '%Kael%', 'e não está em nada do que o jogador lê, nem no canal');

-- O que a função já fazia pelas peças do Mestre: a que ninguém vê não ganha linha, e a marca
-- guarda o nome de quando o grupo a viu.
select t.mensagens(:c1) as msgs \gset
select t.ok(not (t.da_nome(50, 'CANARIO-LONGE')->>'mudou')::boolean and t.mensagens(:c1) = :msgs,
  'o nome da peça fora da vista não muda nada e não manda mensagem');
select t.lote_do_nome('{"tipo":"movida","peca":10}', true);
select t.da_nome(10, 'CANARIO-DEPOIS');
select t.ok(t.le_nomes(:jb) = '100=Sombra 300=Kael' and t.le_tudo(:jb) not like '%CANARIO%',
  'a marca fica com o nome de antes, e o da peça fora da vista não chega a ninguém');
select t.da_nome(10, 'Sombra');

-- A peça nova com o número de uma antiga começa oculta.
select t.lote_do_nome('{"tipo":"colocada","peca":30}');
select t.ok(t.le_nomes(:ja) = '100=Sombra', 'a peça nova de jogador começa sem nome');

-- ------------------------------------------------------- a volta e a migração de novo
select t.da_nome(30, 'Kael');
\i :volta_sql
select t.lote_do_nome('{"tipo":"movida","peca":30}');
select t.ok(t.le_nomes(:ja) = '100=Sombra' and (select count(*) from public.grid_aparencia where peca = 30) = 1,
  'a volta esconde o nome do grupo, e a escolha fica');
\i :nome_sql
select t.lote_do_nome('{"tipo":"movida","peca":30}');
select t.ok(t.le_nomes(:ja) = '100=Sombra 300=Kael', 'com a migração de novo, ele volta');

delete from public.mesas where id = :mesa;
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-2222-%';

\echo 'nome_jogador.sql: todas as provas passaram'
