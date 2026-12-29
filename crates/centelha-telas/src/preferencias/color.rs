//! As contas do seletor de cor: `#rrggbb`, RGB e HSL, e a cor como a área e a faixa do seletor a veem (matiz, saturação e
//! brilho). O que se guarda é sempre `#rrggbb`; os outros formatos só aparecem no seletor.

/// Os três canais, de 0 a 255.
pub type Rgb = [u8; 3];

/// Um formato em que o leitor lê, digita e copia a cor: uma linha do seletor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Hex,
    Rgb,
    Hsl,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Hsl];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.name() == name)
    }

    /// O nome de cada campo, para o leitor de tela.
    #[must_use]
    pub const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Hex => &["Cor em HEX"],
            Self::Rgb => &["Vermelho", "Verde", "Azul"],
            Self::Hsl => &["Matiz, em graus", "Saturação, em %", "Luminosidade, em %"],
        }
    }

    /// O aviso do valor que não é cor.
    #[must_use]
    pub const fn refusal(self) -> &'static str {
        match self {
            Self::Hex => "Isto não é uma cor. Use, por exemplo, #a1b2c3 ou #abc.",
            Self::Rgb => "Cada campo vai de 0 a 255.",
            Self::Hsl => "O matiz é um número em graus; saturação e luminosidade vão de 0 a 100.",
        }
    }
}

/// A cor do seletor: o matiz em graus (de 0 até antes de 360), a saturação e o brilho de 0 a 1. O cinza e o preto não têm
/// matiz próprio: aqui ele fica guardado, e a faixa não pula.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

fn unit(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

fn byte(x: f64) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "já entre 0 e 255"
    )]
    let b = (unit(x) * 255.0).round() as u8;
    b
}

