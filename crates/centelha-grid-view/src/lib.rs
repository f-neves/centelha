//! O desenho do Grid (tarefa G003): a cena meio 3D em WebGL2, direto pelo `web-sys`, sem `unsafe`.
//!
//! A conta (câmera, cena, malhas, clique por raio, névoa) é Rust puro, testada no nativo. O desenho no navegador
//! fica atrás da feature `web` (o módulo `web`). Nada daqui decide regra: posição, distância, custo e lado vêm do motor
//! (`centelha-grid`), em centímetros inteiros; o `f32` fica só no desenho e na câmera (plano do Grid, §6.1).

pub mod aim;
pub mod board;
#[cfg(all(test, feature = "mestre"))]
mod bodies;
pub mod camera;
pub mod doors;
pub mod elevation;
pub mod fita;
pub mod fog;
pub mod json;
mod levels;
pub mod math;
pub mod mesh;
pub mod num;
pub mod perch;
pub mod pick;
pub mod place;
pub mod sala;
pub mod scene;
pub mod strike;
pub mod tick;
pub mod vision;

#[cfg(feature = "web")]
pub mod web;

/// Os `id` da página `grid/`: o gerador os escreve, e o desenho os procura.
pub mod ids {
    /// O palco: o canvas e os rótulos por cima.
    pub const STAGE: &str = "grid-palco";
    /// O que diz o botão da tela cheia, nas três páginas, fora dela.
    pub const FULL_ENTER: &str = "Tela cheia";
    /// A gaveta da tela cheia, nas duas páginas do combate: o bloco que envolve os painéis, e o botão que a abre.
    pub const DRAWER: &str = "grid-gaveta";
    pub const DRAWER_OPEN: &str = "grid-gaveta-abrir";
    /// O que diz o botão na página do Mestre, antes de contar quem está livre.
    pub const DRAWER_LABEL: &str = "Painel";
    pub const CANVAS: &str = "grid-tela";
    /// Os dois rótulos: o da peça escolhida e o da peça sob o ponteiro.
    pub const LABELS: [&str; 2] = ["grid-rotulo-0", "grid-rotulo-1"];
    /// A régua: o que o caminho até o ponteiro anda, gasta e deixa do passo, ou o lado do ataque (do motor).
    pub const RULER: &str = "grid-regua";
    /// O botão do Tick e o número do Tick.
    pub const TICK: &str = "grid-tick";
    pub const TICK_N: &str = "grid-tick-n";
    /// O botão "saltar para baixo" (liga e desliga o salto na régua e na ordem de ir).
    pub const JUMP: &str = "grid-saltar";
    /// O interruptor de teste "Não pode agir" (G014): o salto vira Despencar.
    pub const PLUMMET: &str = "grid-nao-age";
    /// O interruptor de teste "Ver como jogador" (G015): a tela usa a versão do mapa dos jogadores.
    pub const AS_PLAYER: &str = "grid-ver-jogador";
    /// O botão do Mestre que revela a porta secreta (G015).
    pub const REVEAL: &str = "grid-revelar";
    /// O registro do último Tick: quem saltou e a altura da queda.
    pub const LOG: &str = "grid-registro";
    /// O modo do clique em outra peça: ir (escolhe), ir de encontro, seguir.
    pub const MODES: [&str; 3] = ["grid-ordem-ir", "grid-ordem-encontro", "grid-ordem-seguir"];
    /// As ferramentas de área: Explosão, Leque, Linha.
    pub const TOOLS: [&str; 3] = ["grid-area-explosao", "grid-area-leque", "grid-area-linha"];
    /// A linha da qualidade (o nível da qualidade automática, e o aviso sem aceleração de vídeo).
    pub const QUALITY: &str = "grid-qualidade";
    pub const MEASURE: &str = "grid-medir";
    /// O passo da medida em curso ("clique nas peças", "parado").
    pub const STEP: &str = "grid-passo";
    /// A caixa com os números da medida, para copiar.
    pub const NUMBERS: &str = "grid-numeros";
    /// O aviso de erro (sem WebGL2, programa que não ligou).
    pub const ERROR: &str = "grid-erro";
    /// A fita do tempo (G016): a seção, a tabela, a peça e a ação a declarar, a Rajada, o Mirar, o botão de
    /// declarar, o botão do sistema de tempo, o aviso das recusas e a linha da Defesa da célula em foco.
    pub const FITA: &str = "grid-fita";
    pub const FITA_GRID: &str = "grid-fita-grade";
    pub const FITA_PIECE: &str = "grid-fita-peca";
    pub const FITA_ACTION: &str = "grid-fita-acao";
    pub const FITA_FLURRY: &str = "grid-fita-rajada";
    pub const FITA_AIM: &str = "grid-fita-mirar";
    pub const FITA_DECLARE: &str = "grid-fita-declarar";
    pub const FITA_CHARGE: &str = "grid-fita-investida";
    pub const FITA_EVENT: &str = "grid-fita-evento";
    pub const FITA_AMOUNT: &str = "grid-fita-quanto";
    pub const FITA_EVENT_GO: &str = "grid-fita-aplicar";
    pub const FITA_MODE: &str = "grid-fita-modo";
    pub const FITA_MSG: &str = "grid-fita-aviso";
    pub const FITA_GUARD: &str = "grid-fita-defesa";
    /// A entrada na luta, de teste (G019): a Iniciativa, o Raciocínio, a Prontidão, a Destreza e o 1d6 de
    /// desempate da peça escolhida, o Tick base, o botão de entrar e a linha da ordem de declaração.
    pub const FITA_INIT: &str = "grid-fita-iniciativa";
    pub const FITA_WITS: &str = "grid-fita-raciocinio";
    pub const FITA_ALERT: &str = "grid-fita-prontidao";
    pub const FITA_DEX: &str = "grid-fita-destreza";
    pub const FITA_ROLL: &str = "grid-fita-d6";
    pub const FITA_BASE: &str = "grid-fita-base";
    pub const FITA_ENTER: &str = "grid-fita-entrar";
    pub const FITA_ORDER: &str = "grid-fita-ordem";
    /// O `<script type="application/json">` com o endereço do mapa e as ilustrações.
    pub const DATA: &str = "grid-dados";

