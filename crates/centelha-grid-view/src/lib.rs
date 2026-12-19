//! O desenho do Grid (tarefa G003): a cena meio 3D em WebGL2, direto pelo `web-sys`, sem `unsafe`.
//!
//! A conta (câmera, cena, malhas, clique por raio, névoa) é Rust puro, testada no nativo. O desenho no navegador
//! fica atrás da feature `web` (o módulo `web`). Nada daqui decide regra: posição, distância, custo e lado vêm do motor
//! (`centelha-grid`), em centímetros inteiros; o `f32` fica só no desenho e na câmera (plano do Grid, §6.1).

pub mod board;
pub mod camera;
pub mod doors;
pub mod elevation;
pub mod fita;
pub mod fog;
pub mod math;
pub mod mesh;
pub mod num;
pub mod pick;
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
    /// O `<script type="application/json">` com o endereço do mapa e as ilustrações.
    pub const DATA: &str = "grid-dados";
}
