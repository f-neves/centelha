-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do balde da imagem-guia (grid-guia.sql), depois do `balde.sql` (usa o `t.como` dele). Roda como dono, com `-v` em
-- `guia_sql`, `volta_sql` e `contar_sql`.
--
-- O serviço de arquivos não está aqui: cada pedido é o comando que ele faz na tabela, como quem pede. O endereço assinado, o
-- tamanho e o tipo que o balde confere ficam para a prova real.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-1600-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-1600-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-1600-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-1600-0000-0000-000000000004'''
\set mesa     '''bbbbbbbb-1600-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-1600-0000-0000-000000000002'''
\set mesac    '''bbbbbbbb-1600-0000-0000-000000000003'''
\set mesad    '''bbbbbbbb-1600-0000-0000-000000000004'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa da guia', :mestre), (:mesab, 'Outra', :outro),
  (:mesac, 'Terceira', :mestre), (:mesad, 'Quarta', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesab, :outro, 'mestre'),
  (:mesac, :mestre, 'mestre'), (:mesad, :mestre, 'mestre');

create or replace function t.guia(p_n int) returns uuid language sql immutable as $$
  select ('00000000-1600-0000-0000-' || lpad(p_n::text, 12, '0'))::uuid
$$;
create or replace function t.onde(p_mesa uuid, p_n int) returns text language sql immutable as $$
  select p_mesa || '/' || t.guia(p_n) || '.webp'
$$;
-- O pedido do lugar, como a conta: o caminho, ou o código do erro.
create or replace function t.reserva(p_usuario uuid, p_mesa uuid, p_arquivo uuid, p_bytes int default 1000) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_usuario);
  perform set_config('role', case when p_usuario is null then 'anon' else 'authenticated' end, true);
  begin
    select public.grid_reservar_guia(p_mesa, p_arquivo, p_bytes)->>'caminho' into r;
  exception when others then
    r := sqlstate || ' ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform t.jwt(null);
  return r;
end $$;
create or replace function t.sobe(p_usuario uuid, p_nome text, p_dados jsonb default '{"size":1000,"mimetype":"image/webp"}', p_op text default 'storage.object.upload')
returns text language plpgsql as $$
declare r text;
begin
  perform set_config('storage.operation', p_op, true);
  r := t.como(p_usuario, format('insert into storage.objects (bucket_id, name, owner_id, metadata) values (''mapas-guia'', %L, %L, %L)', p_nome, p_usuario, p_dados));
  perform set_config('storage.operation', '', true);
  return r;
end $$;
create or replace function t.tira(p_usuario uuid, p_nome text) returns text language sql as $$
  select t.como(p_usuario, format('delete from storage.objects where bucket_id = ''mapas-guia'' and name = %L', p_nome))
$$;
create or replace function t.ve(p_usuario uuid, p_onde text default 'true') returns text language sql as $$
  select t.como(p_usuario, format('select 1 from storage.objects where bucket_id = ''mapas-guia'' and %s', p_onde))
$$;
create or replace function t.esvazia(p_mesa uuid) returns void language plpgsql as $$
begin
  perform set_config('storage.allow_delete_query', 'true', true);
  delete from storage.objects where bucket_id = 'mapas-guia' and name like p_mesa || '/%';
  perform set_config('storage.allow_delete_query', 'false', true);
  delete from public.grid_guia where mesa_id = p_mesa;
end $$;

-- ---------------------------------------------------------------- o lugar
select t.ok(t.reserva(:mestre, :mesa, t.guia(1)) = t.onde(:mesa, 1), 'o Mestre pede o lugar e recebe o caminho');
select t.ok(t.reserva(:mestre, :mesa, t.guia(1)) = t.onde(:mesa, 1) and (select count(*) = 1 from public.grid_guia where mesa_id = :mesa), 'o pedido repetido não ocupa outro');
select t.ok(t.reserva(x.quem, x.mesa, t.guia(x.n)) = 'P0002 mesa_inexistente', 'não pede lugar: ' || x.nome)
  from (values (:ja::uuid, :mesa::uuid, 1, 'o jogador, no arquivo que existe'), (:ja::uuid, :mesa::uuid, 2, 'o jogador, no que não existe'),
    (:outro::uuid, :mesa::uuid, 1, 'o Mestre de outra mesa, no que existe'), (:outro::uuid, :mesa::uuid, 2, 'o Mestre de outra mesa, no que não existe'),
    (:mestre::uuid, 'bbbbbbbb-1600-0000-0000-0000000000ff'::uuid, 2, 'na mesa que não existe')) x(quem, mesa, n, nome);
