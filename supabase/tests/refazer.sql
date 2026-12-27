-- Rode pelo rodar.sh (que recria o banco de teste e só roda em servidor local).
-- As provas do refazer do Mestre no banco (grid-refazer-peca.sql), depois do `encerrar.sql` (usa as
-- funções `t.*` de lá). Roda como dono, com `-v` em `refazer_sql` e `volta_sql`. Os eventos são
-- escritos à mão, na forma que o motor grava.
--
-- Ordem: a linha que volta igual, a peça escondida, dois pôr com o mesmo número, o descarte, os
-- bases, a ficha que mudou, a peça sem linha, o desfazer de uma peça só, a repetição e o conflito, o `restaurado` torto, quem
-- não lê, o combate apagado, e a migração de novo e a volta. Com outra sessão no meio: `fila_refazer.sh`.

\set ON_ERROR_STOP on
\encoding UTF8

\set mestre '''aaaaaaaa-bbbb-0000-0000-000000000001'''
\set ja     '''aaaaaaaa-bbbb-0000-0000-000000000003'''
\set outro  '''aaaaaaaa-bbbb-0000-0000-000000000005'''
\set mesa   '''bbbbbbbb-bbbb-0000-0000-000000000001'''
\set mesa2  '''bbbbbbbb-bbbb-0000-0000-000000000002'''
\set mapa   '''cccccccc-bbbb-0000-0000-000000000001'''
\set c1     '''dddddddd-bbbb-0000-0000-000000000001'''
\set c2     '''dddddddd-bbbb-0000-0000-000000000002'''
\set kael   '''eeeeeeee-bbbb-0000-0000-000000000001'''
\set some   '''eeeeeeee-bbbb-0000-0000-000000000002'''
\set muda   '''eeeeeeee-bbbb-0000-0000-000000000003'''

reset role;
select t.jwt(null);
insert into auth.users (id) values (:mestre), (:ja), (:outro);
insert into public.mesas (id, nome, mestre_id) values (:mesa, 'Mesa do refazer', :mestre), (:mesa2, 'Outra', :outro);
insert into public.mesa_membros (mesa_id, user_id, papel) values
  (:mesa, :mestre, 'mestre'), (:mesa, :ja, 'jogador'), (:mesa2, :outro, 'mestre');
insert into public.grid_mapa (id, mesa_id, nome, texto, criado_por) values (:mapa, :mesa, 'Sala', '{"v":4}', :mestre);
select t.combate(:c1, :mesa, :mapa, :mestre);
select t.combate(:c2, :mesa, :mapa, :mestre);
insert into public.grid_base (combate_id, seq, instantaneo, hash) values (:c1, 0, '\x010203', '0123456789abcdef');
insert into public.personagens (id, nome, dono_id, mesa_id, ficha) values
  (:kael, 'Kael', :ja, :mesa, '{"a": 1}'), (:some, 'Some', :ja, :mesa, '{}'), (:muda, 'Muda', :ja, :mesa, '{}');
select t.ok((t.pergunta(:ja, format('public.grid_abrir_do_jogador(%L)', :c1))::jsonb)->'eu' = '1', 'o jogador tem o N 1');

-- Grava estes eventos numa intenção só, no lance em que o combate está: o que cada um não diz (`v` e `seq`) entra aqui.
create or replace function t.grava(p_c uuid, p_eventos jsonb, p_base boolean default false, p_id uuid default gen_random_uuid(),
  p_atras bigint default 0, p_como text default 'grid_anexar_com_mapa', p_quem uuid default 'aaaaaaaa-bbbb-0000-0000-000000000001')
returns text language sql as $$
  select t.do_servidor(format('public.%s(%L, %s, %L, %L, %L, ''BAUG'', ''1111111111111111'', %L, null, null, null, null)',
    p_como, p_c, c.seq - p_atras, p_quem, p_id,
    (select jsonb_agg(x || jsonb_build_object('v', 1, 'seq', c.seq - p_atras + i) order by i) from jsonb_array_elements(p_eventos) with ordinality e(x, i)),
    p_base)) from public.grid_combate c where c.id = p_c
