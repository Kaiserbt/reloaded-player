//! The screens with tabs and rows (options, keys and missions) and those of the start of the game (title,
//! saved games and its options). The pictures of the title are the game's, and so is what the mouse looks for.

use super::*;

const OPTIONS: usize = 9577;
const KEYS: usize = 9589;
const MISSIONS: usize = 9597;
const TITLE: usize = 9301;
const LOADER: usize = 9307;
const SLOT: usize = 9314;
const START_OPTIONS: usize = 9327;
pub(super) const SCRIPTS: [(usize, u64); 7] = [
    (OPTIONS, 0x6129bff67803f8f5),
    (KEYS, 0xff2eb82c64897ca),
    (MISSIONS, 0x7424bfb7a7a3b9b6),
    (TITLE, 0x60647730d812a2dc),
    (LOADER, 0x54b37f4d3c0ffce4),
    (SLOT, 0xcc329dec03f9432c),
    (START_OPTIONS, 0xe391a49469504629),
];

/// Scripts of the game.
const PRIOR_MODAL: usize = 6010;
const MODAL: usize = 5989;
const MY_NAME: usize = 6975;
const MY_FACE: usize = 6387;
const FACE: usize = 5920;
const FACE_AT: usize = 5921;
const WITH_VALUES: usize = 7302;
const VERSION_NAME: usize = 7457;
const IS_VERSION: usize = 7456;

const LOADER_CONTROL: i32 = 121;

const MISSION_STATES: i32 = 2507;
const GOAL_STATES: i32 = 2510;

/// How many options there are in each tab.
const OPTIONS_IN_TAB: [i32; 5] = [16, 19, 7, 13, 7];

/// Rows of the lists that have no mouse: where the first one is and how much each one takes.
const FIRST_ROW: f64 = 41.0;
const ROW: f64 = 20.5;

impl Game {
    pub(super) fn screen(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let expected = SCRIPTS.iter().find(|s| s.0 == script).map(|s| s.1);
        if self.assets.scripts.get_asset(script as i32).map(|s| hash(s.source.as_ref())) != expected {
            return Ok(false)
        }
        let this = context.this;
        {
            let context = &*context;
            self.keeping_style(|game| match script {
                OPTIONS => game.options(context),
                KEYS => game.keys(context),
                MISSIONS => {
                    game.missions(this);
                    Ok(())
                },
                TITLE => {
                    game.title_buttons(this);
                    Ok(())
                },
                LOADER => {
                    game.loader(this);
                    Ok(())
                },
                SLOT => game.saved_game(context),
                _ => {
                    game.start_options(this);
                    Ok(())
                },
            })?;
        }
        if matches!(script, TITLE | LOADER | START_OPTIONS) && !self.windows_over(context)? && script == LOADER {
            let shown = self.value(this, b"show_version") != 0
                || self.call(context, IS_VERSION, &[2.into()])?.is_truthy();
            if shown && self.value(this, b"SEL") > 0 {
                let version = self.own_text(this, b"text_version");
                self.keeping_style(|game| {
                    game.line(310.0, 159.0, version, 95.0, 0.8, DIM, Halign::Right);
                    Ok(())
                })?;
            }
        }
        Ok(true)
    }

    /// These screens draw the windows that are over them.
    fn windows_over(&mut self, context: &mut Context) -> gml::Result<bool> {
        let script = if self.number(b"drawPriorModalSystem", 0) != -1 {
            PRIOR_MODAL
        } else if self.number(b"drawModalSystem", 0) != -1 {
            MODAL
        } else {
            return Ok(false)
        };
        if !self.modern_menu(script, context)? {
            self.call(context, script, &[])?;
        }
        Ok(true)
    }

    fn list_text(&self, this: usize, name: &[u8], index: i32) -> gml::String {
        match self.field(this, name, index.max(0) as u32) {
            Some(Value::Str(s)) => s,
            _ => "".into(),
        }
    }

