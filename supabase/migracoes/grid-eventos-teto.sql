-- O teto de eventos por intenção sobe de 256 para 1.100.
--
-- Quando uma porta fecha ou uma peça some, o motor grava uma ordem por peça que perdeu o alvo: até
-- 1.026 eventos, e nenhum pode faltar. Com 256, o banco recusava a intenção inteira. O fechamento
-- do Tick segue em 256: quem o corta é o motor.
--
-- Só troca `grid_anexar_eventos` (nasce em `grid-mesa.sql`, que, aplicado de novo, traz o teto
-- antigo), e nela só o número. Permissões e dono ficam. Idempotente. Volta e confere ao lado.
begin;

create or replace function public.grid_anexar_eventos(
  p_combate uuid, p_esperado bigint, p_autor uuid, p_intencao uuid,
  p_eventos jsonb, p_instantaneo text, p_hash text, p_base boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare
  c record; r record; n integer; novo bigint; inst bytea;
begin
  if p_combate is null or p_esperado is null or p_autor is null
     or p_intencao is null or p_instantaneo is null or p_hash is null
     or p_eventos is null or p_base is null then
    raise exception 'argumento_nulo' using errcode = '22004';
  end if;

  select * into c from public.grid_combate where id = p_combate for update;
  if not found then
    raise exception 'combate_inexistente' using errcode = 'P0002';
  end if;
  -- Até a frente 3, só o Mestre do combate grava.
  if c.mestre_id is distinct from p_autor
     or not public.grid_eh_mestre(c.mesa_id, p_autor) then
    raise exception 'sem_permissao' using errcode = '42501';
  end if;

  select * into r from public.grid_intencao
   where combate_id = p_combate and id = p_intencao;
  if found then
    return jsonb_build_object(
      'ok', true, 'repetida', true, 'seq', c.seq,
      'seq_de', r.seq_de, 'seq_ate', r.seq_ate, 'hash', r.hash, 'base', false,
      'eventos', (select coalesce(jsonb_agg(e.evento order by e.seq), '[]'::jsonb)
                    from public.grid_evento e
                   where e.combate_id = p_combate
                     and e.seq between r.seq_de and r.seq_ate));
  end if;

  if c.seq <> p_esperado then
    return jsonb_build_object('ok', false, 'conflito', true, 'seq', c.seq);
  end if;

  if jsonb_typeof(p_eventos) <> 'array' then
    raise exception 'eventos_nao_e_lista' using errcode = '22023';
  end if;
  n := jsonb_array_length(p_eventos);
  if n < 1 or n > 1100 then
    raise exception 'eventos_fora_da_faixa' using errcode = '22023';
  end if;

  insert into public.grid_evento (combate_id, seq, evento, autor)
  select p_combate, p_esperado + e.ord, e.valor, p_autor
    from jsonb_array_elements(p_eventos) with ordinality as e(valor, ord);
  novo := p_esperado + n;

  inst := decode(p_instantaneo, 'base64');
  update public.grid_combate
     set seq = novo, instantaneo = inst, hash = p_hash
   where id = p_combate;

  insert into public.grid_intencao (combate_id, id, seq_de, seq_ate, hash)
  values (p_combate, p_intencao, p_esperado + 1, novo, p_hash);

  -- Um `desfeito` aponta para um evento anterior: número inteiro, de 1 até o
  -- `seq` anterior ao dele. Qualquer outra coisa desfaz o lote inteiro.
  for r in
    select e.seq as proprio, e.evento->'evento' as alvo
      from public.grid_evento e
     where e.combate_id = p_combate and e.seq > p_esperado
       and e.evento->>'tipo' = 'desfeito'
  loop
    if jsonb_typeof(r.alvo) is distinct from 'number'
       or (r.alvo #>> '{}') !~ '^[1-9][0-9]{0,14}$'
       or (r.alvo #>> '{}')::bigint >= r.proprio then
      raise exception 'desfeito_invalido' using errcode = '22023';
    end if;
    delete from public.grid_base
     where combate_id = p_combate and seq >= (r.alvo #>> '{}')::bigint;
  end loop;

  if p_base then
    insert into public.grid_base (combate_id, seq, instantaneo, hash)
    values (p_combate, novo, inst, p_hash)
    on conflict (combate_id, seq) do update
      set instantaneo = excluded.instantaneo, hash = excluded.hash;
    delete from public.grid_base
     where combate_id = p_combate and seq > 0
       and seq not in (select b.seq from public.grid_base b
                        where b.combate_id = p_combate and b.seq > 0
                        order by b.seq desc limit 2);
  end if;

  return jsonb_build_object(
    'ok', true, 'repetida', false, 'seq', novo,
    'seq_de', p_esperado + 1, 'seq_ate', novo, 'hash', p_hash, 'base', p_base);
end;
$$;

notify pgrst, 'reload schema';

commit;
