//! Leitura de arquivos escolhidos pelo usuário que também funciona em discos
//! virtuais e pastas de nuvem (Google Drive para computador, OneDrive com
//! "arquivos sob demanda", unidades de rede, Dokan/WinFsp…).
//!
//! No Windows, `std::fs::read` lê com `NtReadFile` sem posição explícita; alguns
//! desses sistemas de arquivos recusam essa chamada com
//! `STATUS_INVALID_DEVICE_REQUEST`, que chega ao app como "Função incorreta.
//! (os error 1)". Por isso, se a leitura normal falhar, tentamos de novo:
//! 1. lendo em blocos com a posição sempre informada (`seek_read`/`read_at`);
//! 2. pedindo ao sistema uma cópia do arquivo para a pasta temporária
//!    (`CopyFileEx` no Windows, que também baixa arquivos que só estão na
//!    nuvem) e lendo a cópia.
//!
//! Se tudo falhar, devolvemos o erro da primeira tentativa.

use std::io;
use std::path::Path;

/// Lê o arquivo inteiro na memória (como `std::fs::read`), com alternativas
/// para discos virtuais e de nuvem.
pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    match std::fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(first) => {
            // Arquivo inexistente ou sem permissão: não adianta insistir.
            if matches!(
                first.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) || path.is_dir()
            {
                return Err(first);
            }
            if let Ok(bytes) = read_positioned(path) {
                return Ok(bytes);
            }
            if let Ok(bytes) = read_via_copy(path) {
                return Ok(bytes);
            }
            Err(first)
        }
    }
}

/// Lê o arquivo como texto UTF-8 (como `std::fs::read_to_string`).
pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    let bytes = read(path)?;
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Lê em blocos sempre informando a posição ao sistema.
fn read_positioned(path: &Path) -> io::Result<Vec<u8>> {
    let file = std::fs::File::open(path)?;
    let hint = file.metadata().map(|m| m.len() as usize).unwrap_or(0);
    let mut out = Vec::with_capacity(hint);
    let mut buf = vec![0u8; 1 << 20];
    let mut pos: u64 = 0;
    loop {
        let n = read_at(&file, &mut buf, pos)?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        pos += n as u64;
    }
    Ok(out)
}

#[cfg(windows)]
fn read_at(file: &std::fs::File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    match file.seek_read(buf, pos) {
        // Fim do arquivo no Windows pode vir como ERROR_HANDLE_EOF (38).
        Err(e) if e.raw_os_error() == Some(38) => Ok(0),
        r => r,
    }
}

#[cfg(unix)]
fn read_at(file: &std::fs::File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.read_at(buf, pos)
}

#[cfg(not(any(windows, unix)))]
fn read_at(file: &std::fs::File, buf: &mut [u8], pos: u64) -> io::Result<usize> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = file;
    f.seek(SeekFrom::Start(pos))?;
    f.read(buf)
}

/// Pede ao sistema uma cópia do arquivo na pasta temporária e lê a cópia.
fn read_via_copy(path: &Path) -> io::Result<Vec<u8>> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let tmp = std::env::temp_dir().join(format!(
        "artapp-leitura-{}-{}{ext}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let res = std::fs::copy(path, &tmp).and_then(|_| std::fs::read(&tmp));
    let _ = std::fs::remove_file(&tmp);
    res
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #[test]
    fn reads_like_std() {
        let dir = std::env::temp_dir().join(format!("artapp-fsx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.bin");
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&p, &data).unwrap();
        assert_eq!(super::read(&p).unwrap(), data);
        assert_eq!(super::read_positioned(&p).unwrap(), data);
        assert_eq!(super::read_via_copy(&p).unwrap(), data);
        assert!(super::read(dir.join("nao-existe")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
