-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do balde das ilustrações (grid-balde.sql), depois do `dono.sql` (usa as funções
-- `t.*` de antes). Roda como dono, com `-v` em `balde_sql` e `volta_sql`.
--
-- O serviço de arquivos não está aqui: cada pedido é o comando que ele faz na tabela, como
-- quem pede. O endereço público, o tamanho e o tipo ficam para a prova real.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-7777-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-7777-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-7777-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-7777-0000-0000-000000000004'''
\set mesa     '''bbbbbbbb-7777-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-7777-0000-0000-000000000002'''
\set mapa     '''cccccccc-7777-0000-0000-000000000001'''
\set mapab    '''cccccccc-7777-0000-0000-000000000002'''
\set c1       '''dddddddd-7777-0000-0000-000000000001'''
\set c2       '''dddddddd-7777-0000-0000-000000000002'''
\set cb       '''dddddddd-7777-0000-0000-000000000003'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do balde', :mestre), (:mesab, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesab, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Sala', '{"v":4}', :mestre), (:mapab, :mesab, 'Sala', '{"v":4}', :outro);
select t.combate(:c1, :mesa, :mapa, :mestre), t.combate(:c2, :mesa, :mapa, :mestre), t.combate(:cb, :mesab, :mapab, :outro);

-- Um comando como a conta (nula: sem entrar), e quantas linhas ele tocou, ou o erro.
create or replace function t.como(p_usuario uuid, p_cmd text) returns text language plpgsql as $$
declare n bigint; r text;
begin
  perform t.jwt(p_usuario);
  perform set_config('storage.allow_delete_query', 'true', true);
  perform set_config('role', case when p_usuario is null then 'anon' else 'authenticated' end, true);
  begin
    execute p_cmd;
    get diagnostics n = row_count;
    r := n::text;
  exception when others then
    r := sqlstate;
  end;
  perform set_config('role', 'none', true);
  perform set_config('storage.allow_delete_query', 'false', true);
  perform t.jwt(null);
  return r;
end $$;
-- A imagem N do combate.
create or replace function t.imagem(p_combate uuid, p_n int) returns text language sql as $$
  select p_combate || '/00000000-0000-0000-0000-' || lpad(p_n::text, 12, '0') || '.webp'
$$;
create or replace function t.envia(p_usuario uuid, p_nome text, p_dados jsonb default '{"size":1000,"mimetype":"image/webp"}')
returns text language sql as $$
  select t.como(p_usuario, format('insert into storage.objects (bucket_id, name, owner_id, metadata) values (''grid-pecas'', %L, %L, %L)', p_nome, p_usuario, p_dados))
$$;
create or replace function t.apaga(p_usuario uuid, p_nome text) returns text language sql as $$
  select t.como(p_usuario, format('delete from storage.objects where bucket_id = ''grid-pecas'' and name = %L', p_nome))
$$;
create or replace function t.listadas(p_usuario uuid, p_onde text default 'true') returns text language sql as $$
  select t.como(p_usuario, format('select 1 from storage.objects where bucket_id = ''grid-pecas'' and %s', p_onde))
$$;

-- ---------------------------------------------------------------- enviar
-- A operação que o serviço diz no envio comum.
select set_config('storage.operation', 'storage.object.upload', false);
select t.ok(t.envia(:mestre, t.imagem(:c1, 1)) = '1', 'o Mestre envia no combate dele');
select t.ok(t.envia(:mestre2, t.imagem(:c1, 2)) = '42501', 'o outro Mestre da mesa não envia: o combate não é dele');
select t.ok(t.envia(:ja, t.imagem(:c1, 2)) = '42501', 'o jogador não envia');
select t.ok(t.envia(:outro, t.imagem(:c1, 2)) = '42501', 'o Mestre de outra mesa não envia');
select t.ok(t.envia(null, t.imagem(:c1, 2)) = '42501', 'quem não entrou não envia');
select t.ok(t.envia(:mestre, t.imagem('dddddddd-7777-0000-0000-0000000000ff', 1)) = '42501', 'no combate que não existe, ninguém envia');
select t.ok(t.envia(:mestre, x.nome) = '42501', 'o caminho errado não entra: ' || x.nome)
  from (values ('solta.webp'), ('nada/' || right(t.imagem(:c1, 2), 41)), (replace(t.imagem(:c1, 2), '.webp', '.png')), (replace(t.imagem(:c1, 2), '.webp', 'xwebp')),
    (t.imagem(:c1, 2) || '.webp'), (replace(t.imagem(:c1, 2), '/', '/a/')), (upper(t.imagem(:c1, 2))),
    (:c1 || '/lobo.webp'), ('/' || t.imagem(:c1, 2)), (t.imagem(:c1, 2) || E'\n'), (''),
    (:c1 || '/../' || t.imagem(:cb, 1))) x(nome);
select t.ok(t.como(:mestre, format('insert into storage.objects (bucket_id, name) values (''mesa'', %L)', t.imagem(:c1, 2))) = '42501',
  'a política não abre outro balde');

-- O que o serviço grava na linha.
select t.ok(t.envia(:mestre, t.imagem(:c2, 1), x.dados) = '42501', 'a linha recusa: ' || coalesce(x.dados::text, 'nulo'))
  from (values ('{"size":1000,"mimetype":"text/html"}'::jsonb), ('{"size":1000,"mimetype":"image/png"}'), ('{"size":1000}'), ('{}'),
    ('{"size":2097153,"mimetype":"image/webp"}'), ('{"mimetype":"image/svg+xml"}'), (null)) x(dados);
select t.ok(t.envia(:mestre, t.imagem(:c2, x.n), x.dados) = '1' and t.apaga(:mestre, t.imagem(:c2, x.n)) = '1', 'a linha aceita: ' || x.dados::text)
  from (values (2, '{"mimetype":"image/webp","contentLength":1000}'::jsonb), (3, '{"size":2097152,"mimetype":"image/webp"}')) x(n, dados);

-- Só o envio comum: o resto, e a operação que o serviço não disser, não passa.
create or replace function t.envia_por(p_operacao text, p_usuario uuid, p_nome text) returns text language plpgsql as $$
declare r text;
begin
  perform set_config('storage.operation', p_operacao, true);
  r := t.envia(p_usuario, p_nome);
  perform set_config('storage.operation', 'storage.object.upload', true);
  return r;
end $$;
select t.ok(t.envia_por(x.op, :mestre, t.imagem(:c2, 1)) = '42501', 'a operação não envia: ' || x.op)
  from (values (''), ('storage.object.sign_upload_url'), ('storage.object.upload_signed'), ('storage.object.upload_update'), ('storage.object.copy'),
    ('storage.object.move'), ('storage.tus.upload.create'), ('storage.tus.upload.part'), ('storage.s3.upload'), ('storage.s3.upload.part'), ('object.upload'), ('storage.object.nova')) x(op);

-- ---------------------------------------------------------------- listar e trocar
select t.ok(t.envia(:outro, t.imagem(:cb, 1)) = '1', 'o outro Mestre envia no dele');
select t.ok(t.listadas(:mestre) = '1' and t.listadas(:outro) = '1', 'cada Mestre lista só a pasta dele');
select t.ok(t.listadas(x.quem) = '0' and t.listadas(x.quem, format('name like %L', :c1 || '/%')) = '0'
  and t.listadas(x.quem, format('name = %L', t.imagem(:c1, 1))) = '0', 'não lista o balde, a pasta nem o arquivo: ' || x.nome)
  from (values (:mestre2::uuid, 'o outro Mestre da mesa'), (:ja::uuid, 'o jogador'), (null::uuid, 'quem não entrou')) x(quem, nome);
select t.ok(t.como(:mestre, format('update storage.objects set name = %L where bucket_id = ''grid-pecas''', t.imagem(:c1, 9))) = '0',
  'ninguém troca nem muda de lugar um arquivo');
select t.ok(t.como(null, 'select 1 from storage.objects where bucket_id = ''itens''') = '0'
  and t.como(:ja, 'select 1 from storage.buckets') = '0', 'os baldes seguem sem lista');

-- ---------------------------------------------------------------- apagar
select t.ok(t.apaga(x.quem, t.imagem(:c1, 1)) = '0', 'não apaga a imagem alheia: ' || x.nome)
  from (values (:mestre2::uuid, 'o outro Mestre da mesa'), (:ja::uuid, 'o jogador'), (:outro::uuid, 'o Mestre de outra mesa'), (null::uuid, 'quem não entrou')) x(quem, nome);
-- As funções das políticas não respondem sobre a imagem alheia a quem as chama direto.
select t.ok(t.pergunta(:mestre, format('public.grid_imagem_livre(%L)', t.imagem(:c1, 1))) = 'true'
  and t.pergunta(:ja, format('public.grid_imagem_livre(%L)', t.imagem(:c1, 1))) = 'false', 'só o Mestre do combate sabe se a imagem está livre');
select t.ok(t.pergunta(:ja, format('public.grid_imagem_minha(%L)', x.nome)) = 'false', 'a resposta não diz se o combate existe')
  from (values (t.imagem(:c1, 1)), (t.imagem('dddddddd-7777-0000-0000-0000000000ff', 1))) x(nome);
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, arte_modo, arte_ref) values (:c1, 1, 11, 'outra', t.imagem(:c1, 1));
select t.ok(t.apaga(:mestre, t.imagem(:c1, 1)) = '0', 'a que uma peça usa não sai');
insert into public.grid_vista (combate_id, audiencia) values (:c1, 'jogadores') on conflict do nothing;
insert into public.grid_vista_peca (combate_id, audiencia, numero, arte) values (:c1, 'jogadores', 11, t.imagem(:c1, 1));
delete from public.grid_aparencia where combate_id = :c1;
select t.ok(t.apaga(:mestre, t.imagem(:c1, 1)) = '0', 'a que o grupo ainda vê, numa marca, não sai');
delete from public.grid_vista_peca where combate_id = :c1;
select t.ok(t.apaga(:mestre, t.imagem(:c1, 1)) = '1', 'a livre sai');

