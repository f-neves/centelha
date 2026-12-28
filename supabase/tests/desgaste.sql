-- A prova de `personagem-desgaste.sql`. A conta 1 é o Mestre, a 2, o dono do personagem, a 3, colega de mesa, a 4, estranha,
-- e a 5, o Mestre de outra mesa. A 0 não entrou.
\set ON_ERROR_STOP on
insert into auth.users (id) select t.u(n) from generate_series(1, 5) n on conflict do nothing;
insert into public.mesas (id, nome, mestre_id) values ('dddddddd-0000-0000-0000-000000000001', 'Desgaste', t.u(1)), ('dddddddd-0000-0000-0000-000000000005', 'Outra', t.u(5));
insert into public.mesa_membros (mesa_id, user_id, papel) values
  ('dddddddd-0000-0000-0000-000000000001', t.u(1), 'mestre'), ('dddddddd-0000-0000-0000-000000000001', t.u(2), 'jogador'),
  ('dddddddd-0000-0000-0000-000000000001', t.u(3), 'jogador'), ('dddddddd-0000-0000-0000-000000000005', t.u(5), 'mestre');
create function t.p(n int) returns uuid language sql immutable as $$ select ('eeeeeeee-0000-0000-0000-' || lpad(n::text, 12, '0'))::uuid $$;
-- O personagem 1 está na mesa; o 2, da mesma conta, não tem mesa; o 3 é do colega.
insert into public.personagens (id, dono_id, mesa_id) values (t.p(1), t.u(2), 'dddddddd-0000-0000-0000-000000000001'), (t.p(2), t.u(2), null),
  (t.p(3), t.u(3), 'dddddddd-0000-0000-0000-000000000001');
