//! O binário dos arquivos do motor (o compilado do mapa, ADR 0016, e o instantâneo da mesa, ADR 0017): LEB128
//! na escrita mais curta, zigue-zague nos números com sinal, e uma leitura estrita que não reserva memória pela
//! contagem lida. Os dois formatos leem por aqui, e cada um traduz o [`CodecError`] para o erro dele.

/// O que a leitura dos números recusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodecError {
    /// Acabou no meio.
    Truncated,
    /// Número que não cabe no campo.
    Overflow,
    /// LEB128 com byte sobrando.
    NotMinimal,
    /// Contagem maior que os bytes que restam.
    Count,
}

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
    pub(crate) fn byte(&mut self) -> Result<u8, CodecError> {
        let b = *self.bytes.get(self.at).ok_or(CodecError::Truncated)?;
        self.at += 1;
        Ok(b)
    }

    pub(crate) fn u(&mut self) -> Result<u64, CodecError> {
        let mut v = 0_u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let part = u64::from(b & 0x7f);
            // no décimo byte só cabe 1 bit
            if shift == 63 && part > 1 {
                return Err(CodecError::Overflow);
            }
            v |= part << shift;
            if b & 0x80 == 0 {
                // o último byte 0 depois do primeiro é byte sobrando
                if b == 0 && shift > 0 {
                    return Err(CodecError::NotMinimal);
                }
                return Ok(v);
            }
        }
        Err(CodecError::Overflow)
    }

    pub(crate) fn i(&mut self) -> Result<i64, CodecError> {
        let u = self.u()?;
        let half = i64::from_ne_bytes((u >> 1).to_ne_bytes());
        Ok(if u & 1 == 0 { half } else { !half })
    }

    pub(crate) fn u32(&mut self) -> Result<u32, CodecError> {
        u32::try_from(self.u()?).map_err(|_| CodecError::Overflow)
    }

    pub(crate) fn i32(&mut self) -> Result<i32, CodecError> {
        i32::try_from(self.i()?).map_err(|_| CodecError::Overflow)
    }

    /// Uma contagem de itens que ocupam ao menos `min` bytes cada: os `n` itens cabem no que resta.
    pub(crate) fn len(&mut self, min: usize) -> Result<usize, CodecError> {
        let n = usize::try_from(self.u()?).map_err(|_| CodecError::Count)?;
        let left = self.bytes.len().saturating_sub(self.at);
        if n.checked_mul(min).is_none_or(|need| need > left) {
            return Err(CodecError::Count);
        }
        Ok(n)
    }
}
