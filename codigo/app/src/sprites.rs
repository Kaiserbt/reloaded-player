//! Exporta a PNG todas las imágenes del juego: las que van dentro del .exe (sprites, fondos y letras),
//! los sprites .gmspr de los Pokémon y copias de las imágenes sueltas de la carpeta data.
//! Solo lee el juego. Cada exportación va a una carpeta nueva: nunca se sobrescribe nada.

use gm8exe::GameAssets;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// Sprites que dibujan los ataques, sacados de los scripts EffectAtack* del juego.
static ATTACKS: &str = include_str!("../res/sprites_ataques.txt");
/// Número y nombre de cada Pokémon del juego.
static POKEMON: &str = include_str!("../res/pokemon_nombres.txt");

const STATUS: [&str; 22] = [
    "Duerme", "Confuso", "Amor", "Maldito", "Paralisis", "Congelado", "blue_paralisis", "white_paralisis", "Debilitado",
    "stat", "simbolito_atfs", "simbolito_atsp", "simbolito_atst", "clima_icon", "BrilloShiny", "marcaShiny", "marcaNoShiny",
    "marcaMega", "animMegaEvo", "nube_dinamax", "ChispaVital", "ChispaMortal",
];

/// Avance que lee la ventana mientras se exporta.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicUsize,
    /// 0 mientras se lee el exe.
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

pub struct Summary {
    pub dir: PathBuf,
    pub files: usize,
    pub failed: usize,
}

/// Imagen con píxeles BGRA, como las guarda GameMaker.
struct Frame {
    width: usize,
    height: usize,
    data: Box<[u8]>,
}

enum Job {
    /// Todos los cuadros en una tira horizontal (nombre_stripN.png) o en un solo PNG.
    Strip(PathBuf, Vec<Frame>),
    /// Cada cuadro en su archivo, para los iconos: (nombre, imagen).
    Single(PathBuf, Frame),
    Gmspr(PathBuf, PathBuf),
    Copy(PathBuf, PathBuf),
}

/// Crea la carpeta de la exportación dentro de `dest` y saca todo ahí.
pub fn export(exe: &Path, name: &str, dest: &Path, progress: &Progress) -> Result<Summary, String> {
    let mut file = std::fs::read(exe).map_err(|e| format!("No se pudo leer el juego: {e}"))?;
    let assets = gm8exe::reader::from_exe(&mut file, None::<fn(&str)>, false, true)
        .map_err(|e| format!("No se pudieron leer las imágenes del exe: {e}"))?;
    drop(file);
    let out = new_dir(dest, &format!("Sprites de {}", clean(name)))?;
    let names = pokemon_names(exe.parent().unwrap_or(Path::new(".")));
    let mut jobs = Jobs { out: out.clone(), used: HashSet::new(), list: Vec::new() };
    jobs.from_exe(assets, &names);
    jobs.from_data(&exe.parent().unwrap_or(Path::new(".")).join("data"), &names);

    let total = jobs.list.len();
    progress.total.store(total, Relaxed);
    let failed = Mutex::new(Vec::new());
    let files = AtomicUsize::new(0);
    let queue = Mutex::new(jobs.list.into_iter());
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while !progress.cancel.load(Relaxed) {
                    let Some(job) = queue.lock().unwrap().next() else { break };
                    match run(job) {
                        Ok(()) => _ = files.fetch_add(1, Relaxed),
                        Err(e) => failed.lock().unwrap().push(e),
                    }
                    progress.done.fetch_add(1, Relaxed);
                }
            });
        }
    });
    if progress.cancel.load(Relaxed) {
        return Err(format!("Exportación cancelada. Lo que ya salió está en {}.", out.display()))
    }
    let failed = failed.into_inner().unwrap();
    if !failed.is_empty() {
        let _ = std::fs::write(out.join("errores.txt"), failed.join("\r\n"));
    }
    Ok(Summary { dir: out, files: files.into_inner(), failed: failed.len() })
}

/// Crea una carpeta que no exista todavía.
pub fn new_dir(dest: &Path, name: &str) -> Result<PathBuf, String> {
    for i in 1.. {
        let dir = dest.join(if i == 1 { name.to_string() } else { format!("{name} ({i})") });
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {},
            Err(e) => return Err(format!("No se pudo crear {}: {e}", dir.display())),
        }
    }
    unreachable!()
}

/// Deja solo lo que Windows acepta en un nombre de archivo.
pub fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "_".into() } else { s }
}

struct Jobs {
    out: PathBuf,
    used: HashSet<String>,
    list: Vec<Job>,
}

