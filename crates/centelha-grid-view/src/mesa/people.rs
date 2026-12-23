//! De quem é cada peça, para o Mestre (tarefa 145, fatia 5): os jogadores da mesa, com o número que o servidor deu a cada
//! um, e o nome que os jogadores veem de uma peça do Mestre. Nada disto é evento nem entra no estado.

use super::Notice;

/// Quantas letras o nome de uma peça leva (o teto do servidor).
pub const NAME_MAX: usize = 80;

/// O caminho da página do Mestre e o da página do jogador, no mesmo site.
const MASTER_PATH: &str = "mesa/combate/";
const PLAYER_PATH: &str = "mesa/jogador/";

/// Um jogador da mesa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// O número dele nas peças.
    pub number: u32,
    pub name: String,
    /// Ainda está na mesa. Quem saiu continua dono das peças que tinha, mas não recebe peça nova.
    pub here: bool,
}

/// Quem é quem: os jogadores e os nomes que o Mestre deu.
#[derive(Debug, Clone, Default)]
pub struct People {
    pub(super) players: Vec<Player>,
    /// O nome que os jogadores veem, por peça do Mestre. A que não está aqui aparece sem nome.
    pub(super) names: Vec<Notice>,
}

impl People {
    /// Os jogadores a quem se pode dar uma peça.
    pub fn present(&self) -> impl Iterator<Item = &Player> {
        self.players.iter().filter(|p| p.here)
    }

    /// O nome do jogador de número `n`, se a lista já veio.
    pub fn player(&self, n: u32) -> Option<&str> {
        self.players
            .iter()
            .find(|p| p.number == n)
            .map(|p| p.name.as_str())
    }

    /// O nome que os jogadores veem da peça (vazio: nenhum).
    pub fn name(&self, piece: u32) -> &str {
        self.names
            .iter()
            .find(|n| n.piece == piece)
            .map(|n| n.text.as_str())
            .unwrap_or_default()
    }

    /// O servidor gravou o nome (vazio, os jogadores não veem nome).
    pub fn named(&mut self, piece: u32, name: &str) {
        self.forget(piece);
        self.names.push(Notice {
            seq: 0,
            piece,
            text: name.to_owned(),
        });
    }

    /// O que o servidor tem agora.
    pub fn read_names(&mut self, names: Vec<Notice>) {
        self.names = names;
    }

    pub(super) fn forget(&mut self, piece: u32) {
        self.names.retain(|n| n.piece != piece);
    }
}

/// O nome que o Mestre escreveu, sem os espaços das pontas, e se ele cabe.
pub fn clean_name(text: &str) -> (&str, bool) {
    let t = text.trim();
    (t, t.chars().count() <= NAME_MAX)
}

