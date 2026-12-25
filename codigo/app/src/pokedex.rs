//! Exporta los datos de cada Pokémon del juego a un .txt con el formato de pikachu.txt
//! ("Importar desde un .txt" del Generador de Fakemon): los del juego y los Fakemon de data\fakemon.
//! Solo lee el juego. Cada exportación va a una carpeta nueva: nunca se sobrescribe nada.

use crate::datos::{CLASSES, Column};
use crate::sprites::{Progress, Summary, clean, new_dir, text};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

/// Datos sacados de los scripts del juego (mod v10.11): tablas de nombres (@MOVIMIENTOS, @HABILIDADES,
/// @TIPOS, @OBJETOS) y una sección [número] por Pokémon con las mismas claves que un .ini de Fakemon.
static DATA: &str = include_str!(concat!(env!("OUT_DIR"), "/pokedex.txt"));

const GROWTH: [&str; 6] = ["Medio", "Rápido", "Lento", "Parabólico", "Errático", "Fluctuante"];
const EGGS: [&str; 17] = [
    "ninguno", "Planta", "Bicho", "Volador", "Humanoide", "Mineral", "Amorfo", "Campo", "Agua 1", "Agua 2", "Agua 3",
    "Monstruo", "Hada", "Dragón", "Solo con su especie o Ditto", "No puede criar", "16 · Ditto",
];

type Fields = HashMap<String, String>;

/// Lista de nombres del juego en orden, para escribir nombres que el generador vuelva a encontrar.
#[derive(Default)]
struct Names {
    by_id: HashMap<u32, String>,
    /// Primer número que tiene cada nombre: es el que encuentra el generador.
    first: HashMap<String, u32>,
}

impl Names {
    fn add(&mut self, id: u32, name: &str) {
        self.by_id.insert(id, name.to_string());
        self.first.entry(plain(name)).or_insert(id);
    }

    /// El nombre; si lo comparten varios (formas), "número · nombre".
    fn label(&self, id: u32) -> String {
        match self.by_id.get(&id) {
            Some(n) if n.contains([',', ';', ':']) => id.to_string(),
            Some(n) if self.first.get(&plain(n)) == Some(&id) => n.clone(),
            Some(n) => format!("{id} · {n}"),
            None => id.to_string(),
        }
    }
}

/// Solo letras sin acento y números, como compara los nombres el generador.
pub fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

#[derive(Default)]
struct Tables {
    moves: Names,
    abilities: Names,
    types: Names,
    items: Names,
    /// Los Fakemon van primero, igual que en el generador.
    species: Names,
}

struct Dex {
    tables: Tables,
    list: BTreeMap<u32, Fields>,
}

fn fields(ini: &str) -> Fields {
    ini.lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim())
        .filter(|l| !l.starts_with([';', '[']))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string()))
        .collect()
}

fn is_fakemon(id: u32) -> bool {
    (5001..=5500).contains(&id)
}

fn load(data_dir: &Path) -> Dex {
    let mut tables = Tables::default();
    let mut list: BTreeMap<u32, Fields> = BTreeMap::new();
    let mut base_names = Vec::new();
    let mut section = "";
    let mut current = 0;
    for line in DATA.lines() {
        if let Some(name) = line.strip_prefix('@') {
            section = name;
        } else if section == "POKEMON" {
            if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')).and_then(|l| l.parse().ok()) {
                current = id;
                list.insert(id, Fields::new());
            } else if let (Some((k, v)), Some(f)) = (line.split_once('='), list.get_mut(&current)) {
                if k == "NOMBRE" {
                    base_names.push((current, v));
                }
                f.insert(k.to_string(), v.to_string());
            }
        } else if let Some((id, name)) = line.split_once('=') {
            let table = match section {
                "MOVIMIENTOS" => &mut tables.moves,
                "HABILIDADES" => &mut tables.abilities,
                "TIPOS" => &mut tables.types,
                _ => &mut tables.items,
            };
            table.add(id.parse().unwrap_or(0), name);
        }
    }
    // el juego usa los .ini de data\fakemon: 5001 a 5500 son Fakemon; los demás cambian la evolución de uno del juego
    let mut inis = BTreeMap::new();
    for entry in std::fs::read_dir(data_dir.join("fakemon")).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ini")) {
            continue
        }
        let digits: String = path.file_stem().unwrap_or_default().to_string_lossy().chars().filter(char::is_ascii_digit).collect();
        if let (Ok(id), Ok(bytes)) = (digits.parse::<u32>(), std::fs::read(&path)) {
            inis.insert(id, fields(&text(&bytes)));
        }
    }
    for (id, ini) in inis {
        if is_fakemon(id) {
            tables.species.add(id, ini.get("NOMBRE").map_or("Fakemon", |n| n));
            list.insert(id, ini);
        } else if let Some(f) = list.get_mut(&id) {
            if let Some(evo) = ini.get("EVO").filter(|e| !e.is_empty()) {
                let old = f.get("EVO").filter(|e| !e.is_empty()).map(|e| format!(",{e}")).unwrap_or_default();
                f.insert("EVO".into(), format!("{evo}{old}"));
            }
        }
    }
    for (id, name) in base_names {
        tables.species.add(id, name);
    }
    Dex { tables, list }
}

