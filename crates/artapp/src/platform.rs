//! O que muda entre Android e desktop: onde salvar arquivos e o tamanho dos controles.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Pastas candidatas para salvar, em ordem de preferência.
static SAVE_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
/// Pasta privada do app (pincéis do usuário, ajustes).
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
/// Pastas candidatas para os projetos (.artapp), em ordem de preferência.
static PROJECT_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
/// A raiz do armazenamento compartilhado no Android.
#[cfg(target_os = "android")]
const SHARED: &str = "/storage/emulated/0";

/// `true` no Android: a interface usa controles maiores para o dedo.
pub const TOUCH_FIRST: bool = cfg!(target_os = "android");

#[cfg(target_os = "android")]
pub fn init_android(app: &winit::platform::android::activity::AndroidApp) {
    // A partir do Android 11 o app pode criar imagens em Pictures/ sem pedir permissão, e a galeria
    // as encontra. Se não der, fica na pasta do app (Android/data/<pacote>/files).
    let mut dirs = vec![PathBuf::from("/storage/emulated/0/Pictures/ArtApp")];
    dirs.extend(app.external_data_path());
    dirs.extend(app.internal_data_path());
    if let Some(d) = app.internal_data_path() {
        let _ = DATA_DIR.set(d);
    }
    let _ = SAVE_DIRS.set(dirs);
    // Projetos em Documentos/ArtApp (o app pode criar arquivos ali sem permissão e eles ficam
    // visíveis no gerenciador de arquivos e sobrevivem a desinstalar). Se não der, na pasta do app.
    let mut projects = vec![PathBuf::from(SHARED).join("Documents").join("ArtApp")];
    projects.extend(app.external_data_path().map(|d| d.join("projetos")));
    projects.extend(app.internal_data_path().map(|d| d.join("projetos")));
    let _ = PROJECT_DIRS.set(projects);
    android_files::init(app);
}

/// A pasta do usuário (`HOME`; no Windows, `USERPROFILE`).
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Onde ficam os dados do app: no Windows `%APPDATA%\ArtApp`, nos outros desktops
/// `~/.config/artapp`.
pub fn data_dir() -> PathBuf {
    if let Some(d) = DATA_DIR.get() {
        return d.clone();
    }
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|_| cfg!(windows)) {
        return PathBuf::from(appdata).join("ArtApp");
    }
    home().unwrap_or_default().join(".config").join("artapp")
}

fn save_dirs() -> Vec<PathBuf> {
    if let Some(d) = SAVE_DIRS.get() {
        return d.clone();
    }
    let mut dirs = Vec::new();
    if let Some(home) = home() {
        dirs.push(home.join("Pictures").join("ArtApp"));
        dirs.push(home);
    }
    dirs.extend(std::env::current_dir().ok());
    dirs
}

/// Salva `bytes` como `artapp-<hora>.<ext>` na primeira pasta que aceitar. Devolve o caminho.
pub fn save_file(ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let mut last_err = String::from("nenhuma pasta disponível");
    for dir in save_dirs() {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            last_err = format!("{}: {e}", dir.display());
            continue;
        }
        let path = dir.join(format!("artapp-{stamp}.{ext}"));
        match std::fs::write(&path, bytes) {
            Ok(()) => return Ok(path),
            Err(e) => last_err = format!("{}: {e}", path.display()),
        }
    }
    Err(last_err)
}

/// Onde os projetos ficam: a primeira pasta candidata que dá para criar.
pub fn projects_dir() -> PathBuf {
    let dirs = PROJECT_DIRS.get().cloned().unwrap_or_else(|| {
        let mut d = Vec::new();
        if let Some(home) = home() {
            d.push(home.join("Documents").join("ArtApp"));
        }
        d.push(data_dir().join("projetos"));
        d
    });
    for d in &dirs {
        if std::fs::create_dir_all(d).is_ok() {
            return d.clone();
        }
    }
    dirs.into_iter().next().unwrap_or_default()
}

/// Atalhos do navegador de arquivos (nome, pasta).
pub fn browse_roots() -> Vec<(&'static str, PathBuf)> {
    let mut roots = vec![("Projetos", projects_dir())];
    #[cfg(target_os = "android")]
    let base = Some(PathBuf::from(SHARED));
    #[cfg(not(target_os = "android"))]
    let base = home();
    if let Some(b) = base {
        let download = if cfg!(target_os = "android") {
            "Download"
        } else {
            "Downloads"
        };
        roots.push(("Downloads", b.join(download)));
        roots.push(("Documentos", b.join("Documents")));
        roots.push(("Imagens", b.join("Pictures")));
        roots.push((
            if cfg!(target_os = "android") {
                "Armazenamento interno"
            } else {
                "Pasta pessoal"
            },
            b,
        ));
    }
    roots
}

