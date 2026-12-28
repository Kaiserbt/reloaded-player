//! The windows that are left of the game's modal drawing: numbers, colours, the lists of the pause menu,
//! exams, the stereo and the two of the mod (options and long lists). Also the signs that are read while
//! walking. Which one is open, what is chosen, the keys and the mouse regions are the game's.

use super::{
    search::{rposition, MODAL},
    *,
};

const OPTIONS: i32 = -779;
const LONG_LIST: i32 = -777;
const NUMBER: i32 = 6241;
const COLOUR: i32 = 6240;
const MENU: i32 = 6264;
const EXAM: i32 = 6842;
const EXAM_OF_FIVE: i32 = 6843;
const STEREO: i32 = 10073;

/// Where each branch starts, where the next one does (none: the end) and what it has to be to replace it.
const BRANCHES: [(&[i32], i32, Option<i32>, u64); 7] = [
    (&[OPTIONS], OPTIONS, Some(-778), 0xabfdeb280514ebf9),
    (&[LONG_LIST], LONG_LIST, Some(7292), 0x24531434508fb4d9),
    (&[NUMBER], NUMBER, Some(6242), 0x914372479c941eb6),
    (&[COLOUR], COLOUR, Some(MENU), 0x5a42737b57cd796),
    (&[MENU], MENU, Some(6293), 0x8d7bca8c99257995),
    (&[EXAM, EXAM_OF_FIVE], EXAM, Some(STEREO), 0xf5a2c54783818fc8),
    (&[STEREO], STEREO, None, 0x1acf4b2fa98186db),
];
const FIRST_WINDOW: &[u8] = b"if(global.drawModalSystem=(-779))";

/// The text of a sign, and the objects that hide it: a battle that starts and a change of place.
pub(super) const SIGN: usize = 8186;
const SIGN_HASH: u64 = 0xec59d87b2a6f7c28;
const SIGN_START: &[u8] = b"if(canshow=true)";
const HIDE_SIGN: [i32; 2] = [386, 273];

/// Scripts of the game.
const BIG_VIEW: usize = 7264;
const COLOUR_OF_LIST: usize = 7231;

const STEREO_BUTTONS: i32 = 2894;

impl Game {
    pub(super) fn set_global(&mut self, name: &[u8], value: Value) {
        if let Some(id) = self.compiler.find_field_id(name) {
            match self.globals.fields.get_mut(&id) {
                Some(field) => field.set(0, value),
                None => {
                    self.globals.fields.insert(id, crate::instance::Field::new(0, value));
                },
            }
        }
    }

    /// A value of the game as text, whatever it is.
    pub(super) fn shown(&self, name: &[u8], index: i32) -> gml::String {
        match self.global(name, index.max(0) as u32) {
            Some(Value::Str(s)) => s,
            Some(v) => v.repr(),
            None => gml::String::from(""),
        }
    }