/// Nombres de Pokémon, objetos, ataques y tipos, para escribirlos y buscarlos.
pub struct GameNames(Tables);

impl GameNames {
    pub fn load(data_dir: &Path) -> Self {
        Self(load(data_dir).tables)
    }

    fn table(&self, column: Column) -> Option<&Names> {
        Some(match column {
            Column::Species => &self.0.species,
            Column::Item => &self.0.items,
            Column::Move => &self.0.moves,
            Column::Type => &self.0.types,
            _ => return None,
        })
    }

    pub fn name(&self, column: Column, id: i64) -> Option<&str> {
        if column == Column::Class {
            return CLASSES.get(id as usize).copied()
        }
        self.table(column)?.by_id.get(&(id as u32)).map(|n| n.as_str())
    }

    /// "25 Pikachu"
    pub fn label(&self, column: Column, id: i64) -> String {
        self.name(column, id).map_or(id.to_string(), |n| format!("{id} {n}"))
    }

    /// El número de un nombre escrito a mano.
    pub fn find(&self, column: Column, name: &str) -> Option<i64> {
        if column == Column::Class {
            return CLASSES.iter().position(|c| plain(c) == plain(name)).map(|i| i as i64)
        }
        self.table(column)?.first.get(&plain(name)).map(|&id| id as i64)
    }

    /// Todos, por número: (número, "número nombre").
    pub fn list(&self, column: Column) -> Vec<(i64, String)> {
        let mut list: Vec<(i64, String)> = match self.table(column) {
            Some(t) => t.by_id.iter().map(|(&id, n)| (id as i64, format!("{id} {n}"))).collect(),
            None => CLASSES.iter().enumerate().map(|(i, n)| (i as i64, format!("{i} {n}"))).collect(),
        };
        list.sort_by_key(|(id, _)| *id);
        list
    }
}

