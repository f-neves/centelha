-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da ficha da peça para o dono dela (grid-ficha-do-dono.sql), depois das outras (usa `t.ok`, `t.erro`
-- e `t.jwt`). Roda como dono do banco, com `-v` em `ficha_sql`, `volta_sql` e `vetor` (o `vetor.json` do motor).
--
-- A chave do combate é a segunda do vetor, e os números das peças são os que o motor deu.

\set ON_ERROR_STOP on
\encoding UTF8

\set m    '''aaaaaaaa-1490-0000-0000-000000000001'''
\set m2   '''aaaaaaaa-1490-0000-0000-000000000002'''
\set ja   '''aaaaaaaa-1490-0000-0000-000000000007'''
\set jb   '''aaaaaaaa-1490-0000-0000-000000000008'''
\set jc   '''aaaaaaaa-1490-0000-0000-000000000009'''
\set fora '''aaaaaaaa-1490-0000-0000-00000000000f'''
\set mesa '''bbbbbbbb-1490-0000-0000-000000000001'''
\set outra '''bbbbbbbb-1490-0000-0000-000000000002'''
\set mapa '''cccccccc-1490-0000-0000-000000000001'''
\set mapb '''cccccccc-1490-0000-0000-000000000002'''
\set c    '''dddddddd-1490-0000-0000-000000000001'''
\set cb   '''dddddddd-1490-0000-0000-000000000002'''
\set fa   '''eeeeeeee-1490-0000-0000-000000000001'''
\set fb   '''eeeeeeee-1490-0000-0000-000000000002'''
\set fc   '''eeeeeeee-1490-0000-0000-000000000003'''

reset role;
select t.jwt(null);

-- ------------------------------------------------- o número, igual ao do motor
select t.ok(count(*) = 26 and count(distinct x->>'chave') = 2
    and bool_and(public.grid_numero_do_motor(decode(x->>'chave', 'hex'), (x->>'numero')::bigint) = (x->>'peca')::bigint),
  'o vetor do motor, de volta ao número da peça')
  from jsonb_array_elements(:'vetor'::jsonb) x where x->>'audiencia' = 'jogadores';

-- ------------------------------------------------------------------- os dados
insert into auth.users (id) values (:m), (:m2), (:ja), (:jb), (:jc), (:fora);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa da ficha', :m), (:outra, 'Outra mesa', :m2);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :m, 'mestre'), (:mesa, :m2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa, :jb, 'jogador'),
  (:outra, :m2, 'mestre'), (:outra, :jc, 'jogador');
-- O jogador da outra mesa tem lá o mesmo N que o dono tem aqui.
insert into public.grid_jogador (mesa_id, n, usuario) values (:mesa, 7, :ja), (:mesa, 8, :jb), (:outra, 7, :jc);
insert into public.personagens (id, dono_id, mesa_id, nome, ficha) values
  (:fa, :ja, :mesa, 'A', '{}'), (:fb, :jb, :mesa, 'B', '{}'), (:fc, :jc, :outra, 'C', '{}');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Sala', '{"v":4}', :m), (:mapb, :outra, 'Sala', '{"v":4}', :m2);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash) values
  (:c, :mesa, :mapa, 'pgr', :m, 0, '\x010203', '0123456789abcdef'),
  (:cb, :outra, :mapb, 'pgr', :m2, 0, '\x010203', '0123456789abcdef');
update public.grid_chave set chave = '\x6d1f3a9c0b7e45f2a8c3d9e1b4f60a57' where combate_id in (:c, :cb);

-- As peças, pelo número do motor: 1 a do dono, 2 a do colega, 3 a do dono que está escondida, 4 a criatura do dono,
-- 5 a improvisada do dono, 255 a do dono cuja ficha foi apagada, 256 a do Mestre posta de ficha, 65535 a do dono
-- sem linha nenhuma, 65536 só nas marcas.
insert into public.grid_peca (combate_id, peca, nome, ficha_id, criatura, origem, numeros, seq) values
  (:c, 1, 'A', :fa, null, 'ficha', '{}', 1), (:c, 2, 'B', :fb, null, 'ficha', '{}', 2),
  (:c, 3, 'A', :fa, null, 'ficha', '{}', 3), (:c, 4, 'Lobo', null, 'lobo', 'criatura', '{}', 4),
  (:c, 5, 'Vulto', null, null, 'improvisada', '{}', 5), (:c, 255, 'X', null, null, 'ficha', '{}', 6),
  (:c, 256, 'B', :fb, null, 'ficha', '{}', 7), (:c, 65536, 'A', :fa, null, 'ficha', '{}', 8),
  (:cb, 1, 'C', :fc, null, 'ficha', '{}', 1);