impl Jobs {
    /// Ruta de salida sin repetir (Windows no distingue mayúsculas).
    fn path(&mut self, folder: &str, stem: &str, ext: &str) -> PathBuf {
        let stem = clean(stem);
        let mut rel = format!("{folder}/{stem}.{ext}");
        let mut i = 2;
        while !self.used.insert(rel.to_lowercase()) {
            rel = format!("{folder}/{stem} ({i}).{ext}");
            i += 1;
        }
        self.out.join(rel)
    }

    fn from_exe(&mut self, assets: GameAssets, names: &HashMap<u32, String>) {
        let scenery = scenery_and_people(&assets);
        let sprite_names: HashSet<String> = assets.sprites.iter().flatten().map(|s| text(&s.name.0)).collect();
        for (i, sprite) in assets.sprites.into_iter().enumerate() {
            let Some(sprite) = sprite else { continue };
            let name = text(&sprite.name.0);
            let folder = category(&name, scenery.get(&i).copied(), &sprite_names);
            let frames: Vec<Frame> = sprite
                .frames
                .into_iter()
                .map(|f| Frame { width: f.width as usize, height: f.height as usize, data: f.data })
                .collect();
            // los iconos y objetos son imágenes distintas, no una animación: cada una en su archivo
            if frames.len() > 30 || (frames.len() > 1 && (folder == "Objetos" || folder.starts_with("Pokémon/Iconos"))) {
                let sub = format!("{folder}/{}", clean(&name));
                let dex = matches!(name.as_str(), "IconosPokemon" | "IconosShiny");
                for (n, frame) in frames.into_iter().enumerate() {
                    let stem = match names.get(&(n as u32)) {
                        Some(p) if dex => format!("{n:03} {p}"),
                        _ => format!("{n:03}"),
                    };
                    let path = self.path(&sub, &stem, "png");
                    self.list.push(Job::Single(path, frame));
                }
            } else if !frames.is_empty() {
                let stem = if frames.len() > 1 { format!("{name}_strip{}", frames.len()) } else { name };
                let path = self.path(folder, &stem, "png");
                self.list.push(Job::Strip(path, frames));
            }
        }
        for b in assets.backgrounds.into_iter().flatten() {
            let name = text(&b.name.0);
            let Some(data) = b.data else { continue };
            let folder = if name.starts_with("Tiles") { "Escenario y otros/Tiles" } else { "Fondos/Del juego" };
            let path = self.path(folder, &name, "png");
            self.list.push(Job::Single(path, Frame { width: b.width as usize, height: b.height as usize, data }));
        }
        for f in assets.fonts.into_iter().flatten() {
            // la letra solo guarda la transparencia: se exporta en blanco
            let data = f.pixel_map.iter().flat_map(|&a| [255, 255, 255, a]).collect();
            let path = self.path("Letras", &text(&f.name.0), "png");
            self.list.push(Job::Single(path, Frame { width: f.map_width as usize, height: f.map_height as usize, data }));
        }
    }

    fn from_data(&mut self, data: &Path, names: &HashMap<u32, String>) {
        let mut files = Vec::new();
        walk(data, &mut files);
        files.sort();
        for file in files {
            let Ok(rel) = file.strip_prefix(data) else { continue };
            let rel_dir = rel.parent().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let (first, rest) = rel_dir.split_once('/').unwrap_or((&rel_dir, ""));
            let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = file.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let lower = first.to_lowercase();
            if matches!(lower.as_str(), "partidas" | "capturas") {
                continue // datos y capturas del jugador, no imágenes del juego
            }
            if ext == "gmspr" {
                let (folder, stem) = battle_sprite(&stem, names);
                // el número de cuadros se sabe al leerlo: run() lo añade al nombre
                let path = self.path(&folder, &stem, "png");
                self.list.push(Job::Gmspr(file, path));
                continue
            }
            if !matches!(ext.as_str(), "png" | "gif" | "bmp" | "jpg" | "jpeg") {
                continue
            }
            let base = match lower.as_str() {
                "pkmn" => "Pokémon/Ilustraciones",
                "pkmn_shiny" => "Pokémon/Ilustraciones shiny",
                "huevo" => "Pokémon/Huevo",
                "huevo_shiny" => "Pokémon/Huevo shiny",
                "fakemon" => "Pokémon/Fakemon",
                "trainer" => "Personajes/Entrenadores",
                "char_custom" => "Personajes/Personalizados",
                "battleback" => "Fondos/Combate",
                "caja" => "Fondos/Cajas del PC",
                "image" => "Interfaz/Imágenes sueltas",
                "text" => "Interfaz/Idiomas",
                "minimapas" => "Mapas",
                _ => "Otras imágenes",
            };
            let folder = match (base, rest) {
                ("Otras imágenes", _) => format!("{base}/{rel_dir}").trim_end_matches('/').to_string(),
                (_, "") => base.to_string(),
                _ => format!("{base}/{rest}"),
            };
            let stem = match stem.parse::<u32>() {
                Ok(n) if base.starts_with("Pokémon") => pokemon_label(n, names),
                _ => stem,
            };
            let path = self.path(&folder, &stem, &ext);
            self.list.push(Job::Copy(file, path));
        }
    }
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => walk(&entry.path(), files),
            Ok(t) if t.is_file() => files.push(entry.path()),
            _ => {},
        }
    }
}