    fn one_line(text: &gml::String) -> gml::String {
        let bytes: Vec<u8> = text.as_ref().iter().map(|b| if *b == b'#' { b' ' } else { *b }).collect();
        bytes.as_slice().into()
    }

    /// The name of the screen, and what the keys do.
    fn screen_head(&mut self, this: usize) {
        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
        let title = self.own_text(this, b"txt_bar1");
        let help = self.own_text(this, b"txt_bar2");
        let title = Self::one_line(&title);
        self.line(10.0, 11.0, title.clone(), 130.0, 1.0, GOLD, Halign::Left);
        let taken = f64::from(self.text_width(title, FONT_SMALL)).min(130.0);
        self.line(310.0, 11.0, Self::one_line(&help), 288.0 - taken, 0.8, DIM, Halign::Right);
    }

    /// `active` is the tab that is open; `here` is whether the keys move between them.
    fn tabs(&mut self, labels: Vec<gml::String>, x: f64, y: f64, w: f64, active: i32, here: bool) {
        let step = w / labels.len() as f64;
        for (i, label) in labels.into_iter().enumerate() {
            let left = x + step * i as f64;
            let open = active == i as i32;
            let (fill, edge, colour) = match (open, here) {
                (true, true) => (PANEL_SELECTED, GOLD, PICKED),
                (true, false) => (PANEL_SELECTED, mix(GOLD, PANEL_SELECTED, 0.6), TEXT),
                _ => (BUTTON, EDGE, DIM),
            };
            self.panel(left + 1.0, y, step - 2.0, 15.0, 5.0, fill, edge, 0.75);
            self.line(left + step / 2.0, y + 7.5, Self::one_line(&label), step - 12.0, 0.85, colour, Halign::Middle);
        }
    }

    fn option_row(&mut self, row: i32, name: gml::String, value: gml::String, chosen: bool) {
        if name.as_ref().is_empty() && value.as_ref().is_empty() {
            return
        }
        let top = FIRST_ROW + ROW * f64::from(row);
        if chosen {
            self.panel(6.0, top, 308.0, 18.5, 5.0, PANEL_SELECTED, GOLD, 0.75);
        } else {
            self.panel(6.0, top, 308.0, 18.5, 5.0, PANEL, EDGE, 0.5);
        }
        let middle = top + 9.25;
        let value = Self::one_line(&value);
        let taken = (0.9 * f64::from(self.text_width(value.clone(), FONT_SMALL))).min(130.0);
        let (first, second) = if chosen { (PICKED, PICKED) } else { (TEXT, DIM) };
        self.line(15.0, middle, Self::one_line(&name), 280.0 - taken, 0.95, first, Halign::Left);
        self.line(305.0, middle, value, 130.0, 0.9, second, Halign::Right);
    }

    /// Where the list is: small, in a corner, and a mark at the side when not everything is seen.
    fn list_place(&mut self, selected: i32, first: i32, total: i32, rows: i32, here: bool) {
        if total <= 0 {
            return
        }
        if here {
            let place = self.to_game_text(&format!("{}/{}", selected + 1, total));
            self.line(313.0, 171.5, place, 40.0, 0.7, DIM, Halign::Right);
        }
        if total > rows {
            let full = ROW * f64::from(rows) - 2.0;
            let height = full * f64::from(rows) / f64::from(total);
            let at = FIRST_ROW + (full - height) * f64::from(first) / f64::from((total - rows).max(1));
            self.box_shape(316.5, FIRST_ROW, 2.0, full, 1.0, PANEL);
            self.box_shape(316.5, at.min(FIRST_ROW + full - height), 2.0, height, 1.0, GOLD);
        }
    }

