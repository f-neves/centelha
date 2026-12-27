# tools/mesa-banco

A prova real da função da mesa no projeto do Supabase, com contas de teste. Nada aqui guarda ou imprime senha ou token.

- `token.mjs`: o dono da conta roda no terminal dele; pede e-mail e senha (sem eco) ou, com `--sessao`, a sessão colada do navegador, e grava só o token de acesso (1 hora) num arquivo **fora de qualquer repositório** (o script recusa o contrário).
- `prova-real.mjs`: cria duas mesas de teste, abre o combate, passa a partida do Mestre pela função com o jogador ouvindo o canal, confere o que o jogador e a conta de administrador não enxergam, mede os tempos e **apaga as mesas** no fim. Precisa do WebAssembly de `cargo xtask mesa` (`target/mesa/pkg`, ou `--pkg <pasta>`): é o motor com que o jogador aplica os lotes.
- `canal-teste.mjs`: o `canal.mjs` com um WebSocket de mentira (`node tools/mesa-banco/canal-teste.mjs`): recusa do servidor é uma coisa, falha de transporte é outra.
- `canal.mjs`: um cliente mínimo do Realtime (protocolo Phoenix, sem dependência, com o `WebSocket` do Node 22 ou mais novo) que a prova usa. Só o `phx_join` leva o token; nada o imprime.
- `por-peca.mjs`: a prova de pôr a peça pela ficha, pela criatura ou improvisada, e a limpeza da ficha que ela cria. Quem a chama é a `prova-real.mjs`.
- `pedido.mjs`: a prova do pedido de outra coisa. Quem a chama é a `prova-real.mjs`.
- `limpar-ficha.mjs`: apaga, pelo id, a ficha que uma prova interrompida deixou (abaixo).
- `balde.mjs`: a prova do balde das ilustrações no serviço de arquivos, e a limpeza dela. Quem a chama é a `prova-real.mjs`.
- `relogio.mjs`: a hora de envio de cada pedido e as paradas do próprio programa da prova (`relogio-teste.mjs` o prova, sem rede).
- `passos.mjs`: os passos do Mestre da partida das fixtures; a prova real e o teste da função (`supabase/tests/funcao.sh`) usam os mesmos.

```
node tools/mesa-banco/token.mjs --url https://<ref>.supabase.co --chave <chave publicável> --saida <pasta fora do repositório>/mestre.json
node tools/mesa-banco/prova-real.mjs --url https://<ref>.supabase.co --chave <chave publicável> \
     --mestre <...>/mestre.json --jogador <...>/jogador.json [--admin <...>/admin.json]
```

Os arquivos do `token.mjs` trazem `access_token`, `expires_at` e `user_id`; a prova real usa o `user_id` do Mestre (o payload do JWT é base64url, que `atob` não lê).

## Depois da prova: a mesa de teste sumiu mesmo?

No fim, a prova apaga a mesa, confere que a mesa, o mapa, o combate (`grid_visao_atual`) e as peças não existem mais e imprime o id da mesa e do combate. Se a exclusão falhar, ela avisa o id com `ATENÇÃO` na saída de erro, para apagar à mão (o `on delete cascade` leva o resto).

A conferência do Mestre passa pela RLS, que esconde o que não é dele. A contagem que vale é a de leitura direta no banco (nada é alterado), com o id da mesa e o do combate que a prova imprimiu:

```
npx supabase db query --remote=<ref> --read-only "
select 'grid_mapa' t, count(*) from public.grid_mapa where mesa_id = '<mesa>'
union all select 'grid_combate', count(*) from public.grid_combate where mesa_id = '<mesa>' or id = '<combate>'
union all select 'grid_evento', count(*) from public.grid_evento where combate_id = '<combate>'
union all select 'grid_base', count(*) from public.grid_base where combate_id = '<combate>'
union all select 'grid_peca', count(*) from public.grid_peca where combate_id = '<combate>'
union all select 'grid_intencao', count(*) from public.grid_intencao where combate_id = '<combate>'
union all select 'grid_chave', count(*) from public.grid_chave where combate_id = '<combate>'
union all select 'grid_vista', count(*) from public.grid_vista where combate_id = '<combate>'
union all select 'grid_lote', count(*) from public.grid_lote where combate_id = '<combate>'
union all select 'grid_aparencia', count(*) from public.grid_aparencia where combate_id = '<combate>'
union all select 'grid_vista_peca', count(*) from public.grid_vista_peca where combate_id = '<combate>'
union all select 'grid_anotacao', count(*) from public.grid_anotacao where combate_id = '<combate>'
union all select 'grid_mapa_jogadores', count(*) from public.grid_mapa_jogadores where combate_id = '<combate>'
union all select 'grid_jogador', count(*) from public.grid_jogador where mesa_id = '<mesa>'
union all select 'grid_jogada', count(*) from public.grid_jogada where combate_id = '<combate>'
union all select 'grid_combate_mostrado', count(*) from public.grid_combate_mostrado where mesa_id = '<mesa>'
union all select 'grid_peca_guardada', count(*) from public.grid_peca_guardada where combate_id = '<combate>'
union all select 'grid_pedido', count(*) from public.grid_pedido where combate_id = '<combate>'
"
```

