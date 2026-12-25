//! Datos del juego que se pueden cambiar sin tocar el exe: Pokémon salvajes, entrenadores, ataques y lo que
//! aprende cada Pokémon. Se leen de los scripts del juego (con los mods activos). Lo que cambia el usuario va en
//! archivos de texto, uno por tabla, solo con las fichas cambiadas. Al jugar se convierte en un paquete .rpmod
//! que el emulador aplica después de los mods. Sin archivos, el juego usa sus datos originales.

use crate::{config, mods, pokedex};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

// ---------- tablas ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Wild,
    Trainers,
    Moves,
    Learnsets,
}

pub const KINDS: [Kind; 4] = [Kind::Wild, Kind::Trainers, Kind::Moves, Kind::Learnsets];

/// Qué guarda una columna.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    /// En milésimas, como lo cuenta el juego.
    Percent,
    Species,
    Item,
    Move,
    Type,
    Class,
    /// Mínimo y máximo.
    Number(i64, i64),
}

pub const CLASSES: [&str; 3] = ["Físico", "Especial", "Estado"];

const LEVEL: Column = Column::Number(1, 100);

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Wild => "Pokémon salvajes",
            Kind::Trainers => "Entrenadores",
            Kind::Moves => "Ataques",
            Kind::Learnsets => "Aprenden por nivel",
        }
    }

    fn file(self) -> &'static str {
        match self {
            Kind::Wild => "salvajes.txt",
            Kind::Trainers => "entrenadores.txt",
            Kind::Moves => "ataques.txt",
            Kind::Learnsets => "aprenden.txt",
        }
    }

    pub fn columns(self) -> &'static [(&'static str, Column)] {
        match self {
            Kind::Wild => &[
                ("Sale", Column::Percent),
                ("De día", Column::Species),
                ("De noche", Column::Species),
                ("Nivel mín.", LEVEL),
                ("Nivel máx.", LEVEL),
            ],
            Kind::Trainers => &[
                ("Pokémon", Column::Species),
                ("Nivel", LEVEL),
                ("Sube contigo", Column::Number(-50, 50)),
                ("Objeto", Column::Item),
                ("Ataque 1", Column::Move),
                ("Ataque 2", Column::Move),
                ("Ataque 3", Column::Move),
                ("Ataque 4", Column::Move),
            ],
            Kind::Moves => &[
                ("Tipo", Column::Type),
                ("Clase", Column::Class),
                ("Potencia", Column::Number(0, 999)),
                ("Coste de PP", Column::Number(0, 999)),
            ],
            // 200 a 202: al evolucionar
            Kind::Learnsets => &[("Nivel", Column::Number(1, 202)), ("Ataque", Column::Move)],
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Kind::Wild => "Los porcentajes deberían sumar 100; si no, se ajustan solos. Con 0 % no sale nunca.",
            Kind::Trainers => "\"Sube contigo\": el nivel también sube hasta el más alto de tu equipo más ese número. Vacío: nivel fijo. Sin ataques, los elige el juego.",
            Kind::Moves => "Cambia el ataque para todos: tu equipo, los rivales y los salvajes.",
            Kind::Learnsets => "Un solo ataque por nivel. El nivel 200 es al evolucionar.",
        }
    }

    /// Se pueden añadir filas.
    pub fn can_grow(self) -> bool {
        matches!(self, Kind::Wild | Kind::Learnsets)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum Cell {
    Num(i64),
    Empty,
    /// Depende de la historia o de otra cosa: se deja como está.
    Fixed,
}

pub type Row = Vec<Cell>;

pub struct Entry {
    pub key: String,
    pub title: String,
    pub rows: Vec<Row>,
    source: Source,
}

/// Dónde está cada cosa en el script, para cambiar solo eso.
enum Source {
    Wild(WildSource),
    Trainer(TrainerSource),
    /// El número del ataque o del Pokémon basta.
    Id(i64),
}

struct WildSource {
    /// Condición y cuerpo (con sus llaves) de cada fila.
    slots: Vec<(Range<usize>, Range<usize>)>,
    /// `RARO=...` y `SUPER_RARO=...`: tienen que nombrar Pokémon de la lista.
    rare: Vec<Range<usize>>,
}

struct TrainerSource {
    script: &'static str,
    /// Dónde añadir lo que falte (equipos normales).
    end: usize,
    rows: Vec<TrainerRow>,
}

#[derive(Default)]
struct TrainerRow {
    index: usize,
    species: Option<Range<usize>>,
    level: Option<Range<usize>>,
    /// Lo que se suma al nivel en la Liga.
    extra: String,
    item: Option<Range<usize>>,
    /// Solo líderes y similares: después de la orden que elige los ataques.
    after_moves: usize,
    moves: [Option<Range<usize>>; 4],
    /// Equipos normales: `z.AT1[0]=true` dice que los ataques están escritos.
    own_moves: Option<Range<usize>>,
}

pub struct Table {
    pub kind: Kind,
    pub entries: Vec<Entry>,
    /// Fichas cambiadas, completas.
    pub changes: BTreeMap<String, Vec<Row>>,
}

impl Table {
    pub fn rows<'a>(&'a self, entry: &'a Entry) -> &'a [Row] {
        self.changes.get(&entry.key).unwrap_or(&entry.rows)
    }

    /// Guarda los cambios de una ficha; si queda como el original, deja de contar como cambio.
    pub fn set(&mut self, index: usize, rows: Vec<Row>) {
        let entry = &self.entries[index];
        if rows == entry.rows {
            self.changes.remove(&entry.key);
        } else {
            self.changes.insert(entry.key.clone(), rows);
        }
    }
}

pub struct Data {
    scripts: Scripts,
    pub names: pokedex::GameNames,
    pub tables: Vec<Table>,
    /// Cosas de los archivos que no se entendieron o ya no encajan con el juego.
    pub warnings: Vec<String>,
}

// ---------- scripts del juego ----------

const WILD: &str = "AparicionSalvajes";
const TEAMS: &str = "TrainerPokemon";
const LEADERS: &str = "PrepareBattleTrainerSpecific";
const LEAGUE: &str = "PrepareBattleTrainerLiga";
const POWER: &str = "TheoricBaseAttack";
const COST: &str = "TheoricPPAtack";
const TYPE: &str = "TheoricTypeAttack";
const CLASS: &str = "ModeAtack";
const LEARN: &str = "Ataque_Nivel";
const LEARN_INVERSE: &str = "Ataque_Nivel_Inverso";

struct Scripts {
    text: HashMap<String, String>,
    /// Número con el que se llaman: `ex(número, ...)`.
    number: HashMap<String, usize>,
}

/// Los scripts guardan un byte por letra. Así se pueden volver a escribir sin cambiar ninguno.
fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn encode(text: &str) -> Vec<u8> {
    text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
}

impl Scripts {
    fn read(exe: &Path, package: Option<&[u8]>) -> Result<Self, String> {
        let mut file = std::fs::read(exe).map_err(|e| format!("No se pudo leer el juego: {e}"))?;
        let assets = gm8exe::reader::from_exe(&mut file, None::<fn(&str)>, false, true)
            .map_err(|e| format!("No se pudo leer el exe del juego: {e}"))?;
        let mut scripts = Self { text: HashMap::new(), number: HashMap::new() };
        for (i, script) in assets.scripts.iter().enumerate() {
            if let Some(s) = script {
                let name = decode(&s.name.0);
                scripts.number.insert(name.clone(), i);
                scripts.text.insert(name, decode(&s.source.0));
            }
        }
        if let Some(package) = package {
            scripts.apply(package)?;
        }
        Ok(scripts)
    }

    /// Lo mismo que hace el emulador con un paquete .rpmod.
    fn apply(&mut self, data: &[u8]) -> Result<(), String> {
        let mut rest = data.strip_prefix(b"RPMOD1\n").ok_or("el paquete de mods no es válido")?;
        let mut take = |n: usize| -> Result<&[u8], String> {
            let (a, b) = rest.split_at_checked(n).ok_or("el paquete de mods está cortado")?;
            rest = b;
            Ok(a)
        };
        let count = u32::from_le_bytes(take(4)?.try_into().unwrap());
        for _ in 0..count {
            let op = take(1)?[0];
            let mut text = || -> Result<String, String> {
                let n = u32::from_le_bytes(take(4)?.try_into().unwrap());
                Ok(decode(take(n as usize)?))
            };
            let name = text()?;
            let new = text()?;
            let old = self.text.get(&name).cloned().unwrap_or_default();
            let result = match op {
                b'N' => new,
                b'P' => new + &old,
                b'A' => old + &new,
                _ => {
                    let with = text()?;
                    take(4)?;
                    old.replace(&new, &with)
                },
            };
            self.text.insert(name, result);
        }
        Ok(())
    }

    fn get(&self, name: &str) -> &str {
        self.text.get(name).map_or("", |s| s)
    }

    fn call(&self, name: &str) -> String {
        format!("ex({},", self.number.get(name).copied().unwrap_or(0))
    }
}

// ---------- lectura del código ----------

/// Una orden del código, al nivel de llaves en que se busca.
#[derive(Debug)]
enum Item {
    /// `if(cond)cuerpo`, sin else. El cuerpo incluye sus llaves si las tiene.
    If { cond: Range<usize>, body: Range<usize> },
    /// `algo;` sin el punto y coma.
    Order(Range<usize>),
    /// if con else, for, llaves sueltas...
    Other,
}

/// Posición del cierre que corresponde al paréntesis o llave en `open`.
fn closing(s: &str, open: usize, limit: usize) -> usize {
    let b = s.as_bytes();
    let (mut depth, mut quote) = (0, None);
    for i in open..limit {
        match (quote, b[i]) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {},
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'(' | b'{') => depth += 1,
            (None, b')' | b'}') => {
                depth -= 1;
                if depth == 0 {
                    return i
                }
            },
            _ => {},
        }
    }
    limit
}

