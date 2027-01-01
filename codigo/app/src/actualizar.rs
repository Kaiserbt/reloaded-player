//! Actualización automática desde la última versión publicada en GitHub.
//!
//! `actualizacion.json` dice qué hay: el launcher de cada Windows y el contenido del juego
//! (mod, Fakemon, objetos y tienda). Nada se usa sin comprobar antes su tamaño y su SHA-256, solo se
//! aceptan versiones más altas y nunca se escribe en `data\partidas`.
//!
//! Si lo publicado trae parches para lo que tiene el jugador, se descargan solo esos (ver diferencias.rs y
//! PARCHES.md). Si alguno falta o no encaja, se descarga completo, como siempre.

use crate::config::data_dir;
use crate::{diferencias, modpack};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Repositorio público de donde salen las actualizaciones.
pub const REPO: &str = "Kaiserbt/reloaded-player";
pub const INFO_FILE: &str = "actualizacion.json";
pub const CONTENT_FILE: &str = "contenido.zip";
/// Lista de archivos que va dentro de contenido.zip.
pub const MANIFEST: &str = "manifiesto.json";
/// Solo lo que cambió del contenido desde las últimas versiones, y la lista de sus parches.
pub const CONTENT_PATCHES_FILE: &str = "parches_contenido.zip";
pub const PATCH_LIST: &str = "parches.json";
/// Formato de los parches que entiende este launcher. Con otro, se descarga completo.
pub const PATCH_FORMAT: u32 = 1;
/// Formato de contenido.zip que entiende este launcher. El 2 lleva el exe del mod con nombre fijo (MOD_FILE):
/// los launchers hasta la v1.19.2 no lo admiten, así que solo se actualizan ellos y el nuevo pone el mod al abrirse.
pub const CONTENT_FORMAT: u32 = 2;
/// Archivo de cada Windows: identificador y nombre en la descarga.
pub const PLATFORMS: [(&str, &str); 3] = [
    ("windows10-11", "ReloadedPlayer-Windows10-11.exe"),
    ("windows7-64", "ReloadedPlayer-Windows7-64bits.exe"),
    ("windows7-32", "ReloadedPlayer-Windows7-32bits.exe"),
];
/// El de este exe.
pub const PLATFORM: &str = if !cfg!(target_vendor = "win7") {
    "windows10-11"
} else if cfg!(target_pointer_width = "64") {
    "windows7-64"
} else {
    "windows7-32"
};

/// Ningún archivo publicado puede pesar más que esto.
const MAX_SIZE: u64 = 1 << 30;

