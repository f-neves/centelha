-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas da lista das imagens órfãs (grid-orfas.sql), depois do `balde.sql` (usa as funções
-- `t.*` de antes). Roda como dono, com `-v` em `orfas_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-8888-0000-0000-000000000001'''
\set saiu     '''aaaaaaaa-8888-0000-0000-000000000002'''
\set novo     '''aaaaaaaa-8888-0000-0000-000000000003'''
\set mesa     '''bbbbbbbb-8888-0000-0000-000000000001'''
\set mapa     '''cccccccc-8888-0000-0000-000000000001'''
\set vivo     '''dddddddd-8888-0000-0000-000000000001'''
\set fim      '''dddddddd-8888-0000-0000-000000000002'''
\set semdono  '''dddddddd-8888-0000-0000-000000000003'''
\set apagado  '''dddddddd-8888-0000-0000-000000000004'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:saiu), (:novo);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa das órfãs', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :saiu, 'mestre'), (:mesa, :novo, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:vivo, :mesa, :mapa, :mestre), t.combate(:fim, :mesa, :mapa, :mestre),
  t.combate(:semdono, :mesa, :mapa, :saiu), t.combate(:apagado, :mesa, :mapa, :mestre);

create or replace function t.guarda(p_nome text, p_horas int, p_balde text default 'grid-pecas') returns void language sql as $$
  insert into storage.objects (bucket_id, name, metadata, created_at)
  values (p_balde, p_nome, '{"size":1000,"mimetype":"image/webp"}', now() - make_interval(hours => p_horas))
$$;

-- As que ficam.
select t.guarda(t.imagem(:vivo, 1), 90);               -- em uso
select t.guarda(t.imagem(:vivo, 2), 90);               -- sem uso, com o Mestre no lugar
select t.guarda(t.imagem(:fim, 1), 90);                -- sem uso, no combate encerrado
select t.guarda(t.imagem(:semdono, 1), 90);            -- de quem saiu, mas em uso
select t.guarda(t.imagem(:semdono, 2), 90);            -- de quem saiu, mas o grupo a vê numa marca
select t.guarda(t.imagem(:semdono, 3), 23);            -- de quem saiu, recente
select t.guarda(t.imagem(:apagado, 1), 23);            -- do combate apagado, recente
select t.guarda(t.imagem(:apagado, 2), 90, 'mesa');    -- de outro balde
select t.guarda('solta.webp', 90);                     -- fora da forma
select t.guarda(:apagado || '/lobo.webp', 90);
-- As órfãs.
select t.guarda(t.imagem(:apagado, 3), 50);
select t.guarda(t.imagem(:semdono, 4), 70);
select t.guarda(t.imagem(:apagado, 4), 25);
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, arte_modo, arte_ref) values
  (:vivo, 1, 11, 'outra', t.imagem(:vivo, 1)), (:semdono, 1, 11, 'outra', t.imagem(:semdono, 1));
insert into public.grid_vista (combate_id, audiencia) values (:semdono, 'jogadores') on conflict do nothing;
insert into public.grid_vista_peca (combate_id, audiencia, numero, arte) values (:semdono, 'jogadores', 12, t.imagem(:semdono, 2));
select t.encerra(:mestre, :fim, true);

-- Antes de o Mestre sair e de o combate ser apagado, nada é órfão.
select t.ok(public.grid_imagens_orfas(100) = '{}', 'com os combates vivos e os Mestres no lugar, nada é órfão');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :saiu;
delete from public.grid_combate where id = :apagado;

create or replace function t.as_orfas() returns text[] language sql as $$
  select array[t.imagem('dddddddd-8888-0000-0000-000000000003', 4), t.imagem('dddddddd-8888-0000-0000-000000000004', 3),
    t.imagem('dddddddd-8888-0000-0000-000000000004', 4)]
$$;
select t.ok(public.grid_imagens_orfas(100) = t.as_orfas(), 'só as três órfãs, da mais antiga à mais nova');
select t.ok(public.grid_imagens_orfas(2) = (t.as_orfas())[1:2], 'o limite corta pelas mais antigas');
select t.ok(public.grid_imagens_orfas(x.n) = '{}', 'sem limite que valha, nada')
  from (values (0), (-1), (null)) x(n);

-- Quem abriu saiu da mesa de vez: o mesmo que virar jogador. Se volta, a pasta é dele de novo.
delete from public.mesa_membros where mesa_id = :mesa and user_id = :saiu;
select t.ok(public.grid_imagens_orfas(100) = t.as_orfas(), 'o Mestre que saiu da mesa também não alcança a pasta');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :saiu, 'mestre');
select t.ok(public.grid_imagens_orfas(100) = (t.as_orfas())[2:3], 'o Mestre que volta tem as imagens de volta');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :saiu;

-- Só o servidor pergunta.
select t.ok(t.pergunta(x.quem, 'public.grid_imagens_orfas(100)') like '42501:%', 'não responde a ' || x.nome)
  from (values (:mestre::uuid, 'o Mestre'), (null::uuid, 'quem não entrou')) x(quem, nome);
set role service_role;
select t.ok(cardinality(public.grid_imagens_orfas(100)) = 3, 'responde ao servidor');
reset role;

-- Um erro plantado em cada condição: a lista tem de mudar, senão a prova não a vê.
do $do$
declare inteira text := pg_get_functiondef('public.grid_imagens_orfas(integer)'::regprocedure); e record;
begin
  for e in select * from (values
    ('i.bucket_id = ''grid-pecas'' and ', ''),
    ('interval ''24 hours''', 'interval '' 1 hour'''),
    ('on s.combate = o.combate', 'on s.combate is not distinct from o.combate'),
    ('left join public.grid_combate', 'join public.grid_combate'),
    ('not public.grid_eh_mestre(c.mesa_id, c.mestre_id)', 'true'),
    ('not public.grid_eh_mestre(c.mesa_id, c.mestre_id)', 'false'),
    ('not exists (select 1 from public.grid_aparencia', 'true or exists (select 1 from public.grid_aparencia'),
    ('not exists (select 1 from public.grid_vista_peca', 'true or exists (select 1 from public.grid_vista_peca'),
    ('order by o.created_at, o.name', 'order by o.created_at desc, o.name'),
    ('order by x.created_at, x.name', 'order by x.name desc')) x(certo, errado)
  loop
    if strpos(inteira, e.certo) = 0 then raise exception 'trecho ausente: %', e.certo; end if;
    execute replace(inteira, e.certo, e.errado);
    if public.grid_imagens_orfas(100) = t.as_orfas() and public.grid_imagens_orfas(2) = (t.as_orfas())[1:2] then
      raise exception 'FALHOU: a prova não vê o erro em: %', e.certo;
    end if;
  end loop;
  execute inteira;
end $do$;
select t.ok(public.grid_imagens_orfas(100) = t.as_orfas(), 'e a função volta inteira');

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
