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

/// Una carpeta por juego de la biblioteca, la misma aunque se actualice el mod: el emulador sabe cargar los
/// estados hechos con otra versión.
pub fn states_dir(game: &Game) -> PathBuf {
    all_states_dir().join(game.backup_id())
}

fn all_states_dir() -> PathBuf {
    data_dir().join("estados")
}

/// Carpetas donde los launchers anteriores a la v1.19.4 dejaban los estados de este juego: una por exe, y la del
/// mod con el principio de su huella al final. Con la versión del mod, si se puede saber.
fn old_states_dirs(all: &Path, ids: &[String], current: &str) -> Vec<(PathBuf, Option<String>)> {
    let mut list: Vec<_> = std::fs::read_dir(all)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let hash = ids.iter().find_map(|id| match name.strip_prefix(id.as_str())? {
                "" => Some(""),
                rest => rest.strip_prefix('_').filter(|h| h.len() == 8 && h.bytes().all(|c| c.is_ascii_hexdigit())),
            })?;
            let version = crate::modpack::version_of_hash(hash).or_else(|| version_in_id(&name));
            (name != current).then(|| (e.path(), version))
        })
        .collect();
    list.sort();
    list
}

/// "Reloaded__mod_v10_22__d5ba9082" -> "10.22"
fn version_in_id(id: &str) -> Option<String> {
    let mut parts = id.rsplit_once("_v")?.1.split('_');
    let number = |s: Option<&str>| s.filter(|s| (1..=3).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())).map(str::to_string);
    let major = number(parts.next())?;
    Some(number(parts.next()).map_or(major.clone(), |minor| format!("{major}.{minor}")))
}

/// Lo que dice el principio de un estado: la versión del mod y si es de un combate. Los de launchers anteriores a
/// la v1.19.4 no lo llevan. El formato está en statefile.rs, en el emulador.
fn state_header(path: &Path) -> Option<(Option<String>, bool)> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut start = [0; 16];
    file.read_exact(&mut start).ok()?;
    if &start[..8] != b"RPESTADO" {
        return None
    }
    let size = u32::from_le_bytes(start[12..].try_into().unwrap()).min(1 << 20);
    let mut text = Vec::new();
    file.take(size.into()).read_to_end(&mut text).ok()?;
    let text = String::from_utf8_lossy(&text);
    let get = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('='));
    Some((get("version").filter(|v| !v.is_empty()).map(str::to_string), get("combate") == Some("1")))
}

/// Un archivo de estado rápido, con su descripción para mostrarlo.
#[derive(Clone)]
pub struct StateFile {
    pub path: PathBuf,
    pub what: String,
    /// Versión del mod que lo guardó, si se sabe.
    pub version: Option<String>,
    pub battle: bool,
    /// Está en una carpeta de un launcher anterior: para cargarlo hay que ponerlo con "Usar con Ctrl+L".
    pub old: bool,
    /// Miniatura de la pantalla, si la tiene (se sube a la ventana al mostrarla).
    pub picture: Option<eframe::egui::ColorImage>,
    pub texture: Option<eframe::egui::TextureHandle>,
    pub modified: String,
    pub size_mb: f64,
}

/// Los estados del juego, y después los que quedaron en las carpetas de versiones anteriores.
pub fn list_states(game: &Game) -> Vec<StateFile> {
    let dir = states_dir(game);
    let mut list = states_in(&dir, false, None);
    for (dir, version) in old_states_dirs(&all_states_dir(), &[game.backup_id(), game.exe_id()], &game.backup_id()) {
        list.extend(states_in(&dir, true, version));
    }
    list
}

