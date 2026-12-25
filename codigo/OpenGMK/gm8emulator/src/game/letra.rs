//! Reloaded Player: clearer letters with a dark border for the game's text.
//!
//! The pictures are in data/letra*.png (128 = border, 255 = letter) and their sizes in data/letra*.dat.
//! data/letra*_lisa.png/.dat are smooth letters 6 times bigger, with their real shapes and widths, for `--sharp`:
//! plain, with border and with a thin border (see herramientas_mod/mkletras_lisas.py).
//! They live in a texture of their own, so the game's textures (and old save states) don't change.

use crate::{
    asset::Font,
    render::{atlas::AtlasRef, Renderer},
};
use std::{collections::HashMap, rc::Rc};

/// Picture and sizes of every set of letters, by the name given to `--letters`.
const SETS: &[(&str, &[u8], &[u8], &[u8], &[u8])] = &[
    ("tahoma", include_bytes!("../../data/letra.png"), include_bytes!("../../data/letra.dat"), include_bytes!("../../data/letra_lisa.png"), include_bytes!("../../data/letra_lisa.dat")),
    ("verdana", include_bytes!("../../data/letra_verdana.png"), include_bytes!("../../data/letra_verdana.dat"), include_bytes!("../../data/letra_verdana_lisa.png"), include_bytes!("../../data/letra_verdana_lisa.dat")),
    ("arial", include_bytes!("../../data/letra_arial.png"), include_bytes!("../../data/letra_arial.dat"), include_bytes!("../../data/letra_arial_lisa.png"), include_bytes!("../../data/letra_arial_lisa.dat")),
    ("segoe", include_bytes!("../../data/letra_segoe.png"), include_bytes!("../../data/letra_segoe.dat"), include_bytes!("../../data/letra_segoe_lisa.png"), include_bytes!("../../data/letra_segoe_lisa.dat")),
    ("trebuchet", include_bytes!("../../data/letra_trebuchet.png"), include_bytes!("../../data/letra_trebuchet.dat"), include_bytes!("../../data/letra_trebuchet_lisa.png"), include_bytes!("../../data/letra_trebuchet_lisa.dat")),
    ("pixel", include_bytes!("../../data/letra_pixel.png"), include_bytes!("../../data/letra_pixel.dat"), &[], &[]),
];
/// Tahoma without border.
const PLAIN: &str = "tahoma-plain";

/// Colour of the border.
pub const BORDER: i32 = 0x202020;

/// Where a letter is in the picture, and where it goes from the cursor (border included).
#[derive(Clone, Copy, Default)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub dx: i32,
    pub dy: i32,
}

/// A smooth letter: where it is in the big picture (in its pixels), and where it goes from the cursor and how far
/// the next one is (in the game's pixels).
#[derive(Clone, Copy, Default)]
pub struct Smooth {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub dx: f64,
    pub dy: f64,
    pub advance: f64,
}

/// How many times bigger the smooth letters are.
pub const SMOOTH_SCALE: f64 = 6.0;

/// The game writes a shadow by drawing the text three times before the real one. The compiler marks those
/// four texts (see reloaded_patch) in the unused byte of the first colour; the second one is then the other colour.
#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    /// Text without shadow, or drawn by other code.
    Alone,
    /// First copy of the shadow of a text of this colour.
    Shadow(i32),
    /// The other two.
    ShadowAgain,
    /// The text itself.
    Text,
}

pub fn part(colours: Option<(i32, i32, i32, i32)>) -> (Part, Option<(i32, i32, i32, i32)>) {
    let Some((c1, c2, ..)) = colours else { return (Part::Alone, None) };
    let part = match c1 >> 24 {
        0x41 => Part::Shadow(c2 & 0xffffff),
        0x42 => Part::ShadowAgain,
        0x43 => Part::Text,
        _ => return (Part::Alone, colours),
    };
    let c = c1 & 0xffffff;
    (part, Some((c, c, c, c)))
}

