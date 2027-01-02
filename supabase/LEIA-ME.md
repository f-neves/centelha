# supabase/

O que o Centelha em Rust põe no projeto do Supabase, só em acréscimo ao site atual.

- `migracoes/grid-mesa.sql`: o banco da mesa do Grid (ADR 0017). `grid-mesa-volta.sql` desfaz; `grid-mesa-confere.sql` confere o que existe, sem mudar nada. O resumo do que o arquivo cria e quem lê o quê está no `CONTRACTS.md` ("O banco da mesa").
- `migracoes/grid-evento-v2.sql`: o CHECK de `grid_evento` passa a aceitar a versão do evento 1 ou 2 (a fatia d trouxe eventos de versão 2). Com volta e confere. Entre `grid-mesa.sql` e `grid-vista.sql`.
- `migracoes/grid-aparencia.sql`: o nome e a arte que os jogadores veem das peças do Mestre (escolha do Mestre e a vista filtrada). Com volta e confere. Depois de `grid-vista.sql`.
- `migracoes/grid-anotacao.sql`: a anotação do Mestre na peça e o aviso quando um jogador esbarra nela. Só do Mestre. Com volta e confere. Depois de `grid-vista.sql`.
- `migracoes/grid-mapa-jogadores.sql`: o mapa que o jogador lê (as secretas não reveladas como muro) e a primeira vista, já na abertura do combate. Com volta e confere. Depois de `grid-anotacao.sql`.
- `migracoes/grid-jogador.sql`: o número de cada jogador na mesa e o caminho da intenção dele. Com volta e confere. Depois de `grid-mapa-jogadores.sql`.
- `migracoes/grid-jogador-abrir.sql`: o jogador ganha o número dele ao abrir o combate. Com volta e confere. Sempre depois de `grid-jogador.sql`, que, aplicado de novo, traz de volta a função antiga.
- `migracoes/grid-combates.sql`: a lista dos combates da mesa (a do Mestre e a dos jogadores) e o teto de mapas e de combates por mesa. Com volta e confere. Só precisa de `grid-mesa.sql`.
- `migracoes/grid-encerrar.sql`: encerrar e reabrir um combate, e o teto de 100 abertos e 1000 no total. Com volta e confere. Sempre depois de `grid-combates.sql`, que, aplicado de novo, traz de volta três funções antigas.
- `migracoes/grid-dono.sql`: a peça nova de um jogador só entra se ele é da mesa. Com volta e confere. Depois de `grid-jogador.sql`.
- `migracoes/grid-nome-jogador.sql`: o nome e a arte que o Mestre escolhe para a peça de um jogador passam a chegar ao grupo. Com volta e confere. Sempre depois de `grid-aparencia.sql`, que, aplicado de novo, traz de volta a função antiga.
- `migracoes/grid-aviso-encerrar.sql`: encerrar e reabrir avisam no canal dos jogadores, e as leituras dizem se o combate está encerrado. Com volta e confere. Sempre depois de `grid-encerrar.sql`: aplicar de novo uma das cinco migrações de que ele troca função (o cabeçalho as lista) traz a antiga.
- `migracoes/grid-balde.sql`: o balde `grid-pecas`, das ilustrações das peças. Com volta e confere. Depois de `grid-aviso-encerrar.sql`.
- `migracoes/grid-orfas.sql`: a lista das imagens órfãs do balde, só para o servidor. Com volta e confere. Depois de `grid-balde.sql`.
- `migracoes/grid-peca-origem.sql`: a peça posta pela ficha, pela criatura ou improvisada, com a origem e os números que só o Mestre lê; o Mestre deixa de gravar a ficha e a criatura direto. Com volta e confere. Depois de `grid-mapa-jogadores.sql`.
- `migracoes/grid-eventos-teto.sql`: o teto de eventos por intenção sobe de 256 para 1.100. Com volta e confere. Sempre depois de `grid-mesa.sql`, que, aplicado de novo, traz o teto antigo.
- `migracoes/grid-refazer-peca.sql`: desfazer o pôr guarda a linha de `grid_peca`, e refazê-lo a devolve; o `restaurado` apaga os bases que não valem mais. Com volta e confere. Depois de `grid-peca-origem.sql`.
- `migracoes/grid-pedido.sql`: o pedido de "Outra coisa…", que o jogador escreve e o Mestre responde, e que só os dois leem. Com volta e confere. Depois de `grid-encerrar.sql` e `grid-mapa-jogadores.sql`.
- `migracoes/grid-ficha-do-dono.sql`: o id da ficha de uma peça, só ao dono dela. Com volta e confere. Depois de `grid-peca-origem.sql` e de `grid-pedido.sql`; a volta dela vem antes das deles.
- `migracoes/grid-desenhos.sql`: os desenhos de mapa do Mestre (`grid_desenho`), até 50 por mesa. Com confere, contagem (`grid-desenhos-contar.sql`) e volta, que se recusa enquanto houver um desenho. Depois de `grid-mesa.sql`.
- `migracoes/grid-mapa-copia.sql`: a cópia do desenho que o combate usa, sem repetir o mesmo nome e texto, e o teto de 200 mapas e 50 MiB por mesa. Com volta, que não apaga mapa, e confere. Sempre depois de `grid-combates.sql`, que, aplicado de novo, traz o teto de 50.
- `migracoes/grid-guia.sql`: o balde privado `mapas-guia`, das imagens que o Mestre põe sob o desenho do mapa, e os lugares nele (`grid_guia`). Com confere, contagem (`grid-guia-contar.sql`) e volta, que se recusa enquanto houver um arquivo. Depois de `grid-desenhos.sql`; a volta dela vem antes da dele.
- `migracoes/grid-vista.sql`: o banco da vista dos jogadores (ADR 0018): a chave do combate, a vista, os lotes e a política do canal. `grid-vista-volta.sql` desfaz (antes do `grid-mesa-volta.sql`); `grid-vista-confere.sql` confere. Depois do `grid-mesa.sql`.
- `migracoes/grid-canal-do-mestre.sql`: o canal só do Mestre, que avisa as outras abas dele de cada evento, também do que o grupo não vê. Com volta e confere. Depois de `grid-vista.sql`; a volta dela vem antes da dele.
- `migracoes/mesa-limites.sql`: os limites da criação que o Mestre põe na mesa (`mesas.limites_criacao`). Com volta, que apaga os limites, e confere. Não depende de outra.
- `migracoes/admin-promover.sql`: promover e tirar admin, com histórico. Com volta, que apaga o histórico e deixa admin quem foi promovido, e confere. Não depende de outra.
- `migracoes/admin-ultimo.sql`: o único admin não apaga a própria conta. Com volta e confere. Não depende de outra.
- `migracoes/admin-dona.sql`: a conta dona, que nenhum admin tira, apaga nem troca a senha. Muda a `admin_definir_senha` do site. Com volta, que apaga a marca, e confere. Não depende de outra, mas entra com um admin só: antes de promover alguém.
- `migracoes/personagem-dano.sql`: o dano que o personagem traz de fora do combate (`personagem_dano`), que só o dono e o Mestre da mesa leem e gravam. Com volta, que apaga o que foi marcado, e confere. Não depende de outra, e entra antes de a `MESA_VIDA` se ligar.
- `migracoes/personagem-desgaste.sql`: o Desgaste de cada personagem, de 0 a 4 (`personagem_desgaste`), que o dono e o Mestre marcam. Com volta, que apaga o que foi marcado, e confere. Não depende de outra.
- `tests/`: a prova. `rodar.sh` roda tudo num Postgres vazio (`PGHOST`, `PGPORT`, `PGUSER` e `PGPASSWORD` no ambiente; recria o banco `grid_teste`). Local: qualquer Postgres 15 ou mais novo. No CI, o job `Banco da mesa`.
  - `apoio.sql`: o molde do site (`mesas`, `mesa_membros`, `personagens`) e do Supabase (`auth.uid()`, os papéis e os privilégios padrão do esquema `public`). Não é o esquema do site: só o que as tabelas novas usam.
  - `catalogo.sql`: o resumo md5 do catálogo do site. Tem de ser o mesmo antes e depois da migração e do desfazer.
  - `banco.sql`, `vista.sql`, `aparencia.sql`, `nome_jogador.sql`, `anotacao.sql`, `mapa_jogadores.sql`, `jogador.sql`, `abrir_jogador.sql`, `combates.sql`, `encerrar.sql`, `aviso_encerrar.sql`, `canal_mestre.sql`, `dono.sql`, `balde.sql`, `por_peca.sql`, `eventos_teto.sql`, `refazer.sql`, `pedido.sql`, `desenhos.sql`, `mapa_copia.sql`, `guia.sql`, `fila.sh`, `fila_vista.sh`, `fila_jogador.sh`, `fila_abrir.sh`, `fila_teto.sh`, `fila_encerrar.sh`, `fila_nome.sh`, `fila_por_peca.sh`, `fila_refazer.sh`, `fila_pedido.sh`, `fila_desenhos.sh` e `fila_guia.sh`: as provas. O `apoio.sql` traz também um `realtime` de mentira (só a lógica das políticas; o servidor do Realtime fica para a prova real) e um `storage` igual: o tamanho, o tipo e o endereço público também ficam para ela.
  - `site.sh`, com `site_apoio.sql`, `limites.sql`, `admin.sql`, `desgaste.sql`, `dano.sql`, `dona.sql` e `fila_admin.sh`: a prova das migrações que mudam o site, num banco à parte (`grid_site`). O `rodar.sh` a chama no fim.

