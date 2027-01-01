-- O canal só do Mestre, `combate:<id>:mestre`: avisa as outras abas dele de que há evento novo, também do que o grupo não vê e
-- por isso não passa no canal dos jogadores (ADR 0018). A mensagem é `{"s": <o último evento>}`, e mais nada: a tela
-- busca o resto pela leitura de sempre.
--
-- Ouve quem abre a tela do Mestre: a porta é a mesma das leituras dele, `grid_mestre_do_combate`. Ninguém fala no canal
-- além do banco: não há política de envio.
--
-- O gatilho fica na tabela, e pega todo caminho que grava evento. O aviso que falha não derruba a gravação: a tela ainda
-- confere a cada 30 s.
--
-- Depois de `grid-vista.sql`. Só acrescenta: o canal dos jogadores e a política dele ficam como estão. A ordem com a tela é
-- livre: sem o canal, ela fica como antes. Roda numa transação e pode rodar de novo. Em 5 s de espera dá erro e nada é
-- aplicado: rode de novo.
-- Volta: `grid-canal-do-mestre-volta.sql`. Confere: `grid-canal-do-mestre-confere.sql`.

begin;
set local lock_timeout = '5s';

-- Qualquer outro tópico, torto ou nulo, dá falso sem exceção: uma exceção aqui derrubaria a leitura de todo canal privado.
create or replace function public.grid_ouve_topico_mestre(p_topico text)
returns boolean language plpgsql stable security definer set search_path = '' as $$
begin
  if p_topico is null
     or p_topico !~ '^combate:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}:mestre$' then
    return false;
  end if;
  return coalesce(public.grid_mestre_do_combate(substring(p_topico from 9 for 36)::uuid), false);
end;
$$;

create or replace function public.grid_avisa_mestre()
returns trigger language plpgsql security definer set search_path = '' as $$
begin
  begin
    perform realtime.send(jsonb_build_object('s', new.seq), 'seq', 'combate:' || new.id::text || ':mestre', true);
  exception when others then
    raise warning 'grid_avisa_mestre: %', sqlstate;
  end;
  return null;
end;
$$;

revoke execute on function public.grid_ouve_topico_mestre(text), public.grid_avisa_mestre()
  from public, anon, authenticated, service_role;
-- O Realtime avalia a política com o papel do usuário.
grant execute on function public.grid_ouve_topico_mestre(text) to authenticated;

drop policy if exists grid_ouvir_combate_mestre on realtime.messages;
create policy grid_ouvir_combate_mestre on realtime.messages
  for select to authenticated
  using (realtime.messages.extension = 'broadcast'
         and public.grid_ouve_topico_mestre((select realtime.topic())));

create or replace trigger grid_combate_avisa_mestre
  after update of seq on public.grid_combate
  for each row when (old.seq is distinct from new.seq)
  execute function public.grid_avisa_mestre();

notify pgrst, 'reload schema';

commit;
