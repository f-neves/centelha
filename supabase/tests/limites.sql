-- A prova de `mesa-limites.sql`. A conta 1 é o Mestre, a 2 joga, a 3 é estranha.
\set ON_ERROR_STOP on
insert into auth.users (id) select t.u(n) from generate_series(1, 3) n on conflict do nothing;
insert into public.mesas (id, nome, mestre_id, xp_inicial) values ('bbbbbbbb-0000-0000-0000-000000000001', 'Limites', t.u(1), 7);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  ('bbbbbbbb-0000-0000-0000-000000000001', t.u(1), 'mestre'), ('bbbbbbbb-0000-0000-0000-000000000001', t.u(2), 'jogador');
create function t.grava(n int, p text) returns text language sql as $$
  select t.de(n, format('update public.mesas set limites_criacao = %L where id = %L returning coalesce(limites_criacao::text, ''nulo'')', p, 'bbbbbbbb-0000-0000-0000-000000000001'))
$$;
create function t.le(n int) returns text language sql as $$
  select t.de(n, $q$select coalesce(limites_criacao::text, 'nulo') from public.mesas where id = 'bbbbbbbb-0000-0000-0000-000000000001'$q$)
$$;
select t.ok(t.le(1) = 'nulo', 'a mesa nova não tem limite');

-- As formas que valem, e as que não.
select t.ok(t.grava(1, x)::jsonb = x::jsonb, format('vale: %s', x))
  from unnest(array['{}', '{"atributo":0}', '{"habilidade":12}', '{"centelha":10}', '{"atributo":4,"centelha":3}', '{"atributo":5,"habilidade":6,"centelha":7}']) x;
select t.ok(t.grava(1, x) like '23514: %mesas_limites_criacao_check%', format('não vale: %s, deu %s', x, t.grava(1, x)))
  from unnest(array['[]', '["atributo"]', 'null', '4', '"atributo"', 'true', '{"atributo":13}', '{"atributo":-1}', '{"atributo":4.5}', '{"atributo":4.0}',
    '{"atributo":100}', '{"atributo":"4"}', '{"atributo":null}', '{"atributo":[4]}', '{"atributo":{"a":1}}', '{"atributo":true}', '{"habilidade":13}',
    '{"habilidade":null}', '{"centelha":13}', '{"centelha":"1"}', '{"atributo":4,"outra":1}', '{"Atributo":4}', '{"atributo":4,"habilidade":5,"centelha":99}']) x;
select t.ok(t.le(1)::jsonb = '{"atributo":5,"habilidade":6,"centelha":7}', 'a forma errada não muda o que está');

-- Quem lê e quem grava: os mesmos do `xp_inicial`.
select t.ok(t.le(2) = t.le(1), 'o jogador da mesa lê');
select t.ok(t.le(3) is null and t.le(0) is null, 'o estranho e quem não entrou não leem');
select t.ok(t.grava(n, '{"atributo":1}') is null, format('a conta %s não grava', n)) from unnest(array[2, 3, 0]) n;
select t.ok(t.de(n, $q$update public.mesas set xp_inicial = 99 returning xp_inicial::text$q$) is null, format('como no xp_inicial: %s', n)) from unnest(array[2, 3, 0]) n;
select t.ok((select limites_criacao = '{"atributo":5,"habilidade":6,"centelha":7}' and xp_inicial = 7 from public.mesas where id = 'bbbbbbbb-0000-0000-0000-000000000001'), 'e nada mudou');
select t.ok(t.grava(1, null) = 'nulo', 'o Mestre tira os limites');
delete from public.mesas where id = 'bbbbbbbb-0000-0000-0000-000000000001';
drop function t.grava(int, text), t.le(int);
