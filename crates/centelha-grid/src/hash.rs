//! Hash estável: bytes canônicos escritos à mão (inteiros em little-endian, na ordem que quem escreve fixa) e
//! XXH64 com semente 0. Nunca o JSON: a ordem das chaves e a forma dos números mudariam o hash.

use twox_hash::XxHash64;

/// Os bytes canônicos de uma visão ou de um estado, montados campo a campo.
#[derive(Debug, Default, Clone)]
pub struct Canonical {
    bytes: Vec<u8>,
}

impl Canonical {
    /// Um escritor vazio.
    pub fn new() -> Self {
        Self::default()
    }

    /// Acrescenta um `i32` em little-endian.
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.bytes.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// Acrescenta um `u32` em little-endian.
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.bytes.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// Acrescenta um `u64` em little-endian.
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.bytes.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// Acrescenta um byte.
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.bytes.push(v);
        self
    }

    /// Os bytes escritos até aqui.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// O XXH64 dos bytes escritos.
    pub fn hash(&self) -> u64 {
        hash_bytes(&self.bytes)
    }
}

/// XXH64 com semente 0.
pub fn hash_bytes(bytes: &[u8]) -> u64 {
    XxHash64::oneshot(0, bytes)
}
