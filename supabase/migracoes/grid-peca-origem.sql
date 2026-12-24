-- =====================================================================
-- Centelha · A peça posta pela ficha, pela criatura ou improvisada.
--
-- Quem põe a peça é a função `mesa-intencao` (`?acao=por_peca`): ela lê a ficha, calcula os
-- números e grava, na mesma transação, os eventos e a linha de `grid_peca`, com a origem e os
-- números que o Mestre vê. A ficha tem de ser da mesa do combate, na leitura e na gravação.
-- Nada disto chega a um jogador: `grid_peca` segue sendo só do Mestre.
--
-- O Mestre deixa de gravar `ficha_id` e `criatura` direto: grava só o nome, a ilustração e o
-- enquadramento.
--
-- Precisa de `grid-mapa-jogadores.sql`. SÓ ACRÉSCIMOS (fora a permissão de cima), idempotente,
-- numa transação. O desfazer está em `grid-peca-origem-volta.sql`; a conferência, em
-- `grid-peca-origem-confere.sql`.
-- =====================================================================

begin;

-- Trocar a tabela espera quem a lê ou grava, e quem chega depois fica na fila atrás desta. Em 5 s
-- dá erro e nada é aplicado: rode de novo.
set local lock_timeout = '5s';

-- Nulas nas linhas que a tela grava. A `seq` é a do evento `colocada`: diz de qual intenção a
-- linha é, para a repetição da rede devolver a peça certa.
alter table public.grid_peca
  add column if not exists origem text,
  add column if not exists numeros jsonb,
  add column if not exists seq bigint;

do $$
begin
  if not exists (select 1 from pg_constraint
                  where conrelid = 'public.grid_peca'::regclass and conname = 'grid_peca_origem_chk') then
    alter table public.grid_peca add constraint grid_peca_origem_chk check (
      (origem is null and numeros is null and seq is null)
      or (numeros is not null and seq is not null and origem is not null
          and origem in ('ficha', 'criatura', 'improvisada')
          and (criatura is not null) = (origem = 'criatura')
          and (ficha_id is null or origem = 'ficha')
          and jsonb_typeof(numeros) = 'object' and octet_length(numeros::text) <= 32768));
  end if;
end;
$$;

-- ------------------------------------------------------- o que o Mestre grava direto

revoke insert, update on public.grid_peca from authenticated;
grant insert (combate_id, peca, nome, ilustracao, enquadramento) on public.grid_peca to authenticated;
grant update (nome, ilustracao, enquadramento) on public.grid_peca to authenticated;

-- --------------------------------------------------------------- a linha que sai

-- Peça nova apaga a linha da que tinha o mesmo número, como já é com o nome e a anotação.
-- Desfazer o pôr também: senão, a peça de antes, devolvida depois, viria com os números da
-- outra. Tirar não apaga, para o desfazer da retirada a trazer de volta.
create or replace function public.grid_evento_tira_origem()
returns trigger language plpgsql security definer set search_path = '' as $$
declare e jsonb := new.evento;
begin
  if e->>'tipo' = 'desfeito' then
    select g.evento into e from public.grid_evento g
     where g.combate_id = new.combate_id and g.evento->>'tipo' = 'colocada'
       and (new.evento->>'evento') ~ '^[1-9][0-9]{0,14}$' and g.seq = (new.evento->>'evento')::bigint;
  end if;
  if (e->>'peca') ~ '^[0-9]{1,10}$' then
    delete from public.grid_peca where combate_id = new.combate_id and peca = (e->>'peca')::bigint;
  end if;
  return null;
end;
$$;

revoke execute on function public.grid_evento_tira_origem()
  from public, anon, authenticated, service_role;

drop trigger if exists grid_evento_tira_origem on public.grid_evento;
create trigger grid_evento_tira_origem
  after insert on public.grid_evento
  for each row when (new.evento->>'tipo' in ('colocada', 'desfeito'))
  execute function public.grid_evento_tira_origem();

-- --------------------------------------------------------- a peça, como a tela a lê

create or replace function public.grid_peca_em_json(p public.grid_peca)
returns jsonb language sql immutable set search_path = '' as $$
  select jsonb_build_object('peca', p.peca, 'nome', p.nome, 'origem', p.origem,
    'ficha', p.ficha_id, 'criatura', p.criatura, 'numeros', p.numeros)
$$;

-- A peça que os eventos de `p_de` a `p_ate` puseram; nula se ela já saiu da tabela.
create or replace function public.grid_peca_da_intencao(p_combate uuid, p_de bigint, p_ate bigint)
returns jsonb language sql stable security definer set search_path = '' as $$
  select public.grid_peca_em_json(p) from public.grid_peca p
   where p.combate_id = p_combate and p.seq between p_de and p_ate
$$;

revoke execute on function public.grid_peca_em_json(public.grid_peca),
  public.grid_peca_da_intencao(uuid, bigint, bigint)
  from public, anon, authenticated, service_role;

-- --------------------------------------------------------- as chamadas do servidor

-- `grid_carregar_com_mapa` mais a ficha pedida, em `ficha`: `{"vaga", "texto"}`. Nula quando ela
-- não é da mesa do combate ou não existe, sem distinção. Acima de 512 KB o texto não sai do
-- banco, e vem nulo. Na repetição, no lugar da ficha vem `peca`, a que aquela intenção pôs.
create or replace function public.grid_carregar_para_por(
  p_combate uuid, p_usuario uuid, p_intencao uuid, p_ficha uuid default null)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare c jsonb; f jsonb;