fn skip_space(s: &str, mut i: usize, end: usize) -> usize {
    while i < end && matches!(s.as_bytes()[i], b' ' | b'\r' | b'\n' | b'\t' | b';') {
        i += 1;
    }
    i
}

fn starts_word(s: &str, i: usize, end: usize, word: &str) -> bool {
    s.as_bytes()[i..end].starts_with(word.as_bytes())
        && !s.as_bytes()[i + word.len()..end].first().is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// Lee una orden desde `i`. Devuelve también dónde acaba.
fn item(s: &str, i: usize, end: usize) -> (Item, usize) {
    let b = s.as_bytes();
    if b[i] == b'{' {
        return (Item::Other, (closing(s, i, end) + 1).min(end))
    }
    for word in ["if", "for", "while", "repeat", "with", "switch"] {
        if starts_word(s, i, end, word) {
            let open = skip_space(s, i + word.len(), end);
            if open >= end || b[open] != b'(' {
                break
            }
            let close = closing(s, open, end);
            let start = skip_space(s, (close + 1).min(end), end);
            if start >= end {
                return (Item::Other, end)
            }
            let (_, mut stop) = item(s, start, end);
            let body = start..stop;
            let next = skip_space(s, stop, end);
            if word == "if" && starts_word(s, next, end, "else") {
                let start = skip_space(s, next + 4, end);
                if start < end {
                    stop = item(s, start, end).1;
                }
                return (Item::Other, stop)
            }
            return (if word == "if" { Item::If { cond: open + 1..close, body } } else { Item::Other }, stop)
        }
    }
    let (mut j, mut depth) = (i, 0);
    while j < end && !(b[j] == b';' && depth == 0) {
        match b[j] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                // en alguna tabla falta el punto y coma: return(85)if(...)
                if depth == 0 && starts_word(s, i, end, "return") && s[j + 1..end].starts_with("if(") {
                    return (Item::Order(i..j + 1), j + 1)
                }
            },
            _ => {},
        }
        j += 1;
    }
    (Item::Order(i..j), (j + 1).min(end))
}

fn items(s: &str, range: Range<usize>) -> Vec<Item> {
    let mut list = Vec::new();
    let mut i = skip_space(s, range.start, range.end);
    while i < range.end {
        let (it, next) = item(s, i, range.end);
        list.push(it);
        i = skip_space(s, next.max(i + 1), range.end);
    }
    list
}

/// Lo de dentro de las llaves, si las tiene.
fn inside(s: &str, body: &Range<usize>) -> Range<usize> {
    if s.as_bytes()[body.start] == b'{' { body.start + 1..closing(s, body.start, body.end) } else { body.clone() }
}

fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Un número, con o sin paréntesis.
fn number(s: &str) -> Option<i64> {
    let s = s.trim();
    let s = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(s);
    s.trim().parse().ok()
}

/// Los números de `argument0=5 || argument0=(6)`, para una condición que solo pregunte eso.
fn any_of(cond: &str, variable: &str) -> Option<Vec<i64>> {
    squeeze(cond).split("||").filter(|p| !p.is_empty()).map(|p| number(p.strip_prefix(variable)?.strip_prefix('=')?)).collect()
}

/// `a+ceil(random(b))` o un número: el menor y el mayor que puede dar.
fn spread(s: &str) -> Option<(i64, i64)> {
    let s = squeeze(s);
    if let Some(n) = number(&s) {
        return Some((n, n))
    }
    let (a, rest) = match s.find("ceil(random(").or_else(|| s.find("floor(random(")) {
        Some(0) => (0, s.as_str()),
        Some(i) => (number(s[..i].strip_suffix('+')?)?, &s[i..]),
        None => return None,
    };
    let (first, rest) = match rest.strip_prefix("ceil(random(") {
        Some(r) => (1, r),
        None => (0, rest.strip_prefix("floor(random(")?),
    };
    let b = number(rest.strip_suffix("))")?)?;
    Some((a + first, a + first + b - 1))
}

type Edits = Vec<(Range<usize>, String)>;

fn edited(source: &str, mut edits: Edits) -> String {
    edits.sort_by_key(|e| (e.0.start, e.0.end));
    let mut out = String::with_capacity(source.len() + 1024);
    let mut last = 0;
    for (range, text) in edits {
        out.push_str(&source[last..range.start]);
        out.push_str(&text);
        last = range.end;
    }
    out.push_str(&source[last..]);
    out
}

// ---------- Pokémon salvajes ----------

