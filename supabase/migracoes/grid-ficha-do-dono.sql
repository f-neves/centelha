-- =====================================================================
-- Centelha · O dono abre a ficha da peça dele (ADR 0022).
--
-- `grid_ficha_da_peca` recebe o combate e a peça, no número que a página do jogador conhece, e devolve o id da
-- ficha de onde ela veio, só ao dono. A regra de quem é o dono é a do pedido (`grid-pedido.sql`): o `jogador` da
-- mesa do combate, com a peça na vista do grupo e o N dele nela. Em qualquer outro caso a resposta é uma só, o
-- nulo. A ficha em si se lê como sempre, com as permissões do site.
--
-- `grid_peca` guarda o número do motor, e a vista traz o do grupo. A conversão é a mesma do motor
-- (`crates/centelha-grid/src/board/number.rs`), com a chave do combate, e a prova a confere com o vetor dele.
--
-- Precisa de `grid-peca-origem.sql` e de `grid-pedido.sql`. SÓ ACRÉSCIMOS (nenhuma tabela, e nenhuma função
-- existente muda), idempotente, numa transação. O desfazer está em `grid-ficha-do-dono-volta.sql`; a
-- conferência, em `grid-ficha-do-dono-confere.sql`.
-- =====================================================================

begin;

-- ------------------------------------- por dentro (ninguém executa direto)

-- O número do motor da peça que os jogadores veem como `p_numero`, de 0 a 4294967295: a volta de uma rede de
-- Feistel de 8 voltas sobre as duas metades de 16 bits. A função de cada volta são os 16 bits de baixo do
-- SipHash-2-4 de 11 bytes: a audiência (a dos jogadores é 0, em 8 bytes), a volta (1) e a metade (2).
--
-- As contas são de 64 bits sem sinal num `bigint`: o `<<` descarta o que passa, o `>>` repete o sinal e por isso
-- leva a máscara, e a soma, que daria erro ao passar, é feita em duas partes de 32 bits.
create or replace function public.grid_numero_do_motor(p_chave bytea, p_numero bigint)
returns bigint language plpgsql immutable strict security definer set search_path = '' as $$
declare
  m constant bigint := 4294967295;
  k0 bigint := 0; k1 bigint := 0;
  -- O estado do SipHash, e o que ele é depois do primeiro bloco.
  v0 bigint; v1 bigint; v2 bigint; v3 bigint;
  i0 bigint; i1 bigint; i2 bigint; i3 bigint;
  bloco bigint; s bigint;
  l bigint := (p_numero >> 16) & 65535;
  r bigint := p_numero & 65535;
begin
  -- As duas palavras da chave, em little-endian.
  for i in 0..7 loop
    k0 := k0 | (get_byte(p_chave, i)::bigint << (8 * i));
    k1 := k1 | (get_byte(p_chave, 8 + i)::bigint << (8 * i));
  end loop;
  i0 := k0 # 8317987319222330741;
  i1 := k1 # 7237128888997146477;
  i2 := k0 # 7816392313619706465;
  i3 := k1 # 8387220255154660723;

  -- O 8 é só o primeiro bloco da mensagem, a audiência: é zero e igual nas 8 voltas, e se conta uma vez.
  for volta in reverse 8..0 loop
    -- O segundo bloco: a volta, a metade e, no último byte, o tamanho da mensagem.
    bloco := case when volta = 8 then 0 else volta | (l << 8) | (11::bigint << 56) end;
    v0 := i0; v1 := i1; v2 := i2; v3 := i3 # bloco;
    -- Dois passos por bloco, e quatro para fechar.
    for passo in 1..case when volta = 8 then 2 else 6 end loop
      if passo = 3 then
        v0 := v0 # bloco;
        v2 := v2 # 255;
      end if;
      s := (v0 & m) + (v1 & m);
      v0 := (((v0 >> 32) + (v1 >> 32) + (s >> 32)) << 32) | (s & m);
      s := (v2 & m) + (v3 & m);
      v2 := (((v2 >> 32) + (v3 >> 32) + (s >> 32)) << 32) | (s & m);
      v1 := ((v1 << 13) | ((v1 >> 51) & 8191)) # v0;
      v3 := ((v3 << 16) | ((v3 >> 48) & 65535)) # v2;
      v0 := (v0 << 32) | ((v0 >> 32) & m);
      s := (v2 & m) + (v1 & m);
      v2 := (((v2 >> 32) + (v1 >> 32) + (s >> 32)) << 32) | (s & m);
      s := (v0 & m) + (v3 & m);
      v0 := (((v0 >> 32) + (v3 >> 32) + (s >> 32)) << 32) | (s & m);
      v1 := ((v1 << 17) | ((v1 >> 47) & 131071)) # v2;
      v3 := ((v3 << 21) | ((v3 >> 43) & 2097151)) # v0;
      v2 := (v2 << 32) | ((v2 >> 32) & m);
    end loop;
    if volta = 8 then
      i0 := v0; i1 := v1; i2 := v2; i3 := v3;
    else
      s := (r # v0 # v1 # v2 # v3) & 65535;
      r := l;
      l := s;
    end if;
  end loop;
  return (l << 16) | r;
end;
$$;

revoke execute on function public.grid_numero_do_motor(bytea, bigint)
  from public, anon, authenticated, service_role;

-- ------------------------------------------------------------- do navegador

-- O id da ficha da peça `p_peca`, no número da vista, ao dono dela. Nulo em todo o resto: a peça de outro, a que o
-- grupo não vê, a que não existe, a dele que não veio de ficha (ou cuja ficha foi apagada), o combate de outra
-- mesa e o que não existe. Nada na resposta diz qual foi.
create or replace function public.grid_ficha_da_peca(p_combate uuid, p_peca bigint)
returns uuid language plpgsql stable security definer set search_path = '' as $$
declare meu bigint;
begin
  select j.n into meu from public.grid_combate c
    join public.grid_jogador j on j.mesa_id = c.mesa_id and j.usuario = auth.uid()
   where c.id = p_combate and public.grid_eh_jogador(c.mesa_id, j.usuario);
  if meu is null or not public.grid_peca_do_jogador(public.grid_pecas_da_vista(p_combate), p_peca, meu) then
    return null;
  end if;
  return (select p.ficha_id from public.grid_chave k
            join public.grid_peca p on p.combate_id = k.combate_id
             and p.peca = public.grid_numero_do_motor(k.chave, p_peca)
           where k.combate_id = p_combate);
end;
$$;

revoke execute on function public.grid_ficha_da_peca(uuid, bigint) from public, anon, service_role;
grant execute on function public.grid_ficha_da_peca(uuid, bigint) to authenticated;

notify pgrst, 'reload schema';

commit;