-- O upsert como o PostgREST o escreve: repete as duas colunas e devolve o degrau.
create function t.marca(n int, p int, d text) returns text language sql as $$
  select t.de(n, format('insert into public.personagem_desgaste (personagem_id, degrau) values (%L, %s) on conflict (personagem_id)
    do update set personagem_id = excluded.personagem_id, degrau = excluded.degrau returning degrau::text', t.p(p), d))
$$;
create function t.ve(n int, p int) returns text language sql as $$
  select t.de(n, format('select degrau::text from public.personagem_desgaste where personagem_id = %L', t.p(p)))
$$;
create function t.nao(r text) returns boolean language sql as $$ select coalesce(r, '') like '42501: %' $$;

-- Quem grava, em cada estado da ficha. Quem não pode ouve a recusa, com linha e sem linha.
select t.ok(t.ve(2, 1) is null, 'sem marcar, não há linha');
select t.ok(t.nao(t.marca(n, 1, '1')), format('sem linha, a conta %s não grava', n)) from unnest(array[3, 4, 5, 0]) n;
select t.ok(t.marca(2, 1, '1') = '1', 'o dono marca no rascunho');
update public.personagens set status = 'enviado' where id = t.p(1);
select t.ok(t.marca(2, 1, '2') = '2', 'e com a ficha enviada');
update public.personagens set status = 'aprovado' where id = t.p(1);
select t.ok(t.marca(2, 1, '3') = '3', 'e com a ficha aprovada');
select t.ok(t.de(2, format('update public.personagens set nome = %L where id = %L returning nome', 'x', t.p(1))) is null, 'a ficha aprovada, ele não edita');
select t.ok(t.marca(1, 1, '4') = '4', 'o Mestre marca');
select t.ok(t.nao(t.marca(n, 1, '0')), format('com linha, a conta %s não grava', n)) from unnest(array[3, 4, 5, 0]) n;
select t.ok(t.de(n, format('update public.personagem_desgaste set degrau = 0 where personagem_id = %L returning degrau::text', t.p(1))) is null, format('nem por update: %s', n)) from unnest(array[3, 4, 5]) n;
select t.ok(t.ve(2, 1) = '4', 'e nada mudou');
select t.ok(t.nao(t.marca(2, 99, '1')), 'o personagem que não existe dá a mesma recusa');

-- As formas. O zero se grava como linha.
select t.ok(t.marca(2, 1, d::text) = d::text, format('vale %s', d)) from generate_series(0, 4) d;
select t.ok(t.marca(2, 1, d) like '23514: %personagem_desgaste_degrau_check%', format('não vale %s', d)) from unnest(array['-1', '5', '100']) d;
select t.ok(t.marca(2, 1, 'null') like '23502: %', 'nem nulo');

-- Quem lê: quem lê a ficha. O colega só a do personagem pronto da mesa, e nem assim grava.
select t.ok(t.ve(1, 1) = '4' and t.ve(2, 1) = '4', 'o Mestre e o dono leem');
select t.ok(t.ve(n, 1) is null, format('a conta %s não lê', n)) from unnest(array[3, 4, 5]) n;
select t.ok(t.nao(t.ve(0, 1)), 'quem não entrou ouve a recusa');
update public.personagens set vaga = 'guerreiro' where id = t.p(1);
select t.ok(t.ve(3, 1) = '4' and t.ve(4, 1) is null, 'o pronto da mesa, o colega lê, e o estranho não');
select t.ok(t.nao(t.marca(3, 1, '0')), 'e o colega não grava');
select t.ok(t.ve(n, 1) is not null = (t.de(n, format('select id::text from public.personagens where id = %L', t.p(1))) is not null), format('lê o Desgaste quem lê a ficha: %s', n)) from generate_series(1, 5) n;
update public.personagens set vaga = null where id = t.p(1);

-- Sem mesa, e quando ele troca de mesa.
select t.ok(t.marca(2, 2, '2') = '2' and t.ve(2, 2) = '2', 'sem mesa, o dono marca e lê');
select t.ok(t.nao(t.marca(1, 2, '0')) and t.ve(1, 2) is null, 'e o Mestre, não');
update public.personagens set mesa_id = 'dddddddd-0000-0000-0000-000000000005' where id = t.p(1);
select t.ok(t.nao(t.marca(1, 1, '0')) and t.ve(1, 1) is null, 'fora da mesa dele, o Mestre de antes não grava nem lê');
select t.ok(t.ve(5, 1) = '4' and t.marca(5, 1, '1') = '1', 'e o da mesa nova acha o valor e grava');
update public.personagens set mesa_id = 'dddddddd-0000-0000-0000-000000000001' where id = t.p(1);

-- O que é do banco, e o que ninguém do site faz.
update public.personagem_desgaste set atualizado_em = '2000-01-01', definido_por = null where personagem_id = t.p(1);
select t.ok(t.marca(1, 1, '2') = '2', 'o Mestre marca de novo');
select t.ok((select definido_por = t.u(1) and atualizado_em > now() - interval '1 minute' from public.personagem_desgaste where personagem_id = t.p(1)), 'o banco anota quem marcou e quando');
select t.ok(t.nao(t.de(2, format('update public.personagem_desgaste set definido_por = %L where personagem_id = %L returning degrau::text', t.u(3), t.p(1)))), 'o dono não escolhe quem marcou');
select t.ok(t.nao(t.de(2, format('update public.personagem_desgaste set atualizado_em = now() where personagem_id = %L returning degrau::text', t.p(1)))), 'nem quando');
select t.ok(t.nao(t.de(n, format('delete from public.personagem_desgaste where personagem_id = %L returning degrau::text', t.p(1)))), format('a conta %s não apaga', n)) from generate_series(0, 5) n;
select t.ok(t.nao(t.de(2, format('update public.personagem_desgaste set personagem_id = %L where personagem_id = %L returning degrau::text', t.p(3), t.p(2)))), 'nem leva a linha para o personagem de outro');

-- O que se apaga. A conta que marcou sai, e o Desgaste fica; o personagem sai, e leva a linha.
select t.ok(t.de(1, 'select public.excluir_minha_conta()::text') = '', 'o Mestre que marcou apaga a própria conta');
select t.ok((select degrau = 2 and definido_por is null from public.personagem_desgaste where personagem_id = t.p(1)), 'o Desgaste fica, sem dizer quem marcou');
select t.ok(t.de(2, format('delete from public.personagens where id = %L returning nome', t.p(1))) = '', 'o dono apaga o personagem');
select t.ok(not exists (select 1 from public.personagem_desgaste where personagem_id = t.p(1)), 'e a linha vai junto');
select t.ok(t.de(2, 'select public.excluir_minha_conta()::text') = '', 'o dono, que marcou o dele, apaga a conta');
select t.ok(not exists (select 1 from public.personagem_desgaste), 'e não sobra linha');
delete from public.mesas where id = 'dddddddd-0000-0000-0000-000000000005';
drop function t.marca(int, int, text), t.ve(int, int), t.nao(text), t.p(int);
