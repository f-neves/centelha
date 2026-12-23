-- =====================================================================
-- Centelha · O dono da peça que o Mestre põe tem de ser jogador da mesa.
--
-- O motor não sabe quem é da mesa, e o N novo é o maior mais 1: a peça posta com um N que
-- ainda não existe seria de quem entrasse em seguida. Ao gravar uma peça nova (o evento
-- `colocada`) com dono jogador, o N tem de ser de uma conta que é jogadora da mesa agora.
-- Senão, `23503` `dono_invalido`, e a função `mesa-intencao` responde a recusa com a frase.
--
-- Só ao pôr: a peça de quem saiu depois fica, e o desfazer que a devolve não passa por
-- aqui (o evento dele é `desfeito`).
--
-- Precisa de `grid-jogador.sql`. SÓ ACRÉSCIMOS, idempotente, numa transação. O desfazer
-- está em `grid-dono-volta.sql`; a conferência, em `grid-dono-confere.sql`.
-- =====================================================================

begin;

create or replace function public.grid_confere_dono()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  if not exists (
    select 1 from public.grid_combate c
      join public.grid_jogador j on j.mesa_id = c.mesa_id
     where c.id = new.combate_id
       and j.n = (new.evento#>>'{corpo,dono}')::numeric
       and public.grid_eh_jogador(c.mesa_id, j.usuario)) then
    raise exception 'dono_invalido' using errcode = '23503';
  end if;
  return new;
end;
$$;

revoke execute on function public.grid_confere_dono()
  from public, anon, authenticated, service_role;

-- A peça do Mestre tem o dono em texto (`mestre`) e nem chama a função.
drop trigger if exists grid_evento_confere_dono on public.grid_evento;
create trigger grid_evento_confere_dono
  before insert on public.grid_evento
  for each row when (new.evento->>'tipo' = 'colocada' and jsonb_typeof(new.evento#>'{corpo,dono}') = 'number')
  execute function public.grid_confere_dono();

commit;
