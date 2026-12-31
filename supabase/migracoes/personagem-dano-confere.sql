-- Só leitura: confere `personagem-dano.sql`. Cada linha termina em `t`.
with r as (
  select * from pg_class where oid = to_regclass('public.personagem_dano')
), f as (
  select * from pg_proc where oid = to_regprocedure('public.personagem_dano_carimbo()')
), k as (
  select contype, convalidated, replace(pg_get_constraintdef(oid), 'public.', '') as def from pg_constraint where conrelid = (select oid from r)
), pol as (
  select polcmd, polpermissive and polroles = array['authenticated'::regrole::oid] as so_quem_entrou,
         replace(pg_get_expr(polqual, polrelid), 'public.', '') as usa, replace(pg_get_expr(polwithcheck, polrelid), 'public.', '') as confere
    from pg_policy where polrelid = (select oid from r)
)
select 'as colunas' as item, (select string_agg(attname || ' ' || format_type(atttypid, atttypmod) || case when attnotnull then ' não nula' else '' end, ', ' order by attnum)
    from pg_attribute where attrelid = (select oid from r) and attnum > 0 and not attisdropped)
  = 'personagem_id uuid não nula, nao_letal integer não nula, letal integer não nula, agravado integer não nula, definido_por uuid, atualizado_em timestamp with time zone não nula' as ok
union all select 'uma linha por personagem', exists (select 1 from k where def = 'PRIMARY KEY (personagem_id)')
union all select 'sai com o personagem', exists (select 1 from k where convalidated and def = 'FOREIGN KEY (personagem_id) REFERENCES personagens(id) ON DELETE CASCADE')
union all select 'fica quando a conta de quem marcou sai', exists (select 1 from k where convalidated and def = 'FOREIGN KEY (definido_por) REFERENCES auth.users(id) ON DELETE SET NULL')
union all select 'as três marcas vão de 0 a 100.000', (select string_agg(def, ' ' order by def) from k where contype = 'c' and convalidated)
  = 'CHECK (((agravado >= 0) AND (agravado <= 100000))) CHECK (((letal >= 0) AND (letal <= 100000))) CHECK (((nao_letal >= 0) AND (nao_letal <= 100000)))'
union all select 'políticas ligadas', coalesce((select relrowsecurity from r), false)
union all select 'só as três políticas', (select string_agg(polcmd::text, '' order by polcmd::text) = 'arw' and bool_and(so_quem_entrou) from pol)
union all select 'leem e gravam o dono e o Mestre', (select count(*) = 3 and bool_and(regexp_replace(case polcmd when 'a' then confere else usa end, '\s+', ' ', 'g')
    ~ '^\(\(dono_do_personagem\(personagem_id\) = \( SELECT auth\.uid\(\) AS uid\)\) OR eh_mestre\(mesa_do_personagem\(personagem_id\)\)\)$' and (polcmd = 'a' or confere is null)) from pol)
union all select 'as políticas de personagens ligadas', (select relrowsecurity from pg_class where oid = 'public.personagens'::regclass)
union all select 'na tabela, quem entrou só lê, e quem não entrou, nada', (select string_agg(g.privilege_type, ',') = 'SELECT' and bool_and(g.grantee = 'authenticated'::regrole)
    from r, aclexplode(r.relacl) g where g.grantee in (0, 'anon'::regrole, 'authenticated'::regrole))
union all select 'e só grava estas colunas', (select string_agg(attname || ' ' || g.privilege_type, ',' order by attname, g.privilege_type) = 'agravado INSERT,agravado UPDATE,letal INSERT,letal UPDATE,nao_letal INSERT,nao_letal UPDATE,personagem_id INSERT,personagem_id UPDATE'
    and bool_and(g.grantee = 'authenticated'::regrole) from pg_attribute, aclexplode(attacl) g where attrelid = (select oid from r) and not attisdropped)
union all select 'o carimbo, ligado', (select count(*) = 1 and bool_and(tgenabled = 'O' and tgfoid = (select oid from f)
    and pg_get_triggerdef(oid) ~ 'BEFORE INSERT OR UPDATE OF nao_letal, letal, agravado ON (public\.)?personagem_dano FOR EACH ROW EXECUTE FUNCTION') from pg_trigger where tgrelid = (select oid from r) and not tgisinternal)
union all select 'a função do carimbo', exists (select 1 from f where not prosecdef and proconfig = array['search_path=""'] and md5(replace(prosrc, E'\r', '')) = 'd5e5ce379a5c50a69e42817f6a5dcaf2')
union all select 'ninguém do site executa a do carimbo', exists (select 1 from f where not exists (select 1 from aclexplode(proacl) where grantee <> proowner))
union all select 'a função da mesa, só do servidor', exists (select 1 from pg_proc q where q.oid = to_regprocedure('public.personagem_dano_na_mesa(uuid,uuid)')
    and prosecdef and provolatile = 's' and proconfig = array['search_path=""'] and md5(replace(prosrc, E'\r', '')) = '43bac79df5080c831ee6eaeaf9c0abdb'
    and (select string_agg(distinct g.grantee::regrole::text, ',') from aclexplode(proacl) g where g.grantee <> proowner) = 'service_role')
order by 1;
