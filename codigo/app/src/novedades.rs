//! Las novedades que lee el jugador (novedades.txt): por versión, con fecha y por temas.

use chrono::{Datelike, NaiveDate};

const TEXT: &str = include_str!("../novedades.txt");
/// Lo que se avisa en las versiones que los dos jugadores necesitan.
pub const TOGETHER: &str = "Obligatoria para jugar juntos: los dos necesitan esta versión.";
const MONTHS: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

pub struct Version {
    pub launcher: String,
    pub game_mod: String,
    /// None: todavía no está publicada.
    pub date: Option<NaiveDate>,
    pub together: bool,
    pub topics: Vec<(String, Vec<String>)>,
}

impl Version {
    pub fn title(&self) -> String {
        let name = if self.launcher.starts_with(|c: char| c.is_ascii_digit()) { format!("Versión {}", self.launcher) } else { "Próxima versión".into() };
        format!("{name} · mod {}", self.game_mod)
    }

    pub fn when(&self) -> String {
        self.date.map_or("Sin publicar".into(), |d| format!("{} de {} de {}", d.day(), MONTHS[d.month0() as usize], d.year()))
    }

    /// En texto corrido: es lo que enseñan la página de descargas y los launchers anteriores antes de actualizar.
    fn plain(&self) -> String {
        let mut out = self.when();
        if self.together {
            out += &format!("\n{TOGETHER}");
        }
        for (topic, lines) in &self.topics {
            out += &format!("\n\n{topic}");
            for l in lines {
                out += &format!("\n- {l}");
            }
        }
        out
    }
}

/// Todas las versiones, la más nueva primero, con los temas de PC.
pub fn all() -> Vec<Version> {
    parse(TEXT).unwrap_or_default()
}

fn parse(text: &str) -> Result<Vec<Version>, String> {
    let mut versions: Vec<Version> = Vec::new();
    for line in text.lines().map(|l| l.trim().trim_start_matches('\u{feff}')).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let bad = || format!("novedades.txt: no se entiende «{line}»");
        if let Some(head) = line.strip_prefix("==") {
            let f: Vec<&str> = head.split('|').map(str::trim).collect();
            let date = match f.get(2) {
                Some(&"-") => None,
                Some(d) => Some(NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| bad())?),
                None => return Err(bad()),
            };
            let together = match f.get(3) {
                None => false,
                Some(&"juntos") => true,
                Some(_) => return Err(bad()),
            };
            versions.push(Version { launcher: f[0].into(), game_mod: f[1].into(), date, together, topics: Vec::new() });
            continue
        }
        let topics = &mut versions.last_mut().ok_or_else(bad)?.topics;
        if let Some(topic) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            topics.push((topic.into(), Vec::new()));
        } else {
            let text = line.strip_prefix("- ").ok_or_else(bad)?;
            topics.last_mut().ok_or_else(bad)?.1.push(text.into());
        }
    }
    for v in &mut versions {
        v.topics.retain(|t| t.0 != "Android");
    }
    Ok(versions)
}

/// Las notas de la versión que se publica, sacadas de novedades.txt. `version` va como «v1.2.3».
#[cfg_attr(not(feature = "prueba_local"), allow(dead_code))]
pub fn release_notes(text: &str, version: &str) -> Result<String, String> {
    let versions = parse(text)?;
    let v = versions.first().ok_or("novedades.txt está vacío")?;
    if format!("v{}", v.launcher) != version || v.date.is_none() {
        return Err(format!("El primer bloque de novedades.txt debe ser el de la {version}, con su fecha."))
    }
    let plain = v.plain();
    // los launchers hasta la 1.26.8 enseñan 2000 caracteres
    if plain.chars().count() > 2000 {
        return Err("Las novedades pasan de 2000 caracteres: los launchers anteriores las cortarían.".into())
    }
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "# nota\n== 1.27.0 | 10.68 | 2027-01-05 | juntos\n[Regalos]\n- Uno.\n- Dos.\n[Android]\n- Solo ahí.\n\n== 1.26.8 | 10.65 | 2026-12-29\n[Mochila]\n- Tres.\n";

    #[test]
    fn el_archivo_que_va_dentro_esta_bien_escrito() {
        let v = parse(TEXT).unwrap();
        assert!(v.len() > 1);
        assert!(v.iter().all(|v| !v.topics.is_empty() && v.topics.iter().all(|t| !t.1.is_empty())));
        assert!(v.windows(2).all(|w| w[0].date.is_none_or(|d| Some(d) >= w[1].date)));
        // solo la primera puede estar sin publicar
        assert!(v[1..].iter().all(|v| v.date.is_some()));
        assert!(v[0].plain().chars().count() <= 2000);
    }

    #[test]
    fn notas_de_la_version_que_se_publica() {
        let notes = release_notes(TWO, "v1.27.0").unwrap();
        assert_eq!(notes, format!("5 de enero de 2027\n{TOGETHER}\n\nRegalos\n- Uno.\n- Dos."));
        assert!(release_notes(TWO, "v1.28.0").is_err());
        assert!(release_notes(&TWO.replace("2027-01-05", "-"), "v1.27.0").is_err());
    }

    #[test]
    fn titulos_y_fechas() {
        let v = parse(TWO).unwrap();
        assert_eq!((v[0].title().as_str(), v[1].when().as_str()), ("Versión 1.27.0 · mod 10.68", "29 de diciembre de 2026"));
        assert!(v[0].together && !v[1].together);
        assert_eq!(parse("== próxima | 10.68 | -\n").unwrap()[0].title(), "Próxima versión · mod 10.68");
    }

    #[test]
    fn lo_mal_escrito_se_dice() {
        for bad in ["- suelta\n", "== 1.0 | 1\n", "== 1.0 | 1 | ayer\n", "== 1.0 | 1 | - | otro\n", "== 1.0 | 1 | -\n- sin tema\n", "== 1.0 | 1 | -\n[T]\nsin guion\n"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
