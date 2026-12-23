-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas de encerrar e reabrir um combate (grid-encerrar.sql), depois do
-- `combates.sql` (usa as funções `t.*` de lá). Roda como dono, com `-v` em
-- `encerrar_sql`, `volta_sql` e `combates_sql`, os caminhos dos três arquivos.
--
-- Ordem: quem encerra, o que o encerrado recusa e o que deixa, a leitura igual, a lista
-- do jogador, reabrir sem perder nada, os dois tetos, e a migração de novo e a volta.
-- Encerrar com um lance junto: `fila_encerrar.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-8888-0000-0000-000000000001'''
\set mestre2  '''aaaaaaaa-8888-0000-0000-000000000002'''
\set ja       '''aaaaaaaa-8888-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-8888-0000-0000-000000000005'''
\set mesa     '''bbbbbbbb-8888-0000-0000-000000000001'''
\set mapa     '''cccccccc-8888-0000-0000-000000000001'''
\set c1       '''dddddddd-8888-0000-0000-000000000001'''
\set c2       '''dddddddd-8888-0000-0000-000000000002'''
\set nada     '''dddddddd-8888-0000-0000-0000000000ff'''
\set ficha    '''eeeeeeee-8888-0000-0000-000000000001'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:mestre2), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do encerrar', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :mestre2, 'mestre'), (:mesa, :ja, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:c1, :mesa, :mapa, :mestre);
select t.combate(:c2, :mesa, :mapa, :mestre);

create or replace function t.encerra(p_usuario uuid, p_combate uuid, p_encerrar boolean) returns text language sql as $$
  select t.pergunta(p_usuario, format('public.grid_encerrar_combate(%L, %L)', p_combate, p_encerrar))
$$;
-- O que o servidor grava, em texto: a resposta, ou o erro.
create or replace function t.do_servidor(p_cmd text) returns text language plpgsql as $$
declare r text;
begin
  perform set_config('role', 'service_role', true);
  begin
    execute 'select (' || p_cmd || ')::text' into r;
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  return r;
end $$;
-- As gravações no combate 1. O jogador grava pelo caminho dele; qualquer outra conta, pelo do Mestre.
create or replace function t.lance(p_seq bigint, p_id uuid, p_quem uuid, p_tipo text default 'movida') returns text language sql as $$
  select t.do_servidor(format('public.%s(%L, %s, %L, %L, %L, ''BAUG'', ''1111111111111111'', false, null, null, null, null)',
    case when p_quem = 'aaaaaaaa-8888-0000-0000-000000000003' then 'grid_anexar_do_jogador' else 'grid_anexar_com_mapa' end,
    'dddddddd-8888-0000-0000-000000000001', p_seq - 1, p_quem, p_id,
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', p_seq, 'tipo', p_tipo, 'peca', 1, 'evento', 1))))
$$;
create or replace function t.nomeia(p_quem uuid, p_nome text) returns text language sql as $$
  select t.do_servidor(format('public.grid_definir_aparencia(%L, %L, 1, 1, ''proprio'', %L, ''oculta'', null)',
    'dddddddd-8888-0000-0000-000000000001', p_quem, p_nome))
$$;
create or replace function t.escreve(p_quem uuid, p_texto text) returns text language sql as $$
  select t.do_servidor(format('public.grid_definir_anotacao(%L, %L, 1, %L)', 'dddddddd-8888-0000-0000-000000000001', p_quem, p_texto))
$$;
-- O que o Mestre grava direto em `grid_peca`: quantas linhas, ou o erro.
create or replace function t.direto(p_quem uuid, p_cmd text) returns text language plpgsql as $$
declare n bigint; r text;
begin
  perform set_config('request.jwt.claims', json_build_object('sub', p_quem)::text, true);
  perform set_config('role', 'authenticated', true);
  begin
    execute p_cmd;
    get diagnostics n = row_count;
    r := n::text;
  exception when others then
    r := sqlstate || ': ' || sqlerrm;
  end;
  perform set_config('role', 'none', true);
  perform set_config('request.jwt.claims', '', true);
  return r;
end $$;
create or replace function t.entrou(p_resposta text) returns boolean language sql as $$
  select case when p_resposta like '{%' then coalesce((p_resposta::jsonb->>'ok')::boolean, false) else false end
$$;
-- Tudo o que o banco guarda do combate 1, fora a data do encerramento e o que o aviso muda (a marca e o `nseq`), e o que o Mestre e o jogador leem.
create or replace function t.retrato() returns text language sql as $$
  select md5(concat_ws('|',
    (select to_jsonb(c) - 'encerrado_em' from public.grid_combate c where c.id = x.id),
    (select jsonb_agg(to_jsonb(e) order by e.seq) from public.grid_evento e where e.combate_id = x.id),
    (select jsonb_agg(to_jsonb(i) order by i.id) from public.grid_intencao i where i.combate_id = x.id),
    (select jsonb_agg(to_jsonb(b) order by b.seq) from public.grid_base b where b.combate_id = x.id),
    (select jsonb_agg(to_jsonb(a)) from public.grid_aparencia a where a.combate_id = x.id),
    (select jsonb_agg(to_jsonb(a)) from public.grid_anotacao a where a.combate_id = x.id),
    (select jsonb_agg(to_jsonb(p) order by p.peca) from public.grid_peca p where p.combate_id = x.id),
    (select jsonb_agg(to_jsonb(v) - 'nseq') from public.grid_vista v where v.combate_id = x.id),
    (select jsonb_agg(to_jsonb(m)) from public.grid_mapa_jogadores m where m.combate_id = x.id),
    (select jsonb_agg(to_jsonb(j)) from public.grid_jogada j where j.combate_id = x.id),
    (select to_jsonb(s) - 'encerrado' from public.grid_combate_mostrado s where s.combate_id = x.id),
    t.pergunta('aaaaaaaa-8888-0000-0000-000000000001', format('public.grid_visao_atual(%L)', x.id))::jsonb - 'encerrado',
    t.pergunta('aaaaaaaa-8888-0000-0000-000000000001', format('public.grid_anotacoes_do_mestre(%L)', x.id)),
    t.pergunta('aaaaaaaa-8888-0000-0000-000000000003', format('public.grid_abrir_do_jogador(%L)', x.id))::jsonb - 'encerrado' - 'nseq'))
    from (values ('dddddddd-8888-0000-0000-000000000001'::uuid)) x(id)
$$;

-- ------------------------------------------------------------ quem encerra
set role anon;         select t.erro('select public.grid_encerrar_combate(gen_random_uuid(), true)', '42501'); reset role;
set role service_role; select t.erro('select public.grid_encerrar_combate(gen_random_uuid(), true)', '42501'); reset role;
select t.ok((select count(distinct r) = 1 and min(r) = 'P0002: combate_inexistente' from (values
    (t.encerra(:ja, :c1, true)), (t.encerra(:mestre2, :c1, true)), (t.encerra(:outro, :c1, true)), (t.encerra(null, :c1, true)),
    (t.encerra(:mestre, :nada, true)), (t.encerra(:mestre, null, true)), (t.encerra(:ja, :c1, null)), (t.encerra(:ja, :c1, false))) v(r)),
  'só quem abriu o combate encerra, e o resto recebe um erro só');
select t.ok(t.encerra(:mestre, :c1, null) like '22004: %', 'sem dizer o quê, não vale');

-- Uma partida: três lances (o segundo de um jogador, o terceiro põe a peça 1), o nome e a anotação.
select t.ok((t.pergunta(:ja, format('public.grid_abrir_do_jogador(%L)', :c1))::jsonb)->'eu' = '1', 'o jogador abre e tem o N');
select t.ok(t.entrou(t.lance(1, t.uid(8801), :mestre)), 'o lance do Mestre entra');
select t.ok(t.entrou(t.lance(2, t.uid(8802), :ja)), 'a jogada entra');
select t.ok(t.entrou(t.lance(3, t.uid(8803), :mestre, 'colocada')), 'a peça entra');
select t.ok(t.entrou(t.nomeia(:mestre, 'Vulto')), 'o nome entra');
select t.ok(t.entrou(t.escreve(:mestre, 'é a rainha')), 'a anotação entra');
insert into public.personagens (id, nome, dono_id, mesa_id) values (:ficha, 'Kael', :ja, :mesa);
select t.ok(t.direto(:mestre, format('insert into public.grid_peca (combate_id, peca, nome, ficha_id) values (%L, 1, ''Kael'', %L), (%L, 2, ''Rainha'', null), (%L, 1, ''Guarda'', null)',
  :c1, :ficha, :c1, :c2)) = '3', 'o nome verdadeiro das peças entra');
select t.mostra(:mestre, :c1, 'A ponte');
select t.lista(:ja, :mesa) as aberta, t.retrato() as retrato \gset
select t.ok(:'aberta'::jsonb->0->'encerrado' = 'false', 'o aberto sai na lista sem a marca');

-- --------------------------------------------------- o que o encerrado recusa
select t.encerra(:mestre, :c1, true) as e \gset
select t.ok(:'e'::jsonb = (select jsonb_build_object('encerrado_em', encerrado_em) from public.grid_combate where id = :c1)
  and :'e'::jsonb->>'encerrado_em' is not null, 'encerra e devolve a hora');
select t.ok(t.encerra(:mestre, :c1, true) = :'e', 'encerrar de novo não muda a hora');
select t.ok((select count(distinct r) = 1 and min(r) = 'PT409: combate_encerrado' from (values
    (t.lance(4, t.uid(8804), :mestre)), (t.lance(4, t.uid(8805), :mestre, 'desfeito')), (t.lance(4, t.uid(8806), :mestre, 'colocada')),
    (t.lance(4, t.uid(8807), :ja)), (t.nomeia(:mestre, 'Outro')), (t.escreve(:mestre, 'outra')), (t.escreve(:mestre, null)),
    (t.mostra(:mestre, :c1, 'A torre'))) v(r)),
  'o lance, o desfazer, a jogada, o nome, a anotação e o mostrar: a mesma recusa');
select t.ok((select count(distinct r) = 1 and min(r) = 'PT409: combate_encerrado' from (values
    (t.direto(:mestre, format('insert into public.grid_peca (combate_id, peca, nome) values (%L, 3, ''x'')', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set nome = ''x'' where combate_id = %L and peca = 1', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set nome = ''x'', ficha_id = null where combate_id = %L and peca = 1', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set ilustracao = ''x'' where combate_id = %L and peca = 2', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set enquadramento = ''{"x":1}'' where combate_id = %L and peca = 2', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set criatura = ''x'' where combate_id = %L and peca = 2', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set peca = 9 where combate_id = %L and peca = 2', :c1))),
    (t.direto(:mestre, format('update public.grid_peca set ficha_id = %L where combate_id = %L and peca = 2', :ficha, :c1))),
    (t.direto(:mestre, format('update public.grid_peca set combate_id = %L where combate_id = %L and peca = 2', :c2, :c1))),
    (t.direto(:mestre, format('update public.grid_peca set combate_id = %L, peca = 9 where combate_id = %L and peca = 1', :c1, :c2))),
    (t.direto(:mestre, format('delete from public.grid_peca where combate_id = %L and peca = 2', :c1)))) v(r)),
  'e o que o Mestre grava direto nas peças, também mudando a peça de combate');
select t.ok(t.direto(:mestre2, format('insert into public.grid_peca (combate_id, peca, nome) values (%L, 3, ''x'')', :c1)) like '42501: %'
  and t.direto(:mestre2, format('update public.grid_peca set nome = ''x'' where combate_id = %L', :c1)) = '0'
  and t.direto(:ja, format('delete from public.grid_peca where combate_id = %L', :c1)) = '0', 'quem não é o Mestre dele, como antes');
select t.ok(t.direto(:mestre, format('update public.grid_peca set nome = ''x'' where combate_id = %L', :c2)) = '1', 'as peças do outro combate seguem');
select t.ok(t.retrato() = :'retrato', 'nada do combate mudou, e o Mestre e o jogador leem o mesmo de antes');
-- Quem não podia recebe o de antes, sem saber do encerramento.
select t.ok((select count(distinct r) = 1 and min(r) = '42501: sem_permissao' from (values
    (t.lance(4, t.uid(8808), :outro)), (t.lance(4, t.uid(8809), :mestre2)),
    (t.nomeia(:mestre2, 'x')), (t.nomeia(:ja, 'x')), (t.escreve(:mestre2, 'x')), (t.escreve(:outro, 'x'))) v(r)),
  'quem não podia gravar recebe a recusa de sempre');
select t.ok(t.mostra(:mestre2, :c1, 'x') = 'P0002: combate_inexistente' and t.mostra(:ja, :c1, 'x') = 'P0002: combate_inexistente'
  and t.lista(:outro, :mesa) = 'P0002: mesa_inexistente', 'na lista também');
-- A repetição de um lance já gravado.
select t.ok(t.lance(1, t.uid(8801), :mestre)::jsonb @> (select jsonb_build_object('ok', true, 'repetida', true, 'seq_de', 1,
    'seq_ate', 1, 'eventos', jsonb_agg(evento)) from public.grid_evento where combate_id = :c1 and seq = 1)
  and t.lance(2, t.uid(8802), :ja)::jsonb = '{"ok": true, "repetida": true}', 'a repetição devolve o que já estava gravado');
select t.ok(t.lance(1, t.uid(8810), :mestre)::jsonb @> '{"ok": false, "conflito": true}', 'o seq velho segue sendo conflito');
select t.ok(t.entrou(t.do_servidor(format('public.grid_definir_anotacao(%L, %L, 1, ''x'')', :c2, :mestre))), 'o outro combate da mesa segue');

-- ------------------------------------------------------ a lista do jogador
select t.ok(t.lista(:ja, :mesa)::jsonb = jsonb_set(:'aberta', '{0,encerrado}', 'true'), 'o encerrado fica na lista, igual, com a marca');
begin;
alter table public.grid_combate rename to grid_combate_fora;
select t.ok(t.lista(:ja, :mesa)::jsonb->0->'encerrado' = 'true', 'e a lista não lê a tabela dos combates');
rollback;
select t.ok((select x->'encerrado_em' from jsonb_array_elements(t.do_mestre(:mestre, :mesa)::jsonb) x where x->>'id' = :c1) = :'e'::jsonb->'encerrado_em',
  'o Mestre lê a hora na lista dele');

-- A ficha se apaga no site, mesmo com a peça num combate encerrado: só solta a ficha.
begin;
delete from public.personagens where id = :ficha;
select t.ok((select ficha_id is null and nome = 'Kael' from public.grid_peca where combate_id = :c1 and peca = 1), 'apagar a ficha no site passa');
rollback;

-- -------------------------------------------------------------- reabrir
select t.ok(t.encerra(:mestre, :c1, false) = '{"encerrado_em": null}' and t.encerra(:mestre, :c1, false) = '{"encerrado_em": null}',
  'reabre, e reabrir de novo não é erro');
select t.ok(t.retrato() = :'retrato' and t.lista(:ja, :mesa) = :'aberta', 'reabrir não perde nada');
select t.ok(t.entrou(t.lance(4, t.uid(8804), :mestre)), 'o lance volta a entrar');
select t.ok(t.entrou(t.lance(5, t.uid(8807), :ja)), 'a jogada também');
select t.ok(t.entrou(t.nomeia(:mestre, 'Outro')) and t.entrou(t.escreve(:mestre, null))
  and t.direto(:mestre, format('update public.grid_peca set nome = ''x'' where combate_id = %L', :c1)) = '2', 'e o nome, a anotação e as peças');
select t.encerra(:mestre, :c1, true);
select t.ok(t.mostra(:mestre, :c1, null) is null and t.lista(:ja, :mesa) = '[]', 'o encerrado sai da lista sem reabrir');
select t.ok(t.mostra(:mestre, :c1, 'A ponte') = 'PT409: combate_encerrado' and t.lista(:ja, :mesa) = '[]', 'e não volta sem reabrir');
select t.encerra(:mestre, :c1, false);

-- ------------------------------------------------------- o teto dos abertos
create or replace function t.abre_mais() returns text language sql as $$
  select t.mensagem(format('select t.combate(gen_random_uuid(), %L, %L, %L)', 'bbbbbbbb-8888-0000-0000-000000000001',
    'cccccccc-8888-0000-0000-000000000001', 'aaaaaaaa-8888-0000-0000-000000000001'))
$$;
select t.combate(gen_random_uuid(), :mesa, :mapa, :mestre) from generate_series(1, 98);
select t.ok(t.abre_mais() = '54000: combates_demais', 'com 100 abertos, o seguinte não abre');
select t.encerra(:mestre, :c1, true);
select t.ok(t.abre_mais() is null, 'encerrar um abre um lugar');
select t.ok(t.abre_mais() = '54000: combates_demais', 'e um só');
select t.ok(t.encerra(:mestre, :c1, false) = 'PT413: combates_demais'
  and (select encerrado_em is not null from public.grid_combate where id = :c1), 'com 100 abertos, não reabre, e segue encerrado');
select t.ok(t.encerra(:mestre2, :c1, false) = 'P0002: combate_inexistente', 'quem não é o Mestre dele não sabe que a mesa está cheia');
select t.ok(t.encerra(:mestre, :c2, false) = '{"encerrado_em": null}', 'reabrir o que já está aberto não esbarra no teto');
select t.encerra(:mestre, :c2, true);
select t.ok(t.encerra(:mestre, :c1, false) = '{"encerrado_em": null}', 'com um lugar, reabre');
-- O total, contando os encerrados: 1000. A mesa tem 101 (100 abertos e o 2, encerrado).
update public.grid_combate set encerrado_em = now() where mesa_id = :mesa and id <> :c1;
do $$
begin
  for i in 1..9 loop
    perform t.combate(gen_random_uuid(), 'bbbbbbbb-8888-0000-0000-000000000001', 'cccccccc-8888-0000-0000-000000000001', 'aaaaaaaa-8888-0000-0000-000000000001')
      from generate_series(1, 99);
    update public.grid_combate set encerrado_em = now()
     where mesa_id = 'bbbbbbbb-8888-0000-0000-000000000001' and id <> 'dddddddd-8888-0000-0000-000000000001';
  end loop;
end $$;
select t.combate(gen_random_uuid(), :mesa, :mapa, :mestre) from generate_series(1, 7);
select t.ok((select count(*) = 999 and count(*) filter (where encerrado_em is null) = 8 from public.grid_combate where mesa_id = :mesa),
  'a mesa tem 999 combates, 8 abertos');
select t.ok(t.abre_mais() is null, 'o combate 1000 abre');
select t.ok(t.abre_mais() = '54000: combates_demais', 'o 1001 não, mesmo com 9 abertos');
select t.encerra(:mestre, :c1, true);
select t.ok(t.abre_mais() = '54000: combates_demais', 'e encerrar não abre lugar no total');
select t.ok(t.encerra(:mestre, :c1, false) = '{"encerrado_em": null}', 'com 1000, reabrir ainda vale');

-- --------------------------------------------- a migração de novo, e a volta
select t.mostra(:mestre, :c1, 'A ponte');
select t.encerra(:mestre, :c1, true);
\i :encerrar_sql
select t.ok(t.lance(6, t.uid(8811), :mestre) = 'PT409: combate_encerrado', 'a migração de novo mantém o encerrado');
create or replace function t.as_tres() returns text language sql as $$
  select md5(string_agg(pg_get_functiondef(p.oid) || p.proacl::text, '' order by p.proname)
    || (select pg_get_triggerdef(x.oid) from pg_trigger x where x.tgrelid = 'public.grid_combate'::regclass and x.tgname = 'grid_combate_teto'))
    from pg_proc p
   where p.pronamespace = 'public'::regnamespace and p.proname in ('grid_combates_da_mesa', 'grid_mostrar_combate')
$$;
\i :volta_sql
select t.as_tres() as da_volta \gset
select t.ok(t.entrou(t.lance(6, t.uid(8811), :mestre)), 'a volta devolve a gravação');
select t.ok(jsonb_array_length(t.lista(:ja, :mesa)::jsonb) = 1 and not (t.lista(:ja, :mesa)::jsonb->0 ? 'encerrado'), 'e a lista de antes');
\i :combates_sql
select t.ok(t.as_tres() = :'da_volta', 'as duas funções e o gatilho da volta são os do grid-combates.sql');
\i :encerrar_sql
select t.ok(t.lista(:ja, :mesa)::jsonb->0->'encerrado' = 'true', 'aplicar de novo põe a marca em quem já estava encerrado');

-- Apagar passa, mesmo encerrado: o combate 1 (com o nome) e, com a mesa, o 2 (com a anotação).
select t.ok((select count(*) from public.grid_aparencia where combate_id = :c1) = 1
  and (select count(*) from public.grid_anotacao where combate_id = :c2) = 1
  and (select count(*) from public.grid_peca where combate_id in (:c1, :c2)) = 3, 'há o que levar');
delete from public.grid_combate where id = :c1;
delete from public.mesas where id = :mesa;
select t.ok((select count(*) from public.grid_aparencia where combate_id = :c1) = 0
  and (select count(*) from public.grid_anotacao where combate_id = :c2) = 0
  and (select count(*) from public.grid_peca where combate_id in (:c1, :c2)) = 0, 'apagar o combate ou a mesa leva tudo, mesmo encerrado');
delete from public.personagens where id = :ficha;
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-8888-%';

\echo 'encerrar.sql: todas as provas passaram'
