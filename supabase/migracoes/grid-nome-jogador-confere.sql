-- Confere `grid-nome-jogador.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem
-- de ser verdadeiro em todas.
with
f(oid) as (select to_regprocedure('public.grid_atualizar_aparencias(uuid,text,text)')),
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role'))
select 'grid_atualizar_aparencias é a de grid-nome-jogador.sql: não olha o dono da peça' as item,
       coalesce((select p.prosrc like '%grid_vista_peca%' and p.prosrc not like '%dono%'
                   from pg_proc p join f on f.oid = p.oid), false) as ok
union all
select 'grid_atualizar_aparencias: security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p join f on f.oid = p.oid), false)
union all
select 'grid_atualizar_aparencias: PUBLIC sem execute',
       exists (select 1 from f where f.oid is not null) and not exists (
         select 1 from f join pg_proc p on p.oid = f.oid,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where a.grantee = 0 and a.privilege_type = 'EXECUTE')
union all
select 'grid_atualizar_aparencias: ' || p.papel || ' sem execute',
       coalesce(not has_function_privilege(p.papel, f.oid, 'execute'), false)
  from papeis p, f
union all
select 'toda escolha em peça de jogador à vista já está no que o grupo lê',
       not exists (
         select 1 from public.grid_aparencia a
           join public.grid_vista v on v.combate_id = a.combate_id and v.audiencia = 'jogadores'
          cross join lateral jsonb_array_elements(coalesce(v.vista::jsonb->'pecas', '[]'::jsonb)) q
           left join public.grid_vista_peca r
             on r.combate_id = a.combate_id and r.audiencia = 'jogadores' and r.numero = a.numero_jogadores
          where (q->>'peca')::bigint = a.numero_jogadores and jsonb_typeof(q->'dono') = 'number'
            and (a.nome_texto, a.arte_ref) is distinct from (r.nome, r.arte))
order by 1;