/// How a text is drawn in the sharp picture.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Hidden,
    Plain,
    Border,
    /// Thin border, for the shadow of coloured text.
    Thin,
}

#[derive(Clone)]
pub struct Sheet {
    /// Smooth letters and how far apart their pictures are (plain, border, thin border).
    pub smooth: Option<(Rc<Vec<Smooth>>, f64)>,
    pub atlas: AtlasRef,
    /// The letters with their border are this much lower in the texture than the plain ones.
    pub border_y: f64,
    pub border: bool,
    pub cells: Rc<Vec<Cell>>,
}

pub struct Letra {
    cells: HashMap<i32, Rc<Vec<Cell>>>,
    /// Letter widths of every font of the game, put back after loading a state.
    widths: Vec<(usize, Vec<i32>)>,
    texture: Option<(AtlasRef, f64)>,
    failed: bool,
    picture: &'static [u8],
    big: &'static [u8],
    smooth: HashMap<i32, Rc<Vec<Smooth>>>,
    /// Height of each of the three parts of the big picture.
    smooth_height: f64,
    border: bool,
}

fn brightness(colour: i32) -> i32 {
    ((colour & 0xff) * 299 + (colour >> 8 & 0xff) * 587 + (colour >> 16 & 0xff) * 114) / 1000
}

/// How the shadow of a text looks in the sharp picture, and how far from the text it goes.
pub fn shadow_look(text: i32, shadow: i32, borders: bool) -> (Look, f64) {
    if borders && has_border(text) {
        (Look::Hidden, 0.0) // its border is enough
    } else if borders && brightness(shadow) < 60 && brightness(text) >= 60 {
        (Look::Thin, 0.0)
    } else {
        (Look::Plain, 0.5)
    }
}

/// Only light text gets a border. Dark or red text and the light shadows that go with it don't.
/// `colour` must be the one the game asked for: blending corners rounds it to a nearby one.
pub fn has_border(colour: i32) -> bool {
    let colour = colour & 0xffffff;
    let light = (colour & 0xff) * 299 + (colour >> 8 & 0xff) * 587 + (colour >> 16) * 114;
    light >= 150_000 && colour != 13160656 && colour != 16777214
}