select t.ok(t.reserva(null, :mesa, t.guia(1)) like '42501%', 'quem não entrou nem chama a função');
select t.ok(t.reserva(:mestre, :mesa, x.arquivo, x.bytes) = x.erro, 'não serve: ' || x.erro)
  from (values (t.guia(2), 3145729, 'PT413 guia_grande'), (t.guia(2), 0, '22023 guia_invalida'), (t.guia(2), null::int, '22023 guia_invalida'),
    (null::uuid, 10, '22023 guia_invalida'), (t.guia(1), 999, 'PT409 id_recusado')) x(arquivo, bytes, erro);
select t.ok(t.reserva(:mestre2, :mesa, t.guia(1)) = 'PT409 id_recusado' and t.reserva(:outro, :mesab, t.guia(1)) = 'PT409 id_recusado', 'o nome já pedido não serve a outro');
select t.ok(t.como(x.quem, 'select 1 from public.grid_guia') = '42501', 'ninguém lê a tabela dos lugares')
  from (values (:mestre::uuid), (:ja::uuid), (null::uuid)) x(quem);

-- ---------------------------------------------------------------- enviar
select t.ok(t.sobe(x.quem, t.onde(:mesa, 1)) = '42501', 'não envia no lugar do Mestre: ' || x.nome)
  from (values (:mestre2::uuid, 'o outro Mestre da mesa'), (:ja::uuid, 'o jogador'), (:outro::uuid, 'o Mestre de outra mesa'), (null::uuid, 'quem não entrou')) x(quem, nome);
select t.ok(t.sobe(:mestre, t.onde(:mesa, 2)) = '42501', 'sem pedir o lugar, não entra');
select t.ok(t.sobe(:mestre, t.onde(:mesac, 1)) = '42501', 'nem com o lugar de outra mesa');
select t.ok(t.sobe(:mestre, t.onde(:mesa, 1), x.dados) = '42501', 'a linha recusa: ' || coalesce(x.dados::text, 'nulo'))
  from (values ('{"size":1001,"mimetype":"image/webp"}'::jsonb), ('{"size":10,"mimetype":"image/png"}'), ('{"size":10}'), ('{}'), (null)) x(dados);
select t.ok(t.sobe(:mestre, t.onde(:mesa, 1), p_op => x.op) = '42501', 'a operação não envia: ' || x.op)
  from (values (''), ('storage.object.sign_upload_url'), ('storage.object.upload_signed'), ('storage.object.upload_update'), ('storage.object.copy'),
    ('storage.object.move'), ('storage.tus.upload.create'), ('storage.s3.upload'), ('storage.object.nova')) x(op);
select t.ok(t.sobe(:mestre, x.nome) = '42501', 'o caminho errado não entra: ' || x.nome)
  from (values ('solta.webp'), (upper(t.onde(:mesa, 1))), (t.onde(:mesa, 1) || '.webp'), (replace(t.onde(:mesa, 1), '.webp', '.png')),
    (replace(t.onde(:mesa, 1), '/', '/a/')), ('/' || t.onde(:mesa, 1)), (t.onde(:mesa, 1) || E'\n'), ('')) x(nome);
update public.grid_guia set criado_em = now() - interval '10 minutes' where arquivo = t.guia(1);
select t.ok(t.sobe(:mestre, t.onde(:mesa, 1)) = '42501', 'o lugar vencido não envia');
select t.ok(t.reserva(:mestre, :mesa, t.guia(1)) = t.onde(:mesa, 1) and t.sobe(:mestre, t.onde(:mesa, 1)) = '1', 'pedido de novo, envia');
select t.ok(t.sobe(:mestre, t.onde(:mesa, 1)) = '23505', 'o nome não entra duas vezes');

-- ---------------------------------------------------------------- ler e listar
select t.ok(t.ve(:mestre) = '1' and t.ve(:mestre2) = '1', 'os dois Mestres da mesa leem');
select t.ok(t.ve(x.quem) = '0' and t.ve(x.quem, format('name like %L', :mesa || '/%')) = '0' and t.ve(x.quem, format('name = %L', t.onde(:mesa, 1))) = '0',
  'não vê o balde, a pasta nem o arquivo: ' || x.nome)
  from (values (:ja::uuid, 'o jogador'), (:outro::uuid, 'o Mestre de outra mesa'), (null::uuid, 'quem não entrou')) x(quem, nome);
