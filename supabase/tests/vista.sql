-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do banco da vista (grid-vista.sql) contra o esquema de apoio, depois
-- de `grid-mesa.sql`. Roda com `psql -v ON_ERROR_STOP=1 -v vista=<caminho do
-- grid-vista.sql>` como dono do banco; cada seção troca de papel (`set role`) e
-- de usuário (`request.jwt.claims`) como o PostgREST faz. Qualquer falha derruba
-- o script.
--
-- Ordem: a chave, o acesso, o carregar, a gravação (lote nulo, lote, repetição,
-- conflito, erro no meio, a mensagem do canal), a poda, os tetos, a leitura (a
-- matriz de quem pode), a política do canal, o gatilho e a migração de novo,
-- apagar a mesa.

\set ON_ERROR_STOP on
\encoding UTF8

create schema if not exists t;
grant usage on schema t to public;

create or replace function t.ok(cond boolean, msg text) returns void
language plpgsql as $$
begin
  if cond is not true then raise exception 'FALHOU: %', msg; end if;
end $$;

-- Espera o erro com este SQLSTATE (e nenhum outro, e não a ausência de erro).
create or replace function t.erro(cmd text, esperado text) returns void
language plpgsql as $$
begin
  execute cmd;
  raise exception 'FALHOU-SEM-ERRO: esperava % e nada deu: %', esperado, cmd;
exception when others then
  if sqlerrm like 'FALHOU%' then raise; end if;
  if sqlstate <> esperado then
    raise exception 'FALHOU: esperava % e veio % (%): %', esperado, sqlstate, sqlerrm, cmd;
  end if;
end $$;

-- A mensagem do erro, para comparar duas recusas.
create or replace function t.mensagem(cmd text) returns text
language plpgsql as $$
begin
  execute cmd;
  return null;
exception when others then
  return sqlstate || ': ' || sqlerrm;
end $$;

create or replace function t.jwt(sub uuid) returns void language sql as $$
  select set_config('request.jwt.claims',
    case when sub is null then '' else json_build_object('sub', sub, 'role', 'authenticated')::text end,
    false)
$$;

-- O identificador de intenção de número n.
create or replace function t.uid(n bigint) returns uuid language sql immutable as $$
  select ('f1000000-0000-0000-0000-' || lpad(n::text, 12, '0'))::uuid
$$;

-- Uma gravação como o servidor faz: o evento `seq` = esperado + 1, e a projeção.
create or replace function t.anexa(
  p_combate uuid, p_esperado bigint, p_intencao uuid,
  p_lote text, p_vista text, p_hv text,
  p_autor uuid default 'aaaaaaaa-1111-0000-0000-000000000001')
returns jsonb language sql as $$
  select public.grid_anexar_com_vista(p_combate, p_esperado, p_autor, p_intencao,
    jsonb_build_array(jsonb_build_object('v', 1, 'seq', p_esperado + 1, 'tipo', 'colocada')),
    'BAUG', '1111111111111111', false, p_lote, p_vista, p_hv)
$$;

-- Quantas mensagens o canal dos jogadores deste combate recebeu (como dono).
create or replace function t.mensagens(p_combate uuid) returns bigint language sql as $$
  select count(*) from realtime.messages
   where topic = 'combate:' || p_combate::text || ':jogadores'
$$;

-- O usuário (nulo: sem sessão) consegue ouvir este tópico? Como `authenticated`, com
-- o tópico em que o cliente entrou, e a política de `realtime.messages` decide.
create or replace function t.ouve(usuario uuid, topico text) returns boolean
language plpgsql as $$
declare r boolean;
begin
  perform set_config('request.jwt.claims',
    case when usuario is null then ''
         else json_build_object('sub', usuario, 'role', 'authenticated')::text end, true);
  perform set_config('realtime.topic', coalesce(topico, ''), true);
  set local role authenticated;
  select exists (select 1 from realtime.messages) into r;
  reset role;
  return r;
end $$;

-- ---------------------------------------------------------------- dados
\set mestre   '''aaaaaaaa-1111-0000-0000-000000000001'''
\set jogador  '''aaaaaaaa-1111-0000-0000-000000000002'''
\set tv       '''aaaaaaaa-1111-0000-0000-000000000003'''
\set outro    '''aaaaaaaa-1111-0000-0000-000000000004'''
\set jogadorb '''aaaaaaaa-1111-0000-0000-000000000005'''
\set fora     '''aaaaaaaa-1111-0000-0000-000000000006'''
\set mestre2  '''aaaaaaaa-1111-0000-0000-000000000007'''
\set mesaa    '''bbbbbbbb-1111-0000-0000-00000000000a'''
\set mesab    '''bbbbbbbb-1111-0000-0000-00000000000b'''
\set mapaa    '''cccccccc-1111-0000-0000-00000000000a'''
\set mapab    '''cccccccc-1111-0000-0000-00000000000b'''

reset role;
select t.jwt(null);

insert into auth.users (id) values (:mestre), (:jogador), (:tv), (:outro), (:jogadorb), (:fora), (:mestre2);
insert into public.mesas (id, nome, mestre_id) values
  (:mesaa, 'Mesa A', :mestre), (:mesab, 'Mesa B', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesaa, :mestre, 'mestre'), (:mesaa, :jogador, 'jogador'), (:mesaa, :tv, 'jogador'),
  (:mesaa, :mestre2, 'mestre'),
  (:mesab, :outro, 'mestre'), (:mesab, :jogadorb, 'jogador');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapaa, :mesaa, 'Sala A', '{"v":1}', :mestre), (:mapab, :mesab, 'Sala B', '{"v":1}', :outro);