    fn options(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let view = self.value(this, b"VIEW");
        let list = self.value(this, b"ABAJO") != 0;
        let (selected, first) = (self.value(this, b"SEL"), self.value(this, b"AVANCE"));
        self.screen_head(this);
        let labels = (1..=5).map(|i| self.own_text(this, format!("txt_menu{}", i).as_bytes())).collect();
        self.tabs(labels, 5.0, 22.0, 310.0, view, !list);
        for row in 0..6 {
            let name = self.list_text(this, format!("str{}", row).as_bytes(), 0);
            let value = self.list_text(this, format!("val{}", row).as_bytes(), 0);
            self.option_row(row, name, value, list && row == selected - first);
        }
        let total = OPTIONS_IN_TAB.get(view.max(0) as usize).copied().unwrap_or(0);
        self.list_place(selected, first, total, 6, list);
        if view != 2 {
            return Ok(())
        }
        let colours: [&[u8]; 4] = [b"colordialogo", b"colorpersonaje", b"colorVS", b"colorTxtVS"];
        for (i, name) in colours.into_iter().enumerate() {
            let row = i as i32 + 2 - first;
            if (0..6).contains(&row) {
                let colour = self.number(name, 0);
                self.panel(262.0, FIRST_ROW + ROW * f64::from(row) + 4.0, 44.0, 10.5, 3.5, colour, DIM, 0.75);
            }
        }
        // an example of how people will talk
        if (1..=3).contains(&selected) {
            let text = self.own_text(this, b"txt_example");
            let face = self.call(context, MY_FACE, &[])?;
            let top = if selected == 3 { 138.0 } else { 98.0 };
            if selected != 2 {
                self.panel(2.0, top, 42.0, 40.0, 7.0, PANEL, EDGE, 0.75);
            }
            if selected != 3 {
                self.said(0.0, 0.0, &text);
            }
            if selected == 1 {
                self.box_shape(2.75, 131.0, 40.5, 8.0, 0.0, PANEL);
                self.call(context, FACE, &[face])?;
            } else if selected == 3 {
                self.call(context, FACE_AT, &[face, 39.into(), 140.into(), true.into()])?;
            }
            if selected != 2 {
                self.draw_valign = Valign::Top;
                let name = self.call_string(context, MY_NAME, &[])?;
                let width = (f64::from(self.text_width(name.clone(), FONT_SMALL)) * 0.85 + 18.0).clamp(60.0, 200.0);
                self.panel(48.0, top + 17.0, width, 16.0, 5.0, BUTTON, EDGE, 0.75);
                self.line(48.0 + width / 2.0, top + 25.0, name, width - 12.0, 0.85, PICKED, Halign::Middle);
            }
        }
        Ok(())
    }

    fn keys(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        if self.value(this, b"ESPERANDO_TECLA") != 0 {
            let text = self.own_text(this, b"txt_asignarTecla");
            let action = self.own_text(this, b"ACCION_TECLA");
            let key = self.own_text(this, b"NAME_TECLA_ACTUAL");
            let text = self.call_string(context, WITH_VALUES, &[text.into(), action.into(), key.into()])?;
            self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
            self.panel(40.0, 45.0, 240.0, 90.0, 8.0, PANEL, GOLD, 0.75);
            self.middle_lines(&text, 160.0, 90.0, 220.0, 74.0, TEXT);
            return Ok(())
        }
        let view = self.value(this, b"VIEW");
        let list = self.value(this, b"ABAJO") != 0;
        let (selected, first) = (self.value(this, b"SEL"), self.value(this, b"AVANCE"));
        self.screen_head(this);
        let labels = (0..5).map(|i| self.list_text(this, b"txt_menu", i)).collect();
        self.tabs(labels, 5.0, 22.0, 310.0, self.value(this, b"REL_VIEW"), !list);
        for row in 0..6 {
            let (name, value) = (self.list_text(this, b"str", row), self.list_text(this, b"val", row));
            self.option_row(row, name, value, list && row == selected - first);
        }
        let last = self.field(this, b"MENU_MAX_SEL", view.max(0) as u32).map_or(0, |v| v.round());
        self.list_place(selected, first, last + 1, 6, list);
        Ok(())
    }

