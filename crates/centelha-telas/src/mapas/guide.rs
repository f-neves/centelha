//! A imagem por baixo do desenho, sem o navegador: o que se escreve no quadro ao lado, a redução antes do envio e o envio.
//!
//! **Só o Mestre a vê.** O desenho guarda o uuid do arquivo e o lugar; o combate e o arquivo que se baixa, nem isso.

use centelha_mapas::Tool;
use centelha_mapas::guide::{FileId, SIDE_MAX};
use centelha_supabase::{GuideApi, GuideError, GuideFault, Remote};

use crate::UNREACHABLE_TEXT;

// ------------------------------------------------------------ o arquivo escolhido

/// O maior arquivo que se abre, em bytes: 30 MB. Ele se reduz antes de sair do computador.
pub const SOURCE_BYTES_MAX: f64 = 30.0 * 1024.0 * 1024.0;

/// O maior lado do arquivo que se abre, em pontos. Mais que isto pode derrubar a aba.
pub const SOURCE_SIDE_MAX: u32 = 16_384;

const KINDS: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/avif",
    "image/gif",
];

pub const UNREAD: &str = "O navegador não conseguiu ler esta imagem.";
pub const NO_WEBP: &str = "Este navegador não converte a imagem para webp. Ponha-a pelo Chrome, pelo Edge ou pelo Firefox.";
pub const STILL_BIG: &str = "A imagem não coube em 3 MB nem reduzida. Use uma mais simples.";

/// Por que o arquivo nem se abre, pelo tipo e pelo tamanho em bytes.
pub fn refuse_file(kind: &str, bytes: f64) -> Option<&'static str> {
    if !KINDS.contains(&kind) {
        return Some("Escolha uma imagem PNG, JPEG, webp, AVIF ou GIF.");
    }
    (bytes > SOURCE_BYTES_MAX).then_some("O arquivo é grande demais: o máximo é 30 MB.")
}

/// As reduções a tentar, da melhor à menor: o tamanho em pontos e a qualidade. Vale a primeira que couber no teto do balde. Nada,
/// se a imagem não tem tamanho que sirva.
pub fn reductions((w, h): (u32, u32)) -> Vec<((u32, u32), f64)> {
    let long = w.max(h);
    if w == 0 || h == 0 || long > SOURCE_SIDE_MAX {
        return Vec::new();
    }
    let top = long.min(SIDE_MAX);
    [(4, 0.9), (4, 0.75), (3, 0.75), (2, 0.75), (1, 0.75)]
        .into_iter()
        .map(|(quarters, quality)| {
            let to = (top * quarters / 4).max(1);
            // até 16.384 × 4.096: cabe no u32
            let side = |v: u32| ((v * to + long / 2) / long).max(1);
            ((side(w), side(h)), quality)
        })
        .collect()
}

// ------------------------------------------------------------ o banco

/// O pedido, com a frase da falha. Nada na falha, se a sessão acabou.
fn told<R>(answer: Remote<Result<R, GuideError>>) -> Result<R, GuideError> {
    match answer {
        Remote::Ready(r) => r,
        Remote::Unreachable => Err(GuideError::new(GuideFault::Unsure, UNREACHABLE_TEXT)),
        Remote::NoSession => Err(GuideError::new(
            GuideFault::Refused,
            "Sua sessão acabou. Entre de novo noutra aba e volte aqui.",
        )),
    }
}

/// Envia a imagem. A resposta perdida se pede de novo uma vez, com o mesmo nome, que não guarda duas.
///
/// # Errors
///
/// A frase da falha. Nada entrou no desenho.
pub async fn send(
    api: &impl GuideApi,
    table: &str,
    file: FileId,
    bytes: &[u8],
) -> Result<(), String> {
    let file = file.to_string();
    let mut out = told(api.send_guide(table, &file, bytes).await);
    if matches!(&out, Err(e) if e.fault == GuideFault::Unsure) {
        out = told(api.send_guide(table, &file, bytes).await);
    }
    out.map_err(|e| format!("A imagem não foi enviada. {}", e.text))
}