-- ---------------------------------------------------------------- os tetos
insert into storage.objects (bucket_id, name, owner_id, metadata)
  select 'grid-pecas', t.imagem(:c1, n), :mestre, '{"size":1000}' from generate_series(1, 99) n;
select t.ok(t.envia(:mestre, t.imagem(:c1, 100)) = '1' and t.envia(:mestre, t.imagem(:c1, 101)) = '42501', 'cabem 100 imagens no combate, e a 101 não');
select t.ok(t.envia(:mestre, t.imagem(:c2, 1)) = '1', 'e o outro combate não sente');
select t.ok(t.apaga(:mestre, t.imagem(:c1, 100)) = '1', 'apagar abre lugar');
create or replace function t.pesa(p_nome text, p_bytes bigint) returns void language sql as $$
  update storage.objects set metadata = jsonb_build_object('size', p_bytes) where name = p_nome
$$;
select t.pesa(t.imagem(:c1, 1), 50 * 1048576 - 98 * 1000 - 1);
select t.ok(t.envia(:mestre, t.imagem(:c1, 100)) = '1', 'abaixo de 50 MB, cabe');
select t.ok(t.envia(:mestre, t.imagem(:c1, 100)) <> '1' and t.apaga(:mestre, t.imagem(:c1, 100)) = '1', 'o nome não se repete');
select t.pesa(t.imagem(:c1, 1), 50 * 1048576 - 98 * 1000);
select t.ok(t.envia(:mestre, t.imagem(:c1, 100)) = '42501', 'com 50 MB no combate, não');
select t.ok(t.envia(:mestre, t.imagem(:c2, 2)) = '1', 'mas no outro sim');
-- A conta: o que ela enviou em qualquer combate, e só ela. O combate 2 fica com quase nada.
insert into storage.objects (bucket_id, name, owner_id, metadata) values
  ('grid-pecas', t.imagem(:cb, 2), :mestre, jsonb_build_object('size', 150 * 1048576 - 2000 - 1));