pub fn text(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
}

// ---------- Pokémon ----------

fn pokemon_names(game_dir: &Path) -> HashMap<u32, String> {
    let mut names: HashMap<u32, String> = POKEMON
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(n, name)| Some((n.parse().ok()?, name.to_string())))
        .collect();
    // los Fakemon llevan su nombre en data\fakemon\N.ini
    for entry in std::fs::read_dir(game_dir.join("data").join("fakemon")).into_iter().flatten().flatten() {
        let path = entry.path();
        let id = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse().ok());
        if let (Some(id), true) = (id, path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini"))) {
            let ini = text(&std::fs::read(&path).unwrap_or_default());
            if let Some(name) = ini.lines().find_map(|l| l.trim().strip_prefix("NOMBRE=")) {
                names.insert(id, name.trim().to_string());
            }
        }
    }
    names
}

/// El juego numera el shiny como el normal + 1000. Devuelve (número normal, es shiny).
fn split_shiny(n: u32) -> (u32, bool) {
    let shiny = match n {
        5000..=6999 => n >= 6000, // Fakemon
        _ => n / 1000 % 2 == 1,
    };
    (if shiny { n - 1000 } else { n }, shiny)
}

/// "0006 Charizard", "100006 Charizard (forma)".
fn pokemon_label(n: u32, names: &HashMap<u32, String>) -> String {
    let (base, shiny) = split_shiny(n);
    let name = names.get(&base).cloned().or_else(|| {
        // formas (mega y demás): centenas de mil + número del Pokémon
        let dex = if base >= 100_000 { base % 10_000 } else { return None };
        names.get(&dex).map(|p| format!("{p} (forma)"))
    });
    let mark = if shiny { " shiny" } else { "" };
    match name {
        Some(p) => format!("{n:04} {p}{mark}"),
        None => format!("{n:04}{mark}"),
    }
}

/// Carpeta y nombre para un sprite de data\pkmnbattle, como P6_A o P6_2_ALT.
fn battle_sprite(stem: &str, names: &HashMap<u32, String>) -> (String, String) {
    const BASE: &str = "Pokémon/Movimiento y combate";
    let Some((n, code)) = stem
        .strip_prefix('P')
        .and_then(|s| s.split_once('_'))
        .and_then(|(n, code)| Some((n.parse::<u32>().ok()?, code)))
    else {
        return (format!("{BASE}/Otros"), stem.to_string())
    };
    let label = match code.split(['_', ' ']).next().unwrap_or("").to_uppercase().as_str() {
        "1" => "abajo-izquierda",
        "2" => "abajo",
        "3" => "abajo-derecha",
        "4" => "izquierda",
        "6" => "derecha",
        "7" => "arriba-izquierda",
        "8" => "arriba",
        "9" => "arriba-derecha",
        "A" => "ataque",
        "H" => "golpeado",
        "S" => "dormido",
        _ => "",
    };
    let (base, shiny) = split_shiny(n);
    let mut folder = format!("{BASE}/{}", clean(&pokemon_label(base, names)));
    if shiny {
        folder.push_str("/Shiny");
    }
    (folder, if label.is_empty() { stem.to_string() } else { format!("{stem} {label}") })
}

// ---------- categorías de los sprites del exe ----------

#[derive(Clone, Copy, PartialEq)]
enum Use {
    People,
    Scenery,
}

