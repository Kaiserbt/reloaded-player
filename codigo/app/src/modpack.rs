//! Archivos del mod que van dentro de la app y se instalan en la carpeta del juego.
//! Solo se crean los que faltan, y el exe del mod reemplaza a uno anterior publicado por nosotros (con copia).
//! Nada más se sobrescribe, ni se tocan las partidas.
//! Es el contenido número CONTENT_VERSION; los siguientes llegan por la actualización (ver actualizar.rs).

use crate::config::Game;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Nombre del mod en la biblioteca y de su exe. No lleva la versión: cada mod nuevo reemplaza al anterior.
pub const MOD_NAME: &str = "Pokemon Reloaded Mod";
pub const MOD_FILE: &str = "Pokemon Reloaded Mod.exe";
/// Versión del mod que va dentro de la app.
pub const MOD_VERSION: (u32, u32) = (10, 79);
/// Número del contenido que va dentro de la app. Solo sube cuando cambia algo de `data`: un exe del mod nuevo llega con
/// el launcher y se reconoce por su huella. Al instalarlo se da por puesto entero, pero de los archivos que ya estaban
/// solo se reemplaza el exe: si un contenido futuro cambia otros, `install` tiene que reemplazarlos también.
pub const CONTENT_VERSION: u32 = 19;
/// Aviso cuando no se puede cambiar el mod porque se está jugando.
pub const GAME_OPEN: &str = "El juego está abierto. Ciérralo para actualizar el mod: se reintentará al volver a abrir el launcher. No se cambió nada.";

/// Los exe del mod publicados antes que el de la app: versión, tamaño y huella. Son los únicos que se reemplazan
/// o se retiran sin preguntar. Al cambiar de mod, añadir aquí el que deja de ser el actual.
const PUBLISHED: [((u32, u32), u64, &str); 33] = [
    ((10, 22), 22815246, "ca0b45e2730a7315e3d56fa1390d9931e2aa3a0b11024a1783476fcd7a940762"),
    ((10, 24), 22818138, "5b484860b890f86f41721fb7c292a7df9288ce0c306d507e0673039b8adb28dc"),
    ((10, 25), 22819536, "3eb36fa6eabd7a928c9a278aace9ea34fa1f93465a89b03474b29528690eceea"),
    ((10, 40), 22831392, "cb91e9b1be5a799a3ecd610b348b6fee68998f4dbbf6ca65d9f445b1258eae16"),
    ((10, 41), 22837749, "167c1d5b0c89e758782fbc2aa8a547404ceeffe964d2d9a7cb58fa02b040a1cf"),
    ((10, 42), 22837757, "6ba7f061f3d766987a356bd9f8f21adcf16db5b819f26a4cf99465472ba0d6b3"),
    ((10, 43), 22837958, "7e0cc496951e66d1e7a21d0152f68d139d173f11d33a8c8583e2fe4e615947d9"),
    ((10, 44), 22839430, "b47eb4a89fcbe7f4b2642981d3aba90504a20821a176d5b4f811919039d7da47"),
    ((10, 45), 22843185, "7f4752a382ac094a1298d5d2e956afb4e91a49ef73766b69989489f5cd9115fa"),
    ((10, 46), 22846728, "5a08b7bd4b16ada3e46f66f33da3c42a2fac505370eef0f7916de824819fbce4"),
    ((10, 47), 22848613, "e7f2a41faca9a335d550efd2c7366f21701092c2779c082bb6ce876a1e315437"),
    ((10, 48), 22849940, "03d214187195b79b83a0a30d8332a31414f2d91be5510f24a991d50051c28f56"),
    ((10, 49), 22854485, "c166a24ed7fcd228428998f28cc7cc1f35e559400e4ec61ca50e3f6801da5e92"),
    ((10, 50), 22858703, "977393c3a7e9677cbc8cfdb6e1afcb15a8222189a96f06fc7eb0381f15ebfd0f"),
    ((10, 51), 22859427, "d15eef4d0c4c8b3fcb05d354733ad7a3240945faafbea3fd2019052af66c05dc"),
    ((10, 52), 22859431, "0a493f8b4fac536176101f6d420b03c50e5efa9fbd42d9ea6c79f7c08b0dabeb"),
    ((10, 53), 22859943, "5e6ff95d2f36d48ffc74dd467c5a0f5abe163b99b440049455170d1422f6d953"),
    ((10, 54), 22860397, "890b32400f75e82fde2aad6ac0702202606c3dcb6453cf4a709b15d04b5ce8eb"),
    ((10, 55), 22860399, "a5240f048aff054e04379ed9b18a9342546b19f0f739480b6ed4d8b27a50c5f4"),
    ((10, 56), 22862497, "d2f441226a5380a9e018fb062cce6ebb4dd656bda3c227706c16b7325ffd2596"),
    ((10, 57), 22863477, "348620b8279f5e2e9af0ade085b0638f86d740b85da8e19d2937ccf4d62d0275"),
    ((10, 58), 22867354, "fd48ca4ea0f79780d21da7a033c26acec419c079a5c10a5853fef5f3ea9b4794"),
    ((10, 59), 22868158, "c15fc9ecaf43d55b44ca4af949526ff3ed6bece05da628f50045090b5a4c25b7"),
    ((10, 60), 22868441, "c2f21c5a380f14771b41ec08f4ed7004de0b16a8db48143128418484f5b7d727"),
    ((10, 61), 22875254, "03b86a992b7d2c717b7417ca4cf33e332d665c56ed8fcb53b582297859acde03"),
    ((10, 62), 22876126, "3007eb840855dd0318653b436d85c40504eb57ded8c55fcc0cb8bdc2dcc7f12e"),
    ((10, 63), 22876319, "8f125adf9ace9362e81aef10dbe5c016339237a3ebcab52621b14a197c4c2ca9"),
    ((10, 64), 22876350, "5d2fe2b516e1e6addfaf5e9e818a6a019ac327f4c3b82a5e96df274299cb003a"),
    ((10, 65), 22879412, "699a2ec5a5bf11af90171253374253470e3a78f40c9f67b4fbcab27c56ede5a3"),
    ((10, 72), 22978613, "d4791cf949bae757cebd121dd41ee59507ae268718711c1bcca2521b5cd89454"),
    ((10, 76), 22990597, "acd3011e3f6de89cef6fee001fba14bab77870387ab3e70664bf6340719073e9"),
    ((10, 77), 22991342, "28a4ea692f3f9daf8671a91b1a002e5e073121cc834437f32b730d72a4457611"),
    ((10, 78), 22992554, "83b70c012454ae86795717f139e65a36d107020bc09f243dc2a90e950937eae0"),
];

