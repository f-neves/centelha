-- Os limites da criação de personagem que o Mestre põe na mesa: `mesas.limites_criacao`.
--
-- Nulo, ou sem a chave, é sem limite: a mesa que já existe fica como está. A ficha só avisa o que passa; o banco
-- não confere a ficha contra o limite.
-- Lê e grava quem já lê e grava as outras colunas de `mesas` (`xp_inicial`): as políticas são as de sempre.
--
-- Só acrescenta. Roda numa transação e pode rodar de novo. Pôr a coluna espera quem usa `mesas`, até para ler, e
-- quem chega depois fica na fila atrás. Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `mesa-limites-volta.sql`. Confere: `mesa-limites-confere.sql`.

begin;
set local lock_timeout = '5s';

-- Um objeto só com `atributo`, `habilidade` e `centelha`, cada um opcional e inteiro de 0 a 12. A conta é no texto
-- do número: `4.0`, `"4"` e `null` não passam. O `case` vem antes do `-`, que dá outro erro no que não é objeto.
alter table public.mesas add column if not exists limites_criacao jsonb
  constraint mesas_limites_criacao_check check (
    limites_criacao is null or case when jsonb_typeof(limites_criacao) = 'object' then
      limites_criacao - array['atributo', 'habilidade', 'centelha'] = '{}'::jsonb
      and coalesce((limites_criacao -> 'atributo')::text ~ '^([0-9]|1[0-2])$', true)
      and coalesce((limites_criacao -> 'habilidade')::text ~ '^([0-9]|1[0-2])$', true)
      and coalesce((limites_criacao -> 'centelha')::text ~ '^([0-9]|1[0-2])$', true)
    else false end);

comment on column public.mesas.limites_criacao is
  'O máximo na criação, posto pelo Mestre: {"atributo", "habilidade", "centelha"}, opcionais, de 0 a 12. Nulo: sem limite.';

notify pgrst, 'reload schema';
commit;