-- Combates com id fixo (como dono): C1 a C5 na mesa A, CB na mesa B. O gatilho dá a chave e a linha da vista.
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
select ('dddddddd-1111-0000-0000-00000000000' || n)::uuid, :mesaa, :mapaa, 'pgr', :mestre,
       0, '\x010203', '0123456789abcdef'
  from generate_series(1, 5) n;
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
values ('dddddddd-1111-0000-0000-00000000000b', :mesab, :mapab, 'pgr', :outro, 0, '\x010203', '0123456789abcdef');

-- ------------------------------------------------------------- a chave
select t.ok((select count(*) from public.grid_chave) = 6
  and (select count(*) from public.grid_chave where octet_length(chave) = 16) = 6,
  'todo combate nasce com uma chave de 16 bytes');
select t.ok((select count(*) from public.grid_vista where audiencia = 'jogadores'
              and aseq = 0 and nseq = 0 and vista is null and hash_visao is null) = 6,
  'e com a linha da vista vazia (aseq 0, sem vista)');
select t.ok((select count(distinct chave) from public.grid_chave) = 6, 'as chaves são diferentes');

-- Muitas chaves, para pegar a fonte fraca: 200 combates, nenhuma repetida, e os
-- bytes variam (não é contador nem constante). Passa do teto por mesa, que se desliga aqui.
alter table public.grid_combate disable trigger grid_combate_teto;
insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
select :mesaa, :mapaa, 'pgr', :mestre, 0, '\x010203', '0123456789abcdef' from generate_series(1, 200);
alter table public.grid_combate enable trigger grid_combate_teto;
select t.ok((select count(distinct chave) from public.grid_chave) = 206, '200 chaves novas, todas diferentes');
select t.ok((select bool_and(d > 100) and count(*) = 16
               from (select count(distinct substr(chave, p, 1)) as d
                       from public.grid_chave, generate_series(1, 16) p group by p) x),
  'cada um dos 16 bytes varia (o sorteio é de verdade, nos 128 bits)');
delete from public.grid_combate where id not in (
  select ('dddddddd-1111-0000-0000-00000000000' || n)::uuid from generate_series(1, 5) n
  union all select 'dddddddd-1111-0000-0000-00000000000b');
select t.ok((select count(*) from public.grid_chave) = 6 and (select count(*) from public.grid_vista) = 6,
  'apagar o combate leva a chave e a vista');

-- Ninguém além do dono do banco toca na tabela da chave, nem service_role.
\set c1 '''dddddddd-1111-0000-0000-000000000001'''
select encode(chave, 'hex') as k1 from public.grid_chave where combate_id = :c1 \gset
select t.ok(length(:'k1') = 32 and :'k1' ~ '^[0-9a-f]{32}$', 'a chave em hexadecimal tem 32 dígitos minúsculos');

set role authenticated; select t.jwt(:mestre);
select t.erro($$select * from public.grid_chave$$, '42501');
select t.erro($$select chave from public.grid_chave$$, '42501');
select t.erro($$update public.grid_chave set chave = '\x00112233445566778899aabbccddeeff'$$, '42501');
select t.erro($$insert into public.grid_chave values (gen_random_uuid(), '\x00112233445566778899aabbccddeeff')$$, '42501');
select t.erro($$delete from public.grid_chave$$, '42501');
select t.erro($$select * from public.grid_vista$$, '42501');
select t.erro($$select * from public.grid_lote$$, '42501');
reset role; set role anon; select t.jwt(null);
select t.erro($$select * from public.grid_chave$$, '42501');
select t.erro($$select * from public.grid_vista$$, '42501');
select t.erro($$select * from public.grid_lote$$, '42501');
reset role; set role service_role;
select t.erro($$select * from public.grid_chave$$, '42501');
select t.erro($$select chave from public.grid_chave$$, '42501');
select t.erro($$update public.grid_chave set chave = '\x00112233445566778899aabbccddeeff'$$, '42501');
select t.erro($$delete from public.grid_chave$$, '42501');
reset role;

-- A chave não aparece em nenhuma função que já existia (como a chave de um
-- combate tem 128 bits, ela não aparece por acaso).
set role authenticated; select t.jwt(:mestre);
select t.ok(public.grid_visao_atual('dddddddd-1111-0000-0000-000000000001')::text not like '%' || :'k1' || '%',
  'grid_visao_atual não traz a chave');
select t.ok(public.grid_eventos_desde('dddddddd-1111-0000-0000-000000000001', 0)::text not like '%' || :'k1' || '%',
  'grid_eventos_desde não traz a chave');
reset role;
set role service_role;
select t.ok(public.grid_carregar('dddddddd-1111-0000-0000-000000000001', :mestre)::text not like '%' || :'k1' || '%',
  'grid_carregar não traz a chave');
reset role;

-- ---------------------------------------------------- grid_carregar_vista
set role authenticated; select t.jwt(:mestre);
select t.erro($$select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', 'aaaaaaaa-1111-0000-0000-000000000001')$$, '42501');
reset role; set role anon;
select t.erro($$select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', 'aaaaaaaa-1111-0000-0000-000000000001')$$, '42501');
reset role; set role service_role;
select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :mestre) as cv \gset
select t.ok((:'cv'::jsonb)->>'chave' = :'k1', 'o servidor recebe a chave do combate em hexadecimal');
select t.ok((:'cv'::jsonb)->'vista' = 'null'::jsonb and (:'cv'::jsonb)->>'aseq' = '0', 'sem vista ainda: nula, aseq 0');
select t.ok((:'cv'::jsonb) ? 'instantaneo' and (:'cv'::jsonb) ? 'mapa' and (:'cv'::jsonb)->>'papel' = 'mestre',
  'e traz o que o grid_carregar traz');
-- Quem não é o Mestre do combate recebe nulo, como no grid_carregar.
select t.ok(public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :jogador) is null
  and public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :mestre2) is null
  and public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :outro) is null
  and public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :fora) is null
  and public.grid_carregar_vista('dddddddd-1111-0000-0000-0000000000ff', :mestre) is null,
  'jogador, outro Mestre da mesa, Mestre de outra mesa, de fora e combate que não existe: nulo');