create table t.vetor as select (x->>'peca')::bigint as peca, (x->>'numero')::bigint as numero
  from jsonb_array_elements(:'vetor'::jsonb) x where x->>'chave' = '6d1f3a9c0b7e45f2a8c3d9e1b4f60a57';
create or replace function t.numero(p_peca bigint) returns bigint language sql as $$
  select numero from t.vetor where peca = p_peca
$$;
-- A vista de agora: `{"1": 7, "256": "mestre"}` é a peça 1 do jogador 7 e a 256 do Mestre.
create or replace function t.poe_vista(p_combate uuid, p jsonb) returns void language sql as $$
  update public.grid_vista set hash_visao = 'aaaaaaaaaaaaaaaa', vista = jsonb_build_object('v', 1,
      'marcas', jsonb_build_array(jsonb_build_object('peca', t.numero(65536), 'dono', 7)),
      'pecas', (select jsonb_agg(jsonb_build_object('peca', t.numero(k::bigint), 'raio', 25, 'dono', v)) from jsonb_each(p) x(k, v)))::text
   where combate_id = p_combate
$$;
-- A resposta inteira, como quem pede a recebe: o valor e o tipo, ou o erro com tudo o que ele leva.
create or replace function t.ficha(p_quem uuid, p_combate uuid, p_numero bigint, p_papel text default 'authenticated')
returns text language plpgsql as $$
declare r text; e text; d text; h text;
begin
  perform t.jwt(p_quem);
  execute format('set local role %I', p_papel);
  begin
    execute 'select jsonb_build_object(''valor'', f, ''tipo'', pg_typeof(f))::text from public.grid_ficha_da_peca($1, $2) f'
      into strict r using p_combate, p_numero;
  exception when others then
    get stacked diagnostics e = message_text, d = pg_exception_detail, h = pg_exception_hint;
    r := concat_ws('|', sqlstate, e, d, h);
  end;
  reset role;
  perform t.jwt(null);
  return r;
end $$;
create or replace function t.e(p_ficha uuid) returns text language sql as $$
  select jsonb_build_object('valor', p_ficha, 'tipo', 'uuid')::text
$$;
select t.e(null) as nada \gset

select t.poe_vista(:c, '{"1": 7, "2": 8, "4": 7, "5": 7, "255": 7, "256": "mestre", "65535": 7}');
select t.poe_vista(:cb, '{"1": 7}');

-- --------------------------------------------------------- o dono, e só ele
select t.ok(t.ficha(:ja, :c, t.numero(1)) = t.e(:fa), 'o dono lê a ficha da peça dele');
select t.ok(t.ficha(:jb, :c, t.numero(2)) = t.e(:fb), 'o colega, a da dele');
select t.ok(t.ficha(:jc, :cb, t.numero(1)) = t.e(:fc), 'e o da outra mesa, a da dele, com o mesmo N e o mesmo número');

-- ------------------------------------------------- as recusas, todas a mesma
create temp table recusas (caso text, r text);
insert into recusas
  select 'a peça de outro', t.ficha(:ja, :c, t.numero(2))
  union all select 'a do dono, pedida pelo colega', t.ficha(:jb, :c, t.numero(1))
  union all select 'a do Mestre, posta de ficha', t.ficha(:ja, :c, t.numero(256))
  union all select 'a escondida', t.ficha(:ja, :c, t.numero(3))
  union all select 'a que só está nas marcas', t.ficha(:ja, :c, t.numero(65536))
  union all select 'a que não existe', t.ficha(:ja, :c, t.numero(1000000))
  union all select 'o número do motor', t.ficha(:ja, :c, 1)
  union all select 'a criatura do dono', t.ficha(:ja, :c, t.numero(4))
  union all select 'a improvisada do dono', t.ficha(:ja, :c, t.numero(5))
  union all select 'a de ficha apagada', t.ficha(:ja, :c, t.numero(255))
  union all select 'a posta sem origem', t.ficha(:ja, :c, t.numero(65535))
  union all select 'número fora da faixa ' || n, t.ficha(:ja, :c, n)
    from unnest(array[-1, 4294967296, t.numero(1) + 4294967296, 9223372036854775807, -9223372036854775808, null]) n
  union all select 'o combate de outra mesa', t.ficha(:ja, :cb, t.numero(1))
  union all select 'o combate que não existe', t.ficha(:ja, 'dddddddd-1490-0000-0000-0000000000ff', t.numero(1))
  union all select 'o combate nulo', t.ficha(:ja, null, t.numero(1))
  union all select 'o Mestre do combate', t.ficha(:m, :c, t.numero(1))
  union all select 'o Mestre, na peça dele', t.ficha(:m, :c, t.numero(256))
  union all select 'o outro Mestre da mesa', t.ficha(:m2, :c, t.numero(1))
  union all select 'o jogador de outra mesa, com o mesmo N', t.ficha(:jc, :c, t.numero(1))
  union all select 'a conta de fora', t.ficha(:fora, :c, t.numero(1))
  union all select 'autenticado sem conta', t.ficha(null, :c, t.numero(1));
