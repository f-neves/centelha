-- Confere `grid-ficha-do-dono.sql` sem mudar nada (só `select`): uma linha por item, e `ok` tem de ser
-- verdadeiro em todas.
with
-- `quem` é quem executa, além do dono. O corpo é o resumo do `prosrc` sem os `\r`: mudou a função, mude
-- aqui também (o `rodar.sh` acusa).
funcoes(assinatura, volatil, quem, corpo) as (values
  ('public.grid_numero_do_motor(bytea,bigint)', 'i', '', 'e7f430f9b6d620ba4ec8d15e93453930'),
  ('public.grid_ficha_da_peca(uuid,bigint)', 's', 'authenticated', '21530e266516f2536909e6f31d705900'),
  -- A regra do dono, que é do `grid-pedido.sql`: sem ela a de cima não responde.
  ('public.grid_pecas_da_vista(uuid)', 's', '', '4caba3f97e2cfa7b3b5ab003f579b147'),
  ('public.grid_peca_do_jogador(jsonb,bigint,bigint)', 'i', '', 'a12c2f5599242882f00dd284f84706ee'))
select 'função ' || f.assinatura || ': ' || case f.quem when '' then 'ninguém executa direto' else 'só ' || f.quem || ' executa' end as item,
       to_regprocedure(f.assinatura) is not null and coalesce((
         select string_agg(a.grantee::regrole::text, ',' order by a.grantee::regrole::text)
           from pg_proc p, lateral aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
          where p.oid = to_regprocedure(f.assinatura) and a.grantee <> p.proowner), '') = f.quem as ok
  from funcoes f
union all
select 'função ' || f.assinatura || ': search_path vazio, security definer, só lê',
       coalesce((select p.prosecdef and p.proconfig @> array['search_path=""'] and p.provolatile::text = f.volatil
                   from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
union all
select 'função ' || f.assinatura || ': o corpo é o da migração',
       coalesce((select md5(replace(p.prosrc, E'\r', '')) = f.corpo from pg_proc p where p.oid = to_regprocedure(f.assinatura)), false)
  from funcoes f
order by 1;