/// Que lugar é (para o ícone no navegador de arquivos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// Disco (C:, D:…) ou cartão de memória.
    Drive,
    /// Pasta de nuvem sincronizada (Google Drive para computador, OneDrive, Dropbox…).
    Cloud,
}

/// Mais lugares além de [`browse_roots`]: discos e cartões SD, e pastas de nuvem
/// sincronizadas que existirem neste computador.
pub fn extra_places() -> Vec<(String, PlaceKind, PathBuf)> {
    let mut out: Vec<(String, PlaceKind, PathBuf)> = Vec::new();
    #[cfg(target_os = "android")]
    {
        // Cartões SD e pendrives aparecem em /storage/XXXX-XXXX.
        if let Ok(rd) = std::fs::read_dir("/storage") {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if matches!(name.as_str(), "emulated" | "self") || !e.path().is_dir() {
                    continue;
                }
                out.push(("Cartão SD".into(), PlaceKind::Drive, e.path()));
            }
        }
    }
    #[cfg(windows)]
    {
        for letter in b'C'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if !root.is_dir() {
                continue;
            }
            // Google Drive para computador (modo "transmitir") monta um disco virtual (G:)
            // com "Meu Drive", "Drives compartilhados" e "Outros computadores" dentro: o
            // atalho abre a raiz para mostrar os três.
            if MY_DRIVE.iter().any(|m| root.join(m).is_dir()) {
                out.push(("Google Drive".into(), PlaceKind::Cloud, root));
            } else {
                out.push((format!("Disco {}:", letter as char), PlaceKind::Drive, root));
            }
        }
        for var in ["OneDrive", "OneDriveConsumer"] {
            if let Some(d) = std::env::var_os(var).map(PathBuf::from)
                && d.is_dir()
                && !out.iter().any(|o| o.2 == d)
            {
                out.push(("OneDrive".into(), PlaceKind::Cloud, d));
            }
        }
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        out.push(("Computador".into(), PlaceKind::Drive, PathBuf::from("/")));
        if let Some(h) = home() {
            // macOS: ~/Library/CloudStorage/GoogleDrive-conta/Meu Drive, OneDrive-…, Dropbox.
            if let Ok(rd) = std::fs::read_dir(h.join("Library").join("CloudStorage")) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let p = e.path();
                    if name.starts_with("GoogleDrive") {
                        let my = MY_DRIVE
                            .iter()
                            .map(|m| p.join(m))
                            .find(|d| d.is_dir())
                            .unwrap_or(p);
                        out.push(("Google Drive".into(), PlaceKind::Cloud, my));
                    } else if name.starts_with("OneDrive") {
                        out.push(("OneDrive".into(), PlaceKind::Cloud, p));
                    } else if name.starts_with("Dropbox") {
                        out.push(("Dropbox".into(), PlaceKind::Cloud, p));
                    }
                }
            }
            for (label, dir) in [("Dropbox", "Dropbox"), ("OneDrive", "OneDrive")] {
                let d = h.join(dir);
                if d.is_dir() && !out.iter().any(|o| o.0 == label) {
                    out.push((label.into(), PlaceKind::Cloud, d));
                }
            }
        }
    }
    // Google Drive no modo "espelhar" (e apps antigos/não oficiais): uma pasta comum na
    // pasta pessoal ("Meu Drive", "Google Drive"…).
    #[cfg(not(target_os = "android"))]
    if let Some(h) = home() {
        let names = MY_DRIVE
            .iter()
            .copied()
            .chain(["Google Drive", "GoogleDrive"]);
        for name in names {
            let d = h.join(name);
            if d.is_dir() && !out.iter().any(|o| o.2 == d) {
                let label = if out.iter().any(|o| o.0.starts_with("Google Drive")) {
                    format!("Google Drive ({name})")
                } else {
                    "Google Drive".to_string()
                };
                out.push((label, PlaceKind::Cloud, d));
            }
        }
    }
    out
}

/// Nome da pasta "Meu Drive" do Google Drive para computador nos idiomas mais comuns.
#[cfg(not(target_os = "android"))]
const MY_DRIVE: [&str; 6] = [
    "Meu Drive",
    "My Drive",
    "Mi unidad",
    "Mon Drive",
    "Il mio Drive",
    "Meine Ablage",
];

