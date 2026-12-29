//! Modo autor: arma la carpeta con todo lo que se sube a una versión de GitHub. No sube nada.

use crate::actualizar::{
    CONTENT_FILE, CONTENT_FORMAT, CONTENT_PATCHES_FILE, ContentInfo, ContentPatches, FileInfo, INFO_FILE, LauncherInfo, LauncherPatch, MANIFEST, Manifest, ManifestFile, PATCH_FORMAT,
    PATCH_LIST, PLATFORM, PLATFORMS, PatchEntry, Patches, Records, Release, good_file, launcher_patch_name, parse_version, sha256, sha256_file, unpack, write_json,
};
use crate::config::data_dir;
use crate::{diferencias, modpack};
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

    /// Anota las huellas de ahora. Si algo cambió, es un contenido nuevo. El exe del mod que lleva la app no cuenta:
    /// llega con el launcher, así que no hace falta que nadie descargue el contenido otra vez.
    fn update(&mut self, now: &[(String, u64, String)]) {
        let differs = |n: &str, h: &String| self.files.get(n).and_then(|v| v.last()) != Some(h);
        let own_exe = |n: &str, h: &str| n == modpack::MOD_FILE && modpack::embedded_hash(modpack::MOD_FILE) == Some(h);
        if now.iter().any(|(n, _, h)| differs(n, h) && !own_exe(n, h)) {
            self.version += 1;
        }
        if now.iter().any(|(n, _, h)| differs(n, h)) {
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

/// Versiones anteriores desde las que se preparan parches.
const PATCH_FROM: usize = 3;
/// Los archivos que ocupan esto o menos se publican siempre enteros.
const SMALL: usize = 64 * 1024;

/// Las últimas versiones anteriores a `version` que se prepararon en `root` y cuyo launcher ya entiende parches, la
/// más nueva primero. De cada una vale la última carpeta que se preparó. Si no fue esa la que se publicó, el parche
/// no encajará y el jugador descargará completo.
fn previous(root: &Path, version: &str) -> Vec<(PathBuf, Release)> {
    let mut found: Vec<(Vec<u32>, String, PathBuf, Release)> = Vec::new();
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten().map(|f| f.path()) {
        let Some(release) = std::fs::read(dir.join(INFO_FILE)).ok().and_then(|b| serde_json::from_slice::<Release>(&b).ok()) else { continue };
        let Some(v) = parse_version(&release.launcher.version) else { continue };
        if release.patches.format == PATCH_FORMAT && Some(&v) < parse_version(version).as_ref() {
            // la fecha va en el nombre: "v1.27 (2026-12-29 10.00.00)"
            found.push((v, dir.file_name().unwrap_or_default().to_string_lossy().into_owned(), dir, release));
        }
    }
    found.sort_by(|a, b| (&b.0, &b.1).cmp(&(&a.0, &a.1)));
    found.dedup_by(|a, b| a.0 == b.0);
    found.into_iter().take(PATCH_FROM).map(|f| (f.2, f.3)).collect()
}

/// Un archivo de una versión anterior, si sigue siendo el que se anunció.
fn published_file(dir: &Path, f: &FileInfo) -> Option<PathBuf> {
    let path = dir.join(&f.name);
    (good_file(f, &f.name) && info(&path, &f.name).is_ok_and(|now| now == *f)).then_some(path)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("No se pudo leer {}: {e}", path.display()))
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("No se pudo crear {}: {e}", path.display()))
}

/// Los parches de cada launcher anterior al nuevo, en `out`.
fn launcher_patches(launcher: &LauncherInfo, previous: &[(PathBuf, Release)], out: &Path) -> Result<BTreeMap<String, Vec<LauncherPatch>>, String> {
    let mut all = BTreeMap::new();
    for (platform, new_info) in &launcher.files {
        let new = read(&out.join(&new_info.name))?;
        let mut list = Vec::new();
        for (dir, old) in previous {
            let Some((old_info, path)) = old.launcher.files.get(platform).and_then(|f| Some((f, published_file(dir, f)?))) else { continue };
            let patch = diferencias::crear(&read(&path)?, &new)?;
            // si casi no ahorra, mejor el archivo completo
            if patch.len() as u64 >= new_info.size / 2 {
                continue
            }
            let name = launcher_patch_name(platform, &old.launcher.version);
            write(&out.join(&name), &patch)?;
            list.push(LauncherPatch { from: old.launcher.version.clone(), base: old_info.sha256.clone(), file: info(&out.join(&name), &name)? });
        }
        all.insert(platform.clone(), list);
    }
    Ok(all)
}