As contagens têm de dar 0 (com a prova da vista, repita a consulta com o id do combate da segunda mesa que ela imprime). Sem os ids, `select count(*)` de cada uma das seis tabelas dá 0 se nenhuma outra mesa usa o Grid.

## Se a prova cair no meio: a ficha que ela criou

Apagar a mesa de teste **não apaga a ficha** da prova. O id dela sai no terminal e em `target/mesa/fichas-da-prova.txt` antes de a ficha existir, e outra linha diz quando ela foi apagada. Um "ficha a criar" sem o "ficha apagada" do mesmo id é uma sobra possível:

```
node tools/mesa-banco/limpar-ficha.mjs --url https://<ref>.supabase.co --chave <chave publicável> --mestre <...>/mestre.json --id <id>
```

Assim ele só lê, e diz se a ficha é a da prova: da conta de teste e com o nome dela. Com `--apagar`, apaga essa linha e confere que saiu exatamente uma. O arquivo fica em `target/`: um `cargo clean` o leva.

## A medida da prova real (20/12/2026)

Do computador do autor, com a função na região sa-east-1 (a mais próxima do navegador) e o banco em us-east-2, 12 intenções do Mestre: mediana 367 ms e p95 665 ms com a função aquecida; a primeira chamada de uma rodada fria levou de 0,5 a 2,5 s. Serve à mesa por turnos. A próxima alavanca, se incomodar, é fixar a região da função perto do banco (o cabeçalho `x-region`, que a prova aceita em `--regiao`), porque cada passo custa duas idas da função ao banco (carregar e gravar).

## O 500 do jogador

`grid_visao_atual` e `grid_eventos_desde` dão **500** a quem não é Mestre do combate, igual ao do combate que não existe (por isso nada vaza). Vem de `raise exception 'combate_inexistente' using errcode = 'P0002'` (`no_data_found`): o PostgREST não tem esse código na tabela de estados HTTP e o traduz como 500, que aparece no log de erros do servidor. A função `mesa-intencao` já o traduz para 404 `combate_inexistente`. Se o log incomodar, trocar por um código próprio (`P0001` com `hint`, que o PostgREST devolve como 400) é uma mudança da migração, para um PR futuro; não é urgente.

## Pendências

- Limite de taxa para um token HS256 forjado: a função manda o token ao serviço de contas (`/auth/v1/user`), que já se protege; não há limite próprio na função. Fica para depois.

## A vista dos jogadores na prova real

