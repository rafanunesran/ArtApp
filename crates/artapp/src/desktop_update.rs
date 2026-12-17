//! Atualizar o ArtApp no computador (Windows, Linux e macOS), com a mesma interface do Android
//! (`updater.rs`): confere a última release, baixa o pacote desta plataforma, troca o programa no
//! lugar onde ele está e reabre.
//!
//! O pacote é um `.tar.gz` (veja o job `desktop` em `.github/workflows/android.yml`):
//! - Windows: `ArtApp/ArtApp.exe`;
//! - Linux: `ArtApp/artapp` (o mesmo pacote que se baixa do site);
//! - macOS: `ArtApp.app` inteiro (troca o pacote todo para a assinatura continuar valendo).
//!
//! A troca: o pacote é aberto numa pasta ao lado do programa (`.artapp-atualizacao`), o programa
//! em uso é renomeado para `<nome>.old` (o Windows deixa renomear, mas não apagar, um .exe aberto)
//! e o novo entra no lugar. Quando a janela fecha (o desenho já foi gravado), o novo é aberto. O
//! `.old` é apagado na próxima abertura ([`cleanup`]).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use crate::platform::update::InstallState;

/// O pacote de atualização desta plataforma na release. `None`: sem atualização interna.
pub const ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("ArtApp-Windows-x64-update.tar.gz")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("ArtApp-Linux-x64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("ArtApp-macOS-AppleSilicon-update.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("ArtApp-macOS-Intel-update.tar.gz")
} else {
    None
};

const LATEST: &str = "https://api.github.com/repos/rafanunesran/ArtApp/releases/latest";
/// Pasta temporária, ao lado do programa (mesmo disco, para dar para renomear).
const STAGING: &str = ".artapp-atualizacao";

static DONE: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// O programa novo, já no lugar, para abrir quando a janela fechar.
static RELAUNCH: Mutex<Option<PathBuf>> = Mutex::new(None);

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent("ArtApp-updater")
        .build()
        .into()
}

pub fn installed_build() -> u64 {
    crate::hotswap::compiled_build().unwrap_or(0)
}

pub fn latest_release_json() -> Result<String, String> {
    agent(Duration::from_secs(20))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

pub fn download(url: &str, dest: &Path) -> Result<(), String> {
    DONE.store(0, Ordering::Relaxed);
    TOTAL.store(0, Ordering::Relaxed);
    CANCEL.store(false, Ordering::Relaxed);
    let mut resp = agent(Duration::from_secs(30 * 60))
        .get(url)
        .call()
        .map_err(|e| e.to_string())?;
    let total = resp.body().content_length().unwrap_or(0);
    TOTAL.store(total, Ordering::Relaxed);
    let part = dest.with_extension("part");
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut body = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if CANCEL.load(Ordering::Relaxed) {
            drop(out);
            let _ = std::fs::remove_file(&part);
            return Err("cancelado".into());
        }
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        DONE.fetch_add(n as u64, Ordering::Relaxed);
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    if total > 0 && DONE.load(Ordering::Relaxed) != total {
        let _ = std::fs::remove_file(&part);
        return Err("o download veio incompleto".into());
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

pub fn progress() -> (u64, Option<u64>) {
    let t = TOTAL.load(Ordering::Relaxed);
    (DONE.load(Ordering::Relaxed), (t > 0).then_some(t))
}

pub fn cancel() {
    CANCEL.store(true, Ordering::Relaxed);
}

/// No computador não há permissão a pedir: se a pasta do programa não aceitar escrita, a troca
/// falha com uma mensagem.
pub fn can_install() -> bool {
    true
}

pub fn open_install_settings() -> Result<(), String> {
    Err("não se aplica no computador".into())
}

/// O que é trocado: o `.exe`/binário, ou o `ArtApp.app` inteiro no macOS.
#[derive(Debug, Clone, PartialEq)]
struct Target {
    /// O arquivo ou pasta em uso que vai ser substituído.
    current: PathBuf,
    /// Onde está o substituto dentro do pacote aberto.
    in_package: PathBuf,
}

/// Acha o que trocar a partir do caminho do programa em uso.
fn target_for(exe: &Path) -> Result<Target, String> {
    if cfg!(target_os = "macos")
        && let Some(bundle) = exe.ancestors().nth(3)
        && bundle.extension().is_some_and(|e| e == "app")
    {
        return Ok(Target {
            current: bundle.to_path_buf(),
            in_package: PathBuf::from("ArtApp.app"),
        });
    }
    let in_package = if cfg!(windows) {
        "ArtApp/ArtApp.exe"
    } else if cfg!(target_os = "macos") {
        "ArtApp.app/Contents/MacOS/artapp"
    } else {
        "ArtApp/artapp"
    };
    if exe.file_name().is_none() {
        return Err("não achei o programa em uso".into());
    }
    Ok(Target {
        current: exe.to_path_buf(),
        in_package: PathBuf::from(in_package),
    })
}

fn old_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".old");
    PathBuf::from(s)
}

fn remove_any(p: &Path) {
    if p.is_dir() {
        let _ = std::fs::remove_dir_all(p);
    } else {
        let _ = std::fs::remove_file(p);
    }
}

fn current_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}