## Ao escrever uma migração

**Toda migração e toda volta que cria, troca ou apaga tabela ou função termina com `notify pgrst, 'reload schema';`, antes do `commit;`.** O PostgREST guarda o esquema na memória: sem reler, a função nova não existe para ele, e a que mudou de parâmetro ou de leitura para escrita segue com a forma antiga. O aviso só sai se a transação entrar.

No projeto real, dois gatilhos da plataforma (`pgrst_ddl_watch` e `pgrst_drop_watch`) já mandam esse aviso a cada `create`, `alter` e `drop`, e por isso as migrações sem a linha funcionaram lá. Num Postgres sem eles, como o dos testes, só a linha avisa. A releitura leva um instante: até ela acabar, a chamada nova pode falhar uma vez.

## Aplicar no projeto real

Só pela CLI do Supabase (`supabase db query --remote=<ref>`, que executa o SQL pela API de gerenciamento, sem a senha do banco), com o login feito pelo autor: nenhuma chave no repositório. A CLI pede confirmação num projeto hospedado (`--yes` pula) e tem `--read-only` para a conferência. A forma de passar o arquivo (`--help` do comando, na versão instalada) fica registrada no relatório da tarefa, junto com a versão da CLI.

O `ref` é o do projeto de hoje. A migração é idempotente e roda numa transação.