O que a prova confere, além da partida do Mestre (ADR 0018):
- **Quem ouve:** o jogador e o Mestre (membros da mesa) entram em `combate:<id>:jogadores` com `private: true`. O jogador **não** entra no tópico de um combate de outra mesa (criada e apagada pela prova, sem o jogador), nem com a extensão de presença ligada (a política é só de Broadcast, e a de presença não existe), nem em `combate:<id>:mestre`, `combate:<id>:j:<membro>` ou no tópico em maiúsculas; a conta de administrador, se houver, também não. Um canal **público** com o mesmo nome não recebe nada (a mensagem do banco é privada).
- **Quem envia:** o jogador tenta mandar um Broadcast `lote` forjado no tópico; quem ouve não o recebe (não há política de `insert`).
- **O jogador acompanha só pelos lotes:** a cada passo, aplica o lote do canal com o `aplicar_lote` do motor e confere o hash da mensagem; no fim de cada passo, a vista e o hash dele são os de `grid_visao_jogador`. Mensagem que não chega em 5 s cai no pulso (`grid_lotes_desde`) e a prova conta o atraso.
- **A reconexão:** no meio da partida o socket fecha; no fim o jogador reentra, busca por `grid_lotes_desde(aseq local)`, e chega à vista e ao hash do servidor; o pulso com o `aseq` em dia não traz nada; um `aseq` à frente do servidor manda recomeçar.
- **O nome e a arte:** o Mestre põe uma peça nova ao lado do grupo, escolhe nome e arte, e o jogador lê só o número da audiência, o nome e a arte, com o `{n}` no canal; a mesma escolha de novo não manda nada; a arte do bestiário com nome próprio é recusada; só o Mestre escolhe e lê as escolhas. Perto do fim, os dois casos da peça de jogador: nome e arte juntos na que está à vista, que o grupo lê; e nome e arte numa peça posta já escondida, em que a leitura do jogador não muda, nenhuma mensagem sai e o texto não chega a ele. Um **canário** (`CANARIO-NOME-VERDADEIRO`, em `grid_peca`) não pode aparecer em nada do que o jogador recebe, respostas ou mensagens.
- **A anotação:** o Mestre anota uma peça, troca e apaga; o jogador não anota nem lê, e o canário no texto (`CANARIO-ANOTACAO`) não aparece em nada do que ele recebe. O aviso do `esbarrou` não é provado aqui: a anotação da prova nasce depois da partida (o `anotacao.test.ts` o prova).
- **O jogador joga:** o Mestre lista os jogadores (o N já nasceu quando o jogador abriu o combate) e põe uma peça com o N dele (com o N seguinte, que ninguém tem, a peça é recusada); o jogador abre, acha a peça na vista, lê o nome que o Mestre dá a ela (e que some quando volta a oculto) e a vira por `?acao=jogada`: recebe só o ok, e o lote chega pelo canal. A repetição, a peça de outro, o Mestre por esse caminho, o corpo grande e o limite de pedidos. Sem `MESA_JOGADOR=1` no projeto, essa parte vira um aviso no fim.
- **O corpo da peça do Mestre:** o Mestre põe à vista uma peça de altura, apoio, alcance e passos que nenhuma outra tem. O jogador a vê com o raio certo, 1,70 m e bípede, e nenhum dos outros números aparece no que ele recebe. Falha até a função com o motor que não diz a altura (PR 530) entrar.
- **Pôr a peça pela ficha, pela criatura ou improvisada:** o Mestre cria uma ficha na mesa de teste e põe cinco peças, uma delas um enxame, que entra sem alcance. Os números têm de ser os gravados em `crates/centelha-fichas-wasm/tests/fixtures/`. O jogador vê só o raio, e a origem não aparece em nada do que ele recebe. A ficha é apagada pelo id antes da mesa, depois de conferir que o dono é a conta de teste e que o nome e a mesa são os da prova: **no site, apagar a mesa não apaga as fichas dela**, só tira o vínculo. Falha até o `grid-peca-origem.sql` e a função com o `por_peca` entrarem.
- **O pedido de outra coisa:** o jogador pede, o Mestre recusa; pede de novo, e o Mestre põe, troca e retira o preço, com um gesto atrasado no meio; o jogador confirma, e a ação entra uma vez só. Até confirmar, o que o grupo lê não muda e o canal não manda nada. O grupo se confere pela conta do próprio jogador, porque a prova só tem uma. A prova fecha os Ticks que faltarem para a peça ficar livre. Falha até o `grid-pedido.sql` e a função com o `pedir` entrarem.
- **O jogador não declara:** declarar, desistir e a ação fora de hora voltam com `mestre_declara`. Falha até a função com o motor do PR 524 entrar.
- **O mapa dos jogadores:** o jogador entra e já lê a vista e o mapa, sem a secreta; no fim, o Mestre a revela, a mensagem `mapa` chega com o texto novo, e as aberturas dele são as portas da vista. Até aí, as pontas da secreta não podem aparecer em nada do que o jogador recebeu. Antes disso, o Mestre abre ou fecha uma secreta sem peça na mesa, à vista do grupo (só fecha: abrir ali a revela) e longe dele, num quarto fechado que a prova acrescenta ao mapa: não pode chegar mensagem, nem mudar número nenhum que o jogador leia.
- **A lista de combates da mesa:** o jogador só vê o combate que o Mestre mostrou. O Mestre o encerra, um lance é recusado, e ele o reabre. Estas conferências falham até o `grid-encerrar.sql` e a função com o 409 `combate_encerrado` entrarem no projeto. O canal avisa das duas trocas, e as leituras trazem a marca: estas falham até o `grid-aviso-encerrar.sql` entrar.
- **A porta que o grupo não via:** a peça do jogador anda até uma porta fechada atrás da quina e para nela no fechar do Tick. O Mestre recebe o `esbarrou` com o muro, e o jogador, nada dele.
- **O balde das ilustrações:** o Mestre envia uma imagem, e o endereço exato abre sem entrar. O jogador e quem não entrou não listam o balde nem a pasta, não enviam e não apagam, nem trazem por cópia um arquivo deles. O Mestre não troca, não muda de lugar, não tira endereço assinado de envio, não começa envio retomável, não copia nada para o balde, nem do balde `mesa`, e não põe outro tipo nem mais de 2 MB. A imagem em uso não sai. Para isso a prova põe dois arquivos no balde `mesa`, na pasta da mesa de teste, e um no `itens`, na pasta do jogador de teste. Tudo o que ela tenta pôr é apagado antes da mesa, menos uma imagem, que quem enviou apaga depois. Se algo restar, o caminho sai no bloco ATENÇÃO. Falha até o `grid-balde.sql` entrar.
- **A medida da entrega:** da chamada do Mestre ao socket do jogador (inclui a função), com a meta de 400 ms do plano do Grid. No fim saem a hora de envio (UTC) de todos os pedidos, as paradas deste programa de meio segundo ou mais e, para cada pedido de 1 s ou mais, se o programa parou no meio dele. Sem parada, a demora foi da rede ou do servidor, e a hora serve para achar o pedido nos registros (`supabase logs`). Nada deve compilar na máquina durante a medida.

