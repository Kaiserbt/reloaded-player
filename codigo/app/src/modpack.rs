//! Archivos del mod que van dentro de la app y se instalan en la carpeta del juego.
//! Solo se crean los que faltan: nunca se sobrescribe ni se borra nada, ni se tocan las partidas.
//! Es el contenido número CONTENT_VERSION; los siguientes llegan por la actualización (ver actualizar.rs).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const MOD_NAME: &str = "Proyecto Reloaded 1.9.3.2 (mod v10.22 Pokemon)";
/// Versión del mod que va dentro de la app.
pub const MOD_VERSION: (u32, u32) = (10, 22);
/// Número del contenido que va dentro de la app.
pub const CONTENT_VERSION: u32 = 1;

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
    dir.join(format!("{MOD_NAME}.exe"))
}

/// ¿La carpeta es de la versión 1.9.3.2, la del mod?
pub fn same_version(dir: &Path) -> bool {
    std::fs::read(dir.join("data/text/es/txt_dialog.dll")).map(|b| b == VERSION_TEXT).unwrap_or(false)
}

/// Versión del mod según el nombre del exe: "... (mod v10.22 Pokemon).exe" es (10, 22).
pub fn version_of(name: &str) -> Option<(u32, u32)> {
    let name = name.to_ascii_lowercase();
    let rest = name.strip_suffix(".exe")?.split_once("(mod v")?.1;
    let number = rest.split(|c: char| !c.is_ascii_digit() && c != '.').next()?;
    let mut parts = number.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// Los exe del mod que hay en la carpeta, con su versión.
pub fn mod_exes(dir: &Path) -> Vec<((u32, u32), PathBuf)> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.filter_map(|f| Some((version_of(&f.file_name().to_string_lossy())?, f.path()))).filter(|f| f.1.is_file()).collect()
}

/// ¿Hay en la carpeta un exe del mod igual o más nuevo que el de la app?
/// El exe es lo último que se instala: si está, lo demás también.
pub fn is_installed(dir: &Path) -> bool {
    mod_exes(dir).iter().any(|f| f.0 >= MOD_VERSION)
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

/// Instala lo que falte. Devuelve cuántos archivos creó.
pub fn install(dir: &Path) -> Result<usize, String> {
    let partidas = dir.join("data").join("partidas");
    std::fs::create_dir_all(&partidas).map_err(|e| format!("No se pudo crear {}: {}", partidas.display(), e))?;
    let entries = entries();
    let mut made = 0;
    for (name, first, count) in LIVEMAP {
        made += put(dir, name, || build_livemap(&entries[first..first + count], first))? as usize;
    }
    for (name, data) in &entries {
        made += put(dir, name, || data.to_vec())? as usize;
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
        assert_eq!(version_of("Proyecto Reloaded The Last Beta 1.9.3.2.exe"), None);
        assert_eq!(version_of(&format!("{MOD_NAME}.exe")), Some(MOD_VERSION));
        let d = temp("version");
        for (name, ok) in [("(mod v8.7)", false), ("(mod v10.9 Pokemon)", false), ("(mod v10.23 Pokemon)", true)] {
            std::fs::write(d.join(format!("Proyecto Reloaded 1.9.3.2 {name}.exe")), b"x").unwrap();
            assert_eq!(is_installed(&d), ok, "{name}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn instala_en_limpio_igual_que_el_original() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Pokemon Reloaded 1.9.3.2");
        let d = temp("limpio");
        assert!(!is_installed(&d) && !same_version(&d));
        std::fs::write(d.join("data/text/es/txt_dialog.dll"), VERSION_TEXT).unwrap();
        assert!(same_version(&d));
        let total = entries().len() + LIVEMAP.len();
        assert!(!entries().iter().any(|e| e.0.contains("partidas")));
        assert_eq!(install(&d).unwrap(), total);
        assert!(is_installed(&d) && d.join("data/partidas").is_dir());
        let mut names: Vec<String> = entries().iter().map(|e| e.0.to_string()).collect();
        names.extend(LIVEMAP.iter().map(|e| e.0.to_string()));
        for n in names {
            assert!(std::fs::read(d.join(&n)).unwrap() == std::fs::read(src.join(&n)).unwrap(), "{n}");
        }
        assert_eq!(install(&d).unwrap(), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn no_sobrescribe_y_completa_lo_que_falta() {
        let d = temp("parcial");
        std::fs::create_dir_all(d.join("data/partidas")).unwrap();
        for n in ["data/mod_guia.txt", "data/partidas/reloaded1.savc", "Original.exe"] {
            std::fs::write(d.join(n), b"mio").unwrap();
        }
        assert_eq!(install(&d).unwrap(), entries().len() + LIVEMAP.len() - 1);
        std::fs::remove_file(d.join("data/minimapas/5.png")).unwrap();
        assert_eq!(install(&d).unwrap(), 1);
        for n in ["data/mod_guia.txt", "data/partidas/reloaded1.savc", "Original.exe"] {
            assert_eq!(std::fs::read(d.join(n)).unwrap(), b"mio");
        }
        assert_eq!(std::fs::read_dir(d.join("data/partidas")).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