/// Texto del .txt de un Pokémon.
fn sheet(id: u32, f: &Fields, t: &Tables) -> String {
    let get = |k: &str| f.get(k).map_or("", |v| v.as_str());
    let num = |k: &str| get(k).parse::<u32>().unwrap_or(0);
    // lo que falta en un Fakemon vale lo mismo que le da el juego
    let or = |k: &str, default: &'static str| -> String {
        match get(k) {
            "" if is_fakemon(id) => default.into(),
            "0" if !is_fakemon(id) => String::new(),
            v => v.into(),
        }
    };
    let named = |names: &Names, n: u32, none: &str| if n == 0 { none.to_string() } else { names.label(n) };
    let list = |k: &str| {
        let v: Vec<String> = get(k).split(',').filter_map(|m| m.trim().parse().ok()).map(|m| t.moves.label(m)).collect();
        v.join(", ")
    };
    let kind = |k: &str| match num(k) {
        19 => "19 · Astral".to_string(), // solo lo usa el juego: el generador no lo tiene
        0 if k == "TIPO1" => "Normal".into(),
        n => named(&t.types, n, "ninguno"),
    };
    let egg = |k: &str| match get(k) {
        "" if k == "HUEVO1" => EGGS[15].to_string(),
        v => EGGS.get(v.parse::<usize>().unwrap_or(0)).unwrap_or(&"ninguno").to_string(),
    };
    let color = |k: &str| {
        get(k).parse::<u32>().map(|c| format!("#{:02x}{:02x}{:02x}", c & 255, c >> 8 & 255, c >> 16 & 255)).unwrap_or_default()
    };
    let name = get("NOMBRE");
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push_str("\r\n");
    };

    line("; Para \"Importar desde un .txt\" del Generador de Fakemon.".into());
    line(format!("; Datos de {name} (#{id}) sacados del propio juego. Una línea por campo: CLAVE=valor."));
    line("; Puedes escribir nombres (como los ves en el generador) o números. Las listas van separadas por comas.".into());
    line("; Lo que no pongas se queda como esté en el formulario. Las líneas que empiezan por ; se ignoran.".into());
    if get("NV").is_empty() {
        line("; El juego no tiene completos los datos de este Pokémon: lo que falta va vacío.".into());
    }
    line(String::new());
    line(format!("NOMBRE={name}"));
    line(format!("TIPO1={}", kind("TIPO1")));
    line(format!("TIPO2={}", kind("TIPO2")));
    let hab1 = if is_fakemon(id) && get("HAB1").is_empty() { 1 } else { num("HAB1") };
    line(format!("HAB1={}", named(&t.abilities, hab1, "ninguna")));
    line(format!("HAB2={}", named(&t.abilities, num("HAB2"), "ninguna")));
    line(format!("HABOCULTA={}", named(&t.abilities, num("HABOCULTA"), "ninguna")));
    if num("HABOCULTA2") > 0 {
        line(format!("; Otra habilidad oculta posible: {}", t.abilities.label(num("HABOCULTA2"))));
    }
    line(String::new());
    line("; Estadísticas base".into());
    for k in ["PS", "AT", "DEF", "ATSP", "DEFSP", "VEL"] {
        line(format!("{k}={}", get(k)));
    }
    line(format!("CAPTURA={}", or("CAPTURA", "45")));
    line(format!("EXPBASE={}", or("EXPBASE", "64")));
    line(format!("CRECIMIENTO={}", GROWTH.get(num("CRECIMIENTO") as usize).unwrap_or(&"Medio")));
    line(format!("PESO={}", or("PESO", "10")));
    line("; porcentaje de hembras (-1 = sin sexo)".into());
    line(format!("HEMBRA={}", if get("HEMBRA").is_empty() { "50" } else { get("HEMBRA") }));
    line(format!("VUELA={}", num("VUELA")));
    line(format!("LEVITA={}", num("LEVITA")));
    line(format!("COLOR={}", color("COLOR")));
    if !get("COLORSHINY").is_empty() {
        line(format!("COLORSHINY={}", color("COLORSHINY")));
    }
    line(String::new());
    line("; Pokédex".into());
    for k in ["CATEGORIA", "ALTURA", "DESCRIPCION"] {
        line(format!("{k}={}", get(k)));
    }
    line(String::new());
    line("; Movimientos por nivel (nivel:movimiento)".into());
    let mut moves: Vec<(u32, u32)> = get("NV")
        .split(',')
        .filter_map(|m| m.split_once(':'))
        .filter_map(|(l, m)| Some((l.trim().parse().ok()?, m.trim().parse().ok()?)))
        .collect();
    moves.sort_by_key(|m| m.0);
    let moves: Vec<String> = moves.into_iter().map(|(l, m)| format!("{l}:{}", t.moves.label(m))).collect();
    line(format!("NV={}", moves.join(", ")));
    if !get("AL_EVOLUCIONAR").is_empty() {
        line(format!("; Al evolucionar a {name} aprende: {}", list("AL_EVOLUCIONAR")));
    }
    line(String::new());
    for k in ["MT", "DT", "TUTOR"] {
        line(format!("{k}={}", list(k)));
        line(String::new());
    }
    line("; Crianza".into());
    line(format!("HUEVO1={}", egg("HUEVO1")));
    line(format!("HUEVO2={}", egg("HUEVO2")));
    line(format!("BEBE={}", named(&t.species, num("BEBE"), "ninguno")));
    line(format!("CICLOS={}", or("CICLOS", "20")));
    line(format!("HUEVO={}", list("HUEVO")));
    line(String::new());
    line("; Evolución (cómo:nivel:objeto:especie). Cómo: N = por nivel, O = nivel + objeto equipado, P = usar objeto desde la Mochila".into());
    let evos: Vec<String> = get("EVO")
        .split(',')
        .filter_map(|e| {
            let p: Vec<&str> = e.trim().split(':').collect();
            let [how, level, item, to] = p[..] else { return None };
            let item = named(&t.items, item.parse().ok()?, "0");
            Some(format!("{how}:{level}:{item}:{}", t.species.label(to.parse().ok()?)))
        })
        .collect();
    line(format!("EVO={}", evos.join(", ")));
    for note in get("EVO_NOTA").split('|').filter_map(|n| n.split_once('=')) {
        line(format!("; {}: {}", t.species.label(note.0.parse().unwrap_or(0)), note.1));
    }
    if !get("AVISO").is_empty() {
        line(format!("; {}", get("AVISO")));
    }
    if num("MEGA") > 0 {
        line(format!("MEGA={}", t.species.label(num("MEGA"))));
        line(format!("MEGAOBJ={}", t.items.label(num("MEGAOBJ"))));
    }
    if !get("SALVAJE").is_empty() {
        line(String::new());
        line("; Dónde aparece (lugar:modo:probabilidad:nivel mínimo:nivel máximo)".into());
        line(format!("SALVAJE={}", get("SALVAJE")));
    }
    if num("FORMA") == 1 {
        line("FORMA=1".into());
    }
    line(String::new());
    line("; Imágenes: modelo de tamaño y grito (nombre o número de un Pokémon del juego)".into());
    // las megas (100000 o más) usan el modelo de su especie
    let own = if id > 100_000 { id % 50_000 } else { id };
    for k in ["MODELO", "GRITO"] {
        let n = if is_fakemon(id) { num(k) } else { own };
        line(format!("{k}={}", if n == 0 { String::new() } else { t.species.label(n) }));
    }
    out
}

