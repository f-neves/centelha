//! Sonda de tamanho da mesa (só no ramo da sonda). Cada função chama o motor de verdade com entradas que vêm do
//! JavaScript, e o que não vem do JavaScript passa pelo `black_box`, para o otimizador não jogar nada fora.

use core::hint::black_box;

use centelha_grid::board::{self, Board, Event, EventKind, Intent, Role, wire};
use centelha_grid::clock::Mode;
use centelha_grid::map::Map;

/// A base: o mapa lido do JSON e o combate novo, com o hash. Toda variante tem isto.
pub fn base(map_json: &str) -> u64 {
    match Map::from_json(map_json) {
        Ok(map) => Board::new(&map, Mode::Pgr).hash(),
        Err(_) => 0,
    }
}

/// O leitor do `wire`: a intenção, o evento e a lista.
pub fn reader(text: &str) -> u64 {
    let mut n = 0;
    if let Ok(i) = wire::intent_from_json(text) {
        black_box(&i);
        n += 1;
    }
    if let Ok(e) = wire::event_from_json(text) {
        black_box(&e);
        n += 2;
    }
    if let Ok(l) = wire::log_from_json(text) {
        black_box(&l);
        n += 4;
    }
    n + u64::from(wire::role_from_text(text).is_some())
}

/// O escritor do `wire`: a intenção e o evento, de valores que o otimizador não conhece.
pub fn writer(piece: u32) -> String {
    let i = black_box(Intent::Remove { piece });
    let e = black_box(Event {
        v: board::EVENT_VERSION,
        seq: u64::from(piece),
        kind: EventKind::Removed { piece },
    });
    let mut s = wire::intent_to_json(&i).unwrap_or_default();
    s.push_str(&wire::event_to_json(&e).unwrap_or_default());
    s.push_str(&wire::role_to_text(black_box(Role::Player(piece))));
    s
}

/// O estado: o instantâneo lido e escrito, o `validate`, o `apply`, o `replay` e o `undo`, sem o JSON.
pub fn state(snapshot: &[u8], map_json: &str, piece: u32) -> u64 {
    let Ok(map) = Map::from_json(map_json) else {
        return 0;
    };
    let Ok(mut b) = Board::read(snapshot, &map) else {
        return 1;
    };
    let role = black_box(Role::Player(piece));
    let intent = black_box(Intent::Remove { piece });
    let base = b.clone();
    let mut log: Vec<Event> = Vec::new();
    if let Ok(events) = board::validate(&b, &map, role, &intent) {
        for e in events {
            if board::apply(&mut b, &map, &e).is_ok() {
                log.push(e);
            }
        }
    }
    let log = black_box(log);
    let mut h = b.hash();
    if let Ok(r) = board::replay(&base, &map, &log) {
        h ^= r.hash();
    }
    if let Ok((e, r)) = board::undo(&base, &map, role, &log, u64::from(piece)) {
        black_box(&e);
        h ^= r.hash();
    }
    h ^ b.encode().map_or(0, |v| v.len() as u64)
}

/// Tudo: as chamadas do servidor (`wire`), com o leitor, o escritor e o estado.
pub fn all(snapshot: &[u8], map_json: &str, role: &str, text: &str, seq: u64) -> String {
    let mut s = wire::new_combat(map_json, role);
    s.push_str(&wire::intent(snapshot, map_json, role, text));
    s.push_str(&wire::undo(snapshot, map_json, role, text, seq));
    s.push_str(&wire::replay(snapshot, map_json, text));
    s.push_str(&wire::apply(snapshot, map_json, text));
    s
}

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    pub fn sonda_base(map_json: &str) -> f64 {
        super::base(map_json) as f64
    }

    #[cfg(feature = "leitor")]
    #[wasm_bindgen]
    pub fn sonda_leitor(text: &str) -> f64 {
        super::reader(text) as f64
    }

    #[cfg(feature = "escritor")]
    #[wasm_bindgen]
    pub fn sonda_escritor(piece: u32) -> String {
        super::writer(piece)
    }

    #[cfg(feature = "estado")]
    #[wasm_bindgen]
    pub fn sonda_estado(snapshot: &[u8], map_json: &str, piece: u32) -> f64 {
        super::state(snapshot, map_json, piece) as f64
    }

    #[cfg(feature = "tudo")]
    #[wasm_bindgen]
    pub fn sonda_tudo(snapshot: &[u8], map_json: &str, role: &str, text: &str, seq: f64) -> String {
        super::all(snapshot, map_json, role, text, seq as u64)
    }
}
