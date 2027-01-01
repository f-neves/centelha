-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas dos desenhos de mapa (grid-desenhos.sql), depois das outras (usa `t.ok`, `t.erro`, `t.mensagem` e
-- `t.jwt`). Roda como dono do banco, com `-v` em `desenhos_sql` e `volta_sql`.
--
-- Ordem: todos os papéis em cada operação, o criar repetido, os tamanhos, as duas abas, o renomear, o teto, o apagar, e
-- a volta, que se recusa com desenho.

\set ON_ERROR_STOP on
\encoding UTF8

\set m    '''aaaaaaaa-1530-0000-0000-000000000001'''
\set m2   '''aaaaaaaa-1530-0000-0000-000000000002'''
\set ja   '''aaaaaaaa-1530-0000-0000-000000000003'''
\set mo   '''aaaaaaaa-1530-0000-0000-000000000004'''
\set fora '''aaaaaaaa-1530-0000-0000-000000000005'''
\set mesa '''bbbbbbbb-1530-0000-0000-000000000001'''
\set outra '''bbbbbbbb-1530-0000-0000-000000000002'''
\set d1   '''eeeeeeee-1530-0000-0000-000000000001'''
\set d2   '''eeeeeeee-1530-0000-0000-000000000002'''
\set do   '''eeeeeeee-1530-0000-0000-00000000000f'''
\set nao  '''eeeeeeee-1530-0000-0000-0000000000ff'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:m), (:m2), (:ja), (:mo), (:fora);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa dos desenhos', :m), (:outra, 'Outra', :mo);
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :m, 'mestre'), (:mesa, :m2, 'mestre'),
  (:mesa, :ja, 'jogador'), (:outra, :mo, 'mestre'), (:outra, :ja, 'jogador');

-- Uma chamada como o papel e a pessoa dados: o que devolveu, ou `código: mensagem`.
create or replace function t.como(p_papel text, p_quem uuid, p_chamada text) returns text language plpgsql as $$
declare r text;
begin
  perform t.jwt(p_quem);
  perform set_config('role', p_papel, true);
  begin
    execute 'select (' || p_chamada || ')::text' into r;
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform t.jwt(null);
  return r;
end $$;
create or replace function t.cria(p_quem uuid, p_mesa uuid, p_id uuid, p_nome text, p_texto text) returns text language sql as $$
  select t.como('authenticated', p_quem, format('public.grid_criar_desenho(%L, %L, %L, %L)', p_mesa, p_id, p_nome, p_texto))
$$;
create or replace function t.salva(p_quem uuid, p_id uuid, p_versao bigint, p_texto text) returns text language sql as $$
  select t.como('authenticated', p_quem, format('public.grid_salvar_desenho(%L, %L, %L)', p_id, p_versao, p_texto))
$$;
create or replace function t.desenhos(p_quem uuid, p_mesa uuid) returns text language sql as $$
  select t.como('authenticated', p_quem, format('public.grid_desenhos_da_mesa(%L)', p_mesa))
$$;

-- ------------------------------------------------ os papéis, em cada operação
select t.ok(t.desenhos(:m, :mesa) = '[]', 'a mesa sem desenho dá a lista vazia');
select t.cria(:m, :mesa, :d1, 'Covil', '{"piso": [') as r \gset
select t.ok((:'r'::jsonb - array['criado_em', 'mudado_em'])
    = jsonb_build_object('id', :d1, 'nome', 'Covil', 'versao', 1, 'tamanho', 10)
  and :'r'::jsonb ?& array['criado_em', 'mudado_em'], 'criar guarda o texto incompleto, na versão 1, e devolve a linha');
select t.cria(:mo, :outra, :do, 'Da outra', '{}') as r \gset
select t.ok(:'r'::jsonb->>'versao' = '1', 'a outra mesa tem o dela');

create temp table antes as select * from public.grid_desenho;
-- Jogador, Mestre de outra mesa, quem não é de mesa nenhuma e sem sessão: a mesma recusa do que não existe.
select t.ok(bool_and(t.como('authenticated', q.quem, c.chamada) = c.esperado
    and t.como('authenticated', q.quem, replace(c.chamada, c.alvo, 'eeeeeeee-1530-0000-0000-0000000000ff')) = c.esperado
    and t.como('anon', q.quem, c.chamada) like '42501: permission denied%'
    and t.como('service_role', q.quem, c.chamada) like '42501: permission denied%'), 'quem não é o Mestre da mesa, em: ' || c.chamada)
  from (values (:ja::uuid), (:mo), (:fora), (null)) q(quem),
       (values
         ('bbbbbbbb-1530-0000-0000-000000000001', 'P0002: mesa_inexistente', 'public.grid_desenhos_da_mesa(''bbbbbbbb-1530-0000-0000-000000000001'')'),
         ('bbbbbbbb-1530-0000-0000-000000000001', 'P0002: mesa_inexistente', 'public.grid_criar_desenho(''bbbbbbbb-1530-0000-0000-000000000001'', ''eeeeeeee-1530-0000-0000-000000000001'', ''Covil'', ''{"piso": ['')'),
         ('eeeeeeee-1530-0000-0000-000000000001', 'P0002: desenho_inexistente', 'public.grid_ler_desenho(''eeeeeeee-1530-0000-0000-000000000001'')'),
         ('eeeeeeee-1530-0000-0000-000000000001', 'P0002: desenho_inexistente', 'public.grid_salvar_desenho(''eeeeeeee-1530-0000-0000-000000000001'', 1, ''x'')'),
         ('eeeeeeee-1530-0000-0000-000000000001', 'P0002: desenho_inexistente', 'public.grid_salvar_desenho(''eeeeeeee-1530-0000-0000-000000000001'', 9, repeat(''x'', 1048577))'),
         ('eeeeeeee-1530-0000-0000-000000000001', 'P0002: desenho_inexistente', 'public.grid_renomear_desenho(''eeeeeeee-1530-0000-0000-000000000001'', ''y'')'),
         ('eeeeeeee-1530-0000-0000-000000000001', 'P0002: desenho_inexistente', 'public.grid_apagar_desenho(''eeeeeeee-1530-0000-0000-000000000001'')')
       ) c(alvo, esperado, chamada)
 group by c.chamada;
-- A tabela, direto: ninguém, nem o Mestre, nem para contar.
select t.ok(bool_and(t.como(p.papel, :m, c.chamada) like '42501: permission denied for table%'), p.papel || ' não chega à tabela')
  from (values ('anon'), ('authenticated'), ('service_role')) p(papel),
       (values ('select count(*) from public.grid_desenho'), ('select max(mesa_id::text) from public.grid_desenho')) c(chamada)
 group by p.papel;
select t.ok(not exists (select * from antes except select * from public.grid_desenho)
  and (select count(*) from public.grid_desenho) = 2, 'nenhuma recusa mudou nada');

-- O outro Mestre da mesa faz tudo.
select t.como('authenticated', :m2, format('public.grid_ler_desenho(%L)', :d1)) as r \gset
select t.ok((:'r'::jsonb - array['criado_em', 'mudado_em']) = jsonb_build_object('id', :d1, 'mesa', :mesa, 'nome', 'Covil',
    'versao', 1, 'tamanho', 10, 'texto', '{"piso": ['), 'ler devolve o texto byte a byte');
select t.ok((t.cria(:m2, :mesa, :d2, 'Ponte', 'não é JSON, nem precisa: é opaco')::jsonb->>'tamanho')::int
    = octet_length('não é JSON, nem precisa: é opaco'), 'o tamanho é em bytes');
select t.ok((select jsonb_agg(k order by k) from jsonb_object_keys(t.desenhos(:m, :mesa)::jsonb->0) k)
    = '["criado_em", "id", "mudado_em", "nome", "tamanho", "versao"]', 'a lista vem sem o texto');
select t.ok(jsonb_path_query_array(t.desenhos(:m, :mesa)::jsonb, '$[*].id') = jsonb_build_array(:d2, :d1),
  'do último salvo ao mais antigo, e só os da mesa');

-- ------------------------------------------------------------ o criar repetido
create temp table linha as select to_jsonb(d) as l from public.grid_desenho d where d.id = :d1;
select t.ok((t.cria(:m, :mesa, :d1, 'Covil', '{"piso": [')::jsonb->>'versao') = '1'
  and (select to_jsonb(d) = (select l from linha) from public.grid_desenho d where d.id = :d1), 'o pedido repetido devolve a linha que existe');
select t.ok(t.cria(:m, :mesa, :d1, 'Covil', '{}') = 'PT409: id_recusado'
  and t.cria(:m, :mesa, :d1, 'Outro', '{"piso": [') = 'PT409: id_recusado'
  and t.cria(:m, :mesa, :do, 'Da outra', '{}') = 'PT409: id_recusado', 'o id já usado dá a mesma recusa, aqui ou noutra mesa');
select t.ok((select mesa_id = :outra and nome = 'Da outra' from public.grid_desenho where id = :do)
  and (select count(*) from public.grid_desenho where mesa_id = :mesa) = 2, 'e nada muda');

-- ----------------------------------------------------------- tamanhos e nomes
select t.ok(t.cria(:m, :mesa, :nao, 'Grande', repeat('x', 1048577)) = 'PT413: desenho_grande'
  and t.cria(:m, :mesa, :nao, 'Grande', repeat('é', 524289)) = 'PT413: desenho_grande'
  and t.salva(:m, :d1, 1, repeat('x', 1048577)) = 'PT413: desenho_grande', 'passou de 1 MiB, em bytes: desenho_grande');
select t.ok((t.cria(:m, :mesa, :nao, 'No limite', repeat('é', 524288))::jsonb->>'tamanho') = '1048576', '1 MiB entra');
select t.ok((t.salva(:m, :nao, 1, '')::jsonb->>'versao') = '2', 'o texto vazio também');
select t.como('authenticated', :m, format('public.grid_apagar_desenho(%L)', :nao));
select t.ok(bool_and(t.cria(:m, :mesa, :nao, n.nome, '{}') like '23514: %grid_desenho_nome_check%'
    and t.como('authenticated', :m, format('public.grid_renomear_desenho(%L, %L)', :d1, n.nome)) like '23514: %grid_desenho_nome_check%'),
  'nome vazio, só de espaço, com quebra de linha ou de 121 letras não entra')
  from (values (''), ('   '), (E'a\nb'), (repeat('é', 121))) n(nome);
select t.ok(t.cria(:m, :mesa, :nao, null, '{}') like '23502: %' and t.cria(:m, :mesa, :nao, 'x', null) like '23502: %'
  and t.cria(:m, :mesa, null, 'x', '{}') like '23502: %' and t.salva(:m, :d1, 1, null) like '23502: %', 'nem nulo');

-- --------------------------------------------------------------- as duas abas
-- As duas abrem na versão 1. A primeira salva; a segunda é recusada, com a versão de agora, e nada se grava.
select t.salva(:m, :d1, 1, 'da primeira aba') as r \gset
select t.ok(:'r'::jsonb->>'ok' = 'true' and :'r'::jsonb->>'versao' = '2' and :'r'::jsonb ? 'mudado_em', 'a primeira aba salva');
select t.ok((select mudado_em > criado_em and mudado_em = (:'r'::jsonb->>'mudado_em')::timestamptz
  from public.grid_desenho where id = :d1), 'e a data nova é a da resposta');
select t.salva(:m2, :d1, 1, 'da segunda aba') as r \gset
select t.ok(:'r'::jsonb - 'mudado_em' = '{"ok": false, "recusa": "versao_velha", "versao": 2}', 'a segunda é recusada, com a versão de agora');
select t.ok(t.salva(:m, :d1, 3, 'x')::jsonb->>'recusa' = 'versao_velha' and t.salva(:m, :d1, null, 'x')::jsonb->>'recusa' = 'versao_velha',
  'versão que ainda não existe, ou nula, também');
select t.ok((select texto = 'da primeira aba' and versao = 2 from public.grid_desenho where id = :d1), 'e nada se gravou');
-- O pedido repetido de quem salvou.
create temp table salvo as select to_jsonb(d) as l from public.grid_desenho d where d.id = :d1;
select t.ok((t.salva(:m, :d1, 1, 'da primeira aba')::jsonb - 'mudado_em') = '{"ok": true, "versao": 2}'
  and (t.salva(:m, :d1, 2, 'da primeira aba')::jsonb - 'mudado_em') = '{"ok": true, "versao": 2}'
  and (select to_jsonb(d) = (select l from salvo) from public.grid_desenho d where d.id = :d1), 'o texto igual devolve a versão de agora, sem gravar');
-- Com a versão que a recusa disse, a segunda salva.
select t.ok(t.salva(:m2, :d1, 2, 'da segunda aba')::jsonb->>'versao' = '3', 'com a versão de agora, salva');

-- --------------------------------------------------------------- o renomear
create temp table ren as select to_jsonb(d) - 'nome' as l from public.grid_desenho d where d.id = :d1;
select t.como('authenticated', :m, format('public.grid_renomear_desenho(%L, %L)', :d1, 'Covil do lich'));
select t.ok((select nome = 'Covil do lich' and to_jsonb(d) - 'nome' = (select l from ren) from public.grid_desenho d where d.id = :d1),
  'renomear muda só o nome');
select t.ok(t.salva(:m, :d1, 3, 'depois do nome')::jsonb->>'versao' = '4'
  and (select nome = 'Covil do lich' from public.grid_desenho where id = :d1), 'a aba aberta segue salvando, e salvar não mexe no nome');

-- ------------------------------------------------------------------- o teto
select t.cria(:m, :mesa, gen_random_uuid(), 'n' || g, '{}') from generate_series(1, 48) g;
select t.ok((select count(*) from public.grid_desenho where mesa_id = :mesa) = 50
  and t.cria(:m, :mesa, :nao, 'demais', '{}') = 'PT413: desenhos_demais', 'o desenho 50 entra, o 51 não');
select t.ok(t.cria(:m, :mesa, :d2, 'Ponte', 'não é JSON, nem precisa: é opaco')::jsonb->>'versao' = '1'
  and t.salva(:m, :d1, 4, 'cheia')::jsonb->>'versao' = '5', 'na mesa cheia, repetir o criar e salvar seguem valendo');
select t.ok(t.cria(:ja, :mesa, :nao, 'x', '{}') = 'P0002: mesa_inexistente', 'o jogador não sabe que ela encheu');
select t.ok(t.cria(:mo, :outra, :nao, 'x', '{}')::jsonb->>'versao' = '1', 'e a outra mesa não é atrapalhada');

-- ------------------------------------------------------- apagar, sem combate
insert into public.grid_mapa (mesa_id, nome, texto, criado_por) values (:mesa, 'Ponte', 'não é JSON, nem precisa: é opaco', :m)
  returning id as mapa \gset
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values (:mesa, :'mapa', 'pgr', :m, 0, '\x010203', '0123456789abcdef') returning id as c \gset
create temp table luta as select to_jsonb(c) as c, to_jsonb(g) as g from public.grid_combate c join public.grid_mapa g on g.id = c.mapa_id where c.id = :'c';
select t.como('authenticated', :m, format('public.grid_apagar_desenho(%L)', :d2));
select t.ok(not exists (select 1 from public.grid_desenho where id = :d2)
  and (select to_jsonb(c) = l.c and to_jsonb(g) = l.g from public.grid_combate c join public.grid_mapa g on g.id = c.mapa_id, luta l where c.id = :'c'),
  'apagar o desenho não toca no combate nem no mapa dele');
select t.ok(t.como('authenticated', :m, format('public.grid_apagar_desenho(%L)', :d2)) = 'P0002: desenho_inexistente'
  and t.salva(:m, :d2, 1, 'x') = 'P0002: desenho_inexistente', 'o apagado é como o que não existe');
select t.ok(t.cria(:m, :mesa, gen_random_uuid(), 'cabe', '{}')::jsonb->>'versao' = '1', 'apagar abre lugar');
-- Quem deixa de ser Mestre perde tudo na hora.
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :m2;
select t.ok(t.desenhos(:m2, :mesa) = 'P0002: mesa_inexistente' and t.salva(:m2, :d1, 5, 'x') = 'P0002: desenho_inexistente',
  'quem deixou de ser Mestre não lê nem grava');

-- ------------------------------------------- de novo, a contagem e a volta
create temp table tudo as select * from public.grid_desenho;
\i :desenhos_sql
select t.ok(not exists (select * from tudo except select * from public.grid_desenho), 'a migração de novo não toca nos desenhos');
\set ON_ERROR_STOP off
\i :volta_sql
\set ON_ERROR_STOP on
rollback;
select t.ok((select count(*) from public.grid_desenho) = 52 and to_regprocedure('public.grid_ler_desenho(uuid)') is not null
  and not exists (select * from tudo except select * from public.grid_desenho), 'a volta se recusa com desenho guardado, e nada muda');

-- Apagar a mesa leva os desenhos dela, com o combate junto, e só os dela.
delete from public.mesas where id = :mesa;
select t.ok((select count(*) = 2 and bool_and(mesa_id = :outra) from public.grid_desenho), 'apagar a mesa apaga os desenhos dela');
delete from public.mesas where id = :outra;
delete from auth.users where id in (:m, :m2, :ja, :mo, :fora);
-- Sem desenho, a volta entra, de novo também, e a migração volta.
\i :volta_sql
\i :volta_sql
select t.ok(to_regclass('public.grid_desenho') is null and not exists (select 1 from pg_proc where proname like 'grid%desenho%'),
  'a volta tira a tabela e as funções');
\i :desenhos_sql
select t.ok((select count(*) from public.grid_desenho) = 0, 'e a migração entra de novo');

\echo 'desenhos.sql: todas as provas passaram'
