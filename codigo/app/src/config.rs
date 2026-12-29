//! Biblioteca y opciones de Reloaded Player.
//! Todo se guarda junto al ejecutable de la app (carpeta `ReloadedPlayer_datos`),
//! nunca dentro de la carpeta del juego.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    /// Nombre que se muestra en la biblioteca.
    pub name: String,
    /// Ruta completa al .exe de GameMaker 8 importado (no se copia).
    pub exe: PathBuf,
    /// Identificador que tenía antes de que una actualización le cambiara el exe: conserva sus copias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Game {
    /// Carpeta del juego (donde está el exe y la carpeta `data`).
    pub fn dir(&self) -> PathBuf {
        self.exe.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    pub fn saves_dir(&self) -> PathBuf {
        self.dir().join("data").join("partidas")
    }

    /// Identificador estable para las carpetas de copias de seguridad.
    pub fn backup_id(&self) -> String {
        self.id.clone().unwrap_or_else(|| self.exe_id())
    }

    /// Identificador de este exe, por su nombre y su carpeta.
    pub fn exe_id(&self) -> String {
        let mut s: String = self
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        // suma simple de la ruta para distinguir dos juegos con el mismo nombre
        let sum: u32 = self.exe.to_string_lossy().bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        s.push_str(&format!("_{:08x}", sum));
        s
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Ruta a gm8emulator.exe. Vacía = usar el que va dentro de la app.
    pub emulator: PathBuf,
    /// Hacer una copia de las partidas antes de jugar.
    pub backup_before_play: bool,
    /// Copias automáticas que se conservan por juego (0 = sin límite).
    pub max_auto_backups: usize,
    /// Aspecto clásico: el juego con su letra y sus menús originales (ver `look`).
    pub classic: bool,
    /// Mostrar el mapa en vivo arriba a la derecha (Ctrl+M cambia durante el juego).
    pub livemap: bool,
    /// Dibujar una imagen intermedia entre cada dos para que el movimiento se vea a 60 fps.
    pub smooth: bool,
    /// Dibujar el juego al tamaño de la ventana en vez de estirarlo (texto y giros nítidos).
    pub sharp: bool,
    /// Menús del juego dibujados en Rust con aspecto nuevo (por ahora, el del equipo).
    pub modern_menus: bool,
    /// Marcas ! en los NPC en las partidas nuevas (las ya empezadas conservan su valor).
    pub npc_marks: bool,
    /// Letra de los textos del juego (una de FONTS).
    #[serde(default)]
    pub font: String,
    /// Opción de versiones anteriores: false = letra original. Solo se lee.
    #[serde(skip_serializing)]
    pub new_letters: Option<bool>,
    /// Aspecto de fábrica con el que se creó o al que ya se pasó (ver LOOK). Sin él, es de antes de la v1.19.1.
    #[serde(default)]
    pub look_version: u32,
    /// Tecla de cada botón del mando, en el orden de PAD_BUTTONS (0 = ninguna).
    pub gamepad: [u8; 12],
}

/// Letras que se pueden elegir: nombre para el emulador y texto en Opciones.
pub const FONTS: [(&str, &str); 8] = [
    ("original", "Original del juego"),
    ("tahoma", "Tahoma con borde"),
    ("tahoma-plain", "Tahoma sin borde"),
    ("verdana", "Verdana"),
    ("arial", "Arial"),
    ("segoe", "Segoe UI"),
    ("trebuchet", "Trebuchet"),
    ("pixel", "Estilo píxel"),
];

pub const PAD_BUTTONS: [&str; 12] = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "Back", "Start", "L3", "R3"];
pub const PAD_DEFAULT: [u8; 12] = [0x5A, 0x58, 0x56, 0x43, 0x4F, 0x57, 0x21, 0x22, 0x20, 0x0D, 0x47, 0x72];