    pub(super) fn other_window(&mut self, context: &mut Context) -> gml::Result<bool> {
        let kind = self.number(b"drawModalSystem", 0);
        let Some(&(_, start, next, expected)) = BRANCHES.iter().find(|b| b.0.contains(&kind)) else { return Ok(false) };
        let Some(Some(script)) = self.assets.scripts.get(MODAL) else { return Ok(false) };
        let source: &[u8] = script.source.as_ref();
        let find = |kind: i32| rposition(source, format!("if(global.drawModalSystem=({}))", kind).as_bytes());
        let end = match next {
            Some(next) => find(next),
            None => Some(source.len()),
        };
        let unchanged = match (find(start), end) {
            (Some(start), Some(end)) => start < end && hash(&source[start..end]) == expected,
            _ => false,
        };
        if !unchanged {
            return Ok(false)
        }
        let context = &*context;
        self.inside_view(context, MODAL, FIRST_WINDOW, |game| {
            let (view_x, view_y, view_w, _) = game.view_corner();
            let big = game.call(context, BIG_VIEW, &[])?.is_truthy();
            // the game's own offsets: some windows are centred, the others are at a fixed place
            let centre = view_x + view_w / 2.0;
            let fixed = view_x + if big { 88.0 } else { 40.0 };
            let top = view_y + if big { 99.0 } else { 0.0 };
            match kind {
                OPTIONS | LONG_LIST => game.panel_window(context, kind),
                NUMBER => {
                    game.number_window(centre - 120.0, view_y + if big { 99.0 } else { 16.0 }, big);
                    Ok(())
                },
                COLOUR => game.colour_window(context, fixed, top),
                MENU => {
                    let x = match game.number(b"drawModalMayus", 0) {
                        1 => view_x + 200.0,
                        3 => view_x + 100.0,
                        _ => fixed,
                    };
                    game.menu_list(x, top);
                    Ok(())
                },
                EXAM | EXAM_OF_FIVE => {
                    game.exam(centre - 120.0, top, if kind == EXAM { 4 } else { 5 });
                    Ok(())
                },
                _ => {
                    game.stereo(centre - 160.0, view_y + if big { 99.0 } else { 15.0 });
                    Ok(())
                },
            }
        })
    }

    /// The text of a sign. When nothing has to be seen the game's script does what is left.
    pub(super) fn sign_text(&mut self, context: &mut Context) -> gml::Result<bool> {
        let unchanged = self.assets.scripts.get_asset(SIGN as i32).map(|s| hash(s.source.as_ref())) == Some(SIGN_HASH);
        let truthy = |name: &[u8]| self.global(name, 0).map_or(false, |v| v.is_truthy());
        if !unchanged
            || self.value(context.this, b"canshow") != 1
            || truthy(b"wait")
            || truthy(b"hideCartelD")
            || HIDE_SIGN.iter().any(|o| !self.all_of(*o).is_empty())
        {
            return Ok(false)
        }
        let Some(Value::Str(text)) = self.field(context.this, b"spr", 0) else { return Ok(false) };
        self.inside_view(context, SIGN, SIGN_START, |game| {
            let (x, y, ..) = game.view_corner();
            game.said(x, y, &text);
            Ok(())
        })
    }

    pub(super) fn row_box(&mut self, x: f64, y: f64, w: f64, h: f64, chosen: bool) {
        if chosen {
            self.panel(x, y, w, h, 4.5, PANEL_SELECTED, GOLD, 0.75);
        } else {
            self.box_shape(x, y, w, h, 4.5, PANEL_EMPTY);
        }
    }

    /// The four arrows and two buttons, where the game looks for them.
    fn touch_pad(&mut self, arrows: (f64, f64), buttons: (f64, f64)) {
        for (turn, dx, dy) in [(0, 43.0, 0.0), (90, 20.0, 22.0), (180, 42.0, 23.0), (270, 65.0, 23.0)] {
            self.touch_arrow(turn, arrows.0 + dx, arrows.1 + dy);
        }
        self.touch_button(30, buttons.0 + 282.0, buttons.1);
        self.touch_button(31, buttons.0 + 245.0, buttons.1);
    }