fn wild_way(mode: i64) -> &'static str {
    match mode {
        1 => "Hierba o cueva",
        2 => "Agua",
        3 => "Pantano",
        4 => "Buceando",
        5 => "Caña vieja",
        6 => "Caña buena",
        7 => "Supercaña",
        8 => "Arena",
        _ => "Suelo volcánico",
    }
}

fn read_wild(scripts: &Scripts, places: &HashMap<i64, String>) -> Vec<Entry> {
    let s = scripts.get(WILD);
    let mut entries: Vec<Entry> = Vec::new();
    for mode in items(s, 0..s.len()) {
        let Item::If { cond, body } = mode else { continue };
        let Some(&[mode]) = any_of(&s[cond], "ModoAparicion").as_deref() else { continue };
        // el nivel puede ser el mismo para todas las zonas (al pescar)
        let mut level = None;
        for block in items(s, inside(s, &body)) {
            let (cond, body) = match block {
                Item::If { cond, body } => (cond, body),
                Item::Order(r) => {
                    level = s[r].strip_prefix("NV=").and_then(spread).or(level);
                    continue
                },
                Item::Other => continue,
            };
            let cond = squeeze(&s[cond]);
            let rooms: Vec<i64> = cond
                .split("Lugar=(")
                .skip(1)
                .filter_map(|p| p.split_once(')')?.0.parse().ok())
                .collect();
            let Some(&first) = rooms.first() else { continue };
            let Some((rows, source)) = wild_block(s, inside(s, &body), level, scripts) else { continue };
            let mut key = format!("{mode}:{first}");
            while entries.iter().any(|e| e.key == key) {
                key.push('+');
            }
            let mut names: Vec<&str> = Vec::new();
            for room in &rooms {
                let name = places.get(room).map_or("", |n| n);
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
            let place = if names.is_empty() { format!("Sala {first}") } else { names.join(", ") };
            entries.push(Entry { title: format!("{place} · {}", wild_way(mode)), key, rows, source: Source::Wild(source) });
        }
    }
    number_titles(&mut entries);
    entries
}

/// Dos fichas con el mismo título: "… (2)".
fn number_titles(entries: &mut [Entry]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for e in entries {
        let n = seen.entry(e.title.clone()).or_default();
        *n += 1;
        if *n > 1 {
            let _ = write!(e.title, " ({n})");
        }
    }
}

fn wild_block(s: &str, range: Range<usize>, mut level: Option<(i64, i64)>, scripts: &Scripts) -> Option<(Vec<Row>, WildSource)> {
    let list = items(s, range);
    let is_slot = |it: &Item| matches!(it, Item::If { cond, .. } if squeeze(&s[cond.clone()]).starts_with("Valor"));
    if !list.iter().any(is_slot) {
        // todo el bloque depende de otra condición
        let mut inner = list.into_iter().filter_map(|it| match it {
            Item::If { body, .. } => wild_block(s, inside(s, &body), level, scripts),
            _ => None,
        });
        return inner.next()
    }
    let if_else = scripts.call("IfElse") + "Dia,";
    let species = |v: &str| -> Option<(i64, i64)> {
        let v = squeeze(v);
        if let Some(n) = number(&v) {
            return Some((n, n))
        }
        let (a, b) = v.strip_prefix(&if_else)?.strip_suffix(')')?.split_once(',')?;
        Some((number(a)?, number(b)?))
    };
    // `level`: el de la zona; None si no es fijo
    let mut rows: Vec<Row> = Vec::new();
    let mut source = WildSource { slots: Vec::new(), rare: Vec::new() };
    let mut limits: Vec<Option<(i64, i64)>> = Vec::new();
    for it in &list {
        match it {
            Item::Order(r) if rows.is_empty() && s[r.clone()].starts_with("NV=") => level = spread(&s[r.start + 3..r.end]),
            Item::Order(r) if s[r.clone()].starts_with("RARO=") || s[r.clone()].starts_with("SUPER_RARO=") => source.rare.push(r.clone()),
            Item::If { cond, body } if is_slot(it) => {
                // de lo menos a lo más: (mayor, menor sin contar)
                let limit = squeeze(&s[cond.clone()]).split("&&").try_fold((1000, 0), |(hi, lo), part| {
                    if let Some(n) = part.strip_prefix("Valor<=") {
                        Some((number(n)?, lo))
                    } else if let Some(n) = part.strip_prefix("Valor>") {
                        Some((hi, number(n)?))
                    } else {
                        let n = number(part.strip_prefix("Valor=")?)?;
                        Some((n, n - 1))
                    }
                });
                limits.push(limit);
                let (mut who, mut own, mut known) = (None, level, true);
                for order in items(s, inside(s, body)) {
                    let Item::Order(r) = order else {
                        known = false;
                        break
                    };
                    let text = &s[r];
                    if let Some(v) = text.strip_prefix("PK=") {
                        who = species(v);
                    } else if let Some(v) = text.strip_prefix("NV=") {
                        own = spread(v);
                    } else if let Some((v, sign)) = text.strip_prefix("NV+=").map(|v| (v, 1)).or(text.strip_prefix("NV-=").map(|v| (v, -1))) {
                        own = own.zip(spread(v)).map(|((a, b), (c, d))| if sign > 0 { (a + c, b + d) } else { (a - d, b - c) });
                    } else {
                        known = false;
                    }
                }
                let (day, night) = who.filter(|_| known).map_or((Cell::Fixed, Cell::Fixed), |(a, b)| (Cell::Num(a), Cell::Num(b)));
                let (min, max) = own.filter(|_| day != Cell::Fixed).map_or((Cell::Fixed, Cell::Fixed), |(a, b)| (Cell::Num(a), Cell::Num(b)));
                rows.push(vec![Cell::Fixed, day, night, min, max]);
                source.slots.push((cond.clone(), body.clone()));
            },
            // algo cambia el nivel antes de las filas de una forma que no se puede escribir aquí
            Item::Other if rows.is_empty() => level = None,
            _ => {},
        }
    }
    // cada valor de 1 a 1000 va a la última fila que lo acepta, como en el juego
    if let Some(limits) = limits.into_iter().collect::<Option<Vec<_>>>() {
        let mut count = vec![0; rows.len()];
        for value in 1..=1000 {
            if let Some(i) = limits.iter().rposition(|&(hi, lo)| lo < value && value <= hi) {
                count[i] += 1;
            }
        }
        for (row, n) in rows.iter_mut().zip(count) {
            row[0] = Cell::Num(n);
        }
    }
    rows.iter().any(|r| r[1] != Cell::Fixed).then_some((rows, source))
}

fn species_text(day: i64, night: i64, scripts: &Scripts) -> String {
    if day == night { day.to_string() } else { format!("{}Dia,{day},{night})", scripts.call("IfElse")) }
}

fn level_text(min: i64, max: i64) -> String {
    let (min, max) = (min.min(max), min.max(max));
    if min == max { format!("NV={min};") } else { format!("NV={}+ceil(random({}));", min - 1, max - min + 1) }
}

fn edit_wild(entry: &Entry, source: &WildSource, rows: &[Row], s: &str, scripts: &Scripts, edits: &mut Edits) {
    let n = source.slots.len();
    let percent = |row: &Row| if let Cell::Num(p) = row[0] { p.max(0) } else { 0 };
    let total: i64 = rows.iter().map(percent).sum();
    let free = entry.rows[0][0] != Cell::Fixed && total > 0;
    let changed_percent = free && (rows.len() != n || rows.iter().zip(&entry.rows).any(|(a, b)| a[0] != b[0]));
    let mut extra = String::new();
    let (mut sum, mut top) = (0, 1000);
    for (i, row) in rows.iter().enumerate() {
        sum += percent(row);
        let low = if free { 1000 - (sum * 1000 + total / 2) / total } else { 0 };
        let cond = format!("Valor<={top} && Valor>{low}");
        top = low;
        let who = match row[1..3] {
            [Cell::Num(d), Cell::Num(n)] => Some(species_text(d, n, scripts)),
            _ => None,
        };
        let level = match row[3..5] {
            [Cell::Num(a), Cell::Num(b)] => Some(level_text(a, b)),
            _ => None,
        };
        if i >= n {
            if let (Some(who), Some(level), true) = (who, level, free) {
                let _ = write!(extra, " if({cond}){{PK={who};{level}}}");
            }
            continue
        }
        let (old_cond, body) = &source.slots[i];
        let old = &entry.rows[i];
        if changed_percent {
            edits.push((old_cond.clone(), cond));
        }
        if row[1..] == old[1..] {
            continue
        }
        let Some(who) = who else { continue };
        let level = match level {
            Some(l) if row[3..] != old[3..] => l,
            // el nivel sigue escrito como estaba
            _ => items(s, inside(s, body))
                .iter()
                .filter_map(|it| if let Item::Order(r) = it { Some(&s[r.clone()]) } else { None })
                .filter(|o| o.starts_with("NV"))
                .map(|o| format!("{o};"))
                .collect(),
        };
        edits.push((body.clone(), format!("{{PK={who};{level}}}")));
    }
    if !extra.is_empty() {
        let end = source.slots[n - 1].1.end;
        edits.push((end..end, extra));
    }

    // los raros tienen que seguir en la lista: el juego busca ahí su nivel
    let pairs = |rows: &[Row], all: bool| -> Vec<(i64, i64)> {
        let mut list: Vec<&Row> = rows.iter().filter(|r| all || !free || percent(r) > 0).collect();
        list.sort_by_key(|r| -percent(r));
        list.iter().filter_map(|r| if let [Cell::Num(d), Cell::Num(n)] = r[1..3] { Some((d, n)) } else { None }).collect()
    };
    let now = pairs(rows, false);
    let mut swap: Vec<(String, String)> = Vec::new();
    for (i, old) in entry.rows.iter().enumerate() {
        let [Cell::Num(d), Cell::Num(n)] = old[1..3] else { continue };
        let mine = rows.get(i).filter(|r| !free || percent(r) > 0).map(|r| pairs(std::slice::from_ref(r), true)).unwrap_or_default();
        let Some(&(nd, nn)) = mine.first().or(now.first()) else { continue };
        let new = species_text(nd, nn, scripts);
        if !now.contains(&(d, n)) {
            swap.push((species_text(d, n, scripts), new.clone()));
        }
        for one in [d, n] {
            if !now.iter().any(|&(a, b)| a == one || b == one) {
                swap.push((one.to_string(), new.clone()));
            }
        }
    }
    // primero los textos largos: ex(...,día,noche) antes que un número suelto
    swap.sort_by_key(|(a, _)| std::cmp::Reverse(a.len()));
    for r in &source.rare {
        let old = &s[r.clone()];
        let new = swap_words(old, &swap);
        if new != old {
            edits.push((r.clone(), new));
        }
    }
}

/// Cambia palabras enteras en una sola pasada (lo ya cambiado no se vuelve a mirar).
fn swap_words(text: &str, swap: &[(String, String)]) -> String {
    let word = |b: Option<&u8>| b.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let b = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < text.len() {
        let hit = swap.iter().find(|(a, _)| {
            let end = i + a.len();
            // (18).algo es un objeto del juego, no un Pokémon
            let object = b.get(end) == Some(&b')') && b.get(end + 1) == Some(&b'.');
            text[i..].starts_with(a.as_str()) && !(i > 0 && word(b.get(i - 1))) && !word(b.get(end)) && !object
        });
        match hit {
            Some((a, new)) => {
                out.push_str(new);
                i += a.len();
            },
            None => {
                let c = text[i..].chars().next().unwrap();
                out.push(c);
                i += c.len_utf8();
            },
        }
    }
    out
}

// ---------- entrenadores ----------

fn read_trainers(scripts: &Scripts, names: &HashMap<i64, String>, places: &HashMap<i64, String>, characters: &[String]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut leaders = Vec::new();
    for script in [LEADERS, LEAGUE] {
        let s = scripts.get(script);
        for it in items(s, 0..s.len()) {
            let Item::If { cond, body } = it else { continue };
            let Some(&[id]) = any_of(&s[cond], "argument0").as_deref() else { continue };
            let range = inside(s, &body);
            let Some((rows, source)) = team(s, range.clone(), script, scripts) else { continue };
            let text = &s[range];
            let name = text
                .split_once("TRAINER_NAME=")
                .and_then(|(_, t)| character(t.split(';').next()?, scripts, characters))
                .or_else(|| names.get(&id).cloned())
                .unwrap_or_else(|| "Entrenador".into());
            let kind = if script == LEAGUE { "Liga" } else { "especial" };
            leaders.push(id);
            entries.push(Entry { key: id.to_string(), title: format!("{name} · {kind} · n.º {id}"), rows, source: Source::Trainer(source) });
        }
    }
    let s = scripts.get(TEAMS);
    let mut normal = Vec::new();
    for it in items(s, 0..s.len()) {
        let Item::If { cond, body } = it else { continue };
        let Some(&[id]) = any_of(&s[cond], "argument0").as_deref() else { continue };
        if leaders.contains(&id) || normal.iter().any(|e: &Entry| e.key == id.to_string()) {
            continue
        }
        let Some((rows, source)) = team(s, inside(s, &body), TEAMS, scripts) else { continue };
        // los números desde 10000 son la revancha del mismo entrenador
        let (base, again) = if id > 10000 { (id - 10000, " (revancha)") } else { (id, "") };
        let name = names.get(&base).map_or("Entrenador", |n| n);
        let place = places.get(&(base | PLACE)).map(|p| format!(" · {p}")).unwrap_or_default();
        normal.push(Entry { key: id.to_string(), title: format!("{name}{again}{place} · n.º {id}"), rows, source: Source::Trainer(source) });
    }
    entries.append(&mut normal);
    entries
}

/// Marca para guardar "lugar del entrenador N" en el mismo mapa que los nombres de lugares.
const PLACE: i64 = 1 << 40;

/// Nombre escrito en el código como TextCharacter(a) o TextCharacter2(a,b).
fn character(code: &str, scripts: &Scripts, characters: &[String]) -> Option<String> {
    let code = squeeze(code);
    if code.contains("rivalname") {
        return Some("Rival".into())
    }
    let line = |n: &str| characters.get(number(n)? as usize - 1).cloned();
    if let Some(v) = code.strip_prefix(&scripts.call("TextCharacter2")) {
        let (a, b) = v.strip_suffix(')')?.split_once(',')?;
        return Some(format!("{} {}", line(a)?, line(b)?))
    }
    line(code.strip_prefix(&scripts.call("TextCharacter"))?.strip_suffix(')')?)
}

fn team(s: &str, range: Range<usize>, script: &'static str, scripts: &Scripts) -> Option<(Vec<Row>, TrainerSource)> {
    // las cuentas del final (equipo aleatorio del rival) no son parte del equipo
    let text = &s[range.clone()];
    let end = text.find("if(global.mod_rvt[0]>0)").unwrap_or(text.len());
    let plain = script == TEAMS;
    let orders: Vec<Range<usize>> = items(s, range.clone())
        .into_iter()
        .filter_map(|it| if let Item::Order(r) = it { Some(r) } else { None })
        .filter(|r| r.end <= range.start + end)
        .collect();
    // valor de `nombre=...;`: None si no está, Err si está dentro de una condición o más de una vez
    let find = |name: &str| -> Result<Option<Range<usize>>, ()> {
        let name = format!("{name}=");
        let found: Vec<_> = orders.iter().filter(|r| s[(*r).clone()].starts_with(&name)).collect();
        match (found.as_slice(), text[..end].matches(&name).count()) {
            ([], 0) => Ok(None),
            ([r], 1) => Ok(Some(r.start + name.len()..r.end)),
            // el objeto repetido vale el último
            ([.., r], n) if n == found.len() && name.contains("objpoke") => Ok(Some(r.start + name.len()..r.end)),
            _ => Err(()),
        }
    };
    let value = |r: &Result<Option<Range<usize>>, ()>| match r {
        Ok(None) => Cell::Empty,
        Ok(Some(r)) => number(&s[r.clone()]).map_or(Cell::Fixed, |n| if n == 0 { Cell::Empty } else { Cell::Num(n) }),
        Err(()) => Cell::Fixed,
    };
    let limit = scripts.call("setMinMax");
    let mut rows = Vec::new();
    let mut source = TrainerSource { script, end: range.start + end, rows: Vec::new() };
    if plain && end == text.len() {
        source.end = orders.iter().rev().find(|r| &s[(*r).clone()] == "exit").map_or(range.end, |r| r.start);
    }
    for i in 0..6 {
        let n = i + 1;
        let (species, level, item) = if plain {
            (find(&format!("z.PK{n}")), find(&format!("z.NV{n}")), find(&format!("z.OB{n}")))
        } else {
            (find(&format!("global.pkmn2[{i}]")), find(&format!("global.nivel2[{i}]")), find(&format!("global.objpoke2[{i}]")))
        };
        let mut row = TrainerRow { index: i, ..Default::default() };
        let mut cells = vec![value(&species), value(&level), Cell::Empty, value(&item)];
        if let (Cell::Fixed, Ok(Some(r))) = (cells[1], &level) {
            // setMinMax(nivel, el mayor de tu equipo, diferencia)
            let code = squeeze(&s[r.clone()]);
            let parts = code.strip_prefix(&limit).and_then(|c| c.strip_suffix(')')).and_then(|c| c.split_once(",MAX_NV,"));
            if let Some((base, diff)) = parts {
                let digits = base.find(|c: char| !c.is_ascii_digit()).unwrap_or(base.len());
                if let (Some(b), Some(d)) = (number(&base[..digits]), number(diff)) {
                    row.extra = base[digits..].to_string();
                    cells[1] = Cell::Num(b);
                    cells[2] = Cell::Num(d);
                }
            }
        }
        if cells[1] == Cell::Fixed {
            cells[2] = Cell::Fixed;
        }
        for k in 0..4 {
            let m = if plain { find(&format!("z.AT{n}[{}]", k + 1)) } else { find(&format!("global.attack2[{i},{}]", k + 1)) };
            cells.push(value(&m));
            row.moves[k] = m.unwrap_or(None);
        }
        if plain {
            row.own_moves = find(&format!("z.AT{n}[0]")).unwrap_or(None);
        } else {
            if matches!(species, Ok(None)) {
                continue
            }
            // sin ataques escritos, la orden que los elige: ColocaAtaquesX(posición, ...)
            let calls = ["ColocaAtaquesEstrategia", "ColocaAtaquesAltoMando"].map(|c| format!("{}{i},", scripts.call(c)));
            match orders.iter().rev().find(|r| calls.iter().any(|c| s[(*r).clone()].starts_with(c.as_str()))) {
                _ if row.moves.iter().all(|m| m.is_some()) => {},
                Some(r) if row.moves.iter().all(|m| m.is_none()) => row.after_moves = r.end,
                _ => cells[4..].fill(Cell::Fixed),
            }
        }
        row.species = species.unwrap_or(None);
        row.level = level.unwrap_or(None);
        row.item = item.unwrap_or(None);
        rows.push(cells);
        source.rows.push(row);
    }
    rows.iter().any(|r| matches!(r[0], Cell::Num(_))).then_some((rows, source))
}

fn edit_team(entry: &Entry, source: &TrainerSource, rows: &[Row], scripts: &Scripts, edits: &mut Edits) {
    let plain = source.script == TEAMS;
    let mut added = String::new();
    for ((row, old), at) in rows.iter().zip(&entry.rows).zip(&source.rows) {
        let (i, n) = (at.index, at.index + 1);
        let amount = |c: Cell| if let Cell::Num(n) = c { n } else { 0 };
        // cambia el valor donde está; si no está, lo añade
        let mut put = |name: String, place: &Option<Range<usize>>, text: String| match place {
            Some(r) => edits.push((r.clone(), text)),
            None if plain => _ = write!(added, "{name}={text};"),
            None => {
                if let Some(r) = &at.species {
                    edits.push((r.end..r.end, format!(";{name}={text}")));
                }
            },
        };
        let field = |a: &str, b: &str| if plain { format!("z.{a}{n}") } else { format!("global.{b}[{i}]") };
        if row[0] != old[0] && row[0] != Cell::Fixed {
            put(field("PK", "pkmn2"), &at.species, amount(row[0]).to_string());
        }
        if row[1..3] != old[1..3] && row[1] != Cell::Fixed {
            let base = amount(row[1]);
            let text = match row[2] {
                Cell::Num(d) => format!("{}{base}{},MAX_NV,{d})", scripts.call("setMinMax"), at.extra),
                _ => base.to_string(),
            };
            put(field("NV", "nivel2"), &at.level, text);
        }
        if row[3] != old[3] && row[3] != Cell::Fixed {
            put(field("OB", "objpoke2"), &at.item, amount(row[3]).to_string());
        }
        if row[4..] != old[4..] && !row[4..].contains(&Cell::Fixed) {
            let moves: Vec<i64> = row[4..].iter().map(|c| amount(*c)).collect();
            let chosen = moves.iter().any(|&m| m > 0);
            if plain {
                // sin ninguno, vuelve a elegirlos el juego
                put(format!("z.AT{n}[0]"), &at.own_moves, chosen.to_string());
                for (k, m) in moves.iter().enumerate() {
                    put(format!("z.AT{n}[{}]", k + 1), &at.moves[k], m.to_string());
                }
            } else if let [Some(a), Some(b), Some(c), Some(d)] = &at.moves {
                for (place, m) in [a, b, c, d].into_iter().zip(&moves) {
                    edits.push((place.clone(), m.to_string()));
                }
            } else if chosen {
                // el juego vigila estos valores: se cambian entre sus dos órdenes de seguridad
                let guard = |name: &str| scripts.call(name).replace(',', ")");
                let mut text = format!(";{};", guard("GetSecurityPK2"));
                for (k, m) in moves.iter().enumerate() {
                    let _ = write!(text, "global.attack2[{i},{}]={m};", k + 1);
                }
                let _ = write!(text, "{}", guard("SecurityPK2"));
                edits.push((at.after_moves..at.after_moves, text));
            }
        }
    }
    if !added.is_empty() {
        edits.push((source.end..source.end, added));
    }
}

// ---------- ataques ----------

/// Tabla de `if(argument0=N)return(V);`: la primera respuesta de cada número.
fn answers(s: &str) -> HashMap<i64, i64> {
    let mut map = HashMap::new();
    let mut taken: Vec<i64> = Vec::new();
    for it in items(s, 0..s.len()) {
        let Item::If { cond, body } = it else { continue };
        let Some(ids) = any_of(&s[cond], "argument0") else { continue };
        let value = squeeze(&s[inside(s, &body)]);
        let value = value.trim_end_matches(';').strip_prefix("return").and_then(|v| number(v).or_else(|| number(v.strip_prefix('(')?.strip_suffix(')')?)));
        for id in ids {
            if !taken.contains(&id) {
                match value {
                    Some(v) => _ = map.entry(id).or_insert(v),
                    None => taken.push(id),
                }
            }
        }
    }
    map
}

fn read_moves(scripts: &Scripts, names: &pokedex::GameNames) -> Vec<Entry> {
    let tables = [TYPE, CLASS, POWER, COST].map(|t| answers(scripts.get(t)));
    names
        .list(Column::Move)
        .iter()
        .filter(|(id, _)| (1..=1000).contains(id))
        .filter_map(|(id, name)| {
            let row: Row = tables.iter().map(|t| t.get(id).map_or(Cell::Fixed, |v| Cell::Num(*v))).collect();
            row.iter().any(|c| *c != Cell::Fixed).then(|| Entry {
                key: id.to_string(),
                title: name.clone(),
                rows: vec![row],
                source: Source::Id(*id),
            })
        })
        .collect()
}

fn read_learnsets(scripts: &Scripts, names: &pokedex::GameNames) -> Vec<Entry> {
    let s = scripts.get(LEARN);
    let mut entries: Vec<Entry> = Vec::new();
    for it in items(s, 0..s.len()) {
        let Item::If { cond, body } = it else { continue };
        let Some(ids) = any_of(&s[cond], "PK") else { continue };
        let mut rows: Vec<Row> = Vec::new();
        for it in items(s, inside(s, &body)) {
            let Item::If { cond, body } = it else { continue };
            let Some(levels) = any_of(&s[cond], "NV") else { continue };
            let value = squeeze(&s[body]);
            let Some(attack) = value.trim_end_matches(';').strip_prefix("return").and_then(number) else { continue };
            for level in levels {
                if !rows.iter().any(|r| r[0] == Cell::Num(level)) {
                    rows.push(vec![Cell::Num(level), Cell::Num(attack)]);
                }
            }
        }
        for id in ids {
            if !entries.iter().any(|e| e.key == id.to_string()) {
                let title = names.label(Column::Species, id);
                entries.push(Entry { key: id.to_string(), title, rows: rows.clone(), source: Source::Id(id) });
            }
        }
    }
    entries.sort_by_key(|e| if let Source::Id(id) = e.source { id } else { 0 });
    entries
}

// ---------- leer y guardar ----------

fn dir(game: &config::Game) -> PathBuf {
    config::data_dir().join("datos").join(game.backup_id())
}

/// Carpeta de los archivos con los cambios.
pub fn folder(game: &config::Game) -> PathBuf {
    dir(game)
}

fn files(game: &config::Game) -> Vec<PathBuf> {
    KINDS.iter().map(|k| dir(game).join(k.file())).filter(|p| p.is_file()).collect()
}

/// Lee los datos del juego y los cambios guardados. Tarda uno o dos segundos.
pub fn load(game: &config::Game) -> Result<Data, String> {
    let package = mods::any_enabled(&game.dir()).then(mods::package);
    let scripts = Scripts::read(&game.exe, package)?;
    let mut data = read_all(scripts, &game.dir());
    for i in 0..data.tables.len() {
        let path = dir(game).join(data.tables[i].kind.file());
        if let Ok(text) = std::fs::read_to_string(&path) {
            data.read_changes(i, &text);
        }
    }
    Ok(data)
}

fn read_all(scripts: Scripts, game_dir: &Path) -> Data {
    let names = pokedex::GameNames::load(&game_dir.join("data"));
    let text = |file: &str| read_text(&scripts, game_dir, file);
    let (place_names, characters) = (text("txt_places"), text("txt_character"));
    let mut places: HashMap<i64, String> = HashMap::new();
    let s = scripts.get("NameLugar");
    let call = scripts.call("TextPlace");
    for it in items(s, 0..s.len()) {
        let Item::If { cond, body } = it else { continue };
        let Some(rooms) = any_of(&s[cond], "argument0") else { continue };
        // si depende de algo, vale el primer nombre
        let name = s[body].split_once(&call).and_then(|(_, t)| number(t.split(')').next()?)).and_then(|n| place_names.get(n as usize - 1));
        for room in rooms {
            if let Some(name) = name {
                places.entry(room).or_insert_with(|| name.clone());
            }
        }
    }
    let mut trainers: HashMap<i64, String> = HashMap::new();
    let s = scripts.get("TrainerCreation");
    for it in items(s, 0..s.len()) {
        let Item::If { cond, body } = it else { continue };
        let room = any_of(&s[cond], "room").and_then(|r| r.first().copied());
        for part in s[body].split("z.INDEX=").skip(1) {
            let Some((id, rest)) = part.split_once(';') else { continue };
            let Some(id) = number(id) else { continue };
            let name = rest.split_once("z.name=").and_then(|(_, t)| character(t.split(';').next()?, &scripts, &characters));
            if let Some(name) = name {
                trainers.entry(id).or_insert(name);
            }
            if let Some(place) = room.and_then(|r| places.get(&r)).cloned() {
                places.entry(id | PLACE).or_insert(place);
            }
        }
    }
    let tables = KINDS.map(|kind| Table {
        kind,
        entries: match kind {
            Kind::Wild => read_wild(&scripts, &places),
            Kind::Trainers => read_trainers(&scripts, &trainers, &places, &characters),
            Kind::Moves => read_moves(&scripts, &names),
            Kind::Learnsets => read_learnsets(&scripts, &names),
        },
        changes: BTreeMap::new(),
    });
    Data { scripts, names, tables: tables.into(), warnings: Vec::new() }
}

/// Líneas de un texto del juego (data\text\es\*.dll), que va cifrado letra a letra.
fn read_text(scripts: &Scripts, game_dir: &Path, name: &str) -> Vec<String> {
    let path = game_dir.join("data").join("text").join("es").join(format!("{name}.dll"));
    let key = answers(scripts.get("ValuesAdjustment6"));
    let bytes = std::fs::read(path).unwrap_or_default();
    // &{a} es á: la lista está en el código, como "&{a}","á"
    let marks: Vec<(String, String)> = scripts
        .get("SpecialChars")
        .split("txt,\"")
        .skip(1)
        .filter_map(|p| p.split_once("\")")?.0.split_once("\",\""))
        .map(|(a, b)| (a.to_string(), crate::sprites::text(&encode(b))))
        .collect();
    bytes
        .split(|&b| b == b'\n')
        .map(|line| {
            let line: Vec<u8> = line.iter().filter(|&&b| b != b'\r').map(|&b| key.get(&(b as i64)).map_or(b, |&c| c as u8)).collect();
            let line = marks.iter().fold(crate::sprites::text(&line), |l, (a, b)| l.replace(a, b));
            line.trim().to_string()
        })
        .collect()
}

impl Data {
    /// Texto de una celda en los archivos.
    fn cell_text(&self, column: Column, cell: Cell) -> String {
        match (cell, column) {
            (Cell::Empty, _) => "-".into(),
            (Cell::Fixed, _) => "*".into(),
            (Cell::Num(n), Column::Percent) => format!("{}%", percent_text(n)),
            (Cell::Num(n), Column::Number(..)) => n.to_string(),
            (Cell::Num(n), _) => self.names.label(column, n),
        }
    }

    fn cell(&self, column: Column, text: &str) -> Option<Cell> {
        let text = text.trim();
        if matches!(text, "-" | "*" | "") {
            return Some(if text == "*" { Cell::Fixed } else { Cell::Empty })
        }
        if column == Column::Percent {
            let n: f64 = text.trim_end_matches('%').trim().replace(',', ".").parse().ok()?;
            return (0.0..=100.0).contains(&n).then_some(Cell::Num((n * 10.0).round() as i64))
        }
        let digits = text.find(|c: char| !c.is_ascii_digit() && c != '-').unwrap_or(text.len());
        let n = match text[..digits].parse::<i64>() {
            Ok(n) => n,
            Err(_) => self.names.find(column, text)?,
        };
        if let Column::Number(min, max) = column {
            return (min..=max).contains(&n).then_some(Cell::Num(n))
        }
        Some(Cell::Num(n))
    }

    fn changes_text(&self, table: &Table) -> String {
        let columns = table.kind.columns();
        let mut out = format!(
            "; {}: solo lo que has cambiado. Borra una ficha, o el archivo, para volver al original.\r\n; {}\r\n; \"-\" es vacío y \"*\" es algo que decide el juego.\r\n",
            table.kind.title(),
            columns.iter().map(|c| c.0).collect::<Vec<_>>().join(" | ")
        );
        for (key, rows) in &table.changes {
            let title = table.entries.iter().find(|e| &e.key == key).map_or("", |e| &e.title);
            let _ = write!(out, "\r\n[{key}] {title}\r\n");
            for row in rows {
                let cells: Vec<String> = row.iter().zip(columns).map(|(c, col)| self.cell_text(col.1, *c)).collect();
                let _ = write!(out, "{}\r\n", cells.join(" | "));
            }
        }
        out
    }

    /// Lee los cambios de un archivo. Lo que no encaja se avisa y queda como en el juego.
    fn read_changes(&mut self, table: usize, text: &str) {
        let kind = self.tables[table].kind;
        let columns = kind.columns();
        let mut found: Vec<(String, Vec<Row>)> = Vec::new();
        for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') {
                continue
            }
            if let Some((key, _)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
                found.push((key.trim().to_string(), Vec::new()));
                continue
            }
            let row: Option<Row> = line.split('|').zip(columns).map(|(c, col)| self.cell(col.1, c)).collect();
            match (found.last_mut(), row.filter(|r| r.len() == columns.len())) {
                (Some((_, rows)), Some(row)) => rows.push(row),
                _ => self.warnings.push(format!("{}, línea {}: no se entiende.", kind.file(), i + 1)),
            }
        }
        for (key, mut rows) in found {
            let Some(at) = self.tables[table].entries.iter().position(|e| e.key == key) else {
                self.warnings.push(format!("{}: la ficha [{key}] no está en este juego.", kind.file()));
                continue
            };
            let original = &self.tables[table].entries[at].rows;
            if kind != Kind::Learnsets {
                // faltan filas: se quedan como estaban; y lo que decide el juego no se puede cambiar
                rows.extend(original.iter().skip(rows.len()).cloned());
                if !kind.can_grow() {
                    rows.truncate(original.len());
                }
                for (row, old) in rows.iter_mut().zip(original) {
                    for (c, o) in row.iter_mut().zip(old) {
                        if *c == Cell::Fixed || *o == Cell::Fixed {
                            *c = *o;
                        }
                    }
                }
            }
            self.tables[table].set(at, rows);
        }
    }

    /// Guarda una tabla. Sin cambios, borra el archivo.
    pub fn save(&self, game: &config::Game, table: usize) -> Result<(), String> {
        let table = &self.tables[table];
        let path = dir(game).join(table.kind.file());
        let result = if table.changes.is_empty() {
            if path.exists() { std::fs::remove_file(&path) } else { Ok(()) }
        } else {
            std::fs::create_dir_all(dir(game)).and_then(|()| std::fs::write(&path, self.changes_text(table)))
        };
        result.map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))
    }

    /// Los scripts cambiados, con su texto completo.
    fn changed_scripts(&self) -> Vec<(&'static str, String)> {
        let mut edits: Vec<(&'static str, Edits)> =
            [WILD, TEAMS, LEADERS, LEAGUE, TYPE, CLASS, POWER, COST, LEARN, LEARN_INVERSE].map(|s| (s, Vec::new())).into();
        let into = |script: &str| -> usize { edits.iter().position(|(s, _)| *s == script).unwrap() };
        let mut list: Vec<(usize, Edits)> = Vec::new();
        for table in &self.tables {
            for entry in table.entries.iter() {
                let Some(rows) = table.changes.get(&entry.key) else { continue };
                match &entry.source {
                    Source::Wild(source) => {
                        let mut e = Vec::new();
                        edit_wild(entry, source, rows, self.scripts.get(WILD), &self.scripts, &mut e);
                        list.push((into(WILD), e));
                    },
                    Source::Trainer(source) => {
                        let mut e = Vec::new();
                        edit_team(entry, source, rows, &self.scripts, &mut e);
                        list.push((into(source.script), e));
                    },
                    Source::Id(id) if table.kind == Kind::Moves => {
                        for ((cell, old), script) in rows[0].iter().zip(&entry.rows[0]).zip([TYPE, CLASS, POWER, COST]) {
                            if let (Cell::Num(n), true) = (cell, cell != old) {
                                list.push((into(script), vec![(0..0, format!("if(argument0={id})return({n}); "))]));
                            }
                        }
                    },
                    Source::Id(id) => {
                        let pairs: Vec<(i64, i64)> = rows
                            .iter()
                            .filter_map(|r| if let [Cell::Num(level), Cell::Num(attack)] = r[..] { Some((level, attack)) } else { None })
                            .collect();
                        let (mut direct, mut inverse) = (format!(" if(PK={id}){{"), format!(" if(PK={id}){{"));
                        let mut sorted = pairs.clone();
                        sorted.sort();
                        for (level, attack) in sorted {
                            let _ = write!(direct, "if(NV={level})return({attack}); ");
                            let _ = write!(inverse, "if(AT={attack})return({level}); ");
                        }
                        direct.push_str("return(0);}");
                        inverse.push_str("return(false);}");
                        for (script, text) in [(LEARN, direct), (LEARN_INVERSE, inverse)] {
                            // justo después de `PK=ex(…,PK,"NV");`
                            let s = self.scripts.get(script);
                            let call = format!("PK={}PK", self.scripts.call("TieneAprendizajeEspecifico"));
                            if let Some(at) = s.find(&call).and_then(|i| Some(i + s[i..].find(';')? + 1)) {
                                list.push((into(script), vec![(at..at, text)]));
                            }
                        }
                    },
                }
            }
        }
        for (i, e) in list {
            edits[i].1.extend(e);
        }
        edits.into_iter().filter(|(_, e)| !e.is_empty()).map(|(s, e)| (s, edited(self.scripts.get(s), e))).collect()
    }

    /// Paquete .rpmod con los scripts cambiados.
    fn package(&self) -> Vec<u8> {
        let scripts = self.changed_scripts();
        let mut out = b"RPMOD1\n".to_vec();
        out.extend((scripts.len() as u32).to_le_bytes());
        for (name, text) in scripts {
            out.push(b'N');
            for bytes in [encode(name), encode(&text)] {
                out.extend((bytes.len() as u32).to_le_bytes());
                out.extend(bytes);
            }
        }
        out
    }
}

