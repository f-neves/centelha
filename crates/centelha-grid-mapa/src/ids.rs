//! Os `id` da página `grid-mapa-sonda/`: o gerador escreve a casca com eles e o WebAssembly os procura. O
//! gerador repete os mesmos textos (o crate só entra no pacote da página).

/// O canvas do editor.
pub const CANVAS: &str = "ms-tela";
/// A linha de estado.
pub const STATUS: &str = "ms-estado";
/// A saída das medidas.
pub const OUTPUT: &str = "ms-saida";
/// As ferramentas.
pub const TOOL_SCALE: &str = "ms-f-escala";
/// Polígono ponto a ponto.
pub const TOOL_POLYGON: &str = "ms-f-poligono";
/// Muro encadeado.
pub const TOOL_WALL: &str = "ms-f-muro";
/// Porta.
pub const TOOL_DOOR: &str = "ms-f-porta";
/// Janela.
pub const TOOL_WINDOW: &str = "ms-f-janela";
/// Porta secreta.
pub const TOOL_SECRET: &str = "ms-f-secreta";
/// Pincel.
pub const TOOL_BRUSH: &str = "ms-f-pincel";
/// Mover a vista.
pub const TOOL_PAN: &str = "ms-f-mover";
/// O arquivo da imagem.
pub const IMAGE: &str = "ms-imagem";
/// O arquivo UVTT.
pub const UVTT: &str = "ms-uvtt";
/// Abrir um `mapa.json`.
pub const OPEN: &str = "ms-abrir";
/// O tipo da região.
pub const KIND: &str = "ms-tipo";
/// A altura do piso, em cm.
pub const HEIGHT: &str = "ms-altura";
/// A distância da escala, em metros.
pub const DISTANCE: &str = "ms-distancia";
/// O quadrado do UVTT, em cm.
pub const SQUARE: &str = "ms-quadrado";
/// Desfazer.
pub const UNDO: &str = "ms-desfazer";
/// Refazer.
pub const REDO: &str = "ms-refazer";
/// Compilar.
pub const COMPILE: &str = "ms-compilar";
/// Gravar o `mapa.json` e a versão dos jogadores.
pub const SAVE: &str = "ms-gravar";
/// Gravar o compilado.
pub const SAVE_COMPILED: &str = "ms-gravar-compilado";
/// Gravar a imagem em WebP.
pub const SAVE_IMAGE: &str = "ms-gravar-imagem";
/// Medir.
pub const MEASURE: &str = "ms-medir";