/// Lo arma build.rs: cantidad, (largo del nombre, nombre, tamaño)... y después los datos seguidos.
static PACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/paquete.bin"));
/// Archivo de textos de la versión 1.9.3.2, para no instalar el mod sobre otra versión del juego.
static VERSION_TEXT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/version.bin"));

/// livemap_mapas\mapas_N.dat: primer mapa y cantidad. Son los mismos PNG de data\minimapas.
const LIVEMAP: [(&str, usize, usize); 3] = [
    ("livemap_mapas/mapas_1.dat", 0, 380),
    ("livemap_mapas/mapas_2.dat", 380, 242),
    ("livemap_mapas/mapas_3.dat", 622, 95),
];

/// Huella de los archivos del paquete que puede cambiar una actualización (todos menos los minimapas).
pub fn embedded_hashes() -> &'static HashMap<&'static str, String> {
    static HASHES: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        let files = entries().into_iter().filter(|e| !e.0.starts_with("data/minimapas/"));
        files.map(|(name, data)| (name, crate::actualizar::sha256(data))).collect()
    })
}

pub fn embedded_hash(name: &str) -> Option<&'static str> {
    embedded_hashes().get(name).map(String::as_str)
}

fn entries() -> Vec<(&'static str, &'static [u8])> {
    let mut pos = 0;
    let num = |pos: &mut usize| {
        let v = u32::from_le_bytes(PACK[*pos..*pos + 4].try_into().unwrap()) as usize;
        *pos += 4;
        v
    };
    let count = num(&mut pos);
    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        let n = num(&mut pos);
        let name = std::str::from_utf8(&PACK[pos..pos + n]).unwrap();
        pos += n;
        list.push((name, num(&mut pos)));
    }
    list.into_iter()
        .map(|(name, len)| {
            pos += len;
            (name, &PACK[pos - len..pos])
        })
        .collect()
}

/// El exe del mod completo que lleva la app.
pub fn embedded_exe() -> &'static [u8] {
    entries().into_iter().find(|e| e.0 == MOD_FILE).expect("el paquete no lleva el exe del mod").1
}

