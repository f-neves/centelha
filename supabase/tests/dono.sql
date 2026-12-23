-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do dono da peça (grid-dono.sql), depois do `encerrar.sql` (usa as funções
-- `t.*` de lá). Roda como dono, com `-v` em `dono_sql` e `volta_sql`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre   '''aaaaaaaa-9999-0000-0000-000000000001'''
\set ja       '''aaaaaaaa-9999-0000-0000-000000000002'''
\set jb       '''aaaaaaaa-9999-0000-0000-000000000003'''
\set jc       '''aaaaaaaa-9999-0000-0000-000000000004'''
\set mesa     '''bbbbbbbb-9999-0000-0000-000000000001'''
\set mesab    '''bbbbbbbb-9999-0000-0000-000000000002'''
\set mapa     '''cccccccc-9999-0000-0000-000000000001'''
\set mapab    '''cccccccc-9999-0000-0000-000000000002'''
\set c1       '''dddddddd-9999-0000-0000-000000000001'''
\set c2       '''dddddddd-9999-0000-0000-000000000002'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:ja), (:jb), (:jc);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do dono', :mestre), (:mesab, 'Outra', :mestre);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa, :jb, 'jogador'), (:mesab, :jc, 'jogador'), (:mesab, :ja, 'jogador'), (:mesab, :jb, 'jogador');
insert into public.grid_jogador (mesa_id, n, usuario) values (:mesa, 1, :ja), (:mesa, 2, :jb), (:mesab, 3, :jc), (:mesab, 4, :ja);
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values
  (:mapa, :mesa, 'Sala', '{"v":4}', :mestre), (:mapab, :mesab, 'Sala', '{"v":4}', :mestre);
-- A outra mesa também tem combate: o N dela não pode valer aqui por causa dele.
select t.combate(:c1, :mesa, :mapa, :mestre), t.combate(:c2, :mesab, :mapab, :mestre);

-- Grava os eventos a partir do `seq` de agora, como o servidor: `entrou`, ou o erro.
create or replace function t.grava_dono(p_id uuid, variadic p_eventos jsonb[]) returns text language plpgsql as $$
declare agora bigint; r text;
begin
  select seq into agora from public.grid_combate where id = 'dddddddd-9999-0000-0000-000000000001';
  r := t.do_servidor(format('public.grid_anexar_com_mapa(%L, %s, %L, %L, %L, ''BAUG'', ''1111111111111111'', false, null, null, null, null)',
    'dddddddd-9999-0000-0000-000000000001', agora, 'aaaaaaaa-9999-0000-0000-000000000001', p_id,
    (select jsonb_agg(jsonb_build_object('v', 1, 'seq', agora + o) || e order by o) from unnest(p_eventos) with ordinality x(e, o))));
  return case when t.entrou(r) then 'entrou' else r end;
end $$;
create or replace function t.peca(p_peca int, p_dono jsonb) returns jsonb language sql as $$
  select jsonb_build_object('tipo', 'colocada', 'peca', p_peca, 'corpo', jsonb_build_object('dono', p_dono))
$$;
create or replace function t.poe_de(p_dono jsonb) returns text language sql as $$
  select t.grava_dono(gen_random_uuid(), t.peca(1, p_dono))
$$;

select t.ok(t.poe_de('1') = 'entrou' and t.poe_de('2') = 'entrou', 'a peça de um jogador da mesa entra');
select t.ok(t.poe_de('"mestre"') = 'entrou', 'a do Mestre também');
select seq as antes from public.grid_combate where id = :c1 \gset
select t.ok((select bool_and(t.poe_de(d) = '23503: dono_invalido') from (values
    ('3'::jsonb), ('4'), ('0'), ('9'), ('4294967295'), ('99999999999999999999'), ('1.5'), ('-1')) v(d)),
  'o N que a mesa não tem não entra: o seguinte, o de outra mesa (também o de quem joga nas duas) e os sem sentido');
select t.ok(t.grava_dono(gen_random_uuid(), t.peca(5, '1'), t.peca(6, '9')) = '23503: dono_invalido'
  and (select seq = :antes and (select count(*) from public.grid_evento where combate_id = :c1) = :antes
         from public.grid_combate where id = :c1), 'um dono ruim recusa a gravação inteira');

-- Quem sai (e segue jogador na outra mesa): a peça dele fica, e o que não é peça nova segue; peça nova, não.
select t.grava_dono(t.uid(9901), t.peca(7, '2')) as posta \gset
delete from public.mesa_membros where mesa_id = :mesa and user_id = :jb;
select t.ok(:'posta' = 'entrou' and t.poe_de('2') = '23503: dono_invalido', 'a de quem saiu da mesa não entra');
select t.ok(t.grava_dono(gen_random_uuid(), '{"tipo":"retirada","peca":7}') = 'entrou'
  and t.grava_dono(gen_random_uuid(), '{"tipo":"desfeito","evento":1,"corpo":{"dono":2}}') = 'entrou',
  'o desfazer que devolve a peça dele passa');
select t.ok(t.grava_dono(t.uid(9901), t.peca(7, '2')) = 'entrou', 'a repetição de uma peça já posta devolve o que gravou');
insert into public.mesa_membros (mesa_id, user_id, papel) values (:mesa, :jb, 'mestre');
select t.ok(t.poe_de('2') = '23503: dono_invalido', 'nem a de quem virou Mestre');
update public.mesa_membros set papel = 'jogador' where mesa_id = :mesa and user_id = :jb;
select t.ok(t.poe_de('2') = 'entrou', 'quem volta tem o N de antes, e a peça entra');

\i :volta_sql
select t.ok(t.poe_de('9') = 'entrou', 'a volta devolve o de antes');
\i :dono_sql
select t.ok(t.poe_de('9') = '23503: dono_invalido', 'a migração de novo confere outra vez');

delete from public.mesas where id in (:mesa, :mesab);
delete from auth.users where id::text like 'aaaaaaaa-9999-%';

\echo 'dono.sql: todas as provas passaram'