/// Abre o pacote baixado e põe o programa novo no lugar do atual. O programa novo só é aberto
/// quando a janela fechar ([`relaunch_pending`]), depois de o desenho ser gravado.
pub fn install(package: &Path) -> Result<(), String> {
    let exe = current_exe()?;
    let target = target_for(&exe)?;
    swap(package, &target).map_err(|e| {
        let dir = target
            .current
            .parent()
            .map_or_else(String::new, |d| d.display().to_string());
        format!(
            "{e}. Se o ArtApp está numa pasta protegida ({dir}), {}",
            if cfg!(windows) {
                "instale pelo ArtApp-Setup.exe do site (ele instala numa pasta sua, que a \
                 atualização consegue trocar) ou mova a pasta do ArtApp para outro lugar."
            } else {
                "mova a pasta dele para outro lugar (ex.: Documentos) ou baixe a versão nova no \
                 site."
            }
        )
    })?;
    let _ = std::fs::remove_file(package);
    if let Ok(mut r) = RELAUNCH.lock() {
        *r = Some(target.current);
    }
    Ok(())
}

fn swap(package: &Path, target: &Target) -> Result<(), String> {
    let dir = target
        .current
        .parent()
        .ok_or("o programa não está numa pasta")?;
    let staging = dir.join(STAGING);
    remove_any(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("sem permissão para escrever: {e}"))?;
    let result = (|| {
        unpack(package, &staging)?;
        let new = staging.join(&target.in_package);
        if !new.exists() {
            return Err(format!("o pacote não tem {}", target.in_package.display()));
        }
        #[cfg(unix)]
        if new.is_file() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        let old = old_path(&target.current);
        remove_any(&old);
        std::fs::rename(&target.current, &old)
            .map_err(|e| format!("não deu para trocar o programa: {e}"))?;
        if let Err(e) = std::fs::rename(&new, &target.current) {
            // Volta o antigo para não deixar o ArtApp sem programa.
            let _ = std::fs::rename(&old, &target.current);
            return Err(format!("não deu para trocar o programa: {e}"));
        }
        // No Windows o .exe aberto não pode ser apagado: fica para a próxima abertura.
        if !cfg!(windows) {
            remove_any(&old);
        }
        Ok(())
    })();
    remove_any(&staging);
    result
}

/// Abre um `.tar.gz` em `dest` (o `tar` recusa caminhos que saiam da pasta).
fn unpack(package: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(package).map_err(|e| e.to_string())?;
    let gz = flate2::read::GzDecoder::new(std::io::BufReader::new(f));
    let mut ar = tar::Archive::new(gz);
    ar.set_preserve_permissions(true);
    ar.unpack(dest)
        .map_err(|e| format!("o pacote baixado está com defeito: {e}"))
}

pub fn install_state() -> InstallState {
    InstallState::Idle
}

/// Usado só pela atualização rápida do Android.
pub fn restart() -> Result<(), String> {
    Err("não se aplica no computador".into())
}

/// Depois de uma atualização: abre o programa novo. Chamado quando a janela fecha.
pub fn relaunch_pending() {
    let Some(path) = RELAUNCH.lock().ok().and_then(|mut r| r.take()) else {
        return;
    };
    let spawned = if cfg!(target_os = "macos") && path.extension().is_some_and(|e| e == "app") {
        // `-n`: abre outra instância mesmo com esta ainda fechando.
        std::process::Command::new("open")
            .arg("-n")
            .arg(&path)
            .spawn()
    } else {
        std::process::Command::new(&path).spawn()
    };
    if let Err(e) = spawned {
        log::error!("não deu para reabrir o ArtApp: {e}");
    }
}

/// Ao abrir: apaga o programa antigo e restos de uma troca interrompida.
pub fn cleanup() {
    let Ok(exe) = current_exe() else {
        return;
    };
    let Ok(target) = target_for(&exe) else {
        return;
    };
    remove_any(&old_path(&target.current));
    if let Some(dir) = target.current.parent() {
        remove_any(&dir.join(STAGING));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn tar_gz(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = dir.join("pkg.tar.gz");
        let f = std::fs::File::create(&path).unwrap();
        let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
        let mut b = tar::Builder::new(gz);
        for (name, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap();
        path
    }

    #[test]
    fn swaps_program_and_keeps_old_on_failure() {
        let dir = std::env::temp_dir().join(format!("artapp-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("inst")).unwrap();
        let exe = dir.join("inst").join("artapp");
        std::fs::write(&exe, b"velho").unwrap();
        let target = Target {
            current: exe.clone(),
            in_package: PathBuf::from("ArtApp/artapp"),
        };

        // Pacote sem o programa: nada muda.
        let bad = tar_gz(&dir, &[("ArtApp/outro", b"x")]);
        assert!(swap(&bad, &target).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"velho");

        let good = tar_gz(&dir, &[("ArtApp/artapp", b"novo")]);
        swap(&good, &target).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"novo");
        assert!(!dir.join("inst").join(STAGING).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_what_to_replace() {
        let t = target_for(Path::new("/opt/ArtApp/artapp")).unwrap();
        assert_eq!(t.current, Path::new("/opt/ArtApp/artapp"));
        if cfg!(target_os = "macos") {
            let t =
                target_for(Path::new("/Applications/ArtApp.app/Contents/MacOS/artapp")).unwrap();
            assert_eq!(t.current, Path::new("/Applications/ArtApp.app"));
        }
    }
}