fn states_in(dir: &Path, old: bool, version: Option<String>) -> Vec<StateFile> {
    let key = |key: &str| if old { String::new() } else { format!(" ({key} lo carga)") };
    let mut names = vec![("estado".to_string(), format!("Estado de Ctrl+S{}", key("Ctrl+L")))];
    for n in 1..=5 {
        names.push((format!("estado_{}", n), format!("Estado {}{}", n, key(&format!("Alt+{n}")))));
    }
    names.push(("antes_de_cargar".into(), "Cómo estaba el juego antes de cargar el último estado".into()));
    names.push(("estado_anterior".into(), "El estado que había antes del último Ctrl+S".into()));
    for n in 1..=5 {
        names.push((format!("estado_{}_anterior", n), format!("El estado {} que había antes", n)));
    }
    names.into_iter()
    .filter_map(|(name, what)| {
        let path = dir.join(format!("{}.sav", name));
        let meta = std::fs::metadata(&path).ok()?;
        let picture = std::fs::read(path.with_extension("png"))
            .ok()
            .and_then(|b| eframe::icon_data::from_png_bytes(&b).ok())
            .map(|i| {
                let size = [i.width as usize, i.height as usize];
                eframe::egui::ColorImage::from_rgba_unmultiplied(size, &i.rgba)
            });
        let modified = meta
            .modified()
            .ok()
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default();
        let (version, battle) = state_header(&path).unwrap_or((version.clone(), false));
        let size_mb = meta.len() as f64 / 1_048_576.0;
        Some(StateFile { path, what, version, battle, old, picture, texture: None, modified, size_mb })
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
/// El archivo elegido se copia: sigue donde estaba.
pub fn use_state(game: &Game, file: &StateFile) -> Result<(), String> {
    put_state(&states_dir(game), file)
}

fn put_state(dir: &Path, file: &StateFile) -> Result<(), String> {
    let main = dir.join("estado.sav");
    if file.path == main {
        return Ok(())
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear la carpeta de estados: {}", e))?;
    let tmp = dir.join("estado.tmp");
    let picture = std::fs::read(file.path.with_extension("png")).ok();
    std::fs::copy(&file.path, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("No se pudo copiar el estado: {}", e)
    })?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_of_older_versions_are_found_and_copied() {
        let all = std::env::temp_dir().join(format!("reloaded_estados_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        let put = |dir: &str, name: &str, data: &[u8]| {
            std::fs::create_dir_all(all.join(dir)).unwrap();
            std::fs::write(all.join(dir).join(name), data).unwrap();
        };
        let text = "juego=0\nversion=10.25\ncombate=1\n";
        let new = [b"RPESTADO".as_slice(), &1u32.to_le_bytes(), &(text.len() as u32).to_le_bytes(), text.as_bytes(), b"..."].concat();
        put("Mod_v10_22__11111111", "estado.sav", &new);
        put("Mod_v10_22__11111111_5b484860", "estado.sav", b"el de la v10.24");
        put("Mod_22222222", "estado_2.sav", b"de otro launcher");
        put("Mod_22222222_zz484860", "estado.sav", b"no es una huella");
        put("Otro_33333333", "estado.sav", b"otro juego");

        let ids = ["Mod_v10_22__11111111".to_string(), "Mod_22222222".to_string()];
        let old = old_states_dirs(&all, &ids, &ids[0]);
        let found: Vec<_> = old.iter().map(|(p, v)| (p.file_name().unwrap().to_str().unwrap(), v.as_deref())).collect();
        assert_eq!(found, [("Mod_22222222", None), ("Mod_v10_22__11111111_5b484860", Some("10.24"))]);

        let main = all.join(&ids[0]);
        let mine = states_in(&main, false, None);
        assert_eq!((mine.len(), mine[0].version.as_deref(), mine[0].battle), (1, Some("10.25"), true));

        // el que estaba pasa a ser el anterior, y el elegido sigue en su carpeta
        let chosen = &states_in(&old[1].0, true, old[1].1.clone())[0];
        assert_eq!((chosen.version.as_deref(), chosen.battle), (Some("10.24"), false));
        put_state(&main, chosen).unwrap();
        assert_eq!(std::fs::read(main.join("estado.sav")).unwrap(), b"el de la v10.24");
        assert_eq!(std::fs::read(main.join("estado_anterior.sav")).unwrap(), new);
        assert_eq!(std::fs::read(&chosen.path).unwrap(), b"el de la v10.24");
        // también cuando el juego no tenía carpeta todavía
        put_state(&all.join("nueva"), chosen).unwrap();
        assert!(all.join("nueva/estado.sav").is_file());
        let _ = std::fs::remove_dir_all(&all);
    }

    #[test]
    fn version_from_the_folder() {
        assert_eq!(version_in_id("Proyecto_Reloaded_1_9_3_2__mod_v8_4__f723bd92").as_deref(), Some("8.4"));
        assert_eq!(version_in_id("Proyecto_Reloaded_1_9_3_2__mod_v5__6c34a609").as_deref(), Some("5"));
        assert_eq!(version_in_id("Pk_Launcher_3de3765c"), None);
    }
}
