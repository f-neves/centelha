-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do nome da peça de um jogador (grid-nome-jogador.sql), depois do
-- `aparencia.sql` (usa as funções `t.*` de lá, e o Mestre que elas gravam). Roda como
-- dono, com `-v` em `aparencia_sql`, `nome_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-2222-0000-0000-000000000001'''
\set ja       '''aaaaaaaa-2222-0000-0000-000000000002'''
\set jb       '''aaaaaaaa-2222-0000-0000-000000000003'''
\set mesa     '''bbbbbbbb-2222-0000-0000-00000000000c'''
\set mapa     '''cccccccc-2222-0000-0000-00000000000c'''
\set c1       '''dddddddd-2222-0000-0000-00000000000c'''
\set c2       '''dddddddd-2222-0000-0000-00000000000d'''

reset role;
select t.jwt(null);

-- A função de `grid-aparencia.sql`, inteira e com quem a executa: é a ela que a volta tem de voltar.
create or replace function t.a_funcao() returns text language sql as $$
  select md5(pg_get_functiondef(p.oid) || coalesce(p.proacl::text, '')) from pg_proc p
   where p.oid = 'public.grid_atualizar_aparencias(uuid,text,text)'::regprocedure
$$;
\i :aparencia_sql
select t.a_funcao() as antiga \gset
\i :nome_sql
select t.ok(t.a_funcao() <> :'antiga', 'a migração troca a função');

insert into auth.users (id) values (:mestre), (:ja), (:jb);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do nome', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa, :jb, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":1}', :mestre);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c1, :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef'),
  (:c2, :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef');

-- O Mestre escolhe o nome e a arte da peça (o número da audiência é dez vezes o do motor); nulo, oculto.
create or replace function t.da_nome(
  p_peca int, p_nome text, p_arte text default null, p_combate uuid default 'dddddddd-2222-0000-0000-00000000000c')
returns jsonb language plpgsql as $$
declare r jsonb;
begin
  set local role service_role;
  r := public.grid_definir_aparencia(p_combate, 'aaaaaaaa-2222-0000-0000-000000000001', p_peca, p_peca * 10,
    case when p_nome is null then 'oculto' else 'proprio' end, p_nome,
    case when p_arte is null then 'oculta' else 'outra' end, p_arte);
  reset role;
  return r;
end $$;
-- Um lote com as peças dadas à vista (a 300 e a 310 são de jogadores; a 100, do Mestre) e as marcas.
create or replace function t.lote_do_nome(
  p_evento jsonb, p_pecas int[] default array[100, 300, 310], p_marcas int[] default array[]::int[],
  p_combate uuid default 'dddddddd-2222-0000-0000-00000000000c')
returns void language plpgsql as $$
declare agora bigint;
begin
  select seq into agora from public.grid_combate where id = p_combate;
  set local role service_role;
  perform t.grava(p_combate, agora, gen_random_uuid(), p_evento, t.vista(p_pecas, array[300, 310], p_marcas));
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
-- `numero=nome`, com `@arte` se há arte.
create or replace function t.le_nomes(p_quem uuid, p_combate uuid default 'dddddddd-2222-0000-0000-00000000000c') returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_quem);
  set local role authenticated;
  select string_agg((a->>'numero') || '=' || coalesce(a->>'nome', '') || coalesce('@' || (a->>'arte'), ''), ' ' order by (a->>'numero')::int) into r
    from jsonb_array_elements(public.grid_visao_jogador(p_combate)->'aparencias') a;
  reset role;
  perform t.jwt(null);
  return coalesce(r, 'nenhum');
end $$;
create or replace function t.nseq(p_combate uuid) returns bigint language sql as $$
  select nseq from public.grid_vista where combate_id = p_combate and audiencia = 'jogadores'
$$;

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
select t.lote_do_nome('{"tipo":"movida","peca":10}', array[300, 310], array[100]);
select t.da_nome(10, 'CANARIO-DEPOIS');
select t.ok(t.le_nomes(:jb) = '100=Sombra 300=Kael' and t.le_tudo(:jb) not like '%CANARIO%',
  'a marca fica com o nome de antes, e o da peça fora da vista não chega a ninguém');
select t.da_nome(10, 'Sombra');

-- A que sai da vista sem deixar marca leva o nome embora, a do Mestre e a de jogador; de volta, o traz.
select t.lote_do_nome('{"tipo":"movida","peca":10}', array[310]);
select t.ok(t.le_nomes(:ja) = 'nenhum', 'a peça que sai da vista sem marca perde o nome');
select t.lote_do_nome('{"tipo":"movida","peca":10}');
select t.ok(t.le_nomes(:ja) = '100=Sombra 300=Kael', 'e o recebe quando volta à vista');

-- A peça nova com o número de uma antiga começa oculta.
select t.lote_do_nome('{"tipo":"colocada","peca":30}');
select t.ok(t.le_nomes(:ja) = '100=Sombra', 'a peça nova de jogador começa sem nome');

-- ------------------------------------------------------------------ a arte
select t.ok((t.da_nome(31, null, 'c/arte-31.webp')->>'mudou')::boolean and t.le_nomes(:jb) = '100=Sombra 310=@c/arte-31.webp',
  'a arte de uma peça de jogador chega ao grupo, sozinha');
select t.ok((t.da_nome(31, 'Lia', 'c/arte-31.webp')->>'mudou')::boolean and t.le_nomes(:ja) = '100=Sombra 310=Lia@c/arte-31.webp',
  'e junto com o nome');
select t.ok((t.da_nome(31, 'Lia')->>'mudou')::boolean and t.le_nomes(:ja) = '100=Sombra 310=Lia' and t.le_tudo(:ja) not like '%arte-31%',
  'a arte oculta de novo some, e o nome fica');
select t.da_nome(31, null);

-- ------------------------------------------------- o outro combate da mesa
-- As mesmas peças, com os mesmos números, e outro nome.
select t.lote_do_nome('{"tipo":"movida","peca":30}', p_combate => :c2);
select t.da_nome(31, 'CANARIO-OUTRO', p_combate => :c2);
select t.lote_do_nome('{"tipo":"movida","peca":31}');
select t.ok(t.le_nomes(:ja, :c2) = '310=CANARIO-OUTRO' and t.le_nomes(:ja) = '100=Sombra' and t.le_tudo(:ja) not like '%CANARIO%',
  'o nome dado num combate não aparece na peça de mesmo número do outro');
select t.da_nome(31, null, p_combate => :c2);

-- ------------------------------------------------------- a volta e a migração de novo
-- A volta esconde o nome na hora, e a migração o traz na hora: um passo do contador e um aviso no
-- combate que muda, nada no outro.
select t.da_nome(30, 'Kael');
select t.nseq(:c1) as n1, t.nseq(:c2) as n2, t.mensagens(:c1) as m1, t.mensagens(:c2) as m2 \gset
\i :volta_sql
select t.ok(t.a_funcao() = :'antiga', 'a volta devolve a função de grid-aparencia.sql, igual');
select t.ok(t.le_nomes(:ja) = '100=Sombra' and (select count(*) from public.grid_aparencia where peca = 30) = 1,
  'a volta esconde o nome do grupo, e a escolha fica');
select t.ok(t.nseq(:c1) = :n1 + 1 and t.mensagens(:c1) = :m1 + 1 and t.nseq(:c2) = :n2 and t.mensagens(:c2) = :m2,
  'com um aviso só, no combate que mudou');

-- Com a função antiga, a escolha em peça de jogador se grava e ninguém a vê. Nos dois combates.
select t.ok(not (t.da_nome(31, 'Lia', 'c/arte-31.webp')->>'mudou')::boolean
  and not (t.da_nome(30, 'Outro', p_combate => :c2)->>'mudou')::boolean, 'antes da migração, a escolha não aparece');
\i :nome_sql
select t.ok(t.le_nomes(:jb) = '100=Sombra 300=Kael 310=Lia@c/arte-31.webp' and t.le_nomes(:jb, :c2) = '300=Outro',
  'a escolha antiga aparece ao aplicar, em todo combate');
select t.ok(t.nseq(:c1) = :n1 + 2 and t.mensagens(:c1) = :m1 + 2 and t.nseq(:c2) = :n2 + 1 and t.mensagens(:c2) = :m2 + 1,
  'com um aviso em cada combate que mudou');
select t.ok((select bool_and(m.event = 'aparencia' and m.private and m.payload - 'id' = jsonb_build_object('n', :n2 + 1))
               from (select * from realtime.messages where topic = 'combate:' || :c2 || ':jogadores'
                      order by ordem desc limit 1) m), 'e só o contador');
-- Por isso a escolha longe da vista não move nada: o que havia de antigo já apareceu.
select t.ok(not (t.da_nome(50, 'CANARIO-LONGE-2')->>'mudou')::boolean and not (t.da_nome(50, 'x', p_combate => :c2)->>'mudou')::boolean,
  'depois de aplicar, o nome da peça que o grupo não vê não muda nada');
select t.ok(t.nseq(:c1) = :n1 + 2 and t.mensagens(:c1) = :m1 + 2 and t.nseq(:c2) = :n2 + 1 and t.mensagens(:c2) = :m2 + 1,
  'nem o contador, nem o canal');
\i :nome_sql
select t.ok(t.nseq(:c1) = :n1 + 2 and t.mensagens(:c1) = :m1 + 2 and t.nseq(:c2) = :n2 + 1 and t.mensagens(:c2) = :m2 + 1,
  'aplicar de novo não avisa ninguém');

delete from public.mesas where id = :mesa;
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-2222-%';

\echo 'nome_jogador.sql: todas as provas passaram'
