//! Reloaded Player: quick save states while playing normally.
//!
//! Ctrl+S saves the whole game state to `<state dir>\estado.sav`, Ctrl+L loads it back.
//! Ctrl+1..5 and Alt+1..5 do the same with `estado_1.sav`..`estado_5.sav`.
//! Each state has a small picture of the screen next to it (same name, `.png`).
//! Nothing is ever lost by accident:
//! - before overwriting a state, the old one is kept as `<name>_anterior.sav`;
//! - before loading, the current moment is saved as `antes_de_cargar.sav`.
//! A short message is shown in the top-left corner after each action.
//!
//! Save states hold what is in memory only: the game's own save files on disk are not touched.

use crate::{
    game::{
        replay::Replay,
        savestate::{self, SaveState},
        Game,
    },
    math::Real,
};
use std::path::{Path, PathBuf};

pub const BEFORE_LOAD_NAME: &str = "antes_de_cargar";

/// Width of the picture kept with each state.
const PICTURE_WIDTH: u32 = 200;

/// Name of a state without extension (0 = the one of Ctrl+S).
fn state_name(slot: u8) -> String {
    if slot == 0 { "estado".into() } else { format!("estado_{}", slot) }
}

/// How long a message stays on screen, in frames (the game runs at 30-60 fps).
const TOAST_FRAMES: u32 = 150;

#[derive(Clone, Copy)]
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
        match self.state_request.take() {
            Some(StateRequest::Save(slot)) => self.quickstate_save(slot),
            Some(StateRequest::Load(slot)) => self.quickstate_load(slot),
            None => (),
        }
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
        state.save_to_file(&path.to_path_buf(), &mut savestate::Buffer::new()).map_err(|e| format!("{:?}", e))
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
        let state = match SaveState::from_file(&path, &mut savestate::Buffer::new()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Quick state: could not read {}: {:?}", path.display(), e);
                return self.show_toast("El estado guardado no se pudo leer")
            },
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
        self.show_toast("Estado cargado (copia de lo anterior: antes_de_cargar.sav)");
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
