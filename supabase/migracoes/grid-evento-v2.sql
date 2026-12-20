-- =====================================================================
-- Centelha · O evento do motor com versão 2 (ADR 0018, itens 14 e 15).
--
-- A fatia d do Grid trouxe eventos de versão 2 (`escondida`, `mostrada`,
-- `aliado`, `sem_aliado`; ADR 0017, item 5, "cada tipo de evento tem uma versão
-- só"). O CHECK de `grid_evento` em `grid-mesa.sql` só aceitava `"v": 1`: o
-- primeiro `esconder` do Mestre daria violação de restrição, e a função
-- responderia 500. Este arquivo troca esse CHECK (de uma tabela do Grid, nada do
-- site) por outro que aceita a versão como NÚMERO INTEIRO de 1 a 99: a versão de
-- verdade é conferida pelo motor, ao ler o evento, e uma versão nova do formato
-- não pede mais uma migração.
--
-- Só relaxa: tudo o que o CHECK de antes aceitava, este aceita. Idempotente,
-- numa transação. O desfazer está em `grid-evento-v2-volta.sql`.
-- =====================================================================

begin;

do $$
declare k record;
begin
  -- O CHECK de antes não tem nome dado por nós: acha pela forma.
  for k in
    select c.conname from pg_constraint c
     where c.conrelid = 'public.grid_evento'::regclass and c.contype = 'c'
       and c.conname <> 'grid_evento_forma'
       and pg_get_constraintdef(c.oid) like '%1048576%'
  loop
    execute format('alter table public.grid_evento drop constraint %I', k.conname);
  end loop;
  if not exists (select 1 from pg_constraint
                  where conrelid = 'public.grid_evento'::regclass and conname = 'grid_evento_forma') then
    alter table public.grid_evento add constraint grid_evento_forma check (
      coalesce(jsonb_typeof(evento) = 'object', false)
      and coalesce(jsonb_typeof(evento->'v') = 'number' and evento->>'v' ~ '^[1-9][0-9]?$', false)
      and coalesce(jsonb_typeof(evento->'seq') = 'number' and evento->>'seq' = seq::text, false)
      and octet_length(evento::text) <= 1048576
    );
  end if;
end
$$;

commit;