reset role;

-- Só o servidor grava: o jogador, o Mestre (como usuário) e anon não chamam grid_anexar_com_vista.
set role authenticated; select t.jwt(:mestre);
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 0, t.uid(900), '"z"', '{"v":7}', '7777777777777777')$$, '42501');
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 0,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-000000000901',
  '[{"v":1,"seq":1,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false, null, null, null)$$, '42501');
select t.jwt(:jogador);
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 0,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-000000000902',
  '[{"v":1,"seq":1,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false, '"z"', '{"v":7}', '7777777777777777')$$, '42501');
reset role; set role anon; select t.jwt(null);
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 0,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-000000000903',
  '[{"v":1,"seq":1,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false, '"z"', '{"v":7}', '7777777777777777')$$, '42501');
reset role;
select t.ok((select seq from public.grid_combate where id = 'dddddddd-1111-0000-0000-000000000001') = 0
  and (select count(*) from public.grid_evento where combate_id = 'dddddddd-1111-0000-0000-000000000001') = 0
  and t.mensagens('dddddddd-1111-0000-0000-000000000001') = 0, 'as chamadas recusadas não gravaram nada');

-- ------------------------------------------------------------- a gravação
-- Os textos da vista e do lote vão com espaço e acento de propósito: o banco
-- guarda os bytes do motor, e o `jsonb` os mudaria.
\set vista1 '''{"v":1, "audiencia":"jogadores","tick":0,"pecas":[],"portas":[],"marcas":[]}'''
\set lote1  '''{"v":1,"tipo":"vista","audiencia":"jogadores","vista":{"v":1,  "x":"é"}}'''

set role service_role;
-- a. lote nulo: o evento entra, a vista não muda, nenhuma mensagem.
select t.ok((t.anexa('dddddddd-1111-0000-0000-000000000001', 0, t.uid(1), null, null, null)->>'ok')::boolean,
  'lote nulo: o evento entra');
reset role;
select t.ok((select seq from public.grid_combate where id = :c1) = 1, 'o seq andou');
select t.ok((select aseq = 0 and vista is null and hash_visao is null from public.grid_vista where combate_id = :c1),
  'lote nulo: a vista e o aseq ficam');
select t.ok((select count(*) from public.grid_lote where combate_id = :c1) = 0 and t.mensagens(:c1) = 0,
  'lote nulo: nenhum lote gravado e nenhuma mensagem');

-- b. o primeiro lote.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 1, t.uid(2), :lote1, :vista1, 'aaaaaaaaaaaaaaaa') as r2 \gset
reset role;
select t.ok((:'r2'::jsonb->>'ok')::boolean and (:'r2'::jsonb->>'aseq') = '1' and (:'r2'::jsonb->>'nseq') = '0'
  and (:'r2'::jsonb->>'seq') = '2', 'lote: o aseq anda para 1');
select t.ok((select vista = :vista1 and hash_visao = 'aaaaaaaaaaaaaaaa' and aseq = 1
               from public.grid_vista where combate_id = :c1),
  'a vista guardada é a que o motor mandou, byte a byte');
select t.ok((select count(*) = 1 and min(lote) = :lote1 from public.grid_lote where combate_id = :c1),
  'o lote guardado é o do motor, byte a byte');
select t.ok(t.mensagens(:c1) = 1, 'uma mensagem no canal dos jogadores');
select t.ok((select payload->>'a' = '1' and payload->>'h' = 'aaaaaaaaaaaaaaaa' and payload->>'n' = '0'
                and jsonb_typeof(payload->'l') = 'string' and payload->>'l' = :lote1
                and event = 'lote' and private is true and extension = 'broadcast'
                and topic = 'combate:dddddddd-1111-0000-0000-000000000001:jogadores'
                and payload->>'id' = id::text
                and (select count(*) from jsonb_object_keys(payload)) = 5
               from realtime.messages where topic like '%000000000001:jogadores'),
  'a mensagem leva aseq, hash, nseq, o lote como cadeia e o id do Realtime, no tópico privado dos jogadores');

-- c. lote nulo depois de um lote: a vista fica igual, byte a byte; nada sai.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 2, t.uid(3), null, null, null) as r3 \gset
reset role;
select t.ok((:'r3'::jsonb->>'ok')::boolean and not (:'r3'::jsonb ? 'aseq'), 'lote nulo: sem aseq na resposta');
select t.ok((select vista = :vista1 and hash_visao = 'aaaaaaaaaaaaaaaa' and aseq = 1
               from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 1 and t.mensagens(:c1) = 1
  and (select seq from public.grid_combate where id = :c1) = 3,
  'lote nulo depois de um lote: a vista, o aseq, os lotes e as mensagens ficam; só o seq anda');

-- d. o teto da mensagem: 131072 bytes ainda levam o lote; 131073 vão sem ele.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 3, t.uid(4),
  '"' || repeat('b', 131070) || '"', '{"v":1}', 'bbbbbbbbbbbbbbbb') as r4 \gset
select t.anexa('dddddddd-1111-0000-0000-000000000001', 4, t.uid(5),
  '"' || repeat('c', 131071) || '"', '{"v":2}', 'cccccccccccccccc') as r5 \gset
select t.anexa('dddddddd-1111-0000-0000-000000000001', 5, t.uid(6),
  '"' || repeat('d', 300000) || '"', '{"v":3}', 'dddddddddddddddd') as r6 \gset