    /// Lines around a middle, closer to each other if they are many.
    pub(super) fn middle_lines(&mut self, text: &gml::String, x: f64, y: f64, width: f64, height: f64, colour: i32) {
        let lines = messages::split_lines(text);
        let count = lines.len() as f64;
        let step = (height / count).min(14.0);
        for (i, line) in lines.into_iter().enumerate() {
            let at = y + step * (i as f64 - (count - 1.0) / 2.0);
            self.line(x, at, line, width, (step / 14.0).min(0.95), colour, Halign::Middle);
        }
    }

    fn missions(&mut self, this: usize) {
        let view = self.value(this, b"VIEW");
        let (selected, first) = (self.value(this, b"SEL"), self.value(this, b"AVANCE"));
        self.screen_head(this);
        let mut all: Vec<u8> = self.list_text(this, b"txt_menu", 0).as_ref().to_vec();
        let total = self.value(this, b"NumQuest") + 1;
        all.extend_from_slice(format!(" ({})", total).as_bytes());
        let labels = vec![all.as_slice().into(), self.list_text(this, b"txt_menu", 1)];
        self.tabs(labels, 5.0, 22.0, 310.0, view, true);
        if view == 0 {
            if self.value(this, b"SIN_MISIONES") != 0 {
                self.panel(6.0, 41.0, 308.0, 124.0, 7.0, PANEL, EDGE, 0.5);
                let text = self.own_text(this, b"txt_sin_misiones");
                self.middle_lines(&text, 160.0, 103.0, 280.0, 100.0, DIM);
                return
            }
            for row in 0..6 {
                let state = self.field(this, b"val", row as u32).map_or(-1, |v| v.round());
                let name = self.list_text(this, b"str", row);
                self.mission_row(MISSION_STATES, row, state, name, row == selected - first);
            }
            self.list_place(selected, first, total, 6, true);
        } else if view == 1 {
            let row = (selected - first).max(0);
            let state = self.field(this, b"val", row as u32).map_or(0, |v| v.round());
            let name = self.list_text(this, b"str", row);
            self.mission_row(MISSION_STATES, 0, state, name, false);
            let part = self.value(this, b"SUBVIEW");
            let labels = (1..=4).map(|i| self.own_text(this, format!("txt_submenu{}", i).as_bytes())).collect();
            self.tabs(labels, 5.0, 62.5, 310.0, part, true);
            let nothing: Option<&[u8]> = match part {
                1 if self.value(this, b"SIN_OBJETIVOS") != 0 => Some(b"txt_sin_objetivos"),
                2 if self.value(this, b"SIN_RESTRICCIONES") != 0 => Some(b"txt_sin_restricciones"),
                3 if self.value(this, b"st") != 1 => Some(b"txt_sin_resolucion"),
                _ => None,
            };
            let text = match (nothing, part) {
                (Some(name), _) => Some((name, DIM)),
                (None, 0) => Some((b"quest_detalle" as &[u8], TEXT)),
                (None, 3) => Some((b"quest_resolucion" as &[u8], TEXT)),
                _ => None,
            };
            if let Some((name, colour)) = text {
                self.panel(6.0, 81.0, 308.0, 84.0, 7.0, PANEL, EDGE, 0.5);
                let text = self.own_text(this, name);
                self.middle_lines(&text, 160.0, 123.0, 292.0, 76.0, colour);
                if nothing.is_some() && part != 3 {
                    return
                }
            } else {
                let (chosen, before) = (self.value(this, b"SUBSEL"), self.value(this, b"SUBAVANCE"));
                for row in 0..4 {
                    let state = self.field(this, b"valobj", row as u32).map_or(-1, |v| v.round());
                    let name = self.list_text(this, b"strobj", row);
                    self.mission_row(GOAL_STATES, row + 2, state, name, row == chosen - before);
                }
            }
        }
        // the guide of the mod
        if self.global(b"mg_ok", 0).map_or(false, |v| v.is_truthy()) {
            let quest = self.field(this, b"QUEST", selected.max(0) as u32).map(|v| v.round());
            let followed = self.global(b"mg_qsel", 0).map(|v| v.round());
            let text = if followed.is_some() && followed == quest {
                "Se seguirá al salir del diario"
            } else {
                "S: seguir esta misión con la guía"
            };
            let text = self.to_game_text(text);
            self.line(10.0, 171.5, text, 240.0, 0.75, GOLD, Halign::Left);
        }
    }

