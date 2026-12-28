//! The mod's search window (bag, PC, choosing a Pokémon or an item), drawn again. It is one branch of
//! the game's modal drawing: the code before and after that branch still runs, only the drawing is here.
//! The text, the list, the keys and the mouse regions are the game's.

use super::{
    panel::{ACCENT, BG, CHOSEN, FAINT, LINE, PANEL_BACK, ROW, TITLE, WORDS},
    *,
};

/// The script that draws every modal window, and the value that selects the search window.
pub(super) const MODAL: usize = 5989;
const SEARCH: i32 = -778;
/// The branch as it was up to the mod v10.17, and since v10.18, which has more kinds of list.
const BRANCH_HASHES: [u64; 2] = [0xf64c1338c74f678f, 0x804d070fb0d1a5fd];
const BRANCH: &[u8] = b"if(global.drawModalSystem=(-778))";
const NEXT: &[u8] = b"if(global.drawModalSystem=(-777))";
/// The part of the newer branch that draws the picture and data of moves, items and characters.
const DETAILS: &[u8] = b"if(global.mod_bq>=5){";
const DETAILS_END: &[u8] = b"if(global.mod_bq=4){";

const ITEM_ICON: usize = 5962;
const ITEM_PICTURE: usize = 5966;
const ITEM_NAME: usize = 6661;

