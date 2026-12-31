-- A prova de `personagem-dano.sql`. A conta 1 é o Mestre, a 2, o dono do personagem, a 3, colega de mesa, a 4, estranha,
-- e a 5, o Mestre de outra mesa. A 0 não entrou.
\set ON_ERROR_STOP on
insert into auth.users (id) select t.u(n) from generate_series(1, 5) n on conflict do nothing;
insert into public.mesas (id, nome, mestre_id) values ('dddddddd-0000-0000-0000-000000000001', 'Dano', t.u(1)), ('dddddddd-0000-0000-0000-000000000005', 'Outra', t.u(5));
insert into public.mesa_membros (mesa_id, user_id, papel) values
  ('dddddddd-0000-0000-0000-000000000001', t.u(1), 'mestre'), ('dddddddd-0000-0000-0000-000000000001', t.u(2), 'jogador'),
  ('dddddddd-0000-0000-0000-000000000001', t.u(3), 'jogador'), ('dddddddd-0000-0000-0000-000000000005', t.u(5), 'mestre');
create function t.p(n int) returns uuid language sql immutable as $$ select ('eeeeeeee-0000-0000-0001-' || lpad(n::text, 12, '0'))::uuid $$;
-- O personagem 1 está na mesa; o 2, da mesma conta, não tem mesa; o 3 é do colega.
insert into public.personagens (id, dono_id, mesa_id) values (t.p(1), t.u(2), 'dddddddd-0000-0000-0000-000000000001'), (t.p(2), t.u(2), null),
  (t.p(3), t.u(3), 'dddddddd-0000-0000-0000-000000000001');
