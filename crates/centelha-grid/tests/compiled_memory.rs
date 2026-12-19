//! O compilado hostil não ocupa memória (ADR 0016, item 6): a leitura não reserva pela contagem lida e confere
//! as ordens enquanto lê. Três arquivos de 4 MiB com uma contagem enorme e zeros até o fim (classes de raio 0,
//! pisos todos da região 0, polígonos sem contorno) são recusados cedo, e o pico de memória da leitura, medido
//! por um alocador que conta, fica abaixo de 1 MiB (um quarto do arquivo).
//!
//! O pico vem do `allocation_counter::measure`, que conta só as alocações da thread que mede: os outros testes
//! rodando ao mesmo tempo não entram na conta.

use centelha_grid::compiled::{Compiled, CompiledError, VERSION};
use centelha_grid::map::MAX_BYTES;

/// O LEB128 de `v`.
fn leb(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(v % 128).unwrap_or(0);
        v /= 128;
        if v == 0 {
            out.push(low);
            return out;
        }
        out.push(low + 128);
    }
}

/// O cabeçalho de um mapa de 10 × 10, mais `body`, a contagem e zeros até 4 MiB. A contagem é a maior que a
/// leitura aceita para itens de `min` bytes cada no que resta (com `min` 1, a que a leitura antiga aceitava).
fn hostile(body: &[u8], min: usize) -> Vec<u8> {
    let mut out = b"CGM".to_vec();
    out.push(VERSION);
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&[10, 10, 0]);
    out.extend_from_slice(body);
    let count_at = out.len();
    // a contagem ocupa 3 ou 4 bytes em LEB128 para esses valores; o resto são zeros
    let mut count = leb(0);
    for width in [4, 3] {
        let n = (MAX_BYTES - count_at - width) / min;
        let b = leb(u64::try_from(n).unwrap_or(0));
        if b.len() == width {
            count = b;
            break;
        }
    }
    out.extend_from_slice(&count);
    out.resize(MAX_BYTES, 0);
    out
}

/// A leitura do arquivo e o pico de memória dela, em bytes.
fn read(bytes: &[u8]) -> (Result<Compiled, CompiledError>, u64) {
    let mut out = Err(CompiledError::Truncated);
    let info = allocation_counter::measure(|| out = Compiled::decode(bytes));
    (out, info.bytes_max)
}

#[test]
fn the_hostile_files_are_refused_early_and_small() {
    let cases = [
        // as classes (4 bytes cada no mínimo): nenhum piso, nenhum terreno difícil, e milhões de classes de raio 0
        (hostile(&[0, 0], 4), CompiledError::RadiusOrder),
        // os pisos (2 bytes cada): milhões de camadas da região 0, e a segunda repete a primeira
        (hostile(&[], 2), CompiledError::RegionOrder),
        // os polígonos (8 bytes cada): um piso da região 0 com centenas de milhares de polígonos sem contorno
        (hostile(&[1, 0], 8), CompiledError::EmptyPolygon),
        // os três arquivos com a contagem de um item por byte: a contagem já não cabe
        (hostile(&[0, 0], 1), CompiledError::Count),
        (hostile(&[], 1), CompiledError::Count),
        (hostile(&[1, 0], 1), CompiledError::Count),
        // um item a menos de byte que o mínimo: 7 por polígono (o mínimo é 8) e 1 por ponto (o mínimo é 2)
        (hostile(&[1, 0], 7), CompiledError::Count),
        (hostile(&[1, 0, 1, 1], 1), CompiledError::Count),
    ];
    for (bytes, want) in &cases {
        assert_eq!(bytes.len(), MAX_BYTES);
        let (got, peak) = read(bytes);
        assert_eq!(got.as_ref().err(), Some(want));
        // muito abaixo de 4 vezes o arquivo: recusado cedo, a leitura não passa de 1 MiB
        assert!(
            peak < 1 << 20,
            "{want:?}: o pico foi de {peak} bytes para um arquivo de {}",
            bytes.len()
        );
    }
    // a conta do alocador funciona: um piso com um triângulo ocupa memória ao ler, e o vazio lê
    let triangle = [
        b"CGM".as_slice(),
        &[VERSION],
        &[0; 8],
        &[10, 10, 0],
        // um piso da região 0 com um polígono de um contorno de 3 pontos: (0, 0), (10, 0), (10, 10)
        &[1, 0, 1, 1, 3, 0, 0, 20, 0, 0, 20],
        &[0, 0],
    ]
    .concat();
    let (got, peak) = read(&triangle);
    assert_eq!(got.map(|c| c.floors.len()), Ok(1));
    assert!(peak > 0 && peak < 1024, "{peak}");
}