// ---------- lo publicado ----------

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LauncherInfo {
    pub version: String,
    pub files: BTreeMap<String, FileInfo>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ContentInfo {
    pub format: u32,
    pub version: u32,
    pub file: FileInfo,
}

/// Parche del launcher desde una versión anterior.
#[derive(Clone, Serialize, Deserialize)]
pub struct LauncherPatch {
    /// Versión y huella del launcher sobre el que se aplica.
    pub from: String,
    pub base: String,
    pub file: FileInfo,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ContentPatches {
    /// Sirve a quien tenga este contenido o uno posterior.
    pub since: u32,
    pub file: FileInfo,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Patches {
    pub format: u32,
    /// Por Windows, como los launchers.
    #[serde(default)]
    pub launcher: BTreeMap<String, Vec<LauncherPatch>>,
    #[serde(default)]
    pub content: Option<ContentPatches>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Release {
    pub launcher: LauncherInfo,
    pub content: ContentInfo,
    #[serde(default)]
    pub notes: String,
    /// Los launchers hasta la v1.26.3 no lo miran.
    #[serde(default, deserialize_with = "known_patches")]
    pub patches: Patches,
}

/// Unos parches que no se entienden no estropean la actualización: es como si no hubiera.
fn known_patches<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Patches, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<Patches>(value).ok().filter(|p| p.format == PATCH_FORMAT).unwrap_or_default())
}

/// Un archivo del contenido que va como parche dentro de CONTENT_PATCHES_FILE.
#[derive(Clone, Serialize, Deserialize)]
pub struct PatchEntry {
    /// Ruta en el juego, y huella del archivo que tiene que haber ahí.
    pub path: String,
    pub base: String,
    /// Nombre dentro del zip.
    pub file: FileInfo,
}

pub fn launcher_patch_name(platform: &str, from: &str) -> String {
    format!("parche_launcher_{platform}_de_{from}.bin")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// Huellas que tuvo este archivo en contenidos anteriores: se puede reemplazar sin preguntar.
    #[serde(default)]
    pub old: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub version: u32,
    /// Exe del mod, uno de `files`.
    pub mod_exe: String,
    /// Versión del mod, para mostrarla: "10.24".
    #[serde(default)]
    pub mod_version: String,
    pub files: Vec<ManifestFile>,
}

/// "v1.19" o "1.18.4" como números, para comparar.
pub fn parse_version(text: &str) -> Option<Vec<u32>> {
    let mut v: Vec<u32> = text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    while v.last() == Some(&0) {
        v.pop();
    }
    Some(v)
}

pub(crate) fn good_file(f: &FileInfo, name: &str) -> bool {
    f.name == name && f.size > 0 && f.size <= MAX_SIZE && f.sha256.len() == 64 && f.sha256.bytes().all(|c| c.is_ascii_hexdigit())
}

/// Nombre de archivo simple, sin carpetas: se usa tal cual al guardar la descarga.
fn safe_name(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Lo que se le ofrece al jugador.
#[derive(Clone)]
pub struct Offer {
    /// Versión nueva del launcher y su archivo.
    pub launcher: Option<(String, FileInfo)>,
    /// Contenido nuevo y las carpetas de juego a las que les falta.
    pub content: Option<(ContentInfo, Vec<PathBuf>)>,
    /// Parches que se prueban antes de descargar cada cosa completa.
    pub launcher_patch: Option<LauncherPatch>,
    pub content_patches: Option<FileInfo>,
    pub notes: String,
}

impl Offer {
    /// Qué hay de más nuevo para este launcher y estas carpetas de juego. Nunca ofrece algo igual o anterior.
    pub fn new(release: &Release, own_version: &str, games: &[PathBuf], records: &Records) -> Option<Self> {
        let newer = parse_version(&release.launcher.version) > parse_version(own_version);
        let expected = PLATFORMS.iter().find(|p| p.0 == PLATFORM).unwrap().1;
        let launcher = release
            .launcher
            .files
            .get(PLATFORM)
            .filter(|f| newer && good_file(f, expected))
            .map(|f| (release.launcher.version.trim_start_matches('v').to_string(), f.clone()));
        let c = &release.content;
        let dirs: Vec<PathBuf> = games.iter().filter(|d| records.version(d) < c.version).cloned().collect();
        let content = (c.format == CONTENT_FORMAT && good_file(&c.file, CONTENT_FILE) && !dirs.is_empty()).then(|| (c.clone(), dirs));
        if launcher.is_none() && content.is_none() {
            return None
        }
        let own = parse_version(own_version);
        let launcher_patch = launcher.as_ref().and_then(|(_, full)| {
            let list = release.patches.launcher.get(PLATFORM)?;
            let fits = |p: &&LauncherPatch| own.is_some() && parse_version(&p.from) == own && good_file(&p.file, &launcher_patch_name(PLATFORM, &p.from)) && safe_name(&p.file.name);
            list.iter().find(fits).filter(|p| p.file.size < full.size).cloned()
        });
        let content_patches = content.as_ref().and_then(|(c, dirs)| {
            let p = release.patches.content.as_ref()?;
            let known = dirs.iter().all(|d| records.version(d) >= p.since);
            (known && good_file(&p.file, CONTENT_PATCHES_FILE) && p.file.size < c.file.size).then(|| p.file.clone())
        });
        Some(Self { launcher, content, launcher_patch, content_patches, notes: release.notes.chars().take(2000).collect() })
    }

    /// Lo que se va a descargar si los parches sirven.
    pub fn size(&self) -> u64 {
        let launcher = self.launcher.as_ref().map_or(0, |l| self.launcher_patch.as_ref().map_or(l.1.size, |p| p.file.size));
        let content = self.content.as_ref().map_or(0, |c| self.content_patches.as_ref().map_or(c.0.file.size, |p| p.size));
        launcher + content
    }
}

// ---------- red ----------

/// Dirección de la última versión publicada.
fn base_url() -> String {
    #[cfg(feature = "prueba_local")]
    if let Ok(url) = std::env::var("RELOADED_PLAYER_PRUEBA_URL") {
        return url
    }
    format!("https://github.com/{REPO}/releases/latest/download")
}

/// Solo HTTPS, también en las redirecciones, con las autoridades que van dentro del exe:
/// así funciona en un Windows 7 sin actualizar.
#[allow(deprecated)] // ring no lleva cifrado poscuántico, pero se compila en todos los Windows
pub(crate) fn agent(total: Option<Duration>) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    let secs = |n| Some(Duration::from_secs(n));
    ureq::Agent::config_builder()
        .https_only(!cfg!(feature = "prueba_local"))
        .tls_config(tls)
        .user_agent("ReloadedPlayer")
        .timeout_resolve(secs(6))
        .timeout_connect(secs(10))
        .timeout_recv_response(secs(20))
        .timeout_per_read(secs(30))
        .timeout_global(total)
        .build()
        .into()
}

/// Lee qué hay publicado. El error es para cuando el jugador lo pide a mano.
pub fn check() -> Result<Release, String> {
    let url = format!("{}/{}", base_url(), INFO_FILE);
    let response = match agent(Some(Duration::from_secs(15))).get(&url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Err("Todavía no hay ninguna versión publicada.".into()),
        Err(ureq::Error::StatusCode(n)) => return Err(format!("La página de descargas respondió con un error ({n}). Prueba más tarde.")),
        Err(_) => return Err("No se pudo conectar para buscar actualizaciones. Revisa tu conexión a internet.".into()),
    };
    let mut text = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(256 * 1024)
        .read_to_end(&mut text)
        .map_err(|_| "Se cortó la conexión al buscar actualizaciones.")?;
    serde_json::from_slice(&text).map_err(|_| "La información de la actualización no es válida.".into())
}

/// Avance de una descarga o instalación, para la ventana.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    /// Terminó la descarga: se está comprobando o instalando.
    pub checking: AtomicBool,
    pub cancel: AtomicBool,
    /// Algún parche no sirvió y se está descargando completo.
    pub full: AtomicBool,
}

impl Progress {
    /// El parche no sirvió: ahora hay que descargar además `size`. Si el jugador canceló, se termina.
    fn go_full(&self, why: &str, size: u64) -> Result<(), String> {
        if self.cancel.load(Relaxed) {
            return Err("Cancelado.".into())
        }
        eprintln!("actualización por parches: {why}; se descarga completo");
        self.total.store(self.done.load(Relaxed) + size, Relaxed);
        self.full.store(true, Relaxed);
        Ok(())
    }
}

struct Hasher(ring::digest::Context);

impl Hasher {
    fn new() -> Self {
        Self(ring::digest::Context::new(&ring::digest::SHA256))
    }

    fn hex(self) -> String {
        self.0.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }
}

pub fn sha256(data: &[u8]) -> String {
    let mut h = Hasher::new();
    h.0.update(data);
    h.hex()
}

/// Tamaño y huella de un archivo.
pub fn sha256_file(path: &Path) -> std::io::Result<(u64, String)> {
    let mut file = std::fs::File::open(path)?;
    copy_hashed(&mut file, &mut std::io::sink(), u64::MAX, None).map(|(n, h)| (n, h))
}

/// Copia calculando la huella. Se para al pasar de `max` bytes.
fn copy_hashed(from: &mut dyn Read, to: &mut dyn Write, max: u64, progress: Option<&Progress>) -> std::io::Result<(u64, String)> {
    let mut hash = Hasher::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut total = 0;
    loop {
        if progress.is_some_and(|p| p.cancel.load(Relaxed)) {
            return Err(std::io::Error::other("Cancelado."))
        }
        let n = match from.read(&mut buffer) {
            Ok(0) => return Ok((total, hash.hex())),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        total += n as u64;
        if total > max {
            return Err(std::io::Error::other("El archivo es más grande de lo anunciado."))
        }
        hash.0.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
        if let Some(p) = progress {
            p.done.fetch_add(n as u64, Relaxed);
        }
    }
}

/// Los parches van en la rama `parches` del repositorio, para no llenar de archivos la página de cada versión.
fn patches_url() -> String {
    #[cfg(feature = "prueba_local")]
    if let Ok(url) = std::env::var("RELOADED_PLAYER_PRUEBA_PARCHES_URL").or_else(|_| std::env::var("RELOADED_PLAYER_PRUEBA_URL")) {
        return url
    }
    format!("https://raw.githubusercontent.com/{REPO}/parches")
}

/// Descarga un parche de la rama de parches o, si ahí no está o no es el publicado, de la última versión.
fn download_patch(info: &FileInfo, dir: &Path, progress: &Progress) -> Result<PathBuf, String> {
    let before = progress.done.load(Relaxed);
    download_from(&patches_url(), info, dir, progress).or_else(|why| {
        if progress.cancel.load(Relaxed) {
            return Err(why)
        }
        progress.done.store(before, Relaxed);
        download(info, dir, progress)
    })
}

/// Descarga un archivo de la última versión publicada y lo comprueba.
fn download(info: &FileInfo, dir: &Path, progress: &Progress) -> Result<PathBuf, String> {
    download_from(&base_url(), info, dir, progress)
}

/// Descarga un archivo publicado y lo comprueba. Si algo no cuadra, lo borra.
fn download_from(base: &str, info: &FileInfo, dir: &Path, progress: &Progress) -> Result<PathBuf, String> {
    let path = dir.join(&info.name);
    let get = || -> Result<(), String> {
        let url = format!("{base}/{}", info.name);
        let response = agent(None).get(&url).call().map_err(|_| format!("No se pudo descargar {}. Revisa tu conexión.", info.name))?;
        let mut file = std::fs::File::create(&path).map_err(|e| format!("No se pudo guardar la descarga: {e}"))?;
        let (size, hash) = copy_hashed(&mut response.into_body().into_reader(), &mut file, info.size, Some(progress))
            .map_err(|e| format!("La descarga de {} no terminó: {e}", info.name))?;
        if size != info.size || !hash.eq_ignore_ascii_case(&info.sha256) {
            return Err(format!("{} llegó dañado o no es el publicado, así que se descartó.", info.name))
        }
        Ok(())
    };
    let result = get();
    if result.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    result.map(|()| path)
}

// ---------- preparar: descargar y comprobar todo sin tocar nada ----------

fn downloads_dir() -> PathBuf {
    data_dir().join("descargas")
}

/// Todo descargado y comprobado, a falta de ponerlo en su sitio.
pub struct Ready {
    /// Carpeta temporal de esta actualización.
    work: PathBuf,
    pub launcher: Option<(String, PathBuf, FileInfo)>,
    pub content: Option<Content>,
}

pub struct Content {
    pub manifest: Manifest,
    /// Archivos ya sacados del zip o creados con un parche.
    files: PathBuf,
    pub plans: Vec<Plan>,
}

impl Drop for Ready {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

impl Ready {
    /// Archivos que el jugador puso o cambió por su cuenta y que la actualización quiere reemplazar.
    pub fn conflicts(&self) -> Vec<PathBuf> {
        let plans = self.content.iter().flat_map(|c| &c.plans);
        plans.flat_map(|p| p.changes.iter().filter(|c| c.own).map(|c| p.dir.join(&c.file.path))).collect()
    }
}

/// Comprueba que se puede escribir junto al launcher.
fn check_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!("prueba_escritura_{}.tmp", std::process::id()));
    std::fs::write(&probe, b"x").and_then(|()| std::fs::remove_file(&probe)).map_err(|_| {
        format!(
            "No se puede escribir en la carpeta del launcher ({}). Muévelo a una carpeta normal, por ejemplo en Documentos, o descarga la versión nueva a mano. No se cambió nada.",
            dir.display()
        )
    })
}

pub fn prepare(offer: &Offer, records: &Records, progress: &Progress) -> Result<Ready, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    check_writable(exe.parent().unwrap_or(Path::new(".")))?;
    let work = downloads_dir().join(format!("{}-{}", std::process::id(), chrono::Local::now().format("%H%M%S%3f")));
    std::fs::create_dir_all(&work).map_err(|e| format!("No se pudo crear {}: {e}", work.display()))?;
    // desde aquí, si algo falla, `ready` borra lo descargado
    let mut ready = Ready { work: work.clone(), launcher: None, content: None };
    progress.total.store(offer.size(), Relaxed);
    let launcher_size = offer.size() - offer.content.as_ref().map_or(0, |c| offer.content_patches.as_ref().map_or(c.0.file.size, |p| p.size));
    if let Some((info, dirs)) = &offer.content {
        if let Some(patches) = &offer.content_patches {
            match patched_content(patches, info.version, dirs, records, &work, progress) {
                Ok(content) => ready.content = Some(content),
                Err(why) => progress.go_full(&why, info.file.size + launcher_size)?,
            }
        }
        if ready.content.is_none() {
            let zip = download(&info.file, &work, progress)?;
            let files = work.join("contenido");
            let manifest = unpack(&zip, &files, info.version)?;
            let plans = dirs.iter().map(|d| plan(d, &manifest, records)).collect::<Result<_, _>>()?;
            ready.content = Some(Content { manifest, files, plans });
        }
    }
    if let Some((version, info)) = &offer.launcher {
        let mut path = None;
        if let Some(patch) = &offer.launcher_patch {
            match patched_launcher(patch, info, &exe, &work, progress) {
                Ok(new) => path = Some(new),
                Err(why) => progress.go_full(&why, info.size)?,
            }
        }
        let path = path.map_or_else(|| download(info, &work, progress), Ok)?;
        ready.launcher = Some((version.clone(), path, info.clone()));
    }
    progress.checking.store(true, Relaxed);
    Ok(ready)
}