/// Formato LMPK: magia, cantidad, {id, posición, tamaño}... y los PNG seguidos.
fn build_livemap(maps: &[(&str, &[u8])], first: usize) -> Vec<u8> {
    let mut out = b"LMPK".to_vec();
    out.extend((maps.len() as u32).to_le_bytes());
    let mut offset = 8 + 12 * maps.len();
    for (i, (_, png)) in maps.iter().enumerate() {
        for v in [first + i, offset, png.len()] {
            out.extend((v as u32).to_le_bytes());
        }
        offset += png.len();
    }
    for (_, png) in maps {
        out.extend(*png);
    }
    out
}

pub fn mod_exe(dir: &Path) -> PathBuf {
    dir.join(MOD_FILE)
}

/// Versión de un exe publicado antes que el de la app, por su huella.
pub fn published(hash: &str) -> Option<(u32, u32)> {
    PUBLISHED.iter().find(|p| p.2 == hash).map(|p| p.0)
}

/// Versión del mod cuya huella empieza así: "10.24". También la del que lleva la app.
pub fn version_of_hash(start: &str) -> Option<String> {
    let current = (MOD_VERSION, embedded_hash(MOD_FILE).unwrap_or_default());
    let mut all = PUBLISHED.iter().map(|p| (p.0, p.2)).chain([current]);
    all.find(|(_, hash)| !start.is_empty() && hash.starts_with(start)).map(|((a, b), _)| format!("{a}.{b}"))
}

/// Huella de un exe. Se recuerda mientras el archivo no cambie: la biblioteca la pide en cada imagen.
pub fn exe_hash(path: &Path) -> Option<String> {
    type Seen = HashMap<PathBuf, (u64, SystemTime, String)>;
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let meta = path.metadata().ok().filter(|m| m.is_file())?;
    let time = meta.modified().ok()?;
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    if let Some((_, _, hash)) = seen.get(path).filter(|s| (s.0, s.1) == (meta.len(), time)) {
        return Some(hash.clone())
    }
    let (_, hash) = crate::actualizar::sha256_file(path).ok()?;
    seen.insert(path.into(), (meta.len(), time, hash.clone()));
    Some(hash)
}

/// Qué es el "Pokemon Reloaded Mod.exe" de una carpeta. Como el nombre no dice la versión, se sabe por la huella.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Installed {
    Missing,
    /// Uno publicado antes que el de la app.
    Old,
    /// El que va dentro de la app.
    Current,
    /// Lo puso una actualización de contenido y la app no lo conoce: es más nuevo.
    Newer,
    /// No es nuestro (o no se puede leer): no se toca.
    Foreign,
}

/// `updated`: huella del exe que puso la última actualización en esa carpeta (ver Records).
pub fn installed(dir: &Path, updated: Option<&str>) -> Installed {
    let path = mod_exe(dir);
    if !path.exists() {
        return Installed::Missing
    }
    match exe_hash(&path) {
        Some(h) if embedded_hash(MOD_FILE) == Some(&h) => Installed::Current,
        Some(h) if published(&h).is_some() => Installed::Old,
        Some(h) if updated == Some(&h) => Installed::Newer,
        _ => Installed::Foreign,
    }
}

/// ¿La carpeta es de la versión 1.9.3.2, la del mod?
pub fn same_version(dir: &Path) -> bool {
    std::fs::read(dir.join("data/text/es/txt_dialog.dll")).map(|b| b == VERSION_TEXT).unwrap_or(false)
}

/// Versión del mod según el nombre del exe: "... (mod v10.22 Pokemon).exe" es (10, 22).
pub fn version_of(name: &str) -> Option<(u32, u32)> {
    let name = name.to_ascii_lowercase();
    // el de desarrollo, "(mod v10.55 DEV).exe", no cuenta: no se reemplaza ni se publica
    if name.ends_with(" dev).exe") {
        return None
    }
    let rest = name.strip_suffix(".exe")?.split_once("(mod v")?.1;
    let number = rest.split(|c: char| !c.is_ascii_digit() && c != '.').next()?;
    let mut parts = number.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// Los exe del mod con la versión en el nombre (los de antes y los de desarrollo) que hay en la carpeta.
pub fn mod_exes(dir: &Path) -> Vec<((u32, u32), PathBuf)> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.filter_map(|f| Some((version_of(&f.file_name().to_string_lossy())?, f.path()))).filter(|f| f.1.is_file()).collect()
}