impl Hsv {
    /// A cor de `rgb`. O que ela não diz (o matiz do cinza, a saturação do preto) fica como em `keep`.
    #[must_use]
    pub fn from_rgb(rgb: Rgb, keep: Self) -> Self {
        let [r, g, b] = rgb.map(|x| f64::from(x) / 255.0);
        let max = r.max(g).max(b);
        let span = max - r.min(g).min(b);
        if rgb == [0; 3] {
            return Self { v: 0.0, ..keep };
        }
        if rgb[0] == rgb[1] && rgb[1] == rgb[2] {
            return Self {
                h: keep.h,
                s: 0.0,
                v: max,
            };
        }
        let sixth = if rgb[0] >= rgb[1] && rgb[0] >= rgb[2] {
            (g - b) / span
        } else if rgb[1] >= rgb[2] {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
        Self {
            h: (sixth * 60.0).rem_euclid(360.0),
            s: span / max,
            v: max,
        }
    }

    #[must_use]
    pub fn rgb(self) -> Rgb {
        [5.0, 3.0, 1.0].map(|n: f64| {
            let k = (n + self.h / 60.0).rem_euclid(6.0);
            byte(self.v * (1.0 - self.s * k.min(4.0 - k).clamp(0.0, 1.0)))
        })
    }

    /// `h` em graus, `s` e `l` de 0 a 1.
    #[must_use]
    pub fn from_hsl(h: f64, s: f64, l: f64) -> Self {
        let (s, l) = (unit(s), unit(l));
        let v = l + s * l.min(1.0 - l);
        Self {
            h: h.rem_euclid(360.0),
            // na metade escura a conta não depende da luminosidade: o preto guarda a saturação
            s: if l <= 0.5 {
                2.0 * s / (1.0 + s)
            } else {
                2.0 * (1.0 - l / v)
            },
            v,
        }
    }

    /// O matiz em graus, a saturação e a luminosidade de 0 a 1.
    #[must_use]
    pub fn hsl(self) -> [f64; 3] {
        let l = self.v * (1.0 - self.s / 2.0);
        let s = if l <= 0.5 {
            self.s / (2.0 - self.s)
        } else if l < 1.0 {
            (self.v - l) / (1.0 - l)
        } else {
            0.0
        };
        [self.h, unit(s), l]
    }

    /// `#rrggbb`, como se guarda.
    #[must_use]
    pub fn hex(self) -> String {
        let [r, g, b] = self.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// O matiz em graus inteiros, de 0 a 359.
    #[must_use]
    pub fn degrees(self) -> f64 {
        self.h.round().rem_euclid(360.0)
    }

    /// O que cada campo mostra em `format`.
    #[must_use]
    pub fn fields(self, format: Format) -> Vec<String> {
        match format {
            Format::Hex => vec![self.hex()],
            Format::Rgb => self.rgb().iter().map(ToString::to_string).collect(),
            Format::Hsl => {
                let [_, s, l] = self.hsl();
                vec![
                    self.degrees().to_string(),
                    percent(s).to_string(),
                    percent(l).to_string(),
                ]
            }
        }
    }

    /// O texto que o botão de copiar leva.
    #[must_use]
    pub fn text(self, format: Format) -> String {
        let f = self.fields(format);
        match (format, f.as_slice()) {
            (Format::Rgb, [r, g, b]) => format!("rgb({r}, {g}, {b})"),
            (Format::Hsl, [h, s, l]) => format!("hsl({h}, {s}%, {l}%)"),
            _ => self.hex(),
        }
    }
}

/// De 0 a 1 para o inteiro de 0 a 100 que se lê.
#[must_use]
pub fn percent(x: f64) -> f64 {
    (x * 100.0).round()
}

/// Um número simples, sem expoente nem `inf`.
fn plain(raw: &str) -> Option<f64> {
    let t = raw.trim();
    let ok = t.bytes().any(|b| b.is_ascii_digit())
        && t.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'));
    t.parse().ok().filter(|_| ok)
}

fn channel(raw: &str) -> Option<u8> {
    let x = plain(raw).filter(|x| (0.0..=255.0).contains(x))?;
    Some(byte(x / 255.0))
}

fn part(raw: &str) -> Option<f64> {
    let t = raw.trim();
    plain(t.strip_suffix('%').unwrap_or(t))
        .filter(|x| (0.0..=100.0).contains(x))
        .map(|x| x / 100.0)
}

fn hue(raw: &str) -> Option<f64> {
    let t = raw.trim();
    plain(t.strip_suffix("deg").or(t.strip_suffix('°')).unwrap_or(t))
}

fn from_channels(raw: [&str; 3], keep: Hsv) -> Option<Hsv> {
    let [r, g, b] = raw.map(channel);
    Some(Hsv::from_rgb([r?, g?, b?], keep))
}

fn from_parts(raw: [&str; 3]) -> Option<Hsv> {
    Some(Hsv::from_hsl(hue(raw[0])?, part(raw[1])?, part(raw[2])?))
}

/// Uma cor escrita inteira: `#abc`, `#aabbcc` (com ou sem o `#`), `rgb(...)` ou `hsl(...)`. A que tem transparência não vale:
/// as cores do site são sólidas.
#[must_use]
pub fn parse(raw: &str, keep: Hsv) -> Option<Hsv> {
    let t = raw.trim().trim_end_matches(';').to_ascii_lowercase();
    if let Some((name, rest)) = t.split_once('(') {
        let list: Vec<&str> = rest
            .strip_suffix(')')?
            .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        let three = match *list.as_slice() {
            [a, b, c] => [a, b, c],
            [a, b, c, "1" | "1.0" | "100%"] => [a, b, c],
            _ => return None,
        };
        return match name.trim() {
            "rgb" | "rgba" => from_channels(three, keep),
            "hsl" | "hsla" => from_parts(three),
            _ => None,
        };
    }
    let h = t.strip_prefix('#').unwrap_or(&t);
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digits: Vec<u8> = h
        .chars()
        .filter_map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect();
    let rgb = match *digits.as_slice() {
        [r, g, b] => [r * 17, g * 17, b * 17],
        [a, b, c, d, e, f] => [a * 16 + b, c * 16 + d, e * 16 + f],
        _ => return None,
    };
    Some(Hsv::from_rgb(rgb, keep))
}

/// A cor depois de o leitor pôr `text` no campo `at` de `format`: a cor inteira, se foi isso que ele escreveu, ou a de `now` com
/// só esse campo mudado.
#[must_use]
pub fn typed(format: Format, at: usize, text: &str, now: Hsv) -> Option<Hsv> {
    if format == Format::Hex || text.contains(['#', '(']) {
        return parse(text, now);
    }
    let mut fields = now.fields(format);
    *fields.get_mut(at)? = text.to_owned();
    let [a, b, c] = fields.as_slice() else {
        return None;
    };
    let three = [a.as_str(), b.as_str(), c.as_str()];
    if format == Format::Rgb {
        from_channels(three, now)
    } else {
        from_parts(three)
    }
}