    /// Os `id` da página `mesa/jogador/`, o combate do lado do jogador (tarefa 145): o gerador os escreve, e a tela
    /// (`web::player`, feature `jogador`) os procura.
    pub mod player {
        /// O palco, o canvas, os dois rótulos e a régua, como na `grid/`.
        pub const STAGE: &str = "jogador-palco";
        pub const CANVAS: &str = "jogador-tela";
        pub const LABELS: [&str; 2] = ["jogador-rotulo-0", "jogador-rotulo-1"];
        pub const RULER: &str = "jogador-regua";
        /// O aviso da página (abrindo, o combate que não abre ou não começou) e o erro do desenho.
        pub const NOTICE: &str = "jogador-aviso";
        pub const ERROR: &str = "jogador-erro";
        /// O aviso discreto: sem tempo real, ou a última conferência que não deu certo.
        pub const NET_NOTE: &str = "jogador-rede";
        /// O combate encerrado.
        pub const CLOSED: &str = "jogador-encerrado";
        /// Quem olha: só assiste, ou ainda não tem peça.
        pub const SEAT: &str = "jogador-lugar";
        /// A peça escolhida, em texto, e o número do Tick.
        pub const SELECTED: &str = "jogador-escolhida";
        pub const TICK_N: &str = "jogador-tick-n";
        /// A Vida e as condições de quem está à vista: a seção e a lista.
        pub const LIFE: &str = "jogador-vida";
        pub const LIFE_LIST: &str = "jogador-vida-lista";
        /// A fita do tempo das peças que o grupo acompanha.
        pub const FITA: &str = "jogador-fita";
        /// Os gestos: virar (arma o próximo clique no chão) e soltar a peça.
        pub const TURN: &str = "jogador-virar";
        pub const RELEASE: &str = "jogador-soltar";
        /// O caminho traçado ponto a ponto, por cima do tabuleiro: a barra, o liga e desliga, mandar a peça, limpar os
        /// pontos, saltar para baixo e, a quem escala, escolher um lugar na parede ou no teto.
        pub const WAY: [&str; 7] = [
            "jogador-caminho",
            "jogador-tracar",
            "jogador-ir",
            "jogador-limpar",
            "jogador-saltar",
            "jogador-na-parede",
            "jogador-no-teto",
        ];
        /// O que a mesa respondeu ao último gesto.
        pub const SAID: &str = "jogador-fala";
        /// Os pedidos de "Outra coisa…": a seção, a lista e o que se diz dela.
        pub const ASKS: &str = "jogador-pedidos";
        pub const ASKS_LIST: &str = "jogador-pedidos-lista";
        pub const ASKS_SAID: &str = "jogador-pedidos-fala";
    }

