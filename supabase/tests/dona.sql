-- A prova de `admin-dona.sql`. A conta 9, do `site.sh`, é a dona; a 1 é admin comum; a 2 e a 3, comuns.
\set ON_ERROR_STOP on
insert into auth.users (id) select t.u(n) from generate_series(1, 3) n on conflict do nothing;
select t.ok((select string_agg(right(user_id::text, 1), '') from public.admins where dona) = '9', 'a dona é a única que havia');
select t.ok(t.de(9, format('select public.admin_definir_admin(%L, true)::text', t.u(1))) = 'true', 'a dona promove');
select t.ok((select not dona from public.admins where user_id = t.u(1)), 'e o promovido não é dona');

-- Quem é a dona, só para admin.
select t.ok(t.de(n, 'select public.admin_conta_dona()') = t.u(9)::text, format('a conta %s sabe', n)) from unnest(array[1, 9]) n;
select t.ok(t.de(2, 'select public.admin_conta_dona()') is null, 'a comum recebe nulo');
select t.ok(t.de(0, 'select public.admin_conta_dona()') like '42501: %', 'quem não entrou não pergunta');

-- Ninguém a tira nem a apaga, nem ela mesma.
select t.ok(t.de(1, format('select public.admin_definir_admin(%L, false)', t.u(9))) = 'PT409: conta_dona', 'outro admin não a tira');
select t.ok(t.de(1, format('select public.admin_excluir_conta(%L)', t.u(9))) = 'PT409: conta_dona', 'nem apaga a conta');
select t.ok(t.de(9, 'select public.excluir_minha_conta()') = 'PT409: conta_dona', 'nem ela mesma');
select t.ok(t.de(9, format('select public.admin_definir_admin(%L, false)', t.u(9))) = 'PT409: a_si_mesmo', 'nem se tira');
do $$ begin
  delete from auth.users where id = t.u(9);
  raise exception 'FALHOU: apagar a conta por fora';
exception when sqlstate 'PT409' then null; end $$;
select t.ok((select dona from public.admins where user_id = t.u(9)) and exists (select 1 from auth.users where id = t.u(9)), 'ela segue inteira');

-- A marca não se muda pelo site, e não há duas.
select t.ok(t.de(n, 'update public.admins set dona = true returning user_id::text') is null, format('a conta %s não se marca', n)) from unnest(array[1, 2, 9]) n;
select t.ok(t.de(1, format('insert into public.admins values (%L, true)', t.u(2))) like '42501: %', 'nem marca outra');
do $$ begin
  update public.admins set dona = true where user_id = t.u(1);
  raise exception 'FALHOU: duas donas';
exception when unique_violation then null; end $$;

-- A senha: só a dona, com as recusas de sempre.
create function t.senha(n int, p_conta int, p text) returns text language sql as $$
  select t.de(n, format('select public.admin_definir_senha(%L, %L)', t.u(p_conta), p)) $$;
create function t.vale(p_conta int, p text) returns boolean language sql as $$
  select coalesce(encrypted_password = extensions.crypt(p, encrypted_password), false) from auth.users where id = t.u(p_conta) $$;
select t.ok(t.senha(n, c, 'segredo1') = 'P0001: só a conta dona do site define a senha de outra conta', format('o admin comum: %s', c)) from unnest(array[1]) n, unnest(array[9, 1, 2]) c;
select t.ok(t.senha(n, 2, 'segredo1') = 'P0001: nao permitido', format('a conta %s', n)) from unnest(array[0, 2, 3]) n;
select t.ok(not exists (select 1 from auth.users where encrypted_password is not null), 'nenhuma senha mudou');
select t.ok(t.senha(9, 2, 'segredo1') = '', 'a dona define');
select t.ok(t.vale(2, 'segredo1') and not t.vale(2, 'outra') and not t.vale(1, 'segredo1'), 'e é a senha daquela conta, e só dela');
select t.ok(t.senha(9, 2, 'curta') = 'P0001: senha curta (min. 6)' and t.senha(9, 99, 'segredo1') = 'P0001: conta nao encontrada', 'as recusas de antes');
drop function t.senha(int, int, text), t.vale(int, text);
delete from public.admin_mudancas;
delete from auth.users where id in (select t.u(n) from generate_series(1, 3) n);