/// ¿Hay en la carpeta un exe del mod igual o más nuevo que el de la app?
/// El exe es lo último que se instala: si está, lo demás también.
pub fn is_installed(dir: &Path, updated: Option<&str>) -> bool {
    matches!(installed(dir, updated), Installed::Current | Installed::Newer) || mod_exes(dir).iter().any(|f| f.0 >= MOD_VERSION)
}

/// ¿La carpeta tiene ya el mod de la app, con cualquier nombre?
pub fn has_current(dir: &Path) -> bool {
    let named = mod_exes(dir).into_iter().filter(|f| f.0 == MOD_VERSION).map(|f| f.1);
    named.chain([mod_exe(dir)]).any(|p| exe_hash(&p).as_deref() == embedded_hash(MOD_FILE))
}

/// ¿Este juego de la biblioteca usa un mod que el de la app debe reemplazar?
pub fn is_outdated(game: &Game, updated: Option<&str>) -> bool {
    let name = game.exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if name.eq_ignore_ascii_case(MOD_FILE) {
        installed(&game.dir(), updated) == Installed::Old
    } else {
        // los que llevan el número, también el de la misma versión: pasan al nombre fijo
        version_of(&name).is_some_and(|v| v <= MOD_VERSION)
    }
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Los juegos de esa carpeta que usaban un mod con la versión en el nombre pasan a "Pokemon Reloaded Mod.exe" y
/// conservan sus copias de partidas (`id`). Si quedan repetidos, se queda el que tenga más copias según `backups`.
/// Quien importó aparte el exe original lo conserva. Devuelve si cambió algo.
pub fn use_mod(games: &mut Vec<Game>, selected: &mut Option<usize>, dir: &Path, version: (u32, u32), backups: impl Fn(&Game) -> usize) -> bool {
    let new = mod_exe(dir);
    let mut changed = false;
    for game in games.iter_mut().filter(|g| same_path(&g.dir(), dir)) {
        let current = game.exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if version_of(&current).is_some_and(|v| v <= version) {
            let id = game.backup_id();
            if Some(game.name.as_str()) == game.exe.file_stem().map(|s| s.to_string_lossy()).as_deref() {
                game.name = MOD_NAME.into();
            }
            (game.exe, game.id) = (new.clone(), Some(id));
            changed = true;
        }
    }
    if !changed {
        return false
    }
    let same: Vec<usize> = (0..games.len()).filter(|&i| same_path(&games[i].exe, &new)).collect();
    let keep = same.iter().copied().rev().max_by_key(|&i| backups(&games[i])).unwrap();
    if selected.is_some_and(|s| same.contains(&s)) {
        *selected = Some(keep);
    }
    for i in same.into_iter().rev().filter(|&i| i != keep) {
        games.remove(i);
        *selected = selected.map(|s| if s > i { s - 1 } else { s });
    }
    true
}

/// Aparta a `backup` los exe del mod publicados antes, si ya está el nuevo, no los usa ningún juego de la
/// biblioteca y no están abiertos. Los reconoce por su huella: ningún otro archivo se mueve. Devuelve cuántos.
pub fn retire_old(dir: &Path, games: &[Game], updated: Option<&str>, backup: &Path) -> Result<usize, String> {
    if !matches!(installed(dir, updated), Installed::Current | Installed::Newer) {
        return Ok(0)
    }
    let mut moved = 0;
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, name) = (file.path(), file.file_name());
        let size = file.metadata().map(|m| if m.is_file() { m.len() } else { 0 }).unwrap_or(0);
        if !name.to_string_lossy().to_lowercase().ends_with(".exe")
            || name.eq_ignore_ascii_case(MOD_FILE)
            || !PUBLISHED.iter().any(|p| p.1 == size)
            || !exe_hash(&path).is_some_and(|h| published(&h).is_some())
            || games.iter().any(|g| same_path(&g.exe, &path))
            || crate::actualizar::is_running(&path)
        {
            continue
        }
        let to = backup.join(&name);
        let copy = || -> std::io::Result<()> {
            std::fs::create_dir_all(backup)?;
            std::fs::write(backup.join("carpeta_original.txt"), dir.to_string_lossy().as_bytes())?;
            // la carpeta de datos puede estar en otro disco: entonces se copia, se comprueba y se quita
            std::fs::rename(&path, &to).or_else(|_| {
                std::fs::copy(&path, &to)?;
                if crate::actualizar::sha256_file(&to)?.1 != crate::actualizar::sha256_file(&path)?.1 {
                    return Err(std::io::Error::other("la copia no quedó igual"))
                }
                std::fs::remove_file(&path)
            })
        };
        copy().map_err(|e| format!("No se pudo apartar {}: {e}", path.display()))?;
        moved += 1;
    }
    Ok(moved)
}

