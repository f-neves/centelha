-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do canal do Mestre (grid-canal-do-mestre.sql), depois do `aviso_encerrar.sql` (usa as funções `t.*` de antes, que
-- gravam no combate `...8888...01`). Roda como dono, com `-v` em `canal_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-8888-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-8888-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-8888-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-8888-0000-0000-000000000005'''
\set mesa     '''bbbbbbbb-8888-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-8888-0000-0000-000000000002'''
\set mapa     '''cccccccc-8888-0000-0000-000000000001'''
\set mapab    '''cccccccc-8888-0000-0000-000000000002'''
\set c1       '''dddddddd-8888-0000-0000-000000000001'''
\set cb       '''dddddddd-8888-0000-0000-000000000002'''
\set topico   '''combate:dddddddd-8888-0000-0000-000000000001:mestre'''

reset role;
select t.jwt(null);
delete from realtime.messages;
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do canal', :mestre), (:mesab, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesab, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Sala', '{"v":4}', :mestre), (:mapab, :mesab, 'Sala', '{"v":4}', :outro);
select t.combate(:c1, :mesa, :mapa, :mestre), t.combate(:cb, :mesab, :mapab, :outro);

-- As mensagens do tópico, em ordem, sem o `id` que o Realtime põe.
create or replace function t.no_canal(p_topico text) returns text language sql as $$
  select coalesce(string_agg(concat_ws(' ', event, private, payload - 'id'), '; ' order by ordem), 'nada') from realtime.messages where topic = p_topico
$$;
create or replace function t.dos_jogadores() returns text language sql as $$
  select t.no_canal('combate:dddddddd-8888-0000-0000-000000000001:jogadores')
$$;

-- Um lance que os jogadores veem: com o lote e a vista deles.
create or replace function t.lance_visto(p_seq bigint, p_id uuid) returns text language sql as $$
  select t.do_servidor(format('public.grid_anexar_com_mapa(%L, %s, %L, %L, %L, ''BAUG'', ''1111111111111111'', false, %L, ''{"v":1}'', ''0123456789abcdef'', null)',
    'dddddddd-8888-0000-0000-000000000001', p_seq - 1, 'aaaaaaaa-8888-0000-0000-000000000001', p_id,
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', p_seq, 'tipo', 'movida', 'peca', 1)), format('{"passo":%s}', p_seq)))
$$;

-- ---------------------------------------------------------------- o que se manda
select t.ok(t.no_canal(:topico) = 'nada', 'o combate que nasce não avisa');
-- Os mesmos lances sem o gatilho, desfeitos: o que os jogadores receberiam antes da migração.
begin;
alter table public.grid_combate disable trigger grid_combate_avisa_mestre;
select t.ok(t.entrou(t.lance_visto(1, t.uid(9901))) and t.entrou(t.lance(2, t.uid(9902), :mestre)), 'dois lances sem o gatilho');
select t.ok(t.no_canal(:topico) = 'nada', 'sem ele, nada vai ao Mestre');
select t.dos_jogadores() as antes \gset
rollback;
select t.ok(t.entrou(t.lance_visto(1, t.uid(9901))) and t.entrou(t.lance(2, t.uid(9902), :mestre)), 'os mesmos com o gatilho');
select t.ok(:'antes' <> 'nada' and t.dos_jogadores() = :'antes', 'o canal dos jogadores leva o mesmo, byte a byte');
select t.ok(t.no_canal(:topico) = (select format('seq t {"s": %s}; seq t {"s": %s}', seq - 1, seq) from public.grid_combate where id = :c1),
  'o Mestre recebe o número de cada evento, e mais nada');
-- O pedido repetido não grava, e não avisa.
select t.no_canal(:topico) as ja_foi \gset
select t.lance(2, t.uid(9902), :mestre);
update public.grid_combate set seq = seq where id = :c1;
select t.ok(t.encerra(:mestre, :c1, true) like '{%' and t.encerra(:mestre, :c1, false) like '{%', 'encerrar e reabrir');
select t.ok(t.no_canal(:topico) = :'ja_foi', 'sem evento novo, nenhum aviso');
-- O aviso que falha não derruba a gravação.
begin;
create or replace function realtime.send(payload jsonb, event text, topic text, private boolean default true)
returns void language plpgsql as $$ begin if topic like '%:mestre' then raise exception 'sem canal'; end if; end $$;
select t.ok(t.entrou(t.lance(3, t.uid(9903), :mestre)), 'com o canal quebrado, o lance entra');
rollback;

-- ---------------------------------------------------------------- quem ouve
select t.ok(t.ouve(:mestre, :topico), 'quem abriu o combate ouve');
select t.ok(not t.ouve(x.quem, :topico), 'não ouve: ' || x.nome)
  from (values (:mestre2::uuid, 'o outro Mestre da mesa, que também não abre a tela'), (:ja::uuid, 'o jogador'), (:outro::uuid, 'o Mestre de outra mesa'),
    (null::uuid, 'quem não entrou')) x(quem, nome);
select t.ok(t.ouve(:outro, 'combate:dddddddd-8888-0000-0000-000000000002:mestre') and not t.ouve(:mestre, 'combate:dddddddd-8888-0000-0000-000000000002:mestre'), 'cada um o seu');
select t.ok(not t.ouve(:mestre, x.topico), 'tópico torto é falso, sem erro: ' || coalesce(x.topico, 'nulo'))
  from (values (upper(:topico)), (:topico || ' '), (:topico || E'\n'), (' ' || :topico), (:topico || ':x'), ('realtime:' || :topico), ('combate::mestre'), ('combate:mestre'),
    (replace(:topico, 'dddddddd', 'zzzzzzzz')), (replace(:topico, '0001', 'ffff')), (''), (null)) x(topico);
select t.ok(t.ouve(:ja, replace(:topico, ':mestre', ':jogadores')) and t.ouve(:mestre2, replace(:topico, ':mestre', ':jogadores')), 'o canal dos jogadores segue aberto a quem era');
set role authenticated; select t.jwt(:mestre);
select set_config('realtime.topic', :topico, false);
select t.erro(format('insert into realtime.messages (topic, extension, event, payload, private) values (%L, ''broadcast'', ''seq'', ''{}'', true)', :topico), '42501');
select t.erro('select public.grid_avisa_mestre()', '42501');
reset role; set role anon;
select t.erro(format('select public.grid_ouve_topico_mestre(%L)', :topico), '42501');
reset role;
select set_config('realtime.topic', '', false);
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :mestre;
select t.ok(not t.ouve(:mestre, :topico), 'quem deixou de ser Mestre não ouve');
update public.mesa_membros set papel = 'mestre' where mesa_id = :mesa and user_id = :mestre;

-- ---------------------------------------------------------------- a volta
\i :volta_sql
\i :volta_sql
select t.ok(not t.ouve(:mestre, :topico) and t.ouve(:ja, replace(:topico, ':mestre', ':jogadores')), 'a volta fecha só o canal do Mestre');
select t.ok(t.entrou(t.lance(3, t.uid(9904), :mestre)) and t.no_canal(:topico) = :'ja_foi', 'e os lances seguem, sem aviso');
\i :canal_sql
\i :canal_sql
select t.ok(t.ouve(:mestre, :topico) and t.entrou(t.lance(4, t.uid(9905), :mestre)), 'a migração de novo, duas vezes');
select t.ok(length(t.no_canal(:topico)) - length(:'ja_foi') = length('; seq t {"s": 9}'), 'e um aviso por lance, não dois');

delete from public.mesas where id in (:mesa, :mesab);
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-8888-%';

\echo 'canal_mestre.sql: todas as provas passaram'
