//! Los regalos por código que se publican en el repositorio. El mod los lee de la carpeta data del juego.

use crate::config;
use chrono::NaiveDate;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn codes_path() -> PathBuf {
    config::data_dir().join("regalos.txt")
}

/// Los que tienen fecha van en otro archivo: los launchers hasta la 1.26.8 entregarían fuera de plazo uno con campos de más.
fn dated_path() -> PathBuf {
    config::data_dir().join("regalos_fechas.txt")
}

/// La última fecha que dio el servidor.
fn seen_path() -> PathBuf {
    config::data_dir().join("regalos_hora.txt")
}

/// Deja en la carpeta del juego los regalos activos hoy.
pub fn write_for_game(dir: &Path) {
    let data = dir.join("data");
    if !data.is_dir() {
        return
    }
    let codes = std::fs::read_to_string(codes_path());
    let dated = std::fs::read_to_string(dated_path());
    if codes.is_err() && dated.is_err() {
        return
    }
    let active = active_codes(&codes.unwrap_or_default(), &dated.unwrap_or_default(), today());
    let _ = std::fs::write(data.join("regalos.txt"), active);
}

/// La fecha de hoy: la del PC, pero nunca anterior a la última que dio el servidor. Atrasar el reloj no revive un regalo;
/// adelantarlo sin internet sí abre antes uno que ya se había descargado.
fn today() -> NaiveDate {
    let pc = chrono::Local::now().date_naive();
    let seen = std::fs::read_to_string(seen_path()).ok().and_then(|t| date(t.trim()));
    seen.map_or(pc, |s| s.max(pc))
}

/// AAAA-MM-DD, con todas sus cifras.
fn date(text: &str) -> Option<NaiveDate> {
    (text.len() == 10).then(|| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()).flatten()
}

/// Los de siempre y, de los que tienen fecha, los que valen ese día. El mod recibe el último día en el campo 9.
fn active_codes(codes: &str, dated: &str, day: NaiveDate) -> String {
    let code = |l: &str| l.split('|').next().unwrap_or("").to_string();
    let mut used: Vec<String> = codes.lines().map(code).collect();
    let mut out = codes.to_string();
    for l in dated.lines() {
        let Some((from, to, gift)) = split_dated(l) else { continue };
        if from.is_some_and(|d| day < d) || to.is_some_and(|d| day > d) || used.contains(&code(gift)) {
            continue
        }
        used.push(code(gift));
        let mut fields: Vec<String> = gift.split('|').map(String::from).collect();
        fields.resize(8, String::new());
        fields.push(to.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default());
        out += &fields.join("|");
        out += "\r\n";
    }
    out
}

/// INICIO|FIN|regalo. Las dos fechas pueden ir vacías; una mal escrita anula la línea.
fn split_dated(line: &str) -> Option<(Option<NaiveDate>, Option<NaiveDate>, &str)> {
    let mut parts = line.splitn(3, '|');
    let mut day = || match parts.next()?.trim() {
        "" => Some(None),
        t => date(t).map(Some),
    };
    let (from, to) = (day()?, day()?);
    Some((from, to, parts.next()?))
}

/// Aparta el reglas_nueva.txt que haya en la carpeta del juego: el mod lo aplicaría a las partidas nuevas.
pub fn set_aside_old_rules(dir: &Path) -> std::io::Result<()> {
    set_aside(&dir.join("data").join("reglas_nueva.txt"), &config::data_dir().join("copias_contenido"))
}

/// Mueve el archivo a la carpeta de copias sin pisar lo que ya haya en ella.
fn set_aside(file: &Path, into: &Path) -> std::io::Result<()> {
    if !file.is_file() {
        return Ok(())
    }
    std::fs::create_dir_all(into)?;
    let mut to = into.join("reglas_nueva.txt");
    if to.exists() {
        to = into.join(format!("reglas_nueva {}.txt", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S%.3f")));
    }
    if std::fs::rename(file, &to).is_err() {
        // el juego puede estar en otra unidad: se copia y solo entonces se quita el original
        let content = std::fs::read(file)?;
        std::fs::File::create_new(&to)?.write_all(&content)?;
        std::fs::remove_file(file)?;
    }
    Ok(())
}

/// Solo las líneas con forma de regalo: CODIGO|objeto o pokemon|número|cantidad|nivel, o CODIGO|competitivo|número||nivel|shiny|movimientos|habilidad. El juego lee cp1252.
fn clean_codes(text: &str) -> String {
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| {
            let f: Vec<&str> = l.split('|').collect();
            !l.starts_with('#')
                && f.len() >= 3
                && !f[0].is_empty()
                && f[0].len() <= 24
                && f[0].chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && matches!(f[1], "objeto" | "pokemon" | "competitivo")
                && f[2].parse::<u32>().is_ok()
        })
        .map(|l| format!("{l}\r\n"))
        .collect()
}

/// Las líneas INICIO|FIN|regalo que estén bien escritas.
fn clean_dated(text: &str) -> String {
    text.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| split_dated(l).is_some_and(|(_, _, gift)| !clean_codes(gift).is_empty()))
        .map(|l| format!("{l}\r\n"))
        .collect()
}

