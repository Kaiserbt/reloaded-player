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
    gml::{self, compiler::PATCHES},
    instance::Field,
    math::Real,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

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

/// The mod's scripts whose menu says its version, in the order they are looked at, and the words before it.
/// Since 10.57 it is NetPanelSet, which only the mod has; before, ExecuteCheat.
const PANEL_SCRIPT: &[u8] = b"NetPanelSet";
const VERSION_SCRIPTS: [&[u8]; 2] = [PANEL_SCRIPT, b"ExecuteCheat"];
const VERSION_TEXT: &[u8] = b"del Mod v";

/// The mod that made the bag bigger.
const BIG_BAG: (u32, u32) = (10, 59);

/// The pockets that grew: name of the array of items (the quantities have an "n" before), and its last
/// position before and since BIG_BAG.
const POCKETS: [(&str, u32, u32); 4] =
    [("ObItem", 420, 900), ("ObClave", 90, 200), ("ObBall", 30, 80), ("ObBaya", 75, 150)];

/// The object of the Frente, which has its own items with the same names.
const FRENTE_OBJECT: i32 = 1003;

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

/// Which mod some code is.
enum ModVersion {
    NotMod,
    /// It is the mod, but its version can't be found.
    Unknown,
    /// "10.25"
    Known(String),
}

fn mod_version(assets: &Assets) -> ModVersion {
    let script = |name: &[u8]| assets.scripts.iter().flatten().find(|s| s.name.as_ref() == name);
    let version = VERSION_SCRIPTS.iter().filter_map(|name| script(name)).find_map(|script| {
        let source = script.source.as_ref();
        let start = source.windows(VERSION_TEXT.len()).position(|w| w == VERSION_TEXT)? + VERSION_TEXT.len();
        let digits = source[start..].iter().take_while(|c| c.is_ascii_digit() || **c == b'.');
        Some(digits.map(|c| char::from(*c)).collect::<String>()).filter(|v| !v.is_empty())
    });
    match version {
        Some(v) => ModVersion::Known(v),
        None if script(PANEL_SCRIPT).is_some() => ModVersion::Unknown,
        None => ModVersion::NotMod,
    }
}

/// The version to write down or show; empty if there is none.
fn version_text(assets: &Assets) -> String {
    match mod_version(assets) {
        ModVersion::Known(v) => v,
        ModVersion::NotMod | ModVersion::Unknown => String::new(),
    }
}