/// O app pode ler arquivos de outros apps (ex.: um PSD baixado)? No desktop, sempre.
pub fn can_read_shared_files() -> bool {
    #[cfg(target_os = "android")]
    {
        android_files::has_all_files_access()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// Abre o pedido de acesso aos arquivos do aparelho (Android). Devolve o erro, se houver.
pub fn request_file_access() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android_files::request_all_files_access()
    }
    #[cfg(not(target_os = "android"))]
    {
        Ok(())
    }
}

/// Grava `bytes` em `path` sem deixar um arquivo pela metade se faltar espaço ou o app fechar:
/// escreve ao lado e troca no fim.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

/// Chamadas ao Java (JNI) para a permissão de acesso a todos os arquivos.
#[cfg(target_os = "android")]
mod android_files {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use jni::objects::{JObject, JValue};
    use jni::{jni_sig, jni_str};

    /// A Activity (jobject global que a android-activity mantém viva enquanto o app roda).
    static ACTIVITY: AtomicUsize = AtomicUsize::new(0);

    pub fn init(app: &winit::platform::android::activity::AndroidApp) {
        ACTIVITY.store(app.activity_as_ptr() as usize, Ordering::Relaxed);
    }

    /// Roda `f` com o JNI e a Activity.
    ///
    /// A thread se solta da máquina Java assim que `f` volta (se já estava presa, continua). Muitas
    /// chamadas vêm de threads de trabalho que terminam logo depois; deixar para soltar no fim da
    /// thread depende do destrutor de thread-local, que na biblioteca carregada pela atualização
    /// rápida pode não rodar, e o Android derruba o app inteiro quando uma thread presa ao Java
    /// termina.
    #[allow(unsafe_code)]
    pub(super) fn with_activity<T>(
        f: impl FnOnce(&mut jni::Env, &JObject) -> jni::errors::Result<T>,
    ) -> Result<T, String> {
        let ctx = ndk_context::android_context();
        let activity = ACTIVITY.load(Ordering::Relaxed);
        if ctx.vm().is_null() || activity == 0 {
            return Err("JNI indisponível".into());
        }
        // SAFETY: o ponteiro do JavaVM vem da android-activity (via ndk-context) e vale enquanto
        // o processo existir.
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) };
        let call = |env: &mut jni::Env| -> jni::errors::Result<T> {
            // SAFETY: a Activity é uma referência global válida enquanto o app roda; o JObject
            // não a apaga ao sair de escopo.
            let act = unsafe { JObject::from_raw(env, activity as jni::sys::jobject) };
            let r = f(env, &act);
            // Uma exceção Java pendente derrubaria a próxima chamada JNI.
            if env.exception_check() {
                env.exception_describe();
                env.exception_clear();
            }
            r
        };
        vm.attach_current_thread_for_scope(call)
            .map_err(|e| e.to_string())
    }

    fn sdk_int(env: &mut jni::Env) -> jni::errors::Result<i32> {
        env.get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!(jint),
        )?
        .i()
    }

    pub fn has_all_files_access() -> bool {
        with_activity(|env, act| {
            if sdk_int(env)? >= 30 {
                env.call_static_method(
                    jni_str!("android/os/Environment"),
                    jni_str!("isExternalStorageManager"),
                    jni_sig!(() -> jboolean),
                    &[],
                )?
                .z()
            } else {
                let perm = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
                let r = env
                    .call_method(
                        act,
                        jni_str!("checkSelfPermission"),
                        jni_sig!((perm: java.lang.String) -> jint),
                        &[JValue::Object(&perm)],
                    )?
                    .i()?;
                Ok(r == 0)
            }
        })
        .unwrap_or(false)
    }

    pub fn request_all_files_access() -> Result<(), String> {
        with_activity(|env, act| {
            if sdk_int(env)? >= 30 {
                // Configurações › Acesso a todos os arquivos, já na página do ArtApp.
                let pkg = env
                    .call_method(
                        act,
                        jni_str!("getPackageName"),
                        jni_sig!(() -> java.lang.String),
                        &[],
                    )?
                    .l()?;
                let pkg = jni::objects::JString::cast_local(env, pkg)?;
                let pkg = pkg.try_to_string(env)?;
                let uri_text = env.new_string(format!("package:{pkg}"))?;
                let uri = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("parse"),
                        jni_sig!((s: java.lang.String) -> android.net.Uri),
                        &[JValue::Object(&uri_text)],
                    )?
                    .l()?;
                let action =
                    env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
                let intent = env.new_object(
                    jni_str!("android/content/Intent"),
                    jni_sig!((action: java.lang.String, uri: android.net.Uri) -> void),
                    &[JValue::Object(&action), JValue::Object(&uri)],
                )?;
                env.call_method(
                    act,
                    jni_str!("startActivity"),
                    jni_sig!((intent: android.content.Intent) -> void),
                    &[JValue::Object(&intent)],
                )?;
            } else {
                let perm = env.new_string("android.permission.READ_EXTERNAL_STORAGE")?;
                let arr = env.new_object_array(1, jni_str!("java/lang/String"), &perm)?;
                env.call_method(
                    act,
                    jni_str!("requestPermissions"),
                    jni_sig!((perms: java.lang.String[], code: jint) -> void),
                    &[JValue::Object(&arr), JValue::Int(1)],
                )?;
            }
            Ok(())
        })
    }
}