    fn mission_row(&mut self, states: i32, row: i32, state: i32, name: gml::String, chosen: bool) {
        if state < 0 {
            return
        }
        let top = FIRST_ROW + ROW * f64::from(row);
        let (fill, edge, thick) = if chosen { (PANEL_SELECTED, GOLD, 0.75) } else { (PANEL, EDGE, 0.5) };
        self.panel(6.0, top, 308.0, 18.5, 5.0, fill, edge, thick);
        let middle = top + 9.25;
        self.sprite(states, state, 18.0, middle.round());
        let colour = if chosen { PICKED } else { TEXT };
        self.line(30.0, middle, Self::one_line(&name), 276.0, 0.95, colour, Halign::Left);
    }

    /// A button of the first screens.
    fn start_button(&mut self, y: f64, h: f64, text: gml::String, chosen: bool) {
        let (fill, edge, colour) = if chosen { (PANEL_SELECTED, GOLD, PICKED) } else { (PANEL, EDGE, TEXT) };
        self.box_alpha(110.0, y, 100.0, h, 6.0, edge, 0.95);
        self.box_alpha(110.75, y + 0.75, 98.5, h - 1.5, 5.25, fill, 0.95);
        self.line(160.0, y + 8.0, text, 86.0, 0.95, colour, Halign::Middle);
    }

    fn title_buttons(&mut self, this: usize) {
        let chosen = self.value(this, b"SEL");
        for i in 0..5 {
            let text = self.own_text(this, format!("text_op{}", i + 1).as_bytes());
            // the multiplayer leaves some without text
            if !text.as_ref().is_empty() {
                self.start_button(73.5 + 18.0 * f64::from(i), 16.0, text, chosen == i);
            }
        }
    }

    fn start_title(&mut self, text: gml::String) {
        let width = (f64::from(self.text_width(text.clone(), FONT_SMALL)) + 28.0).min(220.0);
        self.panel(160.0 - width / 2.0, 9.0, width, 18.0, 6.0, PANEL, EDGE, 0.75);
        self.line(160.0, 18.0, text, width - 16.0, 1.0, GOLD, Halign::Middle);
    }

    fn loader(&mut self, this: usize) {
        let text = self.own_text(this, b"text_op1");
        self.start_title(text);
        let text = self.own_text(this, b"text_op2");
        self.start_button(144.0, 16.0, text, self.value(this, b"SEL") == 0);
    }

    fn start_options(&mut self, this: usize) {
        let text = self.own_text(this, b"text_op1");
        self.start_title(text);
        let chosen = self.value(this, b"SEL");
        for (i, (y, h)) in [(36.5, 16.0), (54.5, 16.0), (72.5, 39.0), (114.5, 16.0), (132.5, 16.0)].into_iter().enumerate() {
            let text = self.own_text(this, format!("text_op{}", i + 2).as_bytes());
            self.start_button(y, h, text, chosen == i as i32);
        }
        // the flag of the language
        let flag = self.value(this, b"IMAGE_FLAG");
        if let Some(asset) = self.assets.sprites.get_asset(flag) {
            let (w, h) = (f64::from(asset.width), f64::from(asset.height));
            self.box_shape(145.5, 89.5, w + 3.0, h + 3.0, 2.0, if chosen == 2 { GOLD } else { EDGE });
            self.sprite(flag, 0, 147.0, 91.0);
            if chosen == 2 {
                let y = 91.0 + h / 2.0;
                self.triangle([(134.0, y), (138.5, y - 4.0), (138.5, y + 4.0)], GOLD);
                self.triangle([(160.0 + 26.0, y), (181.5, y - 4.0), (181.5, y + 4.0)], GOLD);
            }
        }
    }

