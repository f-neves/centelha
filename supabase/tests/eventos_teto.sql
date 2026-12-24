-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do teto de eventos por intenção (grid-eventos-teto.sql), depois do `encerrar.sql` (usa
-- as funções `t.*` de lá). Roda como dono, com `-v` em `teto_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre '''aaaaaaaa-aaaa-0000-0000-000000000001'''
\set mesa   '''bbbbbbbb-aaaa-0000-0000-000000000001'''
\set mapa   '''cccccccc-aaaa-0000-0000-000000000001'''
\set c1     '''dddddddd-aaaa-0000-0000-000000000001'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do teto', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :mestre, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:c1, :mesa, :mapa, :mestre);

-- Uma intenção com `n` eventos, no lance em que o combate está.
create or replace function t.lote(n integer) returns jsonb language sql as $$
  select public.grid_anexar_eventos(c.id, c.seq, c.mestre_id, gen_random_uuid(),
      (select coalesce(jsonb_agg(jsonb_build_object('v', 1, 'seq', c.seq + i, 'tipo', 'ordem', 'peca', i) order by i), '[]')
         from generate_series(1, n) i),
      'BAUG', '1111111111111111', false)
    from public.grid_combate c where c.id = 'dddddddd-aaaa-0000-0000-000000000001'
$$;
create or replace function t.onde() returns text language sql as $$
  select c.seq || ' ' || (select count(*) from public.grid_evento e where e.combate_id = c.id)
    from public.grid_combate c where c.id = 'dddddddd-aaaa-0000-0000-000000000001'
$$;

select t.erro('select t.lote(1101)', '22023');
select t.erro('select t.lote(0)', '22023');
select t.ok(t.onde() = '0 0', 'a recusa não grava nada');
select t.ok((t.lote(1100)->>'seq')::int = 1100, '1.100 eventos entram');
select t.ok(t.onde() = '1100 1100', 'e todos ficam gravados');

-- A volta traz o teto de 256 e deixa o que está gravado; a migração de novo sobe outra vez.
\i :volta_sql
select t.erro('select t.lote(257)', '22023');
select t.ok((t.lote(256)->>'seq')::int = 1356, 'depois da volta, 256 entram');
\i :teto_sql
\i :teto_sql
select t.ok((t.lote(257)->>'seq')::int = 1613, 'com a migração de novo, 257 entram');
select t.ok(t.onde() = '1613 1613', 'tudo gravado em sequência');
