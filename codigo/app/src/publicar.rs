//! Modo autor: arma la carpeta con todo lo que se sube a una versión de GitHub. No sube nada.

use crate::actualizar::{
    CONTENT_FILE, CONTENT_FORMAT, ContentInfo, FileInfo, INFO_FILE, LauncherInfo, MANIFEST, Manifest, ManifestFile, PLATFORM, PLATFORMS, Records, Release, sha256_file,
    write_json,
};
use crate::config::data_dir;
use crate::modpack;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Marca que va dentro de cada exe, para no publicar uno con el nombre de otro Windows.
pub const MARK: &str = MARK_TEXT;
const MARK_TEXT: &str = if !cfg!(target_vendor = "win7") {
    "<<RELOADED-PLAYER:windows10-11>>"
} else if cfg!(target_pointer_width = "64") {
    "<<RELOADED-PLAYER:windows7-64>>"
} else {
    "<<RELOADED-PLAYER:windows7-32>>"
};

fn mark_of(platform: &str) -> Vec<u8> {
    ["<<RELOADED-PLAYER", ":", platform, ">>"].concat().into_bytes()
}

/// Archivos del contenido que hay en la carpeta del juego: el exe del mod más nuevo, los Fakemon
/// (los que tienen su .ini en data\fakemon), los objetos nuevos y sus listas. Nunca partidas, copias ni el probador.
/// Cada uno con el archivo de donde sale: el exe del mod se publica siempre como MOD_FILE.
pub fn content_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let list = |sub: &str| -> Result<Vec<String>, String> {
        let path = dir.join("data").join(sub);
        let files = std::fs::read_dir(&path).map_err(|e| format!("No se pudo leer {}: {e}", path.display()))?;
        let mut names: Vec<String> = files.flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        Ok(names)
    };
    // "P5001_2.gmspr", "5001.gif", "6001_mini.gif", "822_icono.png": el número del principio
    let number = |name: &str| -> Option<u32> { name.trim_start_matches('P').chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok() };
    let clean = |name: &str| !["_anterior", "_antes_", ".tmp", ".nuevo", ".bak"].iter().any(|s| name.contains(s));
    let fakemon: Vec<u32> = list("fakemon")?.iter().filter_map(|n| n.strip_suffix(".ini")?.parse().ok()).collect();
    if fakemon.is_empty() {
        return Err("No hay ningún Fakemon en data\\fakemon.".into())
    }
    let mut out = Vec::new();
    for sub in ["pkmnbattle", "pkmn", "pkmn_shiny", "audio/grito", "fakemon", "objetos_nuevos"] {
        // el shiny es el número + 1000
        let ours = |n: u32| sub == "objetos_nuevos" || fakemon.contains(&n) || (n > 1000 && fakemon.contains(&(n - 1000)));
        out.extend(list(sub)?.into_iter().filter(|n| clean(n) && number(n).is_some_and(ours)).map(|n| format!("data/{sub}/{n}")));
    }
    for name in ["data/mod_guia.txt", "data/objetos_nuevos.txt", "data/tienda_pb.txt"] {
        if !dir.join(name).is_file() {
            return Err(format!("Falta {name} en la carpeta del juego."))
        }
        out.push(name.into());
    }
    let (_, exe) = newest_mod(dir)?;
    let mut out: Vec<_> = out.into_iter().map(|n| (n.clone(), dir.join(n))).collect();
    out.push((modpack::MOD_FILE.into(), exe));
    Ok(out)
}

/// El exe del mod que se publica: el de número más alto en el nombre.
fn newest_mod(dir: &Path) -> Result<((u32, u32), PathBuf), String> {
    modpack::mod_exes(dir).into_iter().max().ok_or_else(|| "No hay ningún exe del mod con su versión en el nombre, como \"(mod v10.24).exe\", en la carpeta del juego.".into())
}

/// Huellas de cada archivo en los contenidos ya preparados; la última es la actual.
#[derive(Serialize, Deserialize)]
struct History {
    version: u32,
    files: BTreeMap<String, Vec<String>>,
}

impl History {
    fn path() -> PathBuf {
        data_dir().join("historial_contenido.json")
    }