/// Para qué se usa cada sprite, según el objeto del juego que lo lleva y los objetos de los que hereda.
fn scenery_and_people(assets: &GameAssets) -> HashMap<usize, Use> {
    let mut uses = HashMap::new();
    for object in assets.objects.iter().flatten() {
        let Ok(sprite) = usize::try_from(object.sprite_index) else { continue };
        let mut current = Some(object.as_ref());
        for _ in 0..20 {
            let Some(o) = current else { break };
            let name = text(&o.name.0).to_lowercase();
            let kind = match name.as_str() {
                "obj_people" | "obj_talk" | "obj_tendero" | "obj_entrenadorelite" | "trainer2" => Some(Use::People),
                "obj_pared" | "obj_building" | "obj_building_holo" | "obj_door" | "obj_flower" | "obj_bck_hierba" | "obj_hierba"
                | "obj_hierba_alta" | "obj_agua1" | "obj_cascada" | "obj_magnet_rock" => Some(Use::Scenery),
                _ => None,
            };
            if let Some(kind) = kind {
                // si lo usan los dos, es un personaje (muchos personajes también son "pared")
                if kind == Use::People || !uses.contains_key(&sprite) {
                    uses.insert(sprite, kind);
                }
                break
            }
            current = usize::try_from(o.parent_index).ok().and_then(|p| assets.objects.get(p)).and_then(|o| o.as_deref());
        }
    }
    uses
}

fn category(name: &str, used: Option<Use>, all: &HashSet<String>) -> &'static str {
    let short = name.strip_prefix("spr_").or_else(|| name.strip_prefix("Spr_")).unwrap_or(name);
    let low = short.to_lowercase();
    let starts = |list: &[&str]| list.iter().any(|p| low.starts_with(p));
    let has = |list: &[&str]| list.iter().any(|p| low.contains(p));
    if low.starts_with("iconosshiny") {
        return "Pokémon/Iconos shiny"
    }
    if low.starts_with("iconospokemon") {
        return "Pokémon/Iconos"
    }
    if STATUS.contains(&short) {
        return "Estados"
    }
    if ATTACKS.lines().any(|a| a == name || Some(a) == name.strip_suffix("_exp")) {
        return "Ataques"
    }
    if starts(&["objeto", "item_icon", "mt_suelo", "clave_suelo", "fichas_suelo"]) || low.ends_with("_ball") || matches!(low.as_str(), "ball" | "ball_2" | "nanoball") {
        return "Objetos"
    }
    if starts(&["medalla", "simbolo", "cintalogro", "copasliga", "emblemalogro", "circulologro"]) {
        return "Medallas y logros"
    }
    if starts(&["pkmn", "minihuevo", "backpokemon", "zygardec", "p52_", "p0_"]) || low.contains("animation") {
        return "Pokémon/Otros"
    }
    // NOMBRE_D, NOMBRE_U...: un personaje que camina en varias direcciones
    let stem = name.split('_').take(if name.starts_with("spr_") { 2 } else { 1 }).collect::<Vec<_>>().join("_");
    let walks = all.contains(&format!("{stem}_D")) && (all.contains(&format!("{stem}_U")) || all.contains(&format!("{stem}_R")));
    let npc = low.strip_prefix("tk").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    // protagonistas de pie (spr_Ash2): tienen Ash_D, Ash_U...
    let hero = all.contains(&format!("{}_D", short.trim_end_matches(|c: char| c.is_ascii_digit())));
    if hero || used == Some(Use::People) || (walks && !low.starts_with("saltos")) || npc || starts(&["big_", "npc", "psus_", "cheren", "assistant", "enfermera", "momrival", "poli", "scifreaky", "sister", "maestro", "flygolplayer", "prota", "miniprota"]) || (low.ends_with("big") && low.len() > 3) {
        return "Personajes"
    }
    if used == Some(Use::Scenery) {
        return "Escenario y otros"
    }
    if has(&["barra", "menu", "boton", "button", "pokedex", "dialogo", "selection", "trainercard", "flecha", "arrow", "opcion", "tragaperras", "piezaspuzle", "xpod", "quest"])
        && !low.contains("barranco")
        || starts(&["modocaja", "modocombate", "joystick", "touch", "objetive_state", "clock", "sombramano", "pk_cuadro", "viewm", "comprando", "vendiendo", "sel", "show_stats", "gotype", "gobigtype", "type2", "infpkmn", "title", "mapa", "map_", "mapz", "conf_", "pages", "cuadro", "mover", "minmaysim", "pag", "pokerc", "stereo", "save", "load", "have", "horda_have", "pkmnname", "mochila", "credits", "lugarap", "horario", "weekday", "egg_group", "candado", "backspace", "delete", "vs", "backvs", "mini_", "smallsel", "logro", "catched", "cerrarcaja", "equipocaja", "manocaja", "mascaja", "menoscaja", "areabox", "boxes", "buscar", "orden"])
    {
        return "Interfaz"
    }
    "Escenario y otros"
}

// ---------- escritura ----------

