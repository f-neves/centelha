//! "Imagens sem uso": as imagens de fundo que nenhum mapa da mesa usa mais, para o Mestre ver e apagar (ADR 0023, parte 6).
//!
//! Trocar ou tirar a imagem de um mapa não a apaga: desfazer a traz de volta, e outro mapa pode usá-la. Só aqui ela se apaga, uma
//! a uma, com a pergunta. Nada se confere antes do clique: é preciso ler o texto de cada mapa.
//!
//! - **A recente espera um dia.** Outra aba pode ter acabado de enviá-la, sem ter salvo o mapa ainda.
//! - **Quem decide é o banco:** ele recusa a que algum mapa usa, mesmo que esta lista esteja velha.

use centelha_supabase::{
    DrawingFault, DrawingsApi, GuideApi, GuideError, GuideFault, GuideFile, Remote,
};

use super::{Desk, Page, size_text};
use crate::{UNREACHABLE_TEXT, escape};

/// O que há no balde da mesa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spares {
    /// Sem uso, e antigas o bastante para apagar.
    pub old: Vec<GuideFile>,
    /// Sem uso, mas enviadas há menos de um dia.
    pub fresh: usize,
    /// Todas, com as em uso.
    pub all: Vec<GuideFile>,
}

/// O que o botão de uma imagem faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpareAct {
    See,
    Delete,
}

impl SpareAct {
    /// O ato pelo `data-sobra`.
    pub fn read(value: &str) -> Option<Self> {
        match value {
            "ver" => Some(Self::See),
            "apagar" => Some(Self::Delete),
            _ => None,
        }
    }
}

fn row_html(f: &GuideFile, date: &dyn Fn(&str) -> String) -> String {
    let (file, when) = (escape(&f.file), escape(&date(&f.created)));
    let size = size_text(f.size);
    let button = |act: &str, text: &str| {
        format!(
            "<button type=\"button\" class=\"btn mini\" data-sobra=\"{act}\" aria-label=\"{text}: imagem de {when}\">{text}</button>"
        )
    };
    format!(
        "<li class=\"cb-combate\" data-imagem=\"{file}\"><span class=\"cb-quem\"><b>Imagem de {when}</b> <span class=\"cb-quando\">{size}</span></span><span class=\"bloco-acoes\">{}{}</span></li>",
        button("ver", "Ver"),
        button("apagar", "Apagar")
    )
}

/// A lista das imagens sem uso.
pub fn spares_html(s: &Spares, date: &dyn Fn(&str) -> String) -> String {
    let fresh = match s.fresh {
        0 => String::new(),
        1 => "<p class=\"nota-mini\">Há mais uma sem uso, enviada há menos de um dia. Ela aparece aqui depois disso, porque pode ser de um mapa ainda não salvo.</p>".to_owned(),
        n => format!("<p class=\"nota-mini\">Há mais {n} sem uso, enviadas há menos de um dia. Elas aparecem aqui depois disso, porque podem ser de um mapa ainda não salvo.</p>"),
    };
    let rows: String = s.old.iter().map(|f| row_html(f, date)).collect();
    let list = if rows.is_empty() {
        "<p class=\"vazio\">Nenhuma imagem de fundo para apagar.</p>".to_owned()
    } else {
        format!("<ul class=\"cb-lista\">{rows}</ul>")
    };
    format!("{list}{fresh}")
}

