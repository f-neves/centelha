-- Confere `grid-jogador-abrir.sql` sem mudar nada (só `select`): uma linha por item, e
-- `ok` tem de ser verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
funcoes(nome, volatil, quem) as (values
  ('grid_leitura_do_jogador', 's', 'ninguem'),
  ('grid_abrir_do_jogador', 'v', 'authenticated'))
select 'função ' || f.nome || ': uma só, que recebe só o combate e devolve jsonb' as item,
       (select count(*) = 1 and bool_and(pg_get_function_arguments(p.oid) = 'p_combate uuid'
                                         and p.prorettype = 'jsonb'::regtype)
          from pg_proc p where p.pronamespace = 'public'::regnamespace and p.proname = f.nome)
       is true as ok
  from funcoes f
union all
select 'função ' || f.nome || case f.volatil when 's' then ': stable' else ': volatile' end
       || ', security definer, com search_path vazio',
       coalesce((select p.provolatile = f.volatil::"char" and p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure('public.' || f.nome || '(uuid)')), false)
  from funcoes f
union all
select 'função ' || f.nome || ': PUBLIC sem execute',
       to_regprocedure('public.' || f.nome || '(uuid)') is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure('public.' || f.nome || '(uuid)')
            and a.grantee = 0 and a.privilege_type = 'EXECUTE')
  from funcoes f
union all
select 'função ' || f.nome || ': ' || p.papel
       || case when f.quem = p.papel then ' com' else ' sem' end || ' execute',
       coalesce(has_function_privilege(p.papel, to_regprocedure('public.' || f.nome || '(uuid)'), 'execute')
                = (f.quem = p.papel), false)
  from funcoes f cross join papeis p
order by 1;
