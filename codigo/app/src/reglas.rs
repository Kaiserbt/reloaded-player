//! Los regalos por código que se publican en el repositorio. El mod los lee de la carpeta data del juego.

use crate::config;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn codes_path() -> PathBuf {
    config::data_dir().join("regalos.txt")
}

/// Deja en la carpeta del juego los regalos activos.
pub fn write_for_game(dir: &Path) {
    let data = dir.join("data");
    if !data.is_dir() {
        return
    }
    if let Ok(codes) = std::fs::read(codes_path()) {
        let _ = std::fs::write(data.join("regalos.txt"), codes);
    }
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

/// Baja los códigos activos. Sin conexión se quedan los últimos; si el archivo ya no existe, no hay ninguno.
pub fn fetch_codes() {
    std::thread::spawn(move || {
        let url = format!("https://raw.githubusercontent.com/{}/main/regalos.txt", crate::actualizar::REPO);
        let found = match crate::actualizar::agent(Some(std::time::Duration::from_secs(15))).get(&url).call() {
            Ok(r) => {
                let mut bytes = Vec::new();
                r.into_body().into_reader().take(64 * 1024).read_to_end(&mut bytes).ok().map(|_| String::from_utf8_lossy(&bytes).into_owned())
            },
            Err(ureq::Error::StatusCode(404)) => Some(String::new()),
            Err(_) => None,
        };
        if let Some(text) = found {
            let _ = std::fs::create_dir_all(config::data_dir());
            let _ = std::fs::write(codes_path(), clean_codes(&text));
        }
    });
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
}