## Antes de aplicar no projeto real (só com o aval do autor)

A ordem: `grid-evento-v2.sql`, `grid-vista.sql`, `grid-aparencia.sql`, `grid-anotacao.sql`, `grid-mapa-jogadores.sql`, `grid-jogador.sql`, `grid-jogador-abrir.sql`, `grid-combates.sql`, `grid-encerrar.sql`, a função e, logo depois dela, `grid-dono.sql` (com ela antes da função, a peça de quem não é da mesa volta 500 em vez da frase, até a função entrar). O `grid-nome-jogador.sql` não depende da função; antes dele, a consulta de leitura da lista abaixo. O `grid-aviso-encerrar.sql` vem depois deles, e o `grid-balde.sql`, depois dele. O `grid-peca-origem.sql` vem por último, antes da função que tem a ação `por_peca` (sem ele, ela responde 500 só nessa ação; a função de antes segue funcionando com ele). O `grid-eventos-teto.sql` não depende da função e entra junto com ele. O `grid-refazer-peca.sql` vem depois dele, e antes da função que aceita `restaurar`; a de antes segue funcionando com ele. O `grid-pedido.sql` vem depois, e antes da função que tem o `pedir` e o `confirmar`; a de antes também segue funcionando com ele. O `grid-aviso-encerrar.sql` não depende da função, nem de tela nova. As telas publicadas antes dele não quebram: ignoram o evento `combate` e o campo `encerrado`, e seguem sabendo do encerramento pelo 409 e pela lista. O campo foi testado nas duas telas, e o evento, na do jogador ao vivo; o evento na do Mestre foi lido no código, não testado. A `prova-real.mjs` tem de ser a que conhece o evento: a de antes o conta como inesperado e reprova. O segredo `MESA_ORIGENS` do projeto é pré-condição (o `LEIA-ME.md` da função diz como). Antes de cada migração, só leitura (`supabase db query --remote=<ref> --read-only`), e as recomendações da revisão do banco da vista:
- **pgcrypto no esquema `extensions`:** `select extname, extnamespace::regnamespace from pg_extension where extname = 'pgcrypto'` tem de dar `extensions`. O gatilho de `grid-vista.sql` chama `extensions.gen_random_bytes`.
- **A política em `realtime.messages`** é criada como `postgres`, e a tabela é particionada: `select c.relkind, pg_get_userbyid(c.relowner) from pg_class c where c.oid = 'realtime.messages'::regclass` (relkind `p`) e as políticas que já existem nela: `select policyname, cmd, roles from pg_policies where schemaname = 'realtime' and tablename = 'messages'`. Depois da migração, a de `grid_ouvir_combate_jogadores` aparece com `SELECT` e `{authenticated}`, e as outras ficam como estavam.
- **As partições de `realtime.messages`:** a tabela é particionada por dia e `realtime.send` não cria partição; quem cria é a entrada de um cliente num canal (e uma limpeza de umas horas). Em 20/12/2026 a última partição do projeto era de 10/10/2026: a primeira mensagem do banco sem ninguém conectado antes se perde, e o pulso de 30 s (`grid_lotes_desde`) cobre. A prova real entra nos canais e espera 3 s antes do primeiro lote.
- **A política na tabela de outro dono:** `realtime.messages` é de `supabase_realtime_admin`, e `postgres` não é desse papel (`storage.objects`, de `supabase_storage_admin`, está na mesma situação e tem políticas do site). A migração é uma transação só: se a plataforma recusar a política, nada é aplicado.
- **O resumo md5 do catálogo do site** (`supabase/tests/catalogo.sql`) antes e depois, igual.
- Depois de cada migração, o `grid-*-confere.sql` correspondente, sem nenhum `f`.
- **Depois de `grid-jogador-abrir.sql`**, abrir um combate como jogador, por `POST`: a função passa a escrever, e o PostgREST só a roda em transação de escrita depois de reler o esquema (a migração pede isso com `notify pgrst`). Até lá, o jogador sem N recebe 405 com o código `25006`; se durar, repetir `notify pgrst, 'reload schema'`.
- **Antes de `grid-nome-jogador.sql`**, as escolhas já gravadas em peças de jogador à vista, que aparecem ao aplicar. Com uma ou mais, a coordenação decide antes se aqueles nomes devem aparecer. Se a migração ou a volta der `lock timeout`, um combate estava preso por mais de 5 s: nada mudou, e é só aplicar de novo.

  ```sql
  select a.combate_id, a.peca, a.nome_modo, a.arte_modo
    from public.grid_aparencia a
    join public.grid_vista v on v.combate_id = a.combate_id and v.audiencia = 'jogadores'
   cross join lateral jsonb_array_elements(coalesce(v.vista::jsonb->'pecas', '[]'::jsonb)) q
   where (q->>'peca')::bigint = a.numero_jogadores and jsonb_typeof(q->'dono') = 'number'
     and (a.nome_texto is not null or a.arte_ref is not null);
  ```