/// CONTENT_PATCHES_FILE con lo que cambió del contenido desde las versiones anteriores: cada archivo como parche
/// o entero, lo que pese menos.
fn content_patches(manifest: &Manifest, sources: &[(String, PathBuf)], previous: &[(PathBuf, Release)], out: &Path) -> Result<Option<ContentPatches>, String> {
    let work = out.join("anteriores");
    let mut olds: Vec<(Manifest, PathBuf)> = Vec::new();
    for (i, (dir, old)) in previous.iter().enumerate() {
        let c = &old.content;
        if c.format == CONTENT_FORMAT && c.version < manifest.version && let Some(zip) = published_file(dir, &c.file) {
            let to = work.join(i.to_string());
            olds.push((unpack(&zip, &to, c.version)?, to));
        }
    }
    let Some(since) = olds.iter().map(|o| o.0.version).min() else { return Ok(None) };
    let fail = |e: String| format!("No se pudo crear {CONTENT_PATCHES_FILE}: {e}");
    let (mut whole, mut list, mut patches) = (Vec::new(), Vec::<PatchEntry>::new(), Vec::new());
    for (f, (_, source)) in manifest.files.iter().zip(sources) {
        let before: Vec<_> = olds.iter().map(|(m, dir)| m.files.iter().find(|o| o.path == f.path).map(|o| (o.sha256.clone(), dir.join(&o.path)))).collect();
        if before.iter().all(|b| b.as_ref().is_some_and(|b| b.0 == f.sha256)) {
            continue
        }
        let new = read(source)?;
        let mut bases: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (hash, path) in before.iter().flatten().filter(|b| b.0 != f.sha256) {
            if !bases.contains_key(hash) {
                bases.insert(hash.clone(), diferencias::crear(&read(path)?, &new)?);
            }
        }
        let added = before.iter().any(|b| b.is_none());
        let size = diferencias::comprimido(&new);
        // lo pequeño va entero: así también le sirve a quien haya cambiado ese archivo por su cuenta
        if added || size <= SMALL || bases.values().map(|p| p.len()).sum::<usize>() >= size {
            whole.push((f.path.clone(), new));
            continue
        }
        for (base, patch) in bases {
            let name = format!("{}.parche", list.len() + 1);
            list.push(PatchEntry { path: f.path.clone(), base, file: FileInfo { name: name.clone(), size: patch.len() as u64, sha256: sha256(&patch) } });
            patches.push((name, patch));
        }
    }
    std::fs::remove_dir_all(&work).map_err(|e| fail(e.to_string()))?;

    let json = |v: serde_json::Result<Vec<u8>>| v.map_err(|e| fail(e.to_string()));
    let lists = [(MANIFEST.to_string(), json(serde_json::to_vec(manifest))?), (PATCH_LIST.to_string(), json(serde_json::to_vec_pretty(&list))?)];
    let path = out.join(CONTENT_PATCHES_FILE);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).map_err(|e| fail(e.to_string()))?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in lists.into_iter().chain(whole).chain(patches) {
        zip.start_file(name, options).map_err(|e| fail(e.to_string()))?;
        zip.write_all(&data).map_err(|e| fail(e.to_string()))?;
    }
    zip.finish().map_err(|e| fail(e.to_string()))?;
    Ok(Some(ContentPatches { since, file: info(&path, CONTENT_PATCHES_FILE)? }))
}