fn number(version: &str) -> Option<(u32, u32)> {
    let (a, b) = version.split_once('.').unwrap_or((version, "0"));
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Whether a state of one version of the mod can go on with the code of another.
fn can_adapt(state: &str, game: &str) -> bool {
    number(state) >= Some(OLDEST) && number(game) >= Some(OLDEST)
}

/// Adds as zeros the positions that a pocket (items and quantities) didn't have before BIG_BAG. What is
/// already there is never replaced. False if the arrays aren't as expected.
fn widen_pocket(fields: &mut HashMap<usize, Field>, ids: [Option<usize>; 2], last: u32, new_last: u32) -> bool {
    for id in ids {
        let Some(Field::Array(array)) = id.and_then(|id| fields.get_mut(&id)) else { return false };
        if !array.contains_key(&last) {
            return false
        }
        for i in last + 1..=new_last {
            array.entry(i).or_insert_with(|| gml::Value::from(0.0));
        }
    }
    true
}

/// Gets the bag of a state from before BIG_BAG ready for the new code. False if it can't be done.
fn widen_bag(state: &mut SaveState) -> bool {
    let pockets = POCKETS.map(|(name, last, new_last)| {
        let id = |name: &str| state.compiler.find_field_id(name.as_bytes());
        ([id(name), id(&format!("n{}", name))], last, new_last)
    });
    // a state from before the game set up the bag has none of it: the new code creates it
    let globals = &mut state.globals.fields;
    if pockets.iter().flat_map(|p| p.0).flatten().any(|id| globals.contains_key(&id))
        && !pockets.iter().all(|&(ids, last, new_last)| widen_pocket(globals, ids, last, new_last))
    {
        return false
    }
    let (ids, last, new_last) = pockets[0];
    for room in state.stored_rooms.iter_mut().chain([&mut state.room]) {
        for instance in room.instance_list.all_mut() {
            if instance.object_index.get() != FRENTE_OBJECT {
                continue
            }
            let fields = instance.fields.get_mut();
            if ids.iter().flatten().any(|id| fields.contains_key(id)) && !widen_pocket(fields, ids, last, new_last) {
                return false
            }
        }
    }
    true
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
        // going back in time would leave the two games of a match apart, or give away a Pokemon twice
        if self.online.as_ref().map_or(false, |o| o.con_companero()) {
            return self.show_toast("Los estados rápidos no se usan en multijugador")
        }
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
            version: version_text(&self.assets),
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
            (ModVersion::NotMod, ModVersion::NotMod) => {
                return self.prepare_externals(state, path).map(|s| Some((s, None)))
            },
            (ModVersion::Unknown, _) | (_, ModVersion::Unknown) => {
                return Err("No se reconoce la version del mod y el estado no se puede cargar".into())
            },
            (ModVersion::Known(theirs), ModVersion::Known(ours)) if can_adapt(&theirs, &ours) => {
                // before any of the new code runs; the file of the state is not changed
                if number(&theirs) < Some(BIG_BAG) && number(&ours) >= Some(BIG_BAG) && !widen_bag(&mut state) {
                    return Err(format!("La mochila del estado de la v{} no se puede adaptar. No se carga", theirs))
                }
                Some(theirs)
            },
            (ModVersion::Known(theirs), _) => {
                return Err(format!("El estado es del mod v{} y con esta version no se puede cargar", theirs))
            },
            (ModVersion::NotMod, _) => {
                return Err("El estado es de una version muy antigua y no se puede cargar con esta".into())
            },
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
        // walking through walls (the mod's F key): like the game's own saves, it has to be turned off first
        if self.mod_global(b"noclipcheat").map_or(false, |v| v.round() != 0) {
            return self.show_toast("No se pudo guardar: desactiva Atravesar paredes (tecla F)")
        }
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
                let now = version_text(&self.assets);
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
    /// The built-in font has no accented letters: they are drawn as the plain letter with its mark on top.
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
        let mut marks = Vec::new();
        let string: crate::gml::String = match std::str::from_utf8(string.as_ref()).is_ok() {
            true => string,
            false => string.as_ref().iter().enumerate().map(|(i, &c)| {
                let (plain, mark) = without_mark(c);
                if !mark.is_empty() {
                    marks.push((i, mark));
                }
                plain
            }).collect::<Vec<u8>>().into(),
        };
        let marks: Vec<(f64, f64, &[(i8, i8)])> = marks.into_iter().map(|(i, mark)| {
            // a letter as wide as its place in the text, with the mark in the middle
            let upto = |n: usize| f64::from(self.get_string_size(string.as_ref()[..n].to_vec().into(), None, None).0);
            let up = if string.as_ref()[i].is_ascii_uppercase() { -3.0 } else { 0.0 };
            (((upto(i) + upto(i + 1)) / 2.0).floor(), up, mark)
        }).collect();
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
        for (middle, up, mark) in marks {
            for &(dx, dy) in mark {
                let (px, py) = (x + (middle + f64::from(dx)) * scale, y + (up + f64::from(dy)) * scale);
                self.renderer.draw_rectangle(px, py, px + scale, py + scale, white, alpha);
            }
        }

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

/// A Windows-1252 letter without its mark, and the dots of the mark: from the middle of the letter and the top of the line.
fn without_mark(c: u8) -> (u8, &'static [(i8, i8)]) {
    const ACUTE: &[(i8, i8)] = &[(1, 2), (0, 3), (-1, 4)];
    const TILDE: &[(i8, i8)] = &[(-2, 4), (-1, 3), (0, 3), (0, 4), (1, 4), (2, 3)];
    const TWO_DOTS: &[(i8, i8)] = &[(-2, 3), (-2, 4), (1, 3), (1, 4)];
    match c {
        0xE1 => (b'a', ACUTE),
        0xE9 => (b'e', ACUTE),
        0xED => (b'i', ACUTE),
        0xF3 => (b'o', ACUTE),
        0xFA => (b'u', ACUTE),
        0xFC => (b'u', TWO_DOTS),
        0xF1 => (b'n', TILDE),
        0xC1 => (b'A', ACUTE),
        0xC9 => (b'E', ACUTE),
        0xCD => (b'I', ACUTE),
        0xD3 => (b'O', ACUTE),
        0xDA => (b'U', ACUTE),
        0xD1 => (b'N', TILDE),
        0xAB | 0xBB => (b'"', &[]),
        c => (c, &[]),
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
