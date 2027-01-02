//! Parches del exe del mod (formato y reglas en ../../PARCHES.md). Un parche solo cambia scripts de un exe
//! publicado antes: nunca toca `data`, partidas ni configuración. Si falla, se pone el exe completo que
//! lleva el launcher.

use crate::actualizar::{self, sha256};
use crate::modpack::{self, Installed};
use base64::Engine;
use serde::Deserialize;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Deserialize)]
pub struct Huella {
    pub version: String,
    pub sha256: String,
    pub tamano: u64,
}

#[derive(Clone, Deserialize)]
struct Cambio {
    /// Número del script en el exe.
    indice: usize,
    /// Bloque zlib nuevo, en base64.
    nuevo: String,
}

#[derive(Clone, Deserialize)]
pub struct Parche {
    pub base: Huella,
    pub destino: Huella,
    scripts: Vec<Cambio>,
}

/// Los que lleva el launcher (los genera herramientas_mod/generar_parche.py).
const PARCHES: [&str; 12] = [
    include_str!("../parches/parche_10.58_a_10.79.json"),
    include_str!("../parches/parche_10.59_a_10.79.json"),
    include_str!("../parches/parche_10.60_a_10.79.json"),
    include_str!("../parches/parche_10.61_a_10.79.json"),
    include_str!("../parches/parche_10.62_a_10.79.json"),
    include_str!("../parches/parche_10.63_a_10.79.json"),
    include_str!("../parches/parche_10.64_a_10.79.json"),
    include_str!("../parches/parche_10.65_a_10.79.json"),
    include_str!("../parches/parche_10.72_a_10.79.json"),
    include_str!("../parches/parche_10.76_a_10.79.json"),
    include_str!("../parches/parche_10.77_a_10.79.json"),
    include_str!("../parches/parche_10.78_a_10.79.json"),
];

fn parches() -> &'static [Parche] {
    static LIST: OnceLock<Vec<Parche>> = OnceLock::new();
    LIST.get_or_init(|| PARCHES.iter().map(|p| serde_json::from_str(p).expect("parche mal formado")).collect())
}

impl Huella {
    fn coincide(&self, data: &[u8]) -> bool {
        data.len() as u64 == self.tamano && sha256(data) == self.sha256
    }
}

/// El parche para el exe del mod de esa carpeta, si es una base conocida y lleva al exe que va en la app.
pub fn pendiente(dir: &Path) -> Option<&'static Parche> {
    let hash = modpack::exe_hash(&modpack::mod_exe(dir))?;
    parches().iter().find(|p| p.base.sha256 == hash && modpack::embedded_hash(modpack::MOD_FILE) == Some(p.destino.sha256.as_str()))
}

// ---------- el exe de GameMaker 8 ----------

