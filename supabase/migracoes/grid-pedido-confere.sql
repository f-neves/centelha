-- Confere `grid-pedido.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser
-- verdadeiro em todas.
with
papeis(papel) as (values ('anon'), ('authenticated'), ('service_role')),
-- `quem` é quem executa, além do dono. O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude
-- aqui também (o `rodar.sh` acusa).
funcoes(assinatura, quem, corpo) as (values
  ('public.grid_regua_do_pedido(integer[])', '', 'afb6851b55a713c0c1d831c9b62128f7'),
  ('public.grid_texto_diz_algo(text)', '', 'c8167a279becc78a98458dce6eccd041'),
  ('public.grid_texto_do_pedido(text)', '', '84248b2ad3245dc6f89768d7430192f2'),
  ('public.grid_pecas_da_vista(uuid)', '', '4caba3f97e2cfa7b3b5ab003f579b147'),
  ('public.grid_peca_do_jogador(jsonb,bigint,bigint)', '', 'a12c2f5599242882f00dd284f84706ee'),
  ('public.grid_pedido_lido(public.grid_pedido,boolean,jsonb)', '', 'b9386fedd29da89fdc48a3f03378918c'),
  ('public.grid_pedido_ao_encerrar()', '', '3cdea78b99a2b384809815a7d33db362'),
  ('public.grid_pedido_ao_por()', '', '7b2cd6f11fd7ed8964ac47b1cdaa0b38'),
  ('public.grid_carregar_pedir(uuid,uuid,uuid,bigint)', 'service_role', 'b47be82480bf41e74e36873a55fc5309'),
  ('public.grid_gravar_pedido(uuid,uuid,uuid,bigint,bigint,integer,integer,text)', 'service_role', '56bbe2f396f1dc806a2d0fd45429825b'),
  ('public.grid_carregar_confirmar(uuid,uuid,uuid,integer,boolean)', 'service_role', '4597857cdad91662d354823990a470dc'),
  ('public.grid_anexar_do_pedido(uuid,bigint,uuid,uuid,integer,jsonb,text,text,boolean,text,text,text,text)', 'service_role', '1029e4b81b1bcf4395f3824996b1cefa'),
  ('public.grid_pedidos(uuid)', 'authenticated', 'baa55d1eb31df448bc977b231b8ee2fc'),
  ('public.grid_cancelar_pedido(uuid,uuid)', 'authenticated', 'f53f84ef2da4dc3b680d8b124d4e0097'),
  ('public.grid_responder_pedido(uuid,uuid,text,integer,integer[],text)', 'authenticated', '4febe482e02cff529659fd501b279af6')),
gatilhos(tabela, nome, forma) as (values
  ('public.grid_combate', 'grid_combate_cancela_pedidos',
    '%AFTER UPDATE OF encerrado_em ON public.grid_combate FOR EACH ROW WHEN (((old.encerrado_em IS NULL) AND (new.encerrado_em IS NOT NULL))) EXECUTE FUNCTION %grid_pedido_ao_encerrar()'),
  ('public.grid_evento', 'grid_evento_cancela_pedido',
    '%AFTER INSERT ON public.grid_evento FOR EACH ROW WHEN (%tipo%colocada%) EXECUTE FUNCTION %grid_pedido_ao_por()'))
select 'tabela grid_pedido: as dezessete colunas' as item,
       coalesce((select string_agg(column_name || ' ' || data_type || case is_nullable when 'YES' then '?' else '' end, ', ' order by ordinal_position)
                   from information_schema.columns where table_schema = 'public' and table_name = 'grid_pedido')
         = 'combate_id uuid, id uuid, usuario uuid, n bigint, peca bigint, numero bigint, x integer, y integer, texto text, estado text, '
           || 'resposta text?, regua ARRAY?, proposta integer, intencao uuid, seq bigint?, criado_em timestamp with time zone, '
           || 'mudou_em timestamp with time zone', false) as ok
union all
select 'tabela grid_pedido: a chave, a do combate e as dez conferências',
       coalesce((select md5(string_agg(conname || ' ' || replace(pg_get_constraintdef(oid), 'public.', ''), E'\n' order by conname collate "C"))
                   from pg_constraint where conrelid = to_regclass('public.grid_pedido') and contype <> 'n' and convalidated)
         = '784bb5152676a09e5e6fe2bd8df7866e', false)
union all
select 'tabela grid_pedido: um aberto por peça',
       exists (select 1 from pg_index i where i.indrelid = to_regclass('public.grid_pedido') and i.indisunique and i.indisvalid
                  and pg_get_indexdef(i.indexrelid) like '%grid_pedido_um_aberto%(combate_id, peca) WHERE (estado = ANY (ARRAY[''esperando''::text, ''proposto''::text]))')
union all
select 'tabela grid_pedido: RLS ligada, sem política nenhuma, fora do tempo real',
       coalesce((select relrowsecurity from pg_class where oid = to_regclass('public.grid_pedido')), false)
       and not exists (select 1 from pg_policies where schemaname = 'public' and tablename = 'grid_pedido')
       and not exists (select 1 from pg_publication_tables where schemaname = 'public' and tablename = 'grid_pedido')
union all
select 'tabela grid_pedido: ' || papel || ' sem nada, nem por coluna',
       coalesce(not has_table_privilege(papel, to_regclass('public.grid_pedido'), 'select,insert,update,delete,truncate,references,trigger')
         and not has_any_column_privilege(papel, to_regclass('public.grid_pedido'), 'select,insert,update,references'), false)
  from papeis
union all
select 'gatilho ' || g.nome || ': ligado, com a definição dele',
       exists (select 1 from pg_trigger x where x.tgrelid = to_regclass(g.tabela) and x.tgname = g.nome
                  and x.tgenabled = 'O' and pg_get_triggerdef(x.oid) like g.forma)
  from gatilhos g
union all
select 'função ' || f.assinatura || ': ' || case f.quem when '' then 'ninguém executa direto' else 'só ' || f.quem || ' executa' end,
       to_regprocedure(f.assinatura) is not null and coalesce((
         select string_agg(a.grantee::regrole::text, ',' order by a.grantee::regrole::text)
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner), '') = f.quem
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
