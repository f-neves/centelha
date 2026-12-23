-- =====================================================================
-- Centelha · O nome que o Mestre dá à peça de um jogador.
--
-- `grid_atualizar_aparencias` pulava as peças do grupo: a escolha do Mestre se gravava e
-- ninguém a via. Agora ela vale para toda peça que está na vista, a do Mestre e a do
-- jogador. Sem escolha, ou oculta, a peça continua sem nome. O resto é igual: a peça nova
-- começa oculta, a marca guarda o que o grupo viu, e só o Mestre do combate escolhe.
--
-- A escolha já gravada numa peça de jogador à vista passa a aparecer AO APLICAR: a migração
-- acerta todos os combates ali mesmo, na transação dela. Sem isso, o nome antigo apareceria na
-- primeira escolha seguinte, e dar nome a uma peça que o grupo não vê mexeria no que ele lê.
--
-- ANTES DE APLICAR, conte essas escolhas (só leitura). Com uma ou mais, a coordenação decide
-- antes se aqueles nomes devem aparecer:
--
--   select a.combate_id, a.peca, a.nome_modo, a.arte_modo
--     from public.grid_aparencia a
--     join public.grid_vista v on v.combate_id = a.combate_id and v.audiencia = 'jogadores'
--    cross join lateral jsonb_array_elements(coalesce(v.vista::jsonb->'pecas', '[]'::jsonb)) q
--    where (q->>'peca')::bigint = a.numero_jogadores and jsonb_typeof(q->'dono') = 'number'
--      and (a.nome_texto is not null or a.arte_ref is not null);
--
-- Vem sempre depois de `grid-aparencia.sql`, que, aplicado de novo, traz a função antiga.
-- Idempotente, numa transação. O desfazer está em `grid-nome-jogador-volta.sql`; a
-- conferência, em `grid-nome-jogador-confere.sql`.
-- =====================================================================

begin;

-- Toda gravação num combate começa travando a linha dele: assim nenhuma corre enquanto a função
-- troca e os combates se acertam. As leituras seguem. Se uma transação longa segura a tabela, em
-- 5 s dá erro e nada é aplicado, para a fila das gravações não crescer atrás desta: rode de novo.
set local lock_timeout = '5s';
lock table public.grid_combate in exclusive mode;

create or replace function public.grid_atualizar_aparencias(
  p_combate uuid, p_audiencia text, p_vista text)
returns boolean language plpgsql security definer set search_path = '' as $$
declare v jsonb; n bigint;
begin
  v := p_vista::jsonb;
  with
    na_vista as (
      select distinct (q->>'peca')::bigint as numero
        from jsonb_array_elements(coalesce(v->'pecas', '[]'::jsonb)) q),
    marcas as (
      select distinct (m->>'peca')::bigint as numero
        from jsonb_array_elements(coalesce(v->'marcas', '[]'::jsonb)) m),
    alvo as (
      select s.numero, a.nome_texto as nome, a.arte_ref as arte
        from na_vista s
        join public.grid_aparencia a
          on a.combate_id = p_combate and a.numero_jogadores = s.numero
       where a.nome_texto is not null or a.arte_ref is not null
      union all
      select r.numero, r.nome, r.arte
        from public.grid_vista_peca r
       where r.combate_id = p_combate and r.audiencia = p_audiencia
         and r.numero in (select numero from marcas)
         and r.numero not in (select numero from na_vista)),
    apaga as (
      delete from public.grid_vista_peca r
       where r.combate_id = p_combate and r.audiencia = p_audiencia
         and r.numero not in (select numero from alvo)
      returning 1),
    poe as (
      insert into public.grid_vista_peca as r (combate_id, audiencia, numero, nome, arte)
      select p_combate, p_audiencia, numero, nome, arte from alvo
      on conflict (combate_id, audiencia, numero) do update
        set nome = excluded.nome, arte = excluded.arte
        where (r.nome, r.arte) is distinct from (excluded.nome, excluded.arte)
      returning 1)
  select (select count(*) from apaga) + (select count(*) from poe) into n;
  return n > 0;
end;
$$;

revoke execute on function public.grid_atualizar_aparencias(uuid, text, text)
  from public, anon, authenticated, service_role;

-- Acerta o que cada combate já mostra. Só o que muda anda o `nseq` e avisa o canal.
do $$
declare c record; novo bigint;
begin
  for c in select combate_id, vista from public.grid_vista
            where audiencia = 'jogadores' and vista is not null order by combate_id loop
    if public.grid_atualizar_aparencias(c.combate_id, 'jogadores', c.vista) then
      update public.grid_vista set nseq = nseq + 1
       where combate_id = c.combate_id and audiencia = 'jogadores'
      returning nseq into novo;
      perform realtime.send(jsonb_build_object('n', novo), 'aparencia',
                            'combate:' || c.combate_id::text || ':jogadores', true);
    end if;
  end loop;
end;
$$;

commit;