- A função: `functions list` (só leitura) antes, e a construção a partir de um tronco limpo do dia.

Depois da prova, a contagem de leitura das **dezoito** tabelas `grid_` (as seis da mesa, mais `grid_chave`, `grid_vista`, `grid_lote`, `grid_aparencia`, `grid_vista_peca`, `grid_anotacao`, `grid_mapa_jogadores`, `grid_jogador`, `grid_jogada`, `grid_combate_mostrado`, `grid_peca_guardada` e `grid_pedido`) tem de dar 0 para o id da mesa e do combate que a prova imprimiu (as duas mesas).

## Como voltar atrás (se algo der errado depois de aplicar)

Cada migração é uma transação, e cada `*-volta.sql` também. Tudo com o login do autor e `--yes` (escrita), um passo de cada vez e só com a autorização de quem coordena:

1. **O banco, na ordem inversa da aplicação:** `grid-pedido-volta.sql` (só depois de tirar a função que tem o `pedir`), depois `grid-refazer-peca-volta.sql` (só depois de tirar a função que aceita `restaurar`), depois `grid-eventos-teto-volta.sql`, depois `grid-peca-origem-volta.sql`, depois `grid-balde-volta.sql` (o balde vira privado e as imagens ficam), depois `grid-aviso-encerrar-volta.sql`, depois `grid-nome-jogador-volta.sql`, depois `grid-dono-volta.sql`, depois `grid-encerrar-volta.sql`, depois `grid-combates-volta.sql`, depois `grid-jogador-abrir-volta.sql`, depois `grid-jogador-volta.sql`, depois `grid-mapa-jogadores-volta.sql`, depois `grid-anotacao-volta.sql`, depois `grid-aparencia-volta.sql`, depois `grid-vista-volta.sql`, depois `grid-evento-v2-volta.sql`.
   ```
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-pedido-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-refazer-peca-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-eventos-teto-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-peca-origem-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-balde-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-aviso-encerrar-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-nome-jogador-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-dono-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-encerrar-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-combates-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-jogador-abrir-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-jogador-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-mapa-jogadores-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-anotacao-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-aparencia-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-vista-volta.sql
   npx supabase@latest db query --remote=<ref> --yes --file supabase/migracoes/grid-evento-v2-volta.sql
   ```
   O que cada uma apaga: a do pedido, os pedidos de outra coisa (as ações declaradas ficam); a do refazer, as linhas guardadas das peças desfeitas (as peças da lista ficam); a da origem da peça, a origem e os números de cada peça (as peças ficam no tabuleiro, com o nome); a do aviso de encerrar, nada; a do nome do jogador, nada (o nome some da vista do grupo na hora, e a escolha fica); a do dono, só a conferência; a do encerrar, só a recusa (o combate encerrado volta a aceitar lance, e a data dele fica); a dos combates da mesa, os nomes que o Mestre deu na lista dos jogadores; a do N ao abrir, nada (os números já dados ficam); a do jogador, o N de cada um e o registro de quem jogou (aplicar de novo dá números novos: as peças que já têm dono têm de ser conferidas); a anotação, os textos do Mestre; a aparência, as escolhas e o que o jogador via de nome e arte; a vista, a chave, os lotes e a política `grid_ouvir_combate_jogadores` de `realtime.messages`; o evento v2, que só devolve o CHECK de `grid_evento` ao de `grid-mesa.sql` (`not valid`: os eventos v2 já gravados ficam). As tabelas da mesa, os eventos e os combates **não** são tocados. Depois, `grid-vista-confere.sql` e `grid-aparencia-confere.sql` têm de falhar em tudo (nada existe), e o catálogo tem de voltar ao de antes (item 4).
