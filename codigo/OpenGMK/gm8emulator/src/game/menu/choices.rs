//! The lists that open over the game, in battles and outside: options, one of the party's Pokémon, a move
//! to learn or to forget and the name of a Pokémon. Which one is chosen, the keys and the mouse regions are
//! the game's; here they are only drawn.

use super::{
    search::{position, MODAL},
    *,
};

/// Values of the modal drawing, that are also the scripts that open each list.
const NICKNAME: i32 = 6242;
const LIST: i32 = 6293;
const BIG_LIST: i32 = 6234;
const SPECIAL_LIST: i32 = 6299;
const PARTY_CHOICE: i32 = 6284;
const PARTY_ALLOWED: i32 = 6286;
const PARTY_EGGS: i32 = 6255;
const PARTY_ANY: i32 = 6306;
const LEARN: i32 = 5384;
const REPLACE: i32 = 6191;
const FORGET: i32 = 6203;

/// The parts of the modal drawing where those lists are, and what they have to be to replace them.
const NICKNAME_PART: (&[u8], &[u8], u64) =
    (b"if(global.drawModalSystem=(6242))", b"if(global.drawModalSystem=(6240))", 0xa29b43f76dfc3d8a);
const LISTS_PART: (&[u8], &[u8], u64) =
    (b"if(global.drawModalSystem=(6293))", b"if(global.drawModalSystem=(6842))", 0x42de78f60c8420af);
const FIRST_WINDOW: &[u8] = b"if(global.drawModalSystem=(-779))";

/// Scripts of the game.
const BIG_VIEW: usize = 7264;
const MOVE_NAME: usize = 6648;
const MOVE_TYPE: usize = 7070;
const MOVE_CLASS: usize = 7072;
const MOVE_POWER: usize = 7063;
const MOVE_PP: usize = 7067;
const LAST_LINES: usize = 7305;
const NAME_IS_VALID: usize = 7313;

const TYPE_ICONS: i32 = 2482;
const CLASS_WIDE: i32 = 75;
const CLASS_ROUND: i32 = 2890;
const CASE_KEY: i32 = 2899;
const CASE_KEY_CHOSEN: i32 = 2898;
const BACK_KEY: i32 = 2900;
const CLEAR_KEY: i32 = 2901;

const BAD: i32 = rgb(236, 92, 92);

/// The letters of the game's keyboard: capitals, small letters and the rest.
const LETTERS: [[&str; 7]; 3] = [
    ["ABCDEF", "GHIJKL", "MNÑOPQ", "RSTUVW", "XYZ ?!", "123456", "7890.-"],
    ["abcdef", "ghijkl", "mnñopq", "rstuvw", "xyz ¿¡", "=@<>%&", "/;:+,'"],
    ["ÁÉÍÓÚÜ", "áéíóúü", "*ºª€$~", "()[]{}", "çÇ\\|¬_", "´`¨^§\"", "      "],
];

/// Lines of a text of the game, without the empty ones.
fn full_lines(text: &gml::String) -> Vec<gml::String> {
    let lines = text.as_ref().split(|b| *b == b'#');
    lines.filter(|l| l.iter().any(|b| *b != b' ')).map(gml::String::from).collect()
}

impl Game {
    pub(super) fn choice_window(&mut self, context: &mut Context) -> gml::Result<bool> {
        let kind = self.number(b"drawModalSystem", 0);
        let part = match kind {
            NICKNAME => NICKNAME_PART,
            LIST | BIG_LIST | SPECIAL_LIST | PARTY_CHOICE | PARTY_ALLOWED | PARTY_EGGS | PARTY_ANY | LEARN | REPLACE
            | FORGET => LISTS_PART,
            _ => return Ok(false),
        };
        let Some(Some(script)) = self.assets.scripts.get(MODAL) else { return Ok(false) };
        let source: &[u8] = script.source.as_ref();
        let unchanged = match (position(source, part.0), position(source, part.1)) {
            (Some(start), Some(end)) => start < end && hash(&source[start..end]) == part.2,
            _ => false,
        };
        if !unchanged {
            return Ok(false)
        }
        let context = &*context;
        self.inside_view(context, MODAL, FIRST_WINDOW, |game| {
            let (view_x, view_y, view_w, _) = game.view_corner();
            let big = game.call(context, BIG_VIEW, &[])?.is_truthy();
            let x = view_x + view_w / 2.0 - 120.0;
            let y = view_y + if big { 99.0 } else { 0.0 };
            let text = game.global_string(b"drawModalText", 0);
            game.said(x - 40.0, y, &text);
            match kind {
                NICKNAME => game.nickname(context, x, y, big),
                LIST | BIG_LIST | SPECIAL_LIST => {
                    game.option_list(kind, x, y, big);
                    Ok(())
                },
                LEARN | REPLACE => game.move_question(context, kind, x, y, big),
                FORGET => game.forget_list(context, x, y, big),
                _ => game.party_choice(context, kind, x, y),
            }
        })
    }