/// Baja los códigos activos. Sin conexión se quedan los últimos; si el archivo ya no existe, no hay ninguno.
pub fn fetch_codes() {
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(config::data_dir());
        // primero los de fecha: así la hora del servidor ya está puesta cuando llegan
        for (name, path, clean) in [
            ("regalos_fechas.txt", dated_path(), clean_dated as fn(&str) -> String),
            ("regalos.txt", codes_path(), clean_codes),
        ] {
            let url = format!("https://raw.githubusercontent.com/{}/main/{name}", crate::actualizar::REPO);
            let found = match crate::actualizar::agent(Some(std::time::Duration::from_secs(15))).get(&url).call() {
                Ok(r) => {
                    let now = r.headers().get("date").and_then(|d| d.to_str().ok()).and_then(server_day);
                    if let Some(day) = now {
                        let _ = std::fs::write(seen_path(), day.format("%Y-%m-%d").to_string());
                    }
                    let mut bytes = Vec::new();
                    r.into_body().into_reader().take(64 * 1024).read_to_end(&mut bytes).ok().map(|_| String::from_utf8_lossy(&bytes).into_owned())
                },
                Err(ureq::Error::StatusCode(404)) => Some(String::new()),
                Err(_) => None,
            };
            if let Some(text) = found {
                let _ = std::fs::write(path, clean(&text));
            }
        }
    });
}

/// El día que es aquí cuando el servidor dice esa hora.
fn server_day(header: &str) -> Option<NaiveDate> {
    chrono::DateTime::parse_from_rfc2822(header).ok().map(|d| d.with_timezone(&chrono::Local).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_pasan_los_regalos_bien_escritos() {
        assert_eq!(clean_codes("# nota\nHOLA|objeto|50|3\nmal|otra|1\n"), "HOLA|objeto|50|3\r\n");
        let gift = "GARCHOMP50|competitivo|445||50|1|17,250,36,446|100";
        assert_eq!(clean_codes(gift), format!("{gift}\r\n"));
    }

    #[test]
    fn los_regalos_con_fecha_valen_solo_en_su_plazo() {
        let dated = "2027-01-05|2027-01-10|REYES|pokemon|25||5\r\n|2027-01-06|HASTA|objeto|1|3\r\n2027-01-08||DESDE|competitivo|445||50|1|17|100\r\n||SIEMPRE|objeto|2\r\n";
        let on = |d: &str| {
            let t = active_codes("HOLA|objeto|50|3\r\n", dated, date(d).unwrap());
            t.lines().map(|l| l.split('|').next().unwrap().to_string()).collect::<Vec<_>>().join(",")
        };
        assert_eq!(on("2027-01-04"), "HOLA,HASTA,SIEMPRE");
        assert_eq!(on("2027-01-05"), "HOLA,REYES,HASTA,SIEMPRE");
        assert_eq!(on("2027-01-06"), "HOLA,REYES,HASTA,SIEMPRE");
        assert_eq!(on("2027-01-10"), "HOLA,REYES,DESDE,SIEMPRE");
        assert_eq!(on("2027-01-11"), "HOLA,DESDE,SIEMPRE");
    }

    #[test]
    fn el_mod_recibe_el_ultimo_dia_en_su_sitio() {
        let one = |t| active_codes("", t, date("2027-01-05").unwrap());
        assert_eq!(one("|2027-01-10|REYES|pokemon|25||5"), "REYES|pokemon|25||5||||10/01/2027\r\n");
        assert_eq!(one("||G|competitivo|445||50|1|17,250|100"), "G|competitivo|445||50|1|17,250|100|\r\n");
        // un código que ya está en la lista normal no se repite
        assert_eq!(active_codes("A|objeto|1|1\r\n", "||A|objeto|2|1", date("2027-01-05").unwrap()), "A|objeto|1|1\r\n");
    }

    #[test]
    fn una_fecha_mal_escrita_anula_el_regalo() {
        let bad = "2027-13-01||A|objeto|1\n5/1/2027||B|objeto|1\n2027-1-5||C|objeto|1\nD|objeto|1\n# nota\n||E|otra|1\n";
        assert_eq!(clean_dated(bad), "");
        assert_eq!(clean_dated("2027-01-05||BIEN|objeto|1|2\n"), "2027-01-05||BIEN|objeto|1|2\r\n");
        // y una de estas líneas en la lista normal no se entrega
        assert_eq!(clean_codes("2027-01-05||BIEN|objeto|1|2"), "");
    }

    #[test]
    fn la_hora_del_servidor_se_entiende() {
        assert!(server_day("Tue, 05 Jan 2027 12:00:00 GMT").is_some());
        assert!(server_day("ayer").is_none());
    }
}