/// Arma la carpeta y devuelve dónde está.
pub fn prepare(game_dir: &Path, notes: &str, version: &str) -> Result<PathBuf, String> {
    let version = version.trim_start_matches('v');
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = exe.parent().unwrap();
    let exes = PLATFORMS.iter().map(|(id, name)| Ok((*id, *name, find_exe(root, version, id)?))).collect::<Result<Vec<_>, String>>()?;
    let mut history = History::load()?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let done = data_dir().join("publicar");
    let previous = previous(&done, version);
    let out = done.join(format!("v{version} ({stamp})"));
    std::fs::create_dir_all(&out).map_err(|e| format!("No se pudo crear {}: {e}", out.display()))?;
    let result = build(game_dir, notes, version, &exes, &mut history, &previous, &out);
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

fn build(game_dir: &Path, notes: &str, version: &str, exes: &[(&str, &str, PathBuf)], history: &mut History, previous: &[(PathBuf, Release)], out: &Path) -> Result<(), String> {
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
    let patches = Patches { format: PATCH_FORMAT, launcher: launcher_patches(&launcher, previous, out)?, content: content_patches(&manifest, &sources, previous, out)? };
    let files = patches.launcher.values().flatten().map(|p| &p.file).chain(patches.content.iter().map(|c| &c.file));
    sums.extend(files.map(|f| (f.sha256.clone(), f.name.clone())));
    let release = Release { launcher, content, notes: notes.trim().replace("\r\n", "\n"), patches };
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

    /// De punta a punta sin red: se arman dos versiones y un juego con la primera pasa a la segunda solo con los parches.
    #[test]
    fn arma_parches_que_actualizan_un_juego() {
        use crate::actualizar::{apply, content_from_patches};
        let root = std::env::temp_dir().join(format!("reloaded_publicar_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |p: PathBuf, data: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        let noise = |seed: u64, n: usize| -> Vec<u8> {
            let mut x = seed;
            let next = || {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (x >> 40) as u8
            };
            std::iter::repeat_with(next).take(n).collect()
        };
        let author = root.join("autor");
        for sub in ["pkmnbattle", "pkmn", "pkmn_shiny", "audio/grito", "fakemon", "objetos_nuevos"] {
            std::fs::create_dir_all(author.join("data").join(sub)).unwrap();
        }
        let sprite = "data/pkmnbattle/P5001_1.gmspr";
        let base: Vec<(&str, Vec<u8>)> = vec![
            ("data/fakemon/5001.ini", b"uno".to_vec()),
            (sprite, noise(1, 80_000)),
            ("data/mod_guia.txt", b"guia".to_vec()),
            ("data/objetos_nuevos.txt", b"objetos".to_vec()),
            ("data/tienda_pb.txt", b"tienda".to_vec()),
        ];
        let named = |v: &str| author.join(format!("Proyecto Reloaded 1.9.3.2 (mod v{v} Pokemon).exe"));
        for (n, d) in &base {
            put(author.join(n), d);
        }
        let exe1 = noise(2, 200_000);
        let exe2 = [&exe1[..90_000], b"cambio", &exe1[90_000..]].concat();
        put(named("90.1"), &exe1);

        let player = root.join("jugador");
        for (n, d) in &base {
            put(player.join(n), d);
        }
        put(player.join(modpack::MOD_FILE), &exe1);
        put(player.join("data/partidas/reloaded1.savc"), b"partida");

        let mut history = History::first();
        let (published, launcher1) = (root.join("publicar"), noise(3, 300_000));
        let launcher2 = [&launcher1[1000..], &noise(4, 500)].concat();
        let mut make = |version: &str, launcher: &[u8]| {
            let exe = root.join("l.exe");
            put(exe.clone(), launcher);
            let exes: Vec<_> = PLATFORMS.iter().map(|(id, name)| (*id, *name, exe.clone())).collect();
            let out = published.join(format!("v{version} (fecha)"));
            std::fs::create_dir_all(&out).unwrap();
            build(&author, "notas", version, &exes, &mut history, &previous(&published, version), &out).unwrap();
            let release: Release = serde_json::from_slice(&std::fs::read(out.join(INFO_FILE)).unwrap()).unwrap();
            (out, release)
        };
        let (_, first) = make("90.1", &launcher1);
        assert!(first.patches.content.is_none() && first.patches.launcher.values().all(|l| l.is_empty()));

        // cambia el mod, un sprite y un texto, y entra un Fakemon nuevo
        put(named("90.2"), &exe2);
        let mut art = base[1].1.clone();
        art[500] ^= 1;
        put(author.join(sprite), &art);
        put(author.join("data/mod_guia.txt"), b"guia nueva");
        put(author.join("data/fakemon/5002.ini"), b"dos");
        put(author.join("data/pkmn/5002.gif"), &noise(5, 5000));
        let (out, second) = make("90.2", &launcher2);
        assert!(!out.join("anteriores").exists());

        let patches = second.patches.content.unwrap();
        assert_eq!((patches.since, second.content.version), (first.content.version, first.content.version + 1));
        assert!(patches.file.size < 20_000 && second.content.file.size > 200_000, "{}", patches.file.size);
        for (id, _) in PLATFORMS {
            let p = &second.patches.launcher[id][0];
            assert!(p.from == "90.1" && p.file.size < 3000 && p.base == first.launcher.files[id].sha256);
            assert!(diferencias::aplicar(&launcher1, &std::fs::read(out.join(&p.file.name)).unwrap()).unwrap() == launcher2);
        }
        let sums = std::fs::read_to_string(out.join("SHA256SUMS.txt")).unwrap();
        assert_eq!(sums.lines().count(), std::fs::read_dir(&out).unwrap().count() - 1);

        let mut records = Records::default();
        records.set(&player, first.content.version, []);
        let zip = out.join(CONTENT_PATCHES_FILE);
        let content = |work: &str| content_from_patches(&zip, second.content.version, &[player.clone()], &records, &root.join(work));
        // lo que cambió el jugador y no trae novedades se queda como está
        put(player.join("data/tienda_pb.txt"), b"mia");
        let c = content("t1").unwrap();
        assert_eq!(c.plans[0].changes.len(), 5);
        // si cambió uno que sí trae novedades, se le pregunta sin tener que descargar completo
        put(player.join("data/mod_guia.txt"), b"guia mia");
        let own: Vec<_> = content("t4").unwrap().plans.remove(0).changes.into_iter().filter(|c| c.own).map(|c| c.file.path).collect();
        assert_eq!(own, ["data/mod_guia.txt"]);
        put(player.join("data/mod_guia.txt"), b"guia");
        // un archivo que falta, o un exe que no es el publicado, no se puede completar con parches
        std::fs::remove_file(player.join("data/objetos_nuevos.txt")).unwrap();
        assert!(content("t2").err().unwrap().contains("objetos_nuevos"));
        put(player.join("data/objetos_nuevos.txt"), b"objetos");
        put(player.join(modpack::MOD_FILE), b"otro");
        assert!(content("t3").err().unwrap().contains(modpack::MOD_FILE));
        put(player.join(modpack::MOD_FILE), &exe1);

        assert_eq!(apply(&root.join("t1/contenido"), &c.plans[0], true, &root.join("copia")).unwrap(), 5);
        for (n, path) in content_files(&author).unwrap() {
            let mine = std::fs::read(player.join(&n)).unwrap();
            assert!(if n == "data/tienda_pb.txt" { mine == b"mia" } else { mine == std::fs::read(path).unwrap() }, "{n}");
        }
        assert_eq!(std::fs::read(player.join("data/partidas/reloaded1.savc")).unwrap(), b"partida");
        assert!(std::fs::read(root.join("copia").join(modpack::MOD_FILE)).unwrap() == exe1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn el_contenido_sube_de_numero_solo_si_cambia() {
        let mut h = History::first();
        let same: Vec<_> = h.files.iter().map(|(n, v)| (n.clone(), 1, v[0].clone())).collect();
        h.update(&same);
        let first = modpack::CONTENT_VERSION;
        assert_eq!(h.version, first);
        let mut other = same.clone();
        other.sort_by_key(|f| f.0 == modpack::MOD_FILE);
        other[0].2 = "nueva".into();
        h.update(&other);
        assert_eq!((h.version, h.files[&other[0].0].clone()), (first + 1, vec![same.iter().find(|f| f.0 == other[0].0).unwrap().2.clone(), "nueva".into()]));
        h.update(&other);
        assert_eq!(h.version, first + 1);
        h.update(&same);
        let before = same.iter().find(|f| f.0 == other[0].0).unwrap().2.clone();
        assert_eq!((h.version, h.files[&other[0].0].clone()), (first + 2, vec!["nueva".into(), before]));
        // solo el exe del mod de la app: se anota la huella y el número no sube
        let mut h = History::first();
        h.files.insert(modpack::MOD_FILE.into(), vec!["anterior".into()]);
        h.update(&same);
        let ours = modpack::embedded_hash(modpack::MOD_FILE).unwrap().to_string();
        assert_eq!((h.version, h.files[modpack::MOD_FILE].clone()), (first, vec!["anterior".into(), ours]));
    }
}
