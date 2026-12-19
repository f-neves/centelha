//! O compilado em binário (`mapa.compilado.bin`) e em JSON, e o hash XXH64 do binário.
//!
//! O binário: `CGM1`, depois só inteiros sem sinal em LEB128 (7 bits por byte). Os com sinal vão em zigue-zague
//! (`0, -1, 1, -2...` viram `0, 1, 2, 3...`). Cada contorno grava o primeiro ponto e, depois, a diferença para o
//! anterior; os índices dos triângulos, a diferença para o índice anterior, também em zigue-zague. Listas levam
//! a contagem na frente.

use crate::compile::{Class, Clean, Compiled, Shapes};

/// A marca do começo do arquivo.
const MAGIC: &[u8; 4] = b"CGM1";

/// O que deu errado ao ler o binário.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Não começa com `CGM1`.
    Magic,
    /// Acabou no meio.
    Truncated,
    /// Número grande demais para o campo.
    Overflow,
    /// Sobrou algo no fim.
    Trailing,
}

struct Writer(Vec<u8>);

impl Writer {
    fn u(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.0.push(byte);
                break;
            }
            self.0.push(byte | 0x80);
        }
    }

    fn i(&mut self, v: i64) {
        self.u(((v << 1) ^ (v >> 63)) as u64);
    }

    fn len(&mut self, n: usize) {
        self.u(n as u64);
    }

    fn contour(&mut self, c: &[[i32; 2]]) {
        self.len(c.len());
        let mut prev = [0i64, 0];
        for p in c {
            let (x, y) = (i64::from(p[0]), i64::from(p[1]));
            self.i(x - prev[0]);
            self.i(y - prev[1]);
            prev = [x, y];
        }
    }

    fn shapes(&mut self, shapes: &Shapes) {
        self.len(shapes.len());
        for s in shapes {
            self.len(s.len());
            for c in s {
                self.contour(c);
            }
        }
    }

    fn cleans(&mut self, cleans: &[Clean]) {
        self.len(cleans.len());
        for c in cleans {
            self.u(u64::from(c.source));
            self.shapes(&c.shapes);
        }
    }
}

/// O compilado em binário.
pub fn encode(c: &Compiled) -> Vec<u8> {
    let mut w = Writer(MAGIC.to_vec());
    w.i(i64::from(c.width));
    w.i(i64::from(c.height));
    w.cleans(&c.floors);
    w.cleans(&c.difficult);
    w.len(c.classes.len());
    for class in &c.classes {
        w.i(i64::from(class.radius));
        w.shapes(&class.walkable);
        w.contour(&class.points);
        w.len(class.triangles.len());
        let mut prev = 0i64;
        for &t in &class.triangles {
            w.i(i64::from(t) - prev);
            prev = i64::from(t);
        }
    }
    w.0
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u(&mut self) -> Result<u64, DecodeError> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = *self.bytes.get(self.at).ok_or(DecodeError::Truncated)?;
            self.at += 1;
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(DecodeError::Overflow)
    }

    fn i(&mut self) -> Result<i64, DecodeError> {
        let u = self.u()?;
        Ok((u >> 1) as i64 ^ -((u & 1) as i64))
    }

    fn i32(&mut self) -> Result<i32, DecodeError> {
        i32::try_from(self.i()?).map_err(|_| DecodeError::Overflow)
    }

    /// Uma contagem, limitada pelo que resta do arquivo (cada item custa ao menos um byte).
    fn len(&mut self) -> Result<usize, DecodeError> {
        let n = usize::try_from(self.u()?).map_err(|_| DecodeError::Overflow)?;
        if n > self.bytes.len() - self.at {
            return Err(DecodeError::Truncated);
        }
        Ok(n)
    }

    fn contour(&mut self) -> Result<Vec<[i32; 2]>, DecodeError> {
        let n = self.len()?;
        let mut out = Vec::with_capacity(n);
        let mut prev = [0i64, 0];
        for _ in 0..n {
            prev = [prev[0] + self.i()?, prev[1] + self.i()?];
            let p = [
                i32::try_from(prev[0]).map_err(|_| DecodeError::Overflow)?,
                i32::try_from(prev[1]).map_err(|_| DecodeError::Overflow)?,
            ];
            out.push(p);
        }
        Ok(out)
    }

    fn shapes(&mut self) -> Result<Shapes, DecodeError> {
        let n = self.len()?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let m = self.len()?;
            let mut s = Vec::with_capacity(m);
            for _ in 0..m {
                s.push(self.contour()?);
            }
            out.push(s);
        }
        Ok(out)
    }

    fn cleans(&mut self) -> Result<Vec<Clean>, DecodeError> {
        let n = self.len()?;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            let source = u32::try_from(self.u()?).map_err(|_| DecodeError::Overflow)?;
            out.push(Clean {
                source,
                shapes: self.shapes()?,
            });
        }
        Ok(out)
    }
}

/// Lê o binário de volta.
pub fn decode(bytes: &[u8]) -> Result<Compiled, DecodeError> {
    if bytes.get(..4) != Some(MAGIC.as_slice()) {
        return Err(DecodeError::Magic);
    }
    let mut r = Reader { bytes, at: 4 };
    let width = r.i32()?;
    let height = r.i32()?;
    let floors = r.cleans()?;
    let difficult = r.cleans()?;
    let n = r.len()?;
    let mut classes = Vec::with_capacity(n);
    for _ in 0..n {
        let radius = r.i32()?;
        let walkable = r.shapes()?;
        let points = r.contour()?;
        let m = r.len()?;
        let mut triangles = Vec::with_capacity(m);
        let mut prev = 0i64;
        for _ in 0..m {
            prev += r.i()?;
            triangles.push(u32::try_from(prev).map_err(|_| DecodeError::Overflow)?);
        }
        classes.push(Class {
            radius,
            walkable,
            points,
            triangles,
        });
    }
    if r.at != bytes.len() {
        return Err(DecodeError::Trailing);
    }
    Ok(Compiled {
        width,
        height,
        floors,
        difficult,
        classes,
    })
}

/// O compilado em JSON (a outra opção de formato da medida 3).
pub fn to_json(c: &Compiled) -> String {
    serde_json::to_string(c).unwrap_or_default()
}

/// O hash XXH64 do binário (medida 6: o mesmo no nativo e no navegador).
pub fn hash(c: &Compiled) -> u64 {
    centelha_grid::hash::hash_bytes(&encode(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Compiled {
        Compiled {
            width: 1000,
            height: 800,
            floors: vec![Clean {
                source: 2,
                shapes: vec![vec![vec![[0, 0], [100, 0], [100, 100]]]],
            }],
            difficult: Vec::new(),
            classes: vec![Class {
                radius: 25,
                walkable: vec![vec![vec![[26, 26], [974, 26], [974, 774], [26, 774]]]],
                points: vec![[26, 26], [974, 26], [974, 774], [26, 774]],
                triangles: vec![0, 1, 2, 0, 2, 3],
            }],
        }
    }

    #[test]
    fn the_binary_reads_back_the_same() {
        let c = sample();
        let bytes = encode(&c);
        assert_eq!(decode(&bytes), Ok(c.clone()));
        assert_eq!(
            decode(&bytes[..bytes.len() - 1]),
            Err(DecodeError::Truncated)
        );
        let mut more = bytes.clone();
        more.push(0);
        assert_eq!(decode(&more), Err(DecodeError::Trailing));
        assert_eq!(decode(b"XXXX"), Err(DecodeError::Magic));
        let json: Compiled = serde_json::from_str(&to_json(&c)).unwrap_or_else(|_| sample());
        assert_eq!(json, c);
    }
}