/// Nombre de una tecla por su código de Windows.
pub fn key_name(vk: u8) -> String {
    match vk {
        0 => "Ninguna".into(),
        0x09 => "Tab (avance rápido)".into(),
        0x0D => "Enter".into(),
        0x10 => "Shift".into(),
        0x11 => "Ctrl".into(),
        0x1B => "Esc".into(),
        0x20 => "Espacio".into(),
        0x21 => "Re Pág".into(),
        0x22 => "Av Pág".into(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        _ => (vk as char).to_string(),
    }
}

/// Teclas que se pueden asignar al mando.
pub fn pad_keys() -> impl Iterator<Item = u8> {
    [0, 0x09, 0x0D, 0x10, 0x11, 0x1B, 0x20, 0x21, 0x22].into_iter().chain(b'A'..=b'Z').chain(b'0'..=b'9').chain(0x70..=0x7B)
}

/// Número del aspecto de fábrica actual: nitidez, movimiento suave y Segoe UI encendidos (v1.19.1).
const LOOK: u32 = 1;

/// Versión para Windows 7: empieza con el mapa en vivo apagado (se puede activar en Opciones).
pub const LITE: bool = cfg!(target_vendor = "win7");

impl Default for Options {
    fn default() -> Self {
        Self { emulator: PathBuf::new(), backup_before_play: true, max_auto_backups: 10, classic: false, livemap: !LITE, smooth: !LITE, sharp: true, modern_menus: true, npc_marks: true, font: "segoe".into(), new_letters: None, look_version: LOOK, gamepad: PAD_DEFAULT }
    }
}

impl Options {
    /// Opciones con las que se abre el juego. El aspecto clásico apaga lo nuevo sin borrar lo elegido:
    /// al volver al moderno queda como estaba.
    pub fn look(&self) -> Self {
        let mut o = self.clone();
        if o.classic {
            o.font = "original".into();
            (o.modern_menus, o.sharp, o.smooth, o.livemap) = (false, false, false, false);
        }
        o
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub games: Vec<Game>,
    pub options: Options,
    /// Última versión del launcher cuyas novedades ya se leyeron. Vacía: es de antes de la v1.26.5 o recién instalado.
    pub news_seen: String,
}

/// Carpeta de datos de la app: junto al ejecutable.
pub fn data_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ReloadedPlayer_datos")
}

/// Modo autor: con todas las pestañas. Se activa con un archivo `autor.txt` en la carpeta de datos.
/// Sin él, el launcher sale en modo jugador: Biblioteca, Partidas y Opciones.
pub fn author_mode() -> bool {
    data_dir().join("autor.txt").is_file()
}

fn config_path() -> PathBuf {
    data_dir().join("biblioteca.json")
}

impl Config {
    /// ¿Hay novedades por leer? Quien no tiene ningún juego acaba de instalar: para él todo es nuevo.
    pub fn has_news(&self, version: &str) -> bool {
        !self.games.is_empty() && self.news_seen != version
    }

    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(config_path()).unwrap_or_default())
    }

    fn parse(json: &str) -> Self {
        let mut config: Self = serde_json::from_str(json).unwrap_or_default();
        let o = &mut config.options;
        // una sola vez: quien seguía con el aspecto de fábrica de antes pasa al nuevo; cualquier otro se respeta
        let old = (o.font.as_str(), o.sharp, o.smooth, o.modern_menus, o.livemap) == ("tahoma", false, false, true, !LITE);
        if o.look_version < LOOK {
            if old {
                let new = Options::default();
                (o.font, o.sharp, o.smooth) = (new.font, new.sharp, new.smooth);
            }
            o.look_version = LOOK;
        }
        if !FONTS.iter().any(|f| f.0 == o.font) {
            o.font = if o.new_letters == Some(false) { "original" } else { "tahoma" }.into();
        }
        config
    }

    pub fn save(&self) -> Result<(), String> {
        std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // escribir a un archivo temporal y renombrar, para no dejar la biblioteca a medias
        let tmp = config_path().with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, config_path()).map_err(|e| e.to_string())
    }

    /// Ruta efectiva del emulador.
    pub fn emulator_path(&self) -> PathBuf {
        if !self.options.emulator.as_os_str().is_empty() {
            return self.options.emulator.clone()
        }
        embedded_emulator_path()
    }
}

/// El emulador va dentro de Reloaded Player.exe: así la app es un solo archivo portable.
static EMBEDDED_EMULATOR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/emulador.bin"));

/// Dónde se deja el emulador integrado al jugar.
pub fn embedded_emulator_path() -> PathBuf {
    data_dir().join("motor").join("gm8emulator.exe")
}

/// Saca el emulador integrado a la carpeta de datos si falta o es de otra versión.
pub fn extract_emulator() -> Result<PathBuf, String> {
    let path = embedded_emulator_path();
    if std::fs::read(&path).map(|b| b == EMBEDDED_EMULATOR).unwrap_or(false) {
        return Ok(path)
    }
    let dir = path.parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear {}: {}", dir.display(), e))?;
    let tmp = dir.join("gm8emulator.tmp");
    std::fs::write(&tmp, EMBEDDED_EMULATOR).map_err(|e| format!("No se pudo preparar el emulador: {}", e))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("No se pudo preparar el emulador: {}", e))?;
    Ok(path)
}