reset role;
select t.ok((select payload ? 'l' from realtime.messages where payload->>'a' = '2' and topic like '%000000000001:jogadores'),
  'lote de 131072 bytes: vai na mensagem');
select t.ok((select not payload ? 'l' and payload->>'h' = 'cccccccccccccccc'
               from realtime.messages where payload->>'a' = '3' and topic like '%000000000001:jogadores'),
  'lote de 131073 bytes: a mensagem vai sem o lote, com aseq e hash');
select t.ok((select not payload ? 'l' from realtime.messages where payload->>'a' = '4' and topic like '%000000000001:jogadores'),
  'lote de 300000 bytes: sem o lote na mensagem');
select t.ok((select aseq = 4 from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 4,
  'o lote grande fica na tabela, e o aseq anda');
-- O lote com acento: 131072 bytes contam em OCTETOS, não em letras.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 6, t.uid(7),
  '"' || repeat('é', 65536) || '"', '{"v":4}', 'eeeeeeeeeeeeeeee') as r7 \gset
reset role;
select t.ok((select not payload ? 'l' from realtime.messages where payload->>'a' = '5' and topic like '%000000000001:jogadores'),
  'o teto da mensagem conta bytes: 65536 letras de 2 bytes passam de 131072');

-- e. a repetição pela rede: nada de novo.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(2), :lote1, :vista1, 'aaaaaaaaaaaaaaaa') as rr \gset
reset role;
select t.ok((:'rr'::jsonb->>'repetida')::boolean and not (:'rr'::jsonb ? 'aseq'), 'a repetição volta como repetida');
select t.ok((select aseq = 5 from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 5
  and t.mensagens(:c1) = 5 and (select seq from public.grid_combate where id = :c1) = 7,
  'a repetição não anda o aseq, não grava lote e não manda mensagem');
-- O carregar da repetição não leva a chave nem a vista (a função responde sem motor); o de uma intenção nova leva.
set role service_role;
select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :mestre, t.uid(2)) as cvr \gset
select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000001', :mestre, t.uid(3000)) as cvn \gset
reset role;
select t.ok((:'cvr'::jsonb->'repetida') <> 'null'::jsonb and (:'cvr'::jsonb->'chave') = 'null'::jsonb
  and (:'cvr'::jsonb->'vista') = 'null'::jsonb and :'cvr' not like '%' || :'k1' || '%',
  'a repetição volta sem a chave e sem a vista');
select t.ok((:'cvn'::jsonb->'repetida') = 'null'::jsonb and (:'cvn'::jsonb->>'chave') = :'k1'
  and (:'cvn'::jsonb->>'vista') = '{"v":4}' and (:'cvn'::jsonb->>'aseq') = '5',
  'a intenção nova recebe a chave, a vista guardada e o aseq');

-- f. o conflito: o seq esperado velho, nada muda.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 0, t.uid(50), '"x"', '{"v":9}', '9999999999999999') as rc \gset
reset role;
select t.ok((:'rc'::jsonb->>'conflito')::boolean, 'seq velho: conflito');
select t.ok((select aseq = 5 and vista = '{"v":4}' from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 5 and t.mensagens(:c1) = 5,
  'o conflito não toca na vista, nos lotes nem no canal');

-- g. a transação desfeita não deixa nada: nem a vista, nem o lote, nem a mensagem.
set role service_role;
begin;
select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(60), '"y"', '{"v":8}', '8888888888888888');
select t.ok((select aseq from public.grid_vista where combate_id = 'dddddddd-1111-0000-0000-000000000001') = 6,
  'dentro da transação o aseq andou');
rollback;
reset role;
select t.ok((select aseq = 5 from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 5
  and t.mensagens(:c1) = 5 and (select seq from public.grid_combate where id = :c1) = 7,
  'desfeita a transação: o aseq, o lote, a mensagem e o seq voltam');

-- Erro no meio (um `desfeito` torto no lote de eventos): tudo desfaz, também a
-- mensagem, porque o erro vem de dentro de grid_anexar_eventos, antes da vista,
-- e a vista vem antes do envio.
set role service_role;
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 7,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-0000000000a1',
  '[{"v":1,"seq":8,"tipo":"desfeito","evento":99}]'::jsonb, 'BAUG', '1111111111111111', false,
  '"z"', '{"v":7}', '7777777777777777')$$, '22023');
-- Um erro DEPOIS de a vista andar (o hash da vista torto, que o CHECK recusa): o evento
-- que entrou antes volta junto.
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 7,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-0000000000a2',
  '[{"v":1,"seq":8,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false,
  '"z"', '{"v":7}', 'ZZZZ')$$, '23514');
-- O lote de mais de 8 MiB.
select t.erro(format($f$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 7,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-0000000000a3',
  '[{"v":1,"seq":8,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false,
  %L, '{"v":7}', '7777777777777777')$f$, '"' || repeat('x', 8388608) || '"'), '23514');
-- Um byte de vista só.
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 7,
  'aaaaaaaa-1111-0000-0000-000000000001', 'f1000000-0000-0000-0000-0000000000a4',
  '[{"v":1,"seq":8,"tipo":"colocada"}]'::jsonb, 'BAUG', '1111111111111111', false,
  '"z"', '7', '7777777777777777')$$, '23514');
-- Lote, vista e hash andam juntos: qualquer mistura de nulo e não nulo é recusada.
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(70), '"z"', null, '7777777777777777')$$, '22023');
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(71), '"z"', '{"v":7}', null)$$, '22023');
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(72), null, '{"v":7}', '7777777777777777')$$, '22023');
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(73), null, null, '7777777777777777')$$, '22023');
-- Quem grava é o Mestre do combate: o jogador e o outro Mestre da mesa não.
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(74), '"z"', '{"v":7}', '7777777777777777',
  'aaaaaaaa-1111-0000-0000-000000000002')$$, '42501');
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000001', 7, t.uid(75), '"z"', '{"v":7}', '7777777777777777',
  'aaaaaaaa-1111-0000-0000-000000000007')$$, '42501');