fn u32_at(b: &[u8], p: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(p..p.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// Salta un bloque precedido por su largo.
fn skip(b: &[u8], p: usize) -> Option<usize> {
    p.checked_add(4)?.checked_add(u32_at(b, p)?)
}

/// Lista de assets: posición tras ella y (posición, largo) de cada bloque.
fn assets(b: &[u8], p: usize) -> Option<(usize, Vec<(usize, usize)>)> {
    let count = u32_at(b, p)?;
    let mut p = p + 4;
    let mut list = Vec::new();
    for _ in 0..count {
        let n = u32_at(b, p)?;
        list.push((p + 4, n));
        p = skip(b, p)?;
    }
    (p <= b.len()).then_some((p, list))
}

/// Bloque de cada script en los datos descifrados.
fn scripts(b: &[u8]) -> Option<Vec<(usize, usize)>> {
    let version = |p| (u32_at(b, p) == Some(800)).then_some(p + 4);
    let mut p = 4 + u32_at(b, 0)? * 4 + 24;
    // sin extensiones: el mod no lleva
    if u32_at(b, p)? != 700 || u32_at(b, p + 4)? != 0 {
        return None
    }
    p = assets(b, version(p + 8)?)?.0;
    let count = u32_at(b, version(p)?)?;
    p += 8;
    for _ in 0..2 * count {
        p = skip(b, p)?;
    }
    // sonidos, sprites, fondos, rutas y scripts
    let mut list = Vec::new();
    for _ in 0..5 {
        (p, list) = assets(b, version(p)?)?;
    }
    Some(list)
}

/// Cabecera (hasta el campo de largo), datos descifrados, tabla de cifrado y cola.
struct Exe<'a> {
    head: &'a [u8],
    plain: Vec<u8>,
    swap: [u8; 256],
    tail: &'a [u8],
}

/// Datos cifrados de un exe de GameMaker 8: posición de la tabla de cifrado, de los datos y su largo.
pub(crate) fn region_cifrada(b: &[u8]) -> Option<(usize, usize, usize)> {
    let mut p = u32_at(b, 0x144AC0)?;
    if u32_at(b, p)? != 1234321 || u32_at(b, p.checked_add(4)?)? != 800 {
        return None
    }
    p += 16;
    for _ in 0..3 {
        p = skip(b, p)?;
    }
    let (before, after) = (u32_at(b, p)?.checked_mul(4)?, u32_at(b, p + 4)?.checked_mul(4)?);
    let table = p.checked_add(8 + before)?;
    p = table.checked_add(256)?.checked_add(after)?;
    let n = u32_at(b, p)?;
    b.get(p + 4..(p + 4).checked_add(n)?).filter(|e| !e.is_empty())?;
    Some((table, p + 4, n))
}

impl<'a> Exe<'a> {
    fn open(b: &'a [u8]) -> Option<Self> {
        let (table, start, n) = region_cifrada(b)?;
        let swap: [u8; 256] = b.get(table..table + 256)?.try_into().ok()?;
        Some(Self { head: &b[..start - 4], plain: decrypt(&swap, &b[start..start + n]), swap, tail: &b[start + n..] })
    }

    fn build(&self, plain: Vec<u8>) -> Vec<u8> {
        let enc = encrypt(&self.swap, plain);
        [self.head, &(enc.len() as u32).to_le_bytes(), &enc, self.tail].concat()
    }
}

pub(crate) fn decrypt(swap: &[u8; 256], enc: &[u8]) -> Vec<u8> {
    let mut reverse = [0u8; 256];
    for (i, &v) in swap.iter().enumerate() {
        reverse[v as usize] = i as u8;
    }
    let mut d = enc.to_vec();
    for i in 1..d.len() {
        d[i] = reverse[enc[i] as usize].wrapping_sub(enc[i - 1]).wrapping_sub(i as u8);
    }
    for i in (0..d.len()).rev() {
        d.swap(i, i.saturating_sub(swap[i & 255] as usize));
    }
    d
}

pub(crate) fn encrypt(swap: &[u8; 256], mut d: Vec<u8>) -> Vec<u8> {
    for i in 0..d.len() {
        d.swap(i, i.saturating_sub(swap[i & 255] as usize));
    }
    for i in 1..d.len() {
        d[i] = swap[d[i].wrapping_add(d[i - 1]).wrapping_add(i as u8) as usize];
    }
    d
}

/// El exe que resulta de aplicar el parche, en memoria. Comprueba la base antes y el resultado después.
fn aplicar(base: &[u8], parche: &Parche) -> Result<Vec<u8>, String> {
    if !parche.base.coincide(base) {
        return Err(format!("el exe no es el del mod {}", parche.base.version))
    }
    let bad = || "el parche no encaja con el exe".to_string();
    let exe = Exe::open(base).ok_or_else(bad)?;
    let list = scripts(&exe.plain).ok_or_else(bad)?;
    let mut plain = Vec::with_capacity(exe.plain.len());
    let mut pos = 0;
    for c in &parche.scripts {
        let &(offset, len) = list.get(c.indice).ok_or_else(bad)?;
        let new = base64::engine::general_purpose::STANDARD.decode(&c.nuevo).map_err(|_| bad())?;
        // el largo va en los 4 bytes anteriores al bloque; los índices van en orden
        plain.extend_from_slice(exe.plain.get(pos..offset - 4).ok_or_else(bad)?);
        plain.extend((new.len() as u32).to_le_bytes());
        plain.extend(new);
        pos = offset + len;
    }
    plain.extend_from_slice(exe.plain.get(pos..).ok_or_else(bad)?);
    let out = exe.build(plain);
    if !parche.destino.coincide(&out) {
        return Err("el resultado no es el exe esperado".into())
    }
    Ok(out)
}

// ---------- en disco ----------

fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// Cambia `exe` (que contiene `base`) por `data`: copia previa, fichero temporal al lado y renombrar.
fn replace(exe: &Path, base: &[u8], data: &[u8], backup: &Path, write: &dyn Fn(&Path, &[u8]) -> std::io::Result<()>) -> Result<(), String> {
    let copy = backup.join(modpack::MOD_FILE);
    let save = || -> std::io::Result<()> {
        std::fs::create_dir_all(backup)?;
        std::fs::write(backup.join("carpeta_original.txt"), exe.parent().unwrap_or(Path::new(".")).to_string_lossy().as_bytes())?;
        write_file(&copy, base)?;
        if std::fs::read(&copy)? != base {
            return Err(std::io::Error::other("la copia no quedó igual"))
        }
        Ok(())
    };
    save().map_err(|e| {
        let _ = std::fs::remove_file(&copy);
        format!("no se pudo guardar la copia previa: {e}")
    })?;
    let mut temp = exe.as_os_str().to_owned();
    temp.push(".parche.tmp");
    let temp = Path::new(&temp);
    let put = || -> std::io::Result<()> {
        write(temp, data)?;
        if std::fs::read(temp)? != data {
            return Err(std::io::Error::other("lo escrito no quedó igual"))
        }
        std::fs::rename(temp, exe)
    };
    put().map_err(|e| {
        let _ = std::fs::remove_file(temp);
        format!("no se pudo escribir: {e}")
    })
}

/// Actualiza `exe` con el parche y, si falla, con el exe completo que da `complete`. Si el archivo no es la base,
/// no se toca. Devuelve None si bastó el parche, o por qué hubo que poner el completo.
fn update_exe(
    exe: &Path,
    parche: &Parche,
    backup: &Path,
    write: &dyn Fn(&Path, &[u8]) -> std::io::Result<()>,
    complete: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<Option<String>, String> {
    if actualizar::is_running(exe) {
        return Err(modpack::GAME_OPEN.into())
    }
    let base = std::fs::read(exe).map_err(|e| format!("No se pudo leer {}: {e}. No se cambió nada.", exe.display()))?;
    if !parche.base.coincide(&base) {
        return Err(format!("{} no es el exe del mod {}. No se cambió nada.", exe.display(), parche.base.version))
    }
    let Err(why) = aplicar(&base, parche).and_then(|data| replace(exe, &base, &data, backup, write)) else { return Ok(None) };
    let full = complete().and_then(|data| {
        if !parche.destino.coincide(&data) {
            return Err("el exe completo no es el esperado".into())
        }
        replace(exe, &base, &data, backup, write)
    });
    match full {
        Ok(()) => Ok(Some(why)),
        Err(e) => Err(format!(
            "No se pudo actualizar el mod: falló el parche ({why}) y también el exe completo ({e}). Sigues con el mod {}, sin cambios.",
            parche.base.version
        )),
    }
}

/// Como modpack::install, pero un exe con parche se actualiza con él. Devuelve los archivos escritos y,
/// si hubo que poner el exe completo, el aviso para el jugador.
pub fn install(dir: &Path, updated: Option<&str>, backup: &Path) -> Result<(usize, Option<String>), String> {
    let mut notice = None;
    let mut patched = 0;
    if modpack::installed(dir, updated) == Installed::Old {
        if let Some(parche) = pendiente(dir) {
            let complete = || Ok(modpack::embedded_exe().to_vec());
            notice = update_exe(&modpack::mod_exe(dir), parche, backup, &write_file, complete)?
                .map(|why| format!("El parche no se pudo aplicar ({why}); se puso el exe completo del launcher."));
            patched = 1;
        }
    }
    modpack::install(dir, updated, backup).map(|n| (n + patched, notice))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Un exe publicado, el de verdad.
    fn exe_of(version: &str) -> Vec<u8> {
        let name = format!("../Pokemon Reloaded 1.9.3.2/Proyecto Reloaded 1.9.3.2 (mod v{version} Pokemon).exe");
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(name)).unwrap()
    }

    fn parche(version: &str) -> &'static Parche {
        parches().iter().find(|p| p.base.version == version).unwrap()
    }

    /// Carpeta temporal con ese exe como exe del mod.
    fn game(name: &str, data: &[u8]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reloaded_parches_{}_{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(modpack::mod_exe(&d), data).unwrap();
        d
    }

    fn read(d: &Path) -> Vec<u8> {
        std::fs::read(modpack::mod_exe(d)).unwrap()
    }

    fn files(d: &Path) -> usize {
        std::fs::read_dir(d).unwrap().count()
    }

    fn no_complete() -> Result<Vec<u8>, String> {
        panic!("no debía usar el exe completo")
    }

    #[test]
    fn los_parches_van_de_exe_publicados_al_de_la_app() {
        for p in parches() {
            let (major, minor) = modpack::published(&p.base.sha256).expect("base sin publicar");
            assert_eq!(format!("{major}.{minor}"), p.base.version);
            assert_eq!(modpack::embedded_hash(modpack::MOD_FILE), Some(p.destino.sha256.as_str()));
            assert!(p.scripts.windows(2).all(|w| w[0].indice < w[1].indice));
        }
    }

    #[test]
    fn aplica_los_parches_y_guarda_la_base() {
        for version in ["10.58", "10.59", "10.60", "10.61", "10.62", "10.63", "10.64", "10.65", "10.72", "10.76", "10.77", "10.78"] {
            let base = exe_of(version);
            let d = game(&format!("aplica_{version}"), &base);
            let copy = d.join("copia");
            assert_eq!(update_exe(&modpack::mod_exe(&d), parche(version), &copy, &write_file, no_complete), Ok(None));
            let out = read(&d);
            assert_eq!(sha256(&out), "91e607f7e6c59759ad2f6b0793e4868dab9d0e58b3cd93210481b7e4637d94a9", "{version}");
            assert!(out == exe_of("10.79") && std::fs::read(copy.join(modpack::MOD_FILE)).unwrap() == base);
            assert_eq!(files(&d), 2, "sin temporales");
            std::fs::remove_dir_all(&d).unwrap();
        }
    }

    #[test]
    fn instalar_usa_el_parche() {
        let base = exe_of("10.59");
        let d = game("instalar", &base);
        assert!(pendiente(&d).is_some() && modpack::installed(&d, None) == Installed::Old);
        let (n, notice) = install(&d, None, &d.join("copia")).unwrap();
        assert!(n > 1 && notice.is_none() && pendiente(&d).is_none());
        assert_eq!(modpack::installed(&d, None), Installed::Current);
        assert!(std::fs::read(d.join("copia").join(modpack::MOD_FILE)).unwrap() == base);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn con_un_byte_cambiado_no_se_escribe_nada() {
        let mut base = exe_of("10.59");
        let last = base.len() - 100;
        base[last] ^= 1;
        assert!(aplicar(&base, parche("10.59")).unwrap_err().contains("no es el del mod"));
        let d = game("byte", &base);
        assert!(pendiente(&d).is_none());
        let e = update_exe(&modpack::mod_exe(&d), parche("10.59"), &d.join("copia"), &write_file, no_complete).unwrap_err();
        assert!(e.contains("No se cambió nada"), "{e}");
        assert!(read(&d) == base && files(&d) == 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn si_falla_la_escritura_queda_el_original() {
        let base = exe_of("10.59");
        let d = game("escritura", &base);
        // se corta a mitad del archivo, como un disco lleno
        let half = |path: &Path, data: &[u8]| {
            std::fs::write(path, &data[..data.len() / 2])?;
            Err(std::io::Error::other("disco lleno (simulado)"))
        };
        let offline = || Err("sin conexión (simulado)".to_string());
        let e = update_exe(&modpack::mod_exe(&d), parche("10.59"), &d.join("copia"), &half, offline).unwrap_err();
        assert!(e.contains("disco lleno") && e.contains("sin conexión") && e.contains("sin cambios"), "{e}");
        assert!(read(&d) == base && files(&d) == 2, "solo el exe y la copia");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Un parche cuyo resultado no cuadra: un script cambiado por el de otro.
    fn broken() -> Parche {
        let mut p = parche("10.59").clone();
        p.scripts[0].nuevo = p.scripts[1].nuevo.clone();
        p
    }

    #[test]
    fn si_falla_el_parche_se_pone_el_exe_completo() {
        let (base, full) = (exe_of("10.59"), exe_of("10.79"));
        let d = game("respaldo", &base);
        let exe = modpack::mod_exe(&d);
        // un exe completo que no es el esperado tampoco se pone
        let e = update_exe(&exe, &broken(), &d.join("copia"), &write_file, || Ok(b"otro".to_vec())).unwrap_err();
        assert!(e.contains("no es el exe esperado") && read(&d) == base, "{e}");
        // el respaldo de verdad: el que lleva el launcher
        assert!(modpack::embedded_exe() == &full[..]);
        let why = update_exe(&exe, &broken(), &d.join("copia"), &write_file, || Ok(modpack::embedded_exe().to_vec())).unwrap();
        assert!(why.unwrap().contains("no es el exe esperado"));
        assert!(read(&d) == full && std::fs::read(d.join("copia").join(modpack::MOD_FILE)).unwrap() == base);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