    fn load() -> Result<Self, String> {
        match std::fs::read(Self::path()) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("No se pudo leer {}: {e}", Self::path().display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::first()),
            Err(e) => Err(format!("No se pudo leer {}: {e}", Self::path().display())),
        }
    }

    /// El contenido que va dentro de la app.
    fn first() -> Self {
        let files = modpack::embedded_hashes().iter().map(|(n, h)| (n.to_string(), vec![h.clone()])).collect();
        Self { version: modpack::CONTENT_VERSION, files }
    }

    /// Anota las huellas de ahora. Si algo cambió, es un contenido nuevo.
    fn update(&mut self, now: &[(String, u64, String)]) {
        let changed = now.iter().any(|(n, _, h)| self.files.get(n).and_then(|v| v.last()) != Some(h));
        if changed {
            self.version += 1;
            for (name, _, hash) in now {
                let seen = self.files.entry(name.clone()).or_default();
                seen.retain(|h| h != hash);
                seen.push(hash.clone());
            }
        }
    }
}

fn info(path: &Path, name: &str) -> Result<FileInfo, String> {
    let (size, sha256) = sha256_file(path).map_err(|e| format!("No se pudo leer {}: {e}", path.display()))?;
    Ok(FileInfo { name: name.into(), size, sha256 })
}

/// Busca el exe de un Windows en la carpeta del launcher y en las de dentro: "Reloaded Player v1.19….exe" con su marca.
fn find_exe(root: &Path, version: &str, platform: &str) -> Result<PathBuf, String> {
    let entries = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).collect::<Vec<_>>();
    let mut files = entries(root);
    for dir in files.clone().into_iter().filter(|p| p.is_dir()) {
        files.extend(entries(&dir));
    }
    // el que está abierto vale aunque se llame de otra forma
    let own = std::env::current_exe().ok().filter(|_| platform == PLATFORM && !cfg!(feature = "prueba_local"));
    files.splice(0..0, own.clone());
    let mark = mark_of(platform);
    let named = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        name.split_once(&format!("v{version}")).is_some_and(|(_, rest)| rest == ".exe" || rest.starts_with(" (")) && name.ends_with(".exe")
    };
    let has_mark = |p: &PathBuf| std::fs::read(p).is_ok_and(|b| b.windows(mark.len()).any(|w| w[0] == b'<' && w == mark));
    files
        .into_iter()
        .filter(|p| named(p) || Some(p) == own.as_ref())
        .find(has_mark)
        .ok_or_else(|| format!("Falta el launcher v{version} de {platform}. Ponlo en {} o en una carpeta de dentro, con \"v{version}\" en el nombre.", root.display()))
}

/// Arma la carpeta y devuelve dónde está.
pub fn prepare(game_dir: &Path, notes: &str, version: &str) -> Result<PathBuf, String> {
    let version = version.trim_start_matches('v');
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = exe.parent().unwrap();
    let exes = PLATFORMS.iter().map(|(id, name)| Ok((*id, *name, find_exe(root, version, id)?))).collect::<Result<Vec<_>, String>>()?;
    let mut history = History::load()?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let out = data_dir().join("publicar").join(format!("v{version} ({stamp})"));
    std::fs::create_dir_all(&out).map_err(|e| format!("No se pudo crear {}: {e}", out.display()))?;
    let result = build(game_dir, notes, version, &exes, &mut history, &out);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&out);
    }
    result?;
    // la carpeta del autor ya tiene este contenido: no hay que ofrecérselo
    write_json(&History::path(), &history)?;
    let mut records = Records::load();
    records.set(game_dir, history.version, []);
    records.save()?;
    Ok(out)
}