/// Atualizar o app pelo próprio app (Android): as chamadas ao `Updater.java` do APK. No desktop
/// nada disso existe e `SUPPORTED` é `false`.
pub mod update {
    pub const SUPPORTED: bool = cfg!(target_os = "android");

    /// Em que pé está a instalação pedida com [`install`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum InstallState {
        /// Nada pedido (ou o sistema já trocou a versão).
        Idle,
        /// O Android está instalando.
        Waiting,
        /// O diálogo "Atualizar" do Android está aberto.
        Confirming,
        Failed(String),
        /// A pessoa tocou em Cancelar no diálogo do Android.
        Cancelled,
    }

    #[cfg(target_os = "android")]
    pub use super::android_update::*;

    #[cfg(not(target_os = "android"))]
    mod desktop {
        use std::path::Path;

        use super::*;

        const NO: &str = "só no Android";

        pub fn installed_build() -> u64 {
            0
        }
        pub fn latest_release_json() -> Result<String, String> {
            Err(NO.into())
        }
        pub fn download(_url: &str, _dest: &Path) -> Result<(), String> {
            Err(NO.into())
        }
        pub fn progress() -> (u64, Option<u64>) {
            (0, None)
        }
        pub fn cancel() {}
        pub fn can_install() -> bool {
            false
        }
        pub fn open_install_settings() -> Result<(), String> {
            Err(NO.into())
        }
        pub fn install(_apk: &Path) -> Result<(), String> {
            Err(NO.into())
        }
        pub fn install_state() -> InstallState {
            InstallState::Idle
        }
        pub fn restart() -> Result<(), String> {
            Err(NO.into())
        }
    }
    #[cfg(not(target_os = "android"))]
    pub use desktop::*;
}

/// JNI para `io.github.rafanunesran.artapp.Updater` (android/app/src/main/java).
#[cfg(target_os = "android")]
mod android_update {
    use std::path::Path;

    use jni::objects::{JClass, JClassLoader, JObject, JString, JValue};
    use jni::refs::LoaderContext;
    use jni::{jni_sig, jni_str};

    use super::android_files::with_activity;
    use super::update::InstallState;

