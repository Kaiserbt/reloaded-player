//! Reloaded Player: quick save states while playing normally.
//!
//! Ctrl+S saves the whole game state to `<state dir>\estado.sav`, Ctrl+L loads it back.
//! Ctrl+1..5 and Alt+1..5 do the same with `estado_1.sav`..`estado_5.sav`.
//! Each state has a small picture of the screen next to it (same name, `.png`).
//! Nothing is ever lost by accident:
//! - before overwriting a state, the old one is kept as `<name>_anterior.sav`;
//! - before loading, the current moment is saved as `antes_de_cargar.sav`.
//! A state made with another version of the mod keeps its moment and runs the code of the game that is
//! open (see relink.rs). If that can't be done, the game goes on as it was. States are never modified.
//! A short message is shown in the top-left corner after each action.
//!
//! Save states hold what is in memory only: the game's own save files on disk are not touched.

use crate::{
    game::{
        relink::fingerprint,
        replay::Replay,
        savestate::SaveState,
        statefile::{self, Header},
        Assets, Game, GetAsset,
    },
    gml::compiler::PATCHES,
    math::Real,
};
use std::path::{Path, PathBuf};

pub const BEFORE_LOAD_NAME: &str = "antes_de_cargar";

/// Width of the picture kept with each state.
const PICTURE_WIDTH: u32 = 200;

/// How long the keys can be pressed again to load a state that needs it.
const CONFIRM_FRAMES: u32 = 240;

/// Name of a state without extension (0 = the one of Ctrl+S).
fn state_name(slot: u8) -> String {
    if slot == 0 { "estado".into() } else { format!("estado_{}", slot) }
}

/// How long a message stays on screen, in frames (the game runs at 30-60 fps).
const TOAST_FRAMES: u32 = 150;

/// The mod's script whose menu says its version, and the words before it.
const VERSION_SCRIPT: &[u8] = b"ExecuteCheat";
const VERSION_TEXT: &[u8] = b"del Mod v";

/// The oldest mod whose states work with the code of another one. Those before lack variables that the code
/// reads all the time.
const OLDEST: (u32, u32) = (10, 22);

/// Variables that newer mods need and the ones before didn't have. Runs after loading a state of another
/// version. Everything else the mod adds is created by its own code when it's missing.
/// - v10.23 notes the HP from before the Dinamax (DX_M0, DX_X0) and also raises the real limit, XTRA_PS.
const UPGRADE: &str = r#"
    var b, s, some;
    if (!variable_global_exists("DX_REST")) exit;
    if (variable_global_exists("DX_X0")) exit;
    global.DX_M0[2,5] = 0; global.DX_X0[2,5] = 0; some = false;
    for (b = 1; b <= 2; b += 1) for (s = 0; s <= 5; s += 1) if (global.DX_REST[b,s] > 1) some = true;
    if (!some) exit;
    with (variables) GetSecurityPK2();
    for (s = 0; s <= 5; s += 1) {
        if (global.DX_REST[1,s] > 1) {
            global.DX_M0[1,s] = round(global.MAX_PS_1[s] / global.DX_REST[1,s]);
            global.DX_X0[1,s] = global.XTRA_PS_1[s];
            global.XTRA_PS_1[s] = round(global.XTRA_PS_1[s] * global.DX_REST[1,s]);
        }
        if (global.DX_REST[2,s] > 1) {
            global.DX_M0[2,s] = round(global.MAX_PS_2[s] / global.DX_REST[2,s]);
            global.DX_X0[2,s] = global.XTRA_PS_2[s];
            global.XTRA_PS_2[s] = round(global.XTRA_PS_2[s] * global.DX_REST[2,s]);
        }
    }
    with (variables) SecurityPK2();
"#;

/// Version of the mod whose code this is: "10.25". None if it isn't the mod.
fn mod_version(assets: &Assets) -> Option<String> {
    let script = assets.scripts.iter().flatten().find(|s| s.name.as_ref() == VERSION_SCRIPT)?;
    let source = script.source.as_ref();
    let start = source.windows(VERSION_TEXT.len()).position(|w| w == VERSION_TEXT)? + VERSION_TEXT.len();
    let digits = source[start..].iter().take_while(|c| c.is_ascii_digit() || **c == b'.');
    Some(digits.map(|c| char::from(*c)).collect::<String>()).filter(|v| !v.is_empty())
}

/// Whether a state of one version of the mod can go on with the code of another.
fn can_adapt(state: &str, game: &str) -> bool {
    let number = |v: &str| {
        let (a, b) = v.split_once('.').unwrap_or((v, "0"));
        Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
    };
    number(state) >= Some(OLDEST) && number(game) >= Some(OLDEST)
}