    /// One of the saved games. The box is as big as the game's picture, that is what the mouse touches.
    fn saved_game(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let chosen = match self.all_of(LOADER_CONTROL).first() {
            Some(&control) => {
                let chosen = self.value(control, b"SEL") == self.value(this, b"num");
                if chosen {
                    // the version it was saved with, for the corner of the screen
                    let version = self.own(context, "text_version", 0);
                    let version = self.call(context, VERSION_NAME, &[version])?;
                    self.set_value(control, b"text_version", version);
                }
                chosen
            },
            None => false,
        };
        let (x, y) = self.place(this);
        let instance = self.room.instance_list.get(this);
        // the game leaves them at 0.8, and the gold of the edge would be seen through the box
        let alpha = (f64::from(instance.image_alpha.get()) + 0.2).clamp(0.0, 1.0);
        let sprite = instance.sprite_index.get();
        let (left, top, w, h) = match self.assets.sprites.get_asset(sprite) {
            Some(s) => {
                (x - f64::from(s.origin_x), y - f64::from(s.origin_y), f64::from(s.width), f64::from(s.height))
            },
            None => (x - 48.0, y - 48.0, 96.0, 96.0),
        };
        let (fill, edge) = if chosen { (PANEL_SELECTED, GOLD) } else { (PANEL, EDGE) };
        self.box_alpha(left, top, w, h, 7.0, edge, 0.95 * alpha);
        self.box_alpha(left + 1.0, top + 1.0, w - 2.0, h - 2.0, 6.0, fill, 0.95 * alpha);
        let seen = if chosen { 1.0 } else { 0.75 } * alpha;
        let width = w - 12.0;

        let slot = self.own_text(this, b"text_slot");
        self.faded_line(x, y - 34.0, slot, 34.0, 0.75, if chosen { GOLD } else { DIM }, seen, Halign::Middle);
        let hero = self.value(this, b"sprite_prota");
        self.sprite_faded(hero, 1, x - 28.0, y - 32.0, 1.0, seen);
        let pokemon = self.value(this, b"pkmn_actual");
        if pokemon != 0 {
            let at = [pokemon.into(), (x + 31.0).into(), (y - 32.0).into(), (-1).into(), 0.into(), seen.into()];
            self.call(context, POKEMON_ICON, &at)?;
        }
        let name = Self::one_line(&self.own_text(this, b"text_name_value"));
        self.faded_line(x, y - 13.0, name, width, 1.0, TEXT, seen, Halign::Middle);
        for (at, label, value) in [
            (0.5, b"text_vistos" as &[u8], b"text_vistos_value" as &[u8]),
            (11.5, b"text_capturados", b"text_capturados_value"),
        ] {
            let label = self.own_text(this, label);
            let value = self.own_text(this, value);
            self.faded_line(left + 8.0, y + at, label, w - 44.0, 0.8, DIM, seen, Halign::Left);
            self.faded_line(left + w - 8.0, y + at, value, 28.0, 0.85, TEXT, seen, Halign::Right);
        }
        let label = self.own_text(this, b"text_lugar");
        self.faded_line(x, y + 26.0, label, width, 0.7, DIM, seen, Halign::Middle);
        let value = Self::one_line(&self.own_text(this, b"text_lugar_value"));
        self.faded_line(x, y + 37.0, value, width, 0.85, PICKED, seen, Halign::Middle);
        Ok(())
    }
}