    /// The selected option; none if it isn't a number.
    fn chosen_option(&self) -> i32 {
        match self.global(b"drawModalSel", 0) {
            Some(Value::Real(r)) => Value::Real(r).round(),
            _ => -1,
        }
    }

    fn option_list(&mut self, kind: i32, x: f64, y: f64, big: bool) {
        // while the text is being written there is no list yet
        let cancel = self.global_string(b"drawModalMenuText", 0);
        let state = self.global(b"drawModalMayus", 0);
        let ready = if kind == SPECIAL_LIST {
            !cancel.as_ref().is_empty()
        } else {
            state.as_ref().map_or(false, |v| v.is_truthy())
        };
        if !ready {
            return
        }
        let count = self.number(b"drawModalParam", 0);
        let chosen = self.chosen_option();
        // as the game chooses which ones are seen
        let first = if count <= 5 || (chosen != 0 && chosen <= 3) {
            1
        } else if chosen + 1 >= count || chosen == 0 {
            count - 4
        } else {
            chosen - 2
        };
        let last = (first + 5).min(count);
        let mut rows: Vec<(i32, gml::String)> =
            (first..=last).map(|i| (i, self.global_string(b"optionSelection", i as u32))).collect();
        if count <= 5 || first == count - 4 {
            rows.push((0, cancel));
        }

        let wide = kind == BIG_LIST || (kind == SPECIAL_LIST && state.map_or(false, |v| v.round() == 2));
        let width = if wide { 236.0 } else { 150.0 };
        let step = (108.0 / rows.len() as f64).min(17.0);
        let height = step * rows.len() as f64 + 9.0;
        let (left, top) = (x + 120.0 - width / 2.0, y + 69.0 - height / 2.0);
        self.panel(left, top, width, height, 8.0, PANEL, EDGE, 0.75);
        for (row, (option, text)) in rows.iter().enumerate() {
            let at = top + 5.0 + step * row as f64;
            let selected = *option == chosen;
            if selected {
                self.panel(left + 5.0, at, width - 10.0, step - 1.0, 4.5, PANEL_SELECTED, GOLD, 0.75);
            }
            let lines = full_lines(text);
            let text: Vec<u8> = lines.iter().map(|l| l.as_ref()).collect::<Vec<&[u8]>>().join(&b' ');
            let colour = if selected { PICKED } else if *option == 0 { DIM } else { TEXT };
            let room = if count > 5 { width - 44.0 } else { width - 20.0 };
            let middle = at + (step - 1.0) / 2.0;
            self.line(x + 120.0, middle, text.as_slice().into(), room, 0.9, colour, Halign::Middle);
        }
        // there are more above or below
        let arrow = left + width - 12.0;
        if first > 1 {
            self.triangle([(arrow, top + 9.0), (arrow - 3.5, top + 13.5), (arrow + 3.5, top + 13.5)], DIM);
        }
        if rows.last().map_or(false, |r| r.0 != 0) {
            let bottom = top + height;
            self.triangle([(arrow, bottom - 9.0), (arrow - 3.5, bottom - 13.5), (arrow + 3.5, bottom - 13.5)], DIM);
        }

        if self.number(b"touch_control", 0) == 0 {
            return
        }
        // where the game looks for them; the first list has its own place
        let (view_x, view_y, ..) = self.view_corner();
        let (arrows, buttons) = match (kind, big) {
            (LIST, true) => ((view_x + 29.0, view_y + 95.0), (view_x + 216.0, view_y + 131.0)),
            (BIG_LIST, true) => ((x, y), (x, y)),
            _ => ((view_x, view_y), (view_x, view_y)),
        };
        self.touch_arrow(0, arrows.0 + 43.0, arrows.1 + 109.0);
        self.touch_arrow(180, arrows.0 + 42.0, arrows.1 + 132.0);
        self.touch_button(30, buttons.0 + 282.0, buttons.1 + 127.0);
        self.touch_button(31, buttons.0 + 245.0, buttons.1 + 127.0);
    }