impl<P: Page, A: DrawingsApi + GuideApi> Desk<'_, P, A> {
    /// A resposta do balde. Na falha, a frase; nada, se a sessão acabou e a página já foi entrar de novo.
    fn heard<T>(&self, answer: Remote<Result<T, GuideError>>) -> Result<T, Option<GuideError>> {
        match answer {
            Remote::Ready(r) => r.map_err(Some),
            Remote::Unreachable => Err(Some(GuideError::new(GuideFault::Unsure, UNREACHABLE_TEXT))),
            Remote::NoSession => {
                self.login();
                Err(None)
            }
        }
    }

    /// Confere as imagens da mesa contra o texto de cada mapa, e escreve a lista. Se um mapa não se lê, não se sabe o que ele
    /// usa, e nada se oferece.
    pub async fn spares(&self) -> Option<Spares> {
        self.page.spare_said("Conferindo as imagens de fundo…");
        let found = self.look().await;
        match &found {
            Ok(s) => {
                self.page
                    .spares(&spares_html(s, &|iso| self.page.date(iso)));
                self.page.spare_said("");
            }
            Err(why) => {
                self.page.spares("");
                if let Some(why) = why {
                    self.page
                        .spare_said(&format!("As imagens não se conferiram. {why}"));
                }
            }
        }
        found.ok()
    }

    async fn look(&self) -> Result<Spares, Option<String>> {
        let all = self
            .heard(self.api.guides(&self.table.id).await)
            .map_err(|e| e.map(|e| e.text))?;
        let mut left = all.clone();
        if !left.is_empty() {
            let rows = match self.api.drawings(&self.table.id).await {
                Remote::Ready(Ok(rows)) => rows,
                other => return Err(self.unread(other)),
            };
            for d in rows {
                if left.is_empty() {
                    break;
                }
                match self.api.drawing(&d.id).await {
                    // a mesma conta do banco: o uuid em qualquer lugar do texto
                    Remote::Ready(Ok(whole)) => left.retain(|f| !whole.text.contains(&f.file)),
                    // apagado agora mesmo: não usa mais nada
                    Remote::Ready(Err(e)) if e.fault == DrawingFault::Gone => {}
                    other => return Err(self.unread(other)),
                }
            }
        }
        let (old, fresh): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|f| self.page.day_old(&f.created));
        Ok(Spares {
            old,
            fresh: fresh.len(),
            all,
        })
    }

    fn unread<T>(
        &self,
        answer: Remote<Result<T, centelha_supabase::DrawingError>>,
    ) -> Option<String> {
        match answer {
            Remote::Ready(r) => r.err().map(|e| e.text),
            Remote::Unreachable => Some(UNREACHABLE_TEXT.to_owned()),
            Remote::NoSession => {
                self.login();
                None
            }
        }
    }

    /// Mostra a imagem na linha dela.
    pub async fn see_spare(&self, f: &GuideFile) {
        self.page.spare_said("Buscando a imagem…");
        match self.heard(self.api.read_guide(&self.table.id, &f.file).await) {
            Ok(bytes) => {
                self.page.picture(&f.file, &bytes);
                self.page.spare_said("");
            }
            Err(Some(e)) => self
                .page
                .spare_said(&format!("A imagem não chegou. {}", e.text)),
            Err(None) => {}
        }
    }

    /// Apaga a imagem, com a pergunta, e confere tudo de novo: é a lista nova que diz se ela se foi.
    pub async fn delete_spare(&self, f: &GuideFile) -> Option<Spares> {
        let message = format!(
            "Apagar a imagem de {} ({})? Não dá para desfazer. Um mapa aberto e ainda não salvo que a use, ou um Desfazer que a traria de volta, fica sem ela.",
            self.page.date(&f.created),
            size_text(f.size)
        );
        if !self
            .page
            .confirm("Apagar a imagem", &message, "Apagar")
            .await
        {
            return None;
        }
        self.page.spare_said("Apagando…");
        let answer = match self.heard(self.api.delete_guide(&self.table.id, &f.file).await) {
            Ok(()) => None,
            Err(None) => return None,
            Err(Some(e)) => Some(e.text),
        };
        let now = self.spares().await?;
        let said = if now.all.iter().all(|g| g.file != f.file) {
            "Imagem apagada.".to_owned()
        } else {
            let why = answer.unwrap_or_else(|| "Algum mapa passou a usá-la.".to_owned());
            format!("A imagem não foi apagada. {why}")
        };
        self.page.spare_said(&said);
        Some(now)
    }
}