select t.ok(r = :'nada', 'a mesma resposta: ' || caso || ' (veio ' || r || ')') from recusas;
select t.ok(count(*) = 26 and count(distinct r) = 1, 'as recusas são uma resposta só') from recusas;

-- ---------------------------------------------- sem sessão, e o que é de dentro
select t.ok(t.ficha(null, :c, t.numero(1), p) like '42501|%grid_ficha_da_peca%', p || ' não executa')
  from unnest(array['anon', 'service_role']) p;
select t.ok(t.ficha(null, :c, t.numero(1), 'anon') = t.ficha(null, :c, t.numero(1000000), 'anon'), 'e sem sessão tudo dá o mesmo');
create or replace function t.nega_numero(p_papel text) returns void language plpgsql as $$
begin
  execute format('set local role %I', p_papel);
  perform t.erro('select public.grid_numero_do_motor(''\x6d1f3a9c0b7e45f2a8c3d9e1b4f60a57'', 1)', '42501');
  reset role;
end $$;
select t.nega_numero(p) from unnest(array['anon', 'authenticated', 'service_role']) p;

-- ------------------------------------------------------- a peça troca de dono
select t.poe_vista(:c, '{"1": 8}');
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada' and t.ficha(:jb, :c, t.numero(1)) = t.e(:fa), 'só o dono de agora lê');
select t.poe_vista(:c, '{"1": "mestre"}');
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada' and t.ficha(:jb, :c, t.numero(1)) = :'nada', 'a que passou ao Mestre, nenhum');
-- Escondida, ela some; de volta à vista, a ficha volta.
select t.poe_vista(:c, '{"2": 8}');
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada', 'escondida, o dono não lê');
select t.poe_vista(:c, '{"1": 7, "2": 8}');
select t.ok(t.ficha(:ja, :c, t.numero(1)) = t.e(:fa), 'de volta, lê');

-- -------------------------------------- quem sai da mesa, e o combate encerrado
delete from public.mesa_membros where user_id = :ja;
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada', 'quem saiu da mesa');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :ja, 'mestre');
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada', 'quem virou Mestre dela');
update public.mesa_membros set papel = 'jogador' where user_id = :ja;
update public.grid_combate set encerrado_em = now() where id = :c;
select t.ok(t.ficha(:ja, :c, t.numero(1)) = t.e(:fa) and t.ficha(:jb, :c, t.numero(1)) = :'nada',
  'encerrado, o dono ainda lê, e só ele');
update public.grid_combate set encerrado_em = null where id = :c;
-- O combate que ainda não tem vista.
update public.grid_vista set vista = null, hash_visao = null where combate_id = :c;
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada', 'sem vista guardada');
select t.poe_vista(:c, '{"1": 7}');
delete from public.personagens where id = :fa;
select t.ok(t.ficha(:ja, :c, t.numero(1)) = :'nada', 'a ficha que acabou de ser apagada');

-- ------------------------------------------------ a migração de novo, e a volta
select t.ficha(:jc, :cb, t.numero(1)) as antes \gset
\i :ficha_sql
select t.ok(t.ficha(:jc, :cb, t.numero(1)) = :'antes', 'a migração de novo não muda nada');
\i :volta_sql
\i :volta_sql
select t.ok(to_regproc('public.grid_ficha_da_peca') is null and to_regproc('public.grid_numero_do_motor') is null
  and to_regproc('public.grid_peca_do_jogador') is not null, 'a volta leva as duas funções, e só elas');
\i :ficha_sql
select t.ok(t.ficha(:jc, :cb, t.numero(1)) = :'antes', 'a migração entra de novo');
delete from public.mesas where id in (:mesa, :outra);
delete from public.personagens where id::text like 'eeeeeeee-1490-%';
delete from auth.users where id::text like 'aaaaaaaa-1490-%';
delete from realtime.messages where topic like 'combate:dddddddd-1490-%';
drop function t.numero(bigint);
drop table t.vetor;

\echo 'ficha_do_dono.sql: todas as provas passaram'
