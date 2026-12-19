//! O binário do instantâneo da mesa (ADR 0017, item 6): LEB128 na escrita mais curta, zigue-zague nos números
//! com sinal, e uma leitura estrita que não reserva memória pela contagem lida. É o mesmo desenho do compilado
//! (ADR 0016), com o erro do instantâneo.

use crate::board::BoardError;

/// A escrita.
pub(crate) struct Writer(pub(crate) Vec<u8>);

impl Writer {
    pub(crate) fn u(&mut self, mut v: u64) -> &mut Self {
        loop {
            let low = u8::try_from(v & 0x7f).unwrap_or(0);
            v >>= 7;
            if v == 0 {
                self.0.push(low);
                return self;
            }
            self.0.push(low | 0x80);
        }
    }

    pub(crate) fn i(&mut self, v: i64) -> &mut Self {
        // zigue-zague: o sinal vai para o bit 0
        self.u(u64::from_ne_bytes(((v << 1) ^ (v >> 63)).to_ne_bytes()))
    }

    pub(crate) fn byte(&mut self, b: u8) -> &mut Self {
        self.0.push(b);
        self
    }

    pub(crate) fn len(&mut self, n: usize) -> &mut Self {
        self.u(u64::try_from(n).unwrap_or(u64::MAX))
    }
}

/// A leitura.
pub(crate) struct Reader<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) at: usize,
}

impl Reader<'_> {
    pub(crate) fn byte(&mut self) -> Result<u8, BoardError> {
        let b = *self.bytes.get(self.at).ok_or(BoardError::Truncated)?;
        self.at += 1;
        Ok(b)
    }

    pub(crate) fn u(&mut self) -> Result<u64, BoardError> {
        let mut v = 0_u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let part = u64::from(b & 0x7f);
            // no décimo byte só cabe 1 bit
            if shift == 63 && part > 1 {
                return Err(BoardError::Overflow);
            }
            v |= part << shift;
            if b & 0x80 == 0 {
                // o último byte 0 depois do primeiro é byte sobrando
                if b == 0 && shift > 0 {
                    return Err(BoardError::NotMinimal);
                }
                return Ok(v);
            }
        }
        Err(BoardError::Overflow)
    }

    pub(crate) fn i(&mut self) -> Result<i64, BoardError> {
        let u = self.u()?;
        let half = i64::from_ne_bytes((u >> 1).to_ne_bytes());
        Ok(if u & 1 == 0 { half } else { !half })
    }

    pub(crate) fn u32(&mut self) -> Result<u32, BoardError> {
        u32::try_from(self.u()?).map_err(|_| BoardError::Overflow)
    }

    pub(crate) fn i32(&mut self) -> Result<i32, BoardError> {
        i32::try_from(self.i()?).map_err(|_| BoardError::Overflow)
    }

    /// Um byte que só pode valer 0 ou 1.
    pub(crate) fn flag(&mut self) -> Result<bool, BoardError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(BoardError::Invalid),
        }
    }

    /// Uma contagem de itens que ocupam ao menos `min` bytes cada: os `n` itens cabem no que resta.
    pub(crate) fn len(&mut self, min: usize) -> Result<usize, BoardError> {
        let n = usize::try_from(self.u()?).map_err(|_| BoardError::Count)?;
        let left = self.bytes.len().saturating_sub(self.at);
        if n.checked_mul(min).is_none_or(|need| need > left) {
            return Err(BoardError::Count);
        }
        Ok(n)
    }

    /// Como [`Reader::len`], com o teto de `max` itens.
    pub(crate) fn len_max(&mut self, min: usize, max: usize) -> Result<usize, BoardError> {
        let n = self.len(min)?;
        if n > max {
            return Err(BoardError::TooMany);
        }
        Ok(n)
    }
}
