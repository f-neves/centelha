-- Confere `grid-refazer-peca.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de
-- ser verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
-- O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o `rodar.sh` acusa).
funcoes(assinatura, corpo) as (values
  ('public.grid_evento_guarda_peca()', '857afe9f7f4c6f8cca276f7da7e1b6e8'),
  ('public.grid_evento_descarta_peca()', '775bef2e6d7c2776e7ff5361316c9a92')),
gatilhos(nome, forma) as (values
  ('grid_evento_guarda_peca', '%AFTER INSERT ON public.grid_evento FOR EACH ROW WHEN (%desfeito%restaurado%) EXECUTE FUNCTION %grid_evento_guarda_peca()'),
  ('grid_evento_descarta_peca', '%AFTER INSERT ON public.grid_evento REFERENCING NEW TABLE AS novos FOR EACH STATEMENT EXECUTE FUNCTION %grid_evento_descarta_peca()'))
select 'tabela grid_peca_guardada: as três colunas' as item,
       coalesce((select string_agg(column_name || ' ' || data_type || ' ' || is_nullable, ', ' order by ordinal_position)
                   from information_schema.columns where table_schema = 'public' and table_name = 'grid_peca_guardada')
         = 'combate_id uuid NO, seq bigint NO, linha jsonb NO', false) as ok
union all
select 'tabela grid_peca_guardada: a chave, e sai com o combate',
       (select count(*) = 2 from pg_constraint where conrelid = to_regclass('public.grid_peca_guardada')
          and pg_get_constraintdef(oid) in ('PRIMARY KEY (combate_id, seq)',
            'FOREIGN KEY (combate_id) REFERENCES public.grid_combate(id) ON DELETE CASCADE',
            'FOREIGN KEY (combate_id) REFERENCES grid_combate(id) ON DELETE CASCADE'))
union all
select 'tabela grid_peca_guardada: RLS ligada, sem política nenhuma',
       coalesce((select relrowsecurity from pg_class where oid = to_regclass('public.grid_peca_guardada')), false)
       and not exists (select 1 from pg_policies where schemaname = 'public' and tablename = 'grid_peca_guardada')
union all
select 'tabela grid_peca_guardada: ' || papel || ' sem nada, nem por coluna',
       coalesce(not has_table_privilege(papel, to_regclass('public.grid_peca_guardada'), 'select,insert,update,delete,truncate,references,trigger')
         and not has_any_column_privilege(papel, to_regclass('public.grid_peca_guardada'), 'select,insert,update,references'), false)
  from papeis
union all
select 'gatilho ' || g.nome || ': ligado, com a definição dele',
       exists (select 1 from pg_trigger x where x.tgrelid = to_regclass('public.grid_evento') and x.tgname = g.nome
                  and x.tgenabled = 'O' and pg_get_triggerdef(x.oid) like g.forma)
  from gatilhos g
union all
select 'função ' || f.assinatura || ': ninguém executa direto',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner)
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio, security definer',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
