//! Pruebas: partidas cortas grabadas que el emulador repite solo para ver si algo se rompió.
//! Cada una es una carpeta en `ReloadedPlayer_datos\pruebas\<juego>`; lo que hay dentro lo hace
//! el emulador (ver testrun.rs en gm8emulator).

use crate::config::{Game, data_dir};
use std::path::{Path, PathBuf};

/// Lo que encontró la última comprobación.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Same,
    Picture,
    Different,
    Error,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Report {
    pub outcome: Outcome,
    pub detail: String,
    /// Segundo de la partida en el que se vio la primera diferencia.
    pub second: u32,
}

#[derive(Clone)]
pub struct Test {
    pub name: String,
    pub dir: PathBuf,
    pub report: Option<Report>,
}

impl Test {
    /// Las dos imágenes de la primera diferencia, si las hay.
    pub fn pictures(&self) -> Option<[PathBuf; 2]> {
        let files = ["antes.png", "ahora.png"].map(|f| self.dir.join(f));
        files.iter().all(|f| f.is_file()).then_some(files)
    }
}

fn tests_dir(game: &Game) -> PathBuf {
    data_dir().join("pruebas").join(game.backup_id())
}

fn parse(text: &str) -> Option<Report> {
    let value = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('=')).unwrap_or("");
    let outcome = match value("resultado") {
        "igual" => Outcome::Same,
        "imagen" => Outcome::Picture,
        "distinto" => Outcome::Different,
        "error" => Outcome::Error,
        _ => return None,
    };
    let second = if outcome == Outcome::Picture { value("primera_imagen") } else { value("segundo") };
    Some(Report { outcome, detail: value("detalle").into(), second: second.parse().unwrap_or(0) })
}

fn read_report(dir: &Path) -> Option<Report> {
    parse(&std::fs::read_to_string(dir.join("resultado.txt")).ok()?)
}

pub fn list(game: &Game) -> Vec<Test> {
    let Ok(entries) = std::fs::read_dir(tests_dir(game)) else { return Vec::new() };
    let mut tests: Vec<Test> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("prueba.bin").is_file())
        .map(|dir| Test { name: dir.file_name().unwrap_or_default().to_string_lossy().into_owned(), report: read_report(&dir), dir })
        .collect();
    tests.sort_by_key(|t| t.name.to_lowercase());
    tests
}

/// Quita de un nombre lo que Windows no deja poner en una carpeta.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(60).collect();
    name.trim().trim_end_matches('.').trim_end().to_string()
}

/// Crea la carpeta de una prueba nueva.
pub fn create(game: &Game, name: &str) -> Result<PathBuf, String> {
    let name = clean_name(name);
    let name = if name.is_empty() { format!("Prueba {}", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")) } else { name };
    let dir = tests_dir(game).join(&name);
    if dir.exists() {
        return Err(format!("Ya hay una prueba que se llama \"{name}\"."))
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {}", dir.display(), e))?;
    Ok(dir)
}

/// Si el emulador se cerró sin decir el resultado (lo cerraron o falló), lo deja anotado.
pub fn ensure_report(test: &Test) {
    if read_report(&test.dir).is_none() {
        let text = "resultado=error\ndetalle=el juego se cerró sin terminar la prueba\n";
        let _ = std::fs::write(test.dir.join("resultado.txt"), text);
    }
}

pub fn load_picture(path: &Path) -> Result<eframe::egui::ColorImage, String> {
    let error = |e: String| format!("No se pudo abrir {}: {}", path.display(), e);
    let file = std::fs::File::open(path).map_err(|e| error(e.to_string()))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().map_err(|e| error(e.to_string()))?;
    let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut data).map_err(|e| error(e.to_string()))?;
    if info.color_type != png::ColorType::Rgb || info.bit_depth != png::BitDepth::Eight {
        return Err(error("formato inesperado".into()))
    }
    Ok(eframe::egui::ColorImage::from_rgb([info.width as usize, info.height as usize], &data[..info.buffer_size()]))
}

pub fn delete(test: &Test) -> Result<(), String> {
    std::fs::remove_dir_all(&test.dir).map_err(|e| format!("No se pudo borrar la prueba: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_el_resultado_del_emulador() {
        let r = parse("resultado=distinto\ndetalle=el azar ya no sale igual, en Ruta_1\nsegundo=12\nprimera_imagen=\n").unwrap();
        assert_eq!(r, Report { outcome: Outcome::Different, detail: "el azar ya no sale igual, en Ruta_1".into(), second: 12 });
        let r = parse("resultado=imagen\ndetalle=x\nsegundo=40\nprimera_imagen=7\n").unwrap();
        assert_eq!((r.outcome, r.second), (Outcome::Picture, 7));
        assert_eq!(parse("otra cosa"), None);
    }

    #[test]
    fn el_nombre_sirve_de_carpeta() {
        assert_eq!(clean_name("  Combate: líder 1/2?. "), "Combate líder 12");
        assert_eq!(clean_name("..\\..\\x"), "....x");
        assert_eq!(clean_name("..."), "");
    }
}