2. **A função, para a versão 1:** só enquanto nenhum combate tem um evento `restaurado` (o `LEIA-ME.md` da função, "Refazer e a volta", traz a consulta); com um, não se volta para antes do refazer. Reimplantar a de `main` no commit `b423c89e` (a de 19/12, a que está em produção hoje). Ela só usa `grid_carregar` e `grid_anexar_eventos`, que as migrações novas não trocam, então roda com o banco novo ou com o banco voltado. Numa árvore limpa:
   ```
   git worktree add ../centelha-volta b423c89e
   cd ../centelha-volta && cargo xtask mesa --funcao
   npx supabase@latest functions deploy mesa-intencao --use-api --yes --project-ref <ref> --workdir target/mesa/funcao
   npx supabase@latest functions list --project-ref <ref>       # só leitura: versão nova, ACTIVE, verify_jwt true
   ```
   A versão fica uma acima da atual, com o código da v1 (o `ezbr_sha256` pode não ser o de 19/12). Depois, os dois chamados que não criam nada: sem cabeçalho dá 401 `UNAUTHORIZED_NO_AUTH_HEADER`, e só com a chave publicável dá 401 `jwt_invalido`.
3. **Se o `pgcrypto` não estiver no esquema `extensions`:** não aplicar `grid-vista.sql`. O gatilho chama `extensions.gen_random_bytes`; instalar a extensão ou trocar a fonte do sorteio é uma decisão do autor, não um conserto do momento. Relatar e esperar.
4. **O catálogo do site, antes e depois de cada passo** (só leitura):
   ```
   npx supabase@latest db query --remote=<ref> --read-only --output-format json --file supabase/tests/catalogo.sql > catalogo-antes.json
   ... aplica o passo ...
   npx supabase@latest db query --remote=<ref> --read-only --output-format json --file supabase/tests/catalogo.sql > catalogo-depois.json
   ```
   As linhas `linha` dos dois têm de ser iguais (604 do `public`, md5 `ef0e8e1a5025481a78547c6db02c8328` em 20/12/2026, mais a linha `realtime tabela messages`). Qualquer diferença: parar e voltar o passo.
