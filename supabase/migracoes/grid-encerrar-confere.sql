-- Confere `grid-encerrar.sql` sem mudar nada (só `select`): uma linha por item, e `ok`
-- tem de ser verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
funcoes(assinatura, quem) as (values
  ('public.grid_encerrar_combate(uuid,boolean)', 'authenticated'),
  ('public.grid_combates_da_mesa(uuid)', 'authenticated'),
  ('public.grid_mostrar_combate(uuid,text)', 'authenticated'),
  ('public.grid_confere_teto_dos_combates(uuid,text)', 'ninguem'),
  ('public.grid_teto_ao_abrir()', 'ninguem'),
  ('public.grid_recusa_encerrado()', 'ninguem'),
  ('public.grid_so_no_aberto()', 'ninguem')),
-- O trecho que a função de `grid-combates.sql` não tem.
trocadas(assinatura, trecho) as (values
  ('public.grid_combates_da_mesa(uuid)', '''encerrado'', s.encerrado'),
  ('public.grid_mostrar_combate(uuid,text)', 'combate_encerrado')),
gatilhos(tabela, gatilho, definicao) as (values
  ('grid_combate', 'grid_combate_teto', '%AFTER INSERT ON public.grid_combate REFERENCING NEW TABLE AS novas FOR EACH STATEMENT EXECUTE FUNCTION %grid_teto_ao_abrir()'),
  ('grid_combate', 'grid_combate_encerrado', '%BEFORE UPDATE OF seq ON public.grid_combate FOR EACH ROW WHEN ((old.encerrado_em IS NOT NULL)) EXECUTE FUNCTION %grid_recusa_encerrado()'),
  ('grid_aparencia', 'grid_aparencia_encerrado', '%AFTER INSERT OR DELETE OR UPDATE ON public.grid_aparencia FOR EACH ROW EXECUTE FUNCTION %grid_so_no_aberto()'),
  ('grid_peca', 'grid_peca_encerrado', '%AFTER INSERT OR DELETE ON public.grid_peca FOR EACH ROW EXECUTE FUNCTION %grid_so_no_aberto()'),
  ('grid_peca', 'grid_peca_muda_encerrado', '%AFTER UPDATE ON public.grid_peca FOR EACH ROW WHEN (%new.ficha_id IS NOT NULL%old.nome%IS DISTINCT FROM%new.nome%) EXECUTE FUNCTION %grid_so_no_aberto()'),
  ('grid_anotacao', 'grid_anotacao_encerrado', '%AFTER INSERT OR DELETE OR UPDATE ON public.grid_anotacao FOR EACH ROW EXECUTE FUNCTION %grid_so_no_aberto()'))
select 'coluna grid_combate_mostrado.encerrado: boolean, não nula, falsa por omissão' as item,
       exists (select 1 from information_schema.columns c
                where c.table_schema = 'public' and c.table_name = 'grid_combate_mostrado'
                  and c.column_name = 'encerrado' and c.data_type = 'boolean'
                  and c.is_nullable = 'NO' and c.column_default = 'false') as ok
union all
select 'tabela grid_combate_mostrado: ' || p.papel || ' sem nenhum privilégio, nem por coluna',
       coalesce((select not has_table_privilege(p.papel, c.oid, 'select,insert,update,delete,truncate,references,trigger')
                    and not has_any_column_privilege(p.papel, c.oid, 'select,insert,update,references')
                   from pg_class c where c.oid = to_regclass('public.grid_combate_mostrado')), false)
  from papeis p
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
select 'função ' || f.assinatura || ': security definer com search_path vazio',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""']
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || t.assinatura || ': a deste arquivo, não a de grid-combates.sql',
       coalesce((select strpos(p.prosrc, t.trecho) > 0 from pg_proc p where p.oid = to_regprocedure(t.assinatura)), false)
  from trocadas t
union all
select 'gatilho ' || g.gatilho || ': ligado, com a definição dele',
       exists (select 1 from pg_trigger x
                where x.tgrelid = to_regclass('public.' || g.tabela) and x.tgname = g.gatilho
                  and x.tgenabled = 'O' and pg_get_triggerdef(x.oid) like g.definicao)
  from gatilhos g
union all
select 'a marca da lista bate com o combate em todas as linhas',
       not exists (select 1 from public.grid_combate_mostrado s join public.grid_combate c on c.id = s.combate_id
                    where s.encerrado <> (c.encerrado_em is not null))
union all
select 'nenhuma mesa passa de 100 combates abertos ou de 1000 no total',
       not exists (select 1 from public.grid_combate c group by c.mesa_id
                   having count(*) filter (where c.encerrado_em is null) > 100 or count(*) > 1000)
order by 1;