fn build(game_dir: &Path, notes: &str, version: &str, exes: &[(&str, &str, PathBuf)], history: &mut History, out: &Path) -> Result<(), String> {
    let mut now = Vec::new();
    let sources = content_files(game_dir)?;
    for (name, path) in &sources {
        let f = info(path, name)?;
        now.push((name.clone(), f.size, f.sha256));
    }
    let (major, minor) = newest_mod(game_dir)?.0;
    history.update(&now);
    let files = now.iter().map(|(path, size, sha)| {
        let old = history.files.get(path).map(|v| v.iter().filter(|h| *h != sha).cloned().collect()).unwrap_or_default();
        ManifestFile { path: path.clone(), size: *size, sha256: sha.clone(), old }
    });
    let manifest = Manifest { format: CONTENT_FORMAT, version: history.version, mod_exe: now.last().unwrap().0.clone(), mod_version: format!("{major}.{minor}"), files: files.collect() };

    let zip_path = out.join(CONTENT_FILE);
    let fail = |e: String| format!("No se pudo crear {CONTENT_FILE}: {e}");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).map_err(|e| fail(e.to_string()))?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file(MANIFEST, options).map_err(|e| fail(e.to_string()))?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest).map_err(|e| fail(e.to_string()))?).map_err(|e| fail(e.to_string()))?;
    for ((name, _, sha), (_, path)) in now.iter().zip(&sources) {
        let bytes = std::fs::read(path).map_err(|e| fail(e.to_string()))?;
        if crate::actualizar::sha256(&bytes) != *sha {
            return Err(fail(format!("{name} cambió mientras se preparaba")))
        }
        zip.start_file(name.as_str(), options).map_err(|e| fail(e.to_string()))?;
        zip.write_all(&bytes).map_err(|e| fail(e.to_string()))?;
    }
    zip.finish().map_err(|e| fail(e.to_string()))?;

    let mut launcher = LauncherInfo { version: version.into(), files: BTreeMap::new() };
    let mut sums = Vec::new();
    for (id, name, exe) in exes {
        let to = out.join(name);
        std::fs::copy(exe, &to).map_err(|e| format!("No se pudo copiar {}: {e}", exe.display()))?;
        let f = info(&to, name)?;
        sums.push((f.sha256.clone(), name.to_string()));
        launcher.files.insert(id.to_string(), f);
    }
    let content = ContentInfo { format: CONTENT_FORMAT, version: manifest.version, file: info(&zip_path, CONTENT_FILE)? };
    sums.push((content.file.sha256.clone(), CONTENT_FILE.into()));
    let release = Release { launcher, content, notes: notes.trim().replace("\r\n", "\n") };
    write_json(&out.join(INFO_FILE), &release)?;
    sums.push((info(&out.join(INFO_FILE), INFO_FILE)?.sha256, INFO_FILE.into()));
    let text: String = sums.iter().map(|(h, n)| format!("{h} *{n}\n")).collect();
    std::fs::write(out.join("SHA256SUMS.txt"), text).map_err(|e| format!("No se pudo crear SHA256SUMS.txt: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_contenido_de_la_carpeta_es_el_del_paquete() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Pokemon Reloaded 1.9.3.2");
        let files = content_files(&dir).unwrap();
        // el exe más nuevo de la carpeta es el que va dentro de la app
        assert_eq!(sha256_file(&files.last().unwrap().1).unwrap().1, modpack::embedded_hash(modpack::MOD_FILE).unwrap());
        let mut files: Vec<String> = files.into_iter().map(|f| f.0).collect();
        files.sort();
        let mut packed: Vec<&str> = modpack::embedded_hashes().keys().copied().collect();
        packed.sort();
        assert_eq!(files, packed);
        assert!(files.iter().all(|f| crate::actualizar::safe_path(f)));
    }

    #[test]
    fn el_contenido_sube_de_numero_solo_si_cambia() {
        let mut h = History::first();
        let same: Vec<_> = h.files.iter().map(|(n, v)| (n.clone(), 1, v[0].clone())).collect();
        h.update(&same);
        let first = modpack::CONTENT_VERSION;
        assert_eq!(h.version, first);
        let mut other = same.clone();
        other[0].2 = "nueva".into();
        h.update(&other);
        assert_eq!((h.version, h.files[&other[0].0].clone()), (first + 1, vec![same[0].2.clone(), "nueva".into()]));
        h.update(&other);
        assert_eq!(h.version, first + 1);
        h.update(&same);
        assert_eq!((h.version, h.files[&other[0].0].clone()), (first + 2, vec!["nueva".into(), same[0].2.clone()]));
    }
}
