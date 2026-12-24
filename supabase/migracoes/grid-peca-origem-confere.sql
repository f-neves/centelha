-- Confere `grid-peca-origem.sql` sem mudar nada (só `select`): uma linha por item, e `ok`
-- tem de ser verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
-- O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude aqui também (o `rodar.sh` acusa).
funcoes(assinatura, quem, definer, corpo) as (values
  ('public.grid_evento_tira_origem()', 'ninguem', true, '66eb31d627567ad7356ca92e8e67979c'),
  ('public.grid_peca_em_json(public.grid_peca)', 'ninguem', false, 'ec8c575025be1784e1766d67767d0f06'),
  ('public.grid_peca_da_intencao(uuid,bigint,bigint)', 'ninguem', true, '45ef98d61a6e13aa82866e9b13f3cec8'),
  ('public.grid_carregar_para_por(uuid,uuid,uuid,uuid)', 'service_role', true, 'e3491939624519adc3be74b4acf58ffe'),
  ('public.grid_anexar_peca(uuid,bigint,uuid,uuid,jsonb,text,text,boolean,text,text,text,text,text,text,uuid,text,jsonb)', 'service_role', true, '92979d870c22f12af5bbb06ac9f11c1e'),
  ('public.grid_pecas_do_mestre(uuid)', 'authenticated', true, 'd5307fd9fb4123a43ab27f21221e5ccb')),
colunas(coluna, tipo, poe, muda) as (values
  ('combate_id', 'uuid', true, false), ('peca', 'bigint', true, false), ('nome', 'text', true, true),
  ('ilustracao', 'text', true, true), ('enquadramento', 'jsonb', true, true),
  ('ficha_id', 'uuid', false, false), ('criatura', 'text', false, false),
  ('origem', 'text', false, false), ('numeros', 'jsonb', false, false), ('seq', 'bigint', false, false))
select 'coluna grid_peca.' || c.coluna || ': o tipo, e o que o Mestre grava nela' as item,
       coalesce((select a.data_type = c.tipo from information_schema.columns a
                  where a.table_schema = 'public' and a.table_name = 'grid_peca' and a.column_name = c.coluna)
         and has_column_privilege('authenticated', 'public.grid_peca', c.coluna, 'insert') = c.poe
         and has_column_privilege('authenticated', 'public.grid_peca', c.coluna, 'update') = c.muda, false) as ok
  from colunas c
union all
select 'tabela grid_peca: só as colunas de cima',
       (select count(*) from information_schema.columns
         where table_schema = 'public' and table_name = 'grid_peca') = (select count(*) from colunas)
union all
select 'tabela grid_peca: authenticated lê e apaga (a política é que escolhe), e não grava a linha inteira',
       has_table_privilege('authenticated', 'public.grid_peca', 'select')
       and has_table_privilege('authenticated', 'public.grid_peca', 'delete')
       and not has_table_privilege('authenticated', 'public.grid_peca', 'insert,update,truncate,references,trigger')
union all
select 'tabela grid_peca: anon sem nada, nem por coluna',
       not has_table_privilege('anon', 'public.grid_peca', 'select,insert,update,delete,truncate,references,trigger')
       and not has_any_column_privilege('anon', 'public.grid_peca', 'select,insert,update,references')
union all
select 'tabela grid_peca: RLS ligada, com as quatro políticas do Mestre',
       (select relrowsecurity from pg_class where oid = to_regclass('public.grid_peca'))
       and (select count(*) = 4 and bool_and(concat(qual, with_check) like '%grid_mestre_do_combate(combate_id)%')
              from pg_policies where schemaname = 'public' and tablename = 'grid_peca')
union all
select 'restrição grid_peca_origem_chk: posta, validada e com a definição dela',
       exists (select 1 from pg_constraint
                where conrelid = to_regclass('public.grid_peca') and conname = 'grid_peca_origem_chk' and convalidated
                  and pg_get_constraintdef(oid) = $$CHECK ((((origem IS NULL) AND (numeros IS NULL) AND (seq IS NULL)) OR ((numeros IS NOT NULL) AND (seq IS NOT NULL) AND (origem IS NOT NULL) AND (origem = ANY (ARRAY['ficha'::text, 'criatura'::text, 'improvisada'::text])) AND ((criatura IS NOT NULL) = (origem = 'criatura'::text)) AND ((ficha_id IS NULL) OR (origem = 'ficha'::text)) AND (jsonb_typeof(numeros) = 'object'::text) AND (octet_length((numeros)::text) <= 32768))))$$)
union all
select 'gatilho grid_evento_tira_origem: ligado, com a definição dele',
       exists (select 1 from pg_trigger x
                where x.tgrelid = to_regclass('public.grid_evento') and x.tgname = 'grid_evento_tira_origem'
                  and x.tgenabled = 'O' and pg_get_triggerdef(x.oid)
                    like '%AFTER INSERT ON public.grid_evento FOR EACH ROW WHEN (%colocada%desfeito%) EXECUTE FUNCTION %grid_evento_tira_origem()')
union all
select 'função ' || f.assinatura || ': PUBLIC sem execute',
       to_regprocedure(f.assinatura) is not null and not exists (
         select 1 from pg_proc p,
                lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee = 0 and a.privilege_type = 'EXECUTE')
  from funcoes f
union all
select 'função ' || f.assinatura || ': ' || p.papel
       || case when f.quem = p.papel then ' com' else ' sem' end || ' execute',
       coalesce(has_function_privilege(p.papel, to_regprocedure(f.assinatura), 'execute') = (f.quem = p.papel), false)
  from funcoes f cross join papeis p
union all
select 'função ' || f.assinatura || ': search_path vazio' || case when f.definer then ', security definer' else '' end,
       coalesce((select p.prosecdef = f.definer and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