/// Crea en `work` el launcher nuevo a partir del que está abierto y un parche. No toca el que hay.
fn patched_launcher(patch: &LauncherPatch, info: &FileInfo, exe: &Path, work: &Path, progress: &Progress) -> Result<PathBuf, String> {
    let base = std::fs::read(exe).map_err(|e| format!("no se pudo leer el launcher: {e}"))?;
    // antes de descargar nada: puede ser una compilación distinta de la publicada
    if !sha256(&base).eq_ignore_ascii_case(&patch.base) {
        return Err(format!("este launcher no es el {} publicado", patch.from))
    }
    let patch = std::fs::read(download_patch(&patch.file, work, progress)?).map_err(|e| e.to_string())?;
    let path = work.join(&info.name);
    write_patched(&base, &patch, info.size, &info.sha256, &path)?;
    Ok(path)
}

/// Aplica el parche y guarda el resultado, solo si es exactamente el archivo anunciado.
fn write_patched(base: &[u8], patch: &[u8], size: u64, hash: &str, path: &Path) -> Result<(), String> {
    let new = diferencias::aplicar(base, patch)?;
    if new.len() as u64 != size || !sha256(&new).eq_ignore_ascii_case(hash) {
        return Err("el parche da un archivo distinto del publicado".into())
    }
    std::fs::create_dir_all(path.parent().unwrap()).and_then(|()| std::fs::write(path, new)).map_err(|e| format!("no se pudo guardar {}: {e}", path.display()))
}

/// El contenido nuevo hecho con lo que cambió y lo que ya hay en cada carpeta de juego. No escribe en ellas.
fn patched_content(info: &FileInfo, version: u32, dirs: &[PathBuf], records: &Records, work: &Path, progress: &Progress) -> Result<Content, String> {
    let zip = download_patch(info, work, progress)?;
    content_from_patches(&zip, version, dirs, records, &work.join("parches"))
}