-- O que a conta tem em outro balde não entra.
insert into storage.objects (bucket_id, name, owner_id, metadata) values
  ('itens', :mestre || '/a.webp', :mestre, jsonb_build_object('size', 300 * 1048576)),
  ('mesa', t.imagem(:c2, 9), :mestre, jsonb_build_object('size', 300 * 1048576));
select t.ok(t.envia(:mestre, t.imagem(:c2, 3)) = '1', 'abaixo de 200 MB na conta, cabe');
select t.pesa(t.imagem(:c2, 3), 1);
select t.ok(t.envia(:mestre, t.imagem(:c2, 4)) = '42501', 'com 200 MB na conta, não');
select t.ok(t.envia(:outro, t.imagem(:cb, 3)) = '42501', 'a pasta cheia recusa o dono dela, seja de quem for o arquivo');
delete from public.grid_combate where id = :cb;

-- ---------------------------------------------------------------- o encerrado e o apagado
select set_config('storage.allow_delete_query', 'true', false);
delete from storage.objects;
select set_config('storage.allow_delete_query', 'false', false);
select t.ok(t.envia(:mestre, t.imagem(:c1, 1)) = '1' and t.envia(:mestre, t.imagem(:c1, 2)) = '1', 'duas imagens para o fim');
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, arte_modo, arte_ref) values (:c1, 1, 11, 'outra', t.imagem(:c1, 1));
select t.encerra(:mestre, :c1, true);
select t.ok(public.grid_esta_encerrado(:c1), 'o combate encerra');
select t.ok(t.envia(:mestre, t.imagem(:c1, 3)) = '42501', 'no encerrado não se envia');
select t.ok(t.apaga(:mestre, t.imagem(:c1, 1)) = '0' and t.apaga(:mestre, t.imagem(:c1, 2)) = '1', 'e nele só sai a que nenhuma peça usa');
delete from public.grid_combate where id = :c1;
select t.ok(t.listadas(:mestre) = '1' and t.listadas(:mestre2) = '0' and t.listadas(:ja) = '0', 'com o combate apagado, só quem enviou lista o que sobrou');
select t.ok(t.apaga(:mestre2, t.imagem(:c1, 1)) = '0' and t.apaga(:mestre, t.imagem(:c1, 1)) = '1', 'e só ele apaga');
select t.ok(t.envia(:mestre, t.imagem(:c1, 4)) = '42501', 'e ninguém envia para ele');