/// O link da página do jogador, pelo endereço da página do Mestre: o mesmo combate, sem mais nada.
pub fn player_link(href: &str) -> Option<String> {
    let (site, rest) = href.split_once(MASTER_PATH)?;
    let id = rest
        .split(['?', '&', '#'])
        .find_map(|q| q.strip_prefix("id="))
        .filter(|id| super::is_uuid(id))?;
    Some(format!("{site}{PLAYER_PATH}?id={id}"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{log_through, map, uid};
    use super::super::*;
    use super::*;

    fn table(n: usize) -> Table {
        Table::open(&map(), Mode::Pgr, &log_through(n)).unwrap()
    }

    fn ask(f: &FakeServer, what: Aside) -> Result<String, String> {
        let mut p = f.aside(what);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match p.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => panic!("não respondeu na hora"),
        }
    }

    #[test]
    fn the_label_says_whose_piece_it_is_and_the_name_the_players_see() {
        let mut t = table(30);
        assert_eq!(
            (t.label(1), t.label(4)),
            ("Peça 1".into(), "Peça 4 · escondida".into())
        );
        t.meet(
            read_players(r#"[{"seq":1,"peca":7,"texto":"Ana"},{"seq":0,"peca":8,"texto":"Beto"}]"#)
                .unwrap(),
        );
        t.people_mut().named(4, "Lobo");
        assert_eq!(t.label(1), "Peça 1 · Ana");
        assert_eq!(t.label(2), "Peça 2 · Beto");
        assert_eq!(t.label(4), "Peça 4 · Lobo · escondida");
        // o nome que o Mestre dá à peça de um jogador vem com o do dono; sem o dono na lista, vem só ele
        t.people_mut().named(1, "Corvo");
        assert_eq!(t.label(1), "Peça 1 · Corvo (Ana)");
        t.people_mut().named(1, &"é".repeat(60));
        assert_eq!(t.label(1), format!("Peça 1 · {}… (Ana)", "é".repeat(40)));
        t.people_mut().named(1, "\u{200f}");
        assert_eq!(t.label(1), "Peça 1 · Ana");
        let mut alone = table(30);
        alone.people_mut().named(1, "Corvo");
        assert_eq!(alone.label(1), "Peça 1 · Corvo");
        // quem saiu da mesa não recebe peça nova
        let here: Vec<u32> = t.people().present().map(|p| p.number).collect();
        assert_eq!(here, vec![7]);
        t.people_mut().named(4, "");
        assert_eq!(t.label(4), "Peça 4 · escondida");
        // o nome só de caracteres de direção é como nenhum: sem separador solto
        t.people_mut().named(4, "\u{200f}\u{202e}");
        assert_eq!(t.label(4), "Peça 4 · escondida");
        assert_eq!(read_players("null"), None);
    }

    /// A peça nova começa sem nome, como no servidor; a retirada o guarda.
    #[test]
    fn the_new_piece_starts_without_a_name() {
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let mut t = table(4);
        ask(&f, Aside::Name(3, "Lobo".to_owned())).unwrap();
        t.people_mut().named(3, "Lobo");
        let mut go = |i: &Intent, n| {
            let Ok(Reply::Events { events, .. }) =
                read_reply(&f.answer(&intent_text(i).unwrap(), &uid(n)))
            else {
                panic!("recusado");
            };
            t.take_fresh(events).unwrap();
            (
                t.people().name(3).to_owned(),
                ask(&f, Aside::Names).unwrap(),
            )
        };
        let (kept, server) = go(&remove_intent(3), 1);
        assert_eq!(kept, "Lobo");
        assert!(server.contains("Lobo"));
        let again = NewPiece {
            at: Point::new(700, 200).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        let (kept, server) = go(&place_intent(3, &again).unwrap(), 2);
        assert_eq!((kept.as_str(), server.as_str()), ("", "[]"));
    }

    #[test]
    fn the_name_is_trimmed_and_has_a_ceiling() {
        assert_eq!(clean_name("  Lobo  "), ("Lobo", true));
        assert_eq!(clean_name("   "), ("", true));
        assert!(clean_name(&"é".repeat(NAME_MAX)).1);
        assert!(!clean_name(&"é".repeat(NAME_MAX + 1)).1);
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(4)).unwrap();
        assert_eq!(
            ask(&f, Aside::Name(3, "a\nb".to_owned())).unwrap_err(),
            "o nome não leva caractere de controle"
        );
        assert_eq!(ask(&f, Aside::Names).unwrap(), "[]");
    }

    #[test]
    fn the_player_link_is_the_same_combat_and_nothing_else() {
        let id = "00000000-0000-4000-8000-000000000145";
        for tail in [format!("?id={id}"), format!("?fixture=passo-04&id={id}#x")] {
            assert_eq!(
                player_link(&format!("https://exemplo.org/centelha/mesa/combate/{tail}")),
                Some(format!(
                    "https://exemplo.org/centelha/mesa/jogador/?id={id}"
                ))
            );
        }
        assert_eq!(player_link("https://exemplo.org/mesa/combate/?id=x"), None);
        assert_eq!(
            player_link(&format!("https://exemplo.org/grid/?id={id}")),
            None
        );
    }
}