pub(crate) fn content_from_patches(zip: &Path, version: u32, dirs: &[PathBuf], records: &Records, root: &Path) -> Result<Content, String> {
    let (files, patches) = (root.join("contenido"), root.join("lista"));
    let (manifest, list) = unpack_patches(zip, &files, &patches, version)?;
    let mut plans = Vec::new();
    for dir in dirs {
        let mut plan = plan(dir, &manifest, records)?;
        let mut kept = Vec::new();
        for c in plan.changes {
            let ready = files.join(&c.file.path);
            if !ready.is_file() {
                let base = if c.replaces { std::fs::read(dir.join(&c.file.path)).map_err(|e| e.to_string())? } else { Vec::new() };
                let hash = sha256(&base);
                match list.iter().find(|p| c.replaces && p.path == c.file.path && p.base.eq_ignore_ascii_case(&hash)) {
                    Some(p) => {
                        let patch = std::fs::read(patches.join(&p.file.name)).map_err(|e| e.to_string())?;
                        write_patched(&base, &patch, c.file.size, &c.file.sha256, &ready)?;
                    },
                    // lo cambió el jugador y no hay nada nuevo de ese archivo: se queda el suyo
                    None if c.own && c.file.path != manifest.mod_exe && !list.iter().any(|p| p.path == c.file.path) => continue,
                    None => return Err(format!("no hay parche para {}", c.file.path)),
                }
            }
            kept.push(c);
        }
        plan.changes = kept;
        plans.push(plan);
    }
    Ok(Content { manifest, files, plans })
}

/// ¿Es una ruta que el contenido puede escribir? Solo dentro de `data` y `livemap_mapas`, o el exe del mod;
/// nunca absoluta, con "..", ni en `data\partidas`.
pub fn safe_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let good = |p: &&str| {
        // "~" deja fuera los nombres cortos de Windows (PARTID~1); los puntos y espacios finales, Windows los ignora
        let device = p.split('.').next().unwrap_or("").trim().to_ascii_lowercase();
        !p.is_empty()
            && !p.ends_with(['.', ' '])
            && !p.starts_with(' ')
            && !p.chars().any(|c| c.is_control() || r#"\:*?"<>|~"#.contains(c))
            && !matches!(device.as_str(), "con" | "prn" | "aux" | "nul")
            && !((device.starts_with("com") || device.starts_with("lpt")) && device.chars().count() == 4)
    };
    if !parts.iter().all(good) {
        return false
    }
    match parts.as_slice() {
        [exe] => *exe == modpack::MOD_FILE,
        [first, second, ..] => {
            (first.eq_ignore_ascii_case("data") && !second.to_lowercase().starts_with("partidas"))
                || (first.eq_ignore_ascii_case("livemap_mapas") && parts.len() == 2)
        },
        [] => false,
    }
}

type Archive = zip::ZipArchive<std::io::BufReader<std::fs::File>>;

fn bad_content(what: &str) -> String {
    format!("El contenido descargado no es válido ({what}). No se cambió nada.")
}

/// Abre el zip y lee su lista de archivos, comprobando las rutas.
fn open_content(zip: &Path, version: u32) -> Result<(Archive, Manifest), String> {
    let bad = bad_content;
    let file = std::fs::File::open(zip).map_err(|e| bad(&e.to_string()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|_| bad("no se puede abrir"))?;
    let manifest: Manifest = read_json(&mut archive, MANIFEST)?;
    if manifest.format != CONTENT_FORMAT || manifest.version != version {
        return Err(bad("versión distinta de la anunciada"))
    }
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for f in &manifest.files {
        if !safe_path(&f.path) {
            return Err(bad(&format!("ruta no permitida: {}", f.path)))
        }
        if !seen.insert(f.path.to_lowercase()) {
            return Err(bad(&format!("archivo repetido: {}", f.path)))
        }
        total = total.saturating_add(f.size);
    }
    if total > MAX_SIZE || !manifest.files.iter().any(|f| f.path == manifest.mod_exe) || manifest.mod_exe != modpack::MOD_FILE {
        return Err(bad("lista de archivos incoherente"))
    }
    Ok((archive, manifest))
}

fn read_json<T: serde::de::DeserializeOwned>(archive: &mut Archive, name: &str) -> Result<T, String> {
    let mut json = Vec::new();
    let entry = archive.by_name(name).map_err(|_| bad_content("falta la lista de archivos"))?;
    entry.take(16 << 20).read_to_end(&mut json).map_err(|_| bad_content("lista de archivos dañada"))?;
    serde_json::from_slice(&json).map_err(|_| bad_content("lista de archivos dañada"))
}

/// Nombres de lo que trae el zip. Todos tienen que estar en `known`.
fn entry_names(archive: &Archive, known: &HashSet<&str>) -> Result<HashSet<String>, String> {
    let mut names = HashSet::new();
    for name in archive.file_names() {
        let name = name.map_err(|_| bad_content("nombre ilegible"))?;
        if !known.contains(name.as_ref()) {
            return Err(bad_content(&format!("archivo que no está en la lista: {name}")))
        }
        names.insert(name.to_string());
    }
    Ok(names)
}

/// Saca un archivo del zip comprobando su tamaño y su huella.
fn extract(archive: &mut Archive, name: &str, size: u64, sha: &str, path: &Path) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("No se pudo preparar el contenido: {e}"))?;
    let mut out = std::fs::File::create(path).map_err(|e| format!("No se pudo preparar el contenido: {e}"))?;
    let mut entry = archive.by_name(name).map_err(|_| bad_content(&format!("falta {name}")))?;
    let (n, hash) = copy_hashed(&mut entry, &mut out, size, None).map_err(|e| bad_content(&format!("{name}: {e}")))?;
    if n != size || !hash.eq_ignore_ascii_case(sha) {
        return Err(bad_content(&format!("{name} está dañado")))
    }
    Ok(())
}

/// Saca el zip a `dest` comprobando rutas, tamaños y huellas. El zip debe traer justo lo que dice su lista.
pub(crate) fn unpack(zip: &Path, dest: &Path, version: u32) -> Result<Manifest, String> {
    let (mut archive, manifest) = open_content(zip, version)?;
    entry_names(&archive, &manifest.files.iter().map(|f| f.path.as_str()).chain([MANIFEST]).collect())?;
    for f in &manifest.files {
        extract(&mut archive, &f.path, f.size, &f.sha256, &dest.join(&f.path))?;
    }
    Ok(manifest)
}

/// Como `unpack`, para el zip de parches: la lista es la del contenido entero, pero solo trae lo que cambió.
/// Los archivos completos van a `files` y los parches a `patches`.
fn unpack_patches(zip: &Path, files: &Path, patches: &Path, version: u32) -> Result<(Manifest, Vec<PatchEntry>), String> {
    let (mut archive, manifest) = open_content(zip, version)?;
    let list: Vec<PatchEntry> = read_json(&mut archive, PATCH_LIST)?;
    let mut known: HashSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).chain([MANIFEST, PATCH_LIST]).collect();
    let mut total = 0u64;
    for p in &list {
        total = total.saturating_add(p.file.size);
        if !good_file(&p.file, &p.file.name) || !safe_name(&p.file.name) || !p.file.name.ends_with(".parche") || !known.insert(&p.file.name) || total > MAX_SIZE {
            return Err(bad_content("lista de parches incoherente"))
        }
    }
    let names = entry_names(&archive, &known)?;
    for f in manifest.files.iter().filter(|f| names.contains(&f.path)) {
        extract(&mut archive, &f.path, f.size, &f.sha256, &files.join(&f.path))?;
    }
    for p in &list {
        extract(&mut archive, &p.file.name, p.file.size, &p.file.sha256, &patches.join(&p.file.name))?;
    }
    Ok((manifest, list))
}