    /// The lists of the pause menu, the party and the boxes: at most ten rows.
    fn menu_list(&mut self, x: f64, y: f64) {
        let count = self.number(b"drawModalParam", 0);
        let chosen = self.number(b"drawModalSel", 0);
        let first = if count <= 9 || (chosen != 0 && chosen <= 5) {
            1
        } else if chosen + 3 >= count || chosen == 0 {
            count - 8
        } else {
            chosen - 4
        };
        let mut rows: Vec<(i32, gml::String)> =
            (first..=(first + 9).min(count)).map(|i| (i, self.shown(b"optionSelection", i))).collect();
        // the mouse uses them
        self.set_global(b"drawModalIni", first.into());
        self.set_global(b"drawModalOffset", (12 + 16 * rows.len() as i32).into());
        if count <= 9 || first == count - 8 {
            rows.push((0, self.shown(b"drawModalMenuText", 0)));
        }
        let height = 16.0 * rows.len() as f64 + 9.0;
        self.panel(x + 5.0, y + 6.0, 110.0, height, 8.0, PANEL, EDGE, 0.75);
        for (row, (option, text)) in rows.iter().enumerate() {
            let middle = y + 18.5 + 16.0 * row as f64;
            let selected = *option == chosen;
            if selected {
                self.row_box(x + 10.0, middle - 7.5, 100.0, 15.0, true);
            }
            let text: Vec<u8> = text.as_ref().iter().map(|b| if *b == b'#' { b' ' } else { *b }).collect();
            let colour = if selected { PICKED } else if *option == 0 { DIM } else { TEXT };
            self.line(x + 60.0, middle, text.as_slice().into(), 86.0, 0.9, colour, Halign::Middle);
        }
        let arrow = x + 60.0;
        if first > 1 {
            self.triangle([(arrow, y + 6.8), (arrow - 3.5, y + 10.0), (arrow + 3.5, y + 10.0)], GOLD);
        }
        if rows.last().map_or(false, |r| r.0 != 0) {
            let end = y + 6.0 + height;
            self.triangle([(arrow, end - 0.8), (arrow - 3.5, end - 4.0), (arrow + 3.5, end - 4.0)], GOLD);
        }

        if self.number(b"touch_control", 0) == 0 {
            return
        }
        let (view_x, view_y, ..) = self.view_corner();
        let places = match self.number(b"drawModalMayus", 0) {
            1 => [33.0, 32.0, 69.0, 109.0],
            2 => [287.0, 288.0, 251.0, 211.0],
            _ => return,
        };
        self.touch_arrow(0, view_x + places[0], view_y + 137.0);
        self.touch_arrow(180, view_x + places[1], view_y + 160.0);
        self.touch_button(30, view_x + places[2], view_y + 154.0);
        self.touch_button(31, view_x + places[3], view_y + 154.0);
    }

    /// A number, one box for each figure. The one that the arrows change is marked.
    fn number_window(&mut self, x: f64, y: f64, big: bool) {
        self.panel(x + 38.0, y + 9.0, 164.0, 118.0, 8.0, PANEL, EDGE, 0.75);
        let text = self.global_string(b"drawModalText", 0);
        let lines: Vec<gml::String> = text
            .as_ref()
            .split(|b| *b == b'#')
            .filter(|l| l.iter().any(|b| *b != b' '))
            .map(gml::String::from)
            .collect();
        let step = (48.0 / lines.len().max(1) as f64).min(14.0);
        let first = y + 39.0 - step * (lines.len() as f64 - 1.0) / 2.0;
        for (i, line) in lines.into_iter().enumerate() {
            self.line(x + 120.0, first + step * i as f64, line, 148.0, (step / 14.0).min(0.95), TEXT, Halign::Middle);
        }

        let shown = self.shown(b"drawModalSel", 0);
        let figures: Vec<u8> = shown.as_ref().iter().copied().filter(u8::is_ascii_digit).collect();
        let decimals = self.global(b"drawModalMayus", 0).map_or(false, |v| v.is_truthy());
        let count = self.number(b"drawModalIni", 0).max(figures.len() as i32).max(1);
        let marked = self.number(b"drawModalOffset", 0);
        let gap = if decimals { 6.0 } else { 0.0 };
        let cell = ((148.0 - gap) / f64::from(count)).min(16.0);
        let right = x + 120.0 + (cell * f64::from(count) + gap) / 2.0;
        for i in 0..count {
            let left = right - cell * f64::from(i + 1) - if decimals && i >= 2 { gap } else { 0.0 };
            self.row_box(left + 1.0, y + 71.0, cell - 2.0, 20.0, i == marked);
            let figure = figures.len().checked_sub(i as usize + 1).map(|at| figures[at]);
            let colour = if i == marked { PICKED } else if figure.is_some() { TEXT } else { DIM };
            let figure = [figure.unwrap_or(b'0')];
            self.line(left + cell / 2.0, y + 81.0, figure.as_slice().into(), cell - 3.0, 1.1, colour, Halign::Middle);
            if i == marked {
                let middle = left + cell / 2.0;
                self.triangle([(middle, y + 66.0), (middle - 3.0, y + 69.5), (middle + 3.0, y + 69.5)], GOLD);
                self.triangle([(middle, y + 96.0), (middle - 3.0, y + 92.5), (middle + 3.0, y + 92.5)], GOLD);
            }
        }
        if decimals {
            let comma = self.to_game_text(",");
            self.line(right - 2.0 * cell - gap / 2.0, y + 83.0, comma, 6.0, 1.0, TEXT, Halign::Middle);
        }
        let accept = self.global_string(b"drawModalMenuText", 0);
        self.answer(x + 51.0, y + 105.0, 137.0, accept, true);

        if self.number(b"touch_control", 0) != 0 {
            let (view_x, ..) = self.view_corner();
            let (arrows, buttons) = if big {
                ((x - 59.0, y + 113.0), (x + 128.0, y + 159.0))
            } else {
                ((view_x, y + 109.0), (view_x, y + 127.0))
            };
            self.touch_pad(arrows, buttons);
        }
    }