/// Busca a imagem do desenho.
///
/// # Errors
///
/// A frase da falha. O desenho abre igual.
pub async fn fetch(api: &impl GuideApi, table: &str, file: FileId) -> Result<Vec<u8>, String> {
    told(api.read_guide(table, &file.to_string()).await)
        .map_err(|e| format!("A imagem de fundo não chegou. {}", e.text))
}

// ------------------------------------------------------------ o quadro ao lado

/// Como está a imagem do desenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// O desenho não tem imagem.
    None,
    Coming,
    Here,
    /// Não chegou.
    Missing,
}

/// O que o quadro diz da imagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    pub picture: Picture,
    /// Uma imagem nova está a caminho do banco.
    pub sending: bool,
    /// Se ela aparece, e quanto se vê através dela, em centésimos. É só desta aba: não se salva.
    pub shown: bool,
    pub clear: u32,
    pub tool: Tool,
    /// Os pontos já postos da escala.
    pub points: usize,
}

/// A transparência com que ela nasce, e a maior.
pub const CLEAR: u32 = 30;
pub const CLEAR_MAX: u32 = 90;

fn button(act: &str, text: &str, pressed: Option<bool>) -> String {
    let pressed = pressed.map_or_else(String::new, |on| format!(" aria-pressed=\"{on}\""));
    format!(
        "<button type=\"button\" class=\"btn mini\" data-faz=\"{act}\"{pressed}>{text}</button>"
    )
}

/// A parte da imagem no quadro, com nada escolhido.
pub fn corner_html(c: &Corner) -> String {
    let put = |text: &str| {
        if c.sending {
            "<p class=\"nota-mini\">Enviando a imagem…</p>".to_owned()
        } else {
            button("guia-por", text, None)
        }
    };
    let title = "<h3>Imagem de fundo</h3>";
    if c.picture == Picture::None {
        return format!(
            "{title}<p class=\"nota-mini\">Para desenhar por cima de um mapa pronto. Só o Mestre a vê: ela não vai ao combate nem ao arquivo que se baixa.</p><div class=\"bloco-acoes\">{}</div>",
            put("Pôr imagem…")
        );
    }
    let state = match c.picture {
        Picture::Coming => "<p class=\"nota-mini\">Buscando a imagem…</p>".to_owned(),
        Picture::Missing => format!(
            "<p class=\"nota-mini\">A imagem não chegou. O desenho continua igual.</p>{}",
            button("guia-buscar", "Buscar de novo", None)
        ),
        _ => {
            let on = if c.shown { " checked" } else { "" };
            format!(
                "<label class=\"chk\"><input type=\"checkbox\" data-campo=\"guia-mostrar\"{on}> Mostrar</label><label>Transparência <input type=\"range\" min=\"0\" max=\"{CLEAR_MAX}\" step=\"10\" data-campo=\"guia-transparencia\" value=\"{}\"></label>",
                c.clear
            )
        }
    };
    let help = match (c.tool, c.points) {
        (Tool::MoveGuide, _) => {
            "<p class=\"nota-mini\">Arraste a imagem, ou use as setas: 10 cm cada, 1 m com Shift.</p>"
        }
        (Tool::ScaleGuide, 0) => {
            "<p class=\"nota-mini\">Clique em dois pontos da imagem com a distância conhecida, como as pontas de uma parede.</p>"
        }
        (Tool::ScaleGuide, 1) => "<p class=\"nota-mini\">Agora, o segundo ponto.</p>",
        (Tool::ScaleGuide, _) => {
            "<label>Entre os dois pontos (m) <input type=\"text\" inputmode=\"decimal\" size=\"6\" data-campo=\"guia-distancia\" value=\"\"></label>"
        }
        _ => "",
    };
    let acts = [
        button(
            "guia-escala",
            "Acertar a escala",
            Some(c.tool == Tool::ScaleGuide),
        ),
        button("guia-mover", "Mover", Some(c.tool == Tool::MoveGuide)),
        put("Trocar…"),
        button("guia-tirar", "Tirar", None),
    ]
    .concat();
    format!("{title}{state}<div class=\"bloco-acoes\">{acts}</div>{help}")
}