-- Combate que não existe.
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-0000000000ff', 0, t.uid(76), '"z"', '{"v":7}', '7777777777777777')$$, 'P0002');
-- Argumento nulo.
select t.erro($$select public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000001', 7,
  'aaaaaaaa-1111-0000-0000-000000000001', null, '[{"v":1,"seq":8,"tipo":"colocada"}]'::jsonb,
  'BAUG', '1111111111111111', false, '"z"', '{"v":7}', '7777777777777777')$$, '22004');
reset role;
select t.ok((select aseq = 5 and vista = '{"v":4}' and hash_visao = 'eeeeeeeeeeeeeeee' from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 5
  and t.mensagens(:c1) = 5 and (select seq from public.grid_combate where id = :c1) = 7
  and (select count(*) from public.grid_evento where combate_id = :c1) = 7,
  'nenhuma recusa deixou evento, vista, lote ou mensagem');

-- O combate sem o gatilho de grid_vista (linha apagada à mão): erro claro, nada grava.
delete from public.grid_vista where combate_id = 'dddddddd-1111-0000-0000-000000000005';
set role service_role;
select t.erro($$select t.anexa('dddddddd-1111-0000-0000-000000000005', 0, t.uid(80), '"z"', '{"v":7}', '7777777777777777')$$, 'XX000');
select t.erro($$select public.grid_carregar_vista('dddddddd-1111-0000-0000-000000000005', 'aaaaaaaa-1111-0000-0000-000000000001')$$, 'XX000');
reset role;
select t.ok((select count(*) from public.grid_evento where combate_id = 'dddddddd-1111-0000-0000-000000000005') = 0,
  'sem a linha da vista, o evento também não entra');

-- ------------------------------------------------------------- a poda
-- C3: 300 lotes; ficam os 256 mais novos.
set role service_role;
do $$
begin
  for i in 1..300 loop
    perform public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000003', i - 1,
      'aaaaaaaa-1111-0000-0000-000000000001', ('f2000000-0000-0000-0000-' || lpad(i::text, 12, '0'))::uuid,
      jsonb_build_array(jsonb_build_object('v', 1, 'seq', i, 'tipo', 'colocada')),
      'BAUG', '1111111111111111', false, '{"i":' || i || '}', '{"v":1,"n":' || i || '}', '0123456789abcdef');
  end loop;
end $$;
reset role;
\set c3 '''dddddddd-1111-0000-0000-000000000003'''
select t.ok((select count(*) = 256 and min(aseq) = 45 and max(aseq) = 300 from public.grid_lote where combate_id = :c3),
  'a poda guarda os 256 lotes mais novos');
select t.ok((select aseq = 300 and vista = '{"v":1,"n":300}' from public.grid_vista where combate_id = :c3),
  'e a vista é a do último');
select t.ok(t.mensagens(:c3) = 300
  and (select count(distinct (payload->>'a')::int) = 300 and min((payload->>'a')::int) = 1 and max((payload->>'a')::int) = 300
         from realtime.messages where topic = 'combate:dddddddd-1111-0000-0000-000000000003:jogadores'),
  'trezentas mensagens, com aseq de 1 a 300 sem buraco nem repetição');

-- ------------------------------------------------------------- a leitura
-- Quem pode: os membros da mesa do combate. Todos os outros recebem o MESMO erro
-- do combate que não existe.
set role authenticated; select t.jwt(:mestre);
select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001') as vj_mestre \gset
select t.jwt(:jogador);
select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001') as vj_jogador \gset
select t.jwt(:tv);
select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001') as vj_tv \gset
select t.jwt(:mestre2);
select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001') as vj_mestre2 \gset
reset role;
select t.ok(:'vj_jogador'::jsonb = :'vj_mestre'::jsonb and :'vj_tv'::jsonb = :'vj_mestre'::jsonb
  and :'vj_mestre2'::jsonb = :'vj_mestre'::jsonb, 'a TV, o jogador e os Mestres da mesa recebem a mesma vista');
select t.ok((:'vj_jogador'::jsonb->>'aseq') = '5' and (:'vj_jogador'::jsonb->>'vista') = '{"v":4}'
  and (:'vj_jogador'::jsonb->>'hash_visao') = 'eeeeeeeeeeeeeeee' and (:'vj_jogador'::jsonb->>'nseq') = '0'
  and (:'vj_jogador'::jsonb->'aparencias') = '[]'::jsonb
  and (:'vj_jogador'::jsonb->>'combate') = 'dddddddd-1111-0000-0000-000000000001',
  'a vista de agora: aseq, texto, hash, nseq e aparências');
select t.ok(:'vj_jogador' not like '%' || :'k1' || '%', 'a vista do jogador não traz a chave');
select t.ok(not (:'vj_jogador'::jsonb ? 'chave') and not (:'vj_jogador'::jsonb ? 'seq')
  and not (:'vj_jogador'::jsonb ? 'hash'), 'nem a chave, nem o seq, nem o hash do estado inteiro');

-- O erro é o mesmo: combate que não existe, de outra mesa, e quem não é membro.
select t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-0000000000ff')$$) as erro_fantasma \gset
select t.ok(:'erro_fantasma' = 'P0002: combate_inexistente', 'o erro do combate que não existe');
select t.jwt(:outro); set role authenticated;
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o Mestre de outra mesa recebe o erro do combate que não existe');
select t.ok(t.mensagem($$select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0)$$) = :'erro_fantasma',
  'e também nos lotes');