// ---------- contenido instalado ----------

/// Qué contenido tiene cada carpeta de juego (`contenido.json`). Sin anotar, el primero que se publicó (el 1).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Records(BTreeMap<String, Record>);

#[derive(Clone, Serialize, Deserialize)]
struct Record {
    version: u32,
    /// Huella de cada archivo que puso una actualización.
    files: BTreeMap<String, String>,
    /// Versión del mod que puso la última actualización.
    #[serde(default)]
    mod_version: String,
}

impl Records {
    fn path() -> PathBuf {
        data_dir().join("contenido.json")
    }

    fn key(dir: &Path) -> String {
        dir.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase()
    }

    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        write_json(&Self::path(), self)
    }

    pub fn version(&self, dir: &Path) -> u32 {
        self.0.get(&Self::key(dir)).map_or(1, |r| r.version)
    }

    pub fn set(&mut self, dir: &Path, version: u32, files: impl IntoIterator<Item = (String, String)>) {
        let r = self.0.entry(Self::key(dir)).or_insert_with(|| Record { version, files: BTreeMap::new(), mod_version: String::new() });
        r.version = version;
        r.files.extend(files);
    }

    /// La app puso el contenido que lleva dentro. Nunca baja el número. Devuelve si cambió algo.
    pub fn at_least(&mut self, dir: &Path, version: u32) -> bool {
        let newer = self.version(dir) < version;
        if newer {
            self.set(dir, version, []);
        }
        newer
    }

    /// Huella del exe del mod que puso una actualización en esa carpeta.
    pub fn mod_hash(&self, dir: &Path) -> Option<&str> {
        self.0.get(&Self::key(dir))?.files.get(modpack::MOD_FILE).map(String::as_str)
    }

    /// Versión del mod que puso una actualización en esa carpeta.
    pub fn mod_version(&self, dir: &Path) -> Option<&str> {
        self.0.get(&Self::key(dir)).map(|r| r.mod_version.as_str()).filter(|v| !v.is_empty())
    }

    fn put_by_update(&self, dir: &Path, path: &str, hash: &str) -> bool {
        self.0.get(&Self::key(dir)).and_then(|r| r.files.get(path)).is_some_and(|h| h == hash)
    }
}

/// Escribe un json sin dejarlo nunca a medias.
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))
}

// ---------- instalar contenido ----------

/// Lo que hay que escribir en una carpeta de juego.
pub struct Plan {
    pub dir: PathBuf,
    pub changes: Vec<Change>,
}

pub struct Change {
    pub file: ManifestFile,
    /// Ya hay un archivo distinto con ese nombre.
    pub replaces: bool,
    /// Ese archivo no lo puso ningún contenido anterior: es del jugador.
    pub own: bool,
}

/// Archivos que van juntos: los de un Fakemon (y su shiny) o los de un objeto.
fn group(path: &str) -> String {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let digits: String = name.trim_start_matches('P').chars().take_while(|c| c.is_ascii_digit()).collect();
    match digits.parse::<u32>() {
        Ok(n) if dir == "data/objetos_nuevos" => format!("objeto {n}"),
        Ok(n) if (6000..7000).contains(&n) => format!("pokemon {}", n - 1000),
        Ok(n) if (5000..6000).contains(&n) => format!("pokemon {n}"),
        _ => path.to_string(),
    }
}

fn plan(dir: &Path, manifest: &Manifest, records: &Records) -> Result<Plan, String> {
    let mut changes = Vec::new();
    for f in &manifest.files {
        let path = dir.join(&f.path);
        let mut change = Change { file: f.clone(), replaces: false, own: false };
        if path.exists() {
            let (_, hash) = sha256_file(&path).map_err(|e| format!("No se pudo leer {}: {e}. No se cambió nada.", path.display()))?;
            if hash.eq_ignore_ascii_case(&f.sha256) {
                continue
            }
            let ours = f.old.iter().any(|h| h.eq_ignore_ascii_case(&hash))
                || modpack::embedded_hash(&f.path).is_some_and(|h| h == hash)
                || (f.path == manifest.mod_exe && modpack::published(&hash).is_some())
                || records.put_by_update(dir, &f.path, &hash);
            (change.replaces, change.own) = (true, !ours);
        }
        changes.push(change);
    }
    // el exe al final: si está, lo demás también
    changes.sort_by_key(|c| c.file.path == manifest.mod_exe);
    Ok(Plan { dir: dir.to_path_buf(), changes })
}

/// ¿Está abierto este exe? Windows no deja abrir para escribir un programa en marcha. No lo cambia.
pub fn is_running(exe: &Path) -> bool {
    std::fs::OpenOptions::new().write(true).open(exe).is_err_and(|e| e.raw_os_error() == Some(32))
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Pone el contenido en una carpeta de juego: todo o nada. Lo que reemplaza se copia antes en `backup`.
/// Con `keep_own`, los archivos del jugador se quedan (y los demás de ese mismo Pokémon u objeto no se ponen).
/// Devuelve cuántos archivos escribió.
pub fn apply(files: &Path, plan: &Plan, keep_own: bool, backup: &Path) -> Result<usize, String> {
    let kept: HashSet<String> = plan.changes.iter().filter(|c| c.own && keep_own).map(|c| group(&c.file.path)).collect();
    let changes: Vec<&Change> = plan.changes.iter().filter(|c| !kept.contains(&group(&c.file.path))).collect();
    let target = |c: &Change| plan.dir.join(&c.file.path);
    let temp = |c: &Change| beside(&target(c), ".nuevo");

    // 1. todo listo al lado de su sitio, y copia de lo que se va a reemplazar
    let ready = || -> std::io::Result<()> {
        for c in &changes {
            std::fs::create_dir_all(target(c).parent().unwrap())?;
            std::fs::copy(files.join(&c.file.path), temp(c))?;
            if c.replaces {
                let copy = backup.join(&c.file.path);
                std::fs::create_dir_all(copy.parent().unwrap())?;
                std::fs::copy(target(c), copy)?;
            }
        }
        Ok(())
    };
    // 2. cambiar los nombres, que casi no puede fallar
    let mut done = 0;
    let result = ready().and_then(|()| {
        for c in &changes {
            std::fs::rename(temp(c), target(c))?;
            done += 1;
        }
        Ok(())
    });
    let Err(error) = result else { return Ok(changes.len()) };

    // algo falló: dejar todo como estaba
    let mut restored = true;
    for c in &changes[..done] {
        let undo = if c.replaces {
            std::fs::copy(backup.join(&c.file.path), temp(c)).and_then(|_| std::fs::rename(temp(c), target(c)))
        } else {
            std::fs::remove_file(target(c))
        };
        restored &= undo.is_ok();
    }
    for c in &changes {
        let _ = std::fs::remove_file(temp(c));
    }
    Err(if restored {
        format!("No se pudo actualizar {}: {error}. Se dejó todo como estaba.", plan.dir.display())
    } else {
        format!("No se pudo actualizar {}: {error}. Algunos archivos no se pudieron devolver a su sitio: hay una copia en {}.", plan.dir.display(), backup.display())
    })
}

/// Carpeta nueva para las copias de lo que se reemplaza.
pub fn backup_root() -> PathBuf {
    data_dir().join("copias_contenido").join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string())
}