fn run(job: Job) -> Result<(), String> {
    match job {
        Job::Single(path, frame) => write_png(&path, &[frame]),
        Job::Strip(path, frames) => write_png(&path, &frames),
        Job::Gmspr(from, path) => {
            let frames = read_gmspr(&from).map_err(|e| format!("{}: {e}", from.display()))?;
            let path = if frames.len() > 1 {
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                path.with_file_name(format!("{stem}_strip{}.png", frames.len()))
            } else {
                path
            };
            write_png(&path, &frames)
        },
        Job::Copy(from, path) => {
            make_parent(&path)?;
            std::fs::copy(&from, &path).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
        },
    }
}

fn make_parent(path: &Path) -> Result<(), String> {
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Guarda los cuadros uno al lado del otro, conservando la transparencia.
fn write_png(path: &Path, frames: &[Frame]) -> Result<(), String> {
    let err = |e: String| format!("{}: {e}", path.display());
    if frames.iter().any(|f| f.data.len() != f.width * f.height * 4) {
        return Err(err("imagen dañada".into()))
    }
    // todos los cuadros ocupan el mismo ancho, para poder cortar la tira en partes iguales
    let cell = frames.iter().map(|f| f.width).max().unwrap_or(0);
    let height = frames.iter().map(|f| f.height).max().unwrap_or(0);
    let width = cell * frames.len();
    if width == 0 || height == 0 {
        return Err(err("imagen vacía".into()))
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, frame) in frames.iter().enumerate() {
        if frame.width == 0 {
            continue
        }
        for (y, row) in frame.data.chunks_exact(frame.width * 4).enumerate() {
            let start = (y * width + i * cell) * 4;
            for (dst, src) in rgba[start..].chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
            }
        }
    }
    make_parent(path)?;
    let file = std::fs::File::create(path).map_err(|e| err(e.to_string()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| err(e.to_string()))?;
    writer.write_image_data(&rgba).map_err(|e| err(e.to_string()))?;
    writer.finish().map_err(|e| err(e.to_string()))
}

/// Formato .gmspr: 1234321, tamaño y un zlib con versión, origen x/y, cantidad de cuadros
/// y por cada cuadro {versión, ancho, alto, largo, píxeles BGRA}. El resto es la máscara.
fn read_gmspr(path: &Path) -> Result<Vec<Frame>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 8 || bytes[..4] != 1234321u32.to_le_bytes() {
        return Err("no es un .gmspr".into())
    }
    let mut data = Vec::new();
    flate2::read::ZlibDecoder::new(&bytes[8..]).read_to_end(&mut data).map_err(|e| e.to_string())?;
    let mut pos = 12;
    let num = |pos: &mut usize| -> Result<usize, String> {
        let b = data.get(*pos..*pos + 4).ok_or("archivo incompleto")?;
        *pos += 4;
        Ok(u32::from_le_bytes(b.try_into().unwrap()) as usize)
    };
    let count = num(&mut pos)?;
    let mut frames = Vec::new();
    for _ in 0..count {
        num(&mut pos)?;
        let (width, height, len) = (num(&mut pos)?, num(&mut pos)?, num(&mut pos)?);
        let pixels = pos.checked_add(len).and_then(|end| data.get(pos..end)).ok_or("archivo incompleto")?;
        if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(len) {
            return Err("tamaño de cuadro incorrecto".into())
        }
        pos += len;
        frames.push(Frame { width, height, data: pixels.into() });
    }
    if frames.is_empty() { Err("sin imágenes".into()) } else { Ok(frames) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_de_pokemon() {
        let names = pokemon_names(Path::new("no existe"));
        assert_eq!(pokemon_label(6, &names), "0006 Charizard");
        assert_eq!(pokemon_label(1006, &names), "1006 Charizard shiny");
        assert_eq!(pokemon_label(101006, &names), "101006 Charizard (forma) shiny");
        assert_eq!(split_shiny(5001), (5001, false));
        assert_eq!(split_shiny(6001), (5001, true));
        assert_eq!(
            battle_sprite("P1006_A", &names),
            ("Pokémon/Movimiento y combate/0006 Charizard/Shiny".into(), "P1006_A ataque".into())
        );
    }

    /// Exportación completa del juego real: RP_SPRITES_EXE y RP_SPRITES_DEST indican de dónde y adónde.
    #[test]
    #[ignore]
    fn exporta_el_juego() {
        let exe = PathBuf::from(std::env::var("RP_SPRITES_EXE").unwrap());
        let dest = PathBuf::from(std::env::var("RP_SPRITES_DEST").unwrap());
        let p = Progress::default();
        let s = export(&exe, "prueba", &dest, &p).unwrap();
        println!("{} archivos, {} fallos, {}", s.files, s.failed, s.dir.display());
        assert!(s.files > 30_000 && s.failed < 20);
    }
}