select t.jwt(:jogadorb);
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o jogador de outra mesa recebe o mesmo erro');
select t.ok(t.mensagem($$select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0)$$) = :'erro_fantasma', 'e nos lotes');
select t.jwt(:fora);
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'quem é de fora recebe o mesmo erro');
select t.ok(t.mensagem($$select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0)$$) = :'erro_fantasma', 'e nos lotes');
select t.jwt(null);
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'sem sessão: o mesmo erro');
select t.ok(t.mensagem($$select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0)$$) = :'erro_fantasma', 'e nos lotes');
-- O Mestre de outra mesa lê a vista do combate DELE, não a do combate de A.
select t.jwt(:outro);
select t.ok((public.grid_visao_jogador('dddddddd-1111-0000-0000-00000000000b')->>'aseq') = '0',
  'o Mestre da mesa B lê o combate da mesa B');
reset role; set role anon; select t.jwt(null);
select t.erro($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$, '42501');
select t.erro($$select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0)$$, '42501');
reset role;

-- Quem deixa a mesa perde a leitura na hora (as funções conferem a cada chamada).
delete from public.mesa_membros where mesa_id = :mesaa and user_id = :jogador;
set role authenticated; select t.jwt(:jogador);
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o jogador tirado da mesa não lê mais');
reset role;
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesaa, :jogador, 'jogador');
delete from public.mesa_membros where mesa_id = :mesaa and user_id = :mestre;
set role authenticated; select t.jwt(:mestre);
select t.ok(t.mensagem($$select public.grid_visao_jogador('dddddddd-1111-0000-0000-000000000001')$$) = :'erro_fantasma',
  'o Mestre que deixou de ser membro não lê');
reset role;
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesaa, :mestre, 'mestre');

-- Os lotes de C1 (aseq 1 a 5), com os bytes do motor.
set role authenticated; select t.jwt(:jogador);
select public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0) as ld \gset
reset role;
select t.ok((:'ld'::jsonb->>'aseq') = '5' and (:'ld'::jsonb->>'ate') = '5' and not (:'ld'::jsonb->>'mais')::boolean
  and not (:'ld'::jsonb->>'recomecar')::boolean and jsonb_array_length(:'ld'::jsonb->'lotes') = 5
  and (:'ld'::jsonb->'aparencias') = '[]'::jsonb, 'os cinco lotes, sem mais, sem recomeçar');
select t.ok((:'ld'::jsonb->'lotes'->0->>'lote') = :lote1 and (:'ld'::jsonb->'lotes'->0->>'aseq') = '1'
  and (:'ld'::jsonb->'lotes'->0->>'hash_visao') = 'aaaaaaaaaaaaaaaa'
  and (:'ld'::jsonb->'lotes'->4->>'aseq') = '5'
  and jsonb_typeof(:'ld'::jsonb->'lotes'->0->'lote') = 'string',
  'o lote volta como cadeia, com os bytes do motor');
select t.ok(not (:'ld'::jsonb->'lotes'->0 ? 'seq') and not (:'ld'::jsonb->'lotes'->0 ? 'criado_em')
  and (select count(*) from jsonb_object_keys(:'ld'::jsonb->'lotes'->0)) = 3,
  'o lote não traz o seq do motor nem a hora');
select t.ok(:'ld' not like '%' || :'k1' || '%', 'os lotes não trazem a chave');
-- A partir de um aseq do meio, e o nseq: sem aparências quando o chamador está em dia.
set role authenticated; select t.jwt(:tv);
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 3)->'lotes') = 2
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 5)->>'ate') = '5'
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 5)->'lotes') = 0
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, 0)->'aparencias') = 'null'::jsonb
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, null)->'aparencias') = '[]'::jsonb,
  'a partir do meio; em dia, vazio; nseq em dia não manda as aparências, e sem nseq manda');
select t.ok((public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 9)->>'recomecar')::boolean
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', -1)->>'recomecar')::boolean,
  'à frente do servidor, ou negativo: recomeçar pela vista inteira');
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, null, 2)->'lotes') = 2
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, null, 2)->>'mais')::boolean
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, null, 0)->'lotes') = 1
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000001', 0, null, null)->'lotes') = 5,
  'o limite: 2 lotes com mais, 0 vira 1, nulo vale 200');

-- C3 (aseq 45 a 300 guardados).
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44, null, 100000)->'lotes') = 200
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44, null, 201)->'lotes') = 200,
  'no máximo 200 lotes por resposta, qualquer que seja o limite pedido');
select t.ok((public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 0)->>'recomecar')::boolean
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 43)->>'recomecar')::boolean
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 0)->'lotes') = 0,
  'podado: quem está antes do que a tabela guarda recomeça pela vista inteira');
select t.ok(not (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44)->>'recomecar')::boolean
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44)->'lotes') = 200
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44)->>'ate') = '244'
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 44)->>'mais')::boolean,
  'o primeiro aseq guardado ainda serve: 200 lotes por resposta, com mais');
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 244)->'lotes') = 56
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 244)->>'ate') = '300'
  and not (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000003', 244)->>'mais')::boolean,
  'a página seguinte pega o resto, sem mais');
reset role;

-- O corte de 8 MiB por resposta: C4 com dez lotes de 900 KB. Cabem nove.
set role service_role;
do $$
begin
  for i in 1..10 loop
    perform public.grid_anexar_com_vista('dddddddd-1111-0000-0000-000000000004', i - 1,
      'aaaaaaaa-1111-0000-0000-000000000001', ('f3000000-0000-0000-0000-' || lpad(i::text, 12, '0'))::uuid,
      jsonb_build_array(jsonb_build_object('v', 1, 'seq', i, 'tipo', 'colocada')),
      'BAUG', '1111111111111111', false, '"' || repeat('x', 899998) || '"', '{"v":1}', '0123456789abcdef');
  end loop;