    /// The six Pokémon of the party. The chosen one is filled, as in the boxes of the PC.
    fn party_choice(&mut self, context: &Context, kind: i32, x: f64, y: f64) -> gml::Result<()> {
        let chosen = self.chosen_option();
        self.panel(x + 48.0, y + 9.0, 144.0, 114.0, 8.0, PANEL, EDGE, 0.75);
        let cells: Vec<(i32, bool)> = (0..6u32)
            .map(|i| {
                let pokemon = self.number(b"pkmn1", i);
                let allowed = self.global(b"optionSelection", i + 1).map_or(false, |v| v.is_truthy());
                let usable = match kind {
                    PARTY_CHOICE => pokemon > 0,
                    PARTY_ALLOWED => pokemon > 0 && allowed,
                    PARTY_EGGS => pokemon < 0,
                    _ => pokemon != 0,
                };
                (pokemon, usable)
            })
            .collect();
        let seen = |pokemon: i32| match kind {
            PARTY_CHOICE | PARTY_ALLOWED => pokemon > 0,
            PARTY_EGGS => pokemon < 0,
            _ => pokemon != 0,
        };
        let place = |i: usize| (x + 75.0 + 43.0 * (i % 3) as f64, y + 32.0 + 36.0 * (i / 3) as f64);
        for (i, &(pokemon, usable)) in cells.iter().enumerate() {
            let (cx, cy) = place(i);
            let selected = chosen == i as i32 + 1;
            let fill = match (selected, usable) {
                (true, true) => GOLD,
                (true, false) => mix(BAD, PANEL, 0.3),
                (false, true) => PANEL_SELECTED,
                (false, false) if seen(pokemon) => PANEL_DISABLED,
                _ => PANEL_EMPTY,
            };
            self.box_shape(cx - 17.0, cy - 15.0, 38.0, 30.0, 5.0, fill);
            if pokemon > 0 && seen(pokemon) {
                self.hp_bar(cx - 14.0, cy + 16.0, 32.0, self.number(b"PS_1", i as u32), self.number(b"MAX_PS_1", i as u32));
            }
        }
        // the pictures are bigger than their cells, so they go over all of them
        let marked = match self.global(b"mod_vs", 0) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s.as_ref()).into_owned(),
            _ => String::new(),
        };
        for (i, &(pokemon, _)) in cells.iter().enumerate() {
            if !seen(pokemon) {
                continue
            }
            let (cx, cy) = place(i);
            let picture = pokemon + if marked.contains(&format!("|{}|", pokemon)) { 1000 } else { 0 };
            let shape = if pokemon > 0 {
                -1
            } else {
                let inside = self.number(b"indexpkmn", i as u32);
                self.call_number(context, EGG_PICTURE, &[inside.into()])?
            };
            let icon = [picture.into(), cx.into(), cy.into(), 1.into(), shape.into(), 1.into()];
            self.call(context, POKEMON_ICON, &icon)?;
        }

        // the name of the chosen one, or the way out
        let current = usize::try_from(chosen - 1).ok().and_then(|i| cells.get(i).map(|c| (i, *c)));
        match current {
            Some((i, (pokemon, usable))) if seen(pokemon) => {
                self.panel(x + 56.0, y + 99.0, 128.0, 17.0, 5.0, PANEL_EMPTY, EDGE, 0.75);
                let colour = if usable { PICKED } else { DIM };
                if pokemon < 0 {
                    let egg = self.global_string(b"optionSelection", 1);
                    self.line(x + 120.0, y + 107.5, egg, 112.0, 0.9, colour, Halign::Middle);
                } else {
                    let name = self.call_string(context, NAME_IN_PARTY, &[1.into(), (i as i32).into()])?;
                    self.line(x + 120.0, y + 107.5, name, 68.0, 0.9, colour, Halign::Middle);
                    let level = self.to_game_text(&format!("Nv {}", self.number(b"indexnivel", i as u32)));
                    self.line(x + 180.0, y + 107.5, level, 26.0, 0.65, DIM, Halign::Right);
                }
            },
            _ => {
                let cancel = self.global_string(b"drawModalMenuText", 0);
                let out = chosen == 0;
                let (fill, edge) = if out { (PANEL_SELECTED, GOLD) } else { (PANEL_EMPTY, EDGE) };
                self.panel(x + 56.0, y + 99.0, 128.0, 17.0, 5.0, fill, edge, 0.75);
                let colour = if out { PICKED } else { DIM };
                self.line(x + 120.0, y + 107.5, cancel, 112.0, 0.9, colour, Halign::Middle);
            },
        }
        Ok(())
    }

    /// Name, type, class, power and energy of a move, in a space of `width` x 30.
    fn move_facts(
        &mut self,
        context: &Context,
        id: i32,
        labels: (u32, u32),
        x: f64,
        y: f64,
        width: f64,
    ) -> gml::Result<()> {
        let id: Value = id.into();
        let name = self.call_string(context, MOVE_NAME, &[id.clone()])?;
        self.line(x, y + 7.0, name, width - 46.0, 1.0, TEXT, Halign::Left);
        let kind = self.call_number(context, MOVE_TYPE, &[id.clone()])?;
        self.type_pill(context, kind, x, y + 17.0, 52.0, 12.0)?;
        let class = self.call_number(context, MOVE_CLASS, &[id.clone()])?;
        self.sprite_faded(CLASS_WIDE, class, x + 57.0, y + 17.0, 0.8, 1.0);
        for (label, script, at) in [(labels.0, MOVE_POWER, 7.0), (labels.1, MOVE_PP, 23.0)] {
            let label = self.global_string(b"optionSelection", label);
            let value = self.call_number(context, script, &[id.clone()])?;
            let value = self.to_game_text(&value.to_string());
            let text = self.with_value(context, label, Value::Str(value))?;
            self.line(x + width, y + at, text, 44.0, 0.75, DIM, Halign::Right);
        }
        Ok(())
    }

    /// Lines in the middle of a space of `height`.
    fn centred_lines(&mut self, text: &gml::String, x: f64, y: f64, width: f64, height: f64, colour: i32) {
        let lines = full_lines(text);
        let step = (height / lines.len().max(1) as f64).min(12.0);
        let top = y + (height - step * lines.len() as f64) / 2.0;
        for (i, line) in lines.into_iter().enumerate() {
            self.line(x, top + step * (i as f64 + 0.5), line, width, (step / 14.0).min(0.8), colour, Halign::Middle);
        }
    }

    /// Learn a move, or put it in the place of another one.
    fn move_question(&mut self, context: &Context, kind: i32, x: f64, y: f64, big: bool) -> gml::Result<()> {
        self.panel(x + 34.0, y + 8.0, 172.0, 119.0, 8.0, PANEL, EDGE, 0.75);
        if kind == LEARN {
            let id = self.number(b"drawModalParam", 0);
            self.move_facts(context, id, (1, 2), x + 44.0, y + 13.0, 152.0)?;
            self.box_shape(x + 40.0, y + 47.0, 160.0, 53.0, 5.0, PANEL_EMPTY);
            let text = self.global_string(b"drawModalMenuText", 0);
            self.centred_lines(&text, x + 120.0, y + 49.0, 150.0, 49.0, TEXT);
        } else {
            // the new one above, the one that is lost below
            for (option, top, colour) in [(1, 14.0, HP_GOOD), (2, 58.0, BAD)] {
                let id = self.number(b"optionSelection", option);
                self.box_shape(x + 40.0, y + top, 160.0, 40.0, 5.0, PANEL_EMPTY);
                self.box_shape(x + 43.0, y + top + 5.0, 2.5, 30.0, 1.25, colour);
                self.move_facts(context, id, (5, 6), x + 51.0, y + top + 5.0, 143.0)?;
            }
        }
        let chosen = self.chosen_option();
        let (yes, no) = (self.global_string(b"optionSelection", 3), self.global_string(b"optionSelection", 4));
        self.answer(x + 51.0, y + 105.0, 37.0, yes, chosen == 1);
        self.answer(x + 151.0, y + 105.0, 37.0, no, chosen == 0);
        if big && self.number(b"touch_control", 0) != 0 {
            let (view_x, view_y, ..) = self.view_corner();
            self.touch_button(30, view_x + 111.0, view_y + 259.0);
            self.touch_button(31, view_x + 465.0, view_y + 259.0);
        }
        Ok(())
    }

    /// The four moves with their keys, and the data of the one that is being looked at.
    fn forget_list(&mut self, context: &Context, x: f64, y: f64, big: bool) -> gml::Result<()> {
        let chosen = self.chosen_option();
        let (left, right) = (x - 38.0, x + 100.0);
        self.panel(left, y + 8.0, 134.0, 119.0, 8.0, PANEL, EDGE, 0.75);
        for i in 1..=4 {
            let id = self.number(b"optionSelection", i);
            let middle = y + 23.5 + 21.5 * f64::from(i - 1);
            let selected = chosen == i as i32;
            if selected {
                self.panel(left + 5.0, middle - 9.5, 124.0, 19.0, 5.0, PANEL_SELECTED, GOLD, 0.75);
            } else {
                self.box_shape(left + 5.0, middle - 9.5, 124.0, 19.0, 5.0, PANEL_EMPTY);
            }
            let key = self.key_label(context, format!("key_bt_Ataque{}", i).as_bytes())?;
            let key: Vec<u8> = key.as_ref().iter().copied().take(1).collect();
            self.panel(left + 9.0, middle - 6.0, 13.0, 12.0, 3.0, BUTTON, EDGE, 0.75);
            self.line(left + 15.5, middle, key.as_slice().into(), 10.0, 0.75, PICKED, Halign::Middle);
            let kind = self.call_number(context, MOVE_TYPE, &[id.into()])?;
            if kind > 0 {
                self.sprite(TYPE_ICONS, kind, left + 26.0, middle - 6.0);
            }
            let name = self.call_string(context, MOVE_NAME, &[id.into()])?;
            let colour = if selected { PICKED } else { TEXT };
            self.line(left + 42.0, middle, name, 68.0, 0.85, colour, Halign::Left);
            let class = self.call_number(context, MOVE_CLASS, &[id.into()])?;
            self.sprite(CLASS_ROUND, class, left + 113.0, middle - 6.0);
        }
        let cancel = self.global_string(b"optionSelection", 11);
        self.answer(left + 5.0, y + 105.0, 124.0, cancel, chosen == 0);

        // the new move is shown while the way out is chosen
        self.panel(right, y + 8.0, 178.0, 119.0, 8.0, PANEL, EDGE, 0.75);
        let shown = self.number(b"drawModalIni", 0).max(0) as u32;
        let id = self.number(b"optionSelection", shown);
        self.move_facts(context, id, (12, 13), right + 10.0, y + 13.0, 158.0)?;
        self.box_shape(right + 6.0, y + 47.0, 166.0, 55.0, 5.0, PANEL_EMPTY);
        let text = self.global_string(b"optionSelection", (6 + chosen).max(6) as u32);
        self.centred_lines(&text, right + 89.0, y + 49.0, 156.0, 51.0, TEXT);
        let (option, colour) = if chosen == 0 { (14, DIM) } else { (15, PICKED) };
        let text = self.global_string(b"optionSelection", option);
        self.line(right + 89.0, y + 114.0, text, 158.0, 0.85, colour, Halign::Middle);

        if self.number(b"touch_control", 0) != 0 {
            let (view_x, view_y, ..) = self.view_corner();
            let (ax, ay, bx, by) = if big { (52.0, 133.0, 220.0, 132.0) } else { (0.0, 0.0, 0.0, 0.0) };
            for (turn, dx, dy) in [(0, 43.0, 109.0), (90, 20.0, 131.0), (180, 42.0, 132.0), (270, 65.0, 132.0)] {
                self.touch_arrow(turn, view_x + dx + ax, view_y + dy + ay);
            }
            self.touch_button(30, view_x + 282.0 + bx, view_y + 127.0 + by);
            self.touch_button(31, view_x + 245.0 + bx, view_y + 127.0 + by);
        }
        Ok(())
    }

    /// The name of a new Pokémon: letters on the left, what is written on the right.
    fn nickname(&mut self, context: &Context, x: f64, y: f64, big: bool) -> gml::Result<()> {
        let chosen = self.chosen_option();
        let table = self.number(b"drawModalMayus", 0).clamp(1, 3);
        let left = x - 38.0;
        self.panel(left, y + 8.0, 114.0, 119.0, 8.0, PANEL, EDGE, 0.75);
        for (row, letters) in LETTERS[table as usize - 1].iter().enumerate() {
            for (column, letter) in letters.chars().enumerate() {
                let (cx, cy) = (left + 14.5 + 17.0 * column as f64, y + 18.5 + 12.5 * row as f64);
                let selected = chosen == (6 * row + column) as i32 + 1;
                if selected {
                    self.box_shape(cx - 7.5, cy - 6.0, 15.0, 12.0, 3.5, GOLD);
                }
                if letter != ' ' {
                    let letter = self.to_game_text(&letter.to_string());
                    let colour = if selected { mix(BACK, 0, 0.5) } else { TEXT };
                    if selected {
                        // dark letters don't need the shadow of the others
                        self.menu_string(cx, cy - 6.6, letter, FONT_SMALL, 0.9, colour, Halign::Middle);
                    } else {
                        self.line(cx, cy, letter, 14.0, 0.9, colour, Halign::Middle);
                    }
                }
            }
        }
        for (option, at, width) in [(43, 6.0, 24.0), (44, 32.0, 17.0), (45, 51.0, 17.0), (0, 70.0, 38.0)] {
            let selected = chosen == option;
            let (fill, edge) = if selected { (PANEL_SELECTED, GOLD) } else { (BUTTON, EDGE) };
            self.panel(left + at, y + 107.0, width, 14.0, 4.0, fill, edge, 0.75);
            let (cx, cy) = (left + at + width / 2.0, y + 114.0);
            match option {
                43 => self.sprite(if selected { CASE_KEY_CHOSEN } else { CASE_KEY }, table - 1, cx, cy),
                44 => self.sprite(BACK_KEY, i32::from(selected), cx, cy),
                45 => self.sprite(CLEAR_KEY, i32::from(selected), cx, cy),
                _ => {
                    let text = self.global_string(b"drawModalMenuText", 0);
                    let colour = if selected { PICKED } else { DIM };
                    self.line(cx, cy, text, width - 6.0, 0.75, colour, Halign::Middle);
                },
            }
        }

        // what is written, how long it is and the button to finish
        self.panel(x + 80.0, y + 8.0, 198.0, 119.0, 8.0, PANEL, EDGE, 0.75);
        self.box_shape(x + 86.0, y + 14.0, 186.0, 85.0, 5.0, PANEL_EMPTY);
        let shown = self.global_string(b"optionSelection", 1);
        if self.number(b"drawModalIni", 0) != 0 {
            let shown = self.call_string(context, LAST_LINES, &[Value::Str(shown), 6.into()])?;
            self.centred_lines(&shown, x + 179.0, y + 16.0, 176.0, 81.0, TEXT);
        } else {
            self.line(x + 179.0, y + 56.0, shown, 172.0, 1.6, TEXT, Halign::Middle);
        }
        let typed = self.global_string(b"optionSelection", 4);
        let length = self.to_game_length(&typed);
        let (least, most) = (self.number(b"optionSelection", 2), self.number(b"optionSelection", 3));
        let checked = self.global(b"optionSelection", 5).map_or(false, |v| v.is_truthy());
        let valid = length >= least
            && length <= most
            && (!checked || self.call(context, NAME_IS_VALID, &[Value::Str(typed), 0.into()])?.is_truthy());
        let ready = self.global_string(b"optionSelection", 6);
        self.answer(x + 86.0, y + 105.0, 85.0, ready, chosen == 46);
        let count = self.to_game_text(&format!("{}/{}", length, most));
        self.line(x + 270.0, y + 113.0, count, 50.0, 0.8, if valid { DIM } else { BAD }, Halign::Right);

        if self.number(b"touch_control", 0) != 0 {
            let (view_x, view_y, ..) = self.view_corner();
            let (ax, ay, bx, by) = if big {
                (x - 115.0, y + 36.0, x + 54.0, y + 32.0)
            } else {
                (view_x, y, view_x, y)
            };
            for (turn, dx, dy) in [(0, 43.0, 109.0), (90, 20.0, 131.0), (180, 42.0, 132.0), (270, 65.0, 132.0)] {
                self.touch_arrow(turn, ax + dx, ay + dy);
            }
            self.touch_button(30, bx + 282.0, by + 127.0);
            self.touch_button(31, bx + 245.0, by + 127.0);
            self.touch_button(2, view_x + 20.0, view_y + 20.0);
        }
        Ok(())
    }

    /// How many letters a text of the game has.
    fn to_game_length(&self, text: &gml::String) -> i32 {
        self.decode_str(text.as_ref()).chars().count() as i32
    }
}
