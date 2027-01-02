// As entradas da página `mesa/combate/` na Prova 2 (tarefa 135): a mesa de verdade do lado do Mestre, ainda sem
// rede. A página pede login. Há dois pacotes: o publicado, que só abre o combate da mesa (`?id=`), e o de prova
// (`dist-prova/`, o mesmo código com a feature `prova`), que abre também os combates de teste (`?fixture=passo-NN`, os
// eventos das fixtures da mesa do motor até o passo NN) e responde a cada intenção com um servidor de mentira no
// navegador. As entradas `sem sessão`, `com sessão` e as de `rede` rodam o publicado; as outras, o de prova. O HTML é o
// mesmo. Nenhum pedido para fora da máquina, nenhuma conta de verdade.
//
// O `hydration.mjs` tira a entrada simples (sem sessão ela só iria para `entrar/`), põe `COMBAT_ENTRIES` na fila,
// abre a página no navegador do WebGL (o mesmo da `grid/`) e chama `checkCombatPart`. O que cada entrada prova:
//
//   sem sessão      a página manda para `entrar/?proximo=<caminho com a consulta>` e não baixa o pacote dela;
//   com sessão      no publicado: sem o `?id=`, o aviso "Combate não informado."; com o de um combate que não existe, o
//                   aviso dele; o `?fixture=` não muda nada disso nem pede arquivo de teste; o WebAssembly baixado é só
//                   o comum e o da página (o canário: o pacote não carrega em outra página, e o `checkWasm` das outras
//                   páginas já recusa qualquer pacote a mais);
//   passo 30        no de prova: o `?fixture=` torto, o aviso dele; o certo, a cena do `replay`: o hash do estado igual
//                   ao da fixture, as peças e as portas do `Board`, o rótulo provisório da peça, a fita, a lista da
//                   Iniciativa e o registro do que aconteceu antes de a página abrir;
//   passos 01 a 04  do passo 00: abrir a porta secreta sem peça escolhida (o clique no muro), pôr a peça 1 do
//                   jogador 7 e a peça 3 do Mestre (o botão Pôr e o clique no chão) e a peça 2 (a intenção da
//                   fixture, pelo `mandar`: o corpo dela não tem as chaves, e o botão põe sempre as de teste);
//   passo 14        do passo 13: a Iniciativa pela lista da tela;
//   passos 16 a 19  do passo 15: a ordem do Mestre (pelo `mandar`), fechar o Tick (a animação pelo evento: as peças
//                   andam de onde estavam até as posições do `tick` e param nelas), desfazer o fechamento (o botão
//                   desfaz o último evento) e fechar de novo;
//   passos 22 a 31  do passo 21: esconder com e sem a marca, as recusas (a frase do motor no registro), mostrar,
//                   pôr já escondida (a recusa da peça de jogador e a do Mestre) e mostrar essa;
//   passos 77 e 78  do passo 76: pôr já escondida e desfazer, que tira a peça do mapa num pedido só;
//   passos 32 a 39  do passo 31: aliar com e sem as intenções, as recusas (de novo, a peça de jogador), esconder o
//                   aliado, desaliar e a recusa de desaliar de novo;
//   revelar         do passo 00: o botão Revelar arma o clique, o clique na porta secreta manda `revelar` sem
//                   peça, e a porta fica revelada;
//   tirar e reposicionar
//                   do passo 04 (as fixtures não têm esses gestos: o servidor de mentira responde com o
//                   `wire::intent` do motor): Reposicionar arma o clique e manda o destino arredondado, o evento
//                   `reposicionada` põe a peça lá; o lugar da peça 1 é recusado (`lugar_ocupado`, a frase no
//                   registro, nada muda); Tirar manda `tirar`, e o evento `retirada` tira a peça da cena; a prévia
//                   do Desfazer diz o evento que ele desfaz;
//   mover           do passo 04: a régua com a prévia do motor, andar a peça do Mestre fora da luta (o evento
//                   `movida`, a peça anda na tela), o clique no chão durante a animação (barrado, a peça não sai do
//                   caminho do evento) e o caminho que o motor recusa (a frase no registro e a peça volta para
//                   onde estava);
//   caminho         do passo 04: Shift e clique põe os pontos de passagem, numerados no chão; Esc tira o último; o clique
//                   comum manda uma jogada só, por todos; a dica aparece uma vez; e o mesmo pelo teclado;
//   refazer         desfaz e refaz o Tick e a peça posta escondida: a mesa volta ao que era, numa linha só do registro; sem o que
//                   refazer, e depois de um acontecimento novo, o botão fica desligado;
//   gestos          os gestos inteiros do `gestos-do-tabuleiro.mjs`, como os usa quem conduz a página publicada: pôr, anotar,
//                   andar com pontos de passagem, o modo livre, as portas, a Iniciativa, o Tick, desfazer e declarar;
//   porta destacada
//                   duas portas abertas, uma folha na frente da outra: a moldura fica na que recebe o clique;
//   tela cheia      o `p2-tela-cheia.mjs`: o tabuleiro cobre a janela, com e sem a tela cheia do navegador, e sair devolve a página;
//   gaveta          a da tela cheia, com os painéis da página: ver a `checkDrawer` do `p2-tela-cheia.mjs`;
//   rede gestos     os de encerrar e reabrir, no pacote publicado: encerrado, o gesto não sai, e o retorno diz isso;
//   apoios          o `p2-apoios.mjs`: uma peça em cada parede e uma no teto, o nome com a altura e o clique no corpo;
//   objetos         o `p2-objetos.mjs`, no mapa da versão 6: tombar, quebrar, pôr e tirar pelo menu;
//   vida            o `p2-vida.mjs`, do passo 14: o dano, a cura, as condições e o botão da Vida dos inimigos;
//   rede vida       a função com a Vida desligada recusa os gestos, e a mesa segue;
//   janela          o `p2-passar-pela-janela.mjs`, no mesmo nível: um clique no menu, e a ordem de passar;
//   régua           o `p2-regua-do-mestre.mjs`, do passo 04: o lado, o alcance e a cobertura de quem está sob o ponteiro, e a
//                   Explosão, o Leque e a Linha; nada sai da tela;
//   modo livre      na luta, do passo 14: ligado, arrastar a peça a põe noutro lugar, uma vez atrás da outra, sem girar a
//                   câmera e sem mexer no Tick; a porta abre pelo Mestre com a peça escolhida longe; o lugar ocupado é
//                   recusado; Esc larga a peça onde estava; e, desligado, arrastar volta a girar a câmera.
//
// As quatro entradas da rede (tarefa 136) abrem `?id=` sem `&fixture=`: o combate vem de um servidor de mentira que fala
// como o banco e a função (`p2-mesa-rede.mjs`: as leituras do PostgREST, a função `mesa-intencao` pelo roteiro das
// mesmas fixtures e o canal de tempo real, em `http://127.0.0.1`):
//
//   rede            o combate abre pelo banco (o hash do estado refeito é o da fixture), o canal é o privado do combate
//                   com o token da sessão; os passos 14 e 16 a 19 do Mestre vão à função (o id UUID v4, o token, o
//                   corpo byte a byte); a ordem do jogador (passo 15), o passo 30 e o 31 chegam de outra
//                   tela pelo canal, uma vez cada; o 503 repete o pedido com o mesmo id, a recusa do motor, o 401
//                   (a frase, nada muda) e a resposta que se perde (o mesmo id devolve os mesmos eventos); duas
//                   respostas perdidas: a tela diz, e a conferência traz o evento que o servidor gravou;
//   rede desfazer de outra tela
//                   do passo 76: a peça posta já escondida (77) e o desfazer dela (78) chegam de outra tela, com os dois
//                   `desfeito`, e a peça sai do mapa;
//   rede sem canal  a plataforma sem a partição do dia recusa duas entradas: o aviso discreto "sem tempo real", o
//                   pulso traz o evento de outra tela, e a décima volta tenta o canal de novo e entra (os relógios
//                   da página andam 150 vezes mais depressa só nesta entrada);
//   rede que volta   a rede do canal cortada por 10 s: a tela segue tentando, avisa, e volta poucos segundos depois; com o
//                    aviso do navegador, na hora; com o combate encerrado, não tenta até ele reabrir;
//   rede entrada demorada
//                    o servidor aceita a entrada 9 s depois do pedido: o prazo de 10 s não derruba a que já foi aceita;
//   rede das quedas do ensaio
//                    o navegador sem rede por 2 s e por 10 s, com o socket derrubado e com ele de pé, como no ensaio em
//                    produção: o canal volta logo depois da rede, sem recarregar;
//   rede canal que cai
//                   o servidor derruba o socket, outra tela age enquanto isso, e ao voltar a tela pede os eventos
//                   desde o último que conhece: o evento entra uma vez só;
//   rede erro de gesto
//                   o 401 e a rede que cai duas vezes no clique que move a peça: a frase no registro, a peça volta
//                   para onde estava e o estado não muda.
//
//   rede sem sinal de vida
//                   o servidor para de responder ao sinal de vida do socket (o sinal de 25 s passa a 300 ms só nesta
//                   entrada): a tela o manda de tempos em tempos, dá o canal por caído e reentra, e o aviso do canal
//                   seguinte chega;
//   rede pulso em silêncio
//                   com o canal de pé, o que o Mestre faz fora da vista dos jogadores não gera aviso: o pulso de 30 s
//                   (200 ms só nesta entrada) o traz, sem aviso na tela. Na entrada `rede`, a resposta de um pedido que
//                   chega com buraco de número (o evento de fora ainda não entrou) pede a conferência na hora, e a tela
//                   fica igual à do servidor sem esperar o pulso;
//   rede duas abas
//                   o canal do Mestre traz na hora o que o grupo não vê, e o Tick que a outra aba já fechou é recusado
//                   com a frase. Sem o canal e com a função de antes, a tela segue como era, sem aviso: o pulso traz;
//   rede entrada recusada depois do ok
//                   a plataforma diz `ok` à entrada e manda o erro de sistema logo depois: sem a partição do dia, a
//                   tela espera a janela, tenta de novo e entra; recusada pela política (`Unauthorized`), não repete
//                   e cai no pulso;
//   rede abre errado
//                   o banco com o hash que não bate com o dos eventos, e o sistema que a tela não conhece: o aviso
//                   diz por que o combate não abriu, e nada é desenhado.
//   rede página antiga
//                   o servidor manda um tipo de evento que a página não conhece, ao abrir, pelo canal e na resposta a um
//                   gesto: o aviso manda recarregar, com o botão, e a rede que cai não o traz (`rede erro de gesto`).
//
// As entradas da anotação e das consequências (tarefa 143):
//
//   anotação        do passo 45, com o servidor de mentira que roda o motor: o painel da peça escolhida (o botão, o
//                   contador de letras, gravar, trocar, a recusa do servidor em português com o rascunho no campo, o
//                   texto longo demais, o rascunho por peça, apagar); esconder o alvo (passo 46) com a ordem
//                   convertida debaixo do esconder, no registro; o fechamento do Tick com duas peças anotadas no
//                   caminho: os dois avisos na mesma resposta, o texto como texto (nada de HTML), as três peças em
//                   destaque no mapa e o Esc que o tira; o Desfazer que diz a consequência e a causa, e a recusa de
//                   desfazer a causa antes ("desfaça antes: ...");
//   esbarrões       um Tick com quatro esbarrões: uma linha por peça de jogador, e uma só para as do Mestre, que abre no
//                   clique e no teclado, sem mandar nada à mesa, e continua aberta quando o registro cresce; no Tick seguinte, os
//                   mesmos esbarrões tomam o lugar das linhas de antes, com a conta, e o aviso da anotação não se repete;
//   rede anotação   a função recebe o texto, o combate, a peça e o token; a rede que cai manda de novo; a anotação
//                   de outra tela aparece ao abrir o painel; a resposta com `avisos: null` mostra o aviso discreto, e
//                   a conferência seguinte pede de antes do esbarrão e traz o aviso, sem repetir evento; o esbarrão
//                   que chega de outra tela traz o aviso; e o canário: o texto da anotação só sai da página no pedido
//                   de gravar, não vai em mensagem do canal, e a conta de um jogador não recebe nada dele.
//
// As entradas do dono e do nome (tarefa 145, fatia 5):
//
//   dono e nome     do passo 4: a lista de donos tem o Mestre e quem está na mesa; pôr uma peça para um jogador da lista; o
//                   rótulo com o nome do dono; o nome que os jogadores veem, só na peça do Mestre (gravar, a recusa, longo
//                   demais, ocultar); o botão que copia o link do jogador;
//   rede dono e nome
//                   a lista vem da função do banco e dos nomes das contas, e um nome com HTML entra como texto; gravar o nome
//                   manda a arte que já havia; o nome que outra tela gravou aparece ao abrir o painel; quem entra na mesa
//                   depois aparece ao abrir a lista de donos.
//
// A entrada da tela que se explica (tarefa 146):
//
//   explica         do passo 14: a peça que ainda não entrou na luta diz em que Tick entra, no rótulo, na régua e na recusa;
//                   a régua da ordem diz quanto a peça anda neste Tick; o Tick sem ordens diz isso; soltar a peça pelo Esc
//                   (também com o foco numa caixa de marcar da barra, onde ele se perdia), pelo clique nela,
//                   pelo clique fora do tabuleiro e pelo botão; a porta sob o ponteiro diz o que o clique faz, e o
//                   "Porta pelo Mestre" a abre com uma peça longe escolhida; a ordem aparece na peça, com o botão que a cancela; recarregar a página mantém a câmera.
//
//   declarar        o painel da ação: a lista de quem está livre, a prévia na frase e na fita sem mandar nada, a arma do livro e
//                   a régua digitada, a recusa, desistir, a arma lembrada, a Corrida, e o Tick que se fecha com gente livre;
//   passos 51 a 59  o Mestre declara pelas três peças com a régua digitada, a 2 desiste, e os Ticks passam até a dívida;
//   rede encerrar   o botão da barra: a pergunta, desistir dela, encerrar, reabrir sem pergunta, o teto e a rede que cai;
//   rede passar dano  encerrado, a caixa lista quem tem dano diferente do da ficha, sem nada marcado; a tabela que falta, a
//                   recusa de um personagem e a rede que cai só avisam, e os outros passam; depois de encerrado, pelo botão;
//   rede cartão da peça  a ficha resumida pelo quadro e o cartão do enxame pelo menu, cada um com o pacote dele baixado só no
//                   clique; a ficha que falta e o servidor fora do ar avisam; a resposta atrasada não entra na caixa fechada;
//                   nada vai à mesa;
//   rede encerrado  outra tela encerra o combate: o aviso à vista, a linha no registro, e nenhum gesto sai; reabre, e o gesto
//                   sai; encerra sem aviso: o gesto volta com 409, uma vez só, e a conferência traz o aviso da página;
//
// Em cada passo da fixture: a intenção que a tela mandou é o texto da fixture, byte a byte; a resposta traz os
// mesmos eventos (ou a mesma recusa e a mesma frase); o hash do estado da tela é o da fixture e o do `replay` do
// histórico da tela, refeito do zero. Em toda entrada, o id de cada pedido é um UUID v4 em minúsculas.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fakeUser } from './p2-sessao.mjs';
import { HURT_LOG, KEEP_SOCKETS, OFFLINE_ERROR, heldSockets, installFakeMesa, rehearseDrops } from './p2-mesa-rede.mjs';
import { HOW, MASTER_STATE as STATE, masterGestures, readMenu } from './gestos-do-tabuleiro.mjs';
import { checkFitaStays } from './p2-fita-parada.mjs';
import { checkLitDoors } from './p2-porta-destacada.mjs';
import { checkPhoneBoard } from './p2-tabuleiro-no-celular.mjs';
import { checkDrawer, checkFullScreen } from './p2-tela-cheia.mjs';
import { checkPull, checkTrace } from './p2-tracar-caminho.mjs';
import { LIST, WOLF, XORN, photograph, pictureRequests } from './p2-imagem-na-peca.mjs';
import { checkMenu } from './p2-menu.mjs';
import { HOLDS_MAP, TALL_MAP, checkClimbPanel, checkHolds, checkMasterClimb, checkMasterHolds, checkTallWall, climbingPlacings, holdsEvents, tallEvents } from './p2-apoios.mjs';
import { OBJECTS_MAP, checkMasterObjects, swapMap } from './p2-objetos.mjs';
import { checkLife, checkLifeOff } from './p2-vida.mjs';
import { CARD_OWN, checkCard } from './p2-cartao-da-peca.mjs';
import { CARRY_OWN, checkCarry } from './p2-passar-dano.mjs';
import { checkWindow } from './p2-passar-pela-janela.mjs';
import { checkStrike } from './p2-golpear-porta.mjs';
import { checkGauge } from './p2-regua-do-mestre.mjs';
import { MASTER_PETITIONS, checkMasterAsks, holdAnswers, installFakePetitions } from './p2-outra-coisa.mjs';

//
// As entradas de pôr uma peça (F7d), com o servidor de mentira que roda o motor e as respostas gravadas da conta do servidor:
//
//   pôr criatura    o bestiário só se baixa quando o painel abre; a procura, o nome sugerido, escondida e do Mestre por
//                   padrão; armar recolhe o painel numa linha e leva o foco ao tabuleiro; várias seguidas, a segunda só
//                   pelo teclado, com o nome numerado; a recusa no meio desarma e traz o painel de volta; Esc também;
//   pôr ficha       a ficha traz o dono, o lado e o nome; escondida é sempre do Mestre, e a peça de jogador não entra
//                   escondida; a vaga só entra com o Mestre; o nome escrito não se perde ao trocar de ficha;
//   pôr recusado    a criatura sem alcance na fonte: o campo aparece só depois da recusa, e com ele a peça entra, com os
//                   avisos do servidor no registro; os números fora do limite nem saem da tela;
//   ataques da ficha  a Iniciativa rolada pelos números de quem veio do painel, sem mexer no que o Mestre digitou; o ataque
//                   da peça vem primeiro na lista de ações e se declara pelo nome; a peça sem números não os mostra;
//   rede pôr        a ação própria na função, com o token e o combate; a resposta que se perde repete o mesmo id; o
//                   servidor de antes desta ação vira uma frase; as fichas da mesa com o jogador de cada uma;
//   rede imagem     o combate que já existia: a peça vinda de uma criatura mostra a imagem dela, com o nome trocado para o
//                   grupo; a sem criatura, a do nome que o grupo vê; uma lista e uma imagem baixadas, e nenhum pedido à mesa;
//   rede pôr sem dados  as fichas que não vieram: a frase e outro pedido ao entrar na aba; a ficha escolhida antes de os
//                   jogadores chegarem ganha o dono dela, até na peça já preparada, e o dono escolhido à mão fica; a
//                   resposta perdida depois de gravada não diz que a peça não entrou.
export const COMBAT_REL = 'mesa/combate/';
/** O que se diz da linha escolhida depois que a mesa mudou. */
const STALE = 'A mesa mudou com o menu aberto: abra de novo e escolha.';
const VIEWERS = ['sem sessão', 'com sessão', 'passo 30', 'passos 01 a 04', 'passo 14', 'passos 16 a 19', 'passos 22 a 31', 'passos 77 e 78', 'passos 32 a 39', 'revelar', 'tirar e reposicionar', 'mover', 'caminho', 'traçar', 'traçar na luta', 'gestos', 'tela cheia', 'gaveta', 'menu', 'janela', 'golpear', 'régua', 'objetos', 'apoios', 'vida', 'refazer', 'porta destacada', 'modo livre', 'declarar', 'passos 51 a 59', 'pôr criatura', 'pôr ficha', 'pôr recusado', 'ataques da ficha', 'rede gestos', 'rede pôr', 'rede pôr sem dados', 'rede', 'rede desfazer de outra tela', 'rede sem canal', 'rede canal que cai', 'rede que volta', 'rede entrada demorada', 'rede das quedas do ensaio', 'rede erro de gesto', 'rede sem sinal de vida', 'rede abre errado', 'rede página antiga', 'rede entrada recusada depois do ok', 'rede pulso em silêncio', 'rede duas abas', 'anotação', 'esbarrões', 'rede anotação', 'dono e nome', 'rede dono e nome', 'rede imagem', 'rede encerrado', 'rede encerrar', 'rede pedidos', 'rede vida', 'rede passar dano', 'rede cartão da peça', 'rede declarar', 'explica', 'celular'];
export const COMBAT_ENTRIES = VIEWERS.map((viewer) => ({ rel: COMBAT_REL, part: null, viewer }));

/** A entrada é da página do combate? */
export const isCombatEntry = (rel, viewer) => rel === COMBAT_REL && VIEWERS.includes(viewer);

/** O id de combate da prova (a página só confere o formato, por enquanto). */
const COMBAT_ID = '00000000-0000-4000-8000-000000000135';

const FIXTURES = new URL('../../crates/centelha-grid/tests/fixtures/mesa/cenario/', import.meta.url);
/** Os passos do cenário das fixtures, em ordem: o JSON de cada um. */
/** O corpo que o servidor dá à improvisada que a prova põe. */
const PLACED_BODY = JSON.parse(readFileSync(new URL('../../crates/centelha-fichas-wasm/tests/fixtures/por-peca.json', import.meta.url), 'utf8')).respostas.find((r) => r.nome === 'improvisada-da-prova').resposta.eventos[0].corpo;
const STEPS = readdirSync(FIXTURES).filter((n) => n.endsWith('.json')).sort().map((n) => JSON.parse(readFileSync(new URL(n, FIXTURES), 'utf8')));

/** Os quatro corredores da `[esbarrões]`, os mesmos do teste nativo (`mesa/links.rs`, `lanes`): em cada um, uma inimiga que
 * o grupo não vê está parada no caminho da que anda. */
const LANES = [
  { v: 1, tipo: 'reposicionar', peca: 1, destino: [560, 450] },
  { v: 1, tipo: 'reposicionar', peca: 2, destino: [560, 600] },
  ...[[8, 1, [560, 750]], [9, 1, [560, 900]], [10, 1, [698, 450]], [12, 1, [698, 600]], [13, 0, [698, 750]], [14, 0, [698, 900]]].map(([peca, lado, pos]) => {
    const corpo = { ...STEPS[4].intencao.corpo, pos, lado };
    return peca > 9 ? { v: 2, tipo: 'por_escondida', peca, corpo } : { v: 1, tipo: 'por', peca, corpo };
  }),
  { v: 1, tipo: 'iniciativa', rolagens: [8, 9].map((peca) => ({ peca, iniciativa: 30, d6: 6 })) },
  ...Array(3).fill({ v: 1, tipo: 'fechar_tick' }),
  ...[[1, 450], [2, 600], [8, 750], [9, 900]].map(([peca, y]) => ({ v: 1, tipo: 'ordem', peca, ordem: { tipo: 'ir', destino: [800, y], passo: 250, salto: false } })),
];

/** O hash do estado depois do passo `n`: o da última resposta até ele que tem hash. */
function hashAt(n) {
  for (let i = n; i >= 0; i--) if (STEPS[i].resposta?.hash) return STEPS[i].resposta.hash;
  return null;
}

/** As entradas do pacote publicado: a sessão e a rede simuladas. As outras abrem um combate de teste, com o pacote de prova. */
/** O que se diz quando a mesa manda algo que a página não conhece; no aviso, o botão vem junto. */
const OLD_PAGE = 'Esta página é mais antiga que a mesa: recarregue para continuar.';
/** O nome que a prova dá às peças que põe. */
const PLACED_NAME = 'Peça da prova';
/** O que o aviso acrescenta quando volta logo depois de recarregar. */
const AGAIN = ' Se o aviso voltar, espere alguns minutos e recarregue de novo.';
const APART = 'O estado da tela não bate com o do servidor: recarregue a página.';
const isPublished = (viewer) => viewer === 'sem sessão' || viewer === 'com sessão' || viewer.startsWith('rede');
/** Os arquivos que vêm de `dist-prova/` nas entradas do pacote de prova. */
export const isProofFile = (path) => /^pkg\/centelha_mesa_(combate|jogador)(_bg\.wasm|\.js)$/.test(path) || path.startsWith('mesa/combate/fixtures/');

// as linhas que os eventos põem no registro: uma por evento, e no Tick a das ordens que seguem, com uma por alvo
// perdido de vista. O desfazer é um gesto só: os desfeitos que vêm juntos dão uma linha
const linesOf = (events) => events.reduce((n, e, i) => n + (e.tipo === 'desfeito' && events[i - 1]?.tipo === 'desfeito' ? 0 : 1) + (e.seguem ? 1 + e.seguem.filter((g) => g.length === 3).length : 0), 0);

// quantas linhas o registro ganhou por evento: o golpe e a porta que não fechou se deduzem do Tick, e vêm a mais
const grew = (before, after) => after.registro.slice(before.registro.length).filter((l) => !/^(Golpes? |A porta não fechou)/.test(l)).length;

export async function checkCombatPart(env, rel, ctx, viewer) {
  try {
    return await runCombatPart(env, rel, ctx, viewer);
  } finally {
    // O aviso de desempenho do SwiftShader quando o Chrome copia o canvas WebGL para compor a página sem placa de
    // vídeo (o mesmo que a prova da grid/ tira): vem do navegador da prova, não do código da página, que não lê
    // pixel nenhum.
    for (let i = ctx.messages.length - 1; i >= 0; i--) if (/GPU stall due to ReadPixels/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    // as entradas da rede mandam de propósito o 401, o 503 e a rede que cai à função: o navegador as conta como erro
    // de carregamento
    if (viewer === 'com sessão' || viewer === 'rede anotação') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_(visao_atual|anotacoes_do_mestre|pecas_do_mestre|eventos_com_avisos)/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    // o teto e a rede que cai, que a prova de encerrar manda de propósito
    if (viewer === 'rede encerrar') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_encerrar_combate/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer === 'rede cartão da peça') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rest\/v1\/personagens/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    // a tabela que falta, a recusa e a rede que cai
    if (viewer === 'rede passar dano') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rest\/v1\/personagem_dano/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer === 'rede pedidos') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_pedidos/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer === 'rede das quedas do ensaio') for (let i = ctx.messages.length - 1; i >= 0; i--) if (OFFLINE_ERROR.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer.startsWith('rede')) for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/functions\/v1\/mesa-intencao/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  }
}

