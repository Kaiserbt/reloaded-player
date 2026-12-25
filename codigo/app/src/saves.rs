//! Partidas de Pokémon Reloaded y copias de seguridad.
//!
//! Partida del slot N (en `data\partidas`): `reloadedN.nfo/.savc/.data`, su copia `_bk`,
//! los archivos del mod `mod_extraN.txt`, `mod_guiaN.txt`, `ciclo_autoN.txt`, `ciclo_respaldoN.txt`
//! y las copias propias del juego en `respaldos\reloadedN.*`.
//! Los slots 97 a 99 son autoguardados del mod.

use crate::config::{data_dir, Game};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Slot {
    pub number: u32,
    pub name: String,
    pub seen: String,
    pub caught: String,
    pub location: String,
    pub date: String,
    pub modified: String,
}

impl Slot {
    pub fn is_auto(&self) -> bool {
        self.number >= 97
    }
}

fn decode(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned()
}

fn fmt_time(t: std::time::SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%d/%m/%Y %H:%M").to_string()
}

fn fmt_date(raw: &str) -> String {
    let raw = raw.trim();
    if raw.len() == 8 && raw.chars().all(|c| c.is_ascii_digit()) {
        format!("{}/{}/{}", &raw[6..8], &raw[4..6], &raw[0..4])
    } else {
        raw.to_string()
    }
}

/// Lee los slots que tengan un archivo `reloadedN.nfo`.
pub fn list_slots(dir: &Path) -> Vec<Slot> {
    let mut slots = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return slots };
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().into_owned();
        let Some(num) = fname.strip_prefix("reloaded").and_then(|s| s.strip_suffix(".nfo")) else { continue };
        let Ok(number) = num.parse::<u32>() else { continue };
        let text = std::fs::read(entry.path()).map(|b| decode(&b)).unwrap_or_default();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let get = |i: usize| lines.get(i).copied().unwrap_or("").to_string();
        let modified = std::fs::metadata(dir.join(format!("reloaded{}.savc", number)))
            .and_then(|m| m.modified())
            .map(fmt_time)
            .unwrap_or_default();
        slots.push(Slot {
            number,
            name: get(0),
            seen: get(1),
            caught: get(2),
            location: get(3),
            date: fmt_date(&get(6)),
            modified,
        });
    }
    slots.sort_by_key(|s| s.number);
    slots
}

/// ¿Pertenece este archivo (nombre sin carpeta) al slot N?
fn belongs_to_slot(fname: &str, n: u32) -> bool {
    let f = fname.to_ascii_lowercase();
    let prefixes = [
        format!("reloaded{}.", n),
        format!("reloaded{}_bk.", n),
        format!("mod_extra{}.", n),
        format!("mod_guia{}.", n),
        format!("ciclo_auto{}.", n),
        format!("ciclo_respaldo{}.", n),
    ];
    prefixes.iter().any(|p| f.starts_with(p.as_str()))
}

#[derive(Clone)]
pub struct Backup {
    pub path: PathBuf,
    pub label: String,
    pub is_auto: bool,
}

pub fn backups_dir(game: &Game) -> PathBuf {
    data_dir().join("copias").join(game.backup_id())
}

fn copy_dir(from: &Path, to: &Path, filter: &dyn Fn(&Path, &str) -> bool) -> std::io::Result<usize> {
    let mut count = 0;
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let src = entry.path();
        let dst = to.join(&name);
        if entry.file_type()?.is_dir() {
            count += copy_dir(&src, &dst, filter)?;
        } else if filter(&src, &name) {
            std::fs::copy(&src, &dst)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Copia toda la carpeta `partidas` a una copia nueva. Devuelve la carpeta creada.
pub fn create_backup(game: &Game, kind: &str) -> Result<PathBuf, String> {
    let src = game.saves_dir();
    if !src.is_dir() {
        return Err(format!("No existe la carpeta de partidas: {}", src.display()))
    }
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let mut dst = backups_dir(game).join(format!("{}_{}", stamp, kind));
    let mut i = 2;
    while dst.exists() {
        dst = backups_dir(game).join(format!("{}_{}_{}", stamp, kind, i));
        i += 1;
    }
    copy_dir(&src, &dst, &|_, _| true).map_err(|e| format!("No se pudo copiar: {}", e))?;
    Ok(dst)
}

pub fn list_backups(game: &Game) -> Vec<Backup> {
    let mut list: Vec<Backup> = std::fs::read_dir(backups_dir(game))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_auto = name.contains("_auto");
            // 2026-12-13_01-30-00_tipo -> 13/12/2026 01:30:00 (tipo)
            let label = match (name.get(0..10), name.get(11..19), name.get(20..)) {
                (Some(d), Some(t), rest) => {
                    let d: Vec<&str> = d.split('-').collect();
                    let kind = match rest.unwrap_or("") {
                        k if k.starts_with("auto") => "automática",
                        k if k.starts_with("antes") => "antes de restaurar",
                        _ => "manual",
                    };
                    if d.len() == 3 {
                        format!("{}/{}/{} {} ({})", d[2], d[1], d[0], t.replace('-', ":"), kind)
                    } else {
                        name.clone()
                    }
                },
                _ => name.clone(),
            };
            Backup { path: e.path(), label, is_auto }
        })
        .collect();
    list.sort_by(|a, b| b.path.cmp(&a.path)); // más recientes primero
    list
}