    /// Os `id` da caixa do cartão da peça, a mesma nas duas telas do combate (ADR 0022): a caixa, o que ela diz, o corpo, o link
    /// da página inteira e fechar.
    pub mod card {
        pub const BOX: &str = "mesa-cartao-caixa";
        pub const TITLE: &str = "mesa-cartao-titulo";
        pub const NOTE: &str = "mesa-cartao-nota";
        pub const SAID: &str = "mesa-cartao-fala";
        pub const BODY: &str = "mesa-cartao-corpo";
        pub const PAGE: &str = "mesa-cartao-pagina";
        pub const SHUT: &str = "mesa-cartao-fechar";
        /// O objeto global em que o módulo da página deixa como desenhar cada cartão: `ficha` e, na do Mestre, `criatura`.
        pub const LOADER: &str = "centelhaCartaoDaPeca";
    }

    /// Os `id` da página `mesa/combate/`, a mesa de verdade do Mestre (tarefa 135): o gerador os escreve, e a tela
    /// (`web::mesa`, feature `mesa`) os procura.
    #[cfg(feature = "mestre")]
    pub mod mesa {
        /// O palco, o canvas, os dois rótulos e a régua, como na `grid/`.
        pub const STAGE: &str = "mesa-palco";
        pub const CANVAS: &str = "mesa-tela";
        pub const LABELS: [&str; 2] = ["mesa-rotulo-0", "mesa-rotulo-1"];
        pub const RULER: &str = "mesa-regua";
        /// O aviso da página (abrindo, combate não informado, combate de teste que não abre) e o erro do desenho.
        pub const NOTICE: &str = "mesa-aviso";
        pub const ERROR: &str = "mesa-erro";
        /// A peça escolhida, em texto.
        pub const SELECTED: &str = "mesa-escolhida";
        /// Os botões do Mestre: pôr (que abre o painel), tirar, reposicionar, revelar a porta,
        /// esconder (com a marca) e mostrar, aliar e desaliar, a iniciativa (com a lista das peças fora da luta), fechar o Tick e
        /// desfazer.
        pub const PLACE: &str = "mesa-por";
        pub const PLACE_SIDE: &str = "mesa-por-lado";
        pub const PLACE_OWNER: &str = "mesa-por-dono";
        pub const PLACE_HIDDEN: &str = "mesa-por-escondida";
        /// O painel de pôr uma peça: de onde ela vem, na ordem da criatura, da ficha e da improvisada (a escolha e os campos
        /// de cada uma), o nome que só o Mestre vê, o alcance que só aparece quando o servidor o pede, pôr várias, o botão que
        /// arma o clique e o recado. Com o clique armado o painel se recolhe na linha, com o botão de desistir.
        pub const PLACE_PANEL: &str = "mesa-por-painel";
        pub const PLACE_FROM: [&str; 3] = [
            "mesa-por-de-criatura",
            "mesa-por-de-ficha",
            "mesa-por-de-improvisada",
        ];
        pub const PLACE_PART: [&str; 3] = [
            "mesa-por-criatura",
            "mesa-por-ficha",
            "mesa-por-improvisada",
        ];
        pub const PLACE_SEARCH: &str = "mesa-por-procurar";
        pub const PLACE_FOUND: &str = "mesa-por-achadas";
        pub const PLACE_SHEET: &str = "mesa-por-fichas";
        pub const PLACE_WITS: &str = "mesa-por-raciocinio";
        pub const PLACE_ALERTNESS: &str = "mesa-por-prontidao";
        pub const PLACE_DEXTERITY: &str = "mesa-por-destreza";
        pub const PLACE_NAME: &str = "mesa-por-nome";
        pub const PLACE_REACH_ROW: &str = "mesa-por-alcance-linha";
        pub const PLACE_REACH: &str = "mesa-por-alcance";
        /// A escalada da criatura: se ela escala, o passo na parede e se vai ao teto. À vista só quando o servidor já a mandou.
        pub const PLACE_CLIMB_ROW: &str = "mesa-por-escalada-linha";
        pub const PLACE_CLIMBS: &str = "mesa-por-escalada";
        pub const PLACE_CLIMB_STEP: &str = "mesa-por-escalada-passo";
        pub const PLACE_CLIMB_CEILING: &str = "mesa-por-escalada-teto";
        pub const PLACE_MANY: &str = "mesa-por-varias";
        pub const PLACE_ARM: &str = "mesa-por-armar";
        pub const PLACE_SAID: &str = "mesa-por-recado";
        pub const PLACE_LINE: &str = "mesa-por-linha";
        pub const PLACE_LINE_TEXT: &str = "mesa-por-linha-texto";
        pub const PLACE_STOP: &str = "mesa-por-desistir";
        pub const REMOVE: &str = "mesa-tirar";
        pub const REPOSITION: &str = "mesa-reposicionar";
        /// O modo livre: o botão que o liga, e o selo por cima do tabuleiro.
        pub const FREE_MODE: &str = "mesa-livre";
        pub const FREE_NOTE: &str = "mesa-livre-selo";
        /// As ferramentas de área, na ordem da demonstração: Explosão, Leque, Linha.
        pub const TOOLS: [&str; 3] = ["mesa-area-explosao", "mesa-area-leque", "mesa-area-linha"];
        pub const REVEAL: &str = "mesa-revelar";
        pub const HIDE: &str = "mesa-esconder";
        pub const MARK: &str = "mesa-marca";
        pub const SHOW: &str = "mesa-mostrar";
        /// Aliar o NPC (com as intenções à vista do grupo ou não) e desaliar.
        pub const ALLY: &str = "mesa-aliar";
        pub const ALLY_INTENTS: &str = "mesa-aliar-intencoes";
        /// O que o grupo passa a saber da aliada com as intenções à mostra.
        pub const ALLY_TELLS: &str = "mesa-aliar-aviso";
        pub const UNALLY: &str = "mesa-desaliar";
        /// O quadro da peça escolhida, debaixo do tabuleiro: ele, as linhas dele, e o aviso de que não se leu.
        pub const OWN_PANEL: &str = "mesa-peca";
        pub const OWN_LIST: &str = "mesa-peca-linhas";
        pub const OWN_FAILED: &str = "mesa-peca-falhou";
        /// Os gestos da Vida, no quadro: o aviso do limite da morte, o bloco dos gestos, a linha do dano e da cura com o número
        /// dela, o que a mesa respondeu, o "não desmaia", o ajuste, com os quatro campos, e o tirar a Vida.
        pub const LIFE_DEATH: &str = "mesa-vida-morte";
        pub const LIFE_GESTURES: &str = "mesa-vida-gestos";
        pub const LIFE_ROW: &str = "mesa-vida-linha";
        pub const LIFE_AMOUNT: &str = "mesa-vida-quanto";
        pub const LIFE_SAID: &str = "mesa-vida-fala";
        pub const LIFE_STAYS_UP: &str = "mesa-vida-nao-desmaia";
        pub const LIFE_ADJUST: &str = "mesa-vida-ajustar";
        pub const LIFE_ADJUST_TITLE: &str = "mesa-vida-ajustar-titulo";
        pub const LIFE_FIELDS: [&str; 4] = [
            "mesa-vida-maxima",
            "mesa-vida-nao-letal",
            "mesa-vida-letal",
            "mesa-vida-agravado",
        ];
        pub const LIFE_TAKE: &str = "mesa-vida-tirar";
        /// As condições da peça: o título, a lista das que ela tem, e se a que se põe fica à vista do grupo.
        pub const MARKS_TITLE: &str = "mesa-condicoes-titulo";
        pub const MARKS_LIST: &str = "mesa-condicoes";
        pub const MARKS_SHOWN: &str = "mesa-condicoes-a-vista";
        /// O bloco que as põe, e o que a mesa respondeu.
        pub const MARKS_ADD: &str = "mesa-condicoes-por";
        pub const MARKS_SAID: &str = "mesa-condicoes-fala";
        /// A Vida dos inimigos à vista do grupo: o botão, o que ele faz agora, e o que a mesa respondeu.
        pub const FOES: &str = "mesa-inimigos";
        pub const FOES_TEXT: &str = "mesa-inimigos-diz";
        pub const FOES_SAID: &str = "mesa-inimigos-fala";
        pub const INITIATIVE: &str = "mesa-iniciativa";
        /// Rola pelas fichas quem ainda está em branco.
        pub const INITIATIVE_ROLL: &str = "mesa-iniciativa-rolar";
        pub const INITIATIVE_LIST: &str = "mesa-iniciativa-lista";
        pub const TICK: &str = "mesa-tick";
        pub const TICK_N: &str = "mesa-tick-n";
        pub const UNDO: &str = "mesa-desfazer";
        /// O que o Desfazer faria agora: o evento que ele desfaz, ou a recusa.
        pub const UNDO_PREVIEW: &str = "mesa-desfazer-previa";
        pub const REDO: &str = "mesa-refazer";
        /// O que o Refazer traria de volta agora, ou a recusa.
        pub const REDO_PREVIEW: &str = "mesa-refazer-previa";
        /// O registro: os eventos e as recusas, a mais nova no fim.
        pub const LOG: &str = "mesa-registro";
        /// A fita do tempo, do relógio do `Board`.
        pub const FITA: &str = "mesa-fita";
        /// A anotação da peça escolhida (só o Mestre lê): o botão que abre, o painel, o título, o campo, o contador
        /// de letras, os botões de gravar e apagar, e o que o servidor respondeu.
        pub const NOTE_OPEN: &str = "mesa-anotar";
        pub const NOTE_PANEL: &str = "mesa-anotacao";
        pub const NOTE_TITLE: &str = "mesa-anotacao-titulo";
        pub const NOTE_TEXT: &str = "mesa-anotacao-texto";
        pub const NOTE_COUNT: &str = "mesa-anotacao-letras";
        pub const NOTE_SAVE: &str = "mesa-anotacao-gravar";
        pub const NOTE_ERASE: &str = "mesa-anotacao-apagar";
        pub const NOTE_STATUS: &str = "mesa-anotacao-estado";
        /// O nome que os jogadores veem da peça do Mestre, no mesmo painel: a linha, o campo e o botão de gravar.
        pub const NAME_ROW: &str = "mesa-nome-linha";
        pub const NAME_TEXT: &str = "mesa-nome";
        pub const NAME_SAVE: &str = "mesa-nome-gravar";
        /// Soltar a peça escolhida, e agir na porta como Mestre mesmo com peça escolhida.
        pub const RELEASE: &str = "mesa-soltar";
        /// O grupo dos botões que mexem na peça escolhida. Sem nenhuma, leva `data-vazia`, e o CSS esconde os botões no lugar.
        pub const CHOSEN_BAR: &str = "mesa-da-peca";
        /// O caminho traçado ponto a ponto, por cima do tabuleiro: a barra, o liga e desliga, mandar a peça, limpar os
        /// pontos, saltar para baixo e, a quem escala, escolher um lugar na parede ou no teto.
        pub const WAY: [&str; 7] = [
            "mesa-caminho",
            "mesa-tracar",
            "mesa-ir",
            "mesa-limpar",
            "mesa-saltar",
            "mesa-na-parede",
            "mesa-no-teto",
        ];
        pub const MASTER_DOOR: &str = "mesa-porta-mestre";
        /// O botão que copia o link da página do jogador.
        pub const PLAYER_LINK: &str = "mesa-link-jogador";
        /// O aviso discreto de quando os avisos dos esbarrões não se leram.
        pub const NOTICES_NOTE: &str = "mesa-avisos";
        /// O `<script type="application/json">` com os endereços das fixtures e as ilustrações.
        pub const DATA: &str = "mesa-dados";
        /// O aviso do modo (combate de teste, ou combate da mesa) e o do canal ("sem tempo real"), tarefa 136.
        pub const MODE_NOTE: &str = "mesa-modo";
        pub const NET_NOTE: &str = "mesa-rede";
        /// O combate encerrado.
        pub const CLOSED: &str = "mesa-encerrado";
        /// Encerrar e reabrir: o botão da barra, e a pergunta com os dois botões dela.
        pub const END: &str = "mesa-encerrar";
        pub const END_ASK: &str = "mesa-encerrar-pergunta";
        pub const END_YES: &str = "mesa-encerrar-sim";
        pub const END_NO: &str = "mesa-encerrar-nao";
        /// Passar o dano para a ficha, com o combate encerrado: o botão da barra, a caixa com a lista, o que se diz dela e os
        /// dois botões do pé.
        pub const CARRY: &str = "mesa-passar";
        pub const CARRY_ASK: &str = "mesa-passar-caixa";
        pub const CARRY_TITLE: &str = "mesa-passar-titulo";
        pub const CARRY_LIST: &str = "mesa-passar-lista";
        pub const CARRY_SAID: &str = "mesa-passar-fala";
        pub const CARRY_YES: &str = "mesa-passar-sim";
        pub const CARRY_NO: &str = "mesa-passar-nao";
        /// O cartão da peça: o botão do quadro. A caixa é a das duas telas.
        pub const CARD_SEE: &str = "mesa-ver-cartao";
        /// O painel da ação: quem está livre no Tick, a situação da peça escolhida, o formulário da declaração, a prévia e
        /// desistir.
        pub const FREE: &str = "mesa-livres";
        pub const ACT_STATE: &str = "mesa-acao-peca";
        pub const ACT_FORM: &str = "mesa-acao-declarar";
        pub const ACT_WHAT: &str = "mesa-acao-qual";
        /// Os ataques da peça escolhida, na lista de ações.
        pub const ACT_OWN: &str = "mesa-acao-propria";
        /// As armas do livro, na lista de ações. Na criatura ficam atrás de um item só.
        pub const ACT_BOOK: &str = "mesa-acao-livro";
        /// O que rolar em cada ataque da peça escolhida.
        pub const ACT_ROLLS: &str = "mesa-acao-rolagens";
        pub const ACT_TYPED: &str = "mesa-acao-digitada";
        pub const ACT_WINDUP: &str = "mesa-acao-preparo";
        pub const ACT_BLOWS: &str = "mesa-acao-golpes";
        pub const ACT_RECOVERY: &str = "mesa-acao-recuperacao";
        pub const ACT_RANGED: &str = "mesa-acao-distancia";
        pub const ACT_FLURRY_ROW: &str = "mesa-acao-rajada-linha";
        pub const ACT_FLURRY: &str = "mesa-acao-rajada";
        pub const ACT_STRIKE: &str = "mesa-acao-golpe";
        pub const ACT_AIM: &str = "mesa-acao-mirar";
        pub const ACT_CHARGE: &str = "mesa-acao-investida";
        pub const ACT_PREVIEW: &str = "mesa-acao-previa";
        pub const ACT_DECLARE: &str = "mesa-acao-mandar";
        /// Leva à lista da Iniciativa, quando a peça escolhida está fora da luta.
        pub const ACT_ENTER: &str = "mesa-acao-iniciativa";
        pub const INITIATIVE_TITLE: &str = "mesa-iniciativa-titulo";
        /// Os painéis da Iniciativa e da fita: fora da luta, o da Iniciativa vem antes.
        pub const INITIATIVE_PANEL: &str = "mesa-iniciativa-painel";
        pub const FITA_PANEL: &str = "mesa-fita-painel";
        pub const ACT_GIVE_UP: &str = "mesa-acao-desistir";
        /// O completar: o botão, e o que ele faz com a peça escolhida.
        pub const ACT_COMPLETE: &str = "mesa-acao-completar";
        pub const ACT_COMPLETE_TEXT: &str = "mesa-acao-completar-previa";
        /// O desfazer e o refazer só da peça escolhida: os botões, e o que cada um faz.
        pub const PIECE_UNDO: &str = "mesa-peca-desfazer";
        pub const PIECE_UNDO_TEXT: &str = "mesa-peca-desfazer-previa";
        pub const PIECE_REDO: &str = "mesa-peca-refazer";
        pub const PIECE_REDO_TEXT: &str = "mesa-peca-refazer-previa";
        /// Os pedidos dos jogadores: o botão que leva a eles, com a conta, o título, a lista e o que se diz dela.
        pub const ASKS_GO: &str = "mesa-pedidos-ir";
        pub const ASKS_COUNT: &str = "mesa-pedidos-n";
        pub const ASKS_TITLE: &str = "mesa-pedidos-titulo";
        pub const ASKS_LIST: &str = "mesa-pedidos-lista";
        pub const ASKS_SAID: &str = "mesa-pedidos-fala";
    }
}

// O combate da mesa (tarefa 145), no fim do arquivo como o `web::mesa`: o que as duas páginas dividem.
#[cfg(feature = "mesa")]
pub mod art;
#[cfg(feature = "mesa")]
pub mod breach;
#[cfg(feature = "mesa")]
pub mod card;
#[cfg(feature = "mesa")]
pub mod climb;
#[cfg(feature = "mesa")]
pub mod combat;
#[cfg(feature = "mesa")]
pub mod life;
#[cfg(feature = "mesa")]
pub mod menu;
#[cfg(feature = "mesa")]
pub mod names;
#[cfg(feature = "mesa")]
pub mod orders;
#[cfg(feature = "mesa")]
pub mod petition;
#[cfg(feature = "mesa")]
mod raw;
#[cfg(feature = "mesa")]
pub mod things;
#[cfg(feature = "mesa")]
pub mod unread;
#[cfg(feature = "mesa")]
pub mod way;
#[cfg(feature = "mesa")]
pub mod window;
// A mesa de verdade do Mestre (tarefa 135).
#[cfg(feature = "mestre")]
pub mod mesa;
// O combate do lado do jogador (tarefa 145).
#[cfg(feature = "jogador")]
pub mod player;