$$;
-- Põe a peça pela ficha, pela criatura ou improvisada; `p_mais` são os eventos que vêm junto.
create or replace function t.traz(p_c uuid, p_peca bigint, p_nome text, p_origem text default 'improvisada', p_ficha uuid default null,
  p_criatura text default null, p_numeros text default '{"raio": 23, "fah": 1.50}', p_mais jsonb default '[]', p_id uuid default gen_random_uuid())
returns text language sql as $$
  select t.do_servidor(format('public.grid_anexar_peca(%L, %s, ''aaaaaaaa-bbbb-0000-0000-000000000001'', %L, %L, ''BAUG'', ''1111111111111111'', false,
      null, null, null, null, %L, %L, %L, %L, %L)', p_c, c.seq, p_id,
    (select jsonb_agg(x || jsonb_build_object('v', 1, 'seq', c.seq + i, 'peca', p_peca) order by i)
       from jsonb_array_elements('[{"tipo":"colocada","corpo":{"dono":"mestre"}}]' || p_mais) with ordinality e(x, i)),
    p_nome, p_origem, p_ficha, p_criatura, p_numeros)) from public.grid_combate c where c.id = p_c
$$;
create or replace function t.marca(p_tipo text, variadic p_alvos bigint[]) returns jsonb language sql as $$
  select jsonb_agg(jsonb_build_object('tipo', p_tipo, 'evento', a) order by i) from unnest(p_alvos) with ordinality x(a, i)
$$;
-- As linhas do combate, em texto: igual é igual byte a byte, com o endereço de tudo.
create or replace function t.linhas(p_c uuid) returns text language sql as $$
  select coalesce(string_agg(p::text, E'\n' order by p.peca), '') from public.grid_peca p where p.combate_id = p_c
$$;
create or replace function t.guardadas(p_c uuid) returns text language sql as $$
  select coalesce(string_agg(g.seq || ':' || (g.linha->>'nome'), ' ' order by g.seq), '') from public.grid_peca_guardada g where g.combate_id = p_c
$$;
create or replace function t.em(p_c uuid) returns bigint language sql as $$ select seq from public.grid_combate where id = p_c $$;
create or replace function t.os_bases(p_c uuid) returns text language sql as $$
  select string_agg(seq::text, ' ' order by seq) from public.grid_base where combate_id = p_c
$$;

-- -------------------------------------------------------- a linha que volta igual
select t.traz(:c1, 9, 'Vizinha');
select t.traz(:c1, 1, 'Kael', 'ficha', :kael);
select t.ok(t.direto(:mestre, format('update public.grid_peca set nome = ''Kael, o "velho"'', ilustracao = ''x.webp'',
  enquadramento = ''{"x": 1.0}'' where combate_id = %L and peca = 1', :c1)) = '1', 'o Mestre muda o nome e a arte depois de pôr');
select t.linhas(:c1) as inteira \gset
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', 2))) and t.linhas(:c1) not like '%velho%' and t.linhas(:c1) like '%Vizinha%'
  and t.guardadas(:c1) = '2:Kael, o "velho"', 'desfazer tira a linha e a guarda; a vizinha fica');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', 2))) and t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '',
  'refazer devolve a linha igual, com o `seq` do pôr, e não sobra guardada');
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', 2))) and t.entrou(t.grava(:c1, t.marca('restaurado', 2))) and t.linhas(:c1) = :'inteira',
  'e de novo');
-- A ficha editada entre os dois: os números são os de quando a peça entrou.
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', 2))), 'desfeita outra vez');
update public.personagens set ficha = '{"a": 2}' where id = :kael;
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', 2))) and t.linhas(:c1) = :'inteira', 'a ficha editada no meio não muda a peça que volta');

