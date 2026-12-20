-- Confere `grid-evento-v2.sql` sem mudar nada (só `select`).
select 'grid_evento tem o CHECK grid_evento_forma (versão de 1 a 99) e nenhum outro de forma' as item,
       exists (select 1 from pg_constraint c
                where c.conrelid = to_regclass('public.grid_evento') and c.conname = 'grid_evento_forma'
                  and c.contype = 'c' and pg_get_constraintdef(c.oid) like '%[1-9][0-9]?%')
       and not exists (select 1 from pg_constraint c
                        where c.conrelid = to_regclass('public.grid_evento') and c.contype = 'c'
                          and c.conname <> 'grid_evento_forma'
                          and pg_get_constraintdef(c.oid) like '%1048576%') as ok
order by 1;