-- O arquivo que existe e o que não existe dão a mesma resposta a quem não é Mestre, em cada função da tela.
select t.ok(t.pergunta(x.quem, format(f.chama, t.onde(:mesa, 1))) = 'false' and t.pergunta(x.quem, format(f.chama, t.onde(:mesa, 2))) = 'false',
  'a função não diz se o arquivo existe: ' || f.chama)
  from (values (:ja::uuid), (:outro::uuid)) x(quem),
    (values ('public.grid_guia_minha(%L)'), ('public.grid_guia_livre(%L)'), ('public.grid_cabe_guia(%L, ''{"mimetype":"image/webp"}'')')) f(chama);
select t.ok(t.sobe(:ja, t.onde(:mesa, 1)) = t.sobe(:ja, t.onde(:mesa, 2)) and t.tira(:ja, t.onde(:mesa, 1)) = t.tira(:ja, t.onde(:mesa, 2)),
  'nem o erro de enviar ou de apagar');
select set_config('storage.operation', 'storage.object.sign', false);
select t.ok(t.ve(:mestre) = '0', 'nem o Mestre assina um endereço');
select set_config('storage.operation', '', false);
select t.ok(t.como(:mestre, format('update storage.objects set name = %L where bucket_id = ''mapas-guia''', t.onde(:mesa, 9))) = '0', 'ninguém troca nem muda de lugar um arquivo');

-- ---------------------------------------------------------------- apagar
insert into public.grid_desenho (id, mesa_id, nome, texto) values
  (t.guia(900), :mesab, 'De outra mesa', format('{"imagem":{"arquivo":"%s","x":0,"y":0,"escala":1000}}', t.guia(1)));
select t.ok(t.tira(x.quem, t.onde(:mesa, 1)) = '0', 'não apaga o alheio')
  from (values (:ja::uuid), (:outro::uuid), (null::uuid)) x(quem);
insert into public.grid_desenho (id, mesa_id, nome, texto) values
  (t.guia(901), :mesa, 'Com a guia', format('{"imagem":{"arquivo":"%s","x":0,"y":0,"escala":1000}}', t.guia(1)));
select t.ok(t.tira(:mestre, t.onde(:mesa, 1)) = '0' and t.tira(:mestre2, t.onde(:mesa, 1)) = '0', 'a que um desenho da mesa usa não sai');
delete from public.grid_desenho where id = t.guia(901);
select t.ok(t.tira(:mestre2, t.onde(:mesa, 1)) = '1', 'a livre sai, pelas mãos de qualquer Mestre dela; o desenho de outra mesa não a prende');

-- ---------------------------------------------------------------- os tetos
select t.esvazia(:mesa);
select t.ok(bool_and(t.reserva(:mestre, :mesa, t.guia(n)) = t.onde(:mesa, n)), 'cabem 20 na mesa') from generate_series(1, 20) n;
select t.ok(t.reserva(:mestre, :mesa, t.guia(21)) = 'PT413 guias_demais' and t.reserva(:mestre2, :mesa, t.guia(21)) = 'PT413 guias_demais', 'e a 21 não, seja de que Mestre for');
select t.ok(t.reserva(:mestre, :mesa, t.guia(20)) = t.onde(:mesa, 20), 'com a mesa cheia, o pedido repetido segue valendo');
select t.ok(t.sobe(:mestre, t.onde(:mesa, 1)) = '1', 'uma sobe');
update public.grid_guia set criado_em = now() - interval '10 minutes' where mesa_id = :mesa;
select t.ok(t.reserva(:mestre, :mesa, t.guia(21)) = 'PT413 guias_demais', 'aos 10 minutos o envio já não entra, e o lugar ainda conta');
update public.grid_guia set criado_em = now() - interval '11 minutes' where mesa_id = :mesa;
select t.ok(t.reserva(:mestre, :mesa, t.guia(21)) = t.onde(:mesa, 21), 'o lugar vencido não conta');
select t.ok((select count(*) = 2 from public.grid_guia where mesa_id = :mesa),
  'os lugares vencidos sem arquivo se abrem, e o da que subiu fica');