/// Milésimas como porcentaje: 15, 0.3.
pub fn percent_text(n: i64) -> String {
    if n % 10 == 0 { (n / 10).to_string() } else { format!("{}.{}", n / 10, n % 10) }
}

/// Prepara el paquete con los cambios de un juego. None si no hay cambios.
/// Se guarda hecho y solo se repite si cambia el exe, los mods o los archivos.
pub fn package_path(game: &config::Game) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    let files = files(game);
    if files.is_empty() {
        return Ok(None)
    }
    let mut stamp = format!("{} mods={}", env!("CARGO_PKG_VERSION"), mods::any_enabled(&game.dir()));
    let _ = write!(stamp, " paquete={}", mods::package().len());
    for path in std::iter::once(&game.exe).chain(&files) {
        let m = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let _ = write!(stamp, "\n{} {} {:?}", path.display(), m.len(), m.modified().ok());
    }
    let (package, mark) = (dir(game).join("cambios.rpmod"), dir(game).join("cambios.txt"));
    if package.is_file() && std::fs::read_to_string(&mark).is_ok_and(|t| t == stamp) {
        return Ok(Some((package, Vec::new())))
    }
    let data = load(game)?;
    std::fs::write(&package, data.package()).map_err(|e| e.to_string())?;
    // con avisos se vuelve a hacer cada vez, para que se sigan viendo
    if data.warnings.is_empty() {
        std::fs::write(&mark, stamp).map_err(|e| e.to_string())?;
    } else {
        let _ = std::fs::remove_file(&mark);
    }
    Ok(Some((package, data.warnings)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Con un juego de verdad: DATOS_EXE=ruta cargo test datos
    fn real() -> Option<Data> {
        let exe = PathBuf::from(std::env::var_os("DATOS_EXE")?);
        let scripts = Scripts::read(&exe, Some(mods::package())).unwrap();
        Some(read_all(scripts, exe.parent().unwrap()))
    }

    #[test]
    fn vuelca() {
        let (Some(mut data), Some(out)) = (real(), std::env::var_os("DATOS_SALIDA")) else { return };
        for i in 0..4 {
            let all = data.tables[i].entries.iter().map(|e| (e.key.clone(), e.rows.clone())).collect();
            data.tables[i].changes = all;
            std::fs::write(Path::new(&out).join(data.tables[i].kind.file()), data.changes_text(&data.tables[i])).unwrap();
        }
    }

    /// Cambia todo lo que se puede cambiar y comprueba que el código nuevo dice justo eso.
    #[test]
    fn todo_se_puede_cambiar() {
        let Some(mut data) = real() else { return };
        for table in &mut data.tables {
            for i in 0..table.entries.len() {
                let mut rows = table.entries[i].rows.clone();
                for (r, row) in rows.iter_mut().enumerate() {
                    for (c, cell) in row.iter_mut().enumerate() {
                        let Cell::Num(n) = cell else { continue };
                        *n = match table.kind.columns()[c].1 {
                            Column::Percent => continue,
                            Column::Species => (*n + 7 + i as i64) % 700 + 1,
                            Column::Number(min, max) if table.kind == Kind::Wild => (*n + 3).clamp(min, max),
                            Column::Number(..) if table.kind == Kind::Learnsets => r as i64 + 1,
                            Column::Number(min, max) => (*n + 1).clamp(min, max),
                            Column::Item | Column::Move => (*n + 5) % 400 + 1,
                            Column::Type => *n % 18 + 1,
                            Column::Class => (*n + 1) % 3,
                        };
                    }
                }
                if table.kind == Kind::Wild && rows.iter().all(|r| matches!(r[0], Cell::Num(_))) {
                    if rows.iter().all(|r| !r.contains(&Cell::Fixed)) {
                        rows.push(vec![Cell::Num(0), Cell::Num(150), Cell::Num(151), Cell::Num(5), Cell::Num(9)]);
                    }
                    let n = rows.len() as i64;
                    for (r, row) in rows.iter_mut().enumerate() {
                        row[0] = Cell::Num(1000 * (r as i64 + 1) / n - 1000 * r as i64 / n);
                    }
                }
                if table.kind == Kind::Trainers && matches!(rows[0][4], Cell::Empty | Cell::Num(_)) && !rows[0].contains(&Cell::Fixed) {
                    for k in 0..4 {
                        rows[0][4 + k] = Cell::Num(10 + k as i64);
                    }
                    rows[0][3] = Cell::Num(115);
                }
                table.set(i, rows);
            }
        }
        if let Some(out) = std::env::var_os("DATOS_SALIDA") {
            let out = Path::new(&out).join("cambiado");
            std::fs::create_dir_all(&out).unwrap();
            for t in &data.tables {
                std::fs::write(out.join(t.kind.file()), data.changes_text(t)).unwrap();
            }
            std::fs::write(out.join("cambios.rpmod"), data.package()).unwrap();
        }
        // el archivo de texto dice lo mismo que la memoria
        for i in 0..data.tables.len() {
            let text = data.changes_text(&data.tables[i]);
            let before = std::mem::take(&mut data.tables[i].changes);
            data.read_changes(i, &text);
            assert!(before == data.tables[i].changes, "{:?}", data.tables[i].kind);
        }
        assert_eq!(data.warnings, Vec::<String>::new());
        let mut wrong = Vec::new();
        let exe = PathBuf::from(std::env::var_os("DATOS_EXE").unwrap());
        let mut scripts = Scripts::read(&exe, Some(mods::package())).unwrap();
        scripts.apply(&data.package()).unwrap();
        let again = read_all(scripts, exe.parent().unwrap());
        for (a, b) in data.tables.iter().zip(&again.tables) {
            assert_eq!(a.entries.len(), b.entries.len());
            for (x, y) in a.entries.iter().zip(&b.entries) {
                if a.rows(x) != y.rows {
                    wrong.push(format!("{} {}\n  quería {:?}\n  salió  {:?}", x.key, x.title, a.rows(x), y.rows));
                }
            }
        }
        assert!(wrong.is_empty(), "{} mal\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
    }
}
