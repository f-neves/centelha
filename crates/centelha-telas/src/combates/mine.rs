//! "Meus mapas" na escolha do mapa do combate novo (ADR 0023): os desenhos da mesa que já servem para um combate, e o combate
//! que se abre num deles.
//!
//! - **Só aparece o que serve.** A lista do banco não diz se o mapa tem erro: a tela lê o texto e o confere. O que passou fica
//!   anotado no navegador (o `id` e a versão), e não se lê de novo enquanto não mudar. O que não passou se conta numa frase.
//! - **Quem confere é o pacote dos mapas** ([`Check`]), que só vem quando há o que conferir. O do Escudo segue sem o motor.
//! - **Abrir confere de novo.** O texto se lê na hora: o mapa pode ter sido apagado ou mudado depois da lista.
//! - **Sem a tabela no banco,** nada aparece, nem o link.

use centelha_supabase::{CombatsApi, DrawingFault, DrawingsApi, Remote, TableCombat, TableDrawing};

use super::{Page, opened};
use crate::{UNREACHABLE_TEXT, escape};

/// O que o valor de uma opção traz antes do `id` do desenho. O dos mapas prontos é o nome do arquivo.
const MINE: &str = "meu:";

/// A função global que o módulo da página define para carregar o pacote dos mapas (a mesma de `centelha-web`,
/// `site/table_page.rs`), e a que ele exporta.
pub const LOADER: &str = "centelhaMeusMapas";
pub const EXPORT: &str = "mapas_para_combate";

/// Quem faz do desenho o mapa do combate ([`crate::mapas::combat_map`], no pacote dos mapas).
pub trait Check {
    /// O texto do mapa, ou a frase da recusa. Nada, se o pacote não chegou.
    fn combat_map(&self, text: &str) -> impl Future<Output = Option<Result<String, String>>>;
}

/// O que a escolha do mapa mostra dos desenhos da mesa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    /// O link para a página "Meus mapas".
    pub link: bool,
    /// Os que servem para um combate, na ordem do banco.
    pub fit: Vec<TableDrawing>,
    pub note: String,
}

/// O desenho de uma opção, se ela é de um.
pub fn read_choice(value: &str) -> Option<&str> {
    value.strip_prefix(MINE)
}

/// As opções do grupo "Meus mapas".
pub fn options_html(fit: &[TableDrawing]) -> String {
    fit.iter()
        .map(|d| {
            format!(
                "<option value=\"{MINE}{}\">{}</option>",
                escape(&d.id),
                escape(&d.name)
            )
        })
        .collect()
}

fn mark(d: &TableDrawing) -> String {
    format!("{}:{}", d.id, d.version)
}

fn note(unfit: usize, lost: usize) -> String {
    let unfit = match unfit {
        0 => String::new(),
        1 => "Um mapa seu ainda não serve para um combate e não está na lista. Veja em Meus mapas."
            .to_owned(),
        n => format!(
            "{n} mapas seus ainda não servem para um combate e não estão na lista. Veja em Meus mapas."
        ),
    };
    let lost = match lost {
        0 => "",
        1 => "Um mapa seu não chegou. Recarregue a página para tentar de novo.",
        _ => "Alguns mapas seus não chegaram. Recarregue a página para tentar de novo.",
    };
    [unfit.as_str(), lost].join(" ").trim().to_owned()
}

/// Lê os desenhos da mesa e confere os que ainda não passaram (`kept`, o que o navegador anotou). Devolve o que mostrar e a
/// anotação nova, só com os desenhos desta lista.
pub async fn read(
    check: &impl Check,
    api: &impl DrawingsApi,
    table_id: &str,
    kept: &str,
) -> (Mine, Option<String>) {
    let rows = match api.drawings(table_id).await {
        Remote::Ready(Ok(rows)) => rows,
        Remote::Ready(Err(e))
            if matches!(e.fault, DrawingFault::NotYet | DrawingFault::NotMaster) =>
        {
            return (Mine::default(), None);
        }
        // sem sessão, quem manda à entrada é a lista dos combates
        Remote::NoSession => return (Mine::default(), None),
        Remote::Ready(Err(_)) | Remote::Unreachable => {
            let out = Mine {
                link: true,
                note: "Seus mapas não chegaram. Recarregue a página para tentar de novo."
                    .to_owned(),
                ..Mine::default()
            };
            return (out, None);
        }
    };
    let (mut fit, mut unfit, mut lost) = (Vec::new(), 0, 0);
    let mut stopped = false;
    for row in rows {
        if kept.split(' ').any(|k| k == mark(&row)) {
            fit.push(row);
            continue;
        }
        // sem o pacote, ler os outros não adianta
        if stopped {
            lost += 1;
            continue;
        }
        match api.drawing(&row.id).await {
            Remote::Ready(Ok(whole)) => match check.combat_map(&whole.text).await {
                // a linha que veio com o texto é a mais nova: a anotação é da versão que se conferiu
                Some(Ok(_)) => fit.push(whole.row),
                Some(Err(_)) => unfit += 1,
                None => {
                    stopped = true;
                    lost += 1;
                }
            },
            Remote::Ready(Err(e)) if e.fault == DrawingFault::Gone => {}
            _ => lost += 1,
        }
    }
    let kept: Vec<String> = fit.iter().map(mark).collect();
    let out = Mine {
        link: true,
        note: note(unfit, lost),
        fit,
    };
    (out, Some(kept.join(" ")))
}

/// Abre um combate no desenho `drawing`. Devolve a lista nova dos combates. Se o mapa sumiu ou deixou de servir, diz por quê, e
/// nada se abre.
pub async fn fight(
    page: &(impl Page + Check),
    api: &(impl CombatsApi + DrawingsApi),
    base: &str,
    table_id: &str,
    drawing: &str,
) -> Option<Vec<TableCombat>> {
    page.say("Abrindo o combate…");
    let whole = match api.drawing(drawing).await {
        Remote::Ready(Err(e)) if e.fault == DrawingFault::Gone => {
            page.say("Este mapa foi apagado, e nada foi aberto. Escolha outro.");
            return None;
        }
        Remote::Ready(r) => Remote::Ready(r.map_err(|e| format!("{} Nada foi aberto.", e.text))),
        Remote::Unreachable => Remote::Unreachable,
        Remote::NoSession => Remote::NoSession,
    };
    let whole = super::ready(page, base, whole, |why| page.say(why))?;
    let map = match page.combat_map(&whole.text).await {
        Some(Ok(map)) => map,
        None => {
            page.say(UNREACHABLE_TEXT);
            return None;
        }
        Some(Err(why)) => {
            page.say(&format!("{why} Nada foi aberto."));
            return None;
        }
    };
    let name = &whole.row.name;
    let answer = api.new_drawn_combat(table_id, name, &map).await;
    opened(page, api, base, table_id, name, answer).await
}