impl Config {
    /// ¿Se usa el emulador integrado (y no uno elegido a mano)?
    pub fn uses_embedded_emulator(&self) -> bool {
        self.options.emulator.as_os_str().is_empty()
    }
}

/// Comprueba que un exe se puede importar como Pokémon Reloaded.
pub fn validate_import(exe: &Path) -> Result<String, String> {
    if !exe.is_file() {
        return Err("El archivo no existe.".into())
    }
    let ext_ok = exe.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false);
    if !ext_ok {
        return Err("Elige el .exe del juego.".into())
    }
    let dir = exe.parent().ok_or("Ruta no válida.")?;
    let data = dir.join("data");
    if !data.is_dir() {
        return Err("No hay carpeta \"data\" junto al exe. Elige el exe que está en la carpeta del juego.".into())
    }
    if !data.join("pkmnbattle").is_dir() {
        return Err("La carpeta \"data\" no parece de Pokémon Reloaded (falta pkmnbattle).".into())
    }
    let name = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Reloaded".into());
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_novedades_salen_una_vez_tras_actualizar() {
        // una biblioteca de la 1.26.4 no tiene el campo
        let mut c = Config::parse(r#"{"games":[{"name":"a","exe":"a.exe"}]}"#);
        assert!(c.has_news("v1.26.5"));
        c.news_seen = "v1.26.5".into();
        let mut c = Config::parse(&serde_json::to_string(&c).unwrap());
        assert!(!c.has_news("v1.26.5") && c.has_news("v1.26.6"));
        c.games.clear();
        assert!(!c.has_news("v1.26.6"));
    }

    #[test]
    fn aspecto_clasico() {
        // una biblioteca de una versión anterior sigue con el aspecto moderno
        let mut c = Config::parse(r#"{"options":{"font":"segoe","sharp":true,"smooth":true,"livemap":true,"modern_menus":true}}"#);
        let o = c.options.look();
        assert!(!o.classic && o.font == "segoe" && o.sharp && o.smooth && o.livemap && o.modern_menus);
        c.options.classic = true;
        let c = Config::parse(&serde_json::to_string(&c).unwrap());
        let o = c.options.look();
        assert!(o.classic && o.font == "original" && !(o.sharp || o.smooth || o.livemap || o.modern_menus));
        // lo elegido no se pierde
        assert!(c.options.font == "segoe" && c.options.sharp && c.options.smooth && c.options.livemap);
    }

    #[test]
    fn aspecto_de_fabrica() {
        // sin biblioteca: el nuevo
        let o = Config::parse("").options;
        assert!(o.font == "segoe" && o.sharp && o.smooth == !LITE && o.modern_menus && o.livemap == !LITE && !o.classic);
        // la que deja la v1.19 al importar pasa al nuevo, una sola vez
        let v119 = format!(r#"{{"options":{{"classic":false,"font":"tahoma","sharp":false,"smooth":false,"modern_menus":true,"livemap":{}}}}}"#, !LITE);
        let mut c = Config::parse(&v119);
        assert!(c.options.font == "segoe" && c.options.sharp && c.options.smooth == !LITE);
        (c.options.font, c.options.sharp, c.options.smooth) = ("tahoma".into(), false, false);
        let o = Config::parse(&serde_json::to_string(&c).unwrap()).options;
        assert!(o.font == "tahoma" && !o.sharp && !o.smooth);
        // cualquier otra combinación se queda igual
        for (from, to) in [("\"font\":\"tahoma\"", "\"font\":\"arial\""), ("\"smooth\":false", "\"smooth\":true"), ("\"modern_menus\":true", "\"modern_menus\":false")] {
            let o = Config::parse(&v119.replace(from, to)).options;
            assert!(!o.sharp && o.font != "segoe", "{to}");
        }
    }

    #[test]
    fn letra_elegida() {
        let font = |json: &str| Config::parse(json).options.font;
        assert_eq!(font(""), "segoe");
        assert_eq!(font(r#"{"options":{"new_letters":true}}"#), "tahoma");
        assert_eq!(font(r#"{"options":{"new_letters":false}}"#), "original");
        assert_eq!(font(r#"{"options":{"font":"otra"}}"#), "tahoma");
        let mut c = Config::parse(r#"{"options":{"new_letters":false,"max_auto_backups":3}}"#);
        c.options.font = "pixel".into();
        let again = Config::parse(&serde_json::to_string(&c).unwrap());
        assert_eq!((again.options.font.as_str(), again.options.max_auto_backups), ("pixel", 3));
    }
}