5. **Se a plataforma recusar a política** em `realtime.messages` (a tabela é de `supabase_realtime_admin`, e `postgres` não é desse papel; o erro esperado é `must be owner of table messages`): `grid-vista.sql` é uma transação só e nada fica aplicado. Conferir só com a leitura (as tabelas `grid_chave`, `grid_vista` e `grid_lote` não existem, o catálogo não mudou) e parar. Não improvisar (trocar o dono da tabela, usar outro papel): relatar, e o autor decide entre criar a política pelo painel do Realtime (e então aplicar uma variante do arquivo sem a linha da política) ou outro caminho.
6. **Se a prova real for interrompida** (queda, Ctrl-C, token vencido), podem ficar mesas de teste: o script só imprime os ids no fim. Achar pela leitura e apagar com o token do Mestre de teste:
   ```
   npx supabase@latest db query --remote=<ref> --read-only "select id, nome, criado_em from public.mesas where nome like 'PROVA %(apagar)'"
   curl -X DELETE "<url>/rest/v1/mesas?id=eq.<id>" -H "apikey: <chave publicável>" -H "authorization: Bearer <token do Mestre>"
   ```
   (o `on delete cascade` leva mapa, combate, eventos, bases, peças, chave, vista, lotes e escolhas). Depois, a contagem de leitura das doze tabelas tem de dar 0.

## A prova real da tela do Mestre (tarefa 136)

- `prova-tela.mjs`: abre a página `mesa/combate/?id=` **publicada** num navegador de prova (WebGL por software) com a sessão de uma conta de teste, contra o projeto real. Cria uma mesa de teste ("PROVA tela 136 (apagar)"), o mapa e um combate; passa uns 12 gestos do Mestre pela tela (a função `mesa-intencao`); faz o Mestre agir "em outra tela" (a mesma função, por script) para o canal e a leitura por número entregarem; confere o estado da tela com o do banco (`grid_visao_atual`); mede o tempo do gesto até a resposta aplicada e do evento de fora até a tela; e **apaga a mesa** no fim (o cascade leva o resto), conferindo que não sobra linha em `grid_*`.
- `node tools/mesa-banco/prova-tela.mjs --url https://<ref>.supabase.co --chave <chave publicável> --mestre <arquivo do token.mjs> --site https://<site>/<base>/`. O token vale 1 h e só vai para o `localStorage` do navegador da prova (sessão sem renovação); o script recusa token com menos de 10 minutos e não o imprime. A origem do site tem de estar em `MESA_ORIGENS` da função.
- Também registra as mensagens do canal (o evento e o estado, nunca o token): é onde se vê um `MissingPartition` na primeira entrada e a nova tentativa.
- Cada evento de outra tela é medido com o `aseq` da vista dos jogadores (`grid_visao_jogador`) lido antes e depois do pedido. O servidor só manda `lote` pelo canal quando a vista dos jogadores muda, isto é, quando o `aseq` anda. Se andou, o `lote` tem de chegar pelo canal em até 3 s e a tela tem de mudar em até 3 s dele, senão a conferência falha (perda no Realtime ou a tela não reagiu). Se não andou, o pulso de 30 s basta e o evento sai como "sem lote, pelo desenho". A tela é esperada por `seq >= n` (ela pode saltar vários eventos de uma vez pelo pulso), lendo a marca de tempo da própria página. O primeiro evento de outra tela põe a peça 6 à vista (muda a vista dos jogadores: o `aseq` anda e o lote tem de vir pelo canal); os outros quatro mexem só na peça 3, que fica fora da vista deles (sem lote, pelo desenho; a tela os pega no pulso, uns 30 s cada). Se nenhum evento de fora mexer no `aseq`, a conferência "o aseq andou em pelo menos um" falha, para o caminho do lote não passar sem ser exercido. O resumo separa o tempo pelo lote do tempo pelo pulso.
- `fora.mjs`: o veredito desse evento, sem rede. `fora-teste.mjs` o testa com medidas simuladas (`node tools/mesa-banco/fora-teste.mjs`).
- No fim, depois de apagar a mesa, o script conta o que sobra, tabela por tabela, filtrado pelos ids criados (`mesas`, `grid_mapa`, `grid_peca` e as demais `grid_*`). O Mestre só tem leitura em `mesas`, `grid_mapa` e `grid_peca`; nas outras o servidor responde 403 e a conferência vale pelo cascade e pelo "combate não existe mais" de `grid_visao_atual` e `grid_eventos_desde`.