begin
  c := public.grid_carregar_com_mapa(p_combate, p_usuario, p_intencao);
  if c is null then return null; end if;
  if jsonb_typeof(c->'repetida') = 'object' then
    return c || jsonb_build_object('ficha', null, 'peca', public.grid_peca_da_intencao(
      p_combate, (c#>>'{repetida,seq_de}')::bigint, (c#>>'{repetida,seq_ate}')::bigint));
  end if;
  if p_ficha is not null then
    select jsonb_build_object('vaga', p.vaga is not null,
             'texto', case when octet_length(p.ficha::text) <= 524288 then p.ficha::text end)
      into f from public.personagens p
     where p.id = p_ficha and p.mesa_id = (c->>'mesa')::uuid;
  end if;
  return c || jsonb_build_object('ficha', f, 'peca', null);
end;
$$;

-- `grid_anexar_com_mapa` mais a linha de `grid_peca`, na mesma transação. A resposta é a de lá
-- com `peca`. A repetição e o conflito não tocam na linha.
--
-- A ficha pode ter mudado entre a leitura e aqui: ela tem de ser da mesa do combate agora
-- (`23503` `ficha_desconhecida`), e a que é uma vaga só entra como peça do Mestre (`23503`
-- `vaga_sem_jogador`). A ficha se trava antes do combate, na ordem de quem apaga a mesa (as fichas
-- soltas, depois os combates) e de quem apaga a ficha (ela, depois as peças postas por ela). Na
-- ordem contrária, os dois podem se travar um ao outro.
create or replace function public.grid_anexar_peca(
  p_combate uuid, p_esperado bigint, p_autor uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean,
  p_lote text, p_vista text, p_hash_visao text, p_mapa text,
  p_nome text, p_origem text, p_ficha uuid, p_criatura text, p_numeros jsonb)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare r jsonb; f record; e jsonb; n integer;
begin
  if p_nome is null or p_origem is null or p_numeros is null
     or (p_origem = 'ficha') <> (p_ficha is not null) then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;
  if p_ficha is not null then
    select p.mesa_id, p.vaga into f from public.personagens p where p.id = p_ficha for share;
  end if;
  r := public.grid_anexar_com_mapa(p_combate, p_esperado, p_autor, p_intencao, p_eventos,
    p_instantaneo, p_hash, p_base, p_lote, p_vista, p_hash_visao, p_mapa);
  if not (r->>'ok')::boolean then return r; end if;
  if (r->>'repetida')::boolean then
    return r || jsonb_build_object('peca', public.grid_peca_da_intencao(
      p_combate, (r->>'seq_de')::bigint, (r->>'seq_ate')::bigint));
  end if;

  select count(*) into n from jsonb_array_elements(p_eventos) x where x->>'tipo' = 'colocada';
  if n <> 1 then
    raise exception 'esperava_uma_colocada' using errcode = '22023';
  end if;
  select x into e from jsonb_array_elements(p_eventos) x where x->>'tipo' = 'colocada';
  if p_ficha is not null then
    if f.mesa_id is distinct from (select c.mesa_id from public.grid_combate c where c.id = p_combate) then
      raise exception 'ficha_desconhecida' using errcode = '23503';
    end if;
    if f.vaga is not null and jsonb_typeof(e#>'{corpo,dono}') = 'number' then
      raise exception 'vaga_sem_jogador' using errcode = '23503';
    end if;
  end if;
  insert into public.grid_peca (combate_id, peca, nome, ficha_id, criatura, origem, numeros, seq)
  values (p_combate, (e->>'peca')::bigint, p_nome, p_ficha, p_criatura, p_origem, p_numeros, (e->>'seq')::bigint);
  return r || jsonb_build_object('peca', public.grid_peca_da_intencao(
    p_combate, (r->>'seq_de')::bigint, (r->>'seq_ate')::bigint));
end;
$$;

revoke execute on function
  public.grid_carregar_para_por(uuid, uuid, uuid, uuid),
  public.grid_anexar_peca(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text,
    text, text, uuid, text, jsonb)
  from public, anon, authenticated;
grant execute on function
  public.grid_carregar_para_por(uuid, uuid, uuid, uuid),
  public.grid_anexar_peca(uuid, bigint, uuid, uuid, jsonb, text, text, boolean, text, text, text, text,
    text, text, uuid, text, jsonb)
  to service_role;

-- ------------------------------------------------------------- leitura (do Mestre)

-- As peças com origem, para a tela do Mestre ao abrir. A que foi tirada do tabuleiro continua
-- na lista. Combate que não existe e combate de outro dão o mesmo erro.
create or replace function public.grid_pecas_do_mestre(p_combate uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not exists (select 1 from public.grid_combate where id = p_combate)
     or not public.grid_mestre_do_combate(p_combate) then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(public.grid_peca_em_json(p) order by p.peca)
      from public.grid_peca p where p.combate_id = p_combate and p.origem is not null), '[]'::jsonb);
end;
$$;

revoke execute on function public.grid_pecas_do_mestre(uuid) from public, anon, service_role;
grant execute on function public.grid_pecas_do_mestre(uuid) to authenticated;

notify pgrst, 'reload schema';

commit;