async function runCombatPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  if (!isPublished(viewer) && !existsSync(join(env.proofDir, 'pkg/centelha_mesa_combate_bg.wasm'))) {
    problem(`falta o pacote de prova em ${env.proofDir}: monte o site com \`cargo xtask site\``);
    return '';
  }
  const { origin } = isPublished(viewer) ? env.server : env.proofServer;
  const wasmAsked = [];
  const fixturesAsked = [];
  // Os relógios da página mais depressa (a entrada `rede sem canal`): o pulso de 30 s vira 200 ms e a espera de 2 s
  // da segunda tentativa de entrar no canal, 50 ms. O resto não muda.
  // Com `still`, o pulso não bate: a conferência só corre quando a prova manda o aviso do canal.
  const scale = ({ pulse = false, beat = false, still = false }) => `(() => { const si = window.setInterval.bind(window); const st = window.setTimeout.bind(window);
    window.setInterval = (f, ms, ...a) => si(f, ${pulse ? 'ms === 30000 ? 200 : ' : ''}${still ? 'ms === 30000 ? 2000000000 : ' : ''}${beat ? 'ms === 25000 ? 300 : ' : ''}ms, ...a);
    window.setTimeout = (f, ms, ...a) => st(f, ${pulse ? 'ms === 2000 ? 50 : ' : ''}${beat ? 'ms === 8000 ? 250 : ' : ''}ms, ...a); })();`;
  // O relógio dos quadros que anda de 16 a 32 ms por quadro (o contador é um só para todos os pedidos de
  // quadro), qualquer que seja a pressa do computador: a animação do Tick é por tempo (a
  // peça anda 4 m/s, no mínimo 250 ms), e num quadro lento demais ela pula da partida à chegada sem nenhum quadro no meio,
  // o que a prova do meio do caminho acusava (a falha `[[700,200],[700,200]]` do CI) sem a página ter defeito algum. Com
  // este relógio ela sempre tem de 8 a 16 quadros, e a conferência continua a mesma: a peça tem de passar pelo meio.
  const frameClock = `(() => { const raf = window.requestAnimationFrame.bind(window); let t = 0; window.requestAnimationFrame = (cb) => raf(() => cb((t += 16))); })();`;
  const open = async (query, { fast = false, beat = false, still = false, clock = false, book = null, sockets = false, map = null, events = null, placings = null } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    if (map) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: swapMap(map) });
    if (placings) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: swapMap(placings, 'por-peca.json') });
    if (events) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: swapMap(events, 'passo-00.json') });
    if (sockets) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: KEEP_SOCKETS });
    if (fast || beat || still) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: scale({ pulse: fast, beat, still }) });
    // `book`: a Espada Longa com outra régua no bloco de dados, para a declaração dela ser a da fixture
    if (book) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `document.addEventListener('readystatechange', () => { const e = document.getElementById('mesa-dados'); if (!e || document.readyState !== 'interactive') return; const d = JSON.parse(e.textContent); d.armas.find((w) => w.nome === 'Espada Longa').linha = ${JSON.stringify(book)}; e.textContent = JSON.stringify(d); });` });
    if (clock) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: frameClock });
    tab.on('Network.requestWillBeSent', (p) => {
      const { url } = p.request;
      if (url.includes('/pkg/') && url.split('?')[0].endsWith('.wasm')) wasmAsked.push(url.split('?')[0].split('/').pop());
      if (url.includes('/fixtures/')) fixturesAsked.push(url);
    });
    const { page } = await env.openWithIslands(env.contextId, ctx, `${origin}${base}${rel}${query}`, tab);
    return page;
  };
  // os gestos do tabuleiro, os mesmos de quem conduz a página publicada
  const gestures = masterGestures({ problem, proof: true });
  const { ev, until, frame, point, hover, tap, away, press, settle, show, focusField, escape, choose, setField } = gestures;
  const where = (page) => ev(page, 'location.pathname + location.search').catch(() => '?');

  if (viewer === 'sem sessão') {
    const query = `?id=${COMBAT_ID}`;
    const page = await open(query);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}${query}`)}`;
    if (!(await until(page, `location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`))) problem(`não foi para entrar/${want}: está em ${await where(page)}`);
    if (wasmAsked.includes('centelha_mesa_combate_bg.wasm')) problem(`sem sessão a página baixou o pacote do combate: ${JSON.stringify(wasmAsked)}`);
    return 'foi para entrar/';
  }

  ctx.session = { scenario: fakeAuth.register({ user: fakeUser('Ana') }), kind: 'valida' };
  const notice = (page) => ev(page, "(() => { const e = document.getElementById('mesa-aviso'); return e && !e.hidden ? e.textContent : null; })()");
  // a tela aberta no passo `n`: o desenho ligado e a cena pronta
  const openStep = async (n, options) => {
    const page = await open(`?id=${COMBAT_ID}&fixture=passo-${String(n).padStart(2, '0')}`, options);
    if (!(await until(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 30000))) {
      problem(`o passo ${n} não abriu: ${JSON.stringify(await notice(page))}, erro ${JSON.stringify(await ev(page, "document.getElementById('mesa-erro').hidden ? null : document.getElementById('mesa-erro').textContent"))}`);
      return null;
    }
    const s = await ev(page, STATE);
    if (!s.desenho) problem(`passo ${n}: o desenho não ligou`);
    if (!options?.map && s.hash !== hashAt(n)) problem(`passo ${n}: a cena aberta tem o hash ${s.hash}, e o replay da fixture dá ${hashAt(n)}`);
    // o quadro com a cena (a câmera e o tamanho do canvas) antes do primeiro gesto
    await ev(page, "document.getElementById('mesa-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await ev(page, 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
    return page;
  };
  // a improvisada gravada para a prova
  const MADE = { from: 'improvisada', name: PLACED_NAME, wits: 3, alertness: 2, dexterity: 4 };
  const place = async (page, fields, [x, y]) => {
    if ((await ev(page, STATE)).escolhida !== null) await escape(page);
    await gestures.fillPlace(page, { ...MADE, ...fields });
    await gestures.armPlace(page);
    const at = await point(page, `tela(${x}, ${y})`);
    if (!at) { problem(`o ponto (${x}, ${y}) está fora da tela`); return; }
    const s = await hover(page, at);
    if (!s.previa) problem(`Pôr em (${x}, ${y}): sem a prévia do motor sob o ponteiro`);
    await tap(page, at);
  };

  // Um passo da fixture: `act` faz o gesto; a intenção mandada, a resposta e o hash conferidos com a fixture.
  const step = async (page, n, act) => {
    const fix = STEPS[n];
    const before = await ev(page, STATE);
    await act();
    if (!(await settle(page))) problem(`passo ${n}: a tela ficou esperando ou animando`);
    const s = await ev(page, STATE);
    const say = (m) => problem(`passo ${n}: ${m}`);
    if (s.intencoes.length !== before.intencoes.length + 1) return say(`a tela mandou ${s.intencoes.length - before.intencoes.length} intenções`);
    const sent = s.intencoes.at(-1);
    if (s.pedidos.length !== s.intencoes.length || !/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(s.pedidos.at(-1) ?? '')) say(`o id do pedido ${JSON.stringify(s.pedidos.at(-1))} não é um UUID v4 em minúsculas`);
    if (new Set(s.pedidos).size !== s.pedidos.length) say('dois pedidos com o mesmo id');
    if (sent !== JSON.stringify(fix.intencao)) say(`a intenção mandada ${sent} não é a da fixture ${JSON.stringify(fix.intencao)}`);
    const reply = JSON.parse(s.respostas.at(-1));
    if (fix.resposta.eventos) {
      if (JSON.stringify(reply.eventos) !== JSON.stringify(fix.resposta.eventos)) say(`os eventos ${JSON.stringify(reply.eventos)} não são os da fixture ${JSON.stringify(fix.resposta.eventos)}`);
      if (reply.hash !== fix.resposta.hash || s.hash !== fix.resposta.hash) say(`o hash da resposta ${reply.hash} e o da tela ${s.hash}, e a fixture tem ${fix.resposta.hash}`);
      if (s.foraDePasso) say('a tela diz que saiu do passo do servidor');
      if (s.hashRefeito !== s.hash) say(`o replay do histórico da tela dá ${s.hashRefeito}, e a tela tem ${s.hash}`);
      if (grew(before, s) !== linesOf(fix.resposta.eventos)) say(`o registro ganhou ${grew(before, s)} linhas para ${fix.resposta.eventos.length} eventos`);
    } else {
      if (reply.recusa !== fix.resposta.recusa || reply.frase !== fix.resposta.frase) say(`a recusa ${JSON.stringify(reply)} não é a da fixture ${JSON.stringify(fix.resposta)}`);
      const want = `Recusado: ${fix.resposta.frase}.`;
      if (s.registro.at(-1) !== want) say(`o registro termina em ${JSON.stringify(s.registro.at(-1))}, e não em ${JSON.stringify(want)}`);
      if (s.hash !== before.hash) say('a recusa mudou o estado da tela');
      const shown = await ev(page, "document.getElementById('mesa-registro').textContent");
      if (!shown.endsWith(want)) say(`o registro na página não termina na frase: ${JSON.stringify(shown.slice(-120))}`);
    }
    return s;
  };
  const viaText = (page, n) => step(page, n, () => ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[n].intencao))})`));

  if (viewer === 'com sessão') {
    const bare = await open('');
    if (!(await until(bare, "(() => { const e = document.getElementById('mesa-aviso'); return !!e && e.textContent === 'Combate não informado.'; })()"))) problem(`sem o ?id=: o aviso é ${JSON.stringify(await notice(bare))}`);
    // sem o `?fixture=` a página abre o combate de verdade: o banco que não conhece o combate (o PostgREST traduz o
    // `combate_inexistente` como 500, `P0002`) vira o aviso, e nada abre
    fakeAuth.route('POST', (path) => path.endsWith('/rest/v1/rpc/grid_visao_atual'), ({ entry }) => (JSON.parse(entry.body).p_combate === COMBAT_ID ? { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } } : { next: true }), { first: true });
    const noFixture = await open(`?id=${COMBAT_ID}`);
    if (!(await until(noFixture, "(() => { const e = document.getElementById('mesa-aviso'); return !!e && e.textContent === 'O combate não abriu: este combate não existe, ou você não é o Mestre dele.'; })()"))) problem(`sem o ?fixture=: o aviso é ${JSON.stringify(await notice(noFixture))}`);
    // o site publicado não conhece os combates de teste: com o `?fixture=` ele abre o combate de verdade, como sem ele
    const withFixture = await open(`?id=${COMBAT_ID}&fixture=passo-01`);
    if (!(await until(withFixture, "(() => { const e = document.getElementById('mesa-aviso'); return !!e && e.textContent === 'O combate não abriu: este combate não existe, ou você não é o Mestre dele.'; })()"))) problem(`o publicado com o ?fixture=: o aviso é ${JSON.stringify(await notice(withFixture))}`);
    if (await ev(withFixture, '!!window.centelhaMesa')) problem('o publicado com o ?fixture= abriu uma tela');
    const onlyFixture = await open('?fixture=passo-01');
    if (!(await until(onlyFixture, "(() => { const e = document.getElementById('mesa-aviso'); return !!e && e.textContent === 'Combate não informado.'; })()"))) problem(`o publicado só com o ?fixture=: o aviso é ${JSON.stringify(await notice(onlyFixture))}`);
    if (fixturesAsked.length) problem(`o publicado pediu os combates de teste: ${JSON.stringify(fixturesAsked)}`);
    const pkgs = [...new Set(wasmAsked)].sort();
    // a cola e o WebAssembly pedidos com a versão do conteúdo: o navegador não usa o pacote de antes da publicação
    const versions = await noFixture.eval("performance.getEntriesByType('resource').map((r) => r.name.match(/centelha_mesa_combate(?:\\.js|_bg\\.wasm)(.*)$/)?.[1]).filter((v) => v !== undefined)");
    if (versions.length !== 2 || versions[0] !== versions[1] || !/^\?v=[0-9a-f]{16}$/.test(versions[0])) problem(`a versão no endereço do pacote: ${JSON.stringify(versions)}`);
    if (JSON.stringify(pkgs) !== JSON.stringify(['centelha_mesa_combate_bg.wasm', 'centelha_web_bg.wasm'])) problem(`WebAssembly baixado: ${JSON.stringify(pkgs)}; esperado o comum e o do combate`);
    return 'os avisos do pacote publicado';
  }

  if (viewer === 'celular') {
    const page = await openStep(30);
    if (!page) return '';
    await checkPhoneBoard({ page, stage: 'mesa-palco', near: ['mesa-tick', 'mesa-desfazer', 'mesa-refazer', 'mesa-escolhida'], far: 'mesa-por', notices: ['mesa-aviso', 'mesa-rede'], problem });
    return 'o tabuleiro inteiro na janela do celular';
  }

  /** A ordem dos painéis da fita e da Iniciativa na página. */
  const panels = (page) => ev(page, "[...document.querySelectorAll('#mesa-fita-painel, #mesa-iniciativa-painel')].map((e) => e.id).join()");

  if (viewer === 'passo 30') {
    const badFixture = await open(`?id=${COMBAT_ID}&fixture=../mapa`);
    if (!(await until(badFixture, "(() => { const e = document.getElementById('mesa-aviso'); return !!e && e.textContent.startsWith('Este combate de teste não existe.'); })()"))) problem(`com o ?fixture= torto: o aviso é ${JSON.stringify(await notice(badFixture))}`);
    const page = await openStep(30);
    if (!page) return '';
    const s = await ev(page, STATE);
    const modeNote = await ev(page, "(() => { const e = document.getElementById('mesa-modo'); return e && !e.hidden ? e.textContent : null; })()");
    if (!modeNote?.startsWith('Versão de teste.')) problem(`o aviso do combate de teste é ${JSON.stringify(modeNote)}`);
    if ((await ev(page, "document.getElementById('mesa-rede').hidden")) !== true) problem('o aviso do canal aparece no combate de teste');
    const pieces = s.pecas.map((p) => `${p.id}:${p.pos.join(',')}:${p.escondida ? 'e' : ''}${p.naLuta ? 'l' : ''}`).join(' ');
    if (s.pecas.length !== 4 || s.pecas[3].id !== 4 || !s.pecas[3].escondida || s.pecas[0].escondida) problem(`as peças do passo 30: ${pieces}`);
    for (const p of s.pecas) if (Math.abs(p.tela[0] - p.pos[0]) > 1 || Math.abs(p.tela[1] - p.pos[1]) > 1) problem(`a peça ${p.id} está desenhada em ${p.tela} e o Board a tem em ${p.pos}`);
    const doors = Object.fromEntries(s.portas.map((d) => [d.muro, d.aberta]));
    if (doors[1] !== true || doors[2] !== true || doors[4] !== false) problem(`as portas do passo 30: ${JSON.stringify(s.portas)}`);
    if (s.desfazivel !== 17) problem(`o último evento que o Desfazer desfaz é ${s.desfazivel}, e não 17`);
    // o registro de antes de abrir: as linhas refeitas, com os nomes, sem aviso velho e sem o leitor de tela as dizer
    const PAST = "[...document.querySelectorAll('#mesa-registro > [aria-live=off]:first-child > .mesa-linha')]";
    if (!(await until(page, `${PAST}.length > 0`, 5000))) problem('o registro abriu sem as linhas do que já aconteceu');
    const past = await ev(page, `${PAST}.map((e) => e.textContent)`);
    const placed = past.filter((t) => t.endsWith(' entrou no mapa.'));
    if (past.length < 15 || !placed.includes('Beto entrou no mapa.')) problem(`o registro refeito: ${JSON.stringify(past)}`);
    if (await ev(page, `${PAST}.some((e) => e.classList.contains('mesa-linha-aviso') || e.textContent.startsWith('Aviso:'))`)) problem('o registro refeito repete um aviso velho');
    const fita = await ev(page, "document.querySelectorAll('#mesa-fita tbody tr').length");
    if (fita !== 4) problem(`a fita tem ${fita} linhas para 4 peças`);
    const ini = await ev(page, "[...document.querySelectorAll('#mesa-iniciativa-lista [data-peca]')].map((e) => e.dataset.peca).join(',')");
    if (ini !== '4') problem(`a lista da Iniciativa tem as peças ${JSON.stringify(ini)}, e só a 4 está fora da luta`);
    // o rótulo provisório sobre a peça escolhida
    if (await choose(page, 4)) {
      const label = await ev(page, "document.getElementById('mesa-rotulo-0').dataset.nome");
      if (label !== 'Peça 4 · escondida') problem(`o rótulo da peça 4 escolhida é ${JSON.stringify(label)}`);
    }
    await away(page);
    // sem o ponteiro, cada peça fica com o nome curto, a escondida com o sinal, e nenhum nome cobre outro
    const NAMES = "[...document.querySelectorAll('.grid-nome')].filter((e) => !e.hidden).map((e) => { const r = e.getBoundingClientRect(); return { nome: e.dataset.nome, oculta: e.hasAttribute('data-oculta'), dourada: e.classList.contains('grid-escolhida'), r: [r.left, r.top, r.right, r.bottom] }; }).sort((a, b) => a.nome.localeCompare(b.nome))";
    const short = (list) => list.map((n) => `${n.nome}${n.oculta ? ' (escondida)' : ''}${n.dourada ? ' (escolhida)' : ''}`).join(', ');
    const wanted = 'Ana, Beto, Peça 3 (escondida), Peça 4 (escondida) (escolhida)';
    await until(page, `(${short})(${NAMES}) === ${JSON.stringify(wanted)}`, 3000);
    const names = await ev(page, NAMES);
    if (short(names) !== wanted) problem(`os nomes em cima das peças: ${short(names)}`);
    const over = (a, b) => Math.min(a[2], b[2]) - Math.max(a[0], b[0]) > 1 && Math.min(a[3], b[3]) - Math.max(a[1], b[1]) > 1;
    for (const [i, a] of names.entries()) for (const b of names.slice(i + 1)) if (over(a.r, b.r)) problem(`o nome ${a.nome} cobre o de ${b.nome}`);
    // na janela estreita, nenhum passa do lado do tabuleiro
    await page.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 640, deviceScaleFactor: 1, mobile: true });
    await page.eval('new Promise((ok) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))), 300))');
    const side = await ev(page, "(() => { const r = document.getElementById('mesa-palco').getBoundingClientRect(); return [r.left, r.right]; })()");
    const narrow = await ev(page, NAMES);
    if (!narrow.length) problem('na janela estreita, nenhum nome à vista');
    for (const n of narrow) if (n.r[0] < side[0] || n.r[2] > side[1]) problem(`na janela estreita, o nome ${n.nome} passa do tabuleiro: ${JSON.stringify([n.r, side])}`);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await page.eval('new Promise((ok) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))), 300))');
    return `hash ${s.hash}, ${s.pecas.length} peças`;
  }

  if (viewer === 'passos 01 a 04') {
    const page = await openStep(0);
    if (!page) return '';
    // quem chega ao mapa vazio lê por onde começar, e o botão está em destaque
    const begin = () => ev(page, "[document.getElementById('mesa-escolhida').textContent, document.getElementById('mesa-por').hasAttribute('data-proximo')]");
    const bare = await begin();
    if (bare[0] !== 'O mapa está vazio. Comece por “Pôr uma peça”.' || !bare[1]) problem(`o mapa vazio diz ${JSON.stringify(bare)}`);
    await step(page, 1, async () => {
      const at = await point(page, 'muro(2)');
      if (!at) return problem('o muro 2 está fora da tela');
      await tap(page, at);
    });
    const s1 = await ev(page, STATE);
    if (!s1.portas.find((d) => d.muro === 2)?.aberta) problem('passo 1: a porta 2 não aparece aberta');
    // o corpo destes passos é o das fixtures, que o painel não faz: as peças vão pelo texto
    for (const n of [2, 3, 4]) await viaText(page, n);
    await away(page);
    const filled = await begin();
    if (filled[0] !== 'Nenhuma peça escolhida. Clique numa para andar ou lutar.' || filled[1]) problem(`com peças fora da luta, a linha diz ${JSON.stringify(filled)}`);
    // os botões que mexem numa peça só aparecem com uma escolhida; apertados por outro caminho, dizem o que falta e não mandam nada
    const seen = () => ev(page, "[...document.querySelectorAll('#mesa-da-peca button')].filter((b) => b.checkVisibility({ visibilityProperty: true })).length");
    if (await seen()) problem(`sem peça escolhida, aparecem ${await seen()} botões da peça`);
    const sentBefore = (await ev(page, STATE)).intencoes.length;
    for (const b of ['mesa-tirar', 'mesa-esconder', 'mesa-reposicionar']) await press(page, b);
    const idle = await ev(page, STATE);
    if (idle.intencoes.length !== sentBefore || idle.armado !== null) problem(`sem peça escolhida, os botões agiram: ${JSON.stringify([idle.intencoes.length - sentBefore, idle.armado])}`);
    if (idle.registro.filter((l) => l === 'Antes, clique na peça no tabuleiro para escolhê-la.').length !== 1) problem(`sem peça escolhida, o registro diz ${JSON.stringify(idle.registro)}`);
    // fora da luta, a Iniciativa vem antes da fita
    if ((await panels(page)) !== 'mesa-iniciativa-painel,mesa-fita-painel') problem(`fora da luta, os painéis: ${await panels(page)}`);
    if (await choose(page, 1)) {
      if ((await seen()) !== 8) problem(`com uma peça escolhida, aparecem ${await seen()} dos 8 botões dela`);
      await press(page, 'mesa-acao-iniciativa');
      if ((await ev(page, 'document.activeElement.id')) !== 'mesa-iniciativa-titulo') problem('“Dar a Iniciativa” não leva à lista da Iniciativa');
      await away(page);
    }
    const s = await ev(page, STATE);
    if (s.pecas.length !== 3) problem(`depois do passo 4, ${s.pecas.length} peças`);
    return `hash ${s.hash}`;
  }

  if (viewer === 'passo 14') {
    const page = await openStep(13);
    if (!page) return '';
    const fix = STEPS[14].intencao.rolagens;
    await step(page, 14, async () => {
      await ev(page, `(() => {
        for (const r of ${JSON.stringify(fix)}) {
          document.querySelector('#mesa-iniciativa-lista [data-peca="' + r.peca + '"] [data-k="iniciativa"]').value = String(r.iniciativa);
          document.querySelector('#mesa-iniciativa-lista [data-peca="' + r.peca + '"] [data-k="d6"]').value = String(r.d6);
        }
        return true;
      })()`);
      await focusField(page, "document.getElementById('mesa-iniciativa')");
      await press(page, 'mesa-iniciativa');
    });
    const s = await ev(page, STATE);
    if (s.pecas.some((p) => !p.naLuta)) problem('depois da Iniciativa, uma peça segue fora da luta');
    // a luta começou: a fita passa para cima, e o foco não sai do botão
    const now = [await panels(page), await ev(page, 'document.activeElement?.id')];
    if (now.join() !== 'mesa-fita-painel,mesa-iniciativa-painel,mesa-iniciativa') problem(`começada a luta, os painéis e o foco: ${now}`);
    const ini = await ev(page, "document.getElementById('mesa-iniciativa-lista').textContent");
    if (ini !== 'Todas as peças já estão na luta.') problem(`a lista da Iniciativa depois da entrada: ${JSON.stringify(ini)}`);
    return `hash ${s.hash}`;
  }

  if (viewer === 'declarar') {
    const page = await openStep(14, { clock: true });
    if (!page) return '';
    const text = (id) => ev(page, `document.getElementById(${JSON.stringify(id)}).textContent`);
    const hidden = (id) => ev(page, `document.getElementById(${JSON.stringify(id)}).hidden`);
    const sent = async () => (await ev(page, STATE)).intencoes.map((t) => JSON.parse(t));
    const last = async () => (await ev(page, STATE)).registro.at(-1);
    const free = () => ev(page, "[...document.querySelectorAll('#mesa-livres button')].map((b) => Number(b.dataset.peca))");
    const pick = (n) => ev(page, `document.querySelector('#mesa-livres button[data-peca="${n}"]').click()`);
    const set = (id, v) => ev(page, `(() => { const e = document.getElementById(${JSON.stringify(id)}); if (e.type === 'checkbox') e.checked = ${JSON.stringify(v)}; else e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    // as células tracejadas: o Tick de cada uma, na linha da peça
    const planned = () => ev(page, "[...document.querySelectorAll('#mesa-fita .fita-previa')].map((c) => [Number(c.dataset.p), Number(c.dataset.t), c.getAttribute('aria-label').endsWith(', prévia')])");
    const says = async (id, want, why) => { const t = await text(id); if (t !== want) problem(`${why}: ${JSON.stringify(t)}, e era ${JSON.stringify(want)}`); };
    const spoken = async (want, why) => { if (!(await until(page, `document.getElementById('mesa-acao-previa').textContent === ${JSON.stringify(want)}`, 3000))) problem(`${why}: ${JSON.stringify(await text('mesa-acao-previa'))}, e era ${JSON.stringify(want)}`); };
    // o botão com o foco, como quem aperta Enter nele
    const enter = async (id) => { await focusField(page, `document.getElementById(${JSON.stringify(id)})`); await press(page, id); await settle(page); };
    const active = () => ev(page, 'document.activeElement?.id');
    const go = async (id) => { await press(page, id); await settle(page); };
    const sword = await ev(page, "[...document.querySelectorAll('#mesa-acao-qual option')].find((o) => o.textContent === 'Espada Longa (P 2, G 1, R 3)')?.value");
    if (sword === undefined) { problem('a Espada Longa não está na lista das armas do livro'); return ''; }

    if ((await free()).join() !== '1,3') problem(`livres no Tick 1: ${await free()}`);
    if (!(await hidden('mesa-acao-declarar')) || !(await hidden('mesa-acao-desistir'))) problem('sem peça escolhida, o painel oferece ação');
    // escolher não refaz a lista: o mesmo botão continua lá, com o foco
    await focusField(page, "document.querySelector('#mesa-livres button[data-peca=\"1\"]')");
    await ev(page, '(() => { const b = document.activeElement; b.__p2 = true; b.click(); })()');
    if ((await ev(page, STATE)).escolhida !== 1) problem('o nome na lista não escolheu a peça');
    if (!(await ev(page, 'document.activeElement?.__p2 === true'))) problem('escolher pela lista a refez, ou perdeu o foco');
    if (!(await text('mesa-acao-peca')).endsWith(' está livre neste Tick.')) problem(`a peça livre: ${await text('mesa-acao-peca')}`);
    if (!(await ev(page, "document.getElementById('mesa-acao-mandar').disabled"))) problem('sem ação escolhida, dá para declarar');
    if (!(await hidden('mesa-acao-desistir'))) problem('a peça livre pode desistir de uma ação que não tem');

    // a prévia que esperava a vez não fala depois de a escolha sair
    await set('mesa-acao-qual', sword);
    await set('mesa-acao-qual', '');
    await sleep(600);
    if (await text('mesa-acao-previa')) problem(`a prévia velha falou: ${await text('mesa-acao-previa')}`);
    // a prévia: a frase e a fita, e nada sai
    await set('mesa-acao-qual', sword);
    if (await text('mesa-acao-previa')) problem('a prévia foi dita na mesma hora');
    if ((await planned()).length !== 6) problem('a fita esperou a fala');
    await spoken('Se declarar: golpe no Tick 3, livre no Tick 7.', 'a prévia');
    // o tracejado se vê sobre cada fundo, nos três temas
    const thin = await ev(page, `(() => {
      const root = document.documentElement; const was = root.dataset.theme; const bad = [];
      const lum = (c) => { const [r, g, b] = c.match(/[\\d.]+/g).map(Number).map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
      for (const t of ['classico', 'escuro', 'legivel']) {
        root.dataset.theme = t;
        const s = getComputedStyle(document.querySelector('#mesa-fita .fita-golpe.fita-previa'));
        const [a, b] = [lum(s.borderTopColor), lum(s.backgroundColor)].sort((x, y) => y - x);
        const k = (a + 0.05) / (b + 0.05);
        if (!(k >= 3) || s.borderTopStyle !== 'dashed') bad.push([t, k, s.borderTopStyle]);
      }
      if (was === undefined) delete root.dataset.theme; else root.dataset.theme = was;
      return bad;
    })()`);
    if (thin.length) problem(`o tracejado do Golpe não se vê: ${JSON.stringify(thin)}`);
    const cells = await planned();
    if (cells.map((c) => c[1]).join() !== '1,2,3,4,5,6' || new Set(cells.map((c) => c[0])).size !== 1 || !cells.every((c) => c[2])) problem(`a linha prevista na fita: ${JSON.stringify(cells)}`);
    await set('mesa-acao-rajada', 9);
    if (!(await ev(page, "document.getElementById('mesa-acao-mandar').disabled")) || (await planned()).length || !(await until(page, "!!document.getElementById('mesa-acao-previa').textContent && !document.getElementById('mesa-acao-previa').textContent.startsWith('Se declarar')", 3000))) problem(`a Rajada acima do teto: ${await text('mesa-acao-previa')}`);
    await set('mesa-acao-rajada', 1);
    // cada peça tem o seu formulário: o da 3 vem vazio, e o da 1 volta como estava
    await pick(3);
    if ((await ev(page, "document.getElementById('mesa-acao-qual').value")) || (await planned()).length) problem('a peça 3 herdou a ação da peça 1');
    await pick(1);
    if ((await planned()).length !== 6) problem('a peça 1 perdeu a ação do formulário');
    if ((await sent()).length) problem('mexer no formulário mandou intenção');
    await enter('mesa-acao-mandar');
    if ((await active()) !== 'mesa-acao-peca') problem(`depois de declarar, o foco está em ${await active()}`);
    // um segundo Enter não desfaz o que se acabou de declarar
    const declared = (await sent()).length;
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, ...(type === 'keyDown' ? { text: '\r' } : {}) });
    await settle(page);
    if ((await sent()).length !== declared) problem(`um Enter depois de declarar mandou ${JSON.stringify((await sent()).slice(declared))}`);
    const flags = { investida: false, saltando: false, guarda_outra_mao: false, dupla: false, distancia: false, recarga: false };
    const same = async (want, why) => { const got = (await sent()).at(-1); if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${why}: ${JSON.stringify(got)}`); };
    await same({ v: 1, tipo: 'declarar', peca: 1, acao: { regua: [2, 1, 3], tipo: 'ataque', ...flags } }, 'a declaração da arma');
    if ((await last()) !== 'Ana declarou um ataque com Espada Longa: Preparo 2, Golpe 1, Recuperação 3.') problem(`a linha da declaração: ${await last()}`);
    if ((await planned()).length || !(await hidden('mesa-acao-declarar')) || (await hidden('mesa-acao-desistir'))) problem('depois de declarar, o painel não mudou');
    if (!(await text('mesa-acao-peca')).endsWith(' está no Preparo de um ataque: golpe no Tick 3, livre no Tick 7.')) problem(`a peça em Preparo: ${await text('mesa-acao-peca')}`);

    // a régua digitada, na outra peça
    await pick(3);
    await set('mesa-acao-qual', 'outra');
    await sleep(600);
    if (await text('mesa-acao-previa')) problem(`a régua ainda por digitar já reclama: ${await text('mesa-acao-previa')}`);
    if (!(await hidden('mesa-acao-rajada-linha')) || (await hidden('mesa-acao-digitada'))) problem('o ataque digitado não mostra a régua, ou mostra a Rajada');
    await set('mesa-acao-preparo', 2);
    await set('mesa-acao-recuperacao', 2);
    await set('mesa-acao-distancia', true);
    await set('mesa-acao-investida', true);
    if (!(await ev(page, "document.getElementById('mesa-acao-mandar').disabled"))) problem('a Investida a distância passou');
    await set('mesa-acao-investida', false);
    await go('mesa-acao-mandar');
    await same({ v: 1, tipo: 'declarar', peca: 3, acao: { regua: [2, 1, 2], tipo: 'ataque', ...flags, distancia: true } }, 'a declaração digitada');
    await says('mesa-livres', 'Ninguém está livre neste Tick.', 'a lista vazia');

    // o Tick passa; a 1 desiste, e a arma dela continua no formulário
    await go('mesa-tick');
    if ((await free()).join() !== '2') problem(`livres no Tick 2: ${await free()}`);
    // o foco no painel rolou a página até ele
    await show(page);
    await choose(page, 1);
    await enter('mesa-acao-desistir');
    if ((await active()) !== 'mesa-acao-qual') problem(`depois de desistir, o foco está em ${await active()}`);
    await same({ v: 1, tipo: 'desistir', peca: 1 }, 'desistir');
    if ((await last()) !== 'Ana desistiu da ação.') problem(`a linha de desistir: ${await last()}`);
    if ((await ev(page, "document.getElementById('mesa-acao-qual').value")) !== sword) problem('a peça perdeu a arma do formulário');
    await spoken('Quem desistiu não ataca no mesmo Tick.', 'o ataque depois de desistir');
    await set('mesa-acao-qual', 'corrida');
    await go('mesa-acao-mandar');
    if ((await sent()).at(-1).acao?.tipo !== 'corrida' || (await last()) !== 'Ana declarou a Corrida.') problem(`a Corrida: ${await last()}`);
    // desfazer a devolve livre, e o Tick se fecha com gente livre
    await go('mesa-desfazer');
    if ((await free()).join() !== '1,2') problem(`livres depois de desfazer: ${await free()}`);
    const tick = (await ev(page, STATE)).tick;
    await go('mesa-tick');
    const s = await ev(page, STATE);
    if (s.tick !== tick + 1) problem('com gente livre, o Tick não se fechou');
    if (s.hash !== s.hashRefeito || s.foraDePasso) problem('o estado da tela não é o do servidor');
    await checkFitaStays({ page, box: 'mesa-fita', redraw: () => go('mesa-tick'), problem });
    return `${(await sent()).length} gestos`;
  }

  if (viewer === 'passos 51 a 59') {
    const page = await openStep(50, { clock: true });
    if (!page) return '';
    const set = (id, v) => ev(page, `(() => { const e = document.getElementById(${JSON.stringify(id)}); e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    // a peça escolhida pela lista de quem está livre
    const pick = (n) => ev(page, `document.querySelector('#mesa-livres button[data-peca="${n}"]').click()`);
    for (const n of [51, 52, 53]) {
      const { peca, acao } = STEPS[n].intencao;
      await step(page, n, async () => {
        await pick(peca);
        await set('mesa-acao-qual', 'outra');
        for (const [k, id] of ['preparo', 'golpes', 'recuperacao'].entries()) await set(`mesa-acao-${id}`, acao.regua[k]);
        await press(page, 'mesa-acao-mandar');
      });
    }
    await step(page, 54, async () => { if (await choose(page, STEPS[54].intencao.peca)) await press(page, 'mesa-acao-desistir'); });
    await step(page, 55, () => press(page, 'mesa-tick'));
    await viaText(page, 56);
    await step(page, 57, () => press(page, 'mesa-tick'));
    // a ação fora de hora ainda não tem botão
    await viaText(page, 58);
    const s = await step(page, 59, () => press(page, 'mesa-tick'));
    if (await choose(page, STEPS[58].intencao.peca)) {
      const says = await ev(page, "document.getElementById('mesa-acao-peca').textContent");
      // falta 1 Tick de Recuperação, e a dívida empurra o fim
      const free = s.tick + 1 + STEPS[58].intencao.ticks;
      if (!says.endsWith(` está na Recuperação: livre no Tick ${free}.`)) problem(`a peça que deve Ticks, no Tick ${s.tick}: ${JSON.stringify(says)}`);
    }
    return `hash ${s?.hash}`;
  }

  if (viewer === 'passos 16 a 19') {
    const page = await openStep(15, { clock: true });
    if (!page) return '';
    await viaText(page, 16);
    // o Tick animado pelo evento: as peças saem de onde estavam e param nas posições do `tick`
    const before = await ev(page, STATE);
    const moves = STEPS[17].resposta.eventos[0].posicoes;
    // As leituras da animação saem de dentro da página, uma por quadro desenhado (um `requestAnimationFrame` que lê o estado):
    // a animação do Tick dura uns 250 ms (o piso de `step_anim`), e as leituras pelo protocolo, com cada ida e volta de dezenas de ms sob carga, às
    // vezes só pegavam o quadro de partida (a falha `[[700,200],[700,200]]` do CI). O gravador começa antes do clique e
    // para quando a animação, já vista, termina (ou em 1200 quadros, para nunca ficar rodando).
    await ev(page, `(() => {
      window.__quadrosTick = []; window.__quadrosPara = false; let viu = false;
      const ler = () => {
        const s = JSON.parse(window.centelhaMesa.estado());
        window.__quadrosTick.push({ animando: s.animando, tela: Object.fromEntries(s.pecas.map((p) => [p.id, p.tela])) });
        viu = viu || s.animando;
        if (!window.__quadrosPara && (!viu || s.animando) && window.__quadrosTick.length < 1200) requestAnimationFrame(ler);
      };
      requestAnimationFrame(ler);
      return true;
    })()`);
    await step(page, 17, () => press(page, 'mesa-tick'));
    const seen = await ev(page, '(() => { window.__quadrosPara = true; return window.__quadrosTick; })()');
    if (!seen.some((x) => x.animando)) problem('passo 17: as peças não andaram na tela');
    const mid = seen.filter((x) => x.animando).map((x) => x.tela[3]);
    const from = before.pecas.find((p) => p.id === 3).tela;
    const to = moves.find((m) => m.peca === 3).pos;
    if (!mid.some((t) => Math.hypot(t[0] - from[0], t[1] - from[1]) > 2 && Math.hypot(t[0] - to[0], t[1] - to[1]) > 2)) problem(`passo 17: a peça 3 não passou pelo meio do caminho (${JSON.stringify(mid)})`);
    const after = await ev(page, STATE);
    for (const m of moves) {
      const p = after.pecas.find((q) => q.id === m.peca);
      if (Math.abs(p.tela[0] - m.pos[0]) > 1 || Math.abs(p.tela[1] - m.pos[1]) > 1) problem(`passo 17: a peça ${m.peca} parou em ${p.tela}, e o evento a põe em ${m.pos}`);
    }
    if (after.tick !== 2) problem(`depois do Tick, o relógio está no Tick ${after.tick}`);
    if ((await ev(page, "document.getElementById('mesa-tick-n').textContent")) !== '2') problem('o número do Tick na barra não mudou');
    if (after.desfazivel !== 10) problem(`o Desfazer desfaria o ${after.desfazivel}, e não o 10`);
    const undoText = await ev(page, "document.getElementById('mesa-desfazer-previa').textContent");
    if (undoText !== after.previaDesfazer || undoText !== 'Desfaz o Tick 1.') problem(`a prévia do Desfazer antes do passo 18: ${JSON.stringify(undoText)}`);
    await step(page, 18, () => press(page, 'mesa-desfazer'));
    const undone = await ev(page, STATE);
    if (undone.tick !== 1) problem(`depois de desfazer, o relógio está no Tick ${undone.tick}`);
    await step(page, 19, () => press(page, 'mesa-tick'));
    return `${seen.filter((x) => x.animando).length} leituras da animação`;
  }

  if (viewer === 'passos 22 a 31') {
    const page = await openStep(21);
    if (!page) return '';
    const mark = (on) => ev(page, `(() => { document.getElementById('mesa-marca').checked = ${on}; return true; })()`);
    if (!(await choose(page, 3))) return '';
    await step(page, 22, async () => { await mark(true); await press(page, 'mesa-esconder'); });
    if ((await ev(page, STATE)).pecas.find((p) => p.id === 3)?.escondida !== true) problem('passo 22: a peça 3 não aparece escondida');
    await step(page, 23, async () => { await mark(false); await press(page, 'mesa-esconder'); });
    await step(page, 24, () => press(page, 'mesa-mostrar'));
    await step(page, 25, async () => { await mark(false); await press(page, 'mesa-esconder'); });
    if (!(await choose(page, 1))) return '';
    await step(page, 27, async () => { await mark(true); await press(page, 'mesa-esconder'); });
    await step(page, 28, () => press(page, 'mesa-mostrar'));
    await viaText(page, 29);
    await viaText(page, 30);
    if ((await ev(page, STATE)).desfazivel !== 17) problem('passo 30: o Desfazer não desfaria o 17');
    if (!(await choose(page, 4))) return '';
    await step(page, 31, () => press(page, 'mesa-mostrar'));
    await away(page);
    return `hash ${(await ev(page, STATE)).hash}`;
  }

  if (viewer === 'passos 77 e 78') {
    const page = await openStep(76);
    if (!page) return '';
    const before = await ev(page, STATE);
    await step(page, 77, () => ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[77].intencao))})`));
    const placed = await ev(page, STATE);
    if (!placed.pecas.find((p) => p.id === 9)?.escondida) problem('passo 77: a peça 9 não aparece escondida');
    const want = 'Desfaz: a peça 9 sai do mapa.';
    if (placed.previaDesfazer !== want) problem(`a prévia do Desfazer depois do passo 77: ${JSON.stringify(placed.previaDesfazer)}`);
    await step(page, 78, () => press(page, 'mesa-desfazer'));
    const s = await ev(page, STATE);
    if (s.pecas.some((p) => p.id === 9)) problem('passo 78: a peça 9 ainda está no mapa');
    if (s.registro.at(-1) !== 'Desfeito: a peça 9 saiu do mapa.') problem(`passo 78: o registro diz ${JSON.stringify(s.registro.slice(-2))}`);
    if (s.desfazivel !== before.desfazivel) problem(`passo 78: o Desfazer desfaria o ${s.desfazivel}, e não o ${before.desfazivel}`);
    return `hash ${s.hash}`;
  }

  if (viewer === 'passos 32 a 39') {
    const page = await openStep(31);
    if (!page) return '';
    const intents = (on) => ev(page, `(() => { document.getElementById('mesa-aliar-intencoes').checked = ${on}; return true; })()`);
    if (!(await choose(page, 4))) return '';
    await step(page, 32, async () => { await intents(true); await press(page, 'mesa-aliar'); });
    let s = await ev(page, STATE);
    if (s.pecas.find((p) => p.id === 4)?.aliada !== 'com intenções') problem('passo 32: a peça 4 não aparece aliada com as intenções');
    if (!(await ev(page, "document.getElementById('mesa-escolhida').textContent")).includes('aliada, com as intenções')) problem('passo 32: o texto da escolhida não diz que a peça é aliada');
    await step(page, 33, async () => { await intents(true); await press(page, 'mesa-aliar'); });
    await step(page, 34, async () => { await intents(false); await press(page, 'mesa-aliar'); });
    if (!(await choose(page, 1))) return '';
    await step(page, 36, async () => { await intents(true); await press(page, 'mesa-aliar'); });
    if (!(await choose(page, 4))) return '';
    await step(page, 37, async () => { await ev(page, "(() => { document.getElementById('mesa-marca').checked = false; return true; })()"); await press(page, 'mesa-esconder'); });
    await step(page, 38, () => press(page, 'mesa-desaliar'));
    s = await ev(page, STATE);
    if (s.pecas.find((p) => p.id === 4)?.aliada !== null) problem('passo 38: a peça 4 segue aliada');
    await step(page, 39, () => press(page, 'mesa-desaliar'));
    await away(page);
    return `hash ${(await ev(page, STATE)).hash}`;
  }

  if (viewer === 'revelar') {
    const page = await openStep(0);
    if (!page) return '';
    await press(page, 'mesa-revelar');
    let s = await ev(page, STATE);
    if (s.armado !== 'revelar') problem(`o botão Revelar armou ${JSON.stringify(s.armado)}`);
    if ((await ev(page, "document.getElementById('mesa-revelar').getAttribute('aria-pressed')")) !== 'true') problem('o botão Revelar armado não aparece apertado');
    const at = await point(page, 'muro(2)');
    if (!at) { problem('o muro 2 está fora da tela'); return ''; }
    await tap(page, at);
    await settle(page);
    s = await ev(page, STATE);
    const sent = s.intencoes.at(-1);
    if (sent !== '{"v":1,"tipo":"porta","peca":null,"muro":2,"acao":"revelar"}') problem(`o clique com Revelar armado mandou ${sent}`);
    const reply = JSON.parse(s.respostas.at(-1) ?? '{}');
    if (reply.eventos?.[0]?.tipo !== 'porta' || reply.eventos[0].revelou !== true) problem(`a resposta do revelar: ${JSON.stringify(reply)}`);
    if (!s.portas.find((d) => d.muro === 2)?.revelada) problem(`a porta 2 não aparece revelada: ${JSON.stringify(s.portas)}`);
    if (s.armado !== null) problem('o Revelar segue armado depois do clique');
    if (s.hash !== reply.hash || s.foraDePasso) problem('depois do revelar, a tela e o servidor de mentira têm estados diferentes');
    await away(page);
    return `hash ${s.hash}`;
  }

  if (viewer === 'tirar e reposicionar') {
    const page = await openStep(4);
    if (!page) return '';
    if (!(await choose(page, 3))) return '';
    const sendAt = async ([x, y], wantOk) => {
      await press(page, 'mesa-reposicionar');
      if ((await ev(page, STATE)).armado !== 'reposicionar') problem('o botão Reposicionar não armou o clique');
      const at = await point(page, `tela(${x}, ${y})`);
      if (!at) { problem(`o ponto (${x}, ${y}) está fora da tela`); return null; }
      const h = await hover(page, at);
      if (h.previa?.ok !== wantOk) problem(`a prévia de reposicionar em (${x}, ${y}): ${JSON.stringify(h.previa)}`);
      const before = await ev(page, STATE);
      await tap(page, at);
      await settle(page);
      const s = await ev(page, STATE);
      if (s.intencoes.length !== before.intencoes.length + 1) problem(`reposicionar em (${x}, ${y}) mandou ${s.intencoes.length - before.intencoes.length} intenções`);
      return { before, s };
    };
    // reposicionar: o destino, o evento e a peça no lugar
    // o meio do quadrado de 10 cm: um pixel vale vários centímetros, e o tamanho do tabuleiro muda com a barra
    let r = await sendAt([700, 300], true);
    if (!r) return '';
    let { s } = r;
    if (s.intencoes.at(-1) !== '{"v":1,"tipo":"reposicionar","peca":3,"destino":[700,300]}') problem(`o clique com Reposicionar armado mandou ${s.intencoes.at(-1)}`);
    let reply = JSON.parse(s.respostas.at(-1));
    const seq = r.before.seq + 1;
    if (JSON.stringify(reply.eventos) !== `[{"v":1,"seq":${seq},"tipo":"reposicionada","peca":3,"destino":[700,300]}]`) problem(`a resposta do reposicionar: ${JSON.stringify(reply)}`);
    if (s.hash !== reply.hash || s.hashRefeito !== reply.hash || s.foraDePasso) problem(`depois do reposicionar: o hash da tela ${s.hash}, o do replay ${s.hashRefeito}, o da resposta ${reply.hash}`);
    const p3 = s.pecas.find((p) => p.id === 3);
    if (JSON.stringify(p3?.pos) !== '[700,300]' || Math.abs(p3.tela[0] - 700) > 1 || Math.abs(p3.tela[1] - 300) > 1) problem(`a peça 3 reposicionada está em ${p3?.pos} (desenhada em ${p3?.tela})`);
    if (s.registro.at(-1) !== 'A peça 3 mudou de lugar.') problem(`o registro depois do reposicionar: ${JSON.stringify(s.registro.at(-1))}`);
    if (s.armado !== null) problem('o Reposicionar segue armado depois do clique');
    // o lugar da peça 1: o motor recusa, e nada muda
    const one = s.pecas.find((p) => p.id === 1).pos;
    r = await sendAt(one, false);
    if (!r) return '';
    ({ s } = r);
    reply = JSON.parse(s.respostas.at(-1));
    if (reply.recusa !== 'lugar_ocupado') problem(`reposicionar sobre a peça 1: ${JSON.stringify(reply)}`);
    if (s.registro.at(-1) !== `Recusado: ${reply.frase}.`) problem(`o registro depois da recusa: ${JSON.stringify(s.registro.at(-1))}`);
    if (s.hash !== r.before.hash) problem('a recusa do reposicionar mudou o estado');
    const still = s.pecas.find((p) => p.id === 3);
    if (JSON.stringify(still.pos) !== '[700,300]' || Math.abs(still.tela[0] - 700) > 1) problem(`depois da recusa, a peça 3 está em ${still.pos} (desenhada em ${still.tela})`);
    // tirar
    if (s.escolhida !== 3 && !(await choose(page, 3))) return '';
    const before = await ev(page, STATE);
    await press(page, 'mesa-tirar');
    await settle(page);
    s = await ev(page, STATE);
    if (s.intencoes.at(-1) !== '{"v":1,"tipo":"tirar","peca":3}' || s.intencoes.length !== before.intencoes.length + 1) problem(`o botão Tirar mandou ${s.intencoes.slice(before.intencoes.length)}`);
    reply = JSON.parse(s.respostas.at(-1));
    if (JSON.stringify(reply.eventos) !== `[{"v":1,"seq":${before.seq + 1},"tipo":"retirada","peca":3}]`) problem(`a resposta do tirar: ${JSON.stringify(reply)}`);
    if (s.hash !== reply.hash || s.hashRefeito !== reply.hash || s.foraDePasso) problem(`depois do tirar: o hash da tela ${s.hash}, o do replay ${s.hashRefeito}, o da resposta ${reply.hash}`);
    if (s.pecas.some((p) => p.id === 3) || s.pecas.length !== before.pecas.length - 1) problem(`a peça 3 tirada segue na cena: ${JSON.stringify(s.pecas.map((p) => p.id))}`);
    if (s.registro.at(-1) !== 'A peça 3 saiu do mapa.') problem(`o registro depois do tirar: ${JSON.stringify(s.registro.at(-1))}`);
    const undo = await ev(page, "document.getElementById('mesa-desfazer-previa').textContent");
    if (undo !== 'Desfaz: a peça 3 saiu do mapa.' || undo !== s.previaDesfazer) problem(`a prévia do Desfazer depois do tirar: ${JSON.stringify(undo)}`);
    await away(page);
    return `hash ${s.hash}`;
  }

  if (viewer === 'régua') {
    const page = await openStep(4);
    if (!page) return '';
    await checkGauge({ page, kit: gestures, problem });
    return 'o golpe e as três áreas, só na tela';
  }

  if (viewer === 'mover') {
    const page = await openStep(4);
    if (!page) return '';
    if (!(await choose(page, 3))) return '';
    const go = async ([x, y]) => {
      const at = await point(page, `tela(${x}, ${y})`);
      if (!at) { problem(`o ponto (${x}, ${y}) está fora da tela`); return null; }
      await hover(page, at);
      await until(page, `(() => { const s = ${STATE}; return !!s.previa && !!s.rota; })()`, 3000);
      return at;
    };
    // andar: a prévia passa, o evento `moveu` chega, e a peça anda até o fim da rota
    const at = await go([800, 300]);
    if (!at) return '';
    let s = await ev(page, STATE);
    if (!s.previa?.ok || !s.previa.texto.startsWith('Anda ')) problem(`a prévia para (800, 300): ${JSON.stringify(s.previa)}`);
    const ruler = await ev(page, "(() => { const r = document.getElementById('mesa-regua'); return r.hidden ? null : r.dataset.nome; })()");
    if (ruler !== s.previa?.texto) problem(`a régua na tela diz ${JSON.stringify(ruler)}, e a prévia ${JSON.stringify(s.previa?.texto)}`);
    const end = s.rota?.at(-1);
    const sent0 = s.intencoes.length;
    // o clique no chão e, logo que a resposta chega e a peça começa a andar, outro clique no chão: barrado, com a
    // linha no registro, e a peça segue o caminho do evento. Os dois cliques saem de dentro da página, para o
    // segundo cair na animação mesmo num navegador lento.
    const busy = await point(page, 'tela(600, 400)');
    if (!busy) { problem('o ponto (600, 400) está fora da tela'); return ''; }
    await hover(page, at);
    const fired = await ev(page, `new Promise((ok) => {
      const c = document.getElementById('mesa-tela');
      const fire = (x, y, type) => c.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y, button: 0, buttons: type === 'pointerdown' ? 1 : 0, pointerId: 7, isPrimary: true, bubbles: true }));
      fire(${at.x}, ${at.y}, 'pointerdown'); fire(${at.x}, ${at.y}, 'pointerup');
      setTimeout(() => {
        if (!JSON.parse(centelhaMesa.estado()).animando) return ok(false);
        fire(${busy.x}, ${busy.y}, 'pointerdown'); fire(${busy.x}, ${busy.y}, 'pointerup');
        ok(true);
      }, 0);
    })`);
    if (!fired) problem('a peça 3 não estava animando logo depois da resposta');
    else {
      const b = await ev(page, STATE);
      if (b.intencoes.length !== sent0 + 1) problem(`o clique durante a animação mandou ${b.intencoes.length - sent0 - 1} intenção(ões) a mais`);
      if (b.registro.at(-1) !== 'A mesa ainda está respondendo: espere um instante e faça de novo.') problem(`o clique durante a animação: o registro termina em ${JSON.stringify(b.registro.at(-1))}`);
    }
    if (!(await settle(page))) problem('a peça não parou de andar');
    s = await ev(page, STATE);
    const sent = JSON.parse(s.intencoes[sent0] ?? 'null');
    if (sent?.tipo !== 'mover' || sent.peca !== 3 || JSON.stringify(sent.visto) !== '[700,200]') problem(`o clique no chão mandou ${JSON.stringify(sent)}`);
    const reply = JSON.parse(s.respostas.at(-1));
    if (reply.eventos?.[0]?.tipo !== 'movida') problem(`a resposta do mover: ${JSON.stringify(reply)}`);
    const p3 = s.pecas.find((p) => p.id === 3);
    if (JSON.stringify(p3.pos) !== JSON.stringify(end) || Math.abs(p3.tela[0] - end[0]) > 1 || Math.abs(p3.tela[1] - end[1]) > 1) problem(`a peça 3 andou para ${p3.pos} (desenhada em ${p3.tela}); a rota acabava em ${end}`);
    if (s.hash !== reply.hash || s.foraDePasso) problem('depois do mover, a tela e o servidor de mentira têm estados diferentes');
    // rente ao muro, onde ela não cabe, o motor recusa: a frase no registro, e a peça volta
    const back = await go([515, 300]);
    if (!back) return '';
    s = await ev(page, STATE);
    if (s.previa?.ok !== false) problem(`a prévia para (515, 300) deveria recusar: ${JSON.stringify(s.previa)}`);
    const was = s.pecas.find((p) => p.id === 3);
    await tap(page, back);
    await settle(page);
    s = await ev(page, STATE);
    const refused = JSON.parse(s.respostas.at(-1));
    if (!refused.recusa) problem(`o lugar rente ao muro não foi recusado: ${JSON.stringify(refused)}`);
    else if (s.registro.at(-1) !== `Recusado: ${refused.frase}.`) problem(`o registro depois da recusa: ${JSON.stringify(s.registro.at(-1))}`);
    const now = s.pecas.find((p) => p.id === 3);
    if (JSON.stringify(now.pos) !== JSON.stringify(was.pos) || Math.abs(now.tela[0] - was.pos[0]) > 1 || Math.abs(now.tela[1] - was.pos[1]) > 1) problem(`depois da recusa a peça 3 ficou em ${now.tela}, e não voltou para ${was.pos}`);
    await away(page);
    return `recusa: ${refused.frase}`;
  }
  // ------------------------------------------------------------ o caminho por pontos
  if (viewer === 'caminho') {
    const page = await openStep(4);
    if (!page) return '';
    const passes = async () => (await ev(page, STATE)).passagens;
    // os números no chão: o texto, e se cada um está no lugar do ponto dele (3 px de folga)
    const marks = () => ev(page, `(() => { const s = JSON.parse(centelhaMesa.estado()); const b = document.getElementById('mesa-tela').getBoundingClientRect();
      return [...document.querySelectorAll('.grid-passagem')].filter((e) => !e.hidden).map((e, i) => { const r = e.getBoundingClientRect(); const at = JSON.parse(centelhaMesa.tela(...s.passagens[i])); return e.dataset.nome + (Math.hypot(r.x + r.width / 2 - b.x - at[0], r.y + r.height / 2 - b.y - at[1]) < 3 ? '' : ' fora do lugar'); }).join(); })()`);
    const label = () => ev(page, "document.getElementById('mesa-escolhida').textContent");
    const at = async (x, y) => (await point(page, `tela(${x}, ${y})`)) ?? (problem(`o ponto (${x}, ${y}) está fora da tela`), { x: 2, y: 2 });
    const near = (p, [x, y], far = 6) => !!p && Math.hypot(p[0] - x, p[1] - y) <= far;
    const hints = () => ev(page, `JSON.parse(centelhaMesa.estado()).registro.filter((l) => l === ${JSON.stringify(HOW)}).length`);
    if (!(await choose(page, 3))) return '';
    if ((await hints()) !== 1) problem(`a dica do caminho apareceu ${await hints()} vezes`);
    const free = (await ev(page, STATE)).intencoes.length;
    // com Shift, a prévia é a do ponto de passagem; sem, a do clique que fecha
    const first = await at(850, 200);
    for (const [shift, want] of [[8, true], [0, false]]) {
      const seen = (await hover(page, first, shift)).previa;
      if (!seen?.ok || seen.texto.startsWith('Ponto de passagem: até aqui, ') !== want) problem(`a prévia ${shift ? 'com' : 'sem'} Shift: ${JSON.stringify(seen)}`);
    }
    await tap(page, first, 8);
    await tap(page, await at(850, 420), 8);
    await tap(page, await at(600, 420), 8);
    let stops = await passes();
    if (stops.length !== 3 || !near(stops[0], [850, 200]) || !near(stops[1], [850, 420]) || !near(stops[2], [600, 420])) problem(`os pontos de passagem: ${JSON.stringify(stops)}`);
    if ((await marks()) !== '1,2,3' || !(await label()).endsWith('Caminho com 3 pontos de passagem.')) problem(`os pontos na tela: ${await marks()}; o painel diz ${JSON.stringify(await label())}`);
    // o lugar que não serve não entra, e o registro diz
    await tap(page, await at(500, 200), 8);
    let s = await ev(page, STATE);
    if (s.passagens.length !== 3 || s.registro.at(-1) !== 'A peça não chega a esse ponto: escolha outro.') problem(`o ponto no muro: ${JSON.stringify([s.passagens, s.registro.at(-1)])}`);
    // com o ponteiro fora do tabuleiro, o caminho escolhido continua à vista, até o último ponto
    await away(page);
    await frame(page);
    s = await ev(page, STATE);
    if (!near(s.rota?.at(-1), [600, 420])) problem(`com o ponteiro fora, o caminho desenhado é ${JSON.stringify(s.rota)}`);
    // Esc tira só o último ponto, e a peça segue escolhida
    await escape(page);
    s = await ev(page, STATE);
    if (s.passagens.length !== 2 || s.escolhida !== 3 || (await marks()) !== '1,2') problem(`Esc com três pontos: ${JSON.stringify([s.passagens, s.escolhida, await marks()])}`);
    if (s.intencoes.length !== free) problem('pôr um ponto de passagem mandou uma jogada');
    // antes de confirmar, a régua mostra o caminho inteiro
    const goal = await at(700, 420);
    s = await hover(page, goal);
    const [a, b] = s.passagens;
    const through = (route) => { const i = route?.findIndex((p) => near(p, a, 0)); const j = route?.findIndex((p) => near(p, b, 0)); return i > 0 && j > i && j < route.length - 1; };
    if (!through(s.rota) || !s.previa?.ok) problem(`a prévia não passa pelos pontos: ${JSON.stringify([s.rota, s.previa])}`);
    await tap(page, goal);
    if (!(await settle(page))) problem('a peça não parou');
    s = await ev(page, STATE);
    const sent = JSON.parse(s.intencoes.at(-1) ?? 'null');
    if (s.intencoes.length !== free + 1 || sent?.tipo !== 'mover' || !through(sent.rota) || !near(sent.rota.at(-1), [700, 420])) problem(`fechar o caminho mandou ${JSON.stringify(s.intencoes.slice(free))}`);
    if (JSON.stringify(s.pecas.find((p) => p.id === 3).pos) !== JSON.stringify(sent?.rota.at(-1))) problem(`a peça parou em ${s.pecas.find((p) => p.id === 3).pos}`);
    if (s.passagens.length || (await marks()) !== '' || s.escolhida !== 3) problem(`depois de andar, sobrou ${JSON.stringify(s.passagens)}`);
    // sem ponto nenhum, Esc solta a peça, e soltar com pontos os leva junto
    await away(page);
    await tap(page, await at(850, 420), 8);
    // armar Reposicionar apaga o caminho, e o painel deixa de contar os pontos
    if (!(await label()).endsWith('Caminho com 1 ponto de passagem.')) problem(`antes de Reposicionar, o painel diz ${JSON.stringify(await label())}`);
    await press(page, 'mesa-reposicionar');
    if ((await passes()).length || (await label()).includes('Caminho com')) problem(`com Reposicionar armado, o painel diz ${JSON.stringify(await label())}`);
    await press(page, 'mesa-reposicionar');
    await tap(page, await at(850, 420), 8);
    await press(page, 'mesa-soltar');
    s = await ev(page, STATE);
    if (s.passagens.length || s.escolhida !== null) problem(`Soltar com um ponto: ${JSON.stringify([s.passagens, s.escolhida])}`);
    await away(page);
    // pelo teclado: N escolhe, as setas levam o ponto, Shift e Enter põe, Enter fecha
    await ev(page, "document.getElementById('mesa-tela').focus({ preventScroll: true })");
    const key = async (k, code, modifiers = 0) => { for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: k, code: k.length === 1 ? 'KeyN' : k, windowsVirtualKeyCode: code, modifiers }); await frame(page); };
    for (let i = 0; i < 12 && (await ev(page, STATE)).escolhida !== 3; i += 1) await key('n', 78);
    const was = (await ev(page, STATE)).pecas.find((p) => p.id === 3);
    await key('ArrowRight', 39);
    await key('ArrowRight', 39);
    await key('Enter', 13, 8);
    await key('ArrowUp', 38, 8);
    s = await ev(page, STATE);
    // dois passos de 25 cm para a direita da câmera, e um de 1 m para o fundo
    if (s.escolhida !== 3 || s.passagens.length !== 1 || Math.abs(Math.hypot(s.passagens[0][0] - was.pos[0], s.passagens[0][1] - was.pos[1]) - 50) > 2) problem(`o ponto pelo teclado: ${JSON.stringify([was.pos, s.escolhida, s.passagens])}`);
    const n = s.intencoes.length;
    await key('Enter', 13);
    await settle(page);
    s = await ev(page, STATE);
    const typed = JSON.parse(s.intencoes[n] ?? 'null');
    const [from, to] = [typed?.rota?.[1], typed?.rota?.at(-1)];
    if (s.intencoes.length !== n + 1 || typed?.tipo !== 'mover' || Math.abs(Math.hypot(to[0] - from[0], to[1] - from[1]) - 100) > 2) problem(`fechar pelo teclado mandou ${JSON.stringify(s.intencoes.slice(n))}`);
    if ((await hints()) !== 1) problem(`no fim, a dica do caminho está ${await hints()} vezes no registro`);
    return `${sent?.rota.length} pontos na jogada`;
  }
  // ------------------------------------------------------------ os gestos inteiros, como os usa quem conduz a página publicada
  if (viewer === 'traçar' || viewer === 'traçar na luta') {
    const fights = viewer === 'traçar na luta';
    const page = await openStep(fights ? 14 : 4);
    if (!page) return '';
    const s = await ev(page, STATE);
    const piece = fights ? 1 : 3;
    const card = s.pecas.find((p) => p.id !== piece).id;
    // outra peça se vira: a mesa muda, e a escolhida fica onde está
    const disturb = async () => {
      await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify({ v: 1, tipo: 'virar', peca: card, direcao: [0, -1] }))})`);
      await settle(page);
      return 1;
    };
    const spots = fights ? { stops: [[150, 380], [150, 200], [250, 150]], other: [80, 280] } : { stops: [[850, 200], [850, 420], [600, 420]], other: [930, 320] };
    const done = await checkTrace({ page, kit: gestures, pre: 'mesa', piece, card, ...spots, wall: [500, 200], sent: async () => (await ev(page, STATE)).intencoes.map((t) => JSON.parse(t)), disturb, told: async () => (await ev(page, STATE)).registro.at(-1), kind: fights ? 'ordem' : 'mover', problem });
    const does = async (i) => { await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify({ v: 1, ...i }))})`); await settle(page); return 1; };
    const isOpen = async () => (await ev(page, STATE)).portas.find((d) => d.muro === 1).aberta;
    if (!(await isOpen())) await does({ tipo: 'porta', peca: null, muro: 1, acao: 'abrir' });
    const shut = async () => { const n = await does({ tipo: 'porta', peca: null, muro: 1, acao: 'fechar' }); if (await isOpen()) problem('a porta não se fechou, e a prova não vale'); return n; };
    const moves = () => does({ tipo: 'reposicionar', peca: piece, destino: fights ? [80, 480] : [700, 300] });
    await checkPull({
      page, kit: gestures, pre: 'mesa', piece, stops: spots.stops.slice(0, 2), other: spots.other, problem,
      sent: async () => (await ev(page, STATE)).intencoes,
      shakes: [{ why: 'a porta que se fecha', act: shut, keeps: true }, { why: 'a escolhida que sai do lugar', act: moves, keeps: false }],
    });
    return done;
  }
  if (viewer === 'refazer') {
    const page = await openStep(16);
    if (!page) return '';
    const mestre = masterGestures({ problem });
    const board = (s) => JSON.stringify([s?.tick, s?.pecas, s?.portas]);
    const none = async (why) => {
      const got = await ev(page, "[document.getElementById('mesa-refazer').getAttribute('aria-disabled'), document.getElementById('mesa-refazer-previa').textContent]");
      const n = (await ev(page, STATE)).intencoes.length;
      await press(page, 'mesa-refazer');
      const sent = (await ev(page, STATE)).intencoes.length - n;
      if (JSON.stringify([...got, sent]) !== JSON.stringify(['true', 'Nada a refazer.', 0])) problem(`${why}, o Refazer: ${JSON.stringify([...got, sent])}`);
    };
    // desfaz e refaz pelo botão: a mesa volta ao que era, numa linha só, e nada mais fica por refazer
    const again = async (why, says) => {
      const was = await ev(page, STATE);
      const undone = await mestre.undo(page);
      if (!undone || board(undone.after) === board(was)) problem(`${why}: o Desfazer não mudou a mesa`);
      if ((await ev(page, "document.getElementById('mesa-refazer').getAttribute('aria-disabled')")) !== 'false') problem(`${why}: o Refazer continua desligado`);
      await focusField(page, "document.getElementById('mesa-refazer')");
      const back = await mestre.redo(page);
      if (!back) return;
      if (!says.test(back.preview)) problem(`${why}: a prévia do Refazer diz ${JSON.stringify(back.preview)}`);
      if (back.sent.length !== 1 || back.sent[0].tipo !== 'restaurar' || back.lines.length !== 1 || !back.lines[0].startsWith('Refeito')) problem(`${why}: ${JSON.stringify([back.sent, back.lines])}`);
      if (board(back.after) !== board(was)) problem(`${why}: a mesa refeita é ${board(back.after)}, e era ${board(was)}`);
      if ((await ev(page, 'document.activeElement?.id')) !== 'mesa-refazer') problem(`${why}: o foco saiu do Refazer`);
      await none(why);
    };
    await none('com nada desfeito');
    if (!(await mestre.closeTick(page))) return '';
    await again('o Tick', /^Refaz o Tick \d/);
    // a peça posta escondida volta com o esconder, e o quadro dela também
    const wolf = await mestre.place(page, { from: 'criatura', search: 'lobo', hidden: true }, [300, 700]);
    if (!wolf) return '';
    // o quadro dela: o nome, a origem e os números voltam com ela, e saem com o Desfazer
    const card = () => ev(page, "(() => { const e = document.getElementById('mesa-peca'); return e && !e.hidden ? e.innerText : ''; })()");
    const shown = async () => ((await choose(page, wolf.id)) ? card() : '');
    const first = await shown();
    if (!first.includes('Mordida')) problem(`o quadro da peça posta: ${JSON.stringify(first)}`);
    await again('a peça posta', /^Refaz: .*Lobo.* volta ao mapa\.$/);
    const now = await shown();
    if (now !== first) problem(`o quadro da peça refeita é ${JSON.stringify(now)}, e era ${JSON.stringify(first)}`);
    if (!(await ev(page, STATE)).pecas.find((p) => p.id === wolf.id)?.escondida) problem('a peça refeita não voltou escondida');
    // um acontecimento novo acaba com o que havia por refazer
    await mestre.undo(page);
    if (!(await mestre.door(page, 4, { master: true }))) problem('a janela não abriu');
    await none('depois de um acontecimento novo');
    return `${(await ev(page, STATE)).intencoes.length} intenções`;
  }

  if (viewer === 'porta destacada') {
    // as duas portas do corredor abertas, com uma folha na frente da outra
    const page = await openStep(30);
    if (!page) return '';
    return checkLitDoors({ page, kit: masterGestures({ problem, proof: true }), canvas: 'mesa-tela', a: 1, b: 2, clicked: async () => JSON.parse((await ev(page, STATE)).intencoes.at(-1) ?? 'null')?.muro, problem });
  }

  if (viewer === 'janela') {
    const page = await openStep(14);
    if (!page) return '';
    for (const i of [{ v: 1, tipo: 'porta', peca: null, muro: 4, acao: 'abrir' }, { v: 1, tipo: 'reposicionar', peca: 1, destino: [450, 850] }]) {
      await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(i))})`);
      await settle(page);
    }
    const sent = async () => (await ev(page, STATE)).intencoes.map((t) => JSON.parse(t));
    return checkWindow({ page, kit: masterGestures({ problem }), me: 1, wall: 4, sent, how: 'nível', name: 'mestre', problem });
  }

  if (viewer === 'golpear') {
    const page = await openStep(14);
    if (!page) return '';
    const acao = { regua: [1, 1, 3], tipo: 'ataque', investida: false, saltando: false, guarda_outra_mao: false, dupla: false, distancia: false, recarga: false };
    for (const i of [{ v: 1, tipo: 'porta', peca: null, muro: 1, acao: 'fechar' }, { v: 1, tipo: 'declarar', peca: 1, acao }, { v: 1, tipo: 'fechar_tick' }]) {
      await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(i))})`);
      await settle(page);
    }
    const sent = async () => (await ev(page, STATE)).intencoes.map((t) => JSON.parse(t));
    return checkStrike({ page, kit: masterGestures({ problem }), canvas: 'mesa-tela', me: 1, wall: 1, sent, title: 'Porta fechada', master: true, name: 'mestre', problem });
  }

  if (viewer === 'objetos') {
    const page = await openStep(0, { map: OBJECTS_MAP });
    if (!page) return '';
    return checkMasterObjects({ page, kit: masterGestures({ problem, proof: true }), problem });
  }

  if (viewer === 'apoios') {
    const page = await openStep(0, { map: HOLDS_MAP, events: holdsEvents(STEPS[2].intencao.corpo) });
    if (!page) return '';
    const seen = await checkHolds({ page, kit: gestures, heights: ['parede 1,7 m', 'parede 1,2 m', 'teto 3 m'], ids: [2, 3, 4, 1], screen: 'mestre', problem });
    const did = await checkMasterHolds({ page, kit: masterGestures({ problem, proof: true }), problem });
    const body = STEPS[2].intencao.corpo;
    const fight = await openStep(0, { map: HOLDS_MAP, events: holdsEvents(body) });
    const climbed = fight ? await checkMasterClimb({ page: fight, kit: masterGestures({ problem, proof: true }), problem }) : '';
    const hall = await openStep(0, { map: TALL_MAP, events: tallEvents(body) });
    const tall = hall ? await checkTallWall({ page: hall, kit: masterGestures({ problem, proof: true }), problem }) : '';
    const other = await openStep(4, { placings: climbingPlacings() });
    return `${seen}, ${did}, ${climbed}, ${tall}, ${other ? await checkClimbPanel({ page: other, kit: masterGestures({ problem, proof: true }), problem }) : ''}`;
  }

  if (viewer === 'vida') {
    const page = await openStep(14);
    if (!page) return '';
    return checkLife({ page, kit: masterGestures({ problem, proof: true }), problem });
  }

  if (viewer === 'menu') {
    const page = await openStep(14);
    if (!page) return '';
    return checkMenu({ page, kit: masterGestures({ problem }), canvas: 'mesa-tela', me: 1, other: 3, wall: 1, master: true, sent: async () => (await ev(page, STATE)).intencoes.length, name: 'mestre', problem });
  }

  if (viewer === 'tela cheia') {
    const page = await openStep(16);
    if (!page) return '';
    const piece = (await ev(page, STATE)).pecas[0].id;
    return checkFullScreen({ page, kit: masterGestures({ problem }), canvas: 'mesa-tela', piece, need: ['#mesa-tick', '#mesa-desfazer', '#mesa-refazer'], name: 'mestre', problem });
  }
  if (viewer === 'gaveta') {
    const page = await openStep(16);
    if (!page) return '';
    const piece = (await ev(page, STATE)).pecas[0].id;
    // o formulário meio preenchido: abrir e fechar não o mexe
    const fill = async (read) => {
      if (!read) await ev(page, "(() => { for (const [id, v] of [['mesa-acao-qual', 'outra'], ['mesa-acao-preparo', '3'], ['mesa-acao-golpes', '2']]) { const e = document.getElementById(id); e.value = v; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); } })()");
      // a prévia chega um pouco depois da última tecla, e muda a altura do painel
      if (!(await until(page, "document.getElementById('mesa-acao-previa').textContent !== ''", 5000))) problem('a prévia da ação não chegou');
      return ev(page, "['mesa-acao-qual', 'mesa-acao-preparo', 'mesa-acao-golpes', 'mesa-acao-recuperacao'].map((id) => document.getElementById(id).value)");
    };
    return checkDrawer({ page, kit: masterGestures({ problem }), canvas: 'mesa-tela', piece, name: 'mestre', problem, label: 'Painel · 2 livres', reach: ['#mesa-livres button', '#mesa-acao-qual'], fill });
  }
  if (viewer === 'gestos') {
    const page = await openStep(4);
    if (!page) return '';
    const mestre = masterGestures({ problem });
    const last = (r) => r?.sent.at(-1) ?? null;
    const posOf = (r, id) => r?.after.pecas.find((p) => p.id === id)?.pos;
    const is = (why, got, want) => { if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${why}: ${JSON.stringify(got)}, e era ${JSON.stringify(want)}`); };
    // o que se espera que falhe: `null`, um motivo e nada na mesa
    const fails = async (why, act) => {
      const heard = [];
      const n = (await mestre.state(page)).intencoes.length;
      const got = await act(masterGestures({ problem: (m) => heard.push(m) }));
      const sent = (await mestre.state(page)).intencoes.length - n;
      if (got || heard.length !== 1 || sent) problem(`${why}: ${JSON.stringify([!!got, heard, sent])}`);
    };
    // pôr: a busca sem resultado, que não atrapalha a seguinte, a criatura pelo nome e a improvisada
    await fails('a busca sem resultado', (g) => g.place(page, { from: 'criatura', search: 'zzzz' }, [300, 380]));
    const wolf = await mestre.place(page, { from: 'criatura', search: 'lobo', hidden: false }, [300, 380]);
    is('pôr o lobo', [wolf?.id, posOf(wolf, wolf?.id), wolf?.after.pecas.length, wolf?.replies.length], [4, [300, 380], 4, 1]);
    const made = await mestre.place(page, { from: 'improvisada', name: 'Vigia', side: 1, owner: null, hidden: true, wits: 3, alertness: 2, dexterity: 4 }, [900, 550]);
    is('pôr a improvisada', [made?.id, made?.after.pecas.find((p) => p.id === made.id)?.escondida], [5, true]);
    if (!wolf || !made) return '';
    const sheet = await mestre.place(page, { from: 'ficha', sheet: 'Tomás · Ana · rascunho' }, [900, 700]);
    is('pôr pela ficha', [sheet?.id, sheet?.after.pecas.find((p) => p.id === sheet.id)?.escondida, sheet?.after.pecas.find((p) => p.id === sheet.id)?.lado], [6, false, 0]);
    // a anotação, e a de texto igual, que não tem o que gravar
    is('anotar', await mestre.note(page, 5, 'canário da anotação'), { saved: true, status: 'Vigia: anotação gravada.' });
    is('apagar a anotação', await mestre.note(page, 5, ''), { saved: true, status: 'Vigia: anotação apagada.' });
    await mestre.note(page, 5, 'canário da anotação');
    // andar com dois pontos de passagem
    const walk = await mestre.move(page, 3, [600, 420], { stops: [[850, 200], [850, 420]] });
    const route = last(walk)?.rota ?? [];
    const by = (x, y) => route.findIndex((p) => Math.hypot(p[0] - x, p[1] - y) <= 12);
    if (!(by(850, 200) > 0 && by(850, 420) > by(850, 200) && by(600, 420) === route.length - 1)) problem(`andar com dois pontos: ${JSON.stringify(route)}`);
    is('onde a peça parou', posOf(walk, 3), route.at(-1));
    // a recusa do servidor volta como resposta, e não como gesto que não saiu
    await mestre.freeMode(page, true);
    const taken = await mestre.carry(page, 3, wolf.after.pecas.find((p) => p.id === 1).pos);
    is('arrastar para cima de outra peça', [taken?.replies.at(-1)?.recusa, taken?.lines.length], ['lugar_ocupado', 1]);
    const carried = await mestre.carry(page, 3, [700, 300]);
    is('arrastar', [last(carried)?.tipo, posOf(carried, 3)], ['reposicionar', [700, 300]]);
    const opened = await mestre.door(page, 4);
    is('a porta no modo livre', [last(opened)?.acao, opened?.after.portas.find((d) => d.muro === 4)?.aberta], ['abrir', true]);
    // com peça em todo lugar, a câmera não gira: o botão nem desce
    await ev(page, "(() => { const m = centelhaMesa, was = m.estado; window.__desceu = 0; document.getElementById('mesa-tela').addEventListener('pointerdown', () => { window.__desceu += 1; }); m.estado = () => JSON.stringify({ ...JSON.parse(was()), sob: 1 }); window.__volta = () => { m.estado = was; }; })()");
    await fails('girar sem lugar livre', (g) => g.turn(page));
    is('o botão que desceu', await ev(page, 'window.__volta(), window.__desceu'), 0);
    await mestre.freeMode(page, false);
    const shown = await mestre.reveal(page, 2);
    is('revelar', [last(shown)?.acao, shown?.after.portas.find((d) => d.muro === 2)?.revelada], ['revelar', true]);
    const hall = await mestre.door(page, 1, { master: true });
    is('a porta pelo Mestre', [last(hall)?.muro, last(hall)?.peca], [1, null]);
    // a Iniciativa: a digitada fica, e a outra se rola
    await mestre.typeInitiative(page, 1, 12, 3);
    const rolled = await mestre.rollInitiative(page);
    const row = (id) => rolled?.find((l) => l.peca === id);
    is('a Iniciativa digitada', [row(1)?.iniciativa, row(1)?.d6], ['12', '3']);
    if (!/^1d6 \+ 5, saiu [1-6]$/.test(row(4)?.soma ?? '')) problem(`a Iniciativa rolada: ${JSON.stringify(row(4))}`);
    const fight = await mestre.enterFight(page);
    is('entrar na luta', last(fight)?.rolagens.map((l) => l.peca), [1, 4, 5, 6]);
    // uma ordem com ponto de passagem, os Ticks e o desfazer
    // a peça 4 entrou com o Tick 2, e antes dele o motor não aceita ordem dela
    await mestre.closeTick(page);
    // a peça vai atrás de outra pelo menu dela, e continua a escolhida
    const chased = await mestre.follow(page, 4, 1);
    is('seguir', [last(chased)?.peca, last(chased)?.ordem.tipo, last(chased)?.ordem.alvo, chased?.after.escolhida], [4, 'seguir', 1, 4]);
    const met = await mestre.approach(page, 4, 1);
    is('ir ao encontro', [last(met)?.peca, last(met)?.ordem.tipo, last(met)?.ordem.alvo, met?.after.escolhida], [4, 'encontro', 1, 4]);
    // a ordem de ir ao encontro, completada já: a peça anda, o Tick não, e não sobra o que completar
    const done = await mestre.complete(page, 4);
    is('completar', [last(done)?.tipo, last(done)?.peca, done && done.after.tick - done.before.tick, done?.after.ordens.includes(4)], ['completar', 4, 0, false]);
    if (!done?.preview.startsWith('Lobo completa já a ida até ')) problem(`a prévia do completar: ${JSON.stringify(done?.preview)}`);
    if (JSON.stringify(posOf(done, 4)) === JSON.stringify(done?.before.pecas.find((p) => p.id === 4).pos)) problem('a peça completada não saiu do lugar');
    if (!(await ev(page, "document.getElementById('mesa-acao-completar').hidden && !document.getElementById('mesa-acao-completar-previa').textContent"))) problem('depois de completar, a tela ainda oferece o botão');
    // a volta de uma peça só: a 4 volta ao lugar de antes do completar, e o refazer a devolve
    const place4 = posOf(done, 4);
    const start4 = done?.before.pecas.find((p) => p.id === 4).pos;
    const lone = await mestre.undoPiece(page, 4);
    is('desfazer só a peça', [last(lone)?.tipo, last(lone)?.peca, posOf(lone, 4), posOf(lone, 1)], ['desfazer_peca', 4, start4, posOf(done, 1)]);
    if (!lone?.preview.startsWith('Só em Lobo, desfaz: ')) problem(`a prévia do desfazer de uma peça: ${JSON.stringify(lone?.preview)}`);
    const again = await mestre.redoPiece(page, 4);
    is('refazer só a peça', [last(again)?.tipo, posOf(again, 4)], ['refazer_peca', place4]);
    if (!again?.preview.startsWith('Só em Lobo, refaz: ')) problem(`a prévia do refazer de uma peça: ${JSON.stringify(again?.preview)}`);
    await mestre.undoPiece(page, 4);
    // o primeiro clique se perde, como o que outra janela barra: ele se repete, e o Tick fecha uma vez
    await ev(page, "document.addEventListener('click', (e) => { window.__barrado = e.target.id; e.stopImmediatePropagation(); }, { capture: true, once: true })");
    const tick = await mestre.closeTick(page);
    is('o clique barrado', await ev(page, 'window.__barrado'), 'mesa-tick');
    is('fechar o Tick', tick && tick.after.tick - tick.before.tick, 1);
    const undone = await mestre.undo(page);
    is('desfazer', [undone && undone.after.tick - undone.before.tick, undone?.preview.startsWith('Desfaz ')], [-1, true]);
    // declarar pelo nome do ataque
    let bite = null;
    const quiet = masterGestures({ problem: () => {} });
    for (let i = 0; i < 6 && !bite; i += 1) { bite = await quiet.declare(page, 4, { attack: 'Mordida' }); if (!bite) await mestre.closeTick(page); }
    is('declarar', [last(bite)?.tipo, last(bite)?.peca, bite?.lines.at(-1)], ['declarar', 4, 'Lobo declarou um ataque com Mordida: Preparo 2, Golpe 1, Recuperação 3.']);
    // o problema não conta o que é só do Mestre
    const said = [];
    const loud = masterGestures({ problem: (m) => said.push(m) });
    is('uma peça que não existe', [await loud.choose(page, 77), said.length], [false, 1]);
    if (said.some((m) => /Vigia|canário/.test(m))) problem(`o texto do problema: ${JSON.stringify(said)}`);
    const first = (await mestre.state(page)).intencoes.length;

    // na luta: a ordem, o botão que a para, a porta que a peça abre e o botão de fechar depressa
    const other = await openStep(14);
    if (!other) return '';
    const ordered = await mestre.move(other, 1, [300, 420]);
    is('a ordem', [last(ordered)?.tipo, ordered?.after.ordens], ['ordem', [1]]);
    const halted = await mestre.stop(other, 1);
    is('parar', [last(halted)?.ordem?.pontos, halted?.after.ordens], [[], []]);
    // a porta 1 está aberta: a peça a fecha e a abre
    for (const [does, open] of [['fechar', false], ['abrir', true]]) {
      const go = await mestre.door(other, 1, { piece: 1 });
      is(`a peça vai ${does} a porta`, [last(go)?.ordem?.tipo, last(go)?.ordem?.acao], ['usar', does]);
      for (let i = 0; i < 12 && (await mestre.state(other)).portas.find((d) => d.muro === 1).aberta !== open; i += 1) await mestre.closeTick(other);
      // livre de novo
      for (let i = 0; i < 6 && !(await ev(other, `!!document.querySelector('#mesa-livres button[data-peca="1"]')`)); i += 1) await mestre.closeTick(other);
    }
    const slam = await mestre.shutFast(other, 1, { piece: 1 });
    is('fechar depressa', [last(slam)?.ordem?.acao, last(slam)?.ordem?.muro], ['fechar_depressa', 1]);
    return `${first + (await mestre.state(other)).intencoes.length} pedidos`;
  }
  // ------------------------------------------------------------ o modo livre do Mestre
  if (viewer === 'modo livre') {
    const page = await openStep(14);
    if (!page) return '';
    const mouse = (type, at, buttons) => gestures.mouse(page, type, at, { buttons });
    const at = async (x, y) => (await point(page, `tela(${x}, ${y})`)) ?? (problem(`o ponto (${x}, ${y}) está fora da tela`), { x: 2, y: 2 });
    const seal = () => ev(page, "(() => { const e = document.getElementById('mesa-livre-selo'); return [document.getElementById('mesa-livre').getAttribute('aria-pressed'), document.getElementById('mesa-palco').hasAttribute('data-livre'), e.textContent, e.getBoundingClientRect().height > 0]; })()");
    const box = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.x, r.y, r.width, r.height].join(); })()");
    // pega a peça 3 e a leva até `to`, sem soltar
    const carry = async (to) => {
      const from = await point(page, 'peca(3)');
      if (!from) { problem('a peça 3 está fora da tela'); return null; }
      const over = await hover(page, from);
      if (over.sob !== 3) problem(`o ponteiro sobre a peça 3 aponta ${over.sob}`);
      return gestures.lift(page, from, to);
    };
    const start = await ev(page, STATE);
    const place = await box();
    if (JSON.stringify((await seal()).slice(0, 3)) !== JSON.stringify(['false', false, ''])) problem(`o modo livre no começo: ${JSON.stringify(await seal())}`);
    await press(page, 'mesa-livre');
    await frame(page);
    if (JSON.stringify(await seal()) !== JSON.stringify(['true', true, 'Modo livre: arraste as peças e clique nas portas. Nada disto gasta Tick.', true])) problem(`o modo livre ligado: ${JSON.stringify(await seal())}`);
    if ((await box()) !== place) problem('ligar o modo livre tirou o tabuleiro do lugar');
    // no menu, só o que vale na hora: as linhas da peça diriam um preço que o selo nega
    if (!(await gestures.choose(page, 1))) return '';
    for (const [what, spot, want] of [['da porta', () => gestures.seek(page, 'muro(1)', (q) => q.muro === 1), ['Fechar agora', 'Ajustar…']], ['do chão', () => at(300, 420), ['Pôr aqui, sem andar']]]) {
      const spotted = await spot();
      if (spotted) await tap(page, spotted, 0, 'right');
      const rows = (await readMenu(page))?.rows.map((l) => [l.text, l.price, l.master]);
      if (JSON.stringify(rows) !== JSON.stringify(want.map((t) => [t, null, true]))) problem(`no modo livre, o menu ${what}: ${JSON.stringify(rows)}`);
      await escape(page);
    }
    await gestures.release(page);
    // duas mudanças seguidas, com a mesma câmera
    const corner = JSON.stringify(await at(700, 300));
    for (const [x, y] of [[700, 300], [850, 420]]) {
      const before = await ev(page, STATE);
      const to = await at(x, y);
      const held = await carry(to);
      if (!held) return '';
      if (held.levando !== 3 || held.previa?.ok !== true || held.intencoes.length !== before.intencoes.length) problem(`levando a peça a (${x}, ${y}): ${JSON.stringify([held.levando, held.previa])}`);
      await mouse('mouseReleased', to, 0);
      await settle(page);
      const s = await ev(page, STATE);
      if (s.intencoes.length !== before.intencoes.length + 1 || s.intencoes.at(-1) !== `{"v":1,"tipo":"reposicionar","peca":3,"destino":[${x},${y}]}`) problem(`soltar a peça em (${x}, ${y}) mandou ${JSON.stringify(s.intencoes.slice(before.intencoes.length))}`);
      if (JSON.stringify(s.pecas.find((p) => p.id === 3).pos) !== JSON.stringify([x, y]) || s.levando !== null || s.tick !== start.tick || !s.livre) problem(`depois de soltar: ${JSON.stringify([s.pecas.find((p) => p.id === 3).pos, s.levando, s.tick, s.livre])}`);
    }
    if (JSON.stringify(await at(700, 300)) !== corner) problem('arrastar a peça mexeu na câmera');
    // Esc larga a peça onde estava, e soltar o botão depois não manda nada
    let before = await ev(page, STATE);
    const back3 = await at(700, 300);
    await carry(back3);
    await escape(page);
    await mouse('mouseReleased', back3, 0);
    await frame(page);
    let s = await ev(page, STATE);
    if (s.levando !== null || s.intencoes.length !== before.intencoes.length || !s.livre) problem(`Esc com a peça na mão: ${JSON.stringify([s.levando, s.intencoes.slice(before.intencoes.length), s.livre])}`);
    // o lugar de outra peça: a prévia diz, o motor recusa, e nada muda
    const taken = await at(...s.pecas.find((p) => p.id === 1).pos);
    const over = await carry(taken);
    if (over?.previa?.ok !== false) problem(`a prévia em cima da peça 1: ${JSON.stringify(over?.previa)}`);
    await mouse('mouseReleased', taken, 0);
    await settle(page);
    s = await ev(page, STATE);
    if (JSON.parse(s.respostas.at(-1)).recusa !== 'lugar_ocupado' || s.hash !== before.hash) problem(`soltar em cima da peça 1: ${s.respostas.at(-1)}`);
    // a porta, com a peça escolhida longe dela: quem abre é o Mestre
    await away(page);
    if (!(await choose(page, 3))) return '';
    const door = await point(page, 'muro(4)');
    await tap(page, door);
    await settle(page);
    s = await ev(page, STATE);
    const open = JSON.parse(s.intencoes.at(-1));
    if (open.tipo !== 'porta' || open.peca !== null || !s.portas.find((d) => d.muro === 4)?.aberta || s.tick !== start.tick) problem(`a porta no modo livre: ${s.intencoes.at(-1)}`);
    // o clique no chão com a peça escolhida também a põe
    await tap(page, await at(700, 300));
    await settle(page);
    s = await ev(page, STATE);
    if (s.intencoes.at(-1) !== '{"v":1,"tipo":"reposicionar","peca":3,"destino":[700,300]}') problem(`o clique no chão no modo livre mandou ${s.intencoes.at(-1)}`);
    // Esc com o botão apertado e a peça ainda parada também a larga: nem vai, nem vira clique, nem muda a escolha
    before = await ev(page, STATE);
    const still = JSON.stringify(await at(850, 420));
    const held = await point(page, 'peca(3)');
    await hover(page, held);
    await mouse('mousePressed', held, 1);
    await escape(page);
    const early = await at(850, 420);
    await mouse('mouseMoved', early, 1);
    await mouse('mouseReleased', early, 0);
    await settle(page);
    s = await ev(page, STATE);
    if (s.intencoes.length !== before.intencoes.length || before.escolhida !== 3 || s.escolhida !== 3 || JSON.stringify(await at(850, 420)) !== still) problem(`Esc antes de mover a peça: ${JSON.stringify([s.intencoes.slice(before.intencoes.length), before.escolhida, s.escolhida])}`);
    // fora do tabuleiro não há prévia, e soltar ali deixa a peça onde estava
    const outside = await ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); const x = r.x + r.width / 2; return r.bottom + 12 < innerHeight ? { x, y: r.bottom + 12 } : { x, y: r.top - 12 }; })()");
    if (outside.y < 0) problem(`não há página à vista em volta do tabuleiro: ${JSON.stringify(outside)}`);
    const out = await carry(outside);
    if (out?.levando !== 3 || out.previa) problem(`a peça fora do tabuleiro: ${JSON.stringify([out?.levando, out?.previa])}`);
    await mouse('mouseReleased', outside, 0);
    await settle(page);
    s = await ev(page, STATE);
    if (s.levando !== null || s.intencoes.length !== before.intencoes.length) problem(`soltar fora do tabuleiro: ${JSON.stringify([s.levando, s.intencoes.slice(before.intencoes.length)])}`);
    // o dedo, na vertical: sem o modo a página rola; com ele, a peça vai
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
    try {
      // a tela de toque muda a altura do tabuleiro
      await sleep(300);
      await frame(page);
      const action = () => ev(page, "[matchMedia('(pointer: coarse)').matches, getComputedStyle(document.getElementById('mesa-tela')).touchAction].join()");
      if ((await action()) !== 'true,none') problem(`o toque no modo livre: ${await action()}`);
      const touch = (type, p) => page.send('Input.dispatchTouchEvent', { type, touchPoints: p ? [{ x: p.x, y: p.y, id: 0 }] : [] });
      const from = await point(page, 'peca(3)');
      const to = await at(700, 420);
      const scroll = await ev(page, 'scrollY');
      await touch('touchStart', from);
      for (let i = 1; i <= 8; i += 1) await touch('touchMove', { x: from.x + ((to.x - from.x) * i) / 8, y: from.y + ((to.y - from.y) * i) / 8 });
      await frame(page);
      await touch('touchEnd');
      await settle(page);
      s = await ev(page, STATE);
      if (s.intencoes.at(-1) !== '{"v":1,"tipo":"reposicionar","peca":3,"destino":[700,420]}' || (await ev(page, 'scrollY')) !== scroll) problem(`o arrasto com o dedo: ${s.intencoes.at(-1)}, a página rolou ${(await ev(page, 'scrollY')) - scroll}`);
      await press(page, 'mesa-livre');
      if ((await action()) !== 'true,pan-y') problem(`o toque sem o modo livre: ${await action()}`);
      await press(page, 'mesa-livre');
    } finally {
      await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
    }
    await sleep(300);
    await frame(page);
    // desligado, tudo como antes: arrastar em cima da peça gira a câmera
    await press(page, 'mesa-livre');
    before = await ev(page, STATE);
    const was = JSON.stringify(await at(850, 420));
    const end = await at(600, 420);
    await carry(end);
    await mouse('mouseReleased', end, 0);
    await frame(page);
    s = await ev(page, STATE);
    if (s.livre || s.intencoes.length !== before.intencoes.length || JSON.stringify(await at(850, 420)) === was) problem(`desligado, arrastar a peça: ${JSON.stringify([s.livre, s.intencoes.slice(before.intencoes.length)])}`);
    if ((await seal())[2] !== '') problem('o selo ficou depois de desligar');
    // ligar o modo solta a peça preparada: o clique no chão leva a escolhida, e não cria outra
    if (s.escolhida !== 3 && !(await choose(page, 3))) return '';
    await press(page, 'mesa-por');
    await press(page, 'mesa-por-de-improvisada');
    await press(page, 'mesa-por-armar');
    if ((await ev(page, STATE)).armado !== 'por') problem('a peça não ficou preparada');
    await press(page, 'mesa-livre');
    if ((await ev(page, STATE)).armado === 'por') problem('ligar o modo livre deixou a peça preparada');
    await press(page, 'mesa-por');
    await frame(page);
    await tap(page, await at(850, 420));
    await settle(page);
    s = await ev(page, STATE);
    if (s.intencoes.at(-1) !== '{"v":1,"tipo":"reposicionar","peca":3,"destino":[850,420]}') problem(`o clique depois de ligar o modo com a peça preparada: ${s.intencoes.at(-1)}`);
    return `${s.intencoes.length} mudanças no Tick ${s.tick}`;
  }
  // ------------------------------------------------------------ a anotação (tarefa 143)
  // o painel como está na página
  const notePanel = (page) => ev(page, `(() => { const g = (id) => document.getElementById(id); return {
    botao: g('mesa-anotar').textContent, botaoLigado: !g('mesa-anotar').disabled, expandido: g('mesa-anotar').getAttribute('aria-expanded'),
    aberto: !g('mesa-anotacao').hidden, titulo: g('mesa-anotacao-titulo').textContent, texto: g('mesa-anotacao-texto').value,
    letras: g('mesa-anotacao-letras').textContent, cabe: g('mesa-anotacao-letras').dataset.ok, estado: g('mesa-anotacao-estado').textContent,
    gravar: !g('mesa-anotacao-gravar').disabled, apagar: !g('mesa-anotacao-apagar').disabled, avisos: !g('mesa-avisos').hidden,
  }; })()`);
  // espera o painel chegar ao que se quer; se não chega, diz o que há nele
  const noteIs = async (page, why, want) => {
    let now = null;
    for (const end = Date.now() + 8000; Date.now() < end; await sleep(40)) {
      now = await notePanel(page);
      if (Object.entries(want).every(([k, v]) => now[k] === v)) return true;
    }
    problem(`${why}: o painel está em ${JSON.stringify(Object.fromEntries(Object.keys(want).map((k) => [k, now[k]])))}, e devia estar em ${JSON.stringify(want)}`);
    return false;
  };
  // troca o texto do campo pela digitação do navegador (o evento `input` é o de verdade)
  const typeNote = async (page, text) => {
    await ev(page, "(() => { const t = document.getElementById('mesa-anotacao-texto'); t.focus({ preventScroll: true }); t.select(); return true; })()");
    await page.send('Input.insertText', { text });
  };
  // as linhas do registro na página: o texto e o tipo de cada uma
  const logRows = (page) => ev(page, `[...document.querySelectorAll('#mesa-registro > .mesa-linha')].filter((e) => e.textContent !== ${JSON.stringify(HOW)}).map((e) => ({ t: e.textContent, porCausa: e.classList.contains('mesa-por-causa'), aviso: e.classList.contains('mesa-linha-aviso') }))`);
  // o painel muda a altura da faixa do topo: o tabuleiro no lugar e a página parada antes do próximo clique no mapa
  const back = async (page) => {
    await ev(page, 'document.activeElement?.blur()');
    await show(page);
  };
  // como o registro chama as peças: na mesa de mentira, as de jogador têm o nome dele (Ana tem duas: vai também o número), e a
  // posta pelo painel, o dela
  const called = (n) => (viewer.startsWith('rede') ? null : { 1: 'Ana (peça 1)', 2: 'Beto', 8: PLACED_NAME }[n]) ?? `a peça ${n}`;
  const marked = async (page, why, want) => {
    await frame(page);
    const s = await ev(page, STATE);
    const labels = await ev(page, "[...document.querySelectorAll('.mesa-alvo')].filter((e) => !e.hidden).map((e) => e.dataset.nome)");
    if (JSON.stringify([...s.destacadas].sort()) !== JSON.stringify(want)) problem(`${why}: as peças em destaque são ${JSON.stringify(s.destacadas)}, e não ${JSON.stringify(want)}`);
    if (JSON.stringify(labels.sort()) !== JSON.stringify(want.map((n) => `Aviso: ${called(n)}`).sort())) problem(`${why}: os rótulos do destaque são ${JSON.stringify(labels)}`);
  };

  if (viewer === 'esbarrões') {
    // as peças 1 e 2, de jogador, e a 8 e a 9, do Mestre e à vista, cada uma barrada por uma que o grupo não vê. O Tick dá
    // quatro esbarrões, e o registro, três linhas
    const page = await openStep(46);
    if (!page) return '';
    const model = await ev(page, STATE);
    const send = async (intent) => {
      await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(intent))})`);
      await settle(page);
      const reply = JSON.parse((await ev(page, STATE)).respostas.at(-1));
      if (!reply.eventos) problem(`a mesa recusou ${JSON.stringify(intent)}: ${JSON.stringify(reply)}`);
    };
    for (const i of LANES) await send(i);
    // a escondida do primeiro corredor tem anotação: o aviso dela sai uma vez, e não a cada Tick
    if (!(await choose(page, 10))) return '';
    await press(page, 'mesa-anotar');
    await typeNote(page, 'ataca');
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'a da 10', { estado: 'A peça 10: anotação gravada.' });
    const before = await ev(page, STATE);
    const drawn = (await logRows(page)).length;
    await press(page, 'mesa-tick');
    await settle(page);
    const s = await ev(page, STATE);
    if (s.seq !== before.seq + 5 || s.hashRefeito !== s.hash) problem(`o Tick deu ${s.seq - before.seq} eventos, e não 5`);
    const rows = (await logRows(page)).slice(drawn);
    const because = (t) => ({ t: `Por causa disso: ${t}`, porCausa: true, aviso: false });
    const inside = [[8, 13], [9, 14]].map(([a, b]) => `A peça ${a} esbarrou na peça ${b} e parou.`);
    const want = [
      { t: 'Tick 5 fechado: Ana (peça 1), Beto, a peça 8 e a peça 9 andaram.', porCausa: false, aviso: false },
      because('Ana (peça 1) esbarrou na peça 10 e parou.'),
      { t: 'Aviso: Ana (peça 1) esbarrou na peça 10 (peça escondida): ataca', porCausa: false, aviso: true },
      because('Beto esbarrou na peça 12 e parou.'),
      because(`peças do Mestre esbarraram 2 vezes no que o grupo não via.${inside.join('')}`),
      { t: 'Seguem com a ordem: Ana (peça 1), Beto, a peça 8 e a peça 9.', porCausa: false, aviso: false },
    ];
    if (JSON.stringify(rows) !== JSON.stringify(want)) problem(`o registro do Tick: ${JSON.stringify(rows)}`);
    // a linha das peças do Mestre começa fechada, e abre no clique e no teclado
    const fold = () => ev(page, "(() => { const d = document.querySelector('#mesa-registro > details'); return d && [d.open, [...d.querySelectorAll('div')].map((e) => e.checkVisibility({ contentVisibilityAuto: true }) && e.getBoundingClientRect().height > 0)]; })()");
    const is = async (why, open) => { await frame(page); if (JSON.stringify(await fold()) !== JSON.stringify([open, [open, open]])) problem(`${why}: ${JSON.stringify(await fold())}`); };
    await is('a linha que abre, no começo', false);
    await ev(page, "document.querySelector('#mesa-registro > details > summary').click()");
    await is('aberta no clique', true);
    await ev(page, "document.querySelector('#mesa-registro > details > summary').focus()");
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, text: '\r' });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 });
    await is('fechada no Enter', false);
    if (await ev(page, STATE).then((n) => n.seq !== s.seq)) problem('abrir a linha mandou alguma coisa à mesa');
    // aberta, ela continua aberta quando o registro ganha outra linha
    await ev(page, "document.querySelector('#mesa-registro > details > summary').click()");
    await press(page, 'mesa-desfazer');
    await settle(page);
    await is('depois do Desfazer', true);
    if ((await logRows(page)).length !== drawn + want.length + 1) problem('o Desfazer não pôs uma linha só no registro');
    // ele desfez o Tick inteiro, com os quatro esbarrões, num pedido só
    const undone = await ev(page, STATE);
    if (undone.registro.at(-1) !== 'Desfeito o Tick 5, com os 4 esbarrões dele.' || undone.intencoes.length !== s.intencoes.length + 1 || undone.tick !== s.tick - 1) problem(`o Tick desfeito: ${JSON.stringify([undone.registro.at(-1), undone.intencoes.at(-1), undone.tick])}`);
    // fechado de novo, e mais um: as quatro insistem, e as linhas iguais viram as do último Tick
    await press(page, 'mesa-tick');
    await settle(page);
    await ev(page, "[...document.querySelectorAll('#mesa-registro > details > summary')].at(-1).click()");
    for (const i of LANES.slice(-4)) await send(i);
    const one = await logRows(page);
    const folds = (rows) => rows.filter((r) => r.t.includes('peças do Mestre esbarraram')).length;
    await press(page, 'mesa-tick');
    await settle(page);
    const two = await logRows(page);
    const again = (r) => ({ ...r, t: r.t.replace(/(parou|via)\./, '$1, pelo 2º Tick seguido.') });
    const last = [{ t: 'Tick 6 fechado: nenhuma peça andou.', porCausa: false, aviso: false }, ...want.filter((r) => r.porCausa).map(again)];
    if (JSON.stringify(two.slice(-4)) !== JSON.stringify(last)) problem(`o Tick repetido: ${JSON.stringify(two.slice(-4))}`);
    // entraram quatro linhas e saíram as três iguais, com a aberta ainda aberta
    if (two.length !== one.length + 1 || folds(two) !== folds(one)) problem(`o registro foi de ${one.length} a ${two.length} linhas`);
    if (!(await ev(page, "[...document.querySelectorAll('#mesa-registro > details')].at(-1).open"))) problem('a linha aberta fechou ao se juntar com a do Tick seguinte');
    await marked(page, 'o aviso calado', [1, 10]);
    return `quatro esbarrões em três linhas, em dois Ticks, do passo ${model.seq}`;
  }

  if (viewer === 'anotação') {
    const page = await openStep(45);
    if (!page) return '';
    await noteIs(page, 'sem peça escolhida', { botao: 'Nome e anotação', botaoLigado: false, aberto: false, avisos: false });
    if (!(await choose(page, 7))) return '';
    await press(page, 'mesa-anotar');
    await noteIs(page, 'o painel aberto', { expandido: 'true', aberto: true, titulo: 'Anotação da peça 7 (só você lê)', texto: '', letras: '0 de 2000 letras', gravar: false, apagar: false, estado: '' });
    // gravar
    await typeNote(page, 'ataca quem encostar');
    await noteIs(page, 'o texto escrito', { texto: 'ataca quem encostar', letras: '19 de 2000 letras', gravar: true, apagar: false });
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'gravada', { estado: 'A peça 7: anotação gravada.', botao: 'Nome e anotação (tem)', gravar: false, apagar: true });
    // a recusa do servidor: a frase dele, e o texto continua no campo
    await ev(page, "(() => { const t = document.getElementById('mesa-anotacao-texto'); t.value = 'a\\u0001b'; t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'a recusa', { estado: 'A peça 7: a mesa não gravou: a anotação não leva caractere de controle.', texto: 'a\u0001b', gravar: true });
    // o texto longo demais não sai daqui
    await typeNote(page, 'é'.repeat(2001));
    await noteIs(page, 'longa demais', { letras: '2001 de 2000 letras', cabe: '0', gravar: false });
    // trocar, com o que um HTML faria se o texto não fosse como texto
    const seven = 'ataca <b>quem</b> encostar <img src=x onerror="window.__injetado=1">';
    await typeNote(page, seven);
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'trocada', { estado: 'A peça 7: anotação gravada.', texto: seven, gravar: false });
    // o rascunho é de cada peça
    await typeNote(page, 'rascunho da 7');
    await back(page);
    if (!(await choose(page, 3))) return '';
    await noteIs(page, 'outra peça, com o painel fechado e sem o recado da 7', { aberto: false, expandido: 'false', estado: '' });
    await press(page, 'mesa-anotar');
    await noteIs(page, 'a peça 3', { titulo: 'Anotação da peça 3 (só você lê)', texto: '', botao: 'Nome e anotação', apagar: false });
    await typeNote(page, 'da 3');
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'a da 3', { estado: 'A peça 3: anotação gravada.', apagar: true });
    // apagar leva também o que estava escrito e não gravado
    await typeNote(page, 'da 3, sem gravar');
    await noteIs(page, 'o rascunho da 3', { texto: 'da 3, sem gravar', gravar: true });
    await press(page, 'mesa-anotacao-apagar');
    await noteIs(page, 'apagada', { estado: 'A peça 3: anotação apagada.', texto: '', botao: 'Nome e anotação', apagar: false });
    await back(page);
    if (!(await choose(page, 7))) return '';
    await press(page, 'mesa-anotar');
    await noteIs(page, 'de volta à 7', { texto: 'rascunho da 7', botao: 'Nome e anotação (por gravar)', gravar: true });
    await typeNote(page, seven);
    await noteIs(page, 'o texto gravado de novo no campo', { gravar: false });
    const quiet = await ev(page, STATE);
    if (quiet.intencoes.length || quiet.seq !== 27) problem(`a anotação mandou intenção ou andou o evento: ${JSON.stringify(quiet.intencoes)}, evento ${quiet.seq}`);

    // esconder o alvo: a ordem convertida debaixo do esconder
    await step(page, 46, async () => { await ev(page, "document.getElementById('mesa-marca').checked = true"); await press(page, 'mesa-esconder'); });
    let rows = await logRows(page);
    const want46 = [{ t: 'A peça 7 se escondeu, com a marca.', porCausa: false, aviso: false }, { t: 'Por causa disso: Ana (peça 1) perdeu a peça 7 de vista e vai até onde o alvo estava.', porCausa: true, aviso: false }];
    if (JSON.stringify(rows) !== JSON.stringify(want46)) problem(`o registro do passo 46: ${JSON.stringify(rows)}`);
    // a peça 8, também escondida, rente ao caminho da peça 1 antes da 7: o Tick para a peça 1 na 8 (a folga de 1 cm)
    // e dá um esbarrão só, nela; a anotação da 8 leva também o texto que tentaria virar HTML
    await press(page, 'mesa-anotar');
    await back(page);
    await place(page, { side: 1, owner: null, hidden: true }, [350, 260]);
    await settle(page);
    await away(page);
    if (!(await ev(page, STATE)).pecas.some((p) => p.id === 8 && p.pos[0] === 350 && p.pos[1] === 260)) { problem('a peça 8 não entrou em (350, 260)'); return ''; }
    if (!(await choose(page, 8))) return '';
    await press(page, 'mesa-anotar');
    await noteIs(page, 'a peça 8', { aberto: true, texto: '', titulo: `Anotação de ${PLACED_NAME} (só você lê)` });
    const eight = `a oito ${seven}\nem duas linhas`;
    await typeNote(page, eight);
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'a da 8', { estado: `${PLACED_NAME}: anotação gravada.` });
    await press(page, 'mesa-tick');
    await settle(page);
    let s = await ev(page, STATE);
    const reply = JSON.parse(s.respostas.at(-1));
    if (JSON.stringify(reply.avisos) !== JSON.stringify([{ seq: 33, peca: 8, texto: eight }])) problem(`os avisos da resposta: ${JSON.stringify(reply.avisos)}`);
    rows = (await logRows(page)).slice(-4);
    const wantTick = [
      { t: 'Tick 2 fechado: Ana (peça 1) e a peça 3 andaram.', porCausa: false, aviso: false },
      { t: `Por causa disso: Ana (peça 1) esbarrou em ${PLACED_NAME} e parou.`, porCausa: true, aviso: false },
      { t: `Aviso: Ana (peça 1) esbarrou em ${PLACED_NAME} (peça escondida): ${eight}`, porCausa: false, aviso: true },
      { t: 'Segue com a ordem: Ana (peça 1).', porCausa: false, aviso: false },
    ];
    if (JSON.stringify(rows) !== JSON.stringify(wantTick)) problem(`o registro do Tick com o esbarrão: ${JSON.stringify(rows)}`);
    if (await ev(page, "!!window.__injetado || !!document.querySelector('#mesa-registro b, #mesa-registro img')")) problem('a anotação virou HTML no registro');
    // o aviso fica à vista no registro
    if (!(await ev(page, "(() => { const l = document.getElementById('mesa-registro'); const a = l.getBoundingClientRect(); const b = [...l.children].at(-1).getBoundingClientRect(); return b.top >= a.top - 1 && b.bottom <= a.bottom + 1; })()"))) problem('o aviso não está à vista no registro');
    await marked(page, 'o destaque do Tick', [1, 8]);
    // o Desfazer: o Tick e a consequência dele, de uma vez
    if (s.previaDesfazer !== 'Desfaz o Tick 2, com o esbarrão dele.') problem(`a prévia do Desfazer: ${JSON.stringify(s.previaDesfazer)}`);
    const { hash } = s;
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify({ v: 1, tipo: 'desfazer', evento: 32 }))})`);
    await settle(page);
    s = await ev(page, STATE);
    if (JSON.parse(s.respostas.at(-1)).recusa !== 'nao_e_o_ultimo') problem(`a recusa da prova não é a do último evento: ${s.respostas.at(-1)}`);
    if (s.registro.at(-1) !== `Recusado: desfaça antes “Ana (peça 1) esbarrou em ${PLACED_NAME} e parou”.` || s.hash !== hash) problem(`desfazer a causa antes: ${JSON.stringify(s.registro.at(-1))}`);
    await marked(page, 'depois de outra ação', []);
    await press(page, 'mesa-desfazer');
    await settle(page);
    s = await ev(page, STATE);
    if (s.intencoes.at(-1) !== '{"v":1,"tipo":"desfazer","evento":32,"ate":33}' || s.registro.at(-1) !== 'Desfeito o Tick 2, com o esbarrão dele.' || !s.previaDesfazer.startsWith(`Desfaz: ${PLACED_NAME} sai do mapa.`) || s.hashRefeito !== s.hash) problem(`desfazer o Tick com o esbarrão: ${JSON.stringify([s.intencoes.at(-1), s.registro.at(-1), s.previaDesfazer])}`);
    // fechar de novo, e o Esc tira o destaque
    await press(page, 'mesa-tick');
    await settle(page);
    await marked(page, 'o destaque de novo', [1, 8]);
    await ev(page, 'document.activeElement?.blur()');
    await escape(page);
    await marked(page, 'depois do Esc', []);
    return `evento ${(await ev(page, STATE)).seq}`;
  }

  // ------------------------------------------------------------ pôr uma peça (F7d)
  /** O painel como está na tela. */
  const panel = (page) => ev(page, `(() => { const g = (id) => document.getElementById('mesa-por' + id); return {
    aberto: !g('-painel').hidden, botao: g('').getAttribute('aria-expanded'), linha: g('-linha').hidden ? null : g('-linha-texto').textContent,
    achadas: g('-achadas').length, criatura: g('-achadas').value, ficha: g('-fichas').value, nome: g('-nome').value, lado: g('-lado').value, dono: g('-dono').value,
    donoPreso: g('-dono').disabled, escondida: g('-escondida').checked, alcance: !g('-alcance-linha').hidden, recado: g('-recado').textContent, foco: document.activeElement?.id }; })()`);
  const panelIs = async (page, why, want) => {
    let now = null;
    for (const end = Date.now() + 8000; Date.now() < end; await sleep(40)) { now = await panel(page); if (Object.entries(want).every(([k, v]) => now[k] === v)) return now; }
    problem(`${why}: o painel está em ${JSON.stringify(now)}, e devia estar em ${JSON.stringify(want)}`);
    return now;
  };
  const boardTap = async (page, x, y) => {
    const at = await point(page, `tela(${x}, ${y})`);
    if (!at) { problem(`o ponto (${x}, ${y}) está fora da tela`); return null; }
    const s = await hover(page, at);
    await tap(page, at);
    await settle(page);
    return s.previa;
  };
  const key = async (page, name) => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: name, code: name, windowsVirtualKeyCode: { Enter: 13, ArrowRight: 39, ArrowDown: 40, ArrowLeft: 37, ArrowUp: 38 }[name] });
    await frame(page);
  };

  if (viewer === 'pôr criatura') {
    const page = await openStep(4);
    if (!page) return '';
    const asked = () => ev(page, "performance.getEntriesByType('resource').filter((r) => r.name.includes('dados/mesa-bestiario.json')).length");
    if (await asked()) problem('a tela baixou o bestiário antes de o painel abrir');
    await panelIs(page, 'antes de abrir', { aberto: false, botao: 'false', linha: null });
    await press(page, 'mesa-por');
    const all = await panelIs(page, 'ao abrir', { aberto: true, botao: 'true', lado: '1', dono: '', escondida: true, alcance: false });
    if (!(await until(page, "document.getElementById('mesa-por-achadas').length > 300"))) problem(`o bestiário não encheu a lista: ${all.achadas} criaturas`);
    await setField(page, 'mesa-por-procurar', 'nada com este nome');
    await panelIs(page, 'a procura vazia', { achadas: 0, recado: 'Nenhuma criatura com esse nome.', nome: '' });
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'sem criatura', { aberto: true, linha: null, recado: 'Escreva o nome da peça.' });
    await setField(page, 'mesa-por-procurar', 'LÓBO');
    await panelIs(page, 'a procura', { achadas: 3, criatura: 'lobo', nome: 'Lobo', recado: '' });
    // os campos de texto seguem o tema: a letra e o fundo são os do site
    const colors = await ev(page, "(() => { const s = (e) => getComputedStyle(e); const box = document.getElementById('mesa-anotacao-texto'); return ['mesa-por-procurar', 'mesa-por-nome', 'mesa-por-lado'].every((id) => { const e = document.getElementById(id); return s(e).color === s(box).color && s(e).backgroundColor === s(box).backgroundColor && s(e).color !== s(e).backgroundColor; }); })()");
    if (!colors) problem('os campos do painel não têm as cores do tema');
    await ev(page, "document.getElementById('mesa-por-varias').checked = true");
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'armado', { aberto: false, botao: 'false', linha: 'Pondo Lobo. Clique no tabuleiro. Pelo teclado: as setas levam o ponto, e Enter põe. Esc desiste.', foco: 'mesa-tela' });
    await frame(page);
    const said = await boardTap(page, 300, 380);
    if (said?.ok !== true) problem(`a prévia do lobo: ${JSON.stringify(said)}`);
    let s = await ev(page, STATE);
    const wolf = s.pecas.find((p) => p.pos[0] === 300 && p.pos[1] === 380);
    if (s.pecas.length !== 4 || !wolf?.escondida) { problem(`o lobo não entrou escondido: ${JSON.stringify(s.pecas)}`); return ''; }
    if (s.registro.at(-1) !== `A peça ${wolf.id} é Lobo. Só você vê este nome.`) problem(`o registro da peça posta: ${JSON.stringify(s.registro.slice(-3))}`);
    if (JSON.parse(s.intencoes.at(-1)).origem?.id !== 'lobo') problem(`o pedido: ${s.intencoes.at(-1)}`);
    // a peça da criatura mostra a imagem dela, com o nome escondido do grupo; as outras seguem como eram
    const pictures = async (p = page) => Object.fromEntries((await ev(p, STATE)).pecas.map((q) => [q.id, q.imagem]));
    if (!(await until(page, `${STATE}.pecas.find((p) => p.id === ${wolf.id}).imagem === '${base}${WOLF}'`, 10000)) || Object.values(await pictures()).filter(Boolean).length !== 1) problem(`as imagens das peças: ${JSON.stringify(await pictures())}`);
    await photograph(page, 'mesa-tela', 'mestre-lobo');
    if (s.armado !== 'por') problem('com várias seguidas, o clique se desarmou');
    if (!(await panel(page)).linha?.startsWith('Pondo Lobo 2.')) problem(`o nome da segunda: ${JSON.stringify(await panel(page))}`);
    // a segunda só pelo teclado: o ponto parte do meio da vista, sem peça escolhida
    await away(page);
    let placed = null;
    for (let i = 0; i < 12 && !placed; i += 1) {
      await key(page, i % 2 ? 'ArrowDown' : 'ArrowRight');
      if ((await ev(page, STATE)).previa?.ok !== true) continue;
      await key(page, 'Enter');
      await settle(page);
      placed = (await ev(page, STATE)).pecas.length === 5;
    }
    if (!placed) { problem(`pelo teclado a peça não entrou: ${JSON.stringify((await ev(page, STATE)).previa)}`); return ''; }
    // a recusa no meio das várias: em cima do primeiro lobo
    const refused = await boardTap(page, 300, 380);
    if (refused?.ok !== false) problem(`a prévia em cima de outra peça: ${JSON.stringify(refused)}`);
    s = await ev(page, STATE);
    if (s.pecas.length !== 5 || s.armado === 'por' || !s.registro.at(-1).startsWith('Recusado: ')) problem(`a recusa: ${s.pecas.length} peças, armado ${s.armado}, ${JSON.stringify(s.registro.at(-1))}`);
    await panelIs(page, 'depois da recusa', { aberto: true, linha: null, criatura: 'lobo', nome: 'Lobo 3', recado: 'A peça não entrou. O motivo está no registro.' });
    // Esc com o clique armado traz o painel de volta, sem mandar nada
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'armado de novo', { aberto: false });
    const before = (await ev(page, STATE)).intencoes.length;
    await escape(page);
    await panelIs(page, 'depois do Esc', { aberto: true, linha: null, nome: 'Lobo 3', foco: 'mesa-por-armar' });
    await press(page, 'mesa-por');
    await panelIs(page, 'fechado pelo botão', { aberto: false, botao: 'false' });
    if ((await ev(page, STATE)).intencoes.length !== before) problem('desistir mandou um pedido');
    if ((await asked()) !== 1) problem(`o bestiário foi pedido ${await asked()} vezes`);
    // dois lobos no mapa, uma lista e uma imagem baixadas
    const seen = await pictureRequests(page);
    if (JSON.stringify(seen) !== JSON.stringify([LIST, WOLF]) || Object.values(await pictures()).filter(Boolean).length !== 2) problem(`com dois lobos: ${JSON.stringify([seen, await pictures()])}`);
    // o quadro da peça escolhida, debaixo do tabuleiro: abrir não tira o tabuleiro do lugar
    const sheetOf = () => ev(page, "(() => { const p = document.getElementById('mesa-peca'); return p.hidden ? null : Object.fromEntries([...p.querySelectorAll('dt')].map((e) => [e.textContent, e.nextElementSibling.textContent])); })()");
    const where = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.x, r.y + scrollY, r.width, r.height].join(); })()");
    await away(page);
    const still = await where();
    if ((await sheetOf()) !== null) problem('o quadro aparece sem peça escolhida');
    if (!(await choose(page, wolf.id))) return '';
    if ((await where()) !== still) problem('escolher a peça tirou o tabuleiro do lugar');
    const shown = await sheetOf();
    const want = { 'De onde veio': 'bestiário', 'O grupo vê': 'nenhum nome', 'Anda por Tick': '7,00 m no passo de batalha, 10,00 m no arranque e 16,00 m na corrida', Altura: '0,84 m', Alcance: '0,47 m', Ataques: 'Mordida (0,47 m)' };
    if (JSON.stringify(shown) !== JSON.stringify(want)) problem(`o quadro do lobo: ${JSON.stringify(shown)}`);
    const said3 = await ev(page, "document.getElementById('mesa-escolhida').textContent");
    if (said3 !== `Escolhida: Peça ${wolf.id} · Lobo · escondida.`) problem(`o rótulo do lobo: ${JSON.stringify(said3)}`);
    // o aviso de aliar com as intenções, só com a caixa marcada
    const warns = () => ev(page, "!document.getElementById('mesa-aliar-aviso').hidden");
    if (await warns()) problem('o aviso das intenções aparece com a caixa vazia');
    // nem ele tira o tabuleiro do lugar, em janela larga ou estreita
    for (const width of [820, 1024, 1280]) {
      await page.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
      await frame(page);
      const empty = await where();
      await ev(page, "document.getElementById('mesa-aliar-intencoes').click()");
      await frame(page);
      if (!(await warns())) problem(`em ${width} px, o aviso das intenções não aparece com a caixa marcada`);
      if ((await where()) !== empty) problem(`em ${width} px, o aviso das intenções tirou o tabuleiro do lugar: de ${empty} para ${await where()}`);
      await ev(page, "document.getElementById('mesa-aliar-intencoes').click()");
      await frame(page);
    }
    await away(page);
    // no telefone, nada do painel passa da tela, de onde quer que a peça venha, nem a linha do clique armado com nome comprido
    await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 812, deviceScaleFactor: 1, mobile: true });
    await press(page, 'mesa-por');
    const fits = async (why) => {
      await frame(page);
      const seen = await ev(page, "(() => { const all = [...document.querySelectorAll('#mesa-por-painel, #mesa-por-painel *:not(option), .mesa-por-linha')].map((e) => [e, e.getBoundingClientRect()]).filter(([, r]) => r.width > 0); return { quantos: all.length, fora: all.filter(([, r]) => r.right > 376 || r.left < -1).map(([e, r]) => `${e.tagName}#${e.id} ${Math.round(r.left)} a ${Math.round(r.right)}`) }; })()");
      if (!seen.quantos || seen.fora.length) problem(`no telefone, ${why}: ${JSON.stringify(seen)}`);
    };
    for (const from of ['ficha', 'improvisada', 'criatura']) {
      await press(page, `mesa-por-de-${from}`);
      await fits(`o painel com a ${from}`);
    }
    await setField(page, 'mesa-por-procurar', 'lobo');
    await setField(page, 'mesa-por-nome', 'M'.repeat(60));
    await press(page, 'mesa-por-armar');
    if ((await ev(page, STATE)).armado !== 'por') problem(`no telefone, o clique não se armou: ${JSON.stringify(await panel(page))}`);
    await fits('a linha do clique armado');
    await escape(page);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    return `${(await ev(page, STATE)).pecas.length} peças`;
  }

  if (viewer === 'ataques da ficha') {
    const page = await openStep(4);
    if (!page) return '';
    await press(page, 'mesa-por');
    if (!(await until(page, "document.getElementById('mesa-por-achadas').length > 300"))) problem('o bestiário não encheu a lista');
    if ((await ev(page, "document.getElementById('mesa-iniciativa-rolar').hidden")) !== true) problem('o botão de rolar aparece sem ninguém com números');
    await setField(page, 'mesa-por-procurar', 'lobo');
    const field = (peca, k) => `document.querySelector('#mesa-iniciativa-lista [data-peca="${peca}"] [data-k="${k}"]')`;
    // o que o Mestre digita antes de a peça entrar na lista fica
    await ev(page, `(() => { ${field(1, 'iniciativa')}.value = '12'; return true; })()`);
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 300, 380);
    let s = await ev(page, STATE);
    const wolf = s.pecas.find((p) => p.pos[0] === 300 && p.pos[1] === 380)?.id;
    if (!wolf) { problem(`o lobo não entrou: ${JSON.stringify(s.registro.slice(-2))}`); return ''; }
    if (!(await until(page, `${field(wolf, 'soma')}?.textContent === '1d6 + 5'`, 5000))) problem(`a conta da Iniciativa do lobo: ${JSON.stringify(await ev(page, `${field(wolf, 'soma')}?.textContent`))}`);
    if ((await ev(page, `${field(wolf, 'nome')}.textContent`)) !== `Peça ${wolf} · Lobo · escondida`) problem('a lista da Iniciativa não diz o nome do lobo');
    // os dois dados da prova caem em 4 e em 6: o desempate que copiasse o primeiro apareceria
    const throwDice = () => ev(page, "(() => { const real = Math.random, dice = [0.5, 0.9]; Math.random = () => dice.shift() ?? 0; try { document.getElementById('mesa-iniciativa-rolar').click(); } finally { Math.random = real; } return true; })()");
    const wolfRow = () => ev(page, `[${field(wolf, 'iniciativa')}.value, ${field(wolf, 'd6')}.value, ${field(wolf, 'soma')}.textContent]`);
    const rolls = async (why, typed, want) => {
      await ev(page, `(() => { [${field(wolf, 'iniciativa')}.value, ${field(wolf, 'd6')}.value] = ${JSON.stringify(typed)}; return true; })()`);
      await throwDice();
      const got = await wolfRow();
      if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${why}: ${JSON.stringify(got)}`);
    };
    // nada rola sozinho quando a peça entra
    if (JSON.stringify(await wolfRow()) !== JSON.stringify(['', '', '1d6 + 5'])) problem(`o lobo entrou com a Iniciativa rolada: ${JSON.stringify(await wolfRow())}`);
    // escreve pelo teclado, com o foco no campo
    const write = async (k, text) => {
      await focusField(page, field(wolf, k), { select: true });
      const key = text ? { key: text, text, code: text === '-' ? 'Minus' : `Digit${text}`, windowsVirtualKeyCode: text === '-' ? 189 : text.charCodeAt(0) } : { key: 'Backspace', code: 'Backspace', windowsVirtualKeyCode: 8 };
      for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', type === 'keyUp' ? { type, ...key, text: undefined } : { type, ...key });
    };
    // outra peça sai da lista e volta, na frente da linha em que o Mestre escreve: o foco e o "-" ficam, e a rolagem não os troca
    if (!(await choose(page, 2))) return '';
    await write('iniciativa', '-');
    const typing = async (why, pieces) => {
      const got = await ev(page, `(() => { const f = ${field(wolf, 'iniciativa')}; return [[...document.querySelectorAll('#mesa-iniciativa-lista > *')].map((e) => Number(e.dataset.peca)), document.activeElement === f, f.validity.badInput, ${field(1, 'iniciativa')}.value]; })()`);
      if (JSON.stringify(got) !== JSON.stringify([pieces, true, true, '12'])) problem(`${why}, com o Mestre no campo: ${JSON.stringify(got)}`);
    };
    await press(page, 'mesa-tirar');
    await settle(page);
    await typing('a peça 2 saiu', [1, 3, wolf]);
    await press(page, 'mesa-desfazer');
    await settle(page);
    await typing('a peça 2 voltou', [1, 2, 3, wolf]);
    await throwDice();
    await typing('a rolagem', [1, 2, 3, wolf]);
    if (JSON.stringify(await wolfRow()) !== JSON.stringify(['', '', '1d6 + 5'])) problem(`a rolagem trocou o que o Mestre escrevia: ${JSON.stringify(await wolfRow())}`);
    await write('iniciativa', '');
    await ev(page, 'document.activeElement.blur()');
    const before = await ev(page, STATE);
    // o que o Mestre digitou na peça que tem números fica, até o 0 do desempate
    await rolls('a Iniciativa digitada', ['15', ''], ['15', '', '1d6 + 5']);
    await rolls('o desempate digitado', ['', '0'], ['9', '0', '1d6 + 5, saiu 4']);
    const roll = async (why, want) => {
      await throwDice();
      const got = [...await wolfRow(), ...await ev(page, `[${field(wolf, 'iniciativa')}.validity.badInput, ${field(wolf, 'd6')}.validity.badInput]`)];
      if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${why}: ${JSON.stringify(got)}`);
    };
    // o "-", que o navegador lê como campo vazio, também fica
    await write('d6', '');
    await write('iniciativa', '-');
    await roll('o "-" na Iniciativa', ['', '', '1d6 + 5', true, false]);
    await write('iniciativa', '');
    await write('d6', '-');
    await roll('o "-" no desempate', ['9', '', '1d6 + 5, saiu 4', false, true]);
    // o total trocado à mão já não é o do dado
    await write('iniciativa', '7');
    if (JSON.stringify(await wolfRow()) !== JSON.stringify(['7', '', '1d6 + 5'])) problem(`o total trocado à mão: ${JSON.stringify(await wolfRow())}`);
    await write('iniciativa', '');
    await write('d6', '');
    await roll('a rolagem', ['9', '6', '1d6 + 5, saiu 4', false, false]);
    // o foco no campo rolou a página até a lista: o tabuleiro volta para a tela
    await show(page);
    // rolar só preenche a tela: nada sai antes de o Mestre confirmar
    await frame(page);
    s = await ev(page, STATE);
    if (s.intencoes.length !== before.intencoes.length || s.seq !== before.seq || s.esperando) problem(`a rolagem saiu da tela antes da hora: ${JSON.stringify(s.intencoes.slice(before.intencoes.length))}`);
    const rows = await ev(page, `[1, 2, 3, ${wolf}].map((p) => ['iniciativa', 'd6'].map((k) => document.querySelector('#mesa-iniciativa-lista [data-peca="' + p + '"] [data-k="' + k + '"]')?.value))`);
    if (JSON.stringify(rows) !== JSON.stringify([['12', ''], ['', ''], ['', ''], ['9', '6']])) problem(`as rolagens: ${JSON.stringify(rows)}`);
    await press(page, 'mesa-iniciativa');
    await settle(page);
    s = await ev(page, STATE);
    const sent = JSON.parse(s.intencoes.at(-1)).rolagens;
    if (JSON.stringify(sent?.map((r) => [r.peca, r.iniciativa, r.d6])) !== JSON.stringify([[1, 12, 0], [wolf, 9, 6]])) problem(`o pedido da Iniciativa: ${s.intencoes.at(-1)}`);
    // o lobo entra no Tick 2, 3 pontos atrás
    await press(page, 'mesa-tick');
    await settle(page);
    const options = () => ev(page, "(() => { const l = document.getElementById('mesa-acao-qual'), g = document.getElementById('mesa-acao-propria'); return g && [g.label, [...l.children].indexOf(g), [...g.children].map((o) => o.textContent)]; })()");
    // a lista encolheu com a entrada na luta: o tabuleiro de novo no meio da tela
    await show(page);
    if (!(await choose(page, wolf))) return '';
    if (JSON.stringify(await options()) !== JSON.stringify(['Desta peça', 1, ['Mordida (P 2, G 1, R 3)']])) problem(`os ataques do lobo: ${JSON.stringify(await options())}`);
    // na criatura, as armas do livro ficam atrás de um item só, até o Mestre o escolher
    const book = () => ev(page, "(() => { const g = document.getElementById('mesa-acao-livro'), l = document.getElementById('mesa-acao-qual'); return [getComputedStyle(g).display !== 'none', !g.previousElementSibling.hidden, l.value]; })()");
    const pick = (v) => ev(page, `(() => { const l = document.getElementById('mesa-acao-qual'); l.value = ${JSON.stringify(v)}; l.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    if (JSON.stringify(await book()) !== JSON.stringify([false, true, ''])) problem(`as armas do livro na criatura: ${JSON.stringify(await book())}`);
    await pick('livro');
    if (JSON.stringify(await book()) !== JSON.stringify([true, false, ''])) problem(`as armas do livro, abertas: ${JSON.stringify(await book())}`);
    // na peça sem ataque seu, a lista é inteira; de volta à criatura, as armas continuam abertas
    if (!(await choose(page, 2))) return '';
    if (JSON.stringify(await book()) !== JSON.stringify([true, false, ''])) problem(`as armas do livro na peça do jogador: ${JSON.stringify(await book())}`);
    if (!(await choose(page, wolf))) return '';
    if (JSON.stringify(await book()) !== JSON.stringify([true, false, ''])) problem(`as armas do livro, de volta à criatura: ${JSON.stringify(await book())}`);
    // o que rolar em cada um, com o alcance
    const BITE = '3d6; dano 1d6 +3 (P) · perf. 0';
    const toRoll = () => ev(page, "(() => { const l = document.getElementById('mesa-acao-rolagens'); return l.hidden ? null : [...l.children].map((r) => [r.textContent, r.getAttribute('aria-current')]); })()");
    if (JSON.stringify(await toRoll()) !== JSON.stringify([[`Mordida, 0,47 m: ${BITE}`, null]])) problem(`o que rolar: ${JSON.stringify(await toRoll())}`);
    // “Atacar com…”, no menu da peça, com ela escolhida ou não: o ataque fica posto, o foco vai para a lista, e nada sai
    await away(page);
    const count = (await ev(page, STATE)).intencoes.length;
    if (!(await gestures.fromMenu(page, await gestures.seek(page, `peca(${wolf})`, (n) => n.sob === wolf), 'Atacar com…'))) return '';
    // o segundo clique de um clique duplo não escolhe linha
    await sleep(600);
    const inner = await readMenu(page);
    const bite = inner?.rows.find((r) => r.text === 'Mordida');
    if (!bite || bite.off || bite.price !== '0,47 m') { problem(`o menu dos ataques: ${JSON.stringify(inner)}`); return ''; }
    await tap(page, bite);
    if (!(await until(page, "document.activeElement?.id === 'mesa-acao-qual' && document.activeElement.value === 'p0'", 3000))) problem(`depois de “Atacar com…”, o foco está em ${await ev(page, 'document.activeElement?.id')}`);
    if ((await toRoll())?.[0]?.[1] !== 'true') problem(`o ataque escolhido não está marcado: ${JSON.stringify(await toRoll())}`);
    s = await ev(page, STATE);
    if (s.escolhida !== wolf || s.intencoes.length !== count) problem(`“Atacar com…” mandou algo, ou não escolheu a peça: ${s.escolhida}, ${s.intencoes.length - count}`);
    // o painel, embaixo do tabuleiro, vem para a tela
    if (!(await until(page, "(() => { const r = document.getElementById('mesa-acao-qual').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; })()", 3000))) problem('o painel da ação não veio para a tela');
    if (process.env.FOTOS) (await import('node:fs')).writeFileSync(`${process.env.FOTOS}/atacar.png`, Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    if (!(await until(page, "document.getElementById('mesa-acao-previa').textContent.startsWith('Se declarar: ')", 3000))) problem('a Mordida não tem prévia');
    await press(page, 'mesa-acao-mandar');
    await settle(page);
    s = await ev(page, STATE);
    if (s.registro.at(-1) !== `Lobo declarou um ataque com Mordida: Preparo 2, Golpe 1, Recuperação 3.`) problem(`a declaração: ${JSON.stringify(s.registro.at(-1))}`);
    // no Tick do golpe, o registro diz o que rolar
    for (let i = 0; i < 2; i += 1) { await press(page, 'mesa-tick'); await settle(page); }
    s = await ev(page, STATE);
    if (!s.registro.includes(`Golpe de Lobo neste Tick: hora de rolar. Mordida: ${BITE}.`)) problem(`o golpe: ${JSON.stringify(s.registro.slice(-4))}`);
    // a peça que não veio do painel só tem as armas do livro; o foco no painel tinha rolado a página
    await show(page);
    await away(page);
    if (!(await choose(page, 1))) return '';
    if ((await options()) !== null) problem(`a peça 1 mostra ataques de outra: ${JSON.stringify(await options())}`);
    if ((await toRoll()) !== null) problem(`a peça 1 mostra o que outra rola: ${JSON.stringify(await toRoll())}`);
    await away(page);
    return `${s.registro.length} linhas`;
  }

  if (viewer === 'pôr ficha') {
    const page = await openStep(4);
    if (!page) return '';
    await press(page, 'mesa-por');
    await press(page, 'mesa-por-de-ficha');
    if (!(await until(page, "document.getElementById('mesa-por-fichas').length === 10"))) problem('as fichas da mesa não vieram');
    const labels = await ev(page, "[...document.getElementById('mesa-por-fichas').options].slice(1, 4).map((o) => o.textContent)");
    if (JSON.stringify(labels) !== JSON.stringify(['Ana · Ana · aprovado', 'Tomás · Ana · rascunho', 'Ficha sem nome · vaga · rascunho'])) problem(`as fichas na lista: ${JSON.stringify(labels)}`);
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'sem ficha', { aberto: true, linha: null });
    const sheet = (n) => `00000000-0000-4000-8000-0000000001${n}`;
    await setField(page, 'mesa-por-fichas', sheet('02'));
    await panelIs(page, 'a ficha do Tomás', { nome: 'Tomás', lado: '0', dono: '7', escondida: false, donoPreso: false });
    // peça escondida é sempre do Mestre, e a de jogador não entra escondida: a tela diz o que mudou junto
    await setField(page, 'mesa-por-escondida', true);
    await panelIs(page, 'escondida', { dono: '', recado: 'Peça escondida é sempre do Mestre: o dono passou a ser você.' });
    await setField(page, 'mesa-por-dono', '7');
    await panelIs(page, 'de jogador', { escondida: false, dono: '7', recado: 'Peça de jogador não entra escondida: ela vai entrar à vista.' });
    // a vaga não tem jogador
    await setField(page, 'mesa-por-fichas', sheet('03'));
    await panelIs(page, 'a vaga', { dono: '', donoPreso: true });
    // o nome escrito fica
    await setField(page, 'mesa-por-nome', 'Corvo');
    await setField(page, 'mesa-por-fichas', sheet('02'));
    await panelIs(page, 'o nome escrito', { nome: 'Corvo', dono: '7', donoPreso: false });
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 300, 380);
    const s = await ev(page, STATE);
    const sent = JSON.parse(s.intencoes.at(-1) ?? '{}');
    if (sent.origem?.id !== sheet('02') || sent.dono !== 7 || sent.escondida !== false || sent.nome !== 'Corvo') problem(`o pedido: ${s.intencoes.at(-1)}`);
    const want = [`A peça ${sent.peca} é Corvo. Só você vê este nome.`, 'A ficha não diz a altura; entrou 1,70 m.'];
    if (s.pecas.length !== 4 || !/^A ficha não diz a altura; entrou \d,\d\d m\.$/.test(s.registro.at(-1)) || s.registro.at(-2) !== want[0]) problem(`a ficha posta: ${s.pecas.length} peças, ${JSON.stringify(s.registro.slice(-3))}`);
    await panelIs(page, 'depois de pôr uma só', { aberto: false, linha: null });
    if (s.armado === 'por') problem('sem várias seguidas, o clique seguiu armado');
    return want[0];
  }

  if (viewer === 'pôr recusado') {
    const page = await openStep(4);
    if (!page) return '';
    await press(page, 'mesa-por');
    if (!(await until(page, "document.getElementById('mesa-por-achadas').length > 300"))) problem('o bestiário não encheu a lista');
    await setField(page, 'mesa-por-procurar', 'xorn');
    await panelIs(page, 'o xorn', { criatura: 'xorn', alcance: false });
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 300, 380);
    await panelIs(page, 'sem o alcance', { aberto: true, linha: null, alcance: true, nome: 'Xorn', foco: 'mesa-por-alcance', recado: 'O bestiário não diz o alcance desta criatura. Escreva o alcance e ponha de novo.' });
    await setField(page, 'mesa-por-alcance', '0');
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'o alcance torto', { aberto: true, recado: 'O alcance vai de 1 a 100.000 centímetros.' });
    await setField(page, 'mesa-por-alcance', '120');
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 300, 380);
    const s = await ev(page, STATE);
    if (new Set(s.pedidos).size !== 2 || JSON.parse(s.intencoes.at(-1)).alcance !== 120) problem(`o segundo pedido: ${JSON.stringify(s.pedidos)}, ${s.intencoes.at(-1)}`);
    const notes = s.registro.slice(-3);
    if (s.pecas.length !== 4 || JSON.stringify(notes) !== JSON.stringify(['A fonte não diz o alcance; vale o que você digitou.', 'Garras: a fonte não diz o alcance deste ataque.', 'Mordida: a fonte não diz o alcance deste ataque.'])) problem(`os avisos: ${s.pecas.length} peças, ${JSON.stringify(notes)}`);
    // a improvisada fora do limite nem sai da tela
    await press(page, 'mesa-por');
    await press(page, 'mesa-por-de-improvisada');
    await panelIs(page, 'a improvisada', { nome: 'Improvisada', alcance: false, escondida: true });
    await setField(page, 'mesa-por-destreza', '8');
    await press(page, 'mesa-por-armar');
    await panelIs(page, 'fora do limite', { aberto: true, recado: 'Raciocínio e Prontidão vão de 0 a 6, e a Destreza, de 1 a 7.' });
    if ((await ev(page, STATE)).intencoes.length !== 2) problem('a peça fora do limite saiu da tela');
    // o alcance digitado é da criatura que o pediu: a procura que a mantém o deixa, e a que a troca o tira
    await press(page, 'mesa-por-de-criatura');
    const reach = () => ev(page, "document.getElementById('mesa-por-alcance').value");
    if ((await reach()) !== '') problem(`trocar de origem deixou o alcance ${await reach()}`);
    await setField(page, 'mesa-por-procurar', 'xorn');
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 380, 380);
    await panelIs(page, 'outro xorn', { aberto: true, criatura: 'xorn', alcance: true });
    await setField(page, 'mesa-por-alcance', '120');
    await setField(page, 'mesa-por-procurar', 'xor');
    await panelIs(page, 'a mesma criatura', { criatura: 'xorn', alcance: true });
    if ((await reach()) !== '120') problem(`a procura que mantém a criatura deixou o alcance ${JSON.stringify(await reach())}`);
    await setField(page, 'mesa-por-procurar', 'lobo');
    await panelIs(page, 'da procura para o lobo', { criatura: 'lobo', alcance: false });
    if ((await reach()) !== '') problem(`o lobo ficou com o alcance ${await reach()}`);
    await press(page, 'mesa-por-armar');
    await frame(page);
    await boardTap(page, 380, 380);
    const end = await ev(page, STATE);
    const wolf = JSON.parse(end.intencoes.at(-1));
    if (end.pecas.length !== 5 || wolf.origem?.id !== 'lobo' || 'alcance' in wolf) problem(`o lobo depois do xorn: ${end.pecas.length} peças, ${end.intencoes.at(-1)}, ${JSON.stringify(end.registro.at(-1))}`);
    return `${notes.length} avisos`;
  }

  // ------------------------------------------------------------ o dono e o nome (tarefa 145, fatia 5)
  const owners = (page) => ev(page, "[...document.getElementById('mesa-por-dono').options].map((o) => [o.value, o.textContent])");
  const ownersAre = async (page, why, want) => {
    if (!(await until(page, `JSON.stringify([...document.getElementById('mesa-por-dono').options].map((o) => [o.value, o.textContent])) === ${JSON.stringify(JSON.stringify(want))}`, 8000))) problem(`${why}: a lista de donos é ${JSON.stringify(await owners(page))}, e não ${JSON.stringify(want)}`);
  };
  const namePanel = (page) => ev(page, "(() => { const g = (id) => document.getElementById(id); return { linha: !g('mesa-nome-linha').hidden, nome: g('mesa-nome').value, gravar: !g('mesa-nome-gravar').disabled, estado: g('mesa-anotacao-estado').textContent }; })()");
  const nameIs = async (page, why, want) => {
    let now = null;
    for (const end = Date.now() + 8000; Date.now() < end; await sleep(40)) { now = await namePanel(page); if (Object.entries(want).every(([k, v]) => now[k] === v)) return; }
    problem(`${why}: o nome está em ${JSON.stringify(now)}, e devia estar em ${JSON.stringify(want)}`);
  };
  const typeName = async (page, text) => {
    await ev(page, "(() => { const t = document.getElementById('mesa-nome'); t.focus({ preventScroll: true }); t.select(); return true; })()");
    if (text) await page.send('Input.insertText', { text });
    else await ev(page, "(() => { const t = document.getElementById('mesa-nome'); t.value = ''; t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
  };
  const labelOf = async (page) => ev(page, "document.getElementById('mesa-escolhida').textContent");

  if (viewer === 'dono e nome') {
    const page = await openStep(4);
    if (!page) return '';
    // o jogador 9 das provas saiu da mesa: não está na lista
    await ownersAre(page, 'ao abrir', [['', 'Mestre'], ['7', 'Ana'], ['8', 'Beto']]);
    await place(page, { side: 0, owner: 8, hidden: false }, [300, 380]);
    await settle(page);
    let s = await ev(page, STATE);
    const sent = JSON.parse(s.intencoes.at(-1));
    if (sent.origem?.tipo !== 'improvisada' || sent.dono !== 8) problem(`a peça do Beto saiu com o dono ${JSON.stringify(sent.dono)}`);
    // o corpo é o que o servidor de verdade dá a estes números
    const body = JSON.parse(s.respostas.at(-1)).eventos?.[0].corpo;
    const want = { ...PLACED_BODY, pos: [300, 380], lado: 0, dono: 8 };
    if (JSON.stringify(body) !== JSON.stringify(want)) problem(`o corpo da improvisada: ${JSON.stringify(body)}`);
    await back(page);
    if (!(await choose(page, 1))) return '';
    if ((await labelOf(page)) !== 'Escolhida: Peça 1 · Ana.') problem(`a peça da Ana aparece como ${JSON.stringify(await labelOf(page))}`);
    await press(page, 'mesa-anotar');
    // a peça de um jogador também tem nome, e o rótulo do Mestre diz os dois
    await nameIs(page, 'a peça do jogador', { linha: true, nome: '', gravar: false });
    if ((await ev(page, "document.querySelector('label[for=mesa-nome]').textContent")) !== 'Nome que o grupo inteiro vê') problem('o campo do nome não diz que o grupo inteiro o vê');
    await typeName(page, 'Corvo');
    await press(page, 'mesa-nome-gravar');
    await nameIs(page, 'o nome da peça do jogador', { nome: 'Corvo', gravar: false, estado: 'Corvo: os jogadores veem Corvo.' });
    if ((await labelOf(page)) !== 'Escolhida: Peça 1 · Corvo (Ana).') problem(`o rótulo da peça da Ana com nome: ${JSON.stringify(await labelOf(page))}`);
    await back(page);
    if (!(await choose(page, 3))) return '';
    await press(page, 'mesa-anotar');
    await nameIs(page, 'a peça do Mestre', { linha: true, nome: '', gravar: false });
    await typeName(page, '  Capitão  ');
    await nameIs(page, 'o nome escrito', { gravar: true });
    await press(page, 'mesa-nome-gravar');
    await nameIs(page, 'o nome gravado', { nome: 'Capitão', gravar: false, estado: 'Capitão: nome guardado. Os jogadores veem Capitão quando a peça está à vista deles.' });
    if ((await labelOf(page)) !== 'Escolhida: Peça 3 · Capitão.') problem(`o rótulo com o nome: ${JSON.stringify(await labelOf(page))}`);
    if (!(await ev(page, "document.getElementById('mesa-fita').textContent.includes('Capitão')"))) problem('a fita não mostra o nome');
    // o rótulo no tabuleiro também muda, sem esperar outro evento
    if (!(await until(page, "document.getElementById('mesa-rotulo-0').dataset.nome === 'Capitão'", 3000))) problem(`o rótulo no tabuleiro: ${JSON.stringify(await ev(page, "document.getElementById('mesa-rotulo-0').dataset.nome"))}`);
    // a improvisada mostra ao Mestre o que o jogador vê: a imagem do nome público, enquanto ele é o de uma criatura
    const image = (want) => until(page, `${STATE}.pecas.find((p) => p.id === 3).imagem === ${JSON.stringify(want)}`, 10000);
    if (!(await image(null))) problem('a improvisada mostra uma imagem com um nome que não é de criatura');
    await typeName(page, 'Xorn');
    await press(page, 'mesa-nome-gravar');
    if (!(await image(`${base}${XORN}`))) problem('a improvisada com o nome público do Xorn não mostra a imagem dele');
    await photograph(page, 'mesa-tela', 'mestre-xorn');
    await typeName(page, 'Capitão');
    await press(page, 'mesa-nome-gravar');
    if (!(await image(null))) problem('a improvisada com outro nome ainda mostra a imagem do Xorn');
    await nameIs(page, 'o nome de volta', { nome: 'Capitão', gravar: false });
    await typeName(page, 'é'.repeat(81));
    await nameIs(page, 'o nome longo demais', { gravar: false });
    // o rascunho não passa para outra peça
    await back(page);
    if (!(await choose(page, 1)) || !(await choose(page, 3))) return '';
    await press(page, 'mesa-anotar');
    await nameIs(page, 'de volta à peça 3', { nome: 'Capitão', gravar: false });
    await typeName(page, '');
    await press(page, 'mesa-nome-gravar');
    await nameIs(page, 'o nome oculto', { nome: '', estado: 'A peça 3: os jogadores não veem nome.' });
    s = await ev(page, STATE);
    if (s.intencoes.length !== 1) problem(`o nome virou intenção: ${s.intencoes.length}`);
    // o link: o navegador da prova pode não deixar copiar, e aí o registro o mostra
    await ev(page, "(() => { window.__copiado = null; navigator.clipboard.writeText = (t) => { window.__copiado = t; return Promise.resolve(); }; return true; })()");
    await press(page, 'mesa-link-jogador');
    const link = `${origin}${base}mesa/jogador/?id=${COMBAT_ID}`;
    if (!(await until(page, `${STATE}.registro.includes(${JSON.stringify(`Link do jogador copiado: ${link}`)})`, 5000)) || (await ev(page, 'window.__copiado')) !== link) problem(`o link copiado: ${JSON.stringify(await ev(page, 'window.__copiado'))}`);
    await ev(page, "(() => { navigator.clipboard.writeText = () => Promise.reject(new Error('não')); return true; })()");
    await press(page, 'mesa-link-jogador');
    if (!(await until(page, `${STATE}.registro.includes(${JSON.stringify(`O navegador não deixou copiar. O link do jogador é: ${link}`)})`, 5000))) problem('sem poder copiar, o link não aparece no registro');
    return `${(await owners(page)).length} donos`;
  }

  // ------------------------------------------------------------ a tela que se explica (tarefa 146)
  if (viewer === 'explica') {
    const page = await openStep(14);
    if (!page) return '';
    const label = () => ev(page, "document.getElementById('mesa-escolhida').textContent");
    const free = async (why) => {
      const s = await ev(page, STATE);
      if (s.escolhida !== null || (await label()) !== 'Nenhuma peça escolhida. Clique numa, ou feche o Tick.' || !(await ev(page, "document.getElementById('mesa-soltar').hidden"))) problem(`${why}: a peça ${s.escolhida} segue escolhida`);
    };
    // o ponteiro no chão, a `dx` cm da peça: a régua
    const ruler = async (id, dx, dy = 0) => {
      const p = (await ev(page, STATE)).pecas.find((q) => q.id === id);
      const at = await point(page, `tela(${p.pos[0] + dx}, ${p.pos[1] + dy})`);
      if (!at) { problem(`o ponto ao lado da peça ${id} está fora da tela`); return null; }
      await hover(page, at);
      await until(page, `!!${STATE}.previa`, 3000);
      return { at, previa: (await ev(page, STATE)).previa };
    };
    // escolher uma peça põe texto e um botão na barra: o tabuleiro não sai do lugar
    const board = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.y, r.height].join(); })()");
    const at = await board();
    if (!(await choose(page, 2))) return '';
    if ((await board()) !== at) problem(`escolher a peça tirou o tabuleiro do lugar: ${at} virou ${await board()}`);
    // nem numa janela mais estreita, onde a barra quebra de outro jeito
    for (const width of [1024, 768, 600, 420, 375]) {
      await page.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
      await back(page);
      if ((await ev(page, STATE)).escolhida !== 2) { problem(`em ${width} px a peça se soltou sozinha`); break; }
      const at = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.y + scrollY, r.height].join(); })()");
      const cut = await ev(page, "(() => { const e = document.getElementById('mesa-escolhida'), b = document.getElementById('mesa-soltar').getBoundingClientRect(), q = e.parentElement.getBoundingClientRect(); return e.scrollHeight > e.clientHeight + 1 || b.bottom > q.bottom + 1 || b.right > q.right + 1; })()");
      if (cut) problem(`em ${width} px o rótulo da peça escolhida sai cortado`);
      const held = await at();
      await press(page, 'mesa-soltar');
      await frame(page);
      if (!(await ev(page, "document.getElementById('mesa-soltar').hidden"))) problem(`em ${width} px a peça não se soltou`);
      if ((await at()) !== held) problem(`em ${width} px soltar a peça tirou o tabuleiro do lugar: ${held} virou ${await at()}`);
      // a escolha volta na largura de sempre: numa janela estreita a peça pode ficar fora do quadro
      await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
      await back(page);
      if (!(await choose(page, 2))) return '';
    }
    if ((await label()) !== 'Escolhida: Peça 2 · Beto · entra no Tick 2.') problem(`o rótulo de quem não entrou: ${JSON.stringify(await label())}`);
    // a fita já mostra a entrada: a coluna do nome fica sem ela, e nada sai cortado
    const rows = JSON.parse(await ev(page, "JSON.stringify([...document.querySelectorAll('#mesa-fita th.fita-quem')].map((e) => [e.textContent, e.scrollWidth > e.clientWidth]))"));
    if (JSON.stringify(rows) !== JSON.stringify([['Peça 1 · Ana', false], ['Peça 2 · Beto', false], ['Peça 3', false]])) problem(`os nomes na fita: ${JSON.stringify(rows)}`);
    let r = await ruler(2, -100);
    if (!r) return '';
    const early = 'Beto só entra na luta no Tick 2. Feche o Tick até chegar lá';
    if (r.previa?.ok !== false || r.previa.texto !== early) problem(`a régua de quem não entrou: ${JSON.stringify(r.previa)}`);
    await tap(page, r.at);
    await settle(page);
    let s = await ev(page, STATE);
    if (s.registro.at(-1) !== `Recusado: ${early}.`) problem(`a recusa de quem não entrou: ${JSON.stringify(s.registro.at(-1))}`);
    // soltar a peça, dos quatro jeitos; o primeiro com o foco numa caixa de marcar da barra
    const box = await ev(page, "(() => { const e = document.getElementById('mesa-marca'); e.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()");
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: box.x, y: box.y, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 });
    if ((await ev(page, 'document.activeElement?.id')) !== 'mesa-marca') problem('o clique na caixa não lhe deu o foco');
    await escape(page);
    await free('o Esc com o foco numa caixa de marcar');
    await back(page);
    const again = async () => choose(page, 2);
    if (!(await again())) return '';
    await tap(page, await point(page, 'peca(2)'));
    await free('o clique de novo na peça');
    if (!(await again())) return '';
    const floor = await point(page, 'tela(300, 700)');
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: floor.x, y: floor.y, button: 'right', clickCount: 1, buttons: type === 'mousePressed' ? 2 : 0 });
    await frame(page);
    // no chão, com a peça escolhida, há o que fazer: o menu abre e a peça continua escolhida
    if (!(await readMenu(page))) problem('o botão da direita no chão não abriu o menu');
    await escape(page);
    if ((await readMenu(page)) || (await ev(page, STATE)).escolhida !== 2) problem('o Esc do menu não o fechou, ou soltou a peça');
    // com uma ferramenta armada não há menu: ele a desarma
    await press(page, 'mesa-porta-mestre');
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: floor.x, y: floor.y, button: 'right', clickCount: 1, buttons: type === 'mousePressed' ? 2 : 0 });
    await frame(page);
    if ((await readMenu(page)) || (await ev(page, STATE)).armado) problem('o botão da direita com a ferramenta armada');
    await escape(page);
    await free('o Esc');
    if (!(await again())) return '';
    const corner = await ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return { x: r.x + 8, y: r.y + 8 }; })()");
    await tap(page, corner);
    await free('o clique fora do tabuleiro');
    if (!(await again())) return '';
    if (await ev(page, "document.getElementById('mesa-soltar').hidden")) problem('com uma peça escolhida o botão de soltar não aparece');
    await focusField(page, "document.getElementById('mesa-soltar')");
    await press(page, 'mesa-soltar');
    await free('o botão de soltar');
    if ((await ev(page, 'document.activeElement?.id')) !== 'mesa-tela') problem('o foco do botão que sumiu não voltou ao tabuleiro');
    if ((await ev(page, STATE)).intencoes.length !== 1) problem('soltar a peça mandou intenção');
    // a ordem: quanto cabe no Tick
    if (!(await choose(page, 1))) return '';
    r = await ruler(1, -120);
    if (!/^O caminho custa 1,\d\d m de movimento: pode chegar neste Tick, se nada barrar$/.test(r?.previa?.texto ?? '')) problem(`a régua da ordem curta: ${JSON.stringify(r?.previa)}`);
    r = await ruler(1, -340, 100);
    if (!/^O caminho custa \d,\d\d m de movimento, e neste Tick a peça gasta até 2,50 m$/.test(r?.previa?.texto ?? '')) problem(`a régua da ordem comprida: ${JSON.stringify(r?.previa)}`);
    // a porta 4 (a janela do canto) e a 1: longe para a peça, e o Mestre abre
    const door = await point(page, 'muro(4)');
    let h = await hover(page, door);
    if (!h.previa?.ok || h.previa.texto !== 'Clique para ir até a janela e abrir') problem(`a janela longe da peça: ${JSON.stringify(h.previa)}`);
    await press(page, 'mesa-porta-mestre');
    if ((await ev(page, STATE)).armado !== 'porta') problem('o botão "Porta pelo Mestre" não armou o clique');
    await away(page);
    h = await hover(page, door);
    if (h.previa?.texto !== 'Clique para abrir a janela: deixa ver e, pelo menu, passar') problem(`a janela pelo Mestre: ${JSON.stringify(h.previa)}`);
    await tap(page, door);
    await settle(page);
    s = await ev(page, STATE);
    if (JSON.parse(s.intencoes.at(-1)).peca !== null || !s.portas.find((d) => d.muro === 4)?.aberta || s.armado !== null || s.escolhida !== 1) problem(`a janela aberta pelo Mestre: ${s.intencoes.at(-1)}, ${JSON.stringify(s.portas)}, armado ${s.armado}, escolhida ${s.escolhida}`);
    if (s.registro.at(-1) !== 'Janela aberta: deixa ver e, pelo menu, passar.') problem(`a janela no registro: ${s.registro.at(-1)}`);
    // a ordem dada aparece na peça, e o botão dela a cancela
    r = await ruler(1, -120);
    if (!r) return '';
    await tap(page, r.at);
    await settle(page);
    s = await ev(page, STATE);
    if (JSON.stringify(s.ordens) !== '[1]') problem(`a ordem na tela: ${JSON.stringify(s.ordens)}`);
    await frame(page);
    // o botão só aparece na peça escolhida, sob o ponteiro ou com o foco do teclado, e não some no caminho até ele
    const stopAt = () => ev(page, `(() => { const b = document.querySelector('[data-parar="1"]'); if (!b) return null; const r = b.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; return document.elementFromPoint(x, y) === b && getComputedStyle(b.parentElement).opacity === '1' ? { x, y } : null; })()`);
    if (!(await stopAt())) problem('escolhida: o botão de parar não está à mão');
    await escape(page);
    await away(page);
    await frame(page);
    if (await stopAt()) problem('o botão de parar aparece numa peça que ninguém usa');
    if (!(await ev(page, "document.querySelector('.mesa-pendentes polyline').getAttribute('points')"))) problem('a linha da ordem sumiu com o botão');
    await ev(page, "document.querySelector('[data-parar=\"1\"]').focus()");
    await frame(page);
    if (!(await stopAt())) problem('com o foco do teclado, o botão de parar não aparece');
    await ev(page, 'document.activeElement.blur()');
    await frame(page);
    if (await stopAt()) problem('sem o foco, o botão de parar não some');
    const card = await point(page, 'peca(1)');
    if ((await hover(page, card)).sob !== 1) problem('o ponteiro não achou a peça 1');
    const stop = await stopAt();
    if (!stop) { problem('sob o ponteiro, o botão de parar não aparece'); return ''; }
    for (let k = 1; k <= 12; k++) {
      await hover(page, { x: card.x + (stop.x - card.x) * k / 12, y: card.y + (stop.y - card.y) * k / 12 });
      if (!(await stopAt())) { problem(`o botão de parar sumiu a ${k}/12 do caminho até ele`); return ''; }
    }
    await away(page);
    await frame(page);
    if (await stopAt()) problem('sem o ponteiro, o botão de parar não some');
    if (!(await choose(page, 1))) return '';
    await away(page);
    await frame(page);
    await tap(page, (await stopAt()) ?? stop);
    await settle(page);
    s = await ev(page, STATE);
    if (JSON.parse(s.intencoes.at(-1)).ordem?.pontos?.length !== 0 || s.ordens.length || s.registro.at(-1) !== 'Ana parou: não tem mais ordem.' || s.escolhida !== 1) problem(`parar a peça: ${JSON.stringify([s.intencoes.at(-1), s.ordens, s.registro.at(-1), s.escolhida])}`);
    // parar pelo teclado leva o foco ao tabuleiro, sem rolar a página
    r = await ruler(1, -120);
    if (!r) return '';
    await tap(page, r.at);
    await settle(page);
    await away(page);
    await frame(page);
    // o foco que o mouse deixa no botão, ao apertar nele e soltar fora, não o mantém à mostra
    const held = await stopAt();
    if (!held) { problem('com a ordem nova, o botão de parar não está à mão'); return ''; }
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: held.x, y: held.y, button: 'left', clickCount: 1, buttons: 1 });
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2, button: 'left', buttons: 1 });
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 2, y: 2, button: 'left', clickCount: 1, buttons: 0 });
    if (!(await ev(page, "document.activeElement?.getAttribute('data-parar') === '1'"))) problem('o mouse não deixou o foco no botão de parar');
    await ev(page, "document.getElementById('mesa-soltar').click()");
    await frame(page);
    if ((await ev(page, STATE)).escolhida !== null) problem('a peça continua escolhida');
    if (await stopAt()) problem('o foco deixado pelo mouse mantém o botão de parar à mostra');
    await ev(page, "document.activeElement.blur()");
    await ev(page, "document.querySelector('[data-parar=\"1\"]').focus()");
    const scroll = await ev(page, 'scrollY');
    await ev(page, "document.activeElement.click()");
    await settle(page);
    s = await ev(page, STATE);
    if (s.ordens.length || JSON.parse(s.intencoes.at(-1)).ordem?.pontos?.length !== 0) problem(`parar pelo teclado: ${JSON.stringify([s.intencoes.at(-1), s.ordens])}`);
    if (!(await ev(page, "document.activeElement?.tagName === 'CANVAS'"))) problem(`depois de parar pelo teclado, o foco está em ${await ev(page, 'document.activeElement?.outerHTML.slice(0, 80)')}`);
    if ((await ev(page, 'scrollY')) !== scroll) problem('parar pelo teclado rolou a página');
    // o Tick em que a única ordem é a de parar
    await press(page, 'mesa-tick');
    await settle(page);
    s = await ev(page, STATE);
    if (s.registro.at(-1) !== 'Tick 1 fechado: nenhuma peça andou.') problem(`o Tick com a ordem de parar: ${JSON.stringify(s.registro.at(-1))}`);
    // e o Tick sem ordem nenhuma
    await press(page, 'mesa-tick');
    await settle(page);
    s = await ev(page, STATE);
    if (s.registro.at(-1) !== 'Tick 2 fechado: nenhuma peça andou.') problem(`o Tick vazio: ${JSON.stringify(s.registro.at(-1))}`);
    // a porta aberta ao lado da peça escolhida: as linhas do menu dela, e o Shift no clique
    if (!(await choose(page, 1))) return '';
    await away(page);
    await frame(page);
    const leaf = await point(page, 'muro(1)');
    const doorMenu = async () => { await tap(page, leaf, 0, 'right'); return readMenu(page); };
    const pair = await doorMenu();
    if (JSON.stringify(pair?.rows.map((l) => [l.text, l.price, l.off, l.master])) !== JSON.stringify([['Fechar', '2 Ticks', false, false], ['Fechar depressa', '1 Tick, faz barulho', false, false], ['Golpear…', 'A peça não está no Tick do golpe', true, false], ['Fechar agora', null, false, true], ['Ajustar…', null, false, true]])) { problem(`o menu da porta: ${JSON.stringify(pair)}`); return ''; }
    await escape(page);
    const asked = async () => { await settle(page); const o = JSON.parse((await ev(page, STATE)).intencoes.at(-1)).ordem; return [o?.tipo, o?.muro, o?.acao, o?.pontos?.length].join(' '); };
    const told = (await hover(page, leaf)).previa?.texto;
    if (told !== 'Clique para fechar a porta em 2 Ticks. Com Shift, depressa: 1 Tick, com barulho') problem(`a prévia da porta na luta: ${JSON.stringify(told)}`);
    const over = async (modifiers) => { await away(page); await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: leaf.x, y: leaf.y, modifiers }); await frame(page); return (await ev(page, STATE)).previa?.texto; };
    const shifted = async () => { for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: leaf.x, y: leaf.y, modifiers: 8, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 }); await frame(page); };
    const quickly = await over(8);
    if (quickly !== 'Clique para fechar a porta depressa, neste Tick') problem(`a prévia da porta com Shift: ${JSON.stringify(quickly)}`);
    // com o caminho começado, Shift é sempre ponto, também sobre a porta; o clique comum e o menu seguem da porta
    const start1 = (await ev(page, STATE)).pecas.find((p) => p.id === 1).pos;
    const mark = async () => { for (const [dx, dy] of [[-60, 0], [0, 60], [0, -60], [60, 0]]) { const p = await point(page, `tela(${start1[0] + dx}, ${start1[1] + dy})`); if (p) await tap(page, p, 8); if ((await ev(page, STATE)).passagens.length) return true; } problem('nenhum ponto de passagem entrou ao lado da peça'); return false; };
    if (!(await mark())) return '';
    const sentBefore = (await ev(page, STATE)).intencoes.length;
    const pinned = await over(8);
    if (/porta/.test(pinned ?? '')) problem(`com o caminho começado, a prévia do Shift sobre a porta: ${JSON.stringify(pinned)}`);
    await shifted();
    s = await ev(page, STATE);
    if (s.intencoes.length !== sentBefore || !s.passagens.length) problem(`com o caminho começado, Shift na porta: ${JSON.stringify([s.intencoes.slice(sentBefore), s.passagens])}`);
    const bare = await over(0);
    if (bare !== 'Clique para fechar a porta em 2 Ticks') problem(`com o caminho começado, a prévia da porta: ${JSON.stringify(bare)}`);
    for (let i = 0; i < 9 && (await ev(page, STATE)).passagens.length; i += 1) await escape(page);
    for (const [why, act, want] of [['Shift + clique', shifted, 'fechar_depressa'], ['o clique', () => tap(page, leaf), 'fechar'], ['a linha Fechar', () => gestures.fromMenu(page, leaf, 'Fechar'), 'fechar'], ['a linha Fechar depressa', () => gestures.fromMenu(page, leaf, 'Fechar depressa'), 'fechar_depressa']]) {
      if (why !== 'Shift + clique' && !(await mark())) return '';
      await act();
      const got = await asked();
      if ((await ev(page, STATE)).passagens.length) problem(`${why} na porta deixou os pontos do caminho`);
      if (got !== `usar 1 ${want} 0`) problem(`${why} na porta mandou ${got}`);
      if (why === 'a linha Fechar depressa') break;
      await press(page, 'mesa-desfazer');
      await settle(page);
      await away(page);
      await frame(page);
    }
    // o Tick da Ação fecha a porta
    await press(page, 'mesa-tick');
    await settle(page);
    s = await ev(page, STATE);
    if (s.portas.find((d) => d.muro === 1)?.aberta !== false) problem(`a porta fechada depressa: ${JSON.stringify(s.portas)}`);
    await press(page, 'mesa-soltar');
    // a câmera: gira, aproxima com a roda, recarrega e volta ao mesmo lugar
    const where = () => ev(page, 'centelhaMesa.tela(300, 300)');
    const start = JSON.parse(await where());
    const mid = await point(page, 'tela(300, 700)');
    await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: mid.x, y: mid.y, button: 'left', clickCount: 1, buttons: 1 });
    for (const d of [20, 60, 90]) await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: mid.x + d, y: mid.y, button: 'left', buttons: 1 });
    await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: mid.x + 90, y: mid.y, button: 'left', clickCount: 1, buttons: 0 });
    await frame(page);
    const turned = JSON.parse(await where());
    const far = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
    // quantos pixels o ponto anda depende da altura do tabuleiro: um vinte avos dela já é giro, e não tremor
    const tall = await ev(page, "document.getElementById('mesa-tela').getBoundingClientRect().height");
    if (far(turned, start) < tall / 20) problem(`arrastar não girou a câmera: ${JSON.stringify([start, turned])}`);
    // a roda, depois de soltar o botão: também fica guardada
    const span = async () => { const [a, b] = await ev(page, '[centelhaMesa.tela(300, 300), centelhaMesa.tela(600, 300)]').then((v) => v.map((t) => JSON.parse(t))); return far(a, b); };
    const wide = await span();
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: mid.x, y: mid.y, deltaX: 0, deltaY: -200 });
    for (const end = Date.now() + 5000; Date.now() < end && Math.abs((await span()) - wide) < 1; await sleep(40));
    await frame(page);
    const near = await span();
    if (near < wide * 1.1) problem(`a roda não aproximou a câmera: ${wide} e ${near}`);
    const zoomed = JSON.parse(await where());
    await page.send('Page.reload');
    await sleep(300);
    if (!(await until(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 30000))) { problem('a página não reabriu'); return ''; }
    await frame(page);
    const after = JSON.parse(await where());
    if (!after || far(after, zoomed) > 8) problem(`depois de recarregar, a câmera está em ${JSON.stringify(after)}, e estava em ${JSON.stringify(zoomed)}`);
    const again2 = await span();
    if (Math.abs(again2 - near) > near * 0.04) problem(`depois de recarregar, a aproximação é ${again2}, e era ${near}`);
    if (!(await ev(page, "(() => { const d = document.querySelector('.mesa-ajuda'); return !!d && !d.open && d.querySelectorAll('li').length >= 6 && document.querySelectorAll('.mesa-legenda span').length === 4; })()"))) problem('a ajuda ou a legenda não está na página');
    return `evento ${s.seq}`;
  }

  // ------------------------------------------------------------ a rede (tarefa 136)
  // cada entrada tem o seu combate no servidor de mentira (as entradas rodam em abas ao mesmo tempo)
  const NET_ID = { 'rede cartão da peça': '00000000-0000-4000-8000-000000000197', 'rede passar dano': '00000000-0000-4000-8000-000000000196', 'rede vida': '00000000-0000-4000-8000-000000000195', 'rede imagem': '00000000-0000-4000-8000-000000000150', 'rede pedidos': '00000000-0000-4000-8000-000000000190', rede: '00000000-0000-4000-8000-000000000136', 'rede sem canal': '00000000-0000-4000-8000-000000000137', 'rede desfazer de outra tela': '00000000-0000-4000-8000-000000000177', 'rede canal que cai': '00000000-0000-4000-8000-000000000138', 'rede que volta': '00000000-0000-4000-8000-000000000180', 'rede entrada demorada': '00000000-0000-4000-8000-000000000182', 'rede das quedas do ensaio': '00000000-0000-4000-8000-000000000181', 'rede erro de gesto': '00000000-0000-4000-8000-000000000139', 'rede sem sinal de vida': '00000000-0000-4000-8000-000000000140', 'rede página antiga': '00000000-0000-4000-8000-000000000173', 'rede abre errado': '00000000-0000-4000-8000-000000000141', 'rede entrada recusada depois do ok': '00000000-0000-4000-8000-000000000142', 'rede pulso em silêncio': '00000000-0000-4000-8000-000000000143', 'rede anotação': '00000000-0000-4000-8000-000000000144', 'rede dono e nome': '00000000-0000-4000-8000-000000000146', 'rede encerrado': '00000000-0000-4000-8000-000000000149', 'rede declarar': '00000000-0000-4000-8000-000000000153', 'rede encerrar': '00000000-0000-4000-8000-000000000152', 'rede pôr': '00000000-0000-4000-8000-000000000174', 'rede pôr sem dados': '00000000-0000-4000-8000-000000000178', 'rede gestos': '00000000-0000-4000-8000-000000000179', 'rede duas abas': '00000000-0000-4000-8000-000000000198' }[viewer];
  const NO_REALTIME = 'Sem tempo real: a mesa confere a cada 30 s.';
  const fakeMesa = installFakeMesa(fakeAuth);
  let mock = null;
  const wait = (cond, ms = 10000) => (async () => { for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (cond()) return true; return cond(); })();
  const mark = (page, id) => ev(page, `(() => { const e = document.getElementById(${JSON.stringify(id)}); return e && !e.hidden ? e.textContent : null; })()`);
  // abre o combate de verdade no passo `upto` do roteiro; espera o canal entrar (a janela de 1,5 s depois do `ok`)
  const openNet = async (upto, { fast = false, beat = false, still = false, joined = true, plan = [], people = [], looks = {}, own = [], book = null, holdNames = false, looksDown = false, sockets = false, masterChannel = false } = {}) => {
    mock = fakeMesa.combat(NET_ID, upto, { master: ctx.session.scenario.access, people, looks, own, masterChannel });
    mock.planJoins(...plan);
    if (holdNames) mock.holdNames();
    mock.looksDown(looksDown);
    const page = await open(`?id=${NET_ID}`, { fast, beat, still, book, sockets });
    if (!(await until(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 30000))) {
      problem(`a mesa de verdade não abriu: ${JSON.stringify(await notice(page))}`);
      return null;
    }
    const s = await ev(page, STATE);
    if (!s.desenho) problem('o desenho não ligou');
    if (s.hash !== hashAt(upto)) problem(`o combate aberto pelo banco tem o hash ${s.hash}, e o replay da fixture dá ${hashAt(upto)}`);
    if (s.hashRefeito !== s.hash) problem(`o replay dos eventos do banco dá ${s.hashRefeito}, e a tela tem ${s.hash}`);
    if (s.seq !== mock.seq) problem(`a tela está no evento ${s.seq}, e o banco no ${mock.seq}`);
    if (joined) {
      if (!(await wait(() => mock.liveSockets === 1, 15000))) problem(`o canal não entrou: ${JSON.stringify(mock.joins)}`);
      await sleep(1900);
    }
    await ev(page, "document.getElementById('mesa-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    return page;
  };
  // outra tela fez o passo `n`: o que chega pelo canal (ou pelo pulso) tem de levar a tela ao hash da fixture
  const arrives = async (page, n, why, ms = 10000, { lines = true } = {}) => {
    const before = await ev(page, STATE);
    const events = linesOf(STEPS[n].resposta.eventos);
    mock.external(n);
    const ok = await until(page, `(() => { const s = ${STATE}; return !!s && s.hash === ${JSON.stringify(hashAt(n))} && !s.esperando && !s.animando; })()`, ms);
    const s = await ev(page, STATE);
    if (!ok) { problem(`${why}: a tela não chegou ao hash ${hashAt(n)} (está em ${s.hash}, evento ${s.seq})`); return s; }
    if (s.hashRefeito !== s.hash) problem(`${why}: o replay da tela dá ${s.hashRefeito}, e a tela tem ${s.hash}`);
    if (lines && grew(before, s) !== events) problem(`${why}: o registro ganhou ${grew(before, s)} linhas, e eram ${events}`);
    if (s.seq !== mock.seq) problem(`${why}: a tela está no evento ${s.seq}, e o banco no ${mock.seq}`);
    if (s.foraDePasso) problem(`${why}: a tela diz que saiu do passo do servidor`);
    return s;
  };

  /** Depois do aviso nenhum gesto sai: nem pedido ao servidor, nem intenção na tela, e o registro repete a frase. */
  const stopped = async (page, why, phrase) => {
    const [calls, notes, was] = [mock.calls.length, mock.noteCalls.length + mock.nameCalls, await ev(page, STATE)];
    await press(page, 'mesa-tick');
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[16].intencao))})`);
    await sleep(600);
    const s = await ev(page, STATE);
    if (mock.calls.length !== calls || mock.noteCalls.length + mock.nameCalls !== notes || s.intencoes.length !== was.intencoes.length) problem(`${why}: saiu pedido depois do aviso (${mock.calls.length - calls} na mesa, ${s.intencoes.length - was.intencoes.length} na tela)`);
    if (s.registro.length !== was.registro.length + 2 || s.registro.at(-1) !== phrase) problem(`${why}: o gesto barrado diz ${JSON.stringify(s.registro.slice(-2))}`);
  };

  if (viewer === 'rede') {
    const page = await openNet(13);
    if (!page) return '';
    const modeNote = await mark(page, 'mesa-modo');
    if (!modeNote?.startsWith('Combate da mesa.')) problem(`o aviso do combate de verdade é ${JSON.stringify(modeNote)}`);
    if ((await mark(page, 'mesa-rede')) !== null) problem(`o aviso do canal aparece com o canal de pé: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    const access = ctx.session.scenario.access;
    const joins = mock.joins;
    if (joins.length !== 1 || joins[0].topic !== `realtime:combate:${NET_ID}:jogadores` || joins[0].token !== access || joins[0].private !== true || joins[0].plan !== 'ok') problem(`a entrada no canal: ${JSON.stringify(joins.map((j) => ({ ...j, token: j.token === access ? 'o da sessão' : '?' })))}`);
    if (JSON.stringify(mock.reads.slice(0, 2)) !== JSON.stringify(['visao', 'eventos:0'])) problem(`as leituras ao abrir: ${JSON.stringify(mock.reads)}`);
    // os passos do Mestre pela função: o token, o id e o corpo byte a byte
    const calls = (from) => mock.calls.slice(from);
    const checkCall = (c, s, n) => {
      if (c.token !== access) problem(`passo ${n}: a função recebeu outro token`);
      if (c.combat !== NET_ID) problem(`passo ${n}: a função recebeu o combate ${c.combat}`);
      if (c.id !== s.pedidos.at(-1)) problem(`passo ${n}: o id da função ${c.id} não é o do pedido ${s.pedidos.at(-1)}`);
      if (c.body !== JSON.stringify(STEPS[n].intencao)) problem(`passo ${n}: a função recebeu ${c.body}`);
    };
    let n0 = mock.calls.length;
    let s = await viaText(page, 14);
    if (s) checkCall(mock.calls[n0], s, 14);
    // a ordem do jogador (passo 15) chega de outra tela, pelo canal, e a leitura pede só o que falta
    const seq14 = (await ev(page, STATE)).seq;
    s = await arrives(page, 15, 'a ordem do jogador (passo 15)');
    if (mock.reads.at(-1) !== `eventos:${seq14}`) problem(`a leitura depois do aviso foi ${mock.reads.at(-1)}, e a tela estava no evento ${seq14}`);
    // o aviso do nome e da arte não é lote: a tela não vai ao banco por ele
    const readsBefore = mock.reads.length;
    mock.emitOther('aparencia');
    await sleep(900);
    if (mock.reads.length !== readsBefore) problem(`o aviso de aparência fez a tela ler o banco: ${JSON.stringify(mock.reads.slice(readsBefore))}`);
    for (const n of [16, 17, 18, 19]) {
      n0 = mock.calls.length;
      s = await viaText(page, n);
      if (s) checkCall(mock.calls[n0], s, n);
    }
    // o 503 repete o pedido com o mesmo id, e o servidor o responde uma vez
    n0 = mock.calls.length;
    mock.failNext('503');
    s = await viaText(page, 22);
    if (s) {
      const c = calls(n0);
      if (c.length !== 2 || c[0].id !== c[1].id || c[0].body !== c[1].body || c[0].fault !== '503' || c[1].fault !== null) problem(`o 503: ${JSON.stringify(c.map((x) => [x.id, x.fault]))}`);
      if (c.length && s.pedidos.at(-1) !== c[0].id) problem('o pedido repetido não tem o id do pedido da tela');
    }
    // a recusa do motor (passo 23): a frase no registro, nada muda (o `step` confere)
    await viaText(page, 23);
    // o 401: a frase, nada muda, e a mesma ação funciona logo depois
    const before = await ev(page, STATE);
    n0 = mock.calls.length;
    mock.failNext('401');
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[24].intencao))})`);
    await settle(page);
    s = await ev(page, STATE);
    if (s.registro.at(-1) !== 'Sem resposta da mesa: a sessão acabou ou não vale mais, entre de novo.') problem(`o registro depois do 401: ${JSON.stringify(s.registro.at(-1))}`);
    if (s.hash !== before.hash || s.seq !== before.seq) problem('o 401 mudou o estado da tela');
    if (mock.calls.length - n0 !== 1) problem(`o 401 foi repetido: ${mock.calls.length - n0} chamadas`);
    await viaText(page, 24);
    // a resposta que se perde: o mesmo id devolve os mesmos eventos, e o evento entra uma vez
    n0 = mock.calls.length;
    mock.failNext('lost');
    s = await viaText(page, 25);
    if (s) {
      const c = calls(n0);
      if (c.length !== 2 || c[0].id !== c[1].id || c[0].fault !== 'lost') problem(`a resposta perdida: ${JSON.stringify(c.map((x) => [x.id, x.fault]))}`);
      if (mock.seq !== s.seq) problem(`depois da resposta perdida a tela está no evento ${s.seq}, e o banco no ${mock.seq}`);
    }
    // o passo 30 e o 31 chegam de outra tela
    await arrives(page, 30, 'a peça escondida (passo 30)');
    await arrives(page, 31, 'a peça mostrada (passo 31)');
    // duas respostas perdidas: a tela diz, e a conferência traz o evento que o servidor gravou
    mock.skipTo(32);
    n0 = mock.calls.length;
    const lines = (await ev(page, STATE)).registro.length;
    // sem aviso do canal (o que o Mestre faz longe da vista dos jogadores não gera mensagem): só a conferência traz
    mock.quiet(true);
    mock.failNext('lost');
    mock.failNext('lost');
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[32].intencao))})`);
    await settle(page);
    const arrived = await until(page, `(() => { const s = ${STATE}; return s.hash === ${JSON.stringify(hashAt(32))}; })()`, 10000);
    s = await ev(page, STATE);
    if (!arrived) problem(`depois das duas respostas perdidas a tela está em ${s.hash}, e o servidor em ${hashAt(32)}`);
    const c = calls(n0);
    if (c.length !== 2 || c[0].id !== c[1].id) problem(`as duas respostas perdidas: ${JSON.stringify(c.map((x) => [x.id, x.fault]))}`);
    if (s.registro.length !== lines + 2 || !s.registro.at(-2).startsWith('Sem resposta da mesa: sem conexão com a mesa.')) problem(`o registro depois das respostas perdidas: ${JSON.stringify(s.registro.slice(lines))}`);
    // a resposta que chega com buraco: o 34 (aliar) entra no servidor sem aviso do canal, e a resposta do 37 traz o
    // evento 21 com o 20 faltando; a tela a guarda, pede a conferência na hora e põe os dois na ordem, sem frase de erro
    const gapFrom = (await ev(page, STATE)).registro.length;
    mock.external(34);
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[37].intencao))})`);
    await settle(page);
    const closed = await until(page, `(() => { const s = ${STATE}; return s.hash === ${JSON.stringify(hashAt(37))}; })()`, 8000);
    s = await ev(page, STATE);
    if (!closed) problem(`o buraco de número não foi fechado: a tela está em ${s.hash}, evento ${s.seq}, e o servidor em ${hashAt(37)}`);
    const gapLines = s.registro.slice(gapFrom);
    if (JSON.stringify(gapLines) !== JSON.stringify(['A peça 4 se aliou ao grupo, sem as intenções.', 'A peça 4 se escondeu, sem marca.'])) problem(`o registro do buraco: ${JSON.stringify(gapLines)}`);
    if (s.hashRefeito !== s.hash || s.seq !== mock.seq) problem(`o fim da rede: refeito ${s.hashRefeito}, tela ${s.hash}, evento ${s.seq}, banco ${mock.seq}`);
    if (mock.problems.length) problem(`o servidor de mentira recebeu o que não esperava: ${JSON.stringify(mock.problems)}`);
    await away(page);
    return `${mock.calls.length} chamadas, evento ${s.seq}, hash ${s.hash}`;
  }

  if (viewer === 'rede desfazer de outra tela') {
    const page = await openNet(76);
    if (!page) return '';
    const before = await ev(page, STATE);
    const nine = (s) => s.pecas.find((p) => p.id === 9);
    const placed = await arrives(page, 77, 'a peça posta escondida (passo 77)');
    if (!nine(placed)?.escondida) problem('passo 77: a peça 9 não chegou escondida');
    if (STEPS[78].resposta.eventos.map((e) => e.tipo).join() !== 'desfeito,desfeito') problem('passo 78: a fixture não traz os dois `desfeito`');
    const s = await arrives(page, 78, 'o desfazer da peça posta escondida (passo 78)');
    if (nine(s)) problem('passo 78: a peça 9 ainda está no mapa');
    if (s.pecas.length !== before.pecas.length || s.desfazivel !== before.desfazivel) problem(`passo 78: ${s.pecas.length} peças e o Desfazer no ${s.desfazivel}, e antes eram ${before.pecas.length} e o ${before.desfazivel}`);
    if (mock.calls.length) problem(`a tela que não pediu nada chamou a função ${mock.calls.length} vezes`);
    if (mock.problems.length) problem(`o servidor de mentira recebeu o que não esperava: ${JSON.stringify(mock.problems)}`);
    await away(page);
    return `evento ${s.seq}, hash ${s.hash}`;
  }

  if (viewer === 'rede pedidos') {
    const c = installFakePetitions(fakeAuth).of(NET_ID);
    const points = [[300, 300], [500, 300]];
    c.list = MASTER_PETITIONS.map((p, i) => ({ ...p, ponto: points[i] }));
    const free = holdAnswers(c);
    const page = await openNet(13);
    if (!page) return '';
    return checkMasterAsks({ page, kit: masterGestures({ problem }), c, points, free, sent: async () => (await ev(page, STATE)).intencoes.length, problem });
  }

  if (viewer === 'rede anotação') {
    const CANARY = 'canario-143-so-do-mestre';
    const other = `${CANARY} de outra tela`;
    const page = await openNet(46, { still: true });
    if (!page) return '';
    const master = ctx.session.scenario.access;
    // a anotação que outra tela gravou depois de a página abrir aparece ao abrir o painel
    mock.noteElsewhere(3, other);
    if (!(await choose(page, 3))) return '';
    await press(page, 'mesa-anotar');
    await noteIs(page, 'a anotação de outra tela', { aberto: true, texto: other, botao: 'Nome e anotação (tem)' });
    await back(page);
    if (!(await choose(page, 7))) return '';
    await press(page, 'mesa-anotar');
    // o texto tem marcação de propósito: no pacote publicado ele também entra como texto, nunca como HTML
    const text = `${CANARY}: ataca <b>"quem"</b> encostar <img src=x onerror="window.__injetado=1">\nação`;
    const noHtml = async (tab, why) => { if (await ev(tab, "!!window.__injetado || !!document.querySelector('#mesa-registro b, #mesa-registro img')")) problem(`${why}: a anotação virou HTML`); };
    await typeNote(page, text);
    // o servidor recusa; depois a rede cai uma vez, e o mesmo texto vai de novo
    mock.failNote('demais');
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'a recusa do servidor', { estado: 'A peça 7: a mesa não gravou: o combate já tem anotações demais, apague uma antes.', texto: text, gravar: true });
    mock.failNote('network');
    await press(page, 'mesa-anotacao-gravar');
    await noteIs(page, 'gravada na segunda tentativa', { estado: 'A peça 7: anotação gravada.', apagar: true });
    const calls = mock.noteCalls;
    if (calls.length !== 3 || calls.some((c) => c.piece !== 7 || c.body !== text || c.token !== master)) problem(`as chamadas da anotação: ${JSON.stringify(calls.map((c) => [c.piece, c.body, c.fault, c.token === master]))}`);
    if (mock.calls.length || mock.frames.length) problem(`a anotação virou intenção ou mensagem: ${mock.calls.length} e ${mock.frames.length}`);
    await press(page, 'mesa-anotar');
    // o Tick com `avisos: null`: os eventos entram e o aviso discreto fica à vista. O canal avisa, e a conferência pede de
    // antes do esbarrão: o aviso dele vem, o discreto sai e nenhum evento se repete
    mock.quiet(true);
    mock.failNotices();
    const lines = (await ev(page, STATE)).registro.length;
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[47].intencao))})`);
    await settle(page);
    let s = await ev(page, STATE);
    if (JSON.parse(s.respostas.at(-1)).avisos !== null) problem('a resposta da prova não veio com avisos: null');
    if (s.registro.length !== lines + 3 || s.hash !== hashAt(47)) problem(`os eventos da resposta com avisos: null: ${JSON.stringify(s.registro.slice(lines))}, hash ${s.hash}`);
    await noteIs(page, 'o aviso de que os avisos não se leram', { avisos: true });
    await marked(page, 'sem o aviso lido', []);
    const line = `Aviso: a peça 1 esbarrou na peça 7 (peça escondida): ${text}`;
    mock.emitOther('lote');
    if (!(await until(page, `${STATE}.registro.includes(${JSON.stringify(line)})`, 8000))) problem(`o aviso não veio na conferência: ${JSON.stringify((await ev(page, STATE)).registro.slice(lines))}`);
    await noteIs(page, 'os avisos lidos', { avisos: false });
    if (mock.reads.at(-1) !== 'eventos:30') problem(`a conferência não pediu de antes do esbarrão: ${JSON.stringify(mock.reads)}`);
    s = await ev(page, STATE);
    if (s.registro.length !== lines + 4 || s.hash !== hashAt(47) || s.hashRefeito !== s.hash || s.seq !== mock.seq) problem(`depois do aviso: ${JSON.stringify(s.registro.slice(lines))}, hash ${s.hash}, evento ${s.seq}`);
    await marked(page, 'o destaque da conferência', [1, 7]);
    await noHtml(page, 'o aviso da conferência');
    // lido o aviso, a conferência volta a pedir só o que falta
    const n0 = mock.reads.length;
    mock.emitOther('lote');
    if (!(await wait(() => mock.reads.length > n0, 8000)) || mock.reads.at(-1) !== 'eventos:31') problem(`a leitura depois do aviso: ${JSON.stringify(mock.reads.slice(n0))}`);

    // o esbarrão que chega de outra tela, pelo canal, traz o aviso junto com o evento
    await page.send('Page.navigate', { url: 'about:blank' });
    const two = await openNet(46);
    if (!two) return '';
    mock.noteElsewhere(7, text);
    // a mesa muda com o menu aberto: ele fica, e a linha escolhida não manda nada
    const target = (await choose(two, 3)) && await gestures.seek(two, 'peca(1)', (q) => q.sob === 1);
    if (target) await tap(two, target, 0, 'right');
    if (!(await readMenu(two))) problem('o menu da peça 1 não abriu');
    s = await arrives(two, 47, 'o esbarrão de outra tela (passo 47)', 10000, { lines: false });
    const asked0 = s.intencoes.length;
    if (!(await readMenu(two))) problem('o Tick de outra tela fechou o menu');
    await gestures.pickLine(two, 'Seguir');
    s = await ev(two, STATE);
    if (s.intencoes.length !== asked0 || s.registro.at(-1) !== STALE) problem(`a linha de um menu velho: ${JSON.stringify([s.intencoes.slice(asked0), s.registro.at(-1)])}`);
    s = { ...s, registro: s.registro.slice(0, -1) };
    if (JSON.stringify(s.registro.slice(-3)) !== JSON.stringify(['Por causa disso: a peça 1 esbarrou na peça 7 e parou.', line, 'Segue com a ordem: a peça 1.'])) problem(`o registro do esbarrão de outra tela: ${JSON.stringify(s.registro)}`);
    await marked(two, 'o destaque do esbarrão de outra tela', [1, 7]);
    await noHtml(two, 'o aviso do esbarrão de outra tela');
    if (mock.frames.length !== 1 || mock.frames.some((f) => f.includes(CANARY))) problem(`as mensagens do canal: ${JSON.stringify(mock.frames)}`);

    // o canário: o texto só saiu do navegador do Mestre nos três pedidos de gravar
    const out = fakeAuth.requests.filter((r) => r.token === master && JSON.stringify([r.path, r.query, r.body]).includes(CANARY));
    if (out.length !== 3 || out.some((r) => r.query?.acao !== 'anotacao')) problem(`o texto da anotação saiu em ${out.length} pedidos: ${JSON.stringify(out.map((r) => [r.path, r.query?.acao]))}`);
    // a conta de um jogador no mesmo combate: nada abre, e nada da anotação chega a ela
    // (a sessão da prova se grava uma vez por contexto: a do Mestre sai antes)
    await ev(two, 'localStorage.clear()');
    await two.send('Page.navigate', { url: 'about:blank' });
    ctx.session = { scenario: fakeAuth.register({ user: fakeUser('Bia') }), kind: 'valida' };
    const player = await open(`?id=${NET_ID}`);
    if (!(await until(player, "document.getElementById('mesa-aviso')?.textContent === 'O combate não abriu: este combate não existe, ou você não é o Mestre dele.'"))) problem(`a conta do jogador vê ${JSON.stringify(await notice(player))}`);
    const shown = await ev(player, "document.documentElement.outerHTML + (window.centelhaMesa ? window.centelhaMesa.estado() : '')");
    if (shown.includes(CANARY) || shown.includes('esbarrou em')) problem('a página do jogador mostra a anotação');
    // nem perguntando direto ao servidor, com o token dele
    const asked = await ev(player, `(async () => { const m = (n) => document.querySelector('meta[name="' + n + '"]').content; const headers = { Authorization: 'Bearer ${ctx.session.scenario.access}', apikey: m('centelha-supabase-anon'), 'Content-Type': 'application/json' }; const out = []; for (const [n, a] of [['grid_anotacoes_do_mestre', {}], ['grid_pecas_do_mestre', {}], ['grid_eventos_com_avisos', { p_seq: 0, p_limite: 200 }]]) { const r = await fetch(m('centelha-supabase-url') + '/rest/v1/rpc/' + n, { method: 'POST', headers, body: JSON.stringify({ p_combate: '${NET_ID}', ...a }) }); out.push([r.status, await r.text()]); } return out; })()`);
    if (asked.length !== 3 || asked.some(([st, body]) => st !== 500 || !body.includes('P0002') || body.includes(CANARY))) problem(`o servidor respondeu ao jogador: ${JSON.stringify(asked)}`);
    if (mock.problems.length) problem(`o servidor de mentira recebeu o que não esperava: ${JSON.stringify(mock.problems)}`);
    return `${out.length} pedidos de gravar, evento ${s.seq}`;
  }

  if (viewer === 'rede dono e nome') {
    const HTML = '<img src=x onerror="window.__injetado=1">Beto';
    // na lista e nos rótulos o nome aparece cortado em 40 letras; gravado, fica inteiro
    const SHOWN = `${HTML.slice(0, 40)}…`;
    const page = await openNet(4, { still: true, people: [['Ana', true], [HTML, true], ['Caio', false]], looks: { 3: { nome: { modo: 'proprio', texto: 'Lobo' }, arte: { modo: 'outra', ref: 'x.webp' } } } });
    if (!page) return '';
    await ownersAre(page, 'a lista do banco', [['', 'Mestre'], ['1', 'Ana'], ['2', SHOWN]]);
    if (await ev(page, '!!window.__injetado')) problem('o nome da conta virou HTML');
    if (!(await choose(page, 3))) return '';
    if ((await labelOf(page)) !== 'Escolhida: Peça 3 · Lobo.') problem(`o nome do banco: ${JSON.stringify(await labelOf(page))}`);
    // outra tela troca o nome: aparece ao abrir o painel
    mock.looks.set(3, { nome: { modo: 'proprio', texto: 'Loba' }, arte: { modo: 'outra', ref: 'x.webp' } });
    await press(page, 'mesa-anotar');
    await nameIs(page, 'o nome de outra tela', { linha: true, nome: 'Loba' });
    await typeName(page, HTML);
    await press(page, 'mesa-nome-gravar');
    await nameIs(page, 'o nome gravado', { nome: HTML, estado: `${SHOWN}: nome guardado. Os jogadores veem ${SHOWN} quando a peça está à vista deles.` });
    if (JSON.stringify(mock.looks.get(3)) !== JSON.stringify({ nome: { modo: 'proprio', texto: HTML }, arte: { modo: 'outra', ref: 'x.webp' } })) problem(`o que a função recebeu: ${JSON.stringify(mock.looks.get(3))}`);
    if (await ev(page, '!!window.__injetado')) problem('o nome da peça virou HTML');
    // a peça de que o banco recusa o nome: a frase dele
    await typeName(page, 'a\u0001b');
    await ev(page, "(() => { const t = document.getElementById('mesa-nome'); t.value = 'a\\u0001b'; t.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
    await press(page, 'mesa-nome-gravar');
    await nameIs(page, 'a recusa', { estado: `${SHOWN}: a mesa não gravou: o nome não leva caractere de controle.` });
    // quem entrou na mesa agora aparece ao abrir a lista
    mock.people.push(['Duda', true]);
    await press(page, 'mesa-por');
    await ownersAre(page, 'quem entrou depois', [['', 'Mestre'], ['1', 'Ana'], ['2', SHOWN], ['4', 'Duda']]);
    if (mock.calls.length || mock.problems.length) problem(`o nome virou intenção, ou o servidor estranhou: ${mock.calls.length}, ${JSON.stringify(mock.problems)}`);
    // o dono escolhido saiu da mesa enquanto a lista estava aberta: a frase da recusa, e a lista se relê sozinha
    await back(page);
    mock.people[1][1] = false;
    mock.failNext('dono');
    await place(page, { side: 0, owner: 2, hidden: false }, [300, 380]);
    await settle(page);
    const last = (await ev(page, STATE)).registro.at(-1);
    if (last !== 'Recusado: O dono da peça não é um jogador desta mesa.') problem(`a recusa do dono: ${JSON.stringify(last)}`);
    await ownersAre(page, 'depois da recusa do dono', [['', 'Mestre'], ['1', 'Ana'], ['4', 'Duda']]);
    return `${mock.looks.size} nome`;
  }

  if (viewer === 'rede pôr') {
    const page = await openNet(3, { still: true, people: [['Ana', true], ['Beto', false]], looksDown: true });
    if (!page) return '';
    // o servidor de antes desta ação: a frase, e o painel de volta
    const spot = STEPS[4].intencao.corpo.pos;
    mock.failNext('antiga');
    await place(page, { side: 1, owner: null, hidden: false }, spot);
    await settle(page);
    let s = await ev(page, STATE);
    if (s.registro.at(-1) !== 'Recusado: o servidor ainda não sabe pôr esta peça, tente mais tarde.') problem(`o servidor antigo: ${JSON.stringify(s.registro.at(-1))}`);
    await panelIs(page, 'depois do servidor antigo', { aberto: true, linha: null, nome: PLACED_NAME });
    // as fichas, com o jogador de quem ainda está na mesa
    await press(page, 'mesa-por-de-ficha');
    if (!(await until(page, "document.getElementById('mesa-por-fichas').length === 4"))) problem('as fichas da mesa não vieram');
    const labels = await ev(page, "[...document.getElementById('mesa-por-fichas').options].map((o) => o.textContent)");
    if (JSON.stringify(labels) !== JSON.stringify(['escolha', 'Ficha de Ana · Ana · aprovado', 'Ficha de Beto · aprovado', 'Arqueiro · vaga · aprovado'])) problem(`as fichas: ${JSON.stringify(labels)}`);
    // a resposta se perde: o mesmo pedido de novo, com o mesmo id, e uma peça só
    mock.failNext('lost');
    mock.failOwn(1);
    await place(page, { side: 1, owner: null, hidden: false }, spot);
    if (!(await until(page, `${STATE}.hash === ${JSON.stringify(hashAt(4))}`, 15000))) problem('a peça não entrou');
    await settle(page);
    s = await ev(page, STATE);
    const [, first, again] = mock.placeCalls;
    if (mock.placeCalls.length !== 3 || first.id !== again?.id || first.body !== again.body || first.token !== ctx.session.scenario.access) problem(`os pedidos: ${JSON.stringify(mock.placeCalls)}`);
    if (mock.calls.length || mock.problems.length) problem(`saiu intenção, ou o servidor estranhou: ${mock.calls.length}, ${JSON.stringify(mock.problems)}`);
    if (JSON.stringify(s.registro.slice(-2)) !== JSON.stringify(['A peça 3 é Peça da prova. Só você vê este nome.', 'A ficha não diz a altura; entrou 1,70 m.'])) problem(`o registro: ${JSON.stringify(s.registro.slice(-3))}`);
    if (s.pecas.length !== 3 || s.seq !== mock.seq) problem(`a tela tem ${s.pecas.length} peças, no evento ${s.seq}`);
    // a peça que entrou faz a tela ler a lista de novo. A leitura falha: a tela diz, e a próxima escolha a repete
    if (!(await until(page, "!document.getElementById('mesa-peca-falhou').hidden", 5000))) problem('a leitura que falhou não aparece');
    if (mock.ownReads !== 2) problem(`a lista das peças foi lida ${mock.ownReads} vezes, e não 2`);
    await away(page);
    if (!(await choose(page, 3))) return '';
    if (!(await until(page, `document.getElementById('mesa-escolhida').textContent === 'Escolhida: Peça 3 · ${PLACED_NAME}.' && !document.getElementById('mesa-peca').hidden && document.getElementById('mesa-peca-falhou').hidden`, 5000))) problem(`o nome da peça posta: ${JSON.stringify(await ev(page, "document.getElementById('mesa-escolhida').textContent"))}`);
    if (mock.ownReads !== 3) problem(`depois da falha, a lista foi lida ${mock.ownReads} vezes, e não 3`);
    // os nomes que o grupo vê ainda não se leram: o quadro não diz que não há nome, e a próxima escolha os pede de novo
    const groupSees = (t) => until(page, `[...document.querySelectorAll('#mesa-peca dt')].find((e) => e.textContent === 'O grupo vê')?.nextElementSibling.textContent === ${JSON.stringify(t)}`, 5000);
    if (!(await groupSees('ainda não se leu'))) problem('sem a leitura dos nomes, o quadro não diz que ainda não se leu');
    await sleep(500);
    mock.looksDown(false);
    // solta a peça antes: escolher a que já está escolhida não é uma escolha nova
    await escape(page);
    if (!(await choose(page, 3))) return '';
    if (!(await groupSees('nenhum nome'))) problem('a leitura dos nomes não se repetiu na escolha seguinte');
    // o nome que só o Mestre vê não fica guardado no navegador
    if ((await ev(page, 'JSON.stringify([{ ...localStorage }, { ...sessionStorage }])')).includes(PLACED_NAME)) problem('o nome do Mestre ficou guardado no navegador');
    await away(page);
    return `${mock.placeCalls.length} pedidos`;
  }

  if (viewer === 'rede imagem') {
    // um combate que já existia, com a peça 3 vinda do Xorn: a imagem é a dele, com o nome trocado para o grupo, sem refazer nada
    const row = (criatura) => ({ ...JSON.parse(readFileSync(new URL('../../crates/centelha-fichas-wasm/tests/fixtures/por-peca.json', import.meta.url), 'utf8')).lista.find((r) => r.criatura === criatura), peca: 3 });
    const looks = { 3: { nome: { modo: 'proprio', texto: 'Lobo' }, arte: { modo: 'padrao' } } };
    const page = await openNet(4, { still: true, looks, own: [row('xorn')] });
    if (!page) return '';
    const images = () => ev(page, `Object.fromEntries(${STATE}.pecas.filter((p) => p.imagem).map((p) => [p.id, p.imagem]))`);
    const shows = async (want) => wait(async () => JSON.stringify(await images()) === JSON.stringify(want), 10000);
    if (!(await shows({ 3: `${base}${XORN}` }))) problem(`o combate que já existia: ${JSON.stringify(await images())}`);
    const asked = await pictureRequests(page);
    if (JSON.stringify(asked) !== JSON.stringify([LIST, XORN])) problem(`a tela pediu ${JSON.stringify(asked)}`);
    if (mock.calls.length || mock.placeCalls.length) problem('mostrar a imagem mandou um pedido à mesa');
    // a peça posta à mão, sem criatura, com o nome público de uma: a imagem do nome, como o grupo vê
    await page.send('Page.navigate', { url: 'about:blank' });
    const other = await openNet(4, { still: true, looks });
    if (!other) return '';
    if (!(await until(other, `${STATE}.pecas.find((p) => p.id === 3).imagem === '${base}${WOLF}'`, 10000))) problem(`a peça sem criatura: ${JSON.stringify((await ev(other, STATE)).pecas)}`);
    return 'a do Xorn, com outro nome';
  }

  if (viewer === 'rede pôr sem dados') {
    const page = await openNet(3, { still: true, people: [['Ana', true], ['Beto', true]], holdNames: true });
    if (!page) return '';
    // as fichas falham com a aba Criatura à vista: a frase espera a aba Ficha, que pede de novo
    // A tela só sabe da falha depois de duas respostas, a das fichas e a dos jogadores, pedida em seguida; até lá, a aba Ficha
    // espera o pedido que já saiu e não faz outro. Na aba Criatura nada aparece: quem diz que ela já sabe é o fim da leitura da
    // segunda resposta, mais uma volta do navegador, em que o código da página corre
    await ev(page, `(() => {
      const real = window.fetch, on = (a, path) => String(a[0]?.url ?? a[0]).includes(path);
      window.__p2fichas = '';
      window.fetch = async (...a) => {
        const next = on(a, '/personagens?') ? 'fichas' : window.__p2fichas === 'fichas' && on(a, '/grid_jogadores_da_mesa') ? 'jogadores' : null;
        const r = await real(...a);
        if (next) { const text = r.text.bind(r); r.text = () => { const got = text(); got.then(() => { if (next === 'fichas') window.__p2fichas = next; else setTimeout(() => { window.__p2fichas = next; }); }); return got; }; }
        return r;
      };
    })()`);
    mock.sheetsDown(true);
    await press(page, 'mesa-por');
    if (!(await wait(() => mock.sheetReads >= 1, 8000))) problem('o painel não pediu as fichas');
    if (!(await until(page, "window.__p2fichas === 'jogadores'", 8000))) problem(`a falha das fichas não chegou à tela: ${await ev(page, 'JSON.stringify(window.__p2fichas)')}`);
    const failed = 'As fichas da mesa não vieram. A tela pede de novo quando você abre esta aba ou o painel.';
    if ((await panel(page)).recado === failed) problem('a falha das fichas apareceu na aba Criatura');
    const reads = mock.sheetReads;
    await press(page, 'mesa-por-de-ficha');
    await panelIs(page, 'sem as fichas', { recado: failed });
    if (!(await wait(() => mock.sheetReads > reads, 8000))) problem('a aba Ficha não pediu as fichas de novo');
    await sleep(300);
    mock.sheetsDown(false);
    await press(page, 'mesa-por-de-criatura');
    await press(page, 'mesa-por-de-ficha');
    if (!(await until(page, "document.getElementById('mesa-por-fichas').length === 4", 8000))) problem('as fichas não vieram na segunda vez');
    await panelIs(page, 'com as fichas', { recado: '' });
    // os jogadores ainda não chegaram: a ficha da Ana é escolhida e a peça, preparada
    const labels = () => ev(page, "[...document.getElementById('mesa-por-fichas').options].slice(1, 3).map((o) => o.textContent)");
    if (JSON.stringify(await labels()) !== JSON.stringify(['Ficha de Ana · aprovado', 'Ficha de Beto · aprovado'])) problem(`as fichas sem os jogadores: ${JSON.stringify(await labels())}`);
    const [ana, beto] = await ev(page, "[...document.getElementById('mesa-por-fichas').options].slice(1, 3).map((o) => o.value)");
    await setField(page, 'mesa-por-fichas', ana);
    await panelIs(page, 'a ficha antes dos jogadores', { dono: '', ficha: ana });
    await press(page, 'mesa-por-armar');
    mock.releaseNames();
    await ownersAre(page, 'os jogadores', [['', 'Mestre'], ['1', 'Ana'], ['2', 'Beto']]);
    await panelIs(page, 'o dono da ficha', { dono: '1', ficha: ana, escondida: false });
    if (JSON.stringify(await labels()) !== JSON.stringify(['Ficha de Ana · Ana · aprovado', 'Ficha de Beto · Beto · aprovado'])) problem(`as fichas com os jogadores: ${JSON.stringify(await labels())}`);
    // a recusa só para a prova não gravar: o que conta é o pedido
    mock.failNext('dono');
    await frame(page);
    await boardTap(page, 300, 380);
    const asked = JSON.parse(mock.placeCalls.at(-1)?.body ?? '{}');
    if (asked.dono !== 1 || asked.origem?.id !== ana) problem(`a peça preparada antes dos jogadores saiu assim: ${JSON.stringify(asked)}`);
    await panelIs(page, 'depois da recusa', { aberto: true, recado: 'A peça não entrou. O motivo está no registro.' });
    // a escolha à mão fica, com a lista que chega
    await setField(page, 'mesa-por-fichas', beto);
    await panelIs(page, 'a ficha do Beto', { dono: '2' });
    await setField(page, 'mesa-por-dono', '');
    mock.people.push(['Duda', true]);
    await press(page, 'mesa-por');
    await press(page, 'mesa-por');
    await ownersAre(page, 'quem entrou depois', [['', 'Mestre'], ['1', 'Ana'], ['2', 'Beto'], ['3', 'Duda']]);
    await panelIs(page, 'o dono escolhido à mão', { dono: '', ficha: beto });
    // a resposta se perde duas vezes, com a peça gravada: a tela não diz que ela não entrou
    mock.failNext('lost');
    mock.failNext('lost');
    await place(page, { side: 1, owner: null, hidden: false }, STEPS[4].intencao.corpo.pos);
    await panelIs(page, 'sem resposta', { aberto: true, recado: 'Não se sabe se a peça entrou: confira o tabuleiro antes de pôr de novo.' });
    if (!(await until(page, `${STATE}.hash === ${JSON.stringify(hashAt(4))}`, 15000))) problem('a peça gravada não chegou à tela');
    if (mock.problems.length) problem(`o servidor estranhou: ${JSON.stringify(mock.problems)}`);
    await away(page);
    return `${mock.placeCalls.length} pedidos`;
  }

  if (viewer === 'rede encerrar') {
    const page = await openNet(4, { still: true });
    if (!page) return '';
    const label = () => ev(page, "document.getElementById('mesa-encerrar').textContent");
    const asking = () => ev(page, "document.getElementById('mesa-encerrar-pergunta').open");
    const becomes = (on) => until(page, `document.getElementById('mesa-encerrado').hidden === ${!on}`, 10000);
    const lines = async () => (await ev(page, STATE)).registro;
    const before = (await lines()).length;
    if ((await label()) !== 'Encerrar o combate') problem(`o botão diz ${JSON.stringify(await label())}`);
    await press(page, 'mesa-encerrar');
    if (!(await asking()) || mock.endCalls.length) problem('Encerrar não perguntou antes');
    await press(page, 'mesa-encerrar-nao');
    if ((await asking()) || mock.endCalls.length) problem('desistir da pergunta mandou o pedido');
    // a resposta basta: o aviso do canal deste se perde
    mock.failEnd('calado');
    await press(page, 'mesa-encerrar');
    // o botão diz que espera, do clique à resposta
    await ev(page, "(() => { const b = document.getElementById('mesa-encerrar'); window.__textos = []; new MutationObserver(() => window.__textos.push(b.textContent)).observe(b, { childList: true, characterData: true, subtree: true }); })()");
    await press(page, 'mesa-encerrar-sim');
    if ((await asking()) || !(await becomes(true))) problem('encerrar pela tela não a fechou');
    if ((await ev(page, 'window.__textos'))[0] !== 'Encerrando…') problem(`com o pedido no ar, o botão passou por ${JSON.stringify(await ev(page, 'window.__textos'))}`);
    if ((await label()) !== 'Reabrir o combate') problem(`encerrado, o botão diz ${JSON.stringify(await label())}`);
    if ((await lines()).length !== before + 1 || (await lines()).at(-1) !== 'O combate está encerrado: nada se grava nele até reabrir.') problem(`o registro ao encerrar: ${JSON.stringify((await lines()).slice(before))}`);
    // o teto: a frase, e continua encerrado
    mock.failEnd('cheia');
    await press(page, 'mesa-encerrar');
    if (!(await until(page, `${STATE}.registro.at(-1) === 'O combate não foi reaberto: esta mesa já tem 100 combates abertos, encerre um antes.'`, 5000))) problem(`o teto: ${(await lines()).at(-1)}`);
    if (await asking()) problem('Reabrir perguntou');
    if ((await label()) !== 'Reabrir o combate') problem('a recusa mudou o botão');
    // a rede cai uma vez: o pedido se repete, e reabre; o segundo clique, com ele no ar, não manda outro
    const at = (await lines()).length;
    mock.failEnd('network');
    await ev(page, "(() => { const b = document.getElementById('mesa-encerrar'); b.click(); b.click(); })()");
    if (!(await becomes(false)) || (await label()) !== 'Encerrar o combate') problem('reabrir pela tela não a devolveu');
    // a resposta e o aviso do canal contam uma vez só no registro
    await sleep(600);
    if (JSON.stringify((await lines()).slice(at)) !== JSON.stringify(['O combate foi reaberto.'])) problem(`o registro ao reabrir: ${JSON.stringify((await lines()).slice(at))}`);
    if (JSON.stringify(mock.endCalls) !== JSON.stringify([true, false, false, false])) problem(`os pedidos: ${JSON.stringify(mock.endCalls)}`);
    await press(page, 'mesa-tick');
    if (!(await wait(() => mock.calls.length === 1))) problem('reaberto, o gesto não saiu');
    // e quando outra tela encerra, o botão acompanha
    mock.close(true);
    if (!(await becomes(true))) problem('o encerramento de outra tela não chegou');
    if ((await label()) !== 'Reabrir o combate') problem('o botão não acompanhou a outra tela');
    return `${mock.endCalls.length} pedidos`;
  }

  // o nome da arma fica na peça que esta tela declarou: outra tela declarou por duas antes, e o aviso se perdeu
  if (viewer === 'rede declarar') {
    const page = await openNet(50, { still: true, book: [1, 1, 2] });
    if (!page) return '';
    mock.quiet(true);
    mock.external(51);
    mock.external(52);
    mock.quiet(false);
    const before = (await ev(page, STATE)).registro.length;
    const { peca } = STEPS[53].intencao;
    await ev(page, `document.querySelector('#mesa-livres button[data-peca="${peca}"]').click()`);
    await ev(page, "(() => { const e = document.getElementById('mesa-acao-qual'); e.value = [...e.options].find((o) => o.textContent.startsWith('Espada Longa')).value; e.dispatchEvent(new Event('input', { bubbles: true })); })()");
    await press(page, 'mesa-acao-mandar');
    if (!(await until(page, `${STATE}.registro.length === ${before + 3}`, 10000))) problem('as três declarações não chegaram ao registro');
    // a resposta chegou com buraco: ela espera as duas de antes, e as três entram na ordem
    const lines = (await ev(page, STATE)).registro.slice(before);
    const want = [51, 52, 53].map((n) => `A peça ${STEPS[n].intencao.peca} declarou um ataque${n === 53 ? ' com Espada Longa' : ''}: Preparo 1, Golpe 1, Recuperação 2.`);
    if (JSON.stringify(lines) !== JSON.stringify(want)) problem(`o registro das declarações: ${JSON.stringify(lines)}`);
    if ((await ev(page, STATE)).hash !== hashAt(53)) problem('a tela não chegou ao passo 53');
    // outra tela fecha o Tick: o Desistir some com o foco nele, e o foco vai para a situação da peça
    await ev(page, "document.getElementById('mesa-acao-desistir').focus()");
    if ((await ev(page, 'document.activeElement.id')) !== 'mesa-acao-desistir') problem('o Desistir não estava à vista');
    mock.external(54);
    mock.external(55);
    if (!(await until(page, "document.getElementById('mesa-acao-desistir').hidden && document.activeElement?.id === 'mesa-acao-peca'", 10000))) problem(`o lote de outra tela deixou o foco em ${await ev(page, 'document.activeElement?.id')}`);
    return `${lines.length} declarações`;
  }

  if (viewer === 'rede gestos') {
    const page = await openNet(4, { still: true });
    if (!page) return '';
    const said = [];
    const mestre = masterGestures({ problem: (m) => said.push(m) });
    const ended = await mestre.end(page);
    if (!ended || ended.lines.length !== 1 || said.length) problem(`encerrar: ${JSON.stringify([ended?.lines, said])}`);
    // encerrado, o gesto não sai, e o retorno diz isso
    const barred = await mestre.closeTick(page);
    if (barred !== null || said.length !== 1) problem(`o Tick com o combate encerrado: ${JSON.stringify([barred, said])}`);
    said.length = 0;
    const again = await mestre.reopen(page);
    if (!again || said.length) problem(`reabrir: ${JSON.stringify([again?.lines, said])}`);
    if (mock.endCalls.length !== 2) problem(`encerrar e reabrir fizeram ${mock.endCalls.length} pedidos`);
    return `${mock.endCalls.length} pedidos`;
  }
  if (viewer === 'rede encerrado') {
    // o passo 18 desfaz o Tick: há o que refazer
    const page = await openNet(18, { still: true });
    if (!page) return '';
    const notice = () => ev(page, "!document.getElementById('mesa-encerrado').hidden");
    const becomes = (on) => until(page, `document.getElementById('mesa-encerrado').hidden === ${!on}`, 10000);
    const last = async () => (await ev(page, STATE)).registro.at(-1);
    const CLOSED = 'O combate está encerrado: nada se grava nele até reabrir.';
    const redo = () => ev(page, "document.getElementById('mesa-refazer').getAttribute('aria-disabled')");
    if (await notice()) problem('o combate aberto aparece encerrado');
    if ((await redo()) !== 'false') problem('com o Tick desfeito, o Refazer está apagado');
    const board = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.x, r.y, r.width, r.height].join(); })()");
    const at = await board();
    mock.close(true);
    if (!(await becomes(true))) problem('o encerramento de outra tela não apareceu');
    await frame(page);
    if ((await board()) !== at) problem(`o aviso do encerramento tirou o tabuleiro do lugar: ${at} virou ${await board()}`);
    if ((await last()) !== CLOSED) problem(`o registro do encerramento: ${JSON.stringify(await last())}`);
    // o Refazer apaga com o encerramento, mesmo com o que refazer, e volta com ele
    if ((await redo()) !== 'true') problem('com o combate encerrado, o Refazer continua aceso');
    await press(page, 'mesa-refazer');
    await press(page, 'mesa-tick');
    await settle(page);
    if (mock.calls.length) problem('com o combate encerrado, o gesto saiu');
    mock.close(false);
    if (!(await becomes(false))) problem('o combate reaberto segue encerrado na tela');
    if ((await redo()) !== 'false') problem('com o combate reaberto, o Refazer continua apagado');
    if ((await last()) !== 'O combate foi reaberto.') problem(`o registro de reabrir: ${JSON.stringify(await last())}`);
    // encerrado sem que o aviso chegue: o servidor recusa, e a conferência conta
    mock.close(true, { quiet: true });
    await press(page, 'mesa-tick');
    if (!(await wait(() => mock.calls.length === 1)) || !(await becomes(true))) problem('sem o aviso, a recusa não levou a tela a conferir');
    const lines = (await ev(page, STATE)).registro;
    if (!lines.includes('Sem resposta da mesa: este combate está encerrado, e nada se grava nele.') || lines.at(-1) !== CLOSED) problem(`o registro da recusa: ${JSON.stringify(lines.slice(-3))}`);
    if (mock.calls.length !== 1) problem(`o gesto recusado foi mandado ${mock.calls.length} vezes`);
    // o nome e a anotação também não se gravam: com o aviso à vista, nada sai, e o painel diz por quê
    if (!(await choose(page, 3))) return '';
    mock.noteElsewhere(3, 'a chave');
    await press(page, 'mesa-anotar');
    const status = () => ev(page, "document.getElementById('mesa-anotacao-estado').textContent");
    const write = (id, v) => ev(page, `(() => { const e = document.getElementById(${JSON.stringify(id)}); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    const kept = '#mesa-anotacao-texto:not([disabled])';
    if (!(await until(page, `!!document.querySelector(${JSON.stringify(kept)})`, 10000))) problem('as anotações não se leram com o combate encerrado');
    const SAVES = [['mesa-nome-gravar', () => write('mesa-nome', 'Lobo')], ['mesa-anotacao-gravar', () => write('mesa-anotacao-texto', 'outra')], ['mesa-anotacao-apagar', () => {}]];
    const wrote = () => mock.nameCalls + mock.noteCalls.length;
    for (const [id, fill] of SAVES) {
      const seen = wrote();
      await fill();
      if (await ev(page, `document.getElementById(${JSON.stringify(id)}).disabled`)) problem(`${id} está desligado, e a prova não provou nada`);
      await press(page, id);
      await sleep(150);
      if (wrote() !== seen) problem(`com o combate encerrado, ${id} mandou a gravação`);
      if ((await status()) !== CLOSED) problem(`${id} com o combate encerrado diz ${JSON.stringify(await status())}`);
      mock.close(false);
      if (!(await becomes(false)) || (await status())) problem(`o painel não voltou ao reabrir: ${JSON.stringify(await status())}`);
      // e com o aviso perdido, o pedido volta recusado, uma vez só, e a tela confere na hora
      mock.close(true, { quiet: true });
      await press(page, id);
      if (!(await becomes(true))) problem(`${id}: a recusa não levou a tela a conferir`);
      if (wrote() !== seen + 1) problem(`${id}: a gravação recusada foi mandada ${wrote() - seen} vezes`);
      if (!(await until(page, "document.getElementById('mesa-anotacao-estado').textContent.endsWith('a mesa não gravou: este combate está encerrado, e nada se grava nele.')", 3000))) problem(`${id}: o painel diz ${JSON.stringify(await status())}`);
    }
    // quem abre depois já o vê encerrado
    const late = await open(`?id=${NET_ID}`, { still: true });
    // já na abertura, e não só na conferência de quando o canal entra (1,5 s depois)
    if (!(await until(late, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto')", 30000)) || (await ev(late, "document.getElementById('mesa-encerrado').hidden"))) problem('quem abre um combate encerrado não é avisado');
    return 'encerrou, reabriu e encerrou';
  }

  if (viewer === 'rede pulso em silêncio') {
    const page = await openNet(14, { fast: true });
    if (!page) return '';
    mock.quiet(true);
    const s = await arrives(page, 15, 'o pulso com o canal de pé (passo 15)', 6000);
    if ((await mark(page, 'mesa-rede')) !== null) problem(`o pulso com o canal de pé pôs aviso na tela: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    if (mock.joins.length !== 1) problem(`o canal foi reaberto: ${mock.joins.length} entradas`);
    await away(page);
    return `evento ${s.seq}, só o pulso`;
  }

  if (viewer === 'rede sem canal') {
    const page = await openNet(14, { fast: true, joined: false, plan: ['partition', 'partition'] });
    if (!page) return '';
    if (!(await until(page, "(() => { const e = document.getElementById('mesa-rede'); return !!e && !e.hidden && e.textContent === 'Sem tempo real: a mesa confere a cada 30 s.'; })()", 10000))) problem(`o aviso do canal: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    if (mock.joins.length !== 2 || mock.joins.some((j) => j.plan !== 'partition')) problem(`as entradas no canal: ${JSON.stringify(mock.joins.map((j) => j.plan))}`);
    let s = await ev(page, STATE);
    if (!s.registro.includes('O servidor ainda não tinha o espaço do dia para o canal: tentando de novo.')) problem(`o registro não conta a segunda tentativa: ${JSON.stringify(s.registro)}`);
    if (mock.liveSockets !== 0) problem('há um socket de pé sem a entrada');
    // sem canal, o pulso traz o evento de outra tela
    s = await arrives(page, 15, 'o pulso (passo 15)', 8000);
    // a décima volta tenta o canal de novo (o plano já acabou: dá certo), e o aviso sai
    if (!(await until(page, "(() => { const e = document.getElementById('mesa-rede'); return !!e && e.hidden; })()", 15000))) problem(`o canal não voltou: o aviso é ${JSON.stringify(await mark(page, 'mesa-rede'))}, entradas ${JSON.stringify(mock.joins.map((j) => j.plan))}`);
    if (mock.joins.length !== 3 || mock.joins[2].plan !== 'ok') problem(`a terceira entrada: ${JSON.stringify(mock.joins.map((j) => j.plan))}`);
    // de pé, o aviso do canal traz o seguinte sem esperar pulso
    await sleep(1900);
    s = await arrives(page, 16, 'o canal que voltou (passo 16)', 5000);
    await away(page);
    return `entradas ${mock.joins.map((j) => j.plan).join(',')}, evento ${s.seq}`;
  }

  if (viewer === 'rede canal que cai') {
    const page = await openNet(14);
    if (!page) return '';
    const lines = (await ev(page, STATE)).registro.length;
    mock.dropSockets();
    // enquanto o canal está fora, outra tela age
    const s = await arrives(page, 15, 'a volta do canal (passo 15)', 20000, { lines: false });
    if (mock.joins.length !== 2) problem(`as entradas no canal: ${JSON.stringify(mock.joins.map((j) => j.plan))}`);
    if (s.registro.length !== lines + 2 || s.registro[lines] !== 'O canal caiu: reconectando.') problem(`o registro: ${JSON.stringify(s.registro.slice(lines))}`);
    if (!(await until(page, "(() => { const e = document.getElementById('mesa-rede'); return !!e && e.hidden; })()", 5000))) problem(`o aviso do canal ficou: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    // o canal de pé outra vez: a ordem do Mestre vai à função e o servidor a grava; a tela não a repete
    await sleep(1900);
    await viaText(page, 16);
    await sleep(600);
    const end = await ev(page, STATE);
    if (end.seq !== mock.seq || end.hashRefeito !== end.hash) problem(`depois do canal: tela no evento ${end.seq}, banco no ${mock.seq}`);
    await away(page);
    return `entradas ${mock.joins.length}, evento ${end.seq}`;
  }

  if (viewer === 'rede que volta') {
    const page = await openNet(14);
    if (!page) return '';
    const NOTE = "(() => { const e = document.getElementById('mesa-rede'); return !!e && !e.hidden && e.textContent === 'Sem tempo real: a mesa confere a cada 30 s.'; })()";
    // a rede cai por 10 s: a tela tenta mais de duas vezes, avisa, e volta poucos segundos depois dela, sem esperar pulso
    mock.cut(true);
    if (!(await until(page, NOTE, 6000))) problem(`sem canal, a tela não avisa: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    await sleep(5000);
    mock.external(15);
    await wait(() => mock.tries >= 4, 6000);
    if (mock.tries < 4) problem(`com a rede fora, a tela tentou ${mock.tries} vezes`);
    mock.cut(false);
    const back = Date.now();
    if (!(await wait(() => mock.liveSockets === 1, 10000))) problem('o canal não voltou depois da rede');
    const took = Date.now() - back;
    if (!(await until(page, `!${NOTE} && ${STATE}.hash === ${JSON.stringify(hashAt(15))}`, 5000))) problem(`depois da volta: o aviso ${JSON.stringify(await mark(page, 'mesa-rede'))}, evento ${(await ev(page, STATE)).seq}`);
    // de novo, e agora o navegador diz que a rede voltou: a tentativa sai na hora, e não na espera que já ia longe
    const tries = mock.tries;
    mock.cut(true);
    await sleep(600);
    mock.cut(false);
    await ev(page, "window.dispatchEvent(new Event('online'))");
    if (!(await wait(() => mock.liveSockets === 1, 2500))) problem('com o aviso do navegador, o canal não voltou na hora');
    if (mock.joins.length !== 3 || mock.tries !== tries) problem(`as entradas: ${mock.joins.length} aceitas, ${mock.tries - tries} perdidas na segunda queda`);
    await sleep(1900);
    // o combate encerrado: caiu, não tenta mais; reaberto, a aba à vista o traz de volta
    mock.close(true);
    if (!(await until(page, "!document.getElementById('mesa-encerrado').hidden", 5000))) problem('a tela não soube do encerramento');
    mock.cut(true);
    mock.cut(false);
    await sleep(1000);
    await ev(page, "window.dispatchEvent(new Event('online'))");
    await sleep(8000);
    if (mock.joins.length !== 3) problem(`com o combate encerrado, a tela entrou ${mock.joins.length - 3} vezes`);
    mock.close(false);
    await ev(page, "document.dispatchEvent(new Event('visibilitychange'))");
    if (!(await until(page, "document.getElementById('mesa-encerrado').hidden", 5000))) problem('a aba à vista não conferiu');
    await ev(page, "document.dispatchEvent(new Event('visibilitychange'))");
    if (!(await wait(() => mock.liveSockets === 1, 3000))) problem('reaberto o combate, o canal não voltou');
    // as entradas que acabaram não ficam na memória da página: só a de agora
    const held = await heldSockets(page);
    if (held !== 1) problem(`a página segura ${held} sockets, e só um está em uso`);
    await away(page);
    return `${mock.tries} tentativas sem rede, de volta em ${took} ms`;
  }

  if (viewer === 'rede entrada demorada') {
    const page = await openNet(14, { plan: ['ok-late'], joined: false });
    if (!page) return '';
    if (!(await wait(() => mock.liveSockets === 1, 12000))) problem('o servidor não chegou a aceitar a entrada');
    // passa o fim do prazo e a janela depois do `ok`
    await sleep(4000);
    if (mock.joins.length !== 1 || mock.liveSockets !== 1) problem(`a entrada aceita aos 9 s: ${mock.joins.length} entradas, ${mock.liveSockets} de pé`);
    mock.external(15);
    if (!(await until(page, `${STATE}.hash === ${JSON.stringify(hashAt(15))}`, 5000))) problem('o canal aceito tarde não traz o evento');
    await away(page);
    return `${mock.joins.length} entrada`;
  }

  if (viewer === 'rede das quedas do ensaio') {
    const page = await openNet(14, { sockets: true });
    if (!page) return '';
    const quiet = "(() => { const e = document.getElementById('mesa-rede'); return !e || e.hidden; })()";
    const told = await rehearseDrops({ page, channel: mock, problem, change: (n) => { mock.external(15 + n); return () => ev(page, `${quiet} && ${STATE}.hash === ${JSON.stringify(hashAt(15 + n))}`); } });
    await away(page);
    return told;
  }

  if (viewer === 'rede sem sinal de vida') {
    const page = await openNet(14, { beat: true });
    if (!page) return '';
    if (!(await wait(() => mock.beats >= 2, 5000))) problem(`o socket não mandou o sinal de vida: ${mock.beats}`);
    mock.muteBeats(true);
    if (!(await wait(() => mock.joins.length >= 2, 8000))) problem(`o canal sem resposta ao sinal de vida não reentrou: ${mock.joins.length} entradas`);
    mock.muteBeats(false);
    let s = await ev(page, STATE);
    if (!s.registro.includes('O canal caiu: reconectando.')) problem(`o registro não conta a queda: ${JSON.stringify(s.registro)}`);
    if (!(await wait(() => mock.liveSockets === 1, 8000))) problem('o canal não voltou depois do sinal de vida');
    await sleep(1900);
    s = await arrives(page, 15, 'o aviso do canal que reentrou (passo 15)', 8000);
    // a resposta com o hash que não é o do estado: a tela diz que saiu do passo, e fica assim
    mock.failNext('hash');
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify(STEPS[16].intencao))})`);
    await settle(page);
    s = await ev(page, STATE);
    if (s.foraDePasso !== true || s.registro.at(-1) !== 'O estado da tela não bate com o do servidor: recarregue a página.') problem(`o hash errado: fora de passo ${s.foraDePasso}, registro ${JSON.stringify(s.registro.at(-1))}`);
    if ((await notice(page)) !== `${APART}Recarregar`) problem(`o hash errado: o aviso é ${JSON.stringify(await notice(page))}`);
    await stopped(page, 'o hash errado', APART);
    await away(page);
    return `${mock.beats} sinais, ${mock.joins.length} entradas`;
  }

  if (viewer === 'rede duas abas') {
    // com o canal do Mestre e a função nova
    let page = await openNet(16, { masterChannel: true });
    if (!page) return '';
    if (mock.masterJoins.length !== 1 || !mock.masterJoins[0].private) problem(`as entradas no canal do Mestre: ${JSON.stringify(mock.masterJoins)}`);
    const tickOf = async () => Number(await ev(page, "document.getElementById('mesa-tick-n').textContent"));
    mock.quiet(true);
    await arrives(page, 17, 'a outra aba, pelo canal do Mestre (passo 17)', 2000);
    await arrives(page, 18, 'a outra aba desfaz (passo 18)', 2000);
    const before = await tickOf();
    mock.failNext({ fechou: 19 });
    await press(page, 'mesa-tick');
    if (!(await until(page, `${STATE}.hash === ${JSON.stringify(hashAt(19))} && !${STATE}.esperando`, 2000))) problem('a tela recusada não buscou o Tick que a outra aba fechou');
    const s = await ev(page, STATE);
    if (mock.calls.at(-1)?.tick !== String(before)) problem(`o pedido de fechar diz o Tick ${mock.calls.at(-1)?.tick}, e a tela mostrava ${before}`);
    if ((await tickOf()) !== before + 1) problem(`o Tick foi de ${before} a ${await tickOf()}`);
    if (!s.registro.includes('Outra tela já fechou este Tick.')) problem(`o registro não diz a frase: ${JSON.stringify(s.registro.slice(-3))}`);
    if ((await mark(page, 'mesa-rede')) !== null) problem(`o canal do Mestre pôs aviso na tela: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    await away(page);
    await page.send('Page.navigate', { url: 'about:blank' });
    await sleep(400);
    // sem o canal do Mestre e com a função de antes, que não lê o Tick do pedido
    page = await openNet(16, { fast: true });
    if (!page) return '';
    if (mock.masterJoins.length !== 1) problem(`sem o canal do Mestre, a tela pediu ${mock.masterJoins.length} vezes`);
    if (mock.joins.length !== 1 || mock.liveSockets !== 1) problem(`a recusa do canal do Mestre mexeu no outro: ${mock.joins.length} entradas, ${mock.liveSockets} de pé`);
    if ((await mark(page, 'mesa-rede')) !== null) problem(`sem o canal do Mestre, a tela avisa: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    const old = await tickOf();
    await press(page, 'mesa-tick');
    await settle(page);
    if ((await tickOf()) !== old + 1 || (await ev(page, STATE)).hash !== hashAt(17)) problem('com a função de antes, o Tick não fechou');
    mock.quiet(true);
    await arrives(page, 18, 'a outra aba, pelo pulso (passo 18)', 6000);
    await away(page);
    return `Tick ${before} e ${old}`;
  }

  if (viewer === 'rede entrada recusada depois do ok') {
    // `MissingPartition` depois do `ok`: a janela de 1,5 s pega o erro, a segunda entrada dá certo
    let page = await openNet(14, { fast: true, joined: false, plan: ['ok-then-error'] });
    if (!page) return '';
    if (!(await wait(() => mock.joins.length === 2, 10000))) problem(`o erro depois do ok não levou à segunda tentativa: ${JSON.stringify(mock.joins.map((j) => j.plan))}`);
    await sleep(2200);
    if ((await mark(page, 'mesa-rede')) !== null) problem(`o aviso do canal ficou: ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    let s = await ev(page, STATE);
    if (!s.registro.includes('O servidor ainda não tinha o espaço do dia para o canal: tentando de novo.')) problem(`o registro não conta a segunda tentativa: ${JSON.stringify(s.registro)}`);
    await arrives(page, 15, 'o canal que entrou na segunda tentativa (passo 15)', 6000);
    await page.send('Page.navigate', { url: 'about:blank' });
    await sleep(400);
    // `Unauthorized` depois do `ok`: a política não muda na segunda tentativa, e a tela cai no pulso na hora
    page = await openNet(14, { fast: true, joined: false, plan: ['ok-then-unauthorized'] });
    if (!page) return '';
    if (!(await until(page, "(() => { const e = document.getElementById('mesa-rede'); return !!e && !e.hidden && e.textContent === 'Sem tempo real: a mesa confere a cada 30 s.'; })()", 10000))) problem(`depois do Unauthorized o aviso é ${JSON.stringify(await mark(page, 'mesa-rede'))}`);
    if (mock.joins.length !== 1) problem(`o Unauthorized foi repetido: ${mock.joins.length} entradas`);
    await away(page);
    return 'duas entradas recusadas depois do ok';
  }

  if (viewer === 'rede abre errado') {
    const wrong = async (why, upto, opts, want) => {
      mock = fakeMesa.combat(NET_ID, upto, opts);
      const page = await open(`?id=${NET_ID}`);
      if (!(await until(page, `(() => { const e = document.getElementById('mesa-aviso'); return !!e && !e.hidden && e.textContent === ${JSON.stringify(want)}; })()`, 15000))) problem(`${why}: o aviso é ${JSON.stringify(await notice(page))}`);
      if (await ev(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto')")) problem(`${why}: a tela abriu assim mesmo`);
      if (mock.joins.length) problem(`${why}: o canal foi aberto`);
    };
    await wrong('o hash que não bate', 13, { hash: '0000000000000000' }, `${APART}Recarregar`);
    await wrong('o sistema desconhecido', 13, { system: 'xadrez' }, `${OLD_PAGE}Recarregar`);
    await wrong('o sistema simplificado, com o hash do combate de outro sistema', 0, { system: 'simplificado' }, `${APART}Recarregar`);
    return 'não abre';
  }

  if (viewer === 'rede página antiga') {
    const old = "(() => { const e = document.getElementById('mesa-aviso'); return !!e && !e.hidden && e.hasAttribute('data-antiga') ? e.textContent : null; })()";
    const told = async (page, why, more = '') => { if (!(await until(page, `${old} === ${JSON.stringify(`${OLD_PAGE}${more}Recarregar`)}`, 10000))) problem(`${why}: o aviso é ${JSON.stringify(await notice(page))}`); };
    // ao abrir: o histórico traz o evento que a página não tem, e o botão recarrega
    mock = fakeMesa.combat(NET_ID, 13);
    mock.newer();
    let page = await open(`?id=${NET_ID}`);
    await told(page, 'ao abrir');
    if (await ev(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto')")) problem('ao abrir: a tela abriu assim mesmo');
    const opened = () => mock.reads.filter((r) => r === 'visao').length;
    if (opened() !== 1) problem(`ao abrir: ${opened()} leituras`);
    await ev(page, "document.querySelector('#mesa-aviso button').click()");
    if (!(await wait(() => opened() === 2))) problem('o botão não recarregou a página');
    await told(page, 'depois de recarregar', AGAIN);
    await away(page);
    // pelo canal, com o combate aberto: o aviso não tira o tabuleiro do lugar, e o registro diz uma vez só, com o pulso
    page = await openNet(13, { fast: true });
    if (!page) return '';
    const at = () => ev(page, "(() => { const r = document.getElementById('mesa-tela').getBoundingClientRect(); return [r.x, r.y].join(); })()");
    const [was, hash] = [await at(), mock.hash];
    mock.newer();
    await told(page, 'pelo canal');
    const reads = mock.reads.length;
    if (!(await wait(() => mock.reads.length > reads + 2))) problem('pelo canal: o pulso parou');
    let s = await ev(page, STATE);
    if (s.registro.filter((l) => l === OLD_PAGE).length !== 1 || s.registro.some((l) => /perdeu eventos|não abriu/.test(l))) problem(`pelo canal: o registro termina em ${JSON.stringify(s.registro.slice(-3))}`);
    if (s.hash !== hash) problem('pelo canal: o estado da tela mudou');
    await stopped(page, 'pelo canal', OLD_PAGE);
    if ((await at()) !== was) problem(`pelo canal: o aviso tirou o tabuleiro do lugar, de ${was} para ${await at()}`);
    // no telefone, o aviso cabe na janela
    await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 812, deviceScaleFactor: 1, mobile: true });
    await sleep(200);
    const box = await ev(page, "(() => { const r = document.getElementById('mesa-aviso').getBoundingClientRect(); return { x: r.left, y: r.top, ate: [r.right, r.bottom], janela: [innerWidth, innerHeight] }; })()");
    if (box.x < 0 || Math.abs(box.y - 64) > 1 || box.ate[0] > box.janela[0] || box.ate[1] > box.janela[1]) problem(`no telefone, o aviso não fica no alto da janela: ${JSON.stringify(box)}`);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await away(page);
    // na resposta ao próprio gesto: a peça volta, e a tela não diz que faltou resposta
    page = await openNet(4, { joined: false });
    if (!page || !(await choose(page, 3))) return '';
    const spot = await point(page, 'tela(800, 300)');
    if (!spot) { problem('o ponto (800, 300) está fora da tela'); return ''; }
    await hover(page, spot);
    await until(page, `(() => { const s = ${STATE}; return !!s.previa && !!s.rota; })()`, 3000);
    const before = (await ev(page, STATE)).pecas.find((p) => p.id === 3);
    mock.failNext('novo');
    await tap(page, spot);
    await told(page, 'na resposta');
    await settle(page);
    s = await ev(page, STATE);
    const now = s.pecas.find((p) => p.id === 3);
    if (JSON.stringify(s.registro.slice(-2)) !== JSON.stringify([OLD_PAGE, 'A última jogada talvez tenha entrado: confira antes de repetir.']) || s.registro.some((l) => l.startsWith('Sem resposta'))) problem(`na resposta: o registro termina em ${JSON.stringify(s.registro.slice(-2))}`);
    if (JSON.stringify(now.pos) !== JSON.stringify(before.pos) || s.esperando) problem(`na resposta: a peça 3 está em ${now.pos}, esperando: ${s.esperando}`);
    // o mesmo clique de novo: a intenção de antes pode ter valido, e outra a repetiria
    const gone = mock.calls.length;
    await tap(page, spot);
    await sleep(300);
    if (mock.calls.length !== gone) problem(`na resposta: o clique repetido mandou ${mock.calls.length - gone} pedidos`);
    await stopped(page, 'na resposta', OLD_PAGE);
    await away(page);
    return 'ao abrir, pelo canal e na resposta';
  }

  if (viewer === 'rede vida') {
    const page = await openNet(4, { joined: false });
    if (!page) return '';
    return checkLifeOff({ page, kit: masterGestures({ problem }), mock, problem });
  }

  if (viewer === 'rede passar dano') {
    mock = fakeMesa.combat(NET_ID, 0, { master: ctx.session.scenario.access, log: HURT_LOG, own: CARRY_OWN });
    const page = await open(`?id=${NET_ID}`, { still: true });
    if (!(await until(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 30000))) { problem(`a mesa não abriu: ${JSON.stringify(await notice(page))}`); return ''; }
    return checkCarry({ page, kit: masterGestures({ problem }), mock, wait, problem });
  }

  if (viewer === 'rede cartão da peça') {
    mock = fakeMesa.combat(NET_ID, 0, { master: ctx.session.scenario.access, log: HURT_LOG, own: CARD_OWN });
    const page = await open(`?id=${NET_ID}`, { still: true });
    if (!(await until(page, "document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 30000))) { problem(`a mesa não abriu: ${JSON.stringify(await notice(page))}`); return ''; }
    return checkCard({ page, kit: masterGestures({ problem, proof: true }), mock, wait, asked: () => wasmAsked, problem });
  }

  if (viewer === 'rede erro de gesto') {
    const page = await openNet(4, { joined: false });
    if (!page) return '';
    if (!(await choose(page, 3))) return '';
    const at = await point(page, 'tela(800, 300)');
    if (!at) { problem('o ponto (800, 300) está fora da tela'); return ''; }
    await hover(page, at);
    await until(page, `(() => { const s = ${STATE}; return !!s.previa && !!s.rota; })()`, 3000);
    const gesture = async (why, phrase, faults) => {
      const before = await ev(page, STATE);
      const was = before.pecas.find((p) => p.id === 3);
      const n0 = mock.calls.length;
      for (const f of faults) mock.failNext(f);
      await tap(page, at);
      await settle(page);
      await sleep(400);
      const s = await ev(page, STATE);
      if (s.registro.at(-1) !== phrase) problem(`${why}: o registro termina em ${JSON.stringify(s.registro.at(-1))}`);
      if (s.hash !== before.hash || s.seq !== before.seq) problem(`${why}: o estado da tela mudou`);
      const now = s.pecas.find((p) => p.id === 3);
      if (JSON.stringify(now.pos) !== JSON.stringify(was.pos) || Math.abs(now.tela[0] - was.pos[0]) > 1 || Math.abs(now.tela[1] - was.pos[1]) > 1) problem(`${why}: a peça 3 ficou em ${now.tela}, e não voltou para ${was.pos}`);
      if (s.intencoes.length !== before.intencoes.length + 1 || s.pedidos.length !== before.pedidos.length + 1) problem(`${why}: a tela mandou ${s.intencoes.length - before.intencoes.length} intenções`);
      if (JSON.parse(s.intencoes.at(-1)).tipo !== 'mover') problem(`${why}: a intenção foi ${s.intencoes.at(-1)}`);
      if (s.esperando) problem(`${why}: a tela ficou esperando`);
      return mock.calls.slice(n0);
    };
    // a resposta que demora: o tabuleiro mostra que a mesa está respondendo, e deixa de mostrar quando ela responde
    const busy = () => ev(page, "document.getElementById('mesa-palco').hasAttribute('data-esperando')");
    if (await busy()) problem('sem pedido nenhum o tabuleiro diz que espera');
    mock.failNext('slow-401');
    await tap(page, at);
    if (!(await until(page, "document.getElementById('mesa-palco').hasAttribute('data-esperando')", 2000))) problem('com o pedido no ar o tabuleiro não diz que espera');
    mock.release();
    await settle(page);
    if (await busy()) problem('depois da resposta o tabuleiro ainda diz que espera');
    const first = await gesture('o 401 no clique', 'Sem resposta da mesa: a sessão acabou ou não vale mais, entre de novo.', ['401']);
    if (first.length !== 1) problem(`o 401 foi repetido: ${first.length} chamadas`);
    const second = await gesture('a rede que cai duas vezes', 'Sem resposta da mesa: sem conexão com a mesa.', ['network', 'network']);
    if (await ev(page, "document.getElementById('mesa-aviso').hasAttribute('data-antiga')")) problem('a rede que cai disse que a página é antiga');
    if (second.length !== 2 || second[0].id !== second[1].id) problem(`a rede que cai: ${JSON.stringify(second.map((c) => [c.id, c.fault]))}`);
    // o Parar no Golpe com a função antiga, que o recusa: é um aviso no registro, e a mesa segue
    await away(page);
    const calm = await ev(page, STATE);
    mock.failNext('golpe');
    await ev(page, `centelhaMesa.mandar(${JSON.stringify(JSON.stringify({ v: 1, tipo: 'ordem', peca: 3, ordem: { tipo: 'caminho', pontos: [], passo: 0, salto: false } }))})`);
    await settle(page);
    const free = await ev(page, STATE);
    if (free.registro.at(-1) !== 'Recusado: no Tick do Golpe não se anda.' || free.esperando || free.hash !== calm.hash || free.seq !== calm.seq) problem(`o Parar recusado: ${JSON.stringify([free.registro.at(-1), free.esperando])}`);
    if (!(await choose(page, 3))) return '';
    await gesture('o gesto depois do Parar recusado', 'Sem resposta da mesa: a sessão acabou ou não vale mais, entre de novo.', ['401']);
    await away(page);
    return `${mock.calls.length} chamadas, a peça voltou`;
  }
  return '';
}