-- ----------------------------------- a peça escondida, e vários eventos numa intenção
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 2, 'Oculta', 'criatura', null, 'lobo', '{"raio": 40}', '[{"tipo":"escondida"}]');
select t.linhas(:c1) as inteira \gset
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', :n + 1, :n))) and t.guardadas(:c1) = :'n' || ':Oculta', 'os dois desfeitos: uma guardada, no `seq` do pôr');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :n, :n + 1))) and t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '', 'os dois refeitos: a linha volta');
-- Só o esconder, como no histórico de antes de o par sair junto.
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', :n + 1))) and t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '', 'desfazer só o esconder não mexe na linha');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :n + 1))) and t.linhas(:c1) = :'inteira', 'nem refazê-lo');
-- O fechamento do Tick, com os esbarrões, e a retirada.
select t.em(:c1) + 1 as n \gset
select t.grava(:c1, '[{"tipo":"tick"},{"tipo":"esbarrou","peca":1},{"tipo":"esbarrou","peca":2}]');
select t.grava(:c1, t.marca('desfeito', :n + 2, :n + 1, :n));
select t.grava(:c1, t.marca('restaurado', :n, :n + 1, :n + 2));
select t.ok(t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '', 'o Tick desfeito e refeito não mexe em linha nenhuma');
select t.em(:c1) + 1 as n \gset
select t.grava(:c1, '[{"tipo":"retirada","peca":2}]');
select t.grava(:c1, t.marca('desfeito', :n));
select t.grava(:c1, t.marca('restaurado', :n));
select t.ok(t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '', 'nem a retirada');

-- ------------------------------------------- dois pôr desfeitos, com o mesmo número
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 5, 'Primeira');
select t.grava(:c1, '[{"tipo":"retirada","peca":5}]');
select t.traz(:c1, 5, 'Segunda');
select t.linhas(:c1) as inteira \gset
select t.grava(:c1, t.marca('desfeito', :n + 2));
select t.ok(t.linhas(:c1) not like '%Segunda%' and t.guardadas(:c1) = :n + 2 || ':Segunda', 'a segunda se guarda');
-- O número repetido já perdeu a linha da primeira ao pôr a segunda: a tela é que não o repete.
select t.grava(:c1, t.marca('desfeito', :n + 1));
select t.direto(:mestre, format('insert into public.grid_peca (combate_id, peca, nome) values (%L, 5, ''Primeira'')', :c1));
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.guardadas(:c1) = :n || ':Primeira ' || :n + 2 || ':Segunda', 'as duas guardadas, cada uma no seu `seq`');
select t.grava(:c1, t.marca('restaurado', :n));
select t.ok(t.linhas(:c1) like '%Primeira%' and t.guardadas(:c1) = :n + 2 || ':Segunda', 'refazer a primeira deixa a outra guardada');
select t.grava(:c1, t.marca('restaurado', :n + 1));
select t.grava(:c1, t.marca('restaurado', :n + 2));
select t.ok(t.linhas(:c1) = :'inteira' and t.guardadas(:c1) = '', 'e a segunda toma o lugar da primeira');

-- ------------------------------------------------------------------- o descarte
select t.traz(:c2, 1, 'Do outro combate');
select t.grava(:c2, t.marca('desfeito', 1));
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 6, 'Descartada');
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.guardadas(:c1) = :n || ':Descartada', 'guardada antes do gesto');
select t.ok(t.entrou(t.grava(:c1, '[{"tipo":"movida","peca":1}]')) and t.guardadas(:c1) = '', 'o gesto do Mestre descarta');
select t.ok(t.guardadas(:c2) = '1:Do outro combate', 'e só no combate dele');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :n))) and t.linhas(:c1) not like '%Descartada%', 'o que foi descartado não volta');
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 6, 'Descartada');
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.entrou(t.grava(:c1, '[{"tipo":"movida","peca":1}]', p_como => 'grid_anexar_do_jogador', p_quem => :ja)) and t.guardadas(:c1) = '',
  'o gesto do jogador descarta');
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 6, 'Descartada');
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.entrou(t.traz(:c1, 6, 'Nova')) and t.guardadas(:c1) = '' and t.linhas(:c1) like '%Nova%', 'e o pôr de outra peça, que fica com a linha dela');

