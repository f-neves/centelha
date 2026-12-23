-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do aviso de encerrar e reabrir (grid-aviso-encerrar.sql), depois do
-- `encerrar.sql` (usa as funções `t.*` de lá, que gravam no combate `...8888...01`). Roda
-- como dono, com `-v` em `aviso_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-8888-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-8888-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-8888-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-8888-0000-0000-000000000005'''
\set mesa     '''bbbbbbbb-8888-0000-0000-000000000001'''
\set mapa     '''cccccccc-8888-0000-0000-000000000001'''
\set c1       '''dddddddd-8888-0000-0000-000000000001'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do aviso', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:c1, :mesa, :mapa, :mestre);

-- As mensagens `combate`, em ordem, sem o `id` que o Realtime põe.
create or replace function t.avisos() returns text language sql as $$
  select coalesce(string_agg((payload - 'id')::text, ' ' order by ordem), 'nenhum') from realtime.messages
   where topic = 'combate:dddddddd-8888-0000-0000-000000000001:jogadores' and event = 'combate' and private
$$;
-- Quantas, a última e o último lote: em função, para ver o que a mesma consulta acabou de gravar.
create or replace function t.quantos() returns bigint language sql as $$
  select count(*) from realtime.messages where event = 'combate'
$$;
create or replace function t.ultimo() returns jsonb language sql as $$
  select payload - 'id' from realtime.messages where event = 'combate' order by ordem desc limit 1
$$;
create or replace function t.lote_de_agora() returns bigint language sql as $$
  select aseq from public.grid_vista where combate_id = 'dddddddd-8888-0000-0000-000000000001'
$$;
-- O `encerrado` das quatro leituras: as duas do jogador e as duas do Mestre.
create or replace function t.leituras() returns text language sql as $$
  select string_agg(coalesce(t.pergunta(q, format(f, 'dddddddd-8888-0000-0000-000000000001'))::jsonb->>'encerrado', 'falta'), ' ' order by o)
    from (values (1, 'aaaaaaaa-8888-0000-0000-000000000003'::uuid, 'public.grid_abrir_do_jogador(%L)'),
                 (2, 'aaaaaaaa-8888-0000-0000-000000000003', 'public.grid_lotes_do_jogador(%L, 0)'),
                 (3, 'aaaaaaaa-8888-0000-0000-000000000001', 'public.grid_visao_atual(%L)'),
                 (4, 'aaaaaaaa-8888-0000-0000-000000000001', 'public.grid_eventos_com_avisos(%L, 0)')) v(o, q, f)
$$;

select t.ok(t.leituras() = 'false false false false', 'o combate aberto se lê aberto nas quatro leituras');
-- O último lote e o contador diferentes, para um não passar pelo outro.
update public.grid_vista set aseq = 5, nseq = 40 where combate_id = :c1;
select aseq as a, nseq as n from public.grid_vista where combate_id = :c1 \gset

-- Quem não pode encerrar não manda nada.
select t.ok((select bool_and(r like 'P0002: %') from (values
    (t.encerra(:ja, :c1, true)), (t.encerra(:mestre2, :c1, true)), (t.encerra(:outro, :c1, true))) v(r))
  and t.avisos() = 'nenhum', 'a recusa não avisa');
-- Reabrir o que está aberto não muda nada.
select t.ok(t.encerra(:mestre, :c1, false) like '{%' and t.avisos() = 'nenhum', 'pedir o que já está não avisa');

select t.ok(t.encerra(:mestre, :c1, true) like '{%'
  and t.avisos()::jsonb = jsonb_build_object('e', true, 'a', :a, 'n', :n + 1), 'encerrar avisa, com o último lote e o contador, e mais nada');
select t.ok(t.leituras() = 'true true true true', 'e as quatro leituras dizem encerrado');
select t.ok(t.encerra(:mestre, :c1, true) like '{%' and t.avisos()::jsonb = jsonb_build_object('e', true, 'a', :a, 'n', :n + 1),
  'encerrar de novo não avisa outra vez');
select t.ok(t.lance(1, t.uid(8901), :mestre) like 'PT409: %'
  and t.lote_de_agora() = :a, 'nenhum lote entra depois do aviso');

select t.ok(t.encerra(:mestre, :c1, false) like '{%' and t.leituras() = 'false false false false'
  and t.ultimo() = jsonb_build_object('e', false, 'a', :a, 'n', :n + 2), 'reabrir avisa, com o contador maior');
select t.ok(t.entrou(t.lance(1, t.uid(8902), :mestre)), 'e o lance volta a entrar');

-- Com a mesa no teto dos abertos, reabrir é recusado, e o aviso se desfaz junto.
select t.encerra(:mestre, :c1, true);
select t.quantos() as avisos \gset
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
select :mesa, :mapa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef' from generate_series(1, 100);
select t.ok(t.encerra(:mestre, :c1, false) like 'PT413: %' and t.leituras() = 'true true true true'
  and t.quantos() = :avisos, 'o reabrir recusado não avisa');

-- Quem não é da mesa não lê, e o segundo Mestre lê só o que um membro lê.
select t.ok(t.pergunta(:outro, format('public.grid_lotes_do_jogador(%L, 0)', :c1)) like 'P0002: %'
  and t.pergunta(:mestre2, format('public.grid_visao_atual(%L)', :c1)) like 'P0002: %', 'as leituras seguem com a mesma porta');
set role authenticated; select t.erro('select public.grid_esta_encerrado(gen_random_uuid())', '42501'); reset role;

\i :volta_sql
select t.ok(t.leituras() = 'falta falta falta falta', 'a volta tira o campo');
delete from public.grid_combate where mesa_id = :mesa and id <> :c1;
select t.ok(t.encerra(:mestre, :c1, false) like '{%' and t.quantos() = :avisos,
  'e o reabrir não avisa');
\i :aviso_sql
select t.ok(t.leituras() = 'false false false false', 'a migração de novo traz o campo');

delete from public.mesas where id = :mesa;
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-8888-%';

\echo 'aviso_encerrar.sql: todas as provas passaram'