/// Borra las copias automáticas más antiguas si hay más de `max`.
pub fn prune_auto_backups(game: &Game, max: usize) {
    if max == 0 {
        return
    }
    let autos: Vec<Backup> = list_backups(game).into_iter().filter(|b| b.is_auto).collect();
    for old in autos.iter().skip(max) {
        let _ = std::fs::remove_dir_all(&old.path);
    }
}

/// Restaura una copia sobre la carpeta de partidas. `slot = None` restaura todo.
/// Antes guarda el estado actual en una copia "antes de restaurar".
/// No borra archivos que no estén en la copia.
pub fn restore_backup(game: &Game, backup: &Backup, slot: Option<u32>) -> Result<usize, String> {
    create_backup(game, "antes")?;
    let dst = game.saves_dir();
    let filter = move |_: &Path, name: &str| match slot {
        Some(n) => belongs_to_slot(name, n),
        None => true,
    };
    copy_dir(&backup.path, &dst, &filter).map_err(|e| format!("No se pudo restaurar: {}", e))
}

/// Slots presentes en una copia.
pub fn slots_in_backup(backup: &Backup) -> Vec<Slot> {
    list_slots(&backup.path)
}

// ---------- estados rápidos del emulador (Ctrl+S/Ctrl+L y Ctrl+1..5/Alt+1..5) ----------

pub fn states_dir(game: &Game) -> PathBuf {
    // un estado solo sirve con el exe que lo guardó, y el del mod cambia sin cambiar de nombre: se añade su huella
    let mut id = game.exe_id();
    if game.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(crate::modpack::MOD_FILE)) {
        if let Some(hash) = crate::modpack::exe_hash(&game.exe) {
            id = format!("{id}_{}", &hash[..8]);
        }
    }
    data_dir().join("estados").join(id)
}

/// Un archivo de estado rápido, con su descripción para mostrarlo.
#[derive(Clone)]
pub struct StateFile {
    pub path: PathBuf,
    pub what: String,
    /// Miniatura de la pantalla, si la tiene (se sube a la ventana al mostrarla).
    pub picture: Option<eframe::egui::ColorImage>,
    pub texture: Option<eframe::egui::TextureHandle>,
    pub modified: String,
    pub size_mb: f64,
}

pub fn list_states(game: &Game) -> Vec<StateFile> {
    let dir = states_dir(game);
    let mut names = vec![("estado".to_string(), "Estado de Ctrl+S (Ctrl+L lo carga)".to_string())];
    for n in 1..=5 {
        names.push((format!("estado_{}", n), format!("Estado {} (Alt+{} lo carga)", n, n)));
    }
    names.push(("antes_de_cargar".into(), "Cómo estaba el juego antes de cargar el último estado".into()));
    names.push(("estado_anterior".into(), "El estado que había antes del último Ctrl+S".into()));
    for n in 1..=5 {
        names.push((format!("estado_{}_anterior", n), format!("El estado {} que había antes", n)));
    }
    names.into_iter()
    .filter_map(|(name, what)| {
        let path = dir.join(format!("{}.sav", name));
        let picture = std::fs::read(path.with_extension("png"))
            .ok()
            .and_then(|b| eframe::icon_data::from_png_bytes(&b).ok())
            .map(|i| {
                let size = [i.width as usize, i.height as usize];
                eframe::egui::ColorImage::from_rgba_unmultiplied(size, &i.rgba)
            });
        let meta = std::fs::metadata(&path).ok()?;
        let modified = meta
            .modified()
            .ok()
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default();
        Some(StateFile { path, what, picture, texture: None, modified, size_mb: meta.len() as f64 / 1_048_576.0 })
    })
    .collect()
}

/// Borra un estado y su miniatura.
pub fn delete_state(file: &StateFile) -> Result<(), String> {
    std::fs::remove_file(&file.path).map_err(|e| format!("No se pudo borrar el estado: {}", e))?;
    let _ = std::fs::remove_file(file.path.with_extension("png"));
    Ok(())
}

/// Pone un estado como el que carga Ctrl+L. El que había pasa a ser "estado_anterior.sav".
pub fn use_state(game: &Game, file: &StateFile) -> Result<(), String> {
    let dir = states_dir(game);
    let main = dir.join("estado.sav");
    if file.path == main {
        return Ok(())
    }
    let tmp = dir.join("estado.tmp");
    let picture = std::fs::read(file.path.with_extension("png")).ok();
    std::fs::copy(&file.path, &tmp).map_err(|e| format!("No se pudo copiar el estado: {}", e))?;
    if main.is_file() {
        let prev = dir.join("estado_anterior.sav");
        if file.path == prev {
            // intercambio: el actual pasa a ser el anterior
            let _ = std::fs::remove_file(&prev);
        }
        std::fs::rename(&main, &prev).map_err(|e| format!("No se pudo apartar el estado actual: {}", e))?;
        let _ = std::fs::remove_file(prev.with_extension("png"));
        let _ = std::fs::rename(main.with_extension("png"), prev.with_extension("png"));
    }
    std::fs::rename(&tmp, &main).map_err(|e| format!("No se pudo poner el estado: {}", e))?;
    if let Some(bytes) = picture {
        let _ = std::fs::write(main.with_extension("png"), bytes);
    }
    Ok(())
}