-- Quem deixou de ser Mestre da mesa perde a pasta, mesmo tendo enviado.
select t.ok(t.envia(:mestre, t.imagem(:c2, 1)) = '1', 'uma imagem no outro combate');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :mestre;
select t.ok(t.listadas(:mestre) = '0' and t.envia(:mestre, t.imagem(:c2, 2)) = '42501' and t.apaga(:mestre, t.imagem(:c2, 1)) = '0',
  'o Mestre que virou jogador não lista, não envia e não apaga');
update public.mesa_membros set papel = 'mestre' where mesa_id = :mesa and user_id = :mestre;

-- ---------------------------------------------------------------- a volta e a migração de novo
\i :volta_sql
select t.ok(t.listadas(:mestre) = '0' and t.envia(:mestre, t.imagem(:c2, 2)) = '42501', 'depois da volta ninguém lista nem envia');
select t.ok((select not public from storage.buckets where id = 'grid-pecas')
  and (select count(*) = 1 from storage.objects where bucket_id = 'grid-pecas'), 'o balde fecha, e as imagens ficam');
\i :balde_sql
select t.ok((select public from storage.buckets where id = 'grid-pecas') and t.listadas(:mestre) = '1', 'aplicar de novo devolve tudo');

reset role;
select set_config('storage.allow_delete_query', 'true', false);
delete from storage.objects where bucket_id = 'grid-pecas';
select set_config('storage.allow_delete_query', 'false', false);
delete from public.mesas where id in (:mesa, :mesab);
