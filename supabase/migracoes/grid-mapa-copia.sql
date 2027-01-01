-- A cópia do desenho que o combate usa (ADR 0023, item 1), e o teto novo dos mapas da mesa.
--
--   grid_guardar_mapa    o id do mapa da mesa com este texto: o que já existe, ou um novo. Dois pedidos juntos com o
--                        mesmo texto dão um id só. Nenhum mapa se apaga sozinho.
--   o teto               de 50 para 200 mapas por mesa, com a soma dos textos até 50 MiB. Vale para toda gravação em
--                        `grid_mapa`, também a direta. A mesa que já passa da soma não perde nada: só não grava mapa
--                        novo, e ainda reaproveita os que tem.
--
-- A tabela `grid_mapa` não muda: troca-se só o gatilho do teto, que era o de `grid-combates.sql`. Sempre depois dele,
-- que, aplicado de novo, traz o teto antigo. Roda numa transação e pode rodar de novo. Trocar o gatilho espera quem usa
-- `grid_mapa`; em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `grid-mapa-copia-volta.sql`. Confere: `grid-mapa-copia-confere.sql`.

begin;
set local lock_timeout = '5s';

-- A mesma trava de antes, por mesa. Números sem medida, a rever com o uso.
create or replace function public.grid_teto_dos_mapas()
returns trigger language plpgsql security definer set search_path = '' as $$
declare m uuid; n bigint; soma bigint;
begin
  for m in select distinct x.mesa_id from novas x order by 1 loop
    perform pg_advisory_xact_lock(hashtextextended('grid_mapa:' || m::text, 0));
    select count(*), sum(octet_length(g.texto)) into n, soma from public.grid_mapa g where g.mesa_id = m;
    if n > 200 then
      raise exception 'mapas_demais' using errcode = 'PT413';
    end if;
    if soma > 52428800 then
      raise exception 'mapas_sem_espaco' using errcode = 'PT413';
    end if;
  end loop;
  return null;
end;
$$;

drop trigger if exists grid_mapa_teto on public.grid_mapa;
create trigger grid_mapa_teto
  after insert on public.grid_mapa referencing new table as novas
  for each statement execute function public.grid_teto_dos_mapas();

-- Só do Mestre da mesa. Compara o texto inteiro: o banco olha o tamanho antes, e só abre os textos do mesmo tamanho. Com
-- mais de um igual, prefere o do mesmo nome, e depois o mais antigo. O reaproveitado segue com o nome que tinha.
create or replace function public.grid_guardar_mapa(p_mesa uuid, p_nome text, p_texto text)
returns uuid language plpgsql security definer set search_path = '' as $$
declare r uuid;
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  if octet_length(p_texto) > 4194304 then
    raise exception 'mapa_grande' using errcode = 'PT413';
  end if;
  perform pg_advisory_xact_lock(hashtextextended('grid_mapa:' || p_mesa::text, 0));
  select g.id into r from public.grid_mapa g where g.mesa_id = p_mesa and g.texto = p_texto
   order by (g.nome = p_nome) is true desc, g.criado_em, g.id limit 1;
  if r is null then
    insert into public.grid_mapa (mesa_id, nome, texto, criado_por) values (p_mesa, p_nome, p_texto, auth.uid())
      returning id into r;
  end if;
  return r;
end;
$$;

revoke execute on function public.grid_teto_dos_mapas(), public.grid_guardar_mapa(uuid, text, text)
  from public, anon, authenticated, service_role;
grant execute on function public.grid_guardar_mapa(uuid, text, text) to authenticated;

notify pgrst, 'reload schema';

commit;