    /// The colours to choose from, the chosen one and how much red, green and blue it has.
    fn colour_window(&mut self, context: &Context, x: f64, y: f64) -> gml::Result<()> {
        self.panel(x + 8.0, y + 5.0, 224.0, 171.0, 8.0, PANEL, EDGE, 0.75);
        let chosen = self.number(b"drawModalParam", 0);
        for i in 0..55 {
            let colour = self.call_number(context, COLOUR_OF_LIST, &[(i + 1).into()])?;
            let (left, top) = (x + 18.0 + 19.0 * f64::from(i % 11), y + 13.0 + 19.0 * f64::from(i / 11));
            if i == chosen {
                self.box_shape(left - 2.0, top - 2.0, 18.0, 18.0, 5.0, GOLD);
                self.box_shape(left - 0.75, top - 0.75, 15.5, 15.5, 4.0, PANEL);
                // the game takes the colour from here
                self.set_global(b"drawModalSel", colour.into());
            }
            self.box_shape(left, top, 14.0, 14.0, 3.5, colour);
        }
        let colour = self.number(b"drawModalSel", 0);
        self.panel(x + 16.0, y + 114.0, 54.0, 31.0, 5.0, colour, EDGE, 1.0);
        let parts = [(55, 76.0, 0, rgb(236, 92, 92)), (56, 126.0, 8, HP_GOOD), (57, 176.0, 16, rgb(96, 150, 255))];
        for (option, at, shift, tint) in parts {
            let selected = chosen.abs() == option;
            // negative while its number is being changed
            let changing = chosen == -option;
            self.row_box(x + at, y + 116.0, 44.0, 27.0, selected);
            self.box_shape(x + at + 8.0, y + 138.0, 28.0, 2.0, 1.0, tint);
            let value = self.to_game_text(&((colour >> shift) & 0xff).to_string());
            let tone = if changing { PICKED } else { TEXT };
            self.line(x + at + 22.0, y + 128.0, value, 26.0, 0.95, tone, Halign::Middle);
            if changing {
                let middle = x + at + 22.0;
                self.triangle([(middle, y + 117.5), (middle - 3.0, y + 120.5), (middle + 3.0, y + 120.5)], GOLD);
                self.triangle([(middle, y + 137.0), (middle - 3.0, y + 134.5), (middle + 3.0, y + 134.5)], GOLD);
            }
        }
        let accept = self.global_string(b"drawModalMenuText", 0);
        self.answer(x + 71.0, y + 154.0, 98.0, accept, chosen == 58);
        if self.number(b"touch_control", 0) != 0 {
            let (view_x, view_y, ..) = self.view_corner();
            self.touch_pad((view_x, view_y + 129.0), (view_x, view_y + 147.0));
            self.touch_button(2, view_x + 20.0, view_y + 20.0);
        }
        Ok(())
    }