/// La de un juego dentro de esa.
pub fn backup_of(root: &Path, i: usize, dir: &Path) -> PathBuf {
    root.join(format!("{} {}", i + 1, dir.file_name().unwrap_or_default().to_string_lossy()))
}

/// Resultado de poner el contenido en cada carpeta.
pub struct Applied {
    /// Carpetas al día.
    pub dirs: Vec<PathBuf>,
    pub files: usize,
    /// Dónde quedaron las copias, si se reemplazó algo.
    pub backup: Option<PathBuf>,
    pub error: Option<String>,
}

/// Pone el contenido en todas las carpetas y lo anota.
pub fn apply_all(content: &Content, keep_own: bool, records: &mut Records) -> Applied {
    let root = backup_root();
    let mut out = Applied { dirs: Vec::new(), files: 0, backup: None, error: None };
    for (i, plan) in content.plans.iter().enumerate() {
        let backup = backup_of(&root, i, &plan.dir);
        match apply(&content.files, plan, keep_own, &backup) {
            Ok(n) => {
                out.files += n;
                // solo lo que de verdad quedó puesto, o ya estaba igual
                let put = content.manifest.files.iter().filter(|f| sha256_file(&plan.dir.join(&f.path)).is_ok_and(|(_, h)| h == f.sha256.to_lowercase()));
                let put: Vec<_> = put.map(|f| (f.path.clone(), f.sha256.to_lowercase())).collect();
                records.set(&plan.dir, content.manifest.version, put);
                records.0.get_mut(&Records::key(&plan.dir)).unwrap().mod_version = content.manifest.mod_version.clone();
                out.dirs.push(plan.dir.clone());
                if backup.exists() {
                    // para saber de qué juego es cada copia
                    let _ = std::fs::write(backup.join("carpeta_original.txt"), plan.dir.to_string_lossy().as_bytes());
                }
            },
            Err(e) => {
                out.error = Some(e);
                break
            },
        }
    }
    if let Err(e) = records.save() {
        out.error.get_or_insert(e);
    }
    out.backup = root.exists().then_some(root);
    out
}

// ---------- cambiar el launcher ----------

/// Cambia `exe` por `new` (se puede aunque esté abierto). Devuelve cómo quedó llamado el anterior.
fn swap(exe: &Path, new: &Path, info: &FileInfo) -> Result<PathBuf, String> {
    let fail = |e: String| format!("No se pudo cambiar el launcher: {e}. Sigue el que tenías.");
    let staged = beside(exe, ".nuevo");
    std::fs::rename(new, &staged).or_else(|_| std::fs::copy(new, &staged).map(|_| ())).map_err(|e| fail(e.to_string()))?;
    let result = (|| {
        let (size, hash) = sha256_file(&staged).map_err(|e| e.to_string())?;
        if size != info.size || !hash.eq_ignore_ascii_case(&info.sha256) {
            return Err("el archivo cambió después de descargarlo".to_string())
        }
        // el .old de antes puede seguir abierto en otra ventana: se usa otro nombre
        let old = (0..10)
            .map(|i| beside(exe, &if i == 0 { ".old".to_string() } else { format!("{i}.old") }))
            .find(|p| !p.exists() || std::fs::remove_file(p).is_ok())
            .ok_or("hay copias anteriores sin borrar")?;
        std::fs::rename(exe, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&staged, exe) {
            std::fs::rename(&old, exe).map_err(|e2| format!("{e}; el anterior quedó como {}: {e2}", old.display()))?;
            return Err(e.to_string())
        }
        Ok(old)
    })();
    result.map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        fail(e)
    })
}

/// Vuelve a poner el launcher anterior.
fn undo_swap(exe: &Path, old: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(exe);
    std::fs::rename(old, exe).map_err(|e| format!("El launcher anterior quedó como {}: quítale el final \".old\" ({e}).", old.display()))
}

/// Cambia el launcher y abre el nuevo. Si el nuevo no arranca, vuelve el anterior.
pub fn replace_launcher(new: &Path, info: &FileInfo) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = swap(&exe, new, info)?;
    let started = std::process::Command::new(&exe).current_dir(exe.parent().unwrap()).spawn().map_err(|e| e.to_string()).and_then(|mut child| {
        std::thread::sleep(Duration::from_millis(2500));
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => Err(format!("se cerró al abrirlo ({status})")),
            _ => Ok(()),
        }
    });
    started.map_err(|e| {
        let undone = undo_swap(&exe, &old).err().unwrap_or_else(|| "Volvió el que tenías.".into());
        format!("El launcher nuevo no se pudo abrir: {e}. {undone}")
    })
}