fn same_scripts(a: &Assets, b: &Assets) -> bool {
    a.scripts.len() == b.scripts.len()
        && a.scripts.iter().zip(&b.scripts).all(|pair| match pair {
            (Some(a), Some(b)) => a.name == b.name && a.source == b.source,
            (None, None) => true,
            _ => false,
        })
}

/// There is a battle going on.
fn in_battle(state: &SaveState) -> bool {
    let object = state.assets.objects.iter().position(|o| o.as_ref().map_or(false, |o| o.name.as_ref() == b"BATTLE"));
    object.map_or(false, |i| state.room.instance_list.count(i as i32) > 0)
}

fn engine_mark() -> u64 {
    PATCHES.iter().fold(0, |mark, (from, to)| fingerprint(fingerprint(mark, from), to))
}

#[derive(Clone, Copy, Debug)]
pub enum StateRequest {
    Save(u8),
    Load(u8),
}

impl Game {
    pub fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST_FRAMES));
    }

    /// Carries out a save/load asked for with Ctrl+S/Ctrl+L. Call between frames.
    pub fn apply_state_request(&mut self) {
        self.state_confirm = self.state_confirm.and_then(|(slot, frames)| Some((slot, frames.checked_sub(1)?)));
        let Some(request) = self.state_request.take() else { return };
        let start = std::time::Instant::now();
        match request {
            StateRequest::Save(slot) => self.quickstate_save(slot),
            StateRequest::Load(slot) => self.quickstate_load(slot),
        }
        println!("Quick state: {:?} in {} ms: {}", request, start.elapsed().as_millis(), self.toast.as_ref().map_or("", |t| &t.0));
    }

    /// Saves a small picture of the screen. A state works without it, so errors are only logged.
    fn write_picture(&mut self, path: &Path) {
        let (w, h) = (self.unscaled_width, self.unscaled_height);
        if w == 0 || h == 0 {
            return
        }
        self.renderer.flush_queue();
        let mut pixels = self.renderer.get_pixels(0, 0, w as _, h as _).into_vec();
        pixels.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
        let Some(image) = image::RgbaImage::from_vec(w, h, pixels) else { return };
        let height = (PICTURE_WIDTH * h / w).max(1);
        let image = image::imageops::resize(&image, PICTURE_WIDTH, height, image::imageops::FilterType::Triangle);
        if let Err(e) = image.save(path) {
            eprintln!("Quick state: could not write {}: {}", path.display(), e);
        }
    }

    fn write_state(&mut self, path: &Path) -> Result<(), String> {
        // the live map's picture is not part of the game: drop it so it isn't saved
        if let Some(map) = self.livemap.as_mut() {
            map.release_texture(&mut self.renderer);
        }
        if let Some(letra) = self.letra.as_mut() {
            letra.release_texture(&mut self.renderer);
        }
        let state = SaveState::from(self, Replay::new(0, 0), self.renderer.state(), false);
        let header = Header {
            game: self.game_mark,
            engine: engine_mark(),
            version: mod_version(&self.assets).unwrap_or_default(),
            room: self.assets.rooms.get_asset(self.room.id).map(|r| r.name.to_string()).unwrap_or_default(),
            battle: in_battle(&state),
            changes: self.original.as_ref().map(|o| o.changes(&self.assets)).unwrap_or_default(),
            crc: 0,
        };
        statefile::write(path, header, &state).map_err(|e| format!("{:?}", e))
    }

    /// Reads a state and gets it ready to be loaded, without changing the game. Gives the version of the
    /// mod that made it when it isn't this one. None: it has to be confirmed. The error is for the player.
    fn prepare_state(&mut self, path: &Path, slot: u8) -> Result<Option<(SaveState, Option<String>)>, String> {
        let explain = |e: statefile::Error| {
            eprintln!("Quick state: could not read {}: {:?}", path.display(), e);
            match e {
                statefile::Error::Format(n) if n > statefile::FORMAT => {
                    "El estado es de un Reloaded Player mas nuevo. Actualiza el launcher para cargarlo".to_string()
                },
                statefile::Error::Format(_) => "El estado es de una version que ya no se puede cargar".into(),
                _ => "El estado guardado esta danado o no se pudo leer. El juego sigue como estaba".into(),
            }
        };
        let confirmed = self.state_confirm.take().map_or(false, |(s, _)| s == slot);
        // the header alone is enough to ask, and it's much faster to read
        if let Some(header) = statefile::header_of(path).map_err(explain)? {
            if header.battle && header.game != self.game_mark && !confirmed {
                return Ok(None)
            }
        }
        let (header, mut state) = statefile::read(path).map_err(explain)?;
        if !state.is_sound(&self.renderer) {
            return Err(explain(statefile::Error::Damaged))
        }
        let same_game = match &header {
            Some(h) => h.game == self.game_mark,
            None => same_scripts(&state.assets, &self.assets),
        };
        // the version to adapt it from, if any
        let version = match (mod_version(&state.assets), mod_version(&self.assets)) {
            _ if same_game => None,
            // not the mod: the state brings its own code, as always
            (None, None) => return self.prepare_externals(state, path).map(|s| Some((s, None))),
            (Some(theirs), Some(ours)) if can_adapt(&theirs, &ours) => Some(theirs),
            (Some(theirs), _) => {
                return Err(format!("El estado es del mod v{} y con esta version no se puede cargar", theirs))
            },
            (None, _) => return Err("El estado es de una version muy antigua y no se puede cargar con esta".into()),
        };
        if !same_game && !confirmed && in_battle(&state) {
            return Ok(None)
        }
        // the numbers of the code match when it's the same code and nothing else was compiled first
        let same_code = same_game
            && header.as_ref().map_or(false, |h| h.engine == engine_mark())
            && state.compiler.field_names().starts_with(self.compiler.field_names());
        if !same_code {
            self.relink_state(&mut state, header.as_ref().map(|h| &h.changes)).map_err(|e| {
                eprintln!("Quick state: could not adapt {}: {}", path.display(), e);
                e
            })?;
        }
        self.prepare_externals(state, path).map(|s| Some((s, version)))
    }

    /// Last step of `prepare_state`: the files that the state needs.
    fn prepare_externals(&mut self, mut state: SaveState, path: &Path) -> Result<SaveState, String> {
        state.move_program_directory(&self.program_directory);
        self.externals.prepare_state(state.externals.clone()).map_err(|e| {
            eprintln!("Quick state: a DLL of {} is missing: {}", path.display(), e);
            "Al estado le falta un archivo del juego y no se puede cargar".to_string()
        })?;
        Ok(state)
    }

    fn quickstate_save(&mut self, slot: u8) {
        let Some(dir) = self.state_dir.clone() else { return };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("Quick state: could not create {}: {}", dir.display(), e);
            return self.show_toast("No se pudo guardar el estado")
        }
        let name = state_name(slot);
        let path = dir.join(format!("{}.sav", name));
        let tmp = dir.join("estado.tmp");
        match self.write_state(&tmp) {
            Ok(()) => {
                if path.is_file() {
                    for ext in ["sav", "png"] {
                        let old = dir.join(format!("{}_anterior.{}", name, ext));
                        let _ = std::fs::rename(path.with_extension(ext), old);
                    }
                }
                match std::fs::rename(&tmp, &path) {
                    Ok(()) => {
                        self.write_picture(&path.with_extension("png"));
                        self.show_toast(match slot {
                            0 => "Estado guardado. Pulsa Ctrl+L para volver a este punto".into(),
                            n => format!("Estado {} guardado. Pulsa Alt+{} para volver a este punto", n, n),
                        })
                    },
                    Err(e) => {
                        eprintln!("Quick state: could not write {}: {}", path.display(), e);
                        self.show_toast("No se pudo guardar el estado")
                    },
                }
            },
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                eprintln!("Quick state: save failed: {}", e);
                self.show_toast("No se pudo guardar el estado")
            },
        }
    }

    fn quickstate_load(&mut self, slot: u8) {
        let Some(dir) = self.state_dir.clone() else { return };
        let path: PathBuf = dir.join(format!("{}.sav", state_name(slot)));
        if !path.is_file() {
            return self.show_toast(match slot {
                0 => "No hay estado guardado: pulsa Ctrl+S para guardar uno".into(),
                n => format!("No hay estado {}: pulsa Ctrl+{} para guardarlo", n, n),
            })
        }
        let (state, other_version) = match self.prepare_state(&path, slot) {
            Ok(Some(ready)) => ready,
            Ok(None) => {
                self.state_confirm = Some((slot, CONFIRM_FRAMES));
                let keys = if slot == 0 { "Ctrl+L".into() } else { format!("Alt+{}", slot) };
                return self.show_toast(format!(
                    "Este estado es de un combate con otra version del mod. Pulsa {} otra vez para cargarlo",
                    keys
                ))
            },
            Err(e) => return self.show_toast(e),
        };
        // keep the current moment, in case the state was loaded by mistake
        let before = dir.join(format!("{}.sav", BEFORE_LOAD_NAME));
        match self.write_state(&before) {
            Ok(()) => self.write_picture(&before.with_extension("png")),
            Err(e) => eprintln!("Quick state: could not save the current moment first: {}", e),
        }

        // things that belong to this session, not to the saved game
        let input = self.input.clone();
        let scaling = self.scaling;
        if let Some(map) = self.livemap.as_mut() {
            map.release_texture(&mut self.renderer);
        }

        let (_replay, renderer_state) = state.load_into(self);
        self.renderer.set_state(&renderer_state);
        self.input = input;
        self.scaling = scaling;
        self.renderer.resize_framebuffer(self.unscaled_width, self.unscaled_height, false);
        self.smooth_room = -1;
        if let Some(map) = self.livemap.as_mut() {
            map.forget_texture();
        }
        if let Some(letra) = self.letra.as_mut() {
            letra.state_loaded(&mut self.assets.fonts);
        }
        match other_version {
            Some(version) => {
                self.upgrade_variables();
                let now = mod_version(&self.assets).unwrap_or_default();
                self.show_toast(format!("Estado de la v{} cargado con el mod v{}", version, now));
            },
            None => self.show_toast("Estado cargado (copia de lo anterior: antes_de_cargar.sav)"),
        }
    }

    fn upgrade_variables(&mut self) {
        let result = self.compiler.compile(UPGRADE.as_bytes()).map_err(|e| e.message);
        if let Err(e) = result.and_then(|code| self.livemap_run_gml(&code).map_err(|e| e.to_string())) {
            eprintln!("Quick state: could not add the new variables: {}", e);
        }
    }

    /// Draws the current message, if any, in the top-left corner. Call at the end of drawing.
    /// The built-in font has no accented letters, so messages are written without them.
    pub fn draw_toast(&mut self) {
        let Some((text, frames)) = self.toast.take() else { return };
        if frames == 0 {
            return
        }
        let alpha = (f64::from(frames) / 20.0).min(1.0);

        // draw with the built-in font in plain screen space, then put everything back
        let (font, colour, halign, valign) = (self.draw_font_id, self.draw_colour, self.draw_halign, self.draw_valign);
        let model = self.renderer.get_model_matrix();
        let blend = self.renderer.get_alpha_blending();
        let depth_test = self.renderer.get_depth_test();
        let fog = self.renderer.get_fog();
        let lighting = self.renderer.get_lighting_enabled();
        #[rustfmt::skip]
        self.renderer.set_model_matrix([
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ]);
        self.renderer.set_alpha_blending(true);
        self.renderer.set_depth_test(false);
        self.renderer.set_fog(None);
        self.renderer.set_lighting_enabled(false);
        self.draw_font_id = -1;
        self.draw_halign = crate::game::draw::Halign::Left;
        self.draw_valign = crate::game::draw::Valign::Top;

        // the game's text is Windows-1252, like Reloaded's own messages
        let string: crate::gml::String = match self.encode_str_maybe(&text) {
            Some(bytes) => bytes.into_owned().into(),
            None => text.as_str().into(),
        };
        let (w, h) = self.get_string_size(string.clone(), None, None);
        // small rooms (like the intro) have a tiny screen: shrink the text to fit
        let scale = (f64::from(self.unscaled_width) * 0.9 / f64::from(w.max(1))).min(1.0);
        let (w, h) = (f64::from(w) * scale, f64::from(h) * scale);
        let (x, y, pad) = (8.0 * scale, 8.0 * scale, 5.0 * scale);
        self.renderer.draw_rectangle(
            x - pad,
            y - pad,
            x + w + pad,
            y + h + pad,
            0x202020,
            alpha * 0.85,
        );
        self.renderer.draw_rectangle_outline(
            x - pad,
            y - pad,
            x + w + pad,
            y + h + pad,
            0xE0E0E0,
            alpha * 0.85,
        );
        let white = 0xFFFFFF;
        self.draw_string(
            Real::from(x),
            Real::from(y),
            string,
            None,
            None,
            Real::from(scale),
            Real::from(scale),
            Real::from(0.0),
            Some((white, white, white, white)),
            Real::from(alpha),
        );

        self.draw_font_id = font;
        self.draw_colour = colour;
        self.draw_halign = halign;
        self.draw_valign = valign;
        self.renderer.set_model_matrix(model);
        self.renderer.set_alpha_blending(blend);
        self.renderer.set_depth_test(depth_test);
        self.renderer.set_fog(fog);
        self.renderer.set_lighting_enabled(lighting);
        self.toast = Some((text, frames - 1));
    }
}

#[cfg(test)]
mod tests {
    use super::can_adapt;

    #[test]
    fn versions_that_can_be_adapted() {
        assert!(can_adapt("10.22", "10.25") && can_adapt("10.25", "10.24") && can_adapt("11", "10.25"));
        assert!(!can_adapt("8.4", "10.25") && !can_adapt("10.9", "10.25") && !can_adapt("", "10.25"));
        assert!(!can_adapt("10.24", "10.21"));
    }
}