end $$;
reset role;
set role authenticated; select t.jwt(:jogador);
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000004', 0)->'lotes') = 9
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000004', 0)->>'ate') = '9'
  and (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000004', 0)->>'mais')::boolean
  and jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000004', 9)->'lotes') = 1
  and not (public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000004', 9)->>'mais')::boolean,
  'a resposta para em 8 MiB (nove lotes) e a página seguinte pega o décimo');
reset role;
-- Um lote de exatamente 8 MiB (o teto) é entregue sozinho.
set role service_role;
select t.anexa('dddddddd-1111-0000-0000-000000000002', 0, t.uid(90),
  '"' || repeat('x', 8388606) || '"', '{"v":1}', '0123456789abcdef') as r8 \gset
reset role;
set role authenticated; select t.jwt(:jogador);
select t.ok(jsonb_array_length(public.grid_lotes_desde('dddddddd-1111-0000-0000-000000000002', 0)->'lotes') = 1,
  'o lote de 8 MiB cabe numa resposta');
reset role;

-- ------------------------------------------------------ a política do canal
\set topa '''combate:dddddddd-1111-0000-0000-000000000001:jogadores'''
select t.ok(t.ouve(:mestre, :topa), 'o Mestre da mesa ouve o tópico dos jogadores');
select t.ok(t.ouve(:jogador, :topa), 'o jogador da mesa ouve');
select t.ok(t.ouve(:tv, :topa), 'a TV (conta de jogador) ouve');
select t.ok(t.ouve(:mestre2, :topa), 'o outro Mestre da mesa ouve');
select t.ok(not t.ouve(:outro, :topa), 'o Mestre de outra mesa não ouve');
select t.ok(not t.ouve(:jogadorb, :topa), 'o jogador de outra mesa não ouve');
select t.ok(not t.ouve(:fora, :topa), 'quem é de fora não ouve');
select t.ok(not t.ouve(null, :topa), 'sem sessão não ouve');
select t.ok(t.ouve(:outro, 'combate:dddddddd-1111-0000-0000-00000000000b:jogadores'), 'o Mestre da mesa B ouve o combate dela');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-00000000000b:jogadores'),
  'o Mestre da mesa A não ouve o combate da mesa B');

-- Tudo o que não é o nosso padrão dá falso, sem exceção (uma exceção derrubaria a leitura de todo canal).
select t.ok(not t.ouve(:jogador, 'combate:dddddddd-1111-0000-0000-000000000001:mestre'), 'o tópico do Mestre não é aberto por esta política');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-000000000001:j:aaaaaaaa-1111-0000-0000-000000000002'),
  'o tópico por jogador está reservado');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-000000000001:tv'), 'o tópico da TV não existe');
select t.ok(not t.ouve(:mestre, upper('combate:dddddddd-1111-0000-0000-000000000001:jogadores')), 'maiúsculas não passam');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-000000000001:jogadores' || E'\n'), 'quebra de linha no fim não passa');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-000000000001:jogadores '), 'espaço no fim não passa');
select t.ok(not t.ouve(:mestre, ' combate:dddddddd-1111-0000-0000-000000000001:jogadores'), 'espaço no começo não passa');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-000000000001:jogadores:x'), 'sufixo não passa');
select t.ok(not t.ouve(:mestre, 'xcombate:dddddddd-1111-0000-0000-000000000001:jogadores'), 'prefixo não passa');
select t.ok(not t.ouve(:mestre, 'combate:zzzzzzzz-1111-0000-0000-000000000001:jogadores'), 'uuid torto não passa, sem exceção');
select t.ok(not t.ouve(:mestre, 'combate:dddddddd-1111-0000-0000-00000000ffff:jogadores'), 'combate que não existe não passa');
select t.ok(not t.ouve(:mestre, 'combate::jogadores') and not t.ouve(:mestre, 'combate:jogadores')
  and not t.ouve(:mestre, 'combate:') and not t.ouve(:mestre, ''), 'textos tortos não passam');
