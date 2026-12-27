-- A prova de `admin-promover.sql` e de `admin-ultimo.sql`. A conta 1 é admin; as outras, comuns. A 9, do `site.sh`, é o
-- admin que fica entre uma prova e outra, porque o último não sai.
\set ON_ERROR_STOP on
insert into auth.users (id) select t.u(n) from generate_series(1, 5) n on conflict do nothing;
insert into public.admins values (t.u(1));
delete from public.admins where user_id = t.u(9);
create function t.define(n int, p_conta int, p_admin boolean) returns text language sql as $$
  select t.de(n, format('select public.admin_definir_admin(%L, %L)::text', t.u(p_conta), p_admin)) $$;
create function t.admins() returns text language sql as $$
  select coalesce(string_agg(right(user_id::text, 1), '' order by user_id), '') from public.admins $$;
create function t.historico() returns text language sql as $$
  select coalesce(string_agg(right(feito_por::text, 1) || case when virou_admin then '+' else '-' end || right(conta::text, 1), ' ' order by id), '') from public.admin_mudancas $$;

-- Quem não é admin, com a conta que for: a mesma recusa, exista ou não a conta.
select t.ok(t.define(0, c, a) like '42501: %', format('quem não entrou: %s %s', c, a)) from unnest(array[1, 2, 99]) c, unnest(array[true, false]) a;
select t.ok(t.define(2, c, a) = '42501: sem_permissao', format('a conta comum: %s %s', c, a)) from unnest(array[1, 2, 99]) c, unnest(array[true, false]) a;
select t.ok(t.de(2, 'select public.admin_definir_admin(null, null)') = '42501: sem_permissao', 'nem o pedido torto conta mais');
-- Sem conta na sessão, mesmo no papel de quem entrou.
set role authenticated;
select public.eh_admin() as sem_conta \gset
reset role;
select t.ok(not :'sem_conta'::boolean, 'sem sessão não há admin');

-- Os pedidos tortos do admin.
select t.ok(t.define(1, 99, a) = 'PT404: conta_inexistente', 'a conta que não existe') from unnest(array[true, false]) a;
select t.ok(t.de(1, q) = '22023: pedido_invalido', q)
  from unnest(array['select public.admin_definir_admin(null, true)', format('select public.admin_definir_admin(%L, null)', t.u(2))]) q;
-- O único não se tira.
select t.ok(t.define(1, 1, false) = 'PT409: ultimo_admin', 'o único admin');
select t.ok(t.define(1, 1, true) = 'false' and t.define(1, 2, false) = 'false', 'o que já é assim não é erro');
select t.ok(t.admins() = '1' and t.historico() = '', 'até aqui, nada mudou');

-- Promover, repetir, e o promovido vale na hora.
select t.ok(t.define(1, 2, true) = 'true', 'promove');
select t.ok(t.define(1, 2, true) = 'false', 'e repete');
select t.ok(t.admins() = '12' and t.historico() = '1+2', 'uma linha só no histórico');
select t.ok(t.define(1, 1, false) = 'PT409: a_si_mesmo', 'havendo outro, ainda não se tira');
select t.ok(t.define(2, 3, true) = 'true' and t.define(2, 1, false) = 'true', 'o promovido promove, e tira quem o promoveu');
select t.ok(t.define(1, 2, false) = '42501: sem_permissao', 'quem saiu não muda mais nada');
select t.ok(t.define(2, 3, false) = 'true' and t.define(2, 3, false) = 'false' and t.define(2, 2, false) = 'PT409: ultimo_admin', 'e de novo sobra um');
select t.ok(t.admins() = '2' and t.historico() = '1+2 2+3 2-1 2-3', 'o histórico inteiro');
select t.ok((select bool_and(em = now() or em > now() - interval '1 minute') from public.admin_mudancas), 'com a hora');

-- Quem lê o histórico, e que ninguém escreve nele nem em `admins`.
select t.ok(t.de(2, 'select count(*) from public.admin_mudancas') = '4', 'o admin lê');
select t.ok(t.de(3, 'select count(*) from public.admin_mudancas') = '0', 'a conta comum não vê linha');
select t.ok(t.de(0, 'select count(*) from public.admin_mudancas') like '42501: %', 'quem não entrou não lê');
select t.ok(t.de(n, q) like '42501: %', format('a conta %s não escreve no histórico: %s', n, q)) from unnest(array[0, 2, 3]) n, unnest(array[
  format('insert into public.admin_mudancas (feito_por, conta, virou_admin) values (%L, %L, true)', t.u(2), t.u(3)),
  'update public.admin_mudancas set virou_admin = false', 'delete from public.admin_mudancas', 'truncate public.admin_mudancas']) q;
select t.ok(t.de(n, format('insert into public.admins values (%L)', t.u(n))) like '42501: %', format('a conta %s não se põe em admins', n)) from unnest(array[3, 4]) n;
select t.ok(t.de(2, format('insert into public.admins values (%L)', t.u(3))) like '42501: %', 'nem o admin grava direto');
select t.ok(t.de(n, 'delete from public.admins returning user_id::text') is null, format('a conta %s não apaga admins', n)) from unnest(array[2, 3]) n;
select t.ok(t.admins() = '2', 'e admins é o mesmo');

-- A conta apagada sai de `admins`; o histórico dela fica.
select t.ok(t.define(2, 4, true) = 'true', 'promove a 4');
delete from auth.users where id = t.u(4);
select t.ok(t.admins() = '2' and t.historico() like '% 2+4' and t.define(2, 4, true) = 'PT404: conta_inexistente', 'a conta apagada');

-- O único não apaga a própria conta, por nenhum caminho; com outro, apaga.
select t.ok(t.de(2, q) = 'PT409: ultimo_admin', q) from unnest(array['select public.excluir_minha_conta()', format('select public.admin_excluir_conta(%L)', t.u(2))]) q;
do $$ begin
  delete from public.admins;
  raise exception 'FALHOU: nem o SQL apaga o último';
exception when sqlstate 'PT409' then null; end $$;
do $$ begin
  delete from auth.users where id = t.u(2);
  raise exception 'FALHOU: nem apagar a conta por fora';
exception when sqlstate 'PT409' then null; end $$;
select t.ok(t.admins() = '2' and exists (select 1 from auth.users where id = t.u(2)), 'e ele continua lá, com a conta');
select t.ok(t.de(3, 'select public.excluir_minha_conta()') = '', 'a conta comum se apaga como antes');
select t.ok(not exists (select 1 from auth.users where id = t.u(3)), 'e sai');
select t.ok(t.define(2, 5, true) = 'true' and t.de(2, 'select public.excluir_minha_conta()') = '' and t.admins() = '5', 'com outro admin, ele se apaga');
insert into auth.users (id) values (t.u(2)); insert into public.admins values (t.u(2));
select t.ok(t.de(2, format('select public.admin_excluir_conta(%L)', t.u(5))) = '' and t.admins() = '2', 'e um admin apaga a conta de outro');
do $$ begin
  insert into public.admins values (t.u(1)); delete from public.admins;
  raise exception 'FALHOU: todos de uma vez';
exception when sqlstate 'PT409' then null; end $$;
insert into public.admins values (t.u(9));
delete from public.admin_mudancas;
delete from auth.users where id in (select t.u(n) from generate_series(1, 5) n);
drop function t.define(int, int, boolean), t.admins(), t.historico();