/// Borra lo que dejó una actualización anterior. El launcher viejo puede tardar un poco en cerrarse.
pub fn clean_up() {
    let _ = std::fs::remove_dir_all(downloads_dir());
    let Ok(exe) = std::env::current_exe() else { return };
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name()) else { return };
    let name = name.to_string_lossy().into_owned();
    for _ in 0..20 {
        let olds: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| {
                let f = f.file_name().to_string_lossy().into_owned();
                f.strip_prefix(&name).is_some_and(|rest| rest == ".nuevo" || matches!(rest.strip_suffix(".old"), Some(n) if n.is_empty() || (n.len() == 1 && n.as_bytes()[0].is_ascii_digit())))
            })
            .map(|f| f.path())
            .collect();
        // `|` para intentar borrarlos todos
        if olds.iter().fold(true, |ok, p| ok & std::fs::remove_file(p).is_ok()) {
            return
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = modpack::MOD_FILE;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reloaded_actualizar_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(dir: &Path, name: &str, text: &str) {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn get(dir: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(name)).ok()
    }

    fn manifest(files: &[(&str, &str)]) -> Manifest {
        let file = |(path, text): &(&str, &str)| ManifestFile { path: path.to_string(), size: text.len() as u64, sha256: sha256(text.as_bytes()), old: vec![sha256(b"viejo")] };
        Manifest { format: CONTENT_FORMAT, version: 2, mod_exe: EXE.into(), mod_version: "10.24".into(), files: files.iter().map(file).collect() }
    }

    fn zip_with(path: &Path, manifest: &Manifest, files: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file(MANIFEST, o).unwrap();
        z.write_all(&serde_json::to_vec(manifest).unwrap()).unwrap();
        for (n, t) in files {
            z.start_file(*n, o).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn versiones() {
        let newer = |a, b| parse_version(a) > parse_version(b);
        assert!(newer("1.19.1", "v1.19") && newer("v1.20", "v1.19.9") && newer("2.0", "v1.99"));
        assert!(!newer("1.19", "v1.19") && !newer("1.19.0", "v1.19") && !newer("1.9", "v1.19") && !newer("mala", "v1.19") && !newer("", "v1.19"));
        assert!(parse_version(crate::APP_VERSION).is_some());
    }

    #[test]
    fn rutas_permitidas() {
        for p in [EXE, "data/fakemon/5001.ini", "data/pkmnbattle/P5001_2.gmspr", "data/tienda_pb.txt", "livemap_mapas/mapas_1.dat"] {
            assert!(safe_path(p), "{p}");
        }
        for p in [
            "", "/data/x", "C:/x", "C:x", "../x", "data/../x", "data/./x", "data//x", "data\\x", "data/a\\..\\b", "data/partidas/reloaded1.savc", "DATA/Partidas/x",
            "data/partidas", "data/partidas./x", "data/partidas /x", "data/PARTID~1/x", "data/x:y", "otro.exe", "Proyecto Reloaded 1.9.3.2 (mod v10.24 Pokemon).exe", "otra/x", "ReloadedPlayer_datos/autor.txt", "data/nul.txt",
            "data/ partidas/x", "livemap_mapas/a/b",
        ] {
            assert!(!safe_path(p), "{p}");
        }
    }

    #[test]
    fn solo_ofrece_lo_mas_nuevo_y_bien_formado() {
        let file = |name: &str| FileInfo { name: name.into(), size: 10, sha256: "a".repeat(64) };
        let release = |launcher: &str, content| Release {
            launcher: LauncherInfo { version: launcher.into(), files: PLATFORMS.iter().map(|p| (p.0.to_string(), file(p.1))).collect() },
            content: ContentInfo { format: CONTENT_FORMAT, version: content, file: file(CONTENT_FILE) },
            notes: String::new(),
            patches: Patches::default(),
        };
        let game = [PathBuf::from("D:\\Juego")];
        let mut records = Records::default();
        assert!(Offer::new(&release("1.19", 1), "v1.19", &game, &records).is_none());
        assert!(Offer::new(&release("1.18", 0), "v1.19", &game, &records).is_none());
        let o = Offer::new(&release("1.20", 2), "v1.19", &game, &records).unwrap();
        assert!(o.launcher.is_some() && o.content.is_some() && o.size() == 20);
        assert!(Offer::new(&release("1.19", 2), "v1.19", &[], &records).is_none());
        records.set(Path::new("d:\\juego\\"), 2, []);
        assert!(Offer::new(&release("1.19", 2), "v1.19", &game, &records).is_none());
        assert!(!records.at_least(&game[0], 1) && records.version(&game[0]) == 2);
        let mut bad = release("1.20", 1);
        bad.launcher.files.get_mut(PLATFORM).unwrap().name = "..\\otro.exe".into();
        assert!(Offer::new(&bad, "v1.19", &game, &records).is_none());
    }

    /// Con dos servidores de prueba: la rama de parches y la última versión.
    #[cfg(feature = "prueba_local")]
    #[test]
    fn los_parches_se_buscan_en_su_rama_y_si_no_en_la_version() {
        fn serve(reply: &'static [u8]) -> String {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", server.local_addr().unwrap());
            std::thread::spawn(move || {
                for client in server.incoming() {
                    let mut client = client.unwrap();
                    let _ = client.read(&mut [0; 2048]);
                    let head = if reply.is_empty() { "HTTP/1.1 404 Not Found" } else { "HTTP/1.1 200 OK" };
                    let _ = write!(client, "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", reply.len());
                    let _ = client.write_all(reply);
                }
            });
            url
        }
        let dir = std::env::temp_dir().join(format!("rp_parches_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let info = FileInfo { name: "parche.bin".into(), size: 5, sha256: sha256(b"bueno") };
        let get = |branch: &'static [u8], release: &'static [u8]| {
            // SAFETY: ninguna otra prueba usa estas variables
            unsafe {
                std::env::set_var("RELOADED_PLAYER_PRUEBA_PARCHES_URL", serve(branch));
                std::env::set_var("RELOADED_PLAYER_PRUEBA_URL", serve(release));
            }
            let progress = Progress::default();
            download_patch(&info, &dir, &progress).map(|p| (std::fs::read(p).unwrap(), progress.done.load(Relaxed)))
        };
        let good = Ok((b"bueno".to_vec(), 5));
        assert_eq!(get(b"bueno", b""), good); // solo en la rama
        assert_eq!(get(b"", b"bueno"), good); // solo en la versión, como hasta la 1.26.8
        assert_eq!(get(b"malo!", b"bueno"), good); // en la rama hay otro archivo
        assert!(get(b"", b"").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ofrece_los_parches_solo_a_quien_le_sirven() {
        let file = |name: &str, size| FileInfo { name: name.into(), size, sha256: "a".repeat(64) };
        let patch = |from: &str| LauncherPatch { from: from.into(), base: "b".repeat(64), file: file(&launcher_patch_name(PLATFORM, from), 3) };
        let release = Release {
            launcher: LauncherInfo { version: "1.22".into(), files: [(PLATFORM.to_string(), file(PLATFORMS.iter().find(|p| p.0 == PLATFORM).unwrap().1, 100))].into() },
            content: ContentInfo { format: CONTENT_FORMAT, version: 9, file: file(CONTENT_FILE, 100) },
            notes: String::new(),
            patches: Patches {
                format: PATCH_FORMAT,
                launcher: [(PLATFORM.to_string(), vec![patch("1.20"), patch("1.21")])].into(),
                content: Some(ContentPatches { since: 7, file: file(CONTENT_PATCHES_FILE, 5) }),
            },
        };
        let game = [PathBuf::from("D:\\Juego")];
        let mut records = Records::default();
        let size = |r: &Release, own: &str, records: &Records| Offer::new(r, own, &game, records).unwrap().size();
        records.set(&game[0], 7, []);
        assert_eq!(size(&release, "v1.21", &records), 8);
        assert_eq!(size(&release, "v1.19", &records), 105, "launcher muy antiguo");
        let mut behind = Records::default();
        behind.set(&game[0], 6, []);
        assert_eq!(size(&release, "v1.21", &behind), 103, "contenido muy antiguo");
        let mut bad = release.clone();
        bad.patches.launcher.get_mut(PLATFORM).unwrap()[1].file.name = "../x.bin".into();
        assert_eq!(size(&bad, "v1.21", &records), 105, "nombre raro");

        // lo que no se entiende no estropea la actualización completa
        let mut json = serde_json::to_value(&release).unwrap();
        let read = |j: &serde_json::Value| serde_json::from_value::<Release>(j.clone()).unwrap();
        assert_eq!(size(&read(&json), "v1.21", &records), 8);
        json["patches"]["format"] = 99.into();
        assert_eq!(size(&read(&json), "v1.21", &records), 200);
        json["patches"] = serde_json::json!({"format": 1, "launcher": "otra cosa"});
        assert_eq!(size(&read(&json), "v1.21", &records), 200);
        json.as_object_mut().unwrap().remove("patches");
        assert_eq!(size(&read(&json), "v1.21", &records), 200);
    }

    #[test]
    fn rechaza_un_zip_que_no_cuadra() {
        let d = temp("zip");
        let (zip, out) = (d.join("c.zip"), d.join("sale/dentro"));
        let good = [("data/fakemon/5001.ini", "nuevo"), (EXE, "exe")];
        zip_with(&zip, &manifest(&good), &good);
        assert_eq!(unpack(&zip, &out, 2).unwrap().files.len(), 2);
        assert!(unpack(&zip, &out, 3).is_err(), "versión distinta");
        // la ruta mala en la lista, y solo en el zip
        for bad in ["../../fuera.txt", "data/partidas/reloaded1.savc", "C:/fuera.txt"] {
            let with = [good[0], good[1], (bad, "malo")];
            zip_with(&zip, &manifest(&with), &with);
            assert!(unpack(&zip, &out, 2).err().unwrap().contains("ruta no permitida"), "{bad}");
            zip_with(&zip, &manifest(&good), &with);
            assert!(unpack(&zip, &out, 2).err().unwrap().contains("no está en la lista"), "{bad}");
        }
        zip_with(&zip, &manifest(&good), &[("data/fakemon/5001.ini", "otro!"), (EXE, "exe")]);
        assert!(unpack(&zip, &out, 2).err().unwrap().contains("dañado"));
        assert!(!d.join("fuera.txt").exists() && !d.join("sale/fuera.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Juego con un archivo de un contenido anterior, uno del jugador y uno igual.
    fn game(d: &Path) -> (PathBuf, PathBuf, Manifest) {
        let (game, files) = (d.join("juego"), d.join("nuevos"));
        put(&game, "data/tienda_pb.txt", "viejo");
        put(&game, "data/fakemon/5500.ini", "mio");
        put(&game, "data/mod_guia.txt", "igual");
        put(&game, "data/partidas/reloaded1.savc", "partida");
        put(&game, "Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe", "exe viejo");
        let new = [
            (EXE, "exe nuevo"),
            ("data/tienda_pb.txt", "nuevo"),
            ("data/fakemon/5500.ini", "nuevo"),
            ("data/pkmn_shiny/6500.gif", "shiny del 5500"),
            ("data/fakemon/5501.ini", "otro"),
            ("data/mod_guia.txt", "igual"),
        ];
        for (n, t) in new {
            put(&files, n, t);
        }
        (game, files, manifest(&new))
    }

    #[test]
    fn instala_guarda_copia_y_pregunta_por_lo_del_jugador() {
        for keep in [false, true] {
            let d = temp(if keep { "conservar" } else { "reemplazar" });
            let (game, files, m) = game(&d);
            let p = plan(&game, &m, &Records::default()).unwrap();
            assert_eq!(p.changes.len(), 5);
            assert_eq!(p.changes.iter().filter(|c| c.own).map(|c| c.file.path.as_str()).collect::<Vec<_>>(), ["data/fakemon/5500.ini"]);
            assert_eq!(p.changes.last().unwrap().file.path, EXE);
            let backup = d.join("copia");
            assert_eq!(apply(&files, &p, keep, &backup).unwrap(), if keep { 3 } else { 5 });
            assert_eq!(get(&game, "data/tienda_pb.txt").unwrap(), "nuevo");
            assert_eq!(get(&backup, "data/tienda_pb.txt").unwrap(), "viejo");
            assert_eq!(get(&game, "data/fakemon/5500.ini").unwrap(), if keep { "mio" } else { "nuevo" });
            assert_eq!(get(&backup, "data/fakemon/5500.ini"), (!keep).then(|| "mio".into()));
            assert_eq!(get(&game, "data/pkmn_shiny/6500.gif").is_some(), !keep);
            assert!(get(&game, EXE).is_some() && get(&game, "data/fakemon/5501.ini").is_some());
            assert_eq!(get(&game, "Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe").unwrap(), "exe viejo");
            assert_eq!(get(&game, "data/partidas/reloaded1.savc").unwrap(), "partida");
            std::fs::remove_dir_all(&d).unwrap();
        }
    }

    #[test]
    fn si_falla_a_medias_todo_vuelve_a_su_sitio() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = temp("volver");
        let (game, files, m) = game(&d);
        // otro programa tiene abierto el exe del mod: se puede leer, pero no reemplazar
        put(&game, EXE, "otro exe");
        let p = plan(&game, &m, &Records::default()).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(game.join(EXE)).unwrap();
        let e = apply(&files, &p, false, &d.join("copia")).unwrap_err();
        assert!(e.contains("Se dejó todo como estaba"), "{e}");
        drop(lock);
        assert_eq!(get(&game, "data/tienda_pb.txt").unwrap(), "viejo");
        assert_eq!(get(&game, "data/fakemon/5500.ini").unwrap(), "mio");
        assert_eq!(get(&game, EXE).unwrap(), "otro exe");
        assert!(get(&game, "data/fakemon/5501.ini").is_none());
        let mut left = Vec::new();
        for sub in ["", "data", "data/fakemon", "data/pkmn_shiny"] {
            left.extend(std::fs::read_dir(game.join(sub)).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "nuevo")));
        }
        assert!(left.is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cambia_el_launcher_y_vuelve_atras() {
        let d = temp("launcher");
        put(&d, "L.exe", "uno");
        let info = |t: &str| FileInfo { name: "x".into(), size: t.len() as u64, sha256: sha256(t.as_bytes()) };
        put(&d, "n", "dos");
        assert!(swap(&d.join("L.exe"), &d.join("n"), &info("tres")).is_err());
        assert_eq!(get(&d, "L.exe").unwrap(), "uno");
        put(&d, "n", "dos");
        let old = swap(&d.join("L.exe"), &d.join("n"), &info("dos")).unwrap();
        assert_eq!((get(&d, "L.exe").unwrap(), get(&d, "L.exe.old").unwrap()), ("dos".into(), "uno".into()));
        undo_swap(&d.join("L.exe"), &old).unwrap();
        assert_eq!(get(&d, "L.exe").unwrap(), "uno");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Conexión de verdad con GitHub (cargo test -- --ignored). Mientras no haya nada publicado, avisa de eso.
    #[test]
    #[ignore]
    fn conecta_con_github() {
        match check() {
            Ok(_) => {},
            Err(e) => assert_eq!(e, "Todavía no hay ninguna versión publicada."),
        }
    }
}