select t.ok(not t.ouve(:mestre, null), 'tópico nulo não passa');
select t.ok(not t.ouve(:mestre, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a'), 'o canal `mesa:` do site não é aberto por esta política');
select t.ok(not t.ouve(:mestre, 'realtime:combate:dddddddd-1111-0000-0000-000000000001:jogadores'),
  'o nome do canal do protocolo (com `realtime:` na frente) não é o tópico');

-- A função da política, direto: falso e nunca erro.
set role authenticated; select t.jwt(:mestre);
select t.ok(not public.grid_ouve_topico(null) and not public.grid_ouve_topico('lixo')
  and public.grid_ouve_topico('combate:dddddddd-1111-0000-0000-000000000001:jogadores'),
  'grid_ouve_topico: falso para lixo e nulo, verdadeiro para o tópico do membro');
select t.erro($$select public.grid_membro_do_combate('dddddddd-1111-0000-0000-000000000001')$$, '42501');
reset role; set role anon;
select t.erro($$select public.grid_ouve_topico('combate:dddddddd-1111-0000-0000-000000000001:jogadores')$$, '42501');
reset role;

-- Só `for select`: ninguém envia em `combate:`.
select t.ok((select count(*) from pg_policies where schemaname = 'realtime' and tablename = 'messages'
              and policyname like 'grid\_%' escape '\' and policyname <> 'grid_ouvir_combate_mestre') = 1
  and (select cmd from pg_policies where schemaname = 'realtime' and tablename = 'messages'
        and policyname = 'grid_ouvir_combate_jogadores') = 'SELECT',
  'uma política do Grid em realtime.messages, só de leitura');
set role authenticated; select t.jwt(:mestre);
select set_config('realtime.topic', 'combate:dddddddd-1111-0000-0000-000000000001:jogadores', false);
select t.erro($$insert into realtime.messages (topic, extension, payload) values
  ('combate:dddddddd-1111-0000-0000-000000000001:jogadores', 'broadcast', '{"a":99}')$$, '42501');
reset role;

-- A política não muda nada para os canais do site. Uma política do site (o rascunho
-- da migração 20 do rpg-system, com a conferência de membro pelo banco), e a nossa
-- ao lado: o resultado dela é o mesmo com a nossa e sem a nossa.
create or replace function t.eh_membro(m uuid) returns boolean
language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.mesa_membros x where x.mesa_id = m and x.user_id = auth.uid())
$$;
grant execute on function t.eh_membro(uuid) to authenticated;
select t.ok(not t.ouve(:mestre, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a'),
  'sem política do site, o canal `mesa:` fica fechado também com a nossa');
begin;
create policy site_ouvir_o_canal_da_mesa on realtime.messages for select to authenticated
  using (realtime.messages.extension = 'broadcast'
         and case when (select realtime.topic()) like 'mesa:%'
                  then t.eh_membro(substring((select realtime.topic()) from 6)::uuid)
                  else false end);
select t.ok(t.ouve(:mestre, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and t.ouve(:jogador, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and not t.ouve(:outro, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and not t.ouve(:fora, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a'),
  'com a política do site e a nossa: o canal da mesa é dos membros');
select t.ok(t.ouve(:mestre, :topa) and not t.ouve(:outro, :topa), 'e o nosso tópico segue sendo dos membros');
drop policy grid_ouvir_combate_jogadores on realtime.messages;
select t.ok(t.ouve(:mestre, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and t.ouve(:jogador, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and not t.ouve(:outro, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a')
  and not t.ouve(:fora, 'mesa:bbbbbbbb-1111-0000-0000-00000000000a'),
  'sem a nossa, o canal da mesa dá exatamente o mesmo resultado: a nossa não muda o site');
select t.ok(not t.ouve(:mestre, :topa) and not t.ouve(:jogador, :topa),
  'e sem a nossa o nosso tópico fecha: é ela que o abre');
rollback;
select t.ok(t.ouve(:mestre, :topa), 'a política do Grid voltou depois do rollback');

-- ---------------------------------- o gatilho e a migração de novo (backfill)
select encode(chave, 'hex') as k1_antes from public.grid_chave where combate_id = :c1 \gset
-- Um combate "antigo": sem a chave e sem a linha da vista (como os que já existiam antes da migração).
delete from public.grid_vista where combate_id = 'dddddddd-1111-0000-0000-000000000005';
delete from public.grid_chave where combate_id = 'dddddddd-1111-0000-0000-000000000005';
-- Os pontos de extensão já trocados (pela migração do nome e da arte) sobrevivem a rodar esta de novo.
create or replace function public.grid_aparencias_atuais(p_combate uuid, p_audiencia text)
returns jsonb language sql stable security definer set search_path = '' as $$ select '[{"x":1}]'::jsonb $$;
create or replace function public.grid_atualizar_aparencias(p_combate uuid, p_audiencia text, p_vista text)
returns boolean language sql security definer set search_path = '' as $$ select true $$;
\i :vista
select t.ok(public.grid_aparencias_atuais('dddddddd-1111-0000-0000-000000000001', 'jogadores') = '[{"x":1}]'::jsonb,
  'rodar a migração de novo não desfaz o ponto de extensão que lê as aparências');
select t.ok(public.grid_atualizar_aparencias('dddddddd-1111-0000-0000-000000000001', 'jogadores', '{"v":1}'),
  'nem o que as atualiza');
select t.ok((select count(*) from public.grid_chave where combate_id = 'dddddddd-1111-0000-0000-000000000005'
              and octet_length(chave) = 16) = 1
  and (select count(*) from public.grid_vista where combate_id = 'dddddddd-1111-0000-0000-000000000005'
        and audiencia = 'jogadores' and aseq = 0 and vista is null) = 1,
  'a migração dá a chave e a linha da vista aos combates que já existiam');
select t.ok((select encode(chave, 'hex') from public.grid_chave where combate_id = :c1) = :'k1_antes',
  'e não troca a chave de quem já tem');
select t.ok((select aseq = 5 and vista = '{"v":4}' from public.grid_vista where combate_id = :c1)
  and (select count(*) from public.grid_lote where combate_id = :c1) = 5
  and (select count(*) from public.grid_lote where combate_id = :c3) = 256,
  'rodar a migração de novo não toca na vista nem nos lotes (C1 e C3)');
select t.ok(to_regprocedure('public.grid_aparencias_atuais(uuid,text)') is not null
  and to_regprocedure('public.grid_atualizar_aparencias(uuid,text,text)') is not null,
  'os pontos de extensão do nome e da arte seguem');

-- ----------------------------------------------------------- apagar a mesa
-- Apagar a mesa leva a chave, a vista e os lotes (o `on delete cascade` do combate).
select t.ok((select count(*) from public.grid_lote) > 0 and (select count(*) from public.grid_vista) = 6, 'antes de apagar: há lotes e seis vistas');
delete from public.mesas where id in (:mesaa, :mesab);
select t.ok((select count(*) from public.grid_chave) = 0 and (select count(*) from public.grid_vista) = 0
  and (select count(*) from public.grid_lote) = 0 and (select count(*) from public.grid_combate) = 0,
  'apagar a mesa leva os combates, as chaves, as vistas e os lotes');
delete from realtime.messages;
delete from auth.users where id::text like 'aaaaaaaa-1111-%';

\echo 'vista.sql: todas as provas passaram'
