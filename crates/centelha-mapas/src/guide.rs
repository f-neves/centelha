//! A imagem que o Mestre põe por baixo do desenho, para desenhar por cima (ADR 0023, parte 6): qual é, onde fica e a escala.
//!
//! **Sigilo:** ela é só do Mestre. O mapa do combate e o arquivo que se baixa não a levam, nem dizem que existe.
//!
//! **O endereço não sai do texto.** O desenho diz qual é o arquivo por um uuid, que aqui vira um número ([`FileId`]). Quem monta o
//! endereço o escreve de volta: nada do que estava no texto chega lá.

use core::fmt;

use centelha_grid::Point;

use crate::edit::Refusal;

/// A menor e a maior coordenada do canto da imagem, em cm, para um lado e para o outro.
pub const PLACE_MAX: i32 = 1_000_000;

/// A maior escala, em milésimos de cm por ponto: 10 m. A menor é 1.
pub const SCALE_MAX: i32 = 1_000_000;

/// O maior lado da imagem, em pontos.
pub const SIDE_MAX: u32 = 4_096;

/// A menor distância entre os dois pontos da escala, em pontos da imagem. Mais perto que isto, um tremor da mão vira metros.
pub const APART_MIN: f64 = 10.0;

/// O nome do arquivo no balde: um uuid, guardado como número.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId(u128);

impl FileId {
    /// Lê um uuid na forma de sempre: 36 letras, minúsculas, com os quatro traços. Nada mais serve.
    pub fn read(text: &str) -> Option<Self> {
        // o texto enorme nem se percorre
        if text.len() != 36 {
            return None;
        }
        let hex: String = text.chars().filter(|c| *c != '-').collect();
        let id = Self(u128::from_str_radix(&hex, 16).ok()?);
        // escrito de volta, tem de ser o mesmo: os traços no lugar, sem maiúscula nem sinal
        (id.to_string() == text).then_some(id)
    }
}

impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = format!("{:032x}", self.0);
        for (i, c) in hex.chars().enumerate() {
            if matches!(i, 8 | 12 | 16 | 20) {
                f.write_str("-")?;
            }
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

/// A imagem posta. Só existe com os números dentro dos limites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guide {
    file: FileId,
    x: i32,
    y: i32,
    scale: i32,
}

/// O inteiro mais perto.
pub(crate) fn whole(v: f64) -> i32 {
    // a conversão satura, e o que passa da faixa o `new` recusa; o NaN vira 0
    #[allow(clippy::cast_possible_truncation)]
    {
        v.round() as i32
    }
}

impl Guide {
    /// A imagem com o canto de cima à esquerda em (`x`, `y`) cm, e `scale` milésimos de cm por ponto. Fora dos limites, nada.
    pub fn new(file: FileId, (x, y): (i32, i32), scale: i32) -> Option<Self> {
        let on = |v| (-PLACE_MAX..=PLACE_MAX).contains(&v);
        let fits = on(x) && on(y) && (1..=SCALE_MAX).contains(&scale);
        fits.then_some(Self { file, x, y, scale })
    }

    pub fn file(&self) -> FileId {
        self.file
    }

    /// O canto de cima à esquerda, em cm.
    pub fn corner(&self) -> (i32, i32) {
        (self.x, self.y)
    }

    /// Milésimos de cm por ponto da imagem.
    pub fn scale(&self) -> i32 {
        self.scale
    }

    /// A imagem nova de `size` pontos: no canto do mapa de `map` cm, inteira dentro dele, e encostada no lado que aperta.
    ///
    /// # Errors
    ///
    /// Uma imagem sem tamanho, ou maior que [`SIDE_MAX`].
    pub fn place(file: FileId, size: (u32, u32), map: (i32, i32)) -> Result<Self, Refusal> {
        let side = |points: u32, cm: i32| {
            let ok = (1..=SIDE_MAX).contains(&points) && cm > 0;
            ok.then(|| i64::from(cm) * 1000 / i64::from(points))
        };
        let (w, h) = side(size.0, map.0)
            .zip(side(size.1, map.1))
            .ok_or(Refusal::GuideSize)?;
        let scale = i32::try_from(w.min(h)).map_err(|_| Refusal::GuideSize)?;
        Self::new(file, (0, 0), scale.clamp(1, SCALE_MAX)).ok_or(Refusal::GuideSize)
    }

    /// A imagem com a escala acertada: entre os pontos `a` e `b` do mapa, clicados por cima dela, há `cm`. O que está em `a` fica
    /// onde está.
    ///
    /// # Errors
    ///
    /// Os pontos perto demais, ou a escala e o lugar fora dos limites.
    pub fn scaled(&self, a: Point, b: Point, cm: i32) -> Result<Self, Refusal> {
        let (ax, ay) = (f64::from(a.x()), f64::from(a.y()));
        let apart = (f64::from(b.x()) - ax).hypot(f64::from(b.y()) - ay);
        let was = f64::from(self.scale);
        if apart * 1000.0 / was < APART_MIN {
            return Err(Refusal::GuidePoints);
        }
        let scale = whole(was * f64::from(cm) / apart);
        // pela escala já arredondada, para o ponto não andar
        let grown = f64::from(scale) / was;
        let corner = |at: f64, from: i32| whole(at - (at - f64::from(from)) * grown);
        Self::new(self.file, (corner(ax, self.x), corner(ay, self.y)), scale)
            .ok_or(Refusal::GuideSize)
    }

    /// A imagem levada a outro lugar. Ela pode sair do mapa.
    ///
    /// # Errors
    ///
    /// Longe demais dele.
    pub fn moved(&self, dx: i32, dy: i32) -> Result<Self, Refusal> {
        let to = (self.x.saturating_add(dx), self.y.saturating_add(dy));
        Self::new(self.file, to, self.scale).ok_or(Refusal::OffMap)
    }

    /// A largura e a altura da imagem de `size` pontos, em cm.
    pub fn covers(&self, size: (u32, u32)) -> (f64, f64) {
        let cm = |points: u32| f64::from(points) * f64::from(self.scale) / 1000.0;
        (cm(size.0), cm(size.1))
    }
}
