//! Exportar e importar pelo seletor de arquivos do Android: a pessoa escolhe a pasta (ou o
//! arquivo) em qualquer lugar, inclusive Google Drive, OneDrive, Dropbox e outras nuvens. O seletor
//! roda numa Activity à parte (`DocPicker.java`); o app consulta a resposta a cada quadro. No
//! desktop, e se o seletor não abrir, a exportação grava nas pastas de sempre
//! ([`platform::save_file`]).

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui;

use crate::app::ArtApp;
use crate::platform::{self, docs};
use crate::projects::ImageUse;

/// O seletor está aberto, esperando a pessoa.
pub enum Pending {
    /// Exportando: o arquivo já pronto em `tmp`, copiado para onde a pessoa escolher.
    Export {
        tmp: PathBuf,
        ext: String,
        /// "Imagem salva", "PDF salvo"…
        done: &'static str,
    },
    /// Importando um arquivo para este uso.
    Import(Target),
}

/// Para que serve o arquivo importado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Uma imagem (ou pincel, amostras, modelo…), como na janela de importar.
    Use(ImageUse),
    /// Abrir um projeto ou PSD.
    Open,
}

/// Tipos que o seletor mostra para cada uso.
fn mimes(target: Target) -> &'static [&'static str] {
    match target {
        Target::Use(
            ImageUse::Layer
            | ImageUse::Reference
            | ImageUse::Palette
            | ImageUse::Material
            | ImageUse::ExtraTip,
        ) => &["image/*"],
        // .abr, .sut, .ase, .obj, .artapp, .psd não têm um tipo MIME confiável nos provedores.
        _ => &["*/*"],
    }
}

/// Pasta temporária dos arquivos que passam pelo seletor.
fn temp_dir(kind: &str) -> PathBuf {
    platform::data_dir().join("seletor").join(kind)
}

/// Nome sugerido no seletor: o do projeto, ou "Desenho".
fn suggested_name(app: &ArtApp, ext: &str) -> String {
    let name = if app.projects.name == "Sem título" {
        "Desenho".to_string()
    } else {
        crate::projects::clean_name(&app.projects.name)
    };
    format!("{name}.{ext}")
}

/// "nome.png" → "nome".
fn stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string())
}

impl ArtApp {
    /// Entrega um arquivo exportado: no Android abre "Salvar em…" (qualquer pasta ou nuvem); no
    /// desktop, ou se o seletor não abrir, grava na pasta de imagens. `done` é o começo da
    /// mensagem ("Imagem salva").
    pub fn deliver_export(
        &mut self,
        ext: &str,
        mime: &str,
        done: &'static str,
        bytes: Result<Vec<u8>, String>,
    ) {
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("Não foi possível exportar: {e}");
                return;
            }
        };
        if docs::SUPPORTED && self.doc_pick.is_none() {
            let name = suggested_name(self, ext);
            let dir = temp_dir("exportar");
            let _ = std::fs::remove_dir_all(&dir);
            let tmp = dir.join(format!("exportar.{ext}"));
            let started = std::fs::create_dir_all(&dir)
                .map_err(|e| e.to_string())
                .and_then(|()| platform::write_atomic(&tmp, &bytes))
                .and_then(|()| docs::save(&tmp, mime, &name));
            match started {
                Ok(()) => {
                    self.doc_pick = Some(Pending::Export {
                        tmp,
                        ext: ext.to_string(),
                        done,
                    });
                    self.status = "Escolha onde salvar…".into();
                    return;
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    log::warn!("seletor de arquivos: {e}");
                }
            }
        }
        self.status = match platform::save_file(ext, &bytes) {
            Ok(path) => format!("{done} em {}", path.display()),
            Err(e) => format!("Não foi possível salvar: {e}"),
        };
    }

    /// Abre o seletor do Android para importar um arquivo de qualquer lugar (Drive, nuvem…).
    pub fn import_from_anywhere(&mut self, target: Target) {
        if self.doc_pick.is_some() {
            return;
        }
        let dir = temp_dir("importar");
        // Só o último importado fica guardado.
        let _ = std::fs::remove_dir_all(&dir);
        match docs::open(mimes(target), &dir) {
            Ok(()) => self.doc_pick = Some(Pending::Import(target)),
            Err(e) => self.status = format!("Não foi possível abrir o seletor: {e}"),
        }
    }

    /// A cada quadro: recebe a resposta do seletor.
    pub fn doc_pick_tick(&mut self, ctx: &egui::Context) {
        if self.doc_pick.is_none() {
            return;
        }
        let Some(answer) = docs::result() else {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        };
        let Some(pending) = self.doc_pick.take() else {
            return;
        };
        match pending {
            Pending::Export { tmp, ext, done } => {
                self.status = match answer {
                    Ok(Some(name)) => format!("{done}: {name}"),
                    Ok(None) => "Exportação cancelada.".into(),
                    // Não deu para gravar lá: guarda na pasta de imagens para não perder.
                    Err(e) => match std::fs::read(&tmp)
                        .map_err(|e| e.to_string())
                        .and_then(|b| platform::save_file(&ext, &b))
                    {
                        Ok(path) => format!(
                            "Não foi possível salvar no local escolhido ({e}). Ficou em {}",
                            path.display()
                        ),
                        Err(_) => format!("Não foi possível salvar: {e}"),
                    },
                };
                let _ = std::fs::remove_file(&tmp);
            }
            Pending::Import(target) => match answer {
                Ok(Some(s)) => {
                    let (path, name) = s.split_once('\t').unwrap_or((s.as_str(), ""));
                    let path = PathBuf::from(path);
                    let name = if name.is_empty() {
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    } else {
                        name.to_string()
                    };
                    match target {
                        Target::Use(u) => self.use_picked_file(u, &path),
                        // Fica como desenho novo: salvar pergunta onde gravar (a cópia temporária
                        // não vira o arquivo do projeto).
                        Target::Open => self.open_copy(path, stem(&name)),
                    }
                }
                Ok(None) => {}
                Err(e) => self.status = format!("Não foi possível importar: {e}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_uses_ask_for_images() {
        assert_eq!(mimes(Target::Use(ImageUse::Layer)), &["image/*"]);
        assert_eq!(mimes(Target::Use(ImageUse::Brushes)), &["*/*"]);
        assert_eq!(mimes(Target::Open), &["*/*"]);
        assert_eq!(stem("meu desenho.psd"), "meu desenho");
    }
}