-- --------------------------------------------------------------------- os bases
select t.em(:c1) as s \gset
select t.grava(:c1, '[{"tipo":"movida","peca":1}]', true);
select t.grava(:c1, '[{"tipo":"movida","peca":1}]');
select t.grava(:c1, t.marca('desfeito', :s + 2), true);
select t.ok(t.os_bases(:c1) = concat_ws(' ', 0, :s + 1, :s + 3), 'um base antes do evento e um no desfazer');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :s + 2))) and t.os_bases(:c1) = concat_ws(' ', 0, :s + 1), 'refazer apaga o do desfazer e deixa o de antes');
select t.grava(:c1, t.marca('desfeito', :s + 2));
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :s + 2), true)) and t.os_bases(:c1) = concat_ws(' ', 0, :s + 1, :s + 6), 'e o base do próprio refazer entra');

-- ------------------------------------------------- a ficha que saiu no meio
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 10, 'Da que some', 'ficha', :some);
select t.traz(:c1, 11, 'Da que muda', 'ficha', :muda);
select t.grava(:c1, t.marca('desfeito', :n + 1));
select t.grava(:c1, t.marca('desfeito', :n));
delete from public.personagens where id = :some;
update public.personagens set mesa_id = :mesa2 where id = :muda;
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :n))) and t.entrou(t.grava(:c1, t.marca('restaurado', :n + 1))), 'as duas se refazem');
select t.ok((select count(*) = 2 and bool_and(ficha_id is null and origem = 'ficha' and numeros = '{"raio": 23, "fah": 1.50}' and seq = :n + peca - 10)
  from public.grid_peca where combate_id = :c1 and peca in (10, 11)), 'com o nome e os números, sem o vínculo');

-- ------------------------------------------------------------- a peça sem linha
select t.em(:c1) + 1 as n \gset
select t.grava(:c1, '[{"tipo":"colocada","peca":20,"corpo":{"dono":"mestre"}}]');
select t.linhas(:c1) as inteira \gset
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', :n))) and t.guardadas(:c1) = '', 'nada a guardar');
select t.ok(t.entrou(t.grava(:c1, t.marca('restaurado', :n))) and t.linhas(:c1) = :'inteira', 'nada a devolver');

-- ------------------------------------------------------- o desfazer de uma peça só
-- O `peca_devolvida` tira a peça do mapa (sem `estado`) ou a põe como estava (com ele). A linha, a aparência e a
-- anotação ficam nos dois, e o descarte do evento comum não as alcança.
create or replace function t.devolvida(p_peca bigint, p_evento bigint, p_no_mapa boolean, p_refaz boolean default false) returns jsonb language sql as $$
  select jsonb_build_array(jsonb_strip_nulls(jsonb_build_object('tipo', 'peca_devolvida', 'peca', p_peca, 'evento', p_evento,
    'refaz', nullif(p_refaz, false), 'estado', case when p_no_mapa then '{"corpo": {"dono": "mestre"}}'::jsonb end)))
$$;
create or replace function t.dela(p_c uuid) returns text language sql as $$
  select concat_ws(E'\n', t.linhas(p_c), (select a::text from public.grid_aparencia a where a.combate_id = p_c and a.peca = 30),
    (select a::text from public.grid_anotacao a where a.combate_id = p_c and a.peca = 30))