## Ordem no projeto real

Depois do merge, e só depois do aval do autor: `grid-mesa.sql` (já está), `grid-evento-v2.sql`, `grid-vista.sql`, `grid-aparencia.sql`, `grid-anotacao.sql`, `grid-mapa-jogadores.sql`, `grid-jogador.sql`, `grid-jogador-abrir.sql`, `grid-combates.sql`, `grid-encerrar.sql`, a função nova (`mesa-intencao`), num projeto com o segredo `MESA_ORIGENS` (o `LEIA-ME.md` da função diz como), e, logo depois dela, `grid-dono.sql` (com ela antes da função, a peça de quem não é da mesa volta 500 em vez da frase, até a função entrar). O `grid-aviso-encerrar.sql` não depende da função: entra em qualquer hora depois de `grid-encerrar.sql`. O `grid-canal-do-mestre.sql` não depende da função nem da tela: entra em qualquer hora depois de `grid-vista.sql`. O `grid-balde.sql` também não, e entra depois dele. O `grid-orfas.sql` entra depois do balde e antes de ligar `MESA_VARREDURA`. O `grid-peca-origem.sql` vem antes da função que tem a ação `por_peca`, e só com o motor que não diz a altura da peça na vista dos jogadores já publicado. O `grid-eventos-teto.sql` não depende da função: entra a qualquer hora. O `grid-refazer-peca.sql` vem antes da função que aceita `restaurar`, e a de antes segue funcionando com ele. O `grid-pedido.sql` vem antes da função que tem o `pedir` e o `confirmar`, e a de antes também segue funcionando com ele. O `grid-nome-jogador.sql` não depende da função: entra em qualquer hora depois de `grid-aparencia.sql`. Antes dele, a consulta de leitura do cabeçalho conta as escolhas já gravadas em peças de jogador à vista, que aparecem ao aplicar: com uma ou mais, a coordenação decide antes se aqueles nomes devem aparecer. A função nova grava eventos de versão 2 e chama as funções de `grid-mapa-jogadores.sql`: sem as migrações antes dela, nem abrir o combate funciona. A função de antes segue funcionando com elas aplicadas. Antes de cada passo, `grid-*-confere.sql` com `--read-only`; antes da função, `functions list` (só leitura) e a construção a partir de um tronco limpo do dia.

## Limites conhecidos do canal dos jogadores