-- O upsert como o PostgREST o escreve: repete as colunas e devolve as marcas ("não letal, letal, agravado").
create function t.marca(n int, p int, m text) returns text language sql as $$
  select t.de(n, format('insert into public.personagem_dano (personagem_id, nao_letal, letal, agravado) values (%L, %s) on conflict (personagem_id)
    do update set personagem_id = excluded.personagem_id, nao_letal = excluded.nao_letal, letal = excluded.letal, agravado = excluded.agravado
    returning concat_ws('','', nao_letal, letal, agravado)', t.p(p), m))
$$;
create function t.ve(n int, p int) returns text language sql as $$
  select t.de(n, format('select concat_ws('','', nao_letal, letal, agravado) from public.personagem_dano where personagem_id = %L', t.p(p)))
$$;
create function t.nao(r text) returns boolean language sql as $$ select coalesce(r, '') like '42501: %' $$;

-- Quem grava, em cada estado da ficha. Quem não pode ouve a recusa, a mesma com linha e sem linha.
create temp table recusas as select n, t.marca(n, 1, '1,1,1') as r, t.ve(n, 1) as v from unnest(array[3, 4, 5, 0]) n;
select t.ok(t.ve(2, 1) is null, 'sem marcar, não há linha');
select t.ok(t.nao(r), format('sem linha, a conta %s não grava', n)) from recusas;
select t.ok(t.marca(2, 1, '1,0,0') = '1,0,0', 'o dono marca no rascunho');
update public.personagens set status = 'enviado' where id = t.p(1);
select t.ok(t.marca(2, 1, '2,0,0') = '2,0,0', 'e com a ficha enviada');
update public.personagens set status = 'aprovado' where id = t.p(1);
select t.ok(t.marca(2, 1, '3,1,0') = '3,1,0', 'e com a ficha aprovada');
select t.ok(t.marca(1, 1, '20,15,2') = '20,15,2' and t.marca(1, 1, '20,15,2') = '20,15,2', 'o Mestre grava, e repetir troca, não soma');
select t.ok(t.marca(1, 1, '4,5,6') = '4,5,6', 'e outro valor entra no lugar');
select t.ok(t.marca(n, 1, '1,1,1') = r and t.ve(n, 1) is not distinct from v, format('com linha, a conta %s ouve o mesmo', n)) from recusas;
select t.ok(t.marca(n, 1, '-1,0,0') = r, format('também com o número que não vale: %s', n)) from recusas;
select t.ok(t.de(n, format('insert into public.personagem_dano (personagem_id, nao_letal, letal, agravado) values (%L, 0, 0, 0) on conflict do nothing returning letal::text', t.p(1))) = r,
  format('e se manda não mexer: %s', n)) from recusas;
select t.ok(t.de(n, format('update public.personagem_dano set letal = 0 where personagem_id = %L returning letal::text', t.p(1))) is null, format('nem por update: %s', n)) from unnest(array[3, 4, 5]) n;
select t.ok(t.ve(2, 1) = '4,5,6', 'e nada mudou');
select t.ok(t.nao(t.marca(2, 99, '1,0,0')), 'o personagem que não existe dá a mesma recusa');

-- As formas. O zero se grava como linha, e as três marcas vêm sempre.
select t.ok(t.marca(2, 1, m) = m, format('vale %s', m)) from unnest(array['0,0,0', '100000,100000,100000', '0,30000,1']) m;
select t.ok(t.marca(2, 1, m) like '23514: %personagem_dano_%_check%', format('não vale %s', m)) from unnest(array['-1,0,0', '0,-1,0', '0,0,-1', '100001,0,0', '0,100001,0', '0,0,100001']) m;
select t.ok(t.marca(2, 1, m) like '23502: %', format('nem nulo: %s', m)) from unnest(array['null,0,0', '0,null,0', '0,0,null']) m;
select t.ok(t.de(2, format('insert into public.personagem_dano (personagem_id, letal) values (%L, 1) on conflict (personagem_id) do update set letal = 1 returning letal::text', t.p(1))) like '23502: %', 'nem só uma');

-- Quem lê: o dono e o Mestre. O colega, nem a do personagem pronto, de que ele lê a ficha.
select t.ok(t.ve(1, 1) = '0,30000,1' and t.ve(2, 1) = '0,30000,1', 'o Mestre e o dono leem');
update public.personagens set vaga = 'guerreiro' where id = t.p(1);
select t.ok(t.de(3, format('select id::text from public.personagens where id = %L', t.p(1))) is not null, 'o colega lê a ficha do pronto');
select t.ok(t.ve(n, 1) is null, format('e a conta %s não lê o dano', n)) from unnest(array[3, 4, 5]) n;
select t.ok(t.de(3, 'select count(*)::text from public.personagem_dano') = '0', 'nem conta as linhas');
select t.ok(t.nao(t.marca(3, 1, '0,0,0')), 'nem grava');
select t.ok(t.nao(t.ve(0, 1)), 'quem não entrou ouve a recusa');
update public.personagens set vaga = null where id = t.p(1);

-- Sem mesa, e quando ele troca de mesa.
select t.ok(t.marca(2, 2, '2,0,0') = '2,0,0' and t.ve(2, 2) = '2,0,0', 'sem mesa, o dono marca e lê');
select t.ok(t.nao(t.marca(1, 2, '0,0,0')) and t.ve(1, 2) is null, 'e o Mestre, não');
update public.personagens set mesa_id = 'dddddddd-0000-0000-0000-000000000005' where id = t.p(1);
select t.ok(t.nao(t.marca(1, 1, '0,0,0')) and t.ve(1, 1) is null, 'fora da mesa dele, o Mestre de antes não grava nem lê');
select t.ok(t.ve(5, 1) = '0,30000,1' and t.marca(5, 1, '1,1,1') = '1,1,1', 'e o da mesa nova acha o valor e grava');
update public.personagens set mesa_id = 'dddddddd-0000-0000-0000-000000000001' where id = t.p(1);

-- O que a função do servidor lê, e só ela.
create function t.na_mesa(m int, p int) returns text language sql as $$
  select public.personagem_dano_na_mesa(('dddddddd-0000-0000-0000-' || lpad(m::text, 12, '0'))::uuid, t.p(p))::text $$;
select t.ok(t.na_mesa(1, 1)::jsonb = '{"nao_letal":1,"letal":1,"agravado":1}', 'as marcas do personagem da mesa');
select t.ok(t.na_mesa(1, 3)::jsonb = '{"nao_letal":0,"letal":0,"agravado":0}', 'sem linha, inteiro');
select t.ok(t.na_mesa(m, p) is null, format('o personagem %s não é da mesa %s', p, m)) from (values (5, 1), (1, 2), (1, 99)) v(m, p);
select t.ok(t.nao(t.de(n, format('select public.personagem_dano_na_mesa(%L, %L)::text', 'dddddddd-0000-0000-0000-000000000001', t.p(1)))), format('a conta %s não a chama', n)) from generate_series(0, 5) n;

-- O que é do banco, e o que ninguém do site faz.
update public.personagem_dano set atualizado_em = '2000-01-01', definido_por = null where personagem_id = t.p(1);
select t.ok(t.marca(1, 1, '2,3,4') = '2,3,4', 'o Mestre marca de novo');
select t.ok((select definido_por = t.u(1) and atualizado_em > now() - interval '1 minute' from public.personagem_dano where personagem_id = t.p(1)), 'o banco anota quem marcou e quando');
select t.ok(t.nao(t.de(2, format('update public.personagem_dano set definido_por = %L where personagem_id = %L returning letal::text', t.u(3), t.p(1)))), 'o dono não escolhe quem marcou');
select t.ok(t.nao(t.de(2, format('update public.personagem_dano set atualizado_em = now() where personagem_id = %L returning letal::text', t.p(1)))), 'nem quando');
select t.ok(t.nao(t.de(n, format('delete from public.personagem_dano where personagem_id = %L returning letal::text', t.p(1)))), format('a conta %s não apaga', n)) from generate_series(0, 5) n;
select t.ok(t.nao(t.de(2, format('update public.personagem_dano set personagem_id = %L where personagem_id = %L returning letal::text', t.p(3), t.p(2)))), 'nem leva a linha para o personagem de outro');

-- O que se apaga. A conta que marcou sai, e o dano fica; o personagem sai, e leva a linha.
select t.ok(t.de(1, 'select public.excluir_minha_conta()::text') = '', 'o Mestre que marcou apaga a própria conta');
select t.ok((select (nao_letal, letal, agravado) = (2, 3, 4) and definido_por is null from public.personagem_dano where personagem_id = t.p(1)), 'o dano fica, sem dizer quem marcou');
select t.ok(t.de(2, format('delete from public.personagens where id = %L returning nome', t.p(1))) = '', 'o dono apaga o personagem');
select t.ok(not exists (select 1 from public.personagem_dano where personagem_id = t.p(1)), 'e a linha vai junto');
select t.ok(t.de(2, 'select public.excluir_minha_conta()::text') = '', 'o dono, que marcou o dele, apaga a conta');
select t.ok(not exists (select 1 from public.personagem_dano), 'e não sobra linha');
delete from public.mesas where id = 'dddddddd-0000-0000-0000-000000000005';
drop table recusas;
drop function t.marca(int, int, text), t.ve(int, int), t.na_mesa(int, int), t.nao(text), t.p(int);