$$;
select t.em(:c1) + 1 as n \gset
\set pos30 :n
select t.traz(:c1, 30, 'Só ela', 'ficha', :kael);
insert into public.grid_aparencia (combate_id, peca, numero_jogadores, nome_modo, nome_texto) values (:c1, 30, 3030, 'proprio', 'Vulto');
insert into public.grid_anotacao (combate_id, peca, texto, desde_seq) values (:c1, 30, 'esconde uma faca', :n);
select t.dela(:c1) as inteira \gset
select t.ok(:'inteira' like '%Só ela%Vulto%faca%', 'a peça tem linha, nome para o grupo e anotação');
select t.ok(t.entrou(t.grava(:c1, t.devolvida(30, :n, false))) and t.dela(:c1) = :'inteira' and t.guardadas(:c1) = '', 'desfazer o pôr só dela deixa tudo, sem guardar');
select t.ok(t.entrou(t.grava(:c1, '[{"tipo":"movida","peca":1}]')) and t.dela(:c1) = :'inteira', 'outra peça anda, e tudo fica');
select t.ok(t.entrou(t.grava(:c1, t.devolvida(30, :n, true, true))) and t.dela(:c1) = :'inteira', 'refazer o pôr a acha igual');
select t.em(:c1) + 1 as r \gset
select t.grava(:c1, '[{"tipo":"retirada","peca":30}]');
select t.ok(t.entrou(t.grava(:c1, t.devolvida(30, :r, true))) and t.dela(:c1) = :'inteira', 'desfazer o tirar');
select t.ok(t.entrou(t.grava(:c1, t.devolvida(30, :r, false, true))) and t.dela(:c1) = :'inteira', 'e refazer o tirar');
-- O desfazer de todos por cima dela não mexe em linha nenhuma; o do pôr a guarda, como sempre.
select t.grava(:c1, t.marca('desfeito', :r + 2));
select t.grava(:c1, t.marca('desfeito', :r + 1));
select t.grava(:c1, t.marca('restaurado', :r + 1));
select t.ok(t.dela(:c1) = :'inteira' and t.guardadas(:c1) = '', 'desfazer e refazer por todos o que só a trouxe de volta');
-- As quatro sequências do pôr: desfeito só dela, e por todos em cima.
select t.em(:c1) + 1 as n \gset
select t.linhas(:c1) as sem \gset
select t.traz(:c1, 32, 'Em sequência');
select t.linhas(:c1) as com \gset
select t.grava(:c1, t.devolvida(32, :n, false));
select t.grava(:c1, t.marca('desfeito', :n + 1));
select t.ok(t.linhas(:c1) = :'com' and t.guardadas(:c1) = '', '1: desfazer por todos o que a tirou deixa a linha');
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.linhas(:c1) = :'sem' and t.guardadas(:c1) = :n || ':Em sequência', '2: e o do pôr a tira e a guarda');
select t.grava(:c1, t.marca('restaurado', :n));
select t.ok(t.linhas(:c1) = :'com' and t.guardadas(:c1) = '', '3: refeito o pôr, volta igual');
select t.grava(:c1, t.marca('restaurado', :n + 1));
select t.ok(t.linhas(:c1) = :'com', 'e fica, refeito o que tira a peça do mapa');
select t.grava(:c1, t.marca('desfeito', :n + 1));
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok(t.guardadas(:c1) = :n || ':Em sequência', 'o pôr desfeito por todos guarda a linha');
select t.grava(:c1, t.devolvida(30, :pos30, false));
select t.ok(t.linhas(:c1) = :'sem' and t.guardadas(:c1) = '', '4: e o gesto seguinte, aqui o desfazer só da 30, a descarta');
-- A ficha que some com a peça de fora: a peça fica sem o vínculo, como a que está no mapa.
select t.em(:c1) + 1 as n \gset
insert into public.personagens (id, nome, dono_id, mesa_id, ficha) values (t.uid(9930), 'Vai sumir', :ja, :mesa, '{}');
select t.traz(:c1, 31, 'Sem ficha', 'ficha', t.uid(9930));
select t.grava(:c1, t.devolvida(31, :n, false));
delete from public.personagens where id = t.uid(9930);
select t.ok((select ficha_id is null and nome = 'Sem ficha' and origem = 'ficha' from public.grid_peca where combate_id = :c1 and peca = 31), 'a ficha apagada solta a peça que está fora');

