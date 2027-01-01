-- Os desenhos de mapa do Mestre (ADR 0023, item 1): a tabela `grid_desenho`, da mesa.
--
-- O desenho é o que o Mestre edita, e pode estar incompleto: o banco guarda o texto sem o ler, e só confere o tamanho. O mapa do combate
-- segue em `grid_mapa`, que este arquivo não toca: nada liga um ao outro, e apagar o desenho não mexe em combate.
-- Lê e grava qualquer Mestre da mesa, e mais ninguém. Tudo passa pelas funções: a tabela não tem concessão nem
-- política, e quem não é o Mestre recebe a mesma recusa (`P0002`) do que não existe.
--
-- Depois de `grid-mesa.sql` (usa a `grid_sou_mestre`). Só acrescenta. Roda numa transação e pode rodar de novo. A
-- chave estrangeira espera quem grava em `mesas`; quem lê não espera. Em 5 s dá erro e nada é aplicado: rode de novo.
-- Volta: `grid-desenhos-volta.sql`, que se recusa enquanto houver desenho. Conta: `grid-desenhos-contar.sql`.
-- Confere: `grid-desenhos-confere.sql`.

begin;
set local lock_timeout = '5s';

create table if not exists public.grid_desenho (
  -- Quem escolhe é o navegador: o pedido repetido de quem criou e não recebeu a resposta não cria outro.
  id        uuid primary key,
  mesa_id   uuid not null references public.mesas(id) on delete cascade,
  -- Até 120 letras, como em `grid_mapa`, que recebe a cópia.
  nome      text not null constraint grid_desenho_nome_check
            check (char_length(nome) between 1 and 120 and nome !~ '[[:cntrl:]]' and nome ~ '[^[:space:]]'),
  -- 1 MiB. O mapa do combate vai até 4.
  texto     text not null constraint grid_desenho_texto_check check (octet_length(texto) <= 1048576),
  -- Sobe de um em um a cada texto novo. O nome não a muda.
  versao    bigint not null default 1 constraint grid_desenho_versao_check check (versao >= 1),
  criado_em timestamptz not null default now(),
  mudado_em timestamptz not null default now()
);
create index if not exists grid_desenho_mesa_idx on public.grid_desenho (mesa_id);
comment on table public.grid_desenho is
  'Os desenhos de mapa da mesa, só do Mestre dela, pelas funções `grid_*_desenho*`. O mapa do combate é a cópia em `grid_mapa`.';

alter table public.grid_desenho enable row level security;
revoke all on table public.grid_desenho from public, anon, authenticated, service_role;