select t.ok(t.tira(:mestre, t.onde(:mesa, 1)) = '1' and t.reserva(:mestre, :mesa, t.guia(22)) = t.onde(:mesa, 22), 'apaga-se a velha');
select t.ok(not exists (select 1 from public.grid_guia where arquivo = t.guia(1)), 'e o lugar dela se abre');
select t.esvazia(:mesa);
-- 40 MB na mesa: 13 de 3 MB e uma de 1.
select t.ok(bool_and(t.reserva(:mestre, :mesa, t.guia(n), 3145728) = t.onde(:mesa, n)), 'treze de 3 MB') from generate_series(1, 13) n;
select t.ok(t.reserva(:mestre, :mesa, t.guia(14), 1048577) = 'PT413 mesa_cheia' and t.reserva(:mestre, :mesa, t.guia(14), 1048576) = t.onde(:mesa, 14), 'até 40 MB na mesa, nem um byte a mais');
-- 100 MB na conta, em três mesas.
select t.ok(bool_and(t.reserva(:mestre, :mesac, t.guia(100 + n), 3145728) = t.onde(:mesac, 100 + n)), 'outras treze noutra mesa') from generate_series(1, 13) n;
select t.ok(bool_and(t.reserva(:mestre, :mesad, t.guia(200 + n), 3145728) = t.onde(:mesad, 200 + n)), 'e sete na terceira') from generate_series(1, 7) n;
select t.ok(t.reserva(:mestre, :mesad, t.guia(208), 3145728) = 'PT413 conta_cheia', 'a conta para em 100 MB');
select t.ok(t.reserva(:outro, :mesab, t.guia(300), 3145728) = t.onde(:mesab, 300), 'a dos outros não sente');
select t.esvazia(:mesac);
select t.ok(t.reserva(:mestre, :mesad, t.guia(208), 3145728) = t.onde(:mesad, 208), 'esvaziar uma mesa abre lugar noutra');
select t.esvazia(x.mesa) from (values (:mesa::uuid), (:mesab::uuid), (:mesad::uuid)) x(mesa);

-- ---------------------------------------------------------------- quem deixou de ser Mestre, e a mesa apagada
select t.ok(t.reserva(:mestre, :mesac, t.guia(1)) is not null and t.sobe(:mestre, t.onde(:mesac, 1)) = '1'
  and t.reserva(:mestre, :mesac, t.guia(2)) is not null, 'uma guia e um lugar na mesa que vai sair');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesac, :mestre2, 'mestre'), (:mesac, :ja, 'jogador');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesac and user_id = :mestre;
select t.ok(t.ve(:mestre) = '0' and t.sobe(:mestre, t.onde(:mesac, 2)) = '42501' and t.tira(:mestre, t.onde(:mesac, 1)) = '0' and t.ve(:mestre2) = '1',
  'o Mestre que virou jogador não lê, não envia e não apaga, nem o que enviou');
insert into public.grid_desenho (id, mesa_id, nome, texto) values (t.guia(902), :mesac, 'Com a guia', t.guia(1)::text);
delete from public.mesas where id = :mesac;
create or replace function t.conta_guia(p_sem_mesa bool) returns bigint language sql as $$
  select count(*) from storage.objects o where o.bucket_id = 'mapas-guia'
     and p_sem_mesa = not exists (select 1 from public.mesas m where m.id::text = left(o.name, 36))
$$;
select t.ok(t.conta_guia(true) = 1 and (select count(*) = 2 from public.grid_guia where mesa_id = :mesac), 'a mesa apagada deixa o arquivo, e ele segue na conta de quem enviou');
\i :contar_sql
select t.ok(t.ve(:mestre2) = '0' and t.ve(:ja) = '0' and t.ve(:outro) = '0' and t.ve(:mestre) = '1', 'com a mesa apagada, só quem enviou o vê');
select t.ok(t.sobe(:mestre, t.onde(:mesac, 2)) = '42501', 'e ninguém mais envia para lá');

-- ---------------------------------------------------------------- a volta e a migração de novo
\set ON_ERROR_STOP off
\set QUIET on
\i :volta_sql
rollback;
\set ON_ERROR_STOP on
reset client_min_messages;
select t.ok(to_regclass('public.grid_guia') is not null and t.ve(:mestre) = '1'
  and (select count(*) = 3 from pg_policies where schemaname = 'storage' and policyname like 'grid\_guia\_%'), 'com um arquivo no balde, a volta se recusa e nada muda');
select t.ok(t.tira(:mestre, t.onde(:mesac, 1)) = '1', 'e quem enviou o apaga');
\i :volta_sql
select t.ok(to_regclass('public.grid_guia') is null and (select not public from storage.buckets where id = 'mapas-guia')
  and t.ve(:mestre) = '0' and t.sobe(:mestre, t.onde(:mesa, 1)) = '42501', 'vazio, a volta passa: o balde fica fechado para todos');
\i :guia_sql
\i :guia_sql
select t.ok(t.reserva(:mestre, :mesa, t.guia(1)) = t.onde(:mesa, 1) and t.sobe(:mestre, t.onde(:mesa, 1)) = '1', 'aplicar de novo, duas vezes, devolve tudo');

reset role;
select t.esvazia(:mesa);
delete from public.grid_guia;
delete from public.mesas where id in (:mesa, :mesab, :mesad);
delete from auth.users where id in (:mestre, :mestre2, :ja, :outro);

\echo 'guia.sql: todas as provas passaram'