-- ------------------------------------------------------ a repetição e o conflito
select t.em(:c1) + 1 as n \gset
select t.traz(:c1, 21, 'Repetida', p_id => t.uid(9921));
select t.linhas(:c1) as inteira \gset
select t.grava(:c1, t.marca('desfeito', :n), p_id => t.uid(9922));
select t.ok(t.grava(:c1, t.marca('desfeito', :n), p_id => t.uid(9922))::jsonb->>'repetida' = 'true' and t.guardadas(:c1) = :n || ':Repetida', 'repetir o desfazer não mexe na guardada');
select t.ok(t.grava(:c1, '[{"tipo":"movida","peca":1}]', p_atras => 1)::jsonb->>'conflito' = 'true' and t.guardadas(:c1) = :n || ':Repetida', 'nem o gesto que perde a vez');
select t.grava(:c1, t.marca('restaurado', :n), p_id => t.uid(9923));
select t.ok(t.grava(:c1, t.marca('restaurado', :n), p_id => t.uid(9923))::jsonb->>'repetida' = 'true' and t.linhas(:c1) = :'inteira', 'repetir o refazer não mexe na linha');
select t.ok(t.traz(:c1, 21, 'Outro nome', p_id => t.uid(9921))::jsonb#>>'{peca,nome}' = 'Repetida', 'e a repetição do pôr acha a peça refeita');

-- ------------------------------------------------------------ o `restaurado` torto
select t.em(:c1) as s \gset
select t.ok((select bool_and(t.grava(:c1, jsonb_build_array(jsonb_build_object('tipo', 'restaurado', 'evento', x))) = '22023: restaurado_invalido')
  from unnest(array['0', '-1', '1.5', '"1"', 'null', '[1]', (:s + 1)::text, (:s + 2)::text, '1e30']::jsonb[]) x), 'o alvo tem de ser um evento anterior');
select t.ok(t.grava(:c1, '[{"tipo":"restaurado"}]') = '22023: restaurado_invalido' and t.grava(:c1, '[{"tipo":"desfeito","evento":0}]') = '22023: desfeito_invalido',
  'também sem alvo; e o `desfeito` torto dá o erro de sempre');
select t.ok(t.em(:c1) = :s and t.linhas(:c1) = :'inteira', 'e nada fica');

-- ------------------------------------------------------------------ quem não lê
select t.grava(:c1, t.marca('desfeito', :n));
select t.ok((select bool_and(t.direto(q, x) like '42501: %') from unnest(array[:mestre, :ja]::uuid[]) q, unnest(array[
    'select * from public.grid_peca_guardada', 'delete from public.grid_peca_guardada', 'update public.grid_peca_guardada set seq = 1',
    format('insert into public.grid_peca_guardada values (%L, 1, ''{}'')', :c1)]) x), 'nem o Mestre nem o jogador chegam na tabela');
select t.ok(t.do_servidor('select count(*) from public.grid_peca_guardada') like '42501: %', 'nem o servidor');
select t.ok(t.pergunta(:mestre, format('public.grid_pecas_do_mestre(%L)', :c1)) not like '%Repetida%', 'e a guardada não vem na lista do Mestre');
select t.ok((select bool_and(r not like '%Repetida%' and r not like '%restaurado%') from (values
    (t.pergunta(:ja, format('public.grid_abrir_do_jogador(%L)', :c1))), (t.pergunta(:ja, format('public.grid_leitura_do_jogador(%L)', :c1))),
    (t.pergunta(:ja, format('public.grid_lotes_do_jogador(%L, 0)', :c1)))) v(r))
  and not exists (select 1 from realtime.messages where topic like 'combate:dddddddd-bbbb-%' and payload::text ~ 'Repetida|Kael|restaurado|numeros'),
  'nem em nada do que o jogador lê ou ouve');

-- ------------------------------------------------- a migração de novo e a volta
\i :refazer_sql
select t.ok(t.guardadas(:c1) = :n || ':Repetida', 'de novo, a migração deixa a guardada');
delete from public.grid_combate where id = :c2;
select t.ok(not exists (select 1 from public.grid_peca_guardada where combate_id = :c2), 'o combate apagado leva a guardada');
select t.linhas(:c1) as inteira \gset
\i :volta_sql
select t.ok(to_regclass('public.grid_peca_guardada') is null and t.linhas(:c1) = :'inteira', 'a volta tira a tabela e deixa as peças');
select t.traz(:c1, 22, 'Sem guarda');
select t.ok(t.entrou(t.grava(:c1, t.marca('desfeito', t.em(:c1)))) and t.linhas(:c1) = :'inteira', 'e desfazer o pôr volta a só apagar');
\i :refazer_sql
select t.ok(t.guardadas(:c1) = '', 'a ida de novo entra vazia');
\echo 'refazer.sql: todas as provas passaram'