- **O jogador tirado da mesa segue ouvindo até o JWT dele vencer ou ser trocado.** O Realtime confere a política ao entrar no tópico e guarda o resultado pela vida da conexão; ele não consulta o banco a cada mensagem. As funções de leitura (`grid_visao_jogador`, `grid_lotes_desde`) conferem a mesa a cada chamada, então ele perde o resto na hora. Encurtar a validade do JWT é configuração do projeto, que é do autor, e não muda agora.
- **`realtime.send` engole erro** e a partição do dia só existe se algum cliente conectou: a mensagem pode não sair com o lote gravado. O cliente cobre com o pulso de 30 s (`grid_lotes_desde`) e com o `aseq`.
- **"Allow public access" fica ligado:** o site de hoje usa canal público. Isso não abre o tópico do Grid, porque a mensagem do banco é privada e só alcança quem entra com `private: true`.

## A imagem que o Mestre escolhe para uma peça (arte "outra")

A arte "outra" aponta para `<combate>/<uuid>.webp` no balde `grid-pecas` (`grid-balde.sql`): só webp (a tela converte antes de enviar), até 2 MB.

- **Ler:** qualquer um, pelo endereço exato. O nome é sorteado, e o endereço só chega ao jogador com a peça na vista dele.
- **Listar:** só o Mestre do combate (quem o abriu, enquanto for Mestre da mesa), na pasta dele. O Supabase pede essa leitura para apagar.
- **Enviar:** o mesmo Mestre, com o combate aberto, até 100 arquivos ou 50 MB no combate e 200 MB na conta. Sem trava: envios simultâneos veem a mesma conta e passam todos, e o excesso só se limita pelos pedidos que chegam juntos.
- **Trocar:** ninguém. Imagem nova, nome novo.
- **Apagar:** o mesmo Mestre, e só a imagem que nenhuma peça usa e que o grupo não vê, nem numa marca. Primeiro a escolha nova, depois o apagar. O pedido recusado volta 200 com a lista vazia, sem erro.
- **Só o envio comum entra** (`POST /object/grid-pecas/...`, o `upload` da biblioteca). A política lê a operação que o serviço diz e recusa as outras, e também a que vier vazia ou com nome novo. A cópia não passa pela conferência de tipo e tamanho do balde. O endereço assinado de envio vale por horas e, ao ser usado, não passa pela política. O envio retomável e o do protocolo S3 não fazem falta em 2 MB. Se um dia todo envio for recusado, confira primeiro se o Supabase mudou o nome `storage.object.upload`.
- **O conteúdo não é conferido.** O serviço olha o tipo declarado: um arquivo que não é imagem entra e sai como `image/webp`. A tela trata a imagem que não abre.
- Tamanho esperado: uma imagem de peça em 512 px de lado, em webp, fica entre 30 e 60 KB (as miniaturas do bestiário têm uns 33 KB). Uma mesa com 100 peças com arte própria usa de 3 a 6 MB por combate; o plano gratuito tem 1 GB de arquivos, o que dá algumas centenas de combates antes de limpar.
- O que se apaga junto: **nada, sozinho**. O Storage não entra na cascata do Postgres, e o Supabase barra apagar por SQL. Apagar a mesa ou o combate deixa as imagens. Quem as enviou ainda as lista e apaga pela API, com o combate já fora do banco, e elas contam no teto da conta. Quem deixou de ser Mestre com o combate vivo perde a pasta, e ninguém mais apaga aquelas imagens enquanto o combate existir.
- **As imagens-guia de uma mesa apagada ficam** no `mapas-guia`, e só quem as enviou as alcança. Elas contam no teto da conta dele. `grid-guia-contar.sql` diz quantas são; limpar é decisão à parte.
- **O endereço público do `mapas-guia` não abre nada, mas pode dizer que um arquivo não existe.** O serviço procura o balde e o arquivo ao mesmo tempo e responde com o erro que chegar antes: "Object not found" só sai para o que não há. Nenhuma política alcança isso. Perguntar exige o caminho inteiro, com dois uuid sorteados.
- **A varredura do servidor** (`grid-orfas.sql`) cobre só o combate que não existe mais, com `MESA_VARREDURA=1` na função: a cada combate novo saem até 100 imagens dele, com mais de 24 horas. A do combate que existe fica: o Mestre que saiu pode voltar e escolhê-la. O apagar não tem volta. Ligada em produção desde 26/12/2026. Antes de ligar noutro projeto, conte o que sairia, só leitura: `select cardinality(public.grid_imagens_orfas(100))`.