/// Crea el archivo si no existe. Devuelve si lo creó.
fn put(dir: &Path, name: &str, data: impl FnOnce() -> Vec<u8>) -> Result<bool, String> {
    let path = dir.join(name);
    if path.exists() {
        return Ok(false)
    }
    let err = |e: std::io::Error| format!("No se pudo crear {}: {}", path.display(), e);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    // archivo temporal y renombrar: si se corta a medias no queda un archivo incompleto
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    if let Err(e) = std::fs::write(&tmp, data()).and_then(|_| std::fs::rename(&tmp, &path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err(e))
    }
    Ok(true)
}

/// Pone el exe del mod sobre uno anterior publicado, que antes se copia en `backup`.
fn replace_exe(dir: &Path, data: &[u8], backup: &Path) -> Result<(), String> {
    let path = mod_exe(dir);
    if crate::actualizar::is_running(&path) {
        return Err(GAME_OPEN.into())
    }
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(backup)?;
        std::fs::write(backup.join("carpeta_original.txt"), dir.to_string_lossy().as_bytes())?;
        std::fs::copy(&path, backup.join(MOD_FILE))?;
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, &path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("No se pudo poner el mod nuevo en {}: {e}", path.display())
    })
}

/// Pone el mod completo sobre un "Pokemon Reloaded Mod.exe" que no se reconoce, con copia previa en `backup`.
/// Solo cuando el jugador lo confirma.
pub fn install_over_foreign(dir: &Path, updated: Option<&str>, backup: &Path) -> Result<usize, String> {
    let mut made = 0;
    if installed(dir, updated) == Installed::Foreign {
        replace_exe(dir, embedded_exe(), backup)?;
        made = 1;
    }
    install(dir, updated, backup).map(|n| n + made)
}

