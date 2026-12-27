-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do pedido de "Outra coisa…" (grid-pedido.sql), depois das outras (usa `t.ok`, `t.erro`, `t.jwt` e
-- `t.uid`). Roda como dono, com `-v` em `pedido_sql` e `volta_sql`.
--
-- Ordem: as concessões, pedir, o que cada um lê, a resposta do Mestre em cada estado, confirmar, a peça que troca de
-- dono, a que sai e a que entra com o mesmo número, o combate que encerra, o teto, o limite, o sigilo, a migração de
-- novo e a volta. As corridas estão em `fila_pedido.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set m    '''aaaaaaaa-1212-0000-0000-000000000001'''
\set m2   '''aaaaaaaa-1212-0000-0000-000000000002'''
\set ja   '''aaaaaaaa-1212-0000-0000-000000000007'''
\set jb   '''aaaaaaaa-1212-0000-0000-000000000008'''
\set fora '''aaaaaaaa-1212-0000-0000-000000000009'''
\set mesa '''bbbbbbbb-1212-0000-0000-000000000001'''
\set mapa '''cccccccc-1212-0000-0000-000000000001'''
\set c    '''dddddddd-1212-0000-0000-000000000001'''
\set nada '''dddddddd-1212-0000-0000-0000000000ff'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:m), (:m2), (:ja), (:jb), (:fora);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do pedido', :m);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :m, 'mestre'), (:mesa, :m2, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa, :jb, 'jogador');
insert into public.grid_jogador (mesa_id, n, usuario) values (:mesa, 7, :ja), (:mesa, 8, :jb);
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :m);
insert into public.grid_combate (id, mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
  values (:c, :mesa, :mapa, 'pgr', :m, 0, '\x010203', '0123456789abcdef');

-- Tudo abaixo é neste combate. A peça P tem, na vista, o número 100 + P.
create or replace function t.c() returns uuid language sql immutable as $$ select 'dddddddd-1212-0000-0000-000000000001'::uuid $$;
create or replace function t.quem(p text) returns uuid language sql immutable as $$
  select ('aaaaaaaa-1212-0000-0000-00000000000'
    || case p when 'm' then '1' when 'm2' then '2' when 'ja' then '7' when 'jb' then '8' else '9' end)::uuid
$$;
-- A vista de agora: `{"1": 7, "3": null}` é a peça 1 do jogador 7 e a 3 do Mestre. A 9 só está nas marcas.
create or replace function t.poe_vista(p jsonb) returns void language sql as $$
  update public.grid_vista set hash_visao = 'aaaaaaaaaaaaaaaa', vista = jsonb_build_object(
      'v', 1, 'marcas', '[{"peca": 109, "dono": 7}]'::jsonb, 'pecas', coalesce((
        select jsonb_agg(jsonb_build_object('peca', 100 + k::int, 'raio', 25)
          || case when v = 'null' then '{}' else jsonb_build_object('dono', v) end) from jsonb_each(p) x(k, v)), '[]'))::text
   where combate_id = t.c()
$$;
-- Como o servidor, com o limite de pedidos cheio, e como o navegador de cada um. O erro volta em texto.
create or replace function t.servidor(p_cmd text) returns jsonb language plpgsql as $$
declare r jsonb;
begin
  update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp();
  set local role service_role;
  begin execute 'select ' || p_cmd into r;
  exception when others then r := to_jsonb(sqlstate || ': ' || sqlerrm); end;
  reset role;
  return r;
end $$;
create or replace function t.de(p_quem text, p_cmd text) returns jsonb language plpgsql as $$
declare r jsonb;
begin
  perform t.jwt(case when p_quem <> 'ninguem' then t.quem(p_quem) end);
  set local role authenticated;
  begin execute 'select ' || p_cmd into r;
  exception when others then r := to_jsonb(sqlstate || ': ' || sqlerrm); end;
  reset role;
  perform t.jwt(null);
  return r;
end $$;
create or replace function t.carrega_pedir(p_quem text, p_id int, p_numero bigint) returns jsonb language sql as $$
  select t.servidor(format('public.grid_carregar_pedir(%L, %L, %L, %s)', t.c(), t.quem(p_quem), t.uid(p_id), p_numero))
$$;
create or replace function t.pede(p_quem text, p_id int, p_peca int, p_texto text default 'Subir na mesa') returns jsonb language sql as $$
  select t.servidor(format('public.grid_gravar_pedido(%L, %L, %L, %s, %s, 300, -20, %L)',
    t.c(), t.quem(p_quem), t.uid(p_id), p_peca, 100 + p_peca, p_texto))
$$;
-- Sem `p_viu`, o Mestre responde ao pedido como ele está agora.
create or replace function t.responde(p_id int, p_gesto text, p_regua text default null, p_resposta text default null, p_quem text default 'm',
  p_viu int default null) returns jsonb language sql as $$
  select t.de(p_quem, format('public.grid_responder_pedido(%L, %L, %L, %L, %L, %L)', t.c(), t.uid(p_id), p_gesto,
    coalesce(p_viu, (select proposta from public.grid_pedido where combate_id = t.c() and id = t.uid(p_id)), 0), p_regua, p_resposta))
$$;
create or replace function t.cancela(p_quem text, p_id int) returns jsonb language sql as $$
  select t.de(p_quem, format('public.grid_cancelar_pedido(%L, %L)', t.c(), t.uid(p_id)))
$$;
create or replace function t.le(p_quem text) returns jsonb language sql as $$
  select t.de(p_quem, format('public.grid_pedidos(%L)', t.c()))
$$;
create or replace function t.carrega_confirmar(p_quem text, p_id int, p_proposta int) returns jsonb language sql as $$
  select t.servidor(format('public.grid_carregar_confirmar(%L, %L, %L, %s, true)', t.c(), t.quem(p_quem), t.uid(p_id), p_proposta))
$$;
-- A gravação da declaração, como a função a manda, com o `seq` de agora ou um atrasado.
create or replace function t.confirma(p_quem text, p_id int, p_proposta int, p_atraso int default 0) returns jsonb language sql as $$
  select t.servidor(format($f$public.grid_anexar_do_pedido(%L, %s, %L, %L, %s,
      jsonb_build_array(jsonb_build_object('v', 1, 'seq', %s, 'tipo', 'relogio', 'evento', 'declarar', 'peca', 1)),
      'BAUG', '1111111111111111', false, null, null, null, null)$f$,
    t.c(), seq - p_atraso, t.quem(p_quem), t.uid(p_id), p_proposta, seq - p_atraso + 1))
  from public.grid_combate where id = t.c()
$$;
-- Um evento do Mestre.
create or replace function t.evento(p jsonb) returns boolean language sql as $$
  select (public.grid_anexar_eventos(t.c(), seq, mestre_id, gen_random_uuid(),
    jsonb_build_array(p || jsonb_build_object('v', 1, 'seq', seq + 1)), 'BAUG', '1111111111111111', false)->>'ok')::boolean
    from public.grid_combate where id = t.c()
$$;
-- O estado, a régua, a proposta, o seq e a resposta.
create or replace function t.estado(p_id int) returns text language sql as $$
  select estado || ' ' || coalesce(regua::text, '-') || ' ' || proposta || ' ' || coalesce(seq::text, '-') || ' ' || coalesce(resposta, '-')
    from public.grid_pedido where combate_id = t.c() and id = t.uid(p_id)
$$;
create or replace function t.seq() returns bigint language sql as $$ select seq from public.grid_combate where id = t.c() $$;

-- ------------------------------------------------------------- as concessões
create or replace function t.nega(p_papel text, p_navegador boolean, p_servidor boolean) returns void language plpgsql as $$
declare cmd text;
begin
  execute format('set local role %I', p_papel);
  foreach cmd in array array['select * from public.grid_pedido', 'select texto from public.grid_pedido', 'delete from public.grid_pedido',
    'update public.grid_pedido set estado = ''aceito''', 'insert into public.grid_pedido (id) values (gen_random_uuid())',
    'select public.grid_regua_do_pedido(null)', 'select public.grid_texto_diz_algo(null)', 'select public.grid_texto_do_pedido(null)', 'select public.grid_pecas_da_vista(null)',
    'select public.grid_peca_do_jogador(null, 1, 1)', 'select public.grid_pedido_lido(null, true, null)'] loop
    perform t.erro(cmd, '42501');
  end loop;
  foreach cmd in array array['select public.grid_pedidos(null)', 'select public.grid_cancelar_pedido(null, null)',
    'select public.grid_responder_pedido(null, null, null, null)'] loop
    perform t.erro(cmd, case when p_navegador then 'P0002' else '42501' end);
  end loop;
  foreach cmd in array array['select public.grid_carregar_pedir(null, null, null, null)',
    'select public.grid_gravar_pedido(null, null, null, null, null, null, null, null)',
    'select public.grid_carregar_confirmar(null, null, null, null, null)',
    'select public.grid_anexar_do_pedido(null, 0, null, null, null, null, null, null, false, null, null, null, null)'] loop
    perform t.erro(cmd, case when p_servidor then '22004' else '42501' end);
  end loop;
  reset role;
end $$;
select t.nega('anon', false, false), t.nega('authenticated', true, false), t.nega('service_role', false, true);

-- --------------------------------------------------------------------- pedir
select t.poe_vista('{"1": 7, "2": 8, "3": null}');
select t.ok(t.carrega_pedir('ja', 1, 101) = (select jsonb_build_object('chave', encode(chave, 'hex')) from public.grid_chave where combate_id = :c),
  'com a peça dele na vista, a chave');
-- A de outro, a do Mestre, a que não existe, a que só há nas marcas e o número de verdade.
select t.ok((select bool_and(t.carrega_pedir('ja', 1, n) = '{"sem_a_peca": true}') from unnest(array[102, 103, 199, 109, 1, 0]) n),
  'as outras peças são todas a mesma volta');
select t.ok(t.pede('ja', 1, 2) = '{"sem_a_peca": true}' and t.pede('ja', 1, 99) = '{"sem_a_peca": true}', 'e a gravação confere de novo');
select t.ok(t.carrega_pedir(q, 1, 101) is null and t.pede(q, 1, 1)::text like '"42501%', q || ' não pede')
  from unnest(array['m', 'm2', 'fora']) q;
select t.ok((select count(*) from public.grid_pedido) = 0, 'nada disso gravou');

select t.pede('ja', 1, 1, E'Subir na mesa\ne pular') as p \gset
select t.ok(:'p'::jsonb->'pedido' = jsonb_build_object('id', t.uid(1), 'peca', 101, 'ponto', '[300, -20]'::jsonb,
    'texto', E'Subir na mesa\ne pular', 'estado', 'esperando', 'resposta', null, 'regua', null, 'proposta', 0, 'peca_fora', false,
    'criado_em', :'p'::jsonb#>'{pedido,criado_em}', 'mudou_em', :'p'::jsonb#>'{pedido,mudou_em}'),
  'o jogador lê a peça no número dele, sem o de verdade, o N nem o seq');
select t.ok(t.pede('ja', 1, 1, 'outro texto') = :'p' and t.carrega_pedir('ja', 1, 199) = :'p', 'repetir o id devolve a mesma linha');
select t.ok(t.carrega_pedir('jb', 1, 102)::text like '"23505%' and t.pede('jb', 1, 2)::text like '"23505%', 'o id de outro não serve');
select t.ok(t.pede('ja', 2, 1) = '{"aberto": true}', 'um aberto por peça');
select t.ok(t.pede('jb', 3, 2)->'pedido'->>'estado' = 'esperando', 'a peça de outro tem o dela');
select t.erro(format('insert into public.grid_pedido (combate_id, id, usuario, n, peca, numero, x, y, texto)
  values (%L, gen_random_uuid(), %L, 7, 1, 101, 0, 0, %L)', t.c(), t.quem('ja'), 'x'), '23505');
-- O texto e a régua, na tabela.
select t.erro(format('update public.grid_pedido set texto = %L where id = t.uid(1)', x), '23514')
  from unnest(array['', '   ', E' \n\t', E'\u00a0\u3000\ufeff', repeat('x', 301), E'a\u0007', E'a\u0085']) x;
select t.ok(public.grid_texto_do_pedido(repeat('ç', 300)), '300 letras, não bytes');
select t.ok((select string_agg(case when public.grid_regua_do_pedido(r::integer[]) then 't' else 'f' end, '' order by o) from unnest(array[
    '{2,1,1}', '{1,1,0}', '{58,1,1}', '{59,1,0}',
    '{0,1,1}', '{2,2,1}', '{2,0,1}', '{2,1,-1}', '{59,1,1}', '{2147483647,1,2147483647}', '{2,1}', '{2,1,1,1}',
    '{2,1,NULL}', '{{2,1,1}}', '[0:2]={2,1,1}', '{}', null]) with ordinality v(r, o)) = 'tttt' || repeat('f', 13),
  'a régua: Preparação de 1 em diante, Ação 1, soma até 60');

-- ----------------------------------------------------------- o que cada um lê
select t.ok((select jsonb_agg(jsonb_build_array(x->'id', x->'peca', x->'n', x->'seq') order by x->'peca') from jsonb_array_elements(t.le('m')) x)
  = jsonb_build_array(jsonb_build_array(t.uid(1), 1, 7, null), jsonb_build_array(t.uid(3), 2, 8, null)), 'o Mestre lê os dois, no número de verdade');
select t.ok(jsonb_array_length(t.le('ja')) = 1 and t.le('ja')->0 = :'p'::jsonb->'pedido' and t.le('jb')->0->>'id' = t.uid(3)::text,
  'cada um lê só os dele');
select t.ok(not (t.le('ja')->0 ?| array['n', 'seq', 'intencao', 'usuario', 'numero'] or t.le('m')->0 ?| array['intencao', 'usuario', 'numero']),
  'e ninguém lê o que é do servidor');
select t.ok((select count(distinct x) = 1 and min(x) = '"P0002: combate_inexistente"' from (
    select t.le(q)::text x from unnest(array['m2', 'fora', 'ninguem']) q
    union all select t.de('m', format('public.grid_pedidos(%L)', :nada))::text
    union all select t.cancela(q, 1)::text from unnest(array['m', 'm2', 'fora', 'ninguem']) q
    union all select t.responde(1, 'recusar', null, null, q)::text from unnest(array['ja', 'jb', 'm2', 'fora', 'ninguem']) q) y),
  'quem não pode recebe o erro do combate que não existe');
select t.ok(t.cancela('jb', 1) = '"P0002: pedido_inexistente"' and t.cancela('jb', 999) = '"P0002: pedido_inexistente"'
  and t.responde(999, 'recusar') = '"P0002: pedido_inexistente"', 'o pedido de outro e o que não existe são o mesmo');

-- ------------------------------------------------------- a resposta do Mestre
select t.ok(t.responde(1, g, r, d)::text like '"22023: ' || e || '%', format('a resposta torta: %s %s', g, r)) from (values
  ('aceitar', null, null, 'gesto'), (null, null, null, 'gesto'), ('preco', null, null, 'regua'), ('preco', '{0,1,1}', null, 'regua'),
  ('preco', '{60,1,1}', null, 'regua'), ('recusar', '{2,1,1}', null, 'regua'), ('retirar', '{2,9,1}', null, 'regua'),
  ('recusar', null, repeat('x', 301), 'resposta'), ('retirar', null, 'x', 'resposta'), ('preco', '{2,1,1}', E'a\u0007', 'resposta')) v(g, r, d, e);
select t.ok(t.de('m', format('public.grid_responder_pedido(%L, %L, %L, null)', :c, t.uid(1), 'recusar')) = '"22023: proposta_invalida"', 'sem a proposta que leu');
select t.ok(t.estado(1) = 'esperando - 0 - -', 'a resposta torta não muda nada');
select t.ok(t.responde(1, 'retirar')->>'estado' = 'esperando', 'retirar o que não tem preço não muda nada');
select t.ok(t.responde(1, 'preco', '{2,1,1}', 'Destreza 7')->>'estado' = 'proposto' and t.estado(1) = 'proposto {2,1,1} 1 - Destreza 7',
  'o preço, com o teste');
select t.ok(t.responde(1, 'preco', '{2,1,1}', 'Destreza 7')->'proposta' = '1', 'o mesmo preço, de novo, não muda a proposta');
select t.ok(t.responde(1, 'preco', '{2,1,1}', 'Destreza 9')->'proposta' = '2' and t.responde(1, 'preco', '{6,1,3}')->'proposta' = '3'
  and t.estado(1) = 'proposto {6,1,3} 3 - -', 'outro teste ou outro preço é outra proposta');
select t.ok(t.responde(1, g)->>'estado' = 'proposto', g || ' não cabe no proposto') from unnest(array['recusar', 'de_graca']) g;
select t.ok(t.responde(1, 'retirar')->>'estado' = 'esperando' and t.estado(1) = 'esperando - 4 - -', 'retirar volta a esperando, e a conta anda');
-- O gesto atrasado: a rede entrega agora, ou de novo, o que o Mestre mandou lendo uma proposta de antes.
select t.ok(t.responde(1, g, r, null, 'm', viu)->>'estado' = 'esperando' and t.estado(1) = 'esperando - 4 - -', format('atrasado: %s lendo a %s', g, viu))
  from (values ('preco', '{2,1,1}'), ('recusar', null), ('de_graca', null), ('retirar', null)) x(g, r), generate_series(0, 5) viu where viu <> 4;
select t.ok(t.responde(1, 'preco', '{2,1,1}')->'proposta' = '5', 'a proposta seguinte tem outro número');
select t.ok(t.responde(1, g, r, null, 'm', 4)->'proposta' = '5' and t.estado(1) = 'proposto {2,1,1} 5 - -', format('no proposto, atrasado: %s', g))
  from (values ('preco', '{6,1,3}'), ('recusar', null), ('de_graca', null), ('retirar', null)) x(g, r);
select t.ok(t.cancela('ja', 1)->>'estado' = 'cancelado' and t.cancela('ja', 1)->>'estado' = 'cancelado', 'quem pediu desiste');
select t.ok(t.responde(1, g, case when g = 'preco' then '{2,1,1}' end)->>'estado' = 'cancelado', 'o fechado não muda: ' || g)
  from unnest(array['recusar', 'de_graca', 'preco', 'retirar']) g;
select t.pede('ja', 4, 1);
select t.ok(t.responde(4, 'recusar', null, '   ')->>'estado' = 'recusado' and t.estado(4) = 'recusado - 0 - -',
  'a recusa; a resposta só de espaço é nenhuma');
select t.pede('ja', 5, 1);
select t.ok(t.responde(5, 'de_graca', null, 'Pode')->>'estado' = 'aceito' and t.estado(5) = 'aceito - 0 - Pode' and t.seq() = 0,
  'de graça vale na hora, sem evento');
select t.ok(t.cancela('ja', 5)->>'estado' = 'aceito', 'e não se cancela mais');

-- ------------------------------------------------------------------ confirmar
select t.pede('ja', 6, 1);
select t.ok(t.carrega_confirmar('ja', 6, 1)->'mudou' = 'true' and t.confirma('ja', 6, 1)->'mudou' = 'true' and t.seq() = 0,
  'sem preço não há o que confirmar');
select t.responde(6, 'preco', '{2,1,1}'), t.responde(6, 'preco', '{6,1,4}');
select t.ok(t.confirma('ja', 6, 1)->'pedido'->'regua' = '[6, 1, 4]' and t.carrega_confirmar('ja', 6, 1)->'pedido'->'proposta' = '2' and t.seq() = 0,
  'com o número do preço de antes, nada se gasta, e o jogador lê o novo');
select t.ok(t.carrega_confirmar('jb', 6, 2) = '{"inexistente": true}' and t.confirma('jb', 6, 2) = '{"inexistente": true}', 'outro jogador não confirma');
select t.ok(t.carrega_confirmar(q, 6, 2) is null and t.confirma(q, 6, 2)::text like '"42501%', q || ' não confirma')
  from unnest(array['m', 'm2', 'fora']) q;
select t.carrega_confirmar('ja', 6, 2) as carga \gset
select t.ok(:'carga'::jsonb - 'pedido_peca' - 'pedido_regua' = public.grid_carregar_com_mapa(:c, :m, null) and :'carga'::jsonb->>'papel' = 'mestre'
  and :'carga'::jsonb->'pedido_peca' = '1' and :'carga'::jsonb->'pedido_regua' = '[6, 1, 4]', 'a carga é a do Mestre, com a peça e a régua da linha');
select t.evento('{"tipo": "movida", "peca": 3}');
select t.ok(t.confirma('ja', 6, 2, 1) = '{"conflito": true}' and t.estado(6) = 'proposto {6,1,4} 2 - -' and t.seq() = 1, 'o conflito não aceita nada');
select t.ok(t.confirma('ja', 6, 2)->'pedido'->>'estado' = 'aceito' and t.estado(6) = 'aceito {6,1,4} 2 2 -' and t.seq() = 2,
  'confirmado: a declaração e o pedido juntos');
select t.ok((select e.evento->>'evento' = 'declarar' and e.autor = :m and j.usuario = :ja and j.n = 7 and j.id = p.intencao
    from public.grid_evento e join public.grid_jogada j on j.combate_id = e.combate_id and e.seq between j.seq_de and j.seq_ate
    join public.grid_pedido p on p.combate_id = e.combate_id and p.seq = e.seq where e.combate_id = :c),
  'a gravação é a do Mestre, e a linha diz quem jogou');
select t.ok(t.confirma('ja', 6, 2)->'feito' = 'true' and t.carrega_confirmar('ja', 6, 2)->'feito' = 'true' and t.seq() = 2,
  'repetir devolve feito, sem gravar de novo');
select t.ok(t.confirma('ja', 6, 1)->'mudou' = 'true' and t.confirma('ja', 5, 1)->'mudou' = 'true' and t.seq() = 2, 'outro número, ou o que foi de graça, não');
select t.ok(not (t.le('ja')->0 ? 'seq') and t.le('m')->1->'seq' = '2', 'o seq é só do Mestre');
-- Desfeita a ação, o pedido segue aceito, e o jogador pede de novo.
select t.evento('{"tipo": "desfeito", "evento": 2}');
select t.ok(t.estado(6) like 'aceito%' and t.pede('ja', 7, 1)->'pedido'->>'estado' = 'esperando', 'aceito não conta como aberto');
-- Um erro no meio desfaz tudo.
select t.responde(7, 'preco', '{1,1,0}');
alter table public.grid_jogada add constraint t_quebra check (n <> 7) not valid;
select t.ok(t.confirma('ja', 7, 1)::text like '"23514%' and t.estado(7) like 'proposto%' and t.seq() = 3, 'o erro no meio não deixa evento nem aceite');
alter table public.grid_jogada drop constraint t_quebra;

-- ---------------------------------------------------- a peça que troca de dono
-- O 7 está proposto quando a peça 1 passa ao jogador 8.
select t.poe_vista('{"1": 8, "2": 8}');
select t.ok(t.carrega_confirmar('ja', 7, 1) = '{"sem_a_peca": true}' and t.confirma('ja', 7, 1) = '{"sem_a_peca": true}', 'o antigo não confirma');
select t.ok(t.carrega_confirmar('jb', 7, 1) = '{"inexistente": true}' and t.confirma('jb', 7, 1) = '{"inexistente": true}' and t.seq() = 3,
  'e o novo não paga');
select t.ok(t.le('ja')->0->'peca_fora' = 'true' and (select x->'peca_fora' = 'true' from jsonb_array_elements(t.le('m')) x where x->>'id' = t.uid(7)::text),
  'os dois leem que a peça já não está com ele');
select t.ok(t.pede('jb', 8, 1)->'pedido'->>'estado' = 'esperando' and t.estado(7) like 'cancelado%', 'o aberto do antigo não trava o novo');

-- ------------------------------------ a peça que sai, e outra com o mesmo número
select t.poe_vista('{"2": 8}');
select t.evento('{"tipo": "retirada", "peca": 1}');
select t.ok(t.estado(8) like 'esperando%' and t.le('jb')->1->'peca_fora' = 'true' and t.responde(8, 'preco', '{2,1,1}')->'peca_fora' = 'true'
  and t.confirma('jb', 8, 1) = '{"sem_a_peca": true}', 'fora do mapa, o pedido fica, e não se confirma');
select t.poe_vista('{"1": 8, "2": 8}');
select t.evento('{"tipo": "desfeito", "evento": 4}');
select t.ok(t.le('jb')->1->'peca_fora' = 'false' and t.estado(8) like 'proposto%', 'desfeita a retirada, ele volta com ela');
select t.evento('{"tipo": "retirada", "peca": 1}'), t.evento('{"tipo": "colocada", "peca": 11}');
select t.ok(t.estado(8) like 'proposto%', 'a peça posta com outro número não o toca');
select t.evento('{"tipo": "colocada", "peca": 1, "corpo": {"dono": 8}}');
select t.ok(t.estado(8) like 'cancelado%' and t.estado(3) like 'esperando%', 'com o mesmo número, ele não passa à nova, nem com o mesmo dono');
select t.ok(t.confirma('jb', 8, 1)->'pedido'->>'estado' = 'cancelado', 'e não se confirma');

-- --------------------------------------------------------- o combate que encerra
create or replace function t.encerra_c(p boolean) returns jsonb language sql as $$
  select t.de('m', format('public.grid_encerrar_combate(%L, %L)', t.c(), p))
$$;
select t.pede('jb', 9, 1), t.responde(9, 'preco', '{2,1,1}');
select t.encerra_c(true);
select t.ok(t.estado(9) like 'cancelado%' and t.estado(3) like 'cancelado%' and t.estado(6) like 'aceito%', 'encerrar cancela os abertos, e só eles');
select t.ok(t.pede('jb', 10, 1) = '"PT409: combate_encerrado"' and t.confirma('jb', 9, 1)->'mudou' = 'true'
  and t.responde(9, 'preco', '{2,1,1}')->>'estado' = 'cancelado', 'no encerrado não se pede, não se confirma e não se responde');
select t.ok(jsonb_array_length(t.le('m')) > 0, 'e se lê como antes');
select t.encerra_c(false);
select t.ok(t.estado(9) like 'cancelado%' and t.pede('jb', 10, 1)->'pedido'->>'estado' = 'esperando', 'reabrir não os traz de volta');

-- ------------------------------------------------------- o que se lê, e o teto
select t.ok((select jsonb_agg(x->'estado') from jsonb_array_elements(t.le('jb')) x) = '["esperando", "cancelado"]',
  'ao jogador, os abertos e o último fechado');
insert into public.grid_pedido (combate_id, id, usuario, n, peca, numero, x, y, texto, estado, mudou_em)
select :c, t.uid(1000 + i), :ja, 7, 500 + i, 600 + i, 0, 0, 'velho', case when i <= 3 then 'esperando' else 'recusado' end,
       '2020-01-01'::timestamptz + i * interval '1 day'
  from generate_series(1, 200 - (select count(*)::int from public.grid_pedido where combate_id = :c)) i;
select t.ok(jsonb_array_length(t.le('m')) = 4 + 10 and t.le('m')->3->>'estado' = 'esperando' and t.le('m')->4->>'estado' <> 'esperando',
  'ao Mestre, os abertos e os dez últimos fechados');
select t.poe_vista('{"1": 7, "2": 8}'), t.pede('ja', 20, 1);
select t.ok((select count(*) from public.grid_pedido where combate_id = :c) = 200 and t.estado(1001) is not null and t.estado(1003) is not null
  and t.estado(1004) is null and t.estado(1005) is not null and t.estado(20) is not null, 'o teto de 200: sai o fechado mais velho, e o aberto nunca');
-- A rajada de quem pede e desiste leva os dele, e não os do outro, ainda que mais velhos.
update public.grid_pedido set mudou_em = '2019-01-01' where combate_id = :c and usuario = :jb and estado not in ('esperando', 'proposto');
select count(*) as do_outro from public.grid_pedido where combate_id = :c and usuario = :jb \gset
select t.cancela('ja', 20), t.pede('ja', 2000 + i, 1), t.cancela('ja', 2000 + i) from generate_series(1, 30) i;
select t.ok((select count(*) from public.grid_pedido where combate_id = :c and usuario = :jb) = :do_outro and t.estado(1005) is null
  and (select count(*) from public.grid_pedido where combate_id = :c) = 200, 'a rajada de um jogador não apaga os fechados do outro');
select t.pede('ja', 1005, 1);
select t.ok(t.estado(1005) = 'esperando - 0 - -', 'o id que o teto já tirou vale como um pedido novo');
-- Sem fechado de quem pede, sai o mais velho dos outros.
update public.grid_pedido set usuario = :jb, n = 8 where combate_id = :c and usuario = :ja and estado not in ('esperando', 'proposto');
select id as mais_velho from public.grid_pedido where combate_id = :c and estado not in ('esperando', 'proposto') order by mudou_em, id limit 1 \gset
update public.grid_pedido set peca = 900, numero = 1000 where combate_id = :c and id = t.uid(1005);
select t.pede('ja', 3000, 1);
select t.ok(t.estado(3000) like 'esperando%' and (select count(*) from public.grid_pedido where combate_id = :c) = 200
  and not exists (select 1 from public.grid_pedido where combate_id = :c and id = :'mais_velho'), 'e sem nenhum dele, o mais velho de todos');

-- ------------------------------------------------------------------- o limite
create or replace function t.pedidos_seguidos() returns text language plpgsql as $$
declare r text := '';
begin
  update public.grid_jogador set fichas = 3;
  for i in 1..5 loop
    update public.grid_jogador set fichas_em = clock_timestamp() + interval '1 hour';
    r := r || case when i % 2 = 0 then coalesce((public.grid_carregar_confirmar(t.c(), t.quem('ja'), t.uid(3000), 1, true)->'limite')::text, 'passa')
      else coalesce((public.grid_carregar_pedir(t.c(), t.quem('ja'), t.uid(30), 101)->'limite')::text, 'passa') end || ' ';
  end loop;
  return r;
end $$;
select t.ok(t.pedidos_seguidos() = 'passa passa passa true true ', 'pedir e confirmar gastam do limite da jogada');
select t.ok(public.grid_carregar_confirmar(:c, :ja, t.uid(3000), 1, false) ? 'mudou', 'a volta do conflito não conta');

-- ------------------------------------------------------------------- o sigilo
-- O que o outro jogador lê, o canal, os eventos e o combate. Nada disto pode mudar com um pedido que não se confirma.
create or replace function t.do_grupo() returns text language sql as $$
  select t.de('jb', format('public.grid_abrir_do_jogador(%L)', t.c()))::text || t.de('jb', format('public.grid_lotes_do_jogador(%L, 0)', t.c()))::text
    || t.le('jb')::text || (select count(*) from realtime.messages)::text || (select count(*) from public.grid_evento)::text
    || (select seq || ' ' || hash from public.grid_combate where id = t.c())
    || (select v::text from public.grid_vista v where v.combate_id = t.c()) || (select count(*) from public.grid_intencao)::text
$$;
select t.cancela('ja', 3000);
select t.do_grupo() as antes \gset
select t.pede('ja', 40, 1, 'CANARIO');
select t.ok(t.do_grupo() = :'antes' and t.estado(40) like 'esperando%', 'pedido: o grupo lê o mesmo');
select t.responde(40, 'preco', '{2,1,1}', 'CANARIO'), t.responde(40, 'retirar');
select t.ok(t.do_grupo() = :'antes', 'proposto e retirado: o mesmo');
select t.responde(40, 'recusar', null, 'CANARIO'), t.pede('ja', 41, 1, 'CANARIO'), t.responde(41, 'de_graca'),
  t.pede('ja', 42, 1, 'CANARIO'), t.cancela('ja', 42);
select t.ok(t.do_grupo() = :'antes', 'recusado, de graça e cancelado: o mesmo');
select t.ok(t.do_grupo() not like '%CANARIO%' and t.le('m')::text like '%CANARIO%' and t.le('ja')::text like '%CANARIO%'
  and not exists (select 1 from realtime.messages where payload::text like '%CANARIO%'), 'só o Mestre e quem pediu leem o texto');
-- Quem saiu da mesa não lê nem o dele.
delete from public.mesa_membros where user_id = :ja;
select t.ok(t.le('ja') = '"P0002: combate_inexistente"' and t.cancela('ja', 42) = '"P0002: combate_inexistente"'
  and t.carrega_confirmar('ja', 42, 1) is null, 'quem saiu da mesa');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :ja, 'jogador');

-- ------------------------------------------------ a migração de novo, e a volta
select md5(string_agg(p::text, '|' order by p.id)) as antes from public.grid_pedido p \gset
\i :pedido_sql
select t.ok((select md5(string_agg(p::text, '|' order by p.id)) from public.grid_pedido p) = :'antes', 'a migração de novo não muda pedido');
select count(*) as eventos from public.grid_evento where combate_id = :c \gset
\i :volta_sql
\i :volta_sql
select t.ok(to_regclass('public.grid_pedido') is null and (select count(*) from public.grid_evento where combate_id = :c) = :eventos
  and exists (select 1 from public.grid_jogada where combate_id = :c) and t.evento('{"tipo": "colocada", "peca": 12}')
  and t.encerra_c(true) ? 'encerrado_em', 'a volta leva os pedidos e deixa as ações declaradas, e o combate segue');
\i :pedido_sql
select t.encerra_c(false), t.pede('ja', 50, 1);
select t.ok((select count(*) from public.grid_pedido) = 1, 'a migração entra de novo');
delete from public.mesas where id = :mesa;
select t.ok((select count(*) from public.grid_pedido) = 0, 'apagar a mesa leva os pedidos');
delete from auth.users where id::text like 'aaaaaaaa-1212-%';
delete from realtime.messages where topic like 'combate:dddddddd-1212-%';

\echo 'pedido.sql: todas as provas passaram'