pub(super) fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub(super) fn rposition(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// The code of the mod with the colours of these menus instead of its own.
fn modern_colours(source: &[u8]) -> Vec<u8> {
    let mut code = source.to_vec();
    for (own, colour) in [
        (&b"make_color_rgb(12,16,30)"[..], PANEL_BACK),
        (&b"make_color_rgb(150,185,255)"[..], LINE),
        (&b"make_color_rgb(255,214,74)"[..], ACCENT),
        (&b"make_color_rgb(190,205,235)"[..], FAINT),
    ] {
        while let Some(at) = position(&code, own) {
            code.splice(at..at + own.len(), format!("({})", colour).into_bytes());
        }
    }
    code
}

impl Game {
    pub(super) fn search_window(&mut self, context: &mut Context) -> gml::Result<bool> {
        if self.number(b"drawModalSystem", 0) != SEARCH {
            return Ok(false)
        }
        let Some(Some(script)) = self.assets.scripts.get(MODAL) else { return Ok(false) };
        let source = script.source.clone();
        let source: &[u8] = source.as_ref();
        let (Some(start), Some(end)) = (position(source, BRANCH), position(source, NEXT)) else { return Ok(false) };
        if start >= end || !BRANCH_HASHES.contains(&hash(&source[start..end])) {
            return Ok(false)
        }
        let branch = &source[start..end];
        let (Some(after), Some(exit)) =
            (rposition(branch, b"global.mod_tf-=1;"), rposition(branch, b"exit;}"))
        else {
            return Ok(false)
        };
        let (Ok(before), Ok(after)) =
            (self.compiler.compile(&source[..start]), self.compiler.compile(&branch[after..exit]))
        else {
            return Ok(false)
        };
        let details = match position(branch, DETAILS) {
            Some(from) => match position(&branch[from..], DETAILS_END)
                .map(|to| self.compiler.compile(&modern_colours(&branch[from..from + to])))
            {
                Some(Ok(code)) => Some(code),
                _ => return Ok(false),
            },
            None => None,
        };
        let mut own = Context::copy_with_args(context, Default::default(), 0);
        self.execute(&before, &mut own)?;
        let saved = (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha);
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let result = self.draw_search(context);
        (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha) = saved;
        result?;
        if let Some(details) = details {
            self.execute(&details, &mut own)?;
        }
        self.execute(&after, &mut own)?;
        Ok(true)
    }

    pub(super) fn global_string(&self, name: &[u8], index: u32) -> gml::String {
        match self.global(name, index) {
            Some(Value::Str(s)) => s,
            _ => gml::String::from(""),
        }
    }

    /// A string in one line, made narrower if it doesn't fit.
    fn fitted(&mut self, x: f64, y: f64, string: gml::String, font: i32, width: f64, colour: i32, align: Halign) {
        let full = self.text_width(string.clone(), font);
        let size = (width / f64::from(full.max(1))).min(1.0);
        self.menu_string(x, y, string, font, size, colour, align);
    }

    fn draw_search(&mut self, context: &mut Context) -> gml::Result<()> {
        let view = &self.room.views[0];
        let x = f64::from(view.source_x) + (f64::from(view.source_w) - 300.0) / 2.0;
        let y = f64::from(view.source_y) + (f64::from(view.source_h) - 172.0) / 2.0;
        let mode = self.number(b"mod_bq", 0);
        let count = self.number(b"mod_bn", 0);
        let total = count.min(if mode >= 5 { 600 } else { 60 });
        let selected = self.number(b"mod_bs", 0);
        let first = 1.max((selected - 3).min(total - 6));
        let preview = mode >= 3 && mode != 6;

        self.panel(x - 1.0, y - 1.0, 302.0, 174.0, 8.0, BG, LINE, 0.75);
        let title = self.global_string(b"drawModalText", 0);
        self.fitted(x + 150.0, y + 3.5, title, FONT_SMALL, 250.0, TITLE, Halign::Middle);
        self.box_shape(x + 283.0, y + 3.0, 13.0, 13.0, 4.0, CHOSEN);
        self.text(x + 289.5, y + 3.0, "X", FONT_SMALL, 0.9, WORDS, Halign::Middle);

        self.box_shape(x + 6.0, y + 20.0, 288.0, 18.0, 5.0, PANEL_BACK);
        let mut typed: Vec<u8> = self.global_string(b"mod_bx", 0).as_ref().to_vec();
        typed.push(b'_');
        self.menu_string(x + 12.0, y + 22.0, typed.as_slice().into(), FONT_SMALL, 1.0, WORDS, Halign::Left);

        let row_width = match mode {
            5 => 162.0,
            _ if preview => 194.0,
            _ => 292.0,
        };
        for k in 0..7 {
            let row = first + k;
            if row < 1 || row > total {
                continue
            }
            let at = y + 42.0 + f64::from(16 * k);
            let chosen = row == selected;
            if chosen {
                self.box_shape(x + 4.0, at, row_width, 15.0, 3.5, CHOSEN);
                self.box_shape(x + 5.0, at + 2.0, 2.0, 11.0, 1.0, ACCENT);
            } else {
                self.box_shape(x + 4.0, at, row_width, 15.0, 3.5, ROW);
            }
            let index = row as u32;
            let mut name_at = 11.0;
            if matches!(mode, 1 | 4 | 7) {
                name_at = 27.0;
                let item = self.global(b"mod_bo", index).unwrap_or_else(|| Value::from(0));
                let shown = item.round() > 0;
                let icon = [item, (x + 15.0).round().into(), (at + 8.0).round().into(), 1.into()];
                if shown {
                    self.call(context, ITEM_ICON, &icon)?;
                }
            }
            let name = self.global_string(b"mod_bt", index);
            let extra = self.global_string(b"mod_bc", index);
            let right = x + row_width - 1.0;
            let taken = f64::from(self.text_width(extra.clone(), FONT_SMALL));
            let room = (right - 8.0 - taken) - (x + name_at);
            self.fitted(x + name_at, at + 0.5, name, FONT_SMALL, room, if chosen { TITLE } else { WORDS }, Halign::Left);
            self.menu_string(right - 2.0, at + 0.5, extra, FONT_SMALL, 1.0, if chosen { ACCENT } else { FAINT }, Halign::Right);
        }

        // moves, items and characters of the newer lists are drawn by the mod itself
        if matches!(mode, 3 | 4 | 10) {
            self.box_shape(x + 202.0, y + 42.0, 93.0, 111.0, 5.0, PANEL_BACK);
            if mode == 4 {
                self.search_item(context, x, y, count, selected)?;
            } else {
                self.search_pokemon(x, y);
            }
        }

        let typed = self.global_string(b"mod_bx", 0);
        let footer = if typed.as_ref().is_empty() {
            match mode {
                4 => "Escribe el nombre o el número del objeto".to_string(),
                3 => "Escribe un nombre o un número".to_string(),
                5.. => format!("Escribe para filtrar  ·  {} / {}  ·  Esc: volver", selected.min(count), count),
                _ => "Escribe para buscar · Enter: repetir".to_string(),
            }
        } else if total == 0 {
            "Sin resultados".to_string()
        } else {
            let action = if mode >= 3 { "usar" } else { "ir" };
            format!("{} / {}  ·  Enter: {}  ·  Esc: salir", selected, count, action)
        };
        self.text(x + 150.0, y + 158.0, &footer, FONT_SMALL, 0.9, FAINT, Halign::Middle);
        Ok(())
    }

    fn search_item(&mut self, context: &Context, x: f64, y: f64, count: i32, selected: i32) -> gml::Result<()> {
        if count <= 0 {
            return Ok(())
        }
        let item = self.global(b"mod_bo", selected.max(0) as u32).map_or(0, |v| v.round());
        if item <= 0 {
            return Ok(())
        }
        self.ring(x + 248.5, y + 68.0, 19.0, 17.5, CHOSEN);
        let picture = [(x + 234.0).round().into(), (y + 54.0).round().into(), item.into()];
        self.call(context, ITEM_PICTURE, &picture)?;
        if let Value::Str(name) = self.call(context, ITEM_NAME, &[item.into()])? {
            self.fitted(x + 248.5, y + 96.0, name, FONT_SMALL, 85.0, WORDS, Halign::Middle);
        }
        self.text(x + 290.0, y + 140.0, &format!("N.º {}", item), FONT_SMALL, 0.8, FAINT, Halign::Right);
        Ok(())
    }

    /// The animated picture of the Pokémon under the cursor, loaded by the game's search.
    fn search_pokemon(&mut self, x: f64, y: f64) {
        if self.number(b"mod_pv", 0) <= 0 {
            return
        }
        let frame = self.number(b"mod_pvf", 0);
        let (mut direction, mut mirror) = match (frame / 8).rem_euclid(4) {
            1 => (6, 1.0),
            2 => (8, 1.0),
            3 => (4, 1.0),
            _ => (2, 1.0),
        };
        let mut sprite = self.number(b"mod_pvs", direction);
        if sprite < 0 && direction == 4 {
            sprite = self.number(b"mod_pvs", 6);
            mirror = -1.0;
        }
        if sprite < 0 {
            direction = 2;
            sprite = self.number(b"mod_pvs", direction);
            mirror = 1.0;
        }
        let Some(asset) = self.assets.sprites.get_asset(sprite) else { return };
        let (width, height) = (f64::from(asset.width), f64::from(asset.height));
        let (origin_x, origin_y) = (f64::from(asset.origin_x), f64::from(asset.origin_y));
        let frames = asset.frames.len().max(1) as i32;
        let Some(atlas) = asset.get_atlas_ref(frame.rem_euclid(frames)) else { return };
        let mut size = (86.0 / width).min(104.0 / height).min(3.0);
        if size > 1.0 {
            size = size.floor();
        }
        let at_x = (x + 248.0 - mirror * size * (width / 2.0 - origin_x)).round();
        let at_y = (y + 98.0 - size * (height / 2.0 - origin_y)).round();
        self.renderer.draw_sprite(atlas, at_x, at_y, mirror * size, size, 0.0, 0xffffff, 1.0);
    }
}