    /// A question with four or five answers, each one as long as it needs.
    fn exam(&mut self, x: f64, y: f64, count: i32) {
        self.panel(x + 4.0, y + 3.0, 232.0, 174.0, 8.0, PANEL, EDGE, 0.75);
        let split = |text: gml::String| -> Vec<gml::String> {
            text.as_ref().split(|b| *b == b'#').map(gml::String::from).collect()
        };
        let question = split(self.global_string(b"drawModalText", 0));
        let answers: Vec<_> = (1..=count).map(|i| split(self.shown(b"optionSelection", i))).collect();
        let lines = question.len() + answers.iter().map(Vec::len).sum::<usize>();
        let step = ((166.0 - 3.0 * f64::from(count)) / lines as f64).min(15.0);
        let size = (step / 15.0).min(0.9);
        let mut at = y + 8.0;
        for line in question {
            self.line(x + 120.0, at + step / 2.0, line, 214.0, size, GOLD, Halign::Middle);
            at += step;
        }
        let chosen = self.number(b"drawModalSel", 0);
        for (i, answer) in answers.into_iter().enumerate() {
            let selected = chosen == i as i32 + 1;
            at += 2.0;
            let height = step * answer.len() as f64;
            self.row_box(x + 10.0, at, 220.0, height, selected);
            for line in answer {
                let colour = if selected { PICKED } else { TEXT };
                self.line(x + 18.0, at + step / 2.0, line, 204.0, size, colour, Halign::Left);
                at += step;
            }
            at += 1.0;
        }
        if self.number(b"touch_control", 0) != 0 {
            let (view_x, view_y, ..) = self.view_corner();
            self.touch_arrow(0, view_x + 24.0, view_y + 119.0);
            self.touch_arrow(180, view_x + 23.0, view_y + 142.0);
            self.touch_button(30, view_x + 297.0, view_y + 131.0);
        }
    }

    /// The song of a stereo and its five buttons.
    fn stereo(&mut self, x: f64, y: f64) {
        self.panel(x + 42.0, y + 9.0, 236.0, 118.0, 8.0, PANEL, EDGE, 0.75);
        let song = self.global_string(b"drawModalParam", 0);
        let lines: Vec<gml::String> = song.as_ref().split(|b| *b == b'#').map(gml::String::from).collect();
        let step = (56.0 / lines.len() as f64).min(14.0);
        let first = y + 47.0 - step * (lines.len() as f64 - 1.0) / 2.0;
        for (i, line) in lines.into_iter().enumerate() {
            self.line(x + 160.0, first + step * i as f64, line, 216.0, (step / 14.0).min(0.95), TEXT, Halign::Middle);
        }
        let chosen = self.number(b"drawModalSel", 0);
        for i in 0..5 {
            let selected = chosen == i + 1;
            let left = x + 61.0 + 40.0 * f64::from(i);
            let (fill, edge) = if selected { (PANEL_SELECTED, GOLD) } else { (BUTTON, EDGE) };
            self.panel(left, y + 86.0, 38.0, 17.0, 5.0, fill, edge, 0.75);
            // the picture without its square edge
            if let Some(atlas) = self.assets.sprites.get_asset(STEREO_BUTTONS).and_then(|s| s.get_atlas_ref(i)) {
                let (white, alpha) = (0xffffff, if selected { 1.0 } else { 0.6 });
                self.renderer.draw_sprite_general(
                    atlas, 2.0, 2.0, 34.0, 13.0, left + 2.0, y + 88.0, 1.0, 1.0, 0.0, white, white, white, white, alpha,
                    false,
                );
            }
        }
        if (1..=5).contains(&chosen) {
            let label = self.shown(b"optionSelection", chosen);
            self.line(x + 160.0, y + 114.0, label, 200.0, 0.9, PICKED, Halign::Middle);
        }
    }
}