/// Crea la carpeta de la exportación dentro de `dest` y escribe un .txt por Pokémon.
pub fn export(exe: &Path, name: &str, dest: &Path, progress: &Progress) -> Result<Summary, String> {
    let dex = load(&exe.parent().unwrap_or(Path::new(".")).join("data"));
    let dir = new_dir(dest, &format!("Pokédex de {}", clean(name)))?;
    progress.total.store(dex.list.len(), Relaxed);
    let (mut files, mut errors) = (0, String::new());
    for (&id, f) in &dex.list {
        if progress.cancel.load(Relaxed) {
            return Err(format!("Exportación cancelada. Lo que ya salió está en {}.", dir.display()))
        }
        let file = format!("{id:04} {}.txt", clean(f.get("NOMBRE").map_or("Fakemon", |n| n)));
        match std::fs::write(dir.join(&file), sheet(id, f, &dex.tables)) {
            Ok(()) => files += 1,
            Err(e) => _ = write!(errors, "{file}: {e}\r\n"),
        }
        progress.done.fetch_add(1, Relaxed);
    }
    let failed = errors.lines().count();
    if failed > 0 {
        let _ = std::fs::write(dir.join("errores.txt"), errors);
    }
    Ok(Summary { dir, files, failed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exporta_todos() {
        let root = std::env::temp_dir().join(format!("rp_pokedex_{}", std::process::id()));
        let ini = root.join("data").join("fakemon");
        std::fs::create_dir_all(&ini).unwrap();
        std::fs::write(ini.join("5001.ini"), b"; x\r\nNOMBRE=Mega-Thror\r\nTIPO1=7\r\nTIPO2=2\r\nPS=60\r\nHAB1=17\r\nCOLOR=4547783\r\nNV=5:24,1:10\r\nHUEVO1=15\r\nMODELO=572\r\nGRITO=572\r\nEVO=N:20:0:25\r\nDESCRIPCION=Tama\xf1o\r\n").unwrap();
        std::fs::write(ini.join("pokemon_25.ini"), b"EVO=N:30:0:5001\r\n").unwrap();
        let s = export(&root.join("juego.exe"), "prueba", &root, &Progress::default()).unwrap();
        assert_eq!((s.files, s.failed), (1530, 0));
        let read = |f: &str| std::fs::read_to_string(s.dir.join(f)).unwrap();
        let pika = read("0025 Pikachu.txt");
        for l in ["HABOCULTA=Pararrayos", "VEL=90", "COLOR=#fff600", "BEBE=Pichu", "HUEVO1=Campo", "HUEVO2=Hada", "GRITO=Pikachu"] {
            assert!(pika.contains(&format!("\r\n{l}\r\n")), "{l}");
        }
        assert!(pika.contains("EVO=N:30:0:Mega-Thror, P:0:Piedra Lunar:2001 · Raichu, P:0:Piedra Trueno:Raichu"), "{pika}");
        let fake = read("5001 Mega-Thror.txt");
        assert!(fake.contains("NV=1:Placaje, 5:") && fake.contains("DESCRIPCION=Tamaño") && fake.contains("EVO=N:20:0:Pikachu"), "{fake}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
