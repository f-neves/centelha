-- Desfaz `grid-nome-jogador.sql`: a função volta à de `grid-aparencia.sql`, que pula as peças
-- do grupo. As escolhas do Mestre ficam gravadas, e o nome e a arte das peças de jogador somem da
-- vista do grupo ali mesmo: a volta acerta todos os combates, como a migração.
--
-- Roda ANTES de `grid-aparencia-volta.sql`.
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
        from jsonb_array_elements(coalesce(v->'pecas', '[]'::jsonb)) q
       where jsonb_typeof(q->'dono') is distinct from 'number'),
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