    /// A classe `Updater`. Threads nativas não acham as classes do app por `FindClass`: carrega
    /// pelo ClassLoader do app.
    fn updater<'l>(env: &mut jni::Env<'l>, act: &JObject) -> jni::errors::Result<JClass<'l>> {
        let loader = env
            .call_method(
                act,
                jni_str!("getClassLoader"),
                jni_sig!(() -> java.lang.ClassLoader),
                &[],
            )?
            .l()?;
        let loader = env.cast_local::<JClassLoader>(loader)?;
        LoaderContext::Loader(&loader).load_class(
            env,
            jni_str!("io.github.rafanunesran.artapp.Updater"),
            true,
        )
    }

    /// Texto de uma `String` Java (`None` se for `null`).
    fn opt_string(env: &mut jni::Env, obj: JObject) -> jni::errors::Result<Option<String>> {
        if obj.is_null() {
            return Ok(None);
        }
        let s = JString::cast_local(env, obj)?;
        Ok(Some(s.try_to_string(env)?))
    }

    /// Erro devolvido como `String` (`null` = deu certo).
    fn result(r: Result<Option<String>, String>) -> Result<(), String> {
        match r? {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }

    pub fn installed_build() -> u64 {
        with_activity(|env, act| {
            let cls = updater(env, act)?;
            env.call_static_method(
                &cls,
                jni_str!("installedVersion"),
                jni_sig!((c: android.content.Context) -> jlong),
                &[JValue::Object(act)],
            )?
            .j()
        })
        .map(|v| v.max(0) as u64)
        .unwrap_or(0)
    }

    pub fn latest_release_json() -> Result<String, String> {
        let body = with_activity(|env, act| {
            let cls = updater(env, act)?;
            let s = env
                .call_static_method(
                    &cls,
                    jni_str!("latestRelease"),
                    jni_sig!(() -> java.lang.String),
                    &[],
                )?
                .l()?;
            opt_string(env, s)
        })?
        .unwrap_or_default();
        match body.strip_prefix('!') {
            Some(e) => Err(e.to_string()),
            None => Ok(body),
        }
    }

    pub fn download(url: &str, dest: &Path) -> Result<(), String> {
        result(with_activity(|env, act| {
            let cls = updater(env, act)?;
            let url = env.new_string(url)?;
            let dest = env.new_string(dest.to_string_lossy())?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("download"),
                    jni_sig!((url: java.lang.String, dest: java.lang.String) -> java.lang.String),
                    &[JValue::Object(&url), JValue::Object(&dest)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn progress() -> (u64, Option<u64>) {
        with_activity(|env, act| {
            let cls = updater(env, act)?;
            let done = env
                .call_static_method(&cls, jni_str!("downloaded"), jni_sig!(() -> jlong), &[])?
                .j()?;
            let total = env
                .call_static_method(&cls, jni_str!("total"), jni_sig!(() -> jlong), &[])?
                .j()?;
            Ok((done.max(0) as u64, (total > 0).then_some(total as u64)))
        })
        .unwrap_or((0, None))
    }

    pub fn cancel() {
        let _ = with_activity(|env, act| {
            let cls = updater(env, act)?;
            env.call_static_method(&cls, jni_str!("cancel"), jni_sig!(() -> void), &[])?;
            Ok(())
        });
    }

    pub fn can_install() -> bool {
        with_activity(|env, act| {
            let cls = updater(env, act)?;
            env.call_static_method(
                &cls,
                jni_str!("canInstall"),
                jni_sig!((c: android.content.Context) -> jboolean),
                &[JValue::Object(act)],
            )?
            .z()
        })
        .unwrap_or(false)
    }

    pub fn open_install_settings() -> Result<(), String> {
        with_activity(|env, act| {
            let cls = updater(env, act)?;
            env.call_static_method(
                &cls,
                jni_str!("openInstallSettings"),
                jni_sig!((c: android.content.Context) -> void),
                &[JValue::Object(act)],
            )?;
            Ok(())
        })
    }

    pub fn install(apk: &Path) -> Result<(), String> {
        result(with_activity(|env, act| {
            let cls = updater(env, act)?;
            let apk = env.new_string(apk.to_string_lossy())?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("install"),
                    jni_sig!((c: android.content.Context, apk: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&apk)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    /// Reabre o app num processo novo (`Restart.java`), para a atualização rápida entrar. Se
    /// der certo, não volta: o processo acaba.
    pub fn restart() -> Result<(), String> {
        result(with_activity(|env, act| {
            let loader = env
                .call_method(
                    act,
                    jni_str!("getClassLoader"),
                    jni_sig!(() -> java.lang.ClassLoader),
                    &[],
                )?
                .l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let cls = LoaderContext::Loader(&loader).load_class(
                env,
                jni_str!("io.github.rafanunesran.artapp.Restart"),
                true,
            )?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("restart"),
                    jni_sig!((a: android.app.Activity) -> java.lang.String),
                    &[JValue::Object(act)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn install_state() -> InstallState {
        with_activity(|env, act| {
            let cls = updater(env, act)?;
            let state = env
                .call_static_method(&cls, jni_str!("installState"), jni_sig!(() -> jint), &[])?
                .i()?;
            Ok(match state {
                1 => InstallState::Waiting,
                2 => InstallState::Confirming,
                3 => {
                    let m = env
                        .call_static_method(
                            &cls,
                            jni_str!("installMessage"),
                            jni_sig!(() -> java.lang.String),
                            &[],
                        )?
                        .l()?;
                    InstallState::Failed(opt_string(env, m)?.unwrap_or_default())
                }
                4 => InstallState::Cancelled,
                _ => InstallState::Idle,
            })
        })
        .unwrap_or(InstallState::Idle)
    }
}

/// Pasta de backup escolhida pelo seletor do Android (Storage Access Framework): serve para
/// qualquer provedor, inclusive o Google Drive, sem login no app. No desktop a pasta é um caminho
/// comum e nada disso é usado (`SUPPORTED` é `false`).
pub mod saf {
    pub const SUPPORTED: bool = cfg!(target_os = "android");

    /// Um arquivo da pasta: nome, tamanho em bytes e quando mudou (ms desde 1970).
    pub type Item = (String, u64, i64);

    #[cfg(target_os = "android")]
    pub use super::android_saf::*;

    #[cfg(not(target_os = "android"))]
    mod desktop {
        use std::path::Path;

        use super::Item;

        const NO: &str = "só no Android";

        pub fn pick_folder() -> Result<(), String> {
            Err(NO.into())
        }
        /// `None` = o seletor ainda está aberto; `Some(Ok(None))` = cancelado.
        pub fn pick_result() -> Option<Result<Option<String>, String>> {
            Some(Err(NO.into()))
        }
        pub fn folder_name(uri: &str) -> String {
            uri.to_string()
        }
        pub fn put(_uri: &str, _src: &Path, _name: &str) -> Result<(), String> {
            Err(NO.into())
        }
        pub fn list(_uri: &str) -> Result<Vec<Item>, String> {
            Err(NO.into())
        }
        pub fn get(_uri: &str, _name: &str, _dest: &Path) -> Result<(), String> {
            Err(NO.into())
        }
    }
    #[cfg(not(target_os = "android"))]
    pub use desktop::*;
}

/// JNI para `io.github.rafanunesran.artapp.Backup` (android/app/src/main/java).
#[cfg(target_os = "android")]
mod android_saf {
    use std::path::Path;

    use jni::objects::{JClass, JClassLoader, JObject, JString, JValue};
    use jni::refs::LoaderContext;
    use jni::{jni_sig, jni_str};

    use super::android_files::with_activity;
    use super::saf::Item;

    fn backup<'l>(env: &mut jni::Env<'l>, act: &JObject) -> jni::errors::Result<JClass<'l>> {
        let loader = env
            .call_method(
                act,
                jni_str!("getClassLoader"),
                jni_sig!(() -> java.lang.ClassLoader),
                &[],
            )?
            .l()?;
        let loader = env.cast_local::<JClassLoader>(loader)?;
        LoaderContext::Loader(&loader).load_class(
            env,
            jni_str!("io.github.rafanunesran.artapp.Backup"),
            true,
        )
    }

    fn opt_string(env: &mut jni::Env, obj: JObject) -> jni::errors::Result<Option<String>> {
        if obj.is_null() {
            return Ok(None);
        }
        let s = JString::cast_local(env, obj)?;
        Ok(Some(s.try_to_string(env)?))
    }

    fn result(r: Result<Option<String>, String>) -> Result<(), String> {
        match r? {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }

    pub fn pick_folder() -> Result<(), String> {
        result(with_activity(|env, act| {
            let cls = backup(env, act)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("pickFolder"),
                    jni_sig!((c: android.content.Context) -> java.lang.String),
                    &[JValue::Object(act)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn pick_result() -> Option<Result<Option<String>, String>> {
        let r = with_activity(|env, act| {
            let cls = backup(env, act)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("pickResult"),
                    jni_sig!(() -> java.lang.String),
                    &[],
                )?
                .l()?;
            opt_string(env, r)
        });
        match r {
            Err(e) => Some(Err(e)),
            Ok(None) => None,
            Ok(Some(s)) if s.is_empty() => Some(Ok(None)),
            Ok(Some(s)) => Some(match s.strip_prefix('!') {
                Some(e) => Err(e.to_string()),
                None => Ok(Some(s)),
            }),
        }
    }

    pub fn folder_name(uri: &str) -> String {
        with_activity(|env, act| {
            let cls = backup(env, act)?;
            let u = env.new_string(uri)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("folderName"),
                    jni_sig!((c: android.content.Context, uri: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&u)],
                )?
                .l()?;
            opt_string(env, r)
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| uri.to_string())
    }

    pub fn put(uri: &str, src: &Path, name: &str) -> Result<(), String> {
        result(with_activity(|env, act| {
            let cls = backup(env, act)?;
            let u = env.new_string(uri)?;
            let s = env.new_string(src.to_string_lossy())?;
            let n = env.new_string(name)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("put"),
                    jni_sig!((c: android.content.Context, uri: java.lang.String, src: java.lang.String, name: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&u), JValue::Object(&s), JValue::Object(&n)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn list(uri: &str) -> Result<Vec<Item>, String> {
        let text = with_activity(|env, act| {
            let cls = backup(env, act)?;
            let u = env.new_string(uri)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("list"),
                    jni_sig!((c: android.content.Context, uri: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&u)],
                )?
                .l()?;
            opt_string(env, r)
        })?
        .unwrap_or_default();
        if let Some(e) = text.strip_prefix('!') {
            return Err(e.to_string());
        }
        Ok(text
            .lines()
            .filter_map(|l| {
                let mut p = l.split('\t');
                let name = p.next()?.to_string();
                let size = p.next()?.parse().unwrap_or(0);
                let modified = p.next()?.parse().unwrap_or(0);
                Some((name, size, modified))
            })
            .collect())
    }

    pub fn get(uri: &str, name: &str, dest: &Path) -> Result<(), String> {
        result(with_activity(|env, act| {
            let cls = backup(env, act)?;
            let u = env.new_string(uri)?;
            let n = env.new_string(name)?;
            let d = env.new_string(dest.to_string_lossy())?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("get"),
                    jni_sig!((c: android.content.Context, uri: java.lang.String, name: java.lang.String, dest: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&u), JValue::Object(&n), JValue::Object(&d)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }
}

/// Seletor de arquivos do Android (Storage Access Framework) para exportar e importar: a pessoa
/// escolhe qualquer pasta ou provedor (aparelho, cartão SD, Google Drive, outras nuvens). No
/// desktop não existe (`SUPPORTED` é `false`) e o app segue gravando nas pastas de sempre.
pub mod docs {
    pub const SUPPORTED: bool = cfg!(target_os = "android");

    /// Resposta do seletor: `None` = ainda aberto (ou copiando); `Some(Ok(None))` = cancelado;
    /// `Some(Ok(Some(s)))` = ao exportar, o nome do arquivo criado; ao importar,
    /// "caminho local\tnome original".
    pub type Answer = Option<Result<Option<String>, String>>;

    #[cfg(target_os = "android")]
    pub use super::android_docs::*;

    #[cfg(not(target_os = "android"))]
    mod desktop {
        use std::path::Path;

        use super::Answer;

        const NO: &str = "só no Android";

        pub fn save(_src: &Path, _mime: &str, _name: &str) -> Result<(), String> {
            Err(NO.into())
        }
        pub fn open(_mimes: &[&str], _dest: &Path) -> Result<(), String> {
            Err(NO.into())
        }
        pub fn result() -> Answer {
            Some(Err(NO.into()))
        }
    }
    #[cfg(not(target_os = "android"))]
    pub use desktop::*;
}

/// JNI para `io.github.rafanunesran.artapp.DocPicker` (android/app/src/main/java).
#[cfg(target_os = "android")]
mod android_docs {
    use std::path::Path;

    use jni::objects::{JClass, JClassLoader, JObject, JString, JValue};
    use jni::refs::LoaderContext;
    use jni::{jni_sig, jni_str};

    use super::android_files::with_activity;
    use super::docs::Answer;

    fn picker<'l>(env: &mut jni::Env<'l>, act: &JObject) -> jni::errors::Result<JClass<'l>> {
        let loader = env
            .call_method(
                act,
                jni_str!("getClassLoader"),
                jni_sig!(() -> java.lang.ClassLoader),
                &[],
            )?
            .l()?;
        let loader = env.cast_local::<JClassLoader>(loader)?;
        LoaderContext::Loader(&loader).load_class(
            env,
            jni_str!("io.github.rafanunesran.artapp.DocPicker"),
            true,
        )
    }

    fn opt_string(env: &mut jni::Env, obj: JObject) -> jni::errors::Result<Option<String>> {
        if obj.is_null() {
            return Ok(None);
        }
        let s = JString::cast_local(env, obj)?;
        Ok(Some(s.try_to_string(env)?))
    }

    fn started(r: Result<Option<String>, String>) -> Result<(), String> {
        match r? {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }

    pub fn save(src: &Path, mime: &str, name: &str) -> Result<(), String> {
        started(with_activity(|env, act| {
            let cls = picker(env, act)?;
            let s = env.new_string(src.to_string_lossy())?;
            let m = env.new_string(mime)?;
            let n = env.new_string(name)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("save"),
                    jni_sig!((c: android.content.Context, src: java.lang.String, mime: java.lang.String, name: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&s), JValue::Object(&m), JValue::Object(&n)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn open(mimes: &[&str], dest: &Path) -> Result<(), String> {
        started(with_activity(|env, act| {
            let cls = picker(env, act)?;
            let m = env.new_string(mimes.join(","))?;
            let d = env.new_string(dest.to_string_lossy())?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("open"),
                    jni_sig!((c: android.content.Context, mimes: java.lang.String, dest: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&m), JValue::Object(&d)],
                )?
                .l()?;
            opt_string(env, r)
        }))
    }

    pub fn result() -> Answer {
        let r = with_activity(|env, act| {
            let cls = picker(env, act)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("result"),
                    jni_sig!(() -> java.lang.String),
                    &[],
                )?
                .l()?;
            opt_string(env, r)
        });
        match r {
            Err(e) => Some(Err(e)),
            Ok(None) => None,
            Ok(Some(s)) if s.is_empty() => Some(Ok(None)),
            Ok(Some(s)) => Some(match s.strip_prefix('!') {
                Some(e) => Err(e.to_string()),
                None => Ok(Some(s)),
            }),
        }
    }
}

/// O que se sabe da caneta que fez um toque.
#[derive(Debug, Clone, Copy, Default)]
pub struct PenInfo {
    /// O toque veio de uma caneta (não de um dedo).
    pub stylus: bool,
    /// O sistema marcou o toque como palma da mão.
    pub palm: bool,
    /// A ponta de borracha (ou a caneta virada).
    pub eraser: bool,
    /// O botão lateral apertado.
    pub button: bool,
}

/// A caneta do toque `id`. No Android vem da cópia corrigida do winit (`third_party/winit`); no
/// desktop a caneta chega como mouse e isto fica vazio.
pub fn pen_info(id: u64) -> PenInfo {
    #[cfg(target_os = "android")]
    if let Some(p) = winit::platform::android::stylus::pointer_info(id) {
        return PenInfo {
            stylus: p.stylus,
            palm: p.palm,
            eraser: p.eraser,
            button: p.button,
        };
    }
    let _ = id;
    PenInfo::default()
}

/// Compartilhar um arquivo pelo seletor do Android (`Share.java`). No desktop não existe: o
/// arquivo só fica salvo.
pub mod share {
    pub const SUPPORTED: bool = cfg!(target_os = "android");

    #[cfg(target_os = "android")]
    pub fn file(path: &std::path::Path, mime: &str, title: &str) -> Result<(), String> {
        use jni::objects::{JClassLoader, JString, JValue};
        use jni::refs::LoaderContext;
        use jni::{jni_sig, jni_str};

        let r = super::android_files::with_activity(|env, act| {
            let loader = env
                .call_method(
                    act,
                    jni_str!("getClassLoader"),
                    jni_sig!(() -> java.lang.ClassLoader),
                    &[],
                )?
                .l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let cls = LoaderContext::Loader(&loader).load_class(
                env,
                jni_str!("io.github.rafanunesran.artapp.Share"),
                true,
            )?;
            let path = env.new_string(path.to_string_lossy())?;
            let mime = env.new_string(mime)?;
            let title = env.new_string(title)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("share"),
                    jni_sig!((c: android.content.Context, p: java.lang.String, m: java.lang.String, t: java.lang.String) -> java.lang.String),
                    &[
                        JValue::Object(act),
                        JValue::Object(&path),
                        JValue::Object(&mime),
                        JValue::Object(&title),
                    ],
                )?
                .l()?;
            if r.is_null() {
                return Ok(None);
            }
            let s = JString::cast_local(env, r)?;
            Ok(Some(s.try_to_string(env)?))
        })?;
        match r {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn file(_path: &std::path::Path, _mime: &str, _title: &str) -> Result<(), String> {
        Err("só no Android".into())
    }
}

/// Abre um link no navegador (Android: `Share.openUrl`; desktop: o programa padrão do sistema).
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use jni::objects::{JClassLoader, JString, JValue};
        use jni::refs::LoaderContext;
        use jni::{jni_sig, jni_str};

        let r = android_files::with_activity(|env, act| {
            let loader = env
                .call_method(
                    act,
                    jni_str!("getClassLoader"),
                    jni_sig!(() -> java.lang.ClassLoader),
                    &[],
                )?
                .l()?;
            let loader = env.cast_local::<JClassLoader>(loader)?;
            let cls = LoaderContext::Loader(&loader).load_class(
                env,
                jni_str!("io.github.rafanunesran.artapp.Share"),
                true,
            )?;
            let url = env.new_string(url)?;
            let r = env
                .call_static_method(
                    &cls,
                    jni_str!("openUrl"),
                    jni_sig!((c: android.content.Context, u: java.lang.String) -> java.lang.String),
                    &[JValue::Object(act), JValue::Object(&url)],
                )?
                .l()?;
            if r.is_null() {
                return Ok(None);
            }
            let s = JString::cast_local(env, r)?;
            Ok(Some(s.try_to_string(env)?))
        })?;
        match r {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let mut cmd = if cfg!(target_os = "windows") {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", "start", ""]);
            c
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open")
        } else {
            std::process::Command::new("xdg-open")
        };
        cmd.arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Pasta onde o navegador põe os arquivos baixados.
pub fn downloads_dir() -> Option<PathBuf> {
    browse_roots()
        .into_iter()
        .find(|(label, _)| *label == "Downloads")
        .map(|(_, d)| d)
}
