//! Mods de la pestaña Mods: Dinamax y Tera, sacados de Pokémon Reloaded Online.
//! Cada mod se activa con su archivo marcador en data\mods del juego (igual que en el Online,
//! así las partidas son compatibles). El código va en res/mods/dinamax_tera.rpmod y el emulador
//! lo aplica al abrir el juego (opción --mod). El exe del juego no se toca.

use std::path::{Path, PathBuf};

static PAQUETE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dinamax_tera.rpmod"));

pub struct ModInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    marker: &'static str,
}

pub const MODS: [ModInfo; 2] = [
    ModInfo {
        id: "dinamax",
        name: "Dinamax y Gigamax",
        desc: "Con la Maximuñequera, la tecla de la Mega/Z lo activa una vez por combate (si no lleva megapiedra ni cristal Z). Más vida y ataques Max. El Caramelo Dinamax sube su nivel.",
        marker: "Pokémon Reloaded Online: mod Dinamax. Con este archivo en data\\mods el juego online activa el Dinamax.",
    },
    ModInfo {
        id: "tera",
        name: "Teracristalización",
        desc: "Con el Teraorbe (evento del lago del Bosque Cristalino, Isla Supernova, después del de los Ultraentes), la tecla de la Mega/Z cambia al teratipo una vez por combate. 50 Teralitos cambian el teratipo; se canjean por PB en la Cúpula.",
        marker: "Pokémon Reloaded Online: mod Tera. Con este archivo en data\\mods el juego online activa la teracristalización.",
    },
];

fn marker_path(game_dir: &Path, id: &str) -> PathBuf {
    game_dir.join("data").join("mods").join(format!("{id}.mod"))
}

pub fn enabled(game_dir: &Path, id: &str) -> bool {
    marker_path(game_dir, id).is_file()
}

pub fn any_enabled(game_dir: &Path) -> bool {
    MODS.iter().any(|m| enabled(game_dir, m.id))
}

pub fn set(game_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    let path = marker_path(game_dir, id);
    if on {
        let info = MODS.iter().find(|m| m.id == id).ok_or("mod desconocido")?;
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        // mismo contenido que el del Online, en Windows-1252 como el resto del juego
        let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(info.marker);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())
    } else if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// Nombres de archivo de un .zip, leídos del directorio central (no hace falta descomprimir).
fn zip_names(b: &[u8]) -> Vec<String> {
    let u16_at = |p: usize| b.get(p..p + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let u32_at = |p: usize| b.get(p..p + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let mut names = Vec::new();
    // fin del directorio central: firma 0x06054b50 cerca del final
    let start = b.len().saturating_sub(65_557);
    let Some(eocd) = (start..b.len().saturating_sub(21)).rev().find(|&p| u32_at(p) == Some(0x0605_4b50)) else {
        return names;
    };
    let (Some(count), Some(mut p)) = (u16_at(eocd + 10), u32_at(eocd + 16)) else { return names };
    for _ in 0..count {
        if u32_at(p) != Some(0x0201_4b50) {
            break;
        }
        let (Some(n), Some(x), Some(c)) = (u16_at(p + 28), u16_at(p + 30), u16_at(p + 32)) else { break };
        if let Some(name) = b.get(p + 46..p + 46 + n) {
            names.push(String::from_utf8_lossy(name).replace('\\', "/"));
        }
        p += 46 + n + x + c;
    }
    names
}

/// Importa un mod del Online (.zip) o su archivo marcador (.mod). Devuelve los mods activados.
pub fn import(game_dir: &Path, file: &Path) -> Result<Vec<&'static str>, String> {
    let names: Vec<String> = if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        zip_names(&std::fs::read(file).map_err(|e| e.to_string())?)
    } else {
        vec![file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()]
    };
    let mut done = Vec::new();
    for m in &MODS {
        let want = format!("{}.mod", m.id);
        if names.iter().any(|n| n.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case(&want))) {
            set(game_dir, m.id, true)?;
            done.push(m.name);
        }
    }
    if done.is_empty() {
        Err("Ese archivo no trae ningún mod que Reloaded Player conozca (Dinamax o Tera).".into())
    } else {
        Ok(done)
    }
}

/// El paquete de código de los mods.
pub fn package() -> &'static [u8] {
    PAQUETE
}

/// Deja el paquete de código en la carpeta de datos de la app y devuelve su ruta.
pub fn package_path() -> Result<PathBuf, String> {
    let path = crate::config::data_dir().join("mods").join("dinamax_tera.rpmod");
    if std::fs::read(&path).map(|b| b != PAQUETE).unwrap_or(true) {
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, PAQUETE).map_err(|e| e.to_string())?;
    }
    Ok(path)
}