impl Letra {
    /// `name`: one of SETS (Tahoma if it isn't known), or None for the game's own letters.
    pub fn new(fonts: &mut [Option<Box<Font>>], name: Option<&str>) -> Self {
        let mut cells = HashMap::new();
        let mut smooth = HashMap::new();
        let enabled = name.is_some();
        let (_, picture, mut data, big, mut big_data) = *SETS.iter().find(|s| Some(s.0) == name).unwrap_or(&SETS[0]);
        while enabled && data.len() > 2 {
            let (index, len) = (data[0] as usize, data[1] as usize);
            let name = &data[2..2 + len];
            let table = &data[2 + len..2 + len + 256 * 9];
            data = &data[2 + len + 256 * 9..];
            // same fonts and order in both files
            let mut smooth_list = Vec::new();
            if big_data.len() > 2 {
                let start = 2 + big_data[1] as usize;
                for c in big_data[start..start + 256 * 14].chunks_exact(14) {
                    let n = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
                    let small = |i: usize| f64::from(n(i) as i16) / 64.0;
                    smooth_list.push(Smooth {
                        x: n(0).into(),
                        y: n(2).into(),
                        w: n(4).into(),
                        h: n(6).into(),
                        dx: small(8),
                        dy: small(10),
                        advance: f64::from(n(12)) / 64.0,
                    });
                }
                big_data = &big_data[start + 256 * 14..];
            }
            let Some(font) = fonts.get_mut(index).and_then(|f| f.as_mut()) else { continue };
            if font.name.as_ref() != name || font.first != 0 || font.chars.len() != 256 {
                continue // another game
            }
            let mut list = Vec::with_capacity(256);
            for (char, c) in font.chars.iter_mut().zip(table.chunks_exact(9)) {
                char.offset = i32::from(c[0] as i8);
                list.push(Cell {
                    x: f64::from(u16::from_le_bytes([c[1], c[2]])),
                    y: f64::from(u16::from_le_bytes([c[3], c[4]])),
                    w: f64::from(c[5]),
                    h: f64::from(c[6]),
                    dx: i32::from(c[7] as i8),
                    dy: i32::from(c[8] as i8),
                });
            }
            cells.insert(index as i32, Rc::new(list));
            if !smooth_list.is_empty() {
                smooth.insert(index as i32, Rc::new(smooth_list));
            }
        }
        let widths = fonts
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.as_ref().map(|f| (i, f.chars.iter().map(|c| c.offset).collect())))
            .collect();
        Self { cells, widths, texture: None, failed: false, picture, big, smooth, smooth_height: 0.0, border: name != Some(PLAIN) }
    }

    /// The letters for a font, if it has new ones.
    pub fn sheet(&mut self, font: i32, renderer: &mut Renderer) -> Option<Sheet> {
        let cells = self.cells.get(&font)?.clone();
        if self.texture.is_none() && !self.failed {
            match Self::upload(self.picture, renderer) {
                Ok(t) => {
                    self.texture = Some(t);
                    if renderer.sharp() {
                        self.upload_big(t.0, renderer);
                    }
                },
                Err(e) => {
                    eprintln!("Letters: could not load them: {}", e);
                    self.failed = true;
                },
            }
        }
        let (atlas, border_y) = self.texture?;
        let smooth = self.smooth.get(&font).filter(|_| renderer.sharp() && self.smooth_height > 0.0);
        Some(Sheet { smooth: smooth.map(|s| (s.clone(), self.smooth_height)), atlas, border_y, border: self.border, cells })
    }

    /// The big picture stays in the renderer: it's only read the first time.
    fn upload_big(&mut self, atlas: AtlasRef, renderer: &mut Renderer) {
        let image = match std::mem::take(&mut self.big) {
            [] => None,
            data => image::load_from_memory(data).map(|i| i.into_luma8()).ok(),
        };
        if let Some(i) = &image {
            self.smooth_height = f64::from(i.height() / 3);
        }
        let pixels: Option<Vec<u8>> = image.as_ref().map(|i| i.as_raw().iter().flat_map(|p| [255, 255, 255, *p]).collect());
        let picture = image.as_ref().zip(pixels.as_ref()).map(|(i, p)| (p.as_slice(), i.width(), i.height()));
        renderer.set_letters(atlas, picture);
    }

    fn upload(picture: &[u8], renderer: &mut Renderer) -> Result<(AtlasRef, f64), String> {
        let image = image::load_from_memory(picture).map_err(|e| e.to_string())?.into_luma8();
        let (w, h) = image.dimensions();
        let mut pixels = Vec::with_capacity((w * h * 8) as usize);
        for limit in [255, 128] {
            for p in image.as_raw() {
                pixels.extend_from_slice(&[255, 255, 255, if *p >= limit { 255 } else { 0 }]);
            }
        }
        let atlas = renderer.upload_sprite(pixels.into_boxed_slice(), w as _, (h * 2) as _, 0, 0)?;
        Ok((atlas, h.into()))
    }

    /// Call before saving a state: the picture must not be part of it.
    pub fn release_texture(&mut self, renderer: &mut Renderer) {
        if let Some((atlas, _)) = self.texture.take() {
            renderer.delete_sprite(atlas);
        }
    }

    /// Call after loading a state: the fonts and textures were replaced by the saved ones.
    pub fn state_loaded(&mut self, fonts: &mut [Option<Box<Font>>]) {
        self.texture = None;
        for (i, widths) in &self.widths {
            if let Some(font) = fonts.get_mut(*i).and_then(|f| f.as_mut()) {
                if font.chars.len() == widths.len() {
                    font.chars.iter_mut().zip(widths).for_each(|(c, w)| c.offset = *w);
                }
            }
        }
    }
}