-- A lista da mesa, sem o texto: do último salvo ao mais antigo. `tamanho` em bytes.
create or replace function public.grid_desenhos_da_mesa(p_mesa uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  return coalesce((
    select jsonb_agg(jsonb_build_object('id', d.id, 'nome', d.nome, 'versao', d.versao,
             'criado_em', d.criado_em, 'mudado_em', d.mudado_em, 'tamanho', octet_length(d.texto)) order by d.mudado_em desc, d.id)
      from public.grid_desenho d where d.mesa_id = p_mesa), '[]'::jsonb);
end;
$$;

-- Um desenho inteiro, com a versão que o salvar pede de volta.
create or replace function public.grid_ler_desenho(p_desenho uuid)
returns jsonb language plpgsql stable security definer set search_path = '' as $$
declare r jsonb;
begin
  select jsonb_build_object('id', d.id, 'mesa', d.mesa_id, 'nome', d.nome, 'versao', d.versao,
           'criado_em', d.criado_em, 'mudado_em', d.mudado_em, 'tamanho', octet_length(d.texto), 'texto', d.texto)
    into r from public.grid_desenho d where d.id = p_desenho and public.grid_sou_mestre(d.mesa_id);
  if r is null then
    raise exception 'desenho_inexistente' using errcode = 'P0002';
  end if;
  return r;
end;
$$;

-- Guarda um desenho novo, na versão 1, e devolve a linha dele como na lista. O mesmo id com o mesmo nome e texto, na
-- mesma mesa, devolve a que já existe. Qualquer outro id já usado é `id_recusado`, sem dizer onde: nesta mesa ou noutra.
-- A trava é da mesa: dos pedidos que chegam juntos, cada um conta já com o que o outro gravou.
create or replace function public.grid_criar_desenho(p_mesa uuid, p_id uuid, p_nome text, p_texto text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare serve boolean;
begin
  if not public.grid_sou_mestre(p_mesa) then
    raise exception 'mesa_inexistente' using errcode = 'P0002';
  end if;
  if octet_length(p_texto) > 1048576 then
    raise exception 'desenho_grande' using errcode = 'PT413';
  end if;
  perform pg_advisory_xact_lock(hashtextextended('grid_desenho:' || p_mesa::text, 0));
  select d.nome = p_nome and d.texto = p_texto into serve
    from public.grid_desenho d where d.id = p_id and d.mesa_id = p_mesa;
  if not found then
    if (select count(*) from public.grid_desenho d where d.mesa_id = p_mesa) >= 50 then
      raise exception 'desenhos_demais' using errcode = 'PT413';
    end if;
    insert into public.grid_desenho (id, mesa_id, nome, texto) values (p_id, p_mesa, p_nome, p_texto)
      on conflict (id) do nothing;
    serve := found;
  end if;
  if serve is not true then
    raise exception 'id_recusado' using errcode = 'PT409';
  end if;
  return (select jsonb_build_object('id', d.id, 'nome', d.nome, 'versao', d.versao,
            'criado_em', d.criado_em, 'mudado_em', d.mudado_em, 'tamanho', octet_length(d.texto))
            from public.grid_desenho d where d.id = p_id);
end;
$$;

-- Troca o texto, se `p_versao` é a de agora. Senão não grava e diz a de agora. O texto igual ao guardado é aceito em
-- qualquer versão, sem gravar nada: é o pedido repetido de quem salvou e não recebeu a resposta.
create or replace function public.grid_salvar_desenho(p_desenho uuid, p_versao bigint, p_texto text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare d record;
begin
  select x.versao, x.mudado_em, x.texto = p_texto as igual into d
    from public.grid_desenho x where x.id = p_desenho and public.grid_sou_mestre(x.mesa_id) for update;
  if not found then
    raise exception 'desenho_inexistente' using errcode = 'P0002';
  end if;
  if octet_length(p_texto) > 1048576 then
    raise exception 'desenho_grande' using errcode = 'PT413';
  end if;
  if d.igual then
    return jsonb_build_object('ok', true, 'versao', d.versao, 'mudado_em', d.mudado_em);
  end if;
  if d.versao is distinct from p_versao then
    return jsonb_build_object('ok', false, 'recusa', 'versao_velha', 'versao', d.versao, 'mudado_em', d.mudado_em);
  end if;
  update public.grid_desenho x set texto = p_texto, versao = x.versao + 1, mudado_em = now()
   where x.id = p_desenho returning x.versao, x.mudado_em into d.versao, d.mudado_em;
  return jsonb_build_object('ok', true, 'versao', d.versao, 'mudado_em', d.mudado_em);
end;
$$;

-- Só o nome: a versão e a data são do texto, e a aba que está editando segue podendo salvar.
create or replace function public.grid_renomear_desenho(p_desenho uuid, p_nome text)
returns void language plpgsql security definer set search_path = '' as $$
begin
  update public.grid_desenho d set nome = p_nome where d.id = p_desenho and public.grid_sou_mestre(d.mesa_id);
  if not found then
    raise exception 'desenho_inexistente' using errcode = 'P0002';
  end if;
end;
$$;

create or replace function public.grid_apagar_desenho(p_desenho uuid)
returns void language plpgsql security definer set search_path = '' as $$
begin
  delete from public.grid_desenho d where d.id = p_desenho and public.grid_sou_mestre(d.mesa_id);
  if not found then
    raise exception 'desenho_inexistente' using errcode = 'P0002';
  end if;
end;
$$;

revoke execute on function public.grid_desenhos_da_mesa(uuid), public.grid_ler_desenho(uuid),
  public.grid_criar_desenho(uuid, uuid, text, text), public.grid_salvar_desenho(uuid, bigint, text),
  public.grid_renomear_desenho(uuid, text), public.grid_apagar_desenho(uuid)
  from public, anon, service_role;
grant execute on function public.grid_desenhos_da_mesa(uuid), public.grid_ler_desenho(uuid),
  public.grid_criar_desenho(uuid, uuid, text, text), public.grid_salvar_desenho(uuid, bigint, text),
  public.grid_renomear_desenho(uuid, text), public.grid_apagar_desenho(uuid)
  to authenticated;

notify pgrst, 'reload schema';

commit;
