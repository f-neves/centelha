-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da lista das imagens órfãs (grid-orfas.sql), depois do `balde.sql` (usa as funções
-- `t.*` de antes). Roda como dono, com `-v` em `orfas_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-8888-0000-0000-000000000001'''
\set saiu     '''aaaaaaaa-8888-0000-0000-000000000002'''
\set mesa     '''bbbbbbbb-8888-0000-0000-000000000001'''
\set mapa     '''cccccccc-8888-0000-0000-000000000001'''
\set vivo     '''dddddddd-8888-0000-0000-000000000001'''
\set fim      '''dddddddd-8888-0000-0000-000000000002'''
\set semdono  '''dddddddd-8888-0000-0000-000000000003'''
\set apagado  '''dddddddd-8888-0000-0000-000000000004'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:saiu);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa das órfãs', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :saiu, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:vivo, :mesa, :mapa, :mestre), t.combate(:fim, :mesa, :mapa, :mestre),
  t.combate(:semdono, :mesa, :mapa, :saiu), t.combate(:apagado, :mesa, :mapa, :mestre);

create or replace function t.guarda(p_nome text, p_horas int, p_balde text default 'grid-pecas') returns void language sql as $$
  insert into storage.objects (bucket_id, name, metadata, created_at)
  values (p_balde, p_nome, '{"size":1000,"mimetype":"image/webp"}', now() - make_interval(hours => p_horas))
$$;

-- As que ficam.
select t.guarda(t.imagem(:vivo, 1), 90);               -- em uso
select t.guarda(t.imagem(:vivo, 2), 90);               -- sem uso
select t.guarda(t.imagem(:fim, 1), 90);                -- sem uso, no combate encerrado
select t.guarda(t.imagem(:semdono, 1), 90);            -- sem uso, no combate de quem saiu
select t.guarda(t.imagem(:apagado, 1), 23);            -- do combate apagado, recente
select t.guarda(t.imagem(:apagado, 2), 90, 'mesa');    -- de outro balde
select t.guarda('solta.webp', 90);                     -- fora da forma
select t.guarda(:apagado || '/lobo.webp', 90);
-- As órfãs, postas fora de ordem.
select t.guarda(t.imagem(:apagado, 3), 50);
select t.guarda(t.imagem(:apagado, 5), 70);
select t.guarda(t.imagem(:apagado, 4), 25);
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, arte_modo, arte_ref) values
  (:vivo, 1, 11, 'outra', t.imagem(:vivo, 1));
select t.encerra(:mestre, :fim, true);
delete from public.mesa_membros where mesa_id = :mesa and user_id = :saiu;

select t.ok(public.grid_imagens_orfas(100) = '{}', 'com os combates no banco, nada é órfão, nem o de quem saiu da mesa');
delete from public.grid_combate where id = :apagado;

create or replace function t.as_orfas() returns text[] language sql as $$
  select array[t.imagem('dddddddd-8888-0000-0000-000000000004', 5), t.imagem('dddddddd-8888-0000-0000-000000000004', 3),
    t.imagem('dddddddd-8888-0000-0000-000000000004', 4)]
$$;
select t.ok(public.grid_imagens_orfas(100) = t.as_orfas(), 'só as três do combate apagado, da mais antiga à mais nova');
select t.ok(public.grid_imagens_orfas(2) = (t.as_orfas())[1:2], 'o limite corta pelas mais antigas');
select t.ok(public.grid_imagens_orfas(x.n) = '{}', 'sem limite que valha, nada')
  from (values (0), (-1), (null)) x(n);

-- Só o servidor pergunta.
select t.ok(t.pergunta(x.quem, 'public.grid_imagens_orfas(100)') like '42501:%', 'não responde a ' || x.nome)
  from (values (:mestre::uuid, 'o Mestre'), (null::uuid, 'quem não entrou')) x(quem, nome);
set role service_role;
select t.ok(cardinality(public.grid_imagens_orfas(100)) = 3, 'responde ao servidor');
reset role;

-- O teto de 100 por vez.
select t.guarda(t.imagem(:apagado, n), 200) from generate_series(1001, 1150) n;
select t.ok(cardinality(public.grid_imagens_orfas(100000)) = 100, 'no máximo 100 por vez');

\i :volta_sql
select t.ok(to_regprocedure('public.grid_imagens_orfas(integer)') is null, 'a volta tira a função');
\i :orfas_sql
select t.ok(cardinality(public.grid_imagens_orfas(100)) = 100, 'aplicar de novo a devolve');

select set_config('storage.allow_delete_query', 'true', false);
delete from storage.objects where bucket_id = 'grid-pecas' or name like 'dddddddd-8888-%';
select set_config('storage.allow_delete_query', 'false', false);
delete from public.mesas where id = :mesa;