/// Instala lo que falte y pone el exe del mod si hay uno anterior. Devuelve cuántos archivos escribió.
pub fn install(dir: &Path, updated: Option<&str>, backup: &Path) -> Result<usize, String> {
    let exe = installed(dir, updated);
    if exe == Installed::Foreign {
        return Err(format!("En {} ya hay un archivo \"{MOD_FILE}\" que no es el del mod. No se tocó: cámbiale el nombre o muévelo.", dir.display()))
    }
    let partidas = dir.join("data").join("partidas");
    std::fs::create_dir_all(&partidas).map_err(|e| format!("No se pudo crear {}: {}", partidas.display(), e))?;
    let entries = entries();
    let mut made = 0;
    for (name, first, count) in LIVEMAP {
        made += put(dir, name, || build_livemap(&entries[first..first + count], first))? as usize;
    }
    for (name, data) in &entries {
        if *name == MOD_FILE && exe == Installed::Old {
            replace_exe(dir, data, backup)?;
            made += 1;
        } else {
            made += put(dir, name, || data.to_vec())? as usize;
        }
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reloaded_player_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data/text/es")).unwrap();
        d
    }

    #[test]
    fn reconoce_la_version_por_el_nombre() {
        assert_eq!(version_of("Proyecto Reloaded 1.9.3.2 (mod v8.7).exe"), Some((8, 7)));
        assert_eq!(version_of("Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe"), Some((10, 22)));
        assert_eq!(version_of("Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).gmk"), None);
        assert_eq!(version_of("Proyecto Reloaded 1.9.3.2 (mod v10.55 DEV).exe"), None);
        assert_eq!(version_of("Proyecto Reloaded The Last Beta 1.9.3.2.exe"), None);
        assert!(version_of(MOD_FILE).is_none() && MOD_FILE == format!("{MOD_NAME}.exe"));
        let d = temp("version");
        for (name, ok) in [("(mod v8.7)", false), ("(mod v10.9 Pokemon)", false), ("(mod v10.22)", false), ("(mod v10.99 Pokemon)", true)] {
            std::fs::write(d.join(format!("Proyecto Reloaded 1.9.3.2 {name}.exe")), b"x").unwrap();
            assert_eq!(is_installed(&d, None), ok, "{name}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn instala_en_limpio_igual_que_el_original() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Pokemon Reloaded 1.9.3.2");
        let d = temp("limpio");
        assert!(!is_installed(&d, None) && !same_version(&d));
        std::fs::write(d.join("data/text/es/txt_dialog.dll"), VERSION_TEXT).unwrap();
        assert!(same_version(&d));
        let total = entries().len() + LIVEMAP.len();
        assert!(!entries().iter().any(|e| e.0.contains("partidas")));
        assert_eq!(install(&d, None, &d.join("copia")).unwrap(), total);
        assert!(installed(&d, None) == Installed::Current && has_current(&d) && d.join("data/partidas").is_dir());
        let mut names: Vec<String> = entries().iter().map(|e| e.0.to_string()).collect();
        names.extend(LIVEMAP.iter().map(|e| e.0.to_string()));
        for n in names {
            let from = if n == MOD_FILE { "../../mod/Proyecto Reloaded 1.9.3.2 (mod v10.79 Pokemon).exe" } else { &n };
            assert!(std::fs::read(d.join(&n)).unwrap() == std::fs::read(src.join(from)).unwrap(), "{n}");
        }
        assert_eq!(install(&d, None, &d.join("copia")).unwrap(), 0);
        assert!(!d.join("copia").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn no_sobrescribe_y_completa_lo_que_falta() {
        let d = temp("parcial");
        std::fs::create_dir_all(d.join("data/partidas")).unwrap();
        for n in ["data/mod_guia.txt", "data/partidas/reloaded1.savc", "Original.exe"] {
            std::fs::write(d.join(n), b"mio").unwrap();
        }
        assert_eq!(install(&d, None, &d.join("copia")).unwrap(), entries().len() + LIVEMAP.len() - 1);
        std::fs::remove_file(d.join("data/minimapas/5.png")).unwrap();
        assert_eq!(install(&d, None, &d.join("copia")).unwrap(), 1);
        for n in ["data/mod_guia.txt", "data/partidas/reloaded1.savc", "Original.exe"] {
            assert_eq!(std::fs::read(d.join(n)).unwrap(), b"mio");
        }
        assert_eq!(std::fs::read_dir(d.join("data/partidas")).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Un exe publicado antes, el de verdad.
    fn published_exe(version: &str) -> Vec<u8> {
        let name = format!("../Pokemon Reloaded 1.9.3.2/Proyecto Reloaded 1.9.3.2 (mod v{version} Pokemon).exe");
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
    }

    fn old_exe() -> Vec<u8> {
        published_exe("10.22")
    }

    #[test]
    fn los_exe_publicados_con_el_mismo_nombre_se_reemplazan() {
        for version in ["10.24", "10.25"] {
            let d = temp(&format!("reemplazo_{version}"));
            std::fs::write(d.join(MOD_FILE), published_exe(version)).unwrap();
            assert_eq!(installed(&d, None), Installed::Old, "{version}");
            assert!(install(&d, None, &d.join("copia")).unwrap() > 1);
            assert_eq!(installed(&d, None), Installed::Current);
            assert!(std::fs::read(d.join("copia").join(MOD_FILE)).unwrap() == published_exe(version));
            std::fs::remove_dir_all(&d).unwrap();
        }
    }

    #[test]
    fn el_exe_anterior_se_reemplaza_y_uno_ajeno_no() {
        let d = temp("reemplazo");
        let copy = d.join("copia");
        std::fs::write(d.join(MOD_FILE), old_exe()).unwrap();
        assert_eq!((installed(&d, None), is_installed(&d, None)), (Installed::Old, false));
        assert!(install(&d, None, &copy).unwrap() > 1);
        assert_eq!(installed(&d, None), Installed::Current);
        assert!(std::fs::read(copy.join(MOD_FILE)).unwrap() == old_exe());
        // uno que puso una actualización más nueva se queda; uno que no es nuestro no se toca y se avisa
        std::fs::write(d.join(MOD_FILE), b"otro").unwrap();
        let hash = crate::actualizar::sha256(b"otro");
        assert_eq!(installed(&d, Some(&hash)), Installed::Newer);
        assert_eq!(install(&d, Some(&hash), &copy).unwrap(), 0);
        assert_eq!(installed(&d, None), Installed::Foreign);
        assert!(install(&d, None, &copy).unwrap_err().contains("no es el del mod"));
        assert_eq!(std::fs::read(d.join(MOD_FILE)).unwrap(), b"otro");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn uno_no_reconocido_solo_se_reemplaza_a_peticion_y_con_copia() {
        let d = temp("forzar");
        let copy = d.join("copia");
        std::fs::write(d.join(MOD_FILE), b"alterado").unwrap();
        std::fs::create_dir_all(d.join("data/partidas")).unwrap();
        std::fs::write(d.join("data/partidas/reloaded1.savc"), b"mio").unwrap();
        assert!(install(&d, None, &copy).is_err() && !copy.exists());
        assert!(install_over_foreign(&d, None, &copy).unwrap() > 1);
        assert_eq!(installed(&d, None), Installed::Current);
        assert_eq!(std::fs::read(copy.join(MOD_FILE)).unwrap(), b"alterado");
        assert_eq!(std::fs::read(d.join("data/partidas/reloaded1.savc")).unwrap(), b"mio");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn la_biblioteca_pasa_al_mod_nuevo_sin_repetir() {
        let game = |name: &str, exe: &str, id: Option<&str>| Game { name: name.into(), exe: exe.into(), id: id.map(Into::into) };
        let old = "D:\\J\\Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe";
        let mut games = vec![
            game("Original", "D:\\J\\Original.exe", None),
            game("Mío", "D:\\J\\Proyecto Reloaded 1.9.3.2 (mod v8.7).exe", Some("a")),
            game("Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon)", old, None),
            game("Otra", "D:\\K\\Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe", None),
            game("Futuro", "D:\\J\\Proyecto Reloaded 1.9.3.2 (mod v10.99).exe", None),
        ];
        let id = games[2].backup_id();
        let outdated: Vec<bool> = games.iter().map(|g| is_outdated(g, None)).collect();
        assert_eq!(outdated, [false, true, true, true, false]);
        let mut selected = Some(3);
        let count = |g: &Game| if g.backup_id() == id { 5 } else { 1 };
        assert!(use_mod(&mut games, &mut selected, Path::new("d:\\j"), MOD_VERSION, count));
        let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Original", MOD_NAME, "Otra", "Futuro"]);
        assert_eq!((games[1].backup_id(), selected), (id.clone(), Some(2)));
        assert!(same_path(&games[1].exe, Path::new("D:\\J\\Pokemon Reloaded Mod.exe")) && games[0].exe.ends_with("Original.exe"));
        assert!(!use_mod(&mut games, &mut selected, Path::new("D:\\J"), MOD_VERSION, count));
    }

    #[test]
    fn aparta_solo_los_exe_publicados_que_nadie_usa() {
        let d = temp("apartar");
        let copy = d.join("copia");
        let (old, renamed) = (d.join("Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon).exe"), d.join("Juego viejo.exe"));
        // del mismo tamaño que el publicado, pero con otra huella
        let mut other = old_exe();
        other[1000] ^= 1;
        for (path, data) in [(&old, old_exe()), (&renamed, old_exe()), (&d.join("(mod v10.21).exe"), other), (&d.join("Original.exe"), b"x".to_vec())] {
            std::fs::write(path, data).unwrap();
        }
        let files = || std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.path().is_file()).count();
        assert_eq!(retire_old(&d, &[], None, &copy).unwrap(), 0, "aún no está el nuevo");
        std::fs::write(mod_exe(&d), entries().last().unwrap().1).unwrap();
        let used = [Game { name: "x".into(), exe: renamed.clone(), id: None }];
        assert_eq!(retire_old(&d, &used, None, &copy).unwrap(), 1);
        assert!(!old.exists() && renamed.exists() && files() == 4);
        assert!(std::fs::read(copy.join(old.file_name().unwrap())).unwrap() == old_exe());
        // abierto: Windows no lo deja escribir
        use std::os::windows::fs::OpenOptionsExt;
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&renamed).unwrap();
        assert_eq!(retire_old(&d, &[], None, &copy).unwrap(), 0);
        drop(lock);
        assert_eq!(retire_old(&d, &[], None, &copy).unwrap(), 1);
        assert_eq!(files(), 3);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
