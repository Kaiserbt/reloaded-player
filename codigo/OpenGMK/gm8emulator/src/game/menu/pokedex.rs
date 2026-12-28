//! The Pokédex, drawn again: the list, the page of each Pokémon, the filters and the Pokémon of a place.
//! What the mouse looks for stays where it was, and what the game's drawing also calculates (some of its
//! keys use it) is still calculated here. The map, the evolutions and the small icons are the game's.

use super::*;

const LIST: usize = 9371;
const DETAIL: usize = 9383;
const DETAIL_ARROWS: usize = 9384;
const DETAIL_BACK: usize = 9386;
const DETAIL_TABS: usize = 9387;
const FILTERS: usize = 9399;
const PLACES: usize = 9407;
/// The drawing of each screen. They are replaced together: a mod that changes one keeps the look of all.
pub(super) const SCRIPTS: [(usize, u64); 7] = [
    (LIST, 0x2f9489ed5fea38a8),
    (DETAIL, 0x2aba47e469807e27),
    (DETAIL_ARROWS, 0xb0cf3448e89362fa),
    (DETAIL_BACK, 0xad9fb1a5b2434559),
    (DETAIL_TABS, 0x50f72e526c3f271e),
    (FILTERS, 0xe8a68e059f004951),
    (PLACES, 0x567ecf39a99e75a3),
];

/// Scripts of the game.
const SEEN: usize = 6968;
const CAUGHT: usize = 6967;
const FIRST_SEEN: usize = 6193;
const NAME: usize = 6662;
const FORM_NAME: usize = 6654;
const SPECIES: usize = 6695;
const FORMS: usize = 6728;
const NATIONAL_ORDER: usize = 6273;
const DEX_ORDER: usize = 6271;
const IS_FAKEMON: usize = 5100;
const KEY_NAME: usize = 9488;
const MENU_TEXT: usize = 10109;
const WITH_VALUE: usize = 7301;
const WITH_VALUES: usize = 7302;
const MOVE_NAME: usize = 6648;
const MOVE_TYPE: usize = 7070;
const MOVE_CLASS: usize = 7072;
const MOVE_POWER: usize = 7063;
const MOVE_PP: usize = 7067;
const ITEM_NAME: usize = 6661;
const ITEM_COLOUR: usize = 5359;
const ITEM_PICTURE: usize = 5966;
const ABILITY_NAME: usize = 7142;
const ABILITY_COLOUR: usize = 7145;
const EGG_GROUP: usize = 6655;
const EGG_GROUP_COLOUR: usize = 6352;
const PICTURE_PART: usize = 5919;
const PLACE_NAME: usize = 6658;

/// Objects of the game.
const DETAIL_CONTROL: i32 = 79;
const STORED_SEARCH: i32 = 1698;

const FONT_DEX: i32 = 4;
const BALL: i32 = 63;
const CLASSES: i32 = 75;
const UNSEEN: i32 = 778;
const SEXES: i32 = 835;
const SHINY: i32 = 1451;
const NOT_SHINY: i32 = 2501;
const TYPE_ICONS: i32 = 2482;
const DAY_NIGHT: i32 = 2817;

const RED: i32 = rgb(236, 92, 92);
const GREEN: i32 = rgb(96, 224, 112);
const BLUE: i32 = rgb(92, 164, 255);
const ORANGE: i32 = rgb(255, 146, 60);
const YELLOW: i32 = rgb(250, 222, 80);
const VIOLET: i32 = rgb(176, 124, 240);

impl Game {
    pub(super) fn pokedex(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let unchanged = SCRIPTS.iter().all(|&(id, expected)| {
            self.assets.scripts.get_asset(id as i32).map_or(false, |s| hash(s.source.as_ref()) == expected)
        });
        if !unchanged {
            return Ok(false)
        }
        let control = self.all_of(DETAIL_CONTROL).first().copied();
        let view = control.map_or(0, |c| self.value(c, b"VIEW"));
        // the map has its own pictures and marks: only what is over it changes
        if view == 1 && script == DETAIL_BACK {
            return Ok(false)
        }
        if script == PLACES && self.value(context.this, b"NumTotal") == 0 {
            return Ok(true)
        }
        let saved = (self.draw_font_id, self.draw_halign, self.draw_alpha);
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let result = match script {
            LIST => self.dex_list(context),
            DETAIL => self.dex_detail(context, view),
            DETAIL_ARROWS => {
                let over = self.value(context.this, b"MENU_SEL");
                self.dex_arrow(314.5, 33.0, -1.0, over == 8);
                self.dex_arrow(314.5, 170.0, 1.0, over == 9);
                Ok(())
            },
            DETAIL_BACK => {
                self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
                Ok(())
            },
            DETAIL_TABS => {
                if let Some(control) = control {
                    self.dex_tabs(context.this, control, view);
                }
                Ok(())
            },
            FILTERS => self.dex_filters(context),
            _ => self.dex_places(context),
        };
        (self.draw_font_id, self.draw_halign, self.draw_alpha) = saved;
        result.map(|()| true)
    }

    pub(super) fn set_value(&self, instance: usize, name: &[u8], value: Value) {
        let Some(id) = self.compiler.find_field_id(name) else { return };
        let mut fields = self.room.instance_list.get(instance).fields.borrow_mut();
        match fields.get_mut(&id) {
            Some(field) => field.set(0, value),
            None => {
                fields.insert(id, crate::instance::Field::new(0, value));
            },
        }
    }

    pub(super) fn own_text(&self, instance: usize, name: &[u8]) -> gml::String {
        match self.field(instance, name, 0) {
            Some(Value::Str(s)) => s,
            Some(v) => v.repr(),
            None => gml::String::from(""),
        }
    }

    /// The words that the game writes in capitals, in small letters. Keys, initials and numbers stay.
    pub(super) fn softer(&self, text: gml::String) -> gml::String {
        let decoded = self.decode_str(text.as_ref()).into_owned();
        let capitals = !decoded.chars().any(char::is_lowercase);
        let mut words = Vec::new();
        for (i, word) in decoded.split(' ').enumerate() {
            let letters = word.chars().filter(|c| c.is_alphabetic()).count();
            let plain = letters > 2 && !word.chars().any(|c| c.is_lowercase() || c.is_ascii_digit());
            if !plain {
                words.push(word.to_string());
            } else if capitals && i == 0 {
                let mut chars = word.chars();
                words.push(chars.next().into_iter().chain(chars.flat_map(char::to_lowercase)).collect());
            } else {
                words.push(word.to_lowercase());
            }
        }
        self.to_game_text(&words.join(" "))
    }

    pub(super) fn to_game_text(&self, text: &str) -> gml::String {
        match self.encode_str_maybe(text) {
            Some(s) => s.as_ref().into(),
            None => text.into(),
        }
    }

    pub(super) fn yes(&mut self, context: &Context, script: usize, pokemon: i32) -> gml::Result<bool> {
        Ok(self.call(context, script, &[pokemon.into()])?.is_truthy())
    }

    pub(super) fn call_number(&mut self, context: &Context, script: usize, args: &[Value]) -> gml::Result<i32> {
        Ok(self.call(context, script, args)?.round())
    }

    pub(super) fn key_label(&mut self, context: &Context, key: &[u8]) -> gml::Result<gml::String> {
        let mut iter = self.room.instance_list.iter_by_identity(CONTROL);
        let Some(control) = iter.next(&self.room.instance_list) else { return Ok(gml::String::from("")) };
        let code = self.value(control, key);
        self.call_string(context, KEY_NAME, &[code.into()])
    }

    /// One line with its middle at `y`, made smaller if it is wider than `width`.
    pub(super) fn line(&mut self, x: f64, y: f64, text: gml::String, width: f64, size: f64, colour: i32, align: Halign) {
        let full = f64::from(self.text_width(text.clone(), FONT_SMALL)).max(1.0);
        let size = (width / full).min(size);
        self.menu_string(x, y - 7.3 * size, text, FONT_SMALL, size, colour, align);
    }

    pub(super) fn triangle(&mut self, points: [(f64, f64); 3], colour: i32) {
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        for (x, y) in points {
            self.renderer.vertex_2d(x, y, 0.0, 0.0, colour, 1.0);
        }
        self.renderer.draw_primitive_2d();
    }

    /// An arrow that points up (-1) or down (1).
    fn dex_arrow(&mut self, x: f64, y: f64, way: f64, over: bool) {
        let colour = if over { GOLD } else { DIM };
        self.triangle([(x, y + 2.5 * way), (x - 4.5, y - 2.5 * way), (x + 4.5, y - 2.5 * way)], colour);
    }

    pub(super) fn type_pill(&mut self, context: &Context, kind: i32, x: f64, y: f64, w: f64, h: f64) -> gml::Result<()> {
        if kind <= 0 {
            return Ok(())
        }
        let colour = self.call_number(context, TYPE_COLOUR, &[kind.into()])?;
        let label = self.call_string(context, TYPE_NAME, &[kind.into()])?;
        self.box_shape(x, y, w, h, (h / 2.0).min(5.0), mix(colour, 0, 0.15));
        self.line(x + w / 2.0, y + h / 2.0, label, w - 6.0, 0.8, TEXT, Halign::Middle);
        Ok(())
    }

    /// Small marks, one for each page or form.
    fn dots(&mut self, x: f64, y: f64, count: i32, current: i32) {
        for i in 1..=count.min(60) {
            let colour = if i == current { GOLD } else { mix(DIM, BACK, 0.45) };
            self.box_shape(x + 4.0 * f64::from(i - 1), y, 3.0, 2.0, 0.75, colour);
        }
    }

    /// The marks of the forms in a space of `width`, or their number if there are too many.
    fn form_marks(&mut self, x: f64, y: f64, width: f64, count: i32, current: i32) {
        if count <= 1 {
            return
        }
        let taken = 4.0 * f64::from(count) - 1.0;
        if taken <= width {
            self.dots(x + (width - taken) / 2.0, y - 1.0, count, current);
        } else {
            let text = self.to_game_text(&format!("{}/{}", current, count));
            self.line(x + width / 2.0, y, text, width, 0.65, DIM, Halign::Middle);
        }
    }

    fn dex_list(&mut self, context: &mut Context) -> gml::Result<()> {
        let this = context.this;
        let current = self.number(b"pkdexAC", 0);
        let last = self.value(this, b"last");
        let over = self.value(this, b"MENU_SEL");
        let order = self.number(b"dex_orden", 0);
        let searching = self.number(b"dex_busca", 0) != 0;
        let entry = self.number(b"LISTADEX", current.max(0) as u32);
        let filtered = !self.all_of(STORED_SEARCH).is_empty();
        let page = self.value(this, b"pag_info");
        let pokemon = if filtered {
            entry
        } else {
            self.call_number(context, FORMS, &[entry.into(), page.into()])?
        };
        let caught = self.yes(context, CAUGHT, pokemon)?;
        // the game reads these when the picture changes
        self.set_value(this, b"PK", pokemon.into());
        self.set_value(this, b"CAPTURADO", i32::from(caught).into());

        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);

        // totals and buttons
        self.text(31.0, 7.0, "Pokédex", FONT_SMALL, 1.0, TEXT, Halign::Middle);
        let totals = [(32.0, b"txt_avistado" as &[u8], b"avistados" as &[u8]), (64.0, b"txt_capturados", b"capturados")];
        for (y, label, total) in totals {
            self.panel(3.0, y, 56.0, 27.0, 5.0, PANEL, EDGE, 0.5);
            let label = self.own_text(this, label);
            let label = self.softer(label);
            self.line(31.0, y + 7.5, label, 48.0, 0.7, DIM, Halign::Middle);
            let total = self.number(total, 0);
            self.text(31.0, y + 11.5, &total.to_string(), FONT_SMALL, 0.95, TEXT, Halign::Middle);
        }
        let buttons: [(&[u8], &[u8]); 4] = [
            (b"txt_ver", b"key_pkdex_accion"),
            (b"txt_orden", b"key_pkdex_orden"),
            (b"txt_buscar", b"key_pkdex_filtrar"),
            (b"txt_salir", b"key_pkdex_cancel"),
        ];
        for (i, (label, key)) in buttons.into_iter().enumerate() {
            let y = 115.0 + 16.0 * i as f64;
            let chosen = over == i as i32;
            let (fill, edge) = if chosen { (PANEL_SELECTED, GOLD) } else { (BUTTON, EDGE) };
            self.panel(3.0, y, 56.0, 14.0, 5.0, fill, edge, 0.75);
            let label = self.own_text(this, label);
            let label = self.softer(label);
            self.line(8.0, y + 7.0, label, 30.0, 0.8, if chosen { PICKED } else { TEXT }, Halign::Left);
            let key = self.key_label(context, key)?;
            self.line(55.0, y + 7.0, key, 16.0, 0.65, DIM, Halign::Right);
        }

        // the chosen one
        self.panel(63.0, 5.0, 108.0, 170.0, 7.0, PANEL, EDGE, 0.5);
        let (mode, colour) = match order {
            _ if searching => (b"txt_mode4" as &[u8], RED),
            1 => (b"txt_mode1" as &[u8], BLUE),
            2 => (b"txt_mode2" as &[u8], GREEN),
            _ => (b"txt_mode3" as &[u8], YELLOW),
        };
        let mode = self.own_text(this, mode);
        let mode = self.softer(mode);
        self.line(117.0, 14.0, mode, 96.0, 0.8, colour, Halign::Middle);
        let (first, second) = if caught && pokemon > 0 {
            (self.call_number(context, TYPE_1, &[pokemon.into()])?, self.call_number(context, TYPE_2, &[pokemon.into()])?)
        } else {
            (0, 0)
        };
        let main = if first > 0 { self.call_number(context, TYPE_COLOUR, &[first.into()])? } else { EDGE };
        self.box_shape(67.0, 23.0, 100.0, 106.0, 6.0, mix(main, PANEL, 0.62));
        self.ring(117.0, 76.0, 36.0, 34.0, mix(main, PANEL, 0.3));
        if current != 0 {
            self.big_picture(this, 117.0, 76.0, 96.0, 100.0);
        }
        if caught {
            self.sprite(BALL, 0, 77.0, 32.0);
        }
        let seen = pokemon > 0 && self.yes(context, SEEN, pokemon)?;
        let name = if caught {
            self.call_string(context, FORM_NAME, &[pokemon.into()])?
        } else if seen {
            self.call_string(context, NAME, &[pokemon.into()])?
        } else {
            gml::String::from("???")
        };
        self.line(117.0, 139.0, name, 98.0, 1.05, TEXT, Halign::Middle);
        let second = if second == first { 0 } else { second };
        if second > 0 {
            self.type_pill(context, first, 67.0, 149.0, 49.0, 11.0)?;
            self.type_pill(context, second, 118.0, 149.0, 49.0, 11.0)?;
        } else if first > 0 {
            self.type_pill(context, first, 92.0, 149.0, 50.0, 11.0)?;
        }
        if seen && !searching && !filtered {
            let forms = self.call_number(context, FORMS, &[entry.into(), 0.into()])?;
            self.form_marks(67.0, 168.0, 100.0, forms, page);
        }

        // nine entries around the chosen one
        self.panel(175.0, 19.0, 141.0, 137.0, 7.0, PANEL, EDGE, 0.5);
        self.dex_arrow(243.0, 12.0, -1.0, over == 8);
        self.dex_arrow(243.0, 164.0, 1.0, over == 9);
        for row in -4..=4 {
            let i = current + row;
            if i < 1 || i > last {
                continue
            }
            let y = 87.5 + 14.5 * f64::from(row);
            if row == 0 {
                self.panel(178.0, y - 7.0, 129.0, 14.0, 4.0, PANEL_SELECTED, GOLD, 0.75);
            } else {
                self.box_shape(178.0, y - 6.5, 129.0, 13.0, 4.0, PANEL_EMPTY);
            }
            let entry = self.number(b"LISTADEX", i as u32);
            let shown = if searching { entry } else { self.call_number(context, FIRST_SEEN, &[entry.into()])? };
            let seen = self.yes(context, SEEN, shown)?;
            let caught = self.yes(context, CAUGHT, shown)?;
            let mut x = 183.0;
            if order <= 2 {
                let number = if i > 99 && self.yes(context, IS_FAKEMON, entry)? {
                    self.call_number(context, NATIONAL_ORDER, &[entry.into()])?
                } else {
                    i
                };
                let number = self.to_game_text(&format!("{:03}", number));
                self.line(x, y, number, 20.0, 0.75, DIM, Halign::Left);
                x += 22.0;
            }
            let mut right = 304.0;
            if seen && caught {
                let first = self.call_number(context, TYPE_1, &[shown.into()])?;
                let second = self.call_number(context, TYPE_2, &[shown.into()])?;
                right -= 13.0;
                self.sprite(TYPE_ICONS, if second > 0 { second } else { first }, right, (y - 6.0).round());
                if second > 0 {
                    right -= 12.0;
                    self.sprite(TYPE_ICONS, first, right, (y - 6.0).round());
                }
            }
            let name = if seen { self.call_string(context, NAME, &[shown.into()])? } else { gml::String::from("???") };
            let colour = if row == 0 {
                PICKED
            } else if seen {
                TEXT
            } else {
                mix(DIM, BACK, 0.4)
            };
            self.line(x, y, name, right - x - 2.0, 0.9, colour, Halign::Left);
        }
        // where the list is
        self.box_shape(310.0, 26.0, 2.5, 123.0, 1.25, PANEL_EMPTY);
        let place = 111.0 * f64::from(current - 1) / f64::from((last - 1).max(1));
        self.box_shape(310.0, 26.0 + place, 2.5, 12.0, 1.25, GOLD);
        self.text(316.0, 162.0, &format!("{}/{}", current, last), FONT_SMALL, 0.7, DIM, Halign::Right);
        Ok(())
    }

    fn dex_tabs(&mut self, tabs: usize, control: usize, view: i32) {
        let over = self.value(control, b"MENU_SEL");
        let labels: [&[u8]; 6] = [b"txt_op1", b"txt_op2", b"txt_op3", b"txt_op4", b"txt_op5", b"txt_op6"];
        let active = match view {
            3 => 4,
            4 => 3,
            v => v,
        };
        for (i, label) in labels.into_iter().enumerate() {
            let x = 4.0 + 45.0 * i as f64;
            let pointed = over == if i == 5 { 13 } else { i as i32 };
            let fill = if active == i as i32 { PANEL_SELECTED } else { BUTTON };
            let edge = if pointed || active == i as i32 { GOLD } else { EDGE };
            self.panel(x, 2.0, 43.5, 13.0, 4.0, fill, edge, 0.75);
            let label = self.own_text(tabs, label);
            let label = self.softer(label);
            self.line(x + 21.75, 8.5, label, 38.0, 0.75, if pointed { PICKED } else { TEXT }, Halign::Middle);
        }
    }

    pub(super) fn with_value(&mut self, context: &Context, text: gml::String, value: Value) -> gml::Result<gml::String> {
        self.call_string(context, WITH_VALUE, &[text.into(), value])
    }

    /// The mark to see the shiny one, at the place where the mouse looks for it.
    fn shiny_mark(&mut self, this: usize, x: f64, y: f64) {
        let frame = if self.value(this, b"VIENDOSHINY") != 0 {
            SHINY
        } else if self.value(this, b"SHINY") != 0 {
            NOT_SHINY
        } else {
            return
        };
        if self.value(this, b"MENU_SEL") == 6 {
            self.box_shape(x - 2.0, y - 2.0, 14.0, 11.0, 3.0, PANEL_SELECTED);
        }
        self.sprite(frame, 0, x, y);
    }

    fn dex_detail(&mut self, context: &mut Context, view: i32) -> gml::Result<()> {
        let this = context.this;
        if view == 1 {
            self.call(context, DETAIL, &[])?;
            self.draw_valign = Valign::Top;
            self.box_shape(-2.0, -2.0, 324.0, 26.0, 0.0, BACK);
        }
        // what the keys do (the game has a fourth text, for a help key that does nothing here)
        for (i, help) in [b"txt_help1" as &[u8], b"txt_help2", b"txt_help3"].into_iter().enumerate() {
            let help = self.own_text(this, help);
            let help = self.softer(help);
            self.line(6.0 + 67.0 * i as f64, 21.0, help, 64.0, 0.65, DIM, Halign::Left);
        }
        let entry = self.number(b"LISTADEX", self.number(b"pkdexAC", 0).max(0) as u32);
        let species = self.call_number(context, SPECIES, &[entry.into()])?;
        if view == 0 {
            self.dex_info(context, species)?;
        } else if view != 1 {
            self.panel(4.0, 28.0, 301.0, 148.0, 7.0, PANEL, EDGE, 0.5);
            let page = self.value(this, b"pag");
            let pages = self.value(this, b"num_paginas");
            let form = self.value(this, b"pag_info");
            match view {
                2 => {
                    let shiny = self.value(this, b"VIENDOSHINY") != 0;
                    let title = self.own_text(this, if shiny { b"txt_evol2" } else { b"txt_evol1" });
                    self.line(11.0, 37.0, title, 180.0, 0.9, GOLD, Halign::Left);
                    let now = self.value(this, b"EV");
                    if pages > 1 {
                        self.dex_page(now, pages);
                    }
                    self.shiny_mark(this, 16.0, 161.0);
                },
                3 => {
                    self.dex_moves(context, page)?;
                    self.form_marks(180.0, 37.0, 70.0, pages, form);
                    self.dots(281.0, 36.0, 5, page);
                    self.dex_page(page, 5);
                },
                4 => {
                    self.dex_stats(context)?;
                    if pages > 1 {
                        self.dex_page(page, pages);
                    }
                },
                _ => {
                    self.dex_extra(context, page)?;
                    self.form_marks(180.0, 37.0, 70.0, pages, form);
                    self.dots(285.0, 36.0, 4, page);
                    self.dex_page(page, 4);
                },
            }
        }
        // the small icon, which plays the cry when it is clicked
        let ready = self.room.instance_list.get(this).alarms.borrow().get(&1).map_or(true, |a| *a <= 0);
        if ready {
            let form = self.value(this, b"FORMA");
            if self.value(this, b"MENU_SEL") == 7 {
                self.box_shape(279.0, 1.0, 34.0, 25.0, 6.0, PANEL_SELECTED);
            }
            let icon = [form.into(), 295.into(), 13.into(), (-1).into(), (-1).into(), 1.into()];
            self.call(context, POKEMON_ICON, &icon)?;
        }
        Ok(())
    }

    /// Small counter where the mouse turns the page.
    fn dex_page(&mut self, page: i32, pages: i32) {
        self.text(301.0, 164.0, &format!("{}/{}", page, pages), FONT_SMALL, 0.7, DIM, Halign::Right);
    }

    fn dex_info(&mut self, context: &mut Context, species: i32) -> gml::Result<()> {
        let this = context.this;
        let current = self.number(b"pkdexAC", 0);
        let form = self.value(this, b"pag_info");
        let pokemon = self.call_number(context, FORMS, &[species.into(), form.into()])?;
        let order = self.call_number(context, DEX_ORDER, &[pokemon.into()])?;
        let marked = |game: &Self, list: &[u8]| order <= 0 || game.number(list, order as u32) == 1;
        let (caught, seen) = (marked(self, b"pkdexC"), marked(self, b"pkdexV"));
        self.set_value(this, b"CAPTURADO", i32::from(caught).into());
        self.set_value(this, b"VISTO", i32::from(seen).into());
        let known = caught && self.yes(context, CAUGHT, pokemon)?;
        let (first, second) = if known {
            (self.call_number(context, TYPE_1, &[pokemon.into()])?, self.call_number(context, TYPE_2, &[pokemon.into()])?)
        } else {
            (0, 0)
        };
        let main = if first > 0 { self.call_number(context, TYPE_COLOUR, &[first.into()])? } else { EDGE };

        // picture: clicking on it shows the next form
        let over = self.value(this, b"MENU_SEL");
        let edge = if over == 12 { GOLD } else { EDGE };
        self.panel(5.0, 28.0, 107.0, 81.0, 7.0, mix(main, PANEL, 0.62), edge, 0.75);
        self.ring(58.5, 68.0, 34.0, 32.0, mix(main, PANEL, 0.3));
        if self.value(this, b"showimage") != 0 {
            self.big_picture(this, 58.5, 68.0, 100.0, 76.0);
        }
        self.form_marks(12.0, 105.0, 93.0, self.value(this, b"num_paginas"), form);

        self.panel(115.0, 28.0, 190.0, 81.0, 7.0, PANEL, EDGE, 0.5);
        let mut x = 121.0;
        if self.number(b"dex_orden", 0) <= 2 && self.number(b"modePokedex", 0) == 0 {
            let number = if current > 99 && self.yes(context, IS_FAKEMON, species)? {
                self.call_number(context, NATIONAL_ORDER, &[species.into()])?
            } else {
                current
            };
            let number = self.to_game_text(&format!("{:03}", number));
            self.line(x, 39.0, number, 24.0, 0.8, DIM, Halign::Left);
            x += 23.0;
        }
        let name = self.own_text(this, b"name");
        self.line(x, 38.5, name, 276.0 - x, 1.1, TEXT, Halign::Left);
        if known {
            self.sprite(BALL, 0, 295.0, 38.0);
        }
        self.shiny_mark(this, 283.0, 46.0);
        let unknown = self.own_text(this, b"txt_interrogacion");
        let kind = if seen {
            let (text, value) = (self.own_text(this, b"txt_poke"), self.own_text(this, b"EspecDex"));
            self.with_value(context, text, value.into())?
        } else {
            unknown.clone()
        };
        self.line(121.0, 51.0, kind, 156.0, 0.8, DIM, Halign::Left);
        for (y, label, value) in [(65.0, b"txt_alt" as &[u8], b"AltoDex" as &[u8]), (78.0, b"txt_peso", b"PesoDex")] {
            let label = self.own_text(this, label);
            let label = self.softer(label);
            self.line(121.0, y, label, 34.0, 0.75, DIM, Halign::Left);
            let value = if known { self.own_text(this, value) } else { unknown.clone() };
            self.line(158.0, y, value, 42.0, 0.85, TEXT, Halign::Left);
        }
        // egg groups
        let mut y = 65.0;
        for group in [b"G1" as &[u8], b"G2"] {
            let group = self.value(this, group);
            if group > 0 {
                let colour = self.call_number(context, EGG_GROUP_COLOUR, &[group.into()])?;
                let name = self.call_string(context, EGG_GROUP, &[group.into()])?;
                self.panel(206.0, y - 5.5, 93.0, 11.0, 5.0, PANEL_EMPTY, mix(colour, PANEL, 0.4), 0.75);
                self.line(252.5, y, name, 85.0, 0.75, colour, Halign::Middle);
                y += 13.0;
            }
        }
        self.type_pill(context, first, 121.0, 91.0, 56.0, 12.0)?;
        if second != first {
            self.type_pill(context, second, 180.0, 91.0, 56.0, 12.0)?;
        }

        // description
        self.panel(5.0, 113.0, 300.0, 63.0, 7.0, PANEL, if over == 5 { GOLD } else { EDGE }, 0.5);
        let page = self.value(this, b"pag");
        let other = self.own_text(this, b"InfoDex2");
        let text = if page == 2 { other.clone() } else { self.own_text(this, b"InfoDex1") };
        self.set_value(this, b"InfoDex", text.clone().into());
        let text = if known { text } else { unknown };
        self.draw_font_id = FONT_DEX;
        let (width, height) = self.get_string_size(text.clone(), None, None);
        let size = (284.0 / f64::from(width.max(1))).min(50.0 / f64::from(height.max(1))).min(1.0);
        self.menu_string(13.0, 143.0 - f64::from(height) * size / 2.0, text, FONT_DEX, size, TEXT, Halign::Left);
        if known && !other.as_ref().is_empty() {
            self.dex_page(page, 2);
        }
        Ok(())
    }

    /// The title of a page of the detail, which has the name of the Pokémon in it.
    fn dex_title(&mut self, context: &Context, text: &[u8], width: f64) -> gml::Result<()> {
        let this = context.this;
        let (text, name) = (self.own_text(this, text), self.own_text(this, b"name"));
        let title = self.with_value(context, text, name.into())?;
        self.line(11.0, 37.0, title, width, 0.9, GOLD, Halign::Left);
        Ok(())
    }

    fn notice(&mut self, this: usize, text: &[u8]) {
        let text = self.own_text(this, text);
        self.line(154.5, 100.0, text, 270.0, 0.9, DIM, Halign::Middle);
    }

    fn dex_moves(&mut self, context: &Context, page: i32) -> gml::Result<()> {
        let this = context.this;
        let titles: [&[u8]; 5] = [b"txt_ataques1", b"txt_ataques2", b"txt_ataques3", b"txt_ataques4", b"txt_ataques5"];
        if let Some(title) = usize::try_from(page - 1).ok().and_then(|i| titles.get(i)) {
            self.dex_title(context, title, 166.0)?;
        }
        let count = self.value(this, b"numAtaques");
        if self.value(this, b"h1") == 0 {
            self.notice(this, b"txt_load");
            return Ok(())
        }
        if self.value(this, b"CAPTURADO") == 0 || count == 0 {
            self.notice(this, b"txt_noinfo");
            return Ok(())
        }
        let top = self.value(this, b"posAtaque");
        let listed = |game: &Self, name: &[u8], i: i32| game.field(this, name, i as u32).map_or(0, |v| v.round());
        for i in 0..7 {
            let number = listed(self, b"listaAtdx", top + i);
            if number == 0 {
                continue
            }
            let source = listed(self, b"listaAtdxNv", top + i);
            let y = 54.0 + 16.0 * f64::from(i);
            self.box_shape(9.0, y - 7.0, 291.0, 14.0, 4.0, PANEL_EMPTY);
            let label = if number < 0 {
                gml::String::from("???")
            } else {
                let name = self.call_string(context, MOVE_NAME, &[number.into()])?;
                match page {
                    1 if source >= 200 => {
                        let text = self.call_string(context, MENU_TEXT, &[1542.into()])?;
                        self.with_value(context, text, name.into())?
                    },
                    1 => {
                        let text = self.call_string(context, MENU_TEXT, &[1161.into()])?;
                        let level = self.to_game_text(&source.to_string());
                        self.call_string(context, WITH_VALUES, &[text.into(), level.into(), name.into()])?
                    },
                    2 | 5 => self.call_string(context, ITEM_NAME, &[source.into()])?,
                    3 => {
                        let mut text = format!("[{:02}] ", source).into_bytes();
                        text.extend_from_slice(name.as_ref());
                        text.as_slice().into()
                    },
                    _ => name,
                }
            };
            self.line(14.0, y, label, 126.0, 0.85, TEXT, Halign::Left);
            if number < 0 {
                continue
            }
            let kind = self.call_number(context, MOVE_TYPE, &[number.into()])?;
            self.type_pill(context, kind, 144.0, y - 5.0, 46.0, 10.0)?;
            let class = self.call_number(context, MOVE_CLASS, &[number.into()])?;
            self.sprite(CLASSES, class, 193.0, y - 7.0);
            let power = self.call_number(context, MOVE_POWER, &[number.into()])?;
            let pp = self.call_number(context, MOVE_PP, &[number.into()])?;
            let power = if power != 0 { self.to_game_text(&power.to_string()) } else { gml::String::from("--") };
            let pp = self.to_game_text(&pp.to_string());
            for (x, text, value) in [(219.0, b"txt_pb" as &[u8], power), (261.0, b"txt_pp", pp)] {
                let text = self.own_text(this, text);
                let text = self.with_value(context, text, value.into())?;
                self.line(x, y, text, 38.0, 0.8, DIM, Halign::Left);
            }
        }
        let over = self.value(this, b"MENU_SEL");
        if top > 0 {
            self.dex_arrow(160.0, 43.0, -1.0, over == 10);
        }
        if top + 8 <= count {
            self.dex_arrow(160.0, 165.0, 1.0, over == 11);
        }
        Ok(())
    }

    fn dex_stats(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        self.dex_title(context, b"txt_statsgen1", 250.0)?;
        let with_pp = self.number(b"show_PP_dex", 0) != 0;
        let (labels, values, all, stats, most): (&[u8], &[u8], &[u8], u32, f64) = if with_pp {
            (b"ttlstats", b"stat", b"stats", 7, 910.0)
        } else {
            (b"ttlstats_sinPP", b"stat_sinPP", b"stats_sinPP", 6, 780.0)
        };
        if self.own_text(this, all).as_ref().is_empty() {
            self.notice(this, b"txt_noinfo");
            return Ok(())
        }
        let labels = self.own_text(this, labels);
        let labels: Vec<gml::String> =
            labels.as_ref().split(|c| matches!(c, b'#' | b'\r' | b'\n')).filter(|l| !l.is_empty()).map(|l| l.into()).collect();
        let step = if with_pp { 14.0 } else { 16.0 };
        for i in 0..=stats {
            let y = 53.0 + step * f64::from(i);
            let value = self.field(this, values, i).map_or(0, |v| v.round());
            let total = i == stats;
            self.box_shape(9.0, y - step / 2.0 + 1.0, 291.0, step - 2.0, 4.0, PANEL_EMPTY);
            if let Some(label) = labels.get(i as usize) {
                self.line(16.0, y, label.clone(), 90.0, 0.85, if total { GOLD } else { TEXT }, Halign::Left);
            }
            let number = self.to_game_text(&value.to_string());
            self.line(136.0, y, number, 30.0, 0.9, TEXT, Halign::Right);
            let colour = match value {
                _ if total => VIOLET,
                100.. => BLUE,
                75.. => GREEN,
                50.. => YELLOW,
                25.. => ORANGE,
                _ => RED,
            };
            let share = (f64::from(value) / if total { most } else { 255.0 }).clamp(0.0, 1.0);
            self.box_shape(146.0, y - 2.5, 146.0, 5.0, 2.5, EDGE);
            self.box_shape(146.0, y - 2.5, (146.0 * share).max(5.0), 5.0, 2.5, colour);
        }
        Ok(())
    }

    fn dex_extra(&mut self, context: &Context, page: i32) -> gml::Result<()> {
        let this = context.this;
        let title: &[u8] = match page {
            1 => b"txt_adicional1",
            2 => b"txt_adicional2",
            3 if self.value(this, b"VIENDOSHINY") != 0 => b"txt_adicionalshiny3",
            3 => b"txt_adicional3",
            _ => b"txt_adicional4",
        };
        self.dex_title(context, title, 166.0)?;
        if self.value(this, b"h1") == 0 {
            self.notice(this, b"txt_load");
            return Ok(())
        }
        if self.value(this, b"CAPTURADO") == 0 {
            self.notice(this, b"txt_noinfo");
            return Ok(())
        }
        match page {
            1 => self.dex_abilities(context),
            2 => self.dex_items(context),
            3 => self.dex_breeding(context),
            4 => self.dex_facts(context),
            _ => Ok(()),
        }
    }

    fn dex_abilities(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let [one, two, hidden, other] =
            [b"h1" as &[u8], b"h2", b"ho1", b"ho2"].map(|name| self.value(this, name));
        let mut boxes: Vec<(f64, f64, f64, &[u8], i32)> = Vec::new();
        if one == two {
            boxes.push((11.0, 50.0, 287.0, b"txt_hab", one));
        } else {
            boxes.push((11.0, 50.0, 141.0, b"txt_hab1", one));
            boxes.push((157.0, 50.0, 141.0, b"txt_hab2", two));
        }
        if hidden != one && hidden != two {
            if hidden == other {
                boxes.push((11.0, 98.0, 287.0, b"txt_hab_oc", hidden));
            } else {
                boxes.push((11.0, 98.0, 141.0, b"txt_hab_oc1", hidden));
                boxes.push((157.0, 98.0, 141.0, b"txt_hab_oc2", other));
            }
        }
        for (x, y, w, label, ability) in boxes {
            self.panel(x, y, w, 40.0, 6.0, PANEL_EMPTY, EDGE, 0.5);
            let label = self.own_text(this, label);
            self.line(x + w / 2.0, y + 11.0, label, w - 12.0, 0.75, DIM, Halign::Middle);
            let name = self.call_string(context, ABILITY_NAME, &[ability.into()])?;
            let colour = self.call_number(context, ABILITY_COLOUR, &[ability.into()])?;
            self.line(x + w / 2.0, y + 26.0, name, w - 12.0, 1.0, mix(colour, TEXT, 0.35), Halign::Middle);
        }
        Ok(())
    }

    fn dex_items(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let items: [(&[u8], &[u8]); 3] = [(b"objeto1", b"txt_obj1"), (b"objeto2", b"txt_obj2"), (b"objeto3", b"txt_obj3")];
        if self.value(this, b"objeto1") == 0 {
            self.notice(this, b"txt_noinfo");
        }
        for (i, (item, text)) in items.into_iter().enumerate() {
            let item = self.value(this, item);
            if item == 0 {
                continue
            }
            let y = 48.0 + 38.0 * i as f64;
            self.panel(11.0, y, 287.0, 34.0, 6.0, PANEL_EMPTY, EDGE, 0.5);
            self.call(context, ITEM_PICTURE, &[17.into(), (y + 3.0).into(), item.into()])?;
            let colour = self.call_number(context, ITEM_COLOUR, &[item.into()])?;
            let text = self.own_text(this, text);
            self.line(56.0, y + 17.0, text, 234.0, 0.9, mix(colour, TEXT, 0.35), Halign::Left);
        }
        Ok(())
    }

    fn dex_breeding(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        self.panel(11.0, 46.0, 126.0, 48.0, 6.0, PANEL_EMPTY, EDGE, 0.5);
        self.panel(11.0, 98.0, 126.0, 58.0, 6.0, PANEL_EMPTY, EDGE, 0.5);
        self.box_shape(141.0, 46.0, 157.0, 110.0, 6.0, PANEL_EMPTY);
        self.ring(219.5, 101.0, 46.0, 44.0, PANEL_SELECTED);
        if self.value(this, b"showimage") != 0 {
            self.big_picture(this, 219.5, 101.0, 150.0, 104.0);
        }
        let child = self.value(this, b"son");
        let label = self.own_text(this, b"txt_descendencia");
        self.line(74.0, 55.0, label, 114.0, 0.75, DIM, Halign::Middle);
        self.call(context, POKEMON_ICON, &[child.into(), 32.into(), 77.into(), 1.into(), (-1).into(), 1.into()])?;
        let name = self.call_string(context, NAME, &[child.into()])?;
        self.line(52.0, 77.0, name, 80.0, 0.95, TEXT, Halign::Left);

        let hatch = self.value(this, b"hatch");
        let text = if hatch == 1 && self.field(this, b"txt_eclosion1", 0).is_some() {
            self.own_text(this, b"txt_eclosion1")
        } else {
            let text = self.own_text(this, b"txt_eclosion");
            let hatch = self.to_game_text(&hatch.to_string());
            self.with_value(context, text, hatch.into())?
        };
        self.line(17.0, 108.0, text, 114.0, 0.8, TEXT, Halign::Left);
        let label = self.own_text(this, b"txt_genero");
        self.line(17.0, 124.0, label, 40.0, 0.75, DIM, Halign::Left);
        let (male, female) = (self.value(this, b"male"), self.value(this, b"female"));
        if male == 0 && female == 0 {
            let none = self.own_text(this, b"txt_ninguno");
            self.line(60.0, 124.0, none, 70.0, 0.8, TEXT, Halign::Left);
        } else {
            for (y, sex, text, share) in [(124.0, 1, b"txt_macho" as &[u8], male), (140.0, 2, b"txt_hembra", female)] {
                self.sprite(SEXES, sex, 60.0, y - 4.0);
                let text = self.own_text(this, text);
                let share = self.to_game_text(&share.to_string());
                let text = self.with_value(context, text, share.into())?;
                self.line(70.0, y, text, 62.0, 0.8, TEXT, Halign::Left);
            }
        }
        self.shiny_mark(this, 16.0, 161.0);
        Ok(())
    }

    fn dex_facts(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let mut rows = Vec::new();
        for (label, value) in [
            (b"txt_reg_origen" as &[u8], b"region" as &[u8]),
            (b"txt_num_rareza", b"num_rareza"),
            (b"txt_crecimiento", b"crecimiento"),
            (b"txt_exp_base", b"expbase"),
        ] {
            rows.push((self.own_text(this, label), self.own_text(this, value), TEXT));
        }
        let (one, two) = (self.value(this, b"grupo1"), self.value(this, b"grupo2"));
        let groups: Vec<(&[u8], i32)> =
            if two == 0 { vec![(b"txt_grupo", one)] } else { vec![(b"txt_grupo1", one), (b"txt_grupo2", two)] };
        for (label, group) in groups {
            let name = self.call_string(context, EGG_GROUP, &[group.into()])?;
            let colour = self.call_number(context, EGG_GROUP_COLOUR, &[group.into()])?;
            rows.push((self.own_text(this, label), name, colour));
        }
        for (i, (label, value, colour)) in rows.into_iter().enumerate() {
            let y = 53.0 + 16.0 * i as f64;
            self.box_shape(9.0, y - 7.0, 229.0, 14.0, 4.0, PANEL_EMPTY);
            self.line(15.0, y, label, 94.0, 0.8, DIM, Halign::Left);
            self.line(114.0, y, value, 118.0, 0.85, colour, Halign::Left);
        }
        let mut x = 15.0;
        let first = self.value(this, b"inicial") != 0;
        let strong: Option<(&[u8], i32)> = if self.value(this, b"potencial") != 0 {
            Some((b"txt_potencial", RED))
        } else if self.value(this, b"poderoso") != 0 {
            Some((b"txt_poderoso", ORANGE))
        } else {
            None
        };
        for (text, colour) in first.then_some((b"txt_inicial" as &[u8], GREEN)).into_iter().chain(strong) {
            let text = self.own_text(this, text);
            self.line(x, 151.0, text, 106.0, 0.85, colour, Halign::Left);
            x += 112.0;
        }
        if self.value(this, b"show_photo") != 0 {
            self.panel(243.0, 46.0, 54.0, 38.0, 4.0, PANEL_EMPTY, EDGE, 1.0);
            self.call(context, PICTURE_PART, &[246.into(), 49.into(), 48.into(), 32.into()])?;
        }
        Ok(())
    }

    fn dex_filters(&mut self, context: &mut Context) -> gml::Result<()> {
        let this = context.this;
        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
        if self.value(this, b"cargando") != 0 {
            self.panel(85.0, 72.0, 150.0, 36.0, 8.0, PANEL, GOLD, 1.0);
            let text = self.own_text(this, b"txt_buscando");
            self.line(160.0, 90.0, text, 134.0, 1.0, TEXT, Halign::Middle);
            return Ok(())
        }
        let title = self.own_text(this, b"txt_titulo");
        let title = self.softer(title);
        self.line(160.0, 13.0, title, 200.0, 1.0, GOLD, Halign::Middle);

        let get = |game: &Self, name: &[u8]| game.value(this, name);
        let place = get(self, b"b_WHERE");
        let everything = place != 0 && place != 5;
        let any = self.to_game_text("Cualquiera");
        let text_of = |game: &Self, names: &[&[u8]], at: i32| {
            usize::try_from(at).ok().and_then(|i| names.get(i)).map(|name| game.own_text(this, name))
        };

        // (number for the game, x, y, width, label, value, its colour, can be used)
        let mut cells: Vec<(i32, f64, f64, f64, gml::String, gml::String, i32, bool)> = Vec::new();
        let (left, middle, right) = ((5.0, 100.0), (109.0, 94.0), (207.0, 108.0));
        let row = |i: i32| 27.0 + 21.0 * f64::from(i);

        let places: [&[u8]; 6] =
            [b"txt_ubicacion1", b"txt_ubicacion2", b"txt_ubicacion3", b"txt_ubicacion4", b"txt_ubicacion5", b"txt_ubicacion6"];
        let value = text_of(self, &places, place).unwrap_or_else(|| any.clone());
        cells.push((1, left.0, row(0), left.1, self.own_text(this, b"txt_buscar"), value, TEXT, true));
        let order = get(self, b"b_ORDEN");
        let value = text_of(self, &[b"txt_mode1", b"txt_mode2", b"txt_mode3"], order - 1).unwrap_or_else(|| any.clone());
        let ordered = place != 2 && place != 3;
        let value = if ordered { value } else { gml::String::from("-") };
        let colour = [BLUE, GREEN, YELLOW][(order - 1).clamp(0, 2) as usize];
        cells.push((2, left.0, row(1), left.1, self.own_text(this, b"txt_orden"), value, colour, ordered));

        for (i, (number, label, field)) in [(4, b"txt_tipoa" as &[u8], b"b_TIPOA" as &[u8]), (5, b"txt_tipob", b"b_TIPOB")].into_iter().enumerate() {
            let kind = get(self, field);
            let (value, colour) = if kind > 0 {
                let colour = self.call_number(context, TYPE_COLOUR, &[kind.into()])?;
                (self.call_string(context, TYPE_NAME, &[kind.into()])?, mix(colour, TEXT, 0.35))
            } else {
                (any.clone(), DIM)
            };
            cells.push((number, middle.0, row(i as i32), middle.1, self.own_text(this, label), value, colour, everything));
        }
        for (i, (number, label, field)) in [(6, b"txt_grupoa" as &[u8], b"b_EGG_A" as &[u8]), (7, b"txt_grupob", b"b_EGG_B")].into_iter().enumerate() {
            let group = get(self, field);
            let (value, colour) = if group > 0 {
                let colour = self.call_number(context, EGG_GROUP_COLOUR, &[group.into()])?;
                (self.call_string(context, EGG_GROUP, &[group.into()])?, colour)
            } else {
                (any.clone(), DIM)
            };
            cells.push((number, middle.0, row(i as i32 + 2), middle.1, self.own_text(this, label), value, colour, everything));
        }

        let stats: [&[u8]; 8] =
            [b"txt_ps", b"txt_at", b"txt_def", b"txt_atesp", b"txt_defesp", b"txt_veloc", b"txt_pp", b"txt_suma"];
        let stat = text_of(self, &stats, get(self, b"b_STAT") - 1);
        let (value, colour) = stat.map_or((any.clone(), DIM), |s| (s, TEXT));
        cells.push((8, right.0, row(0), right.1, self.own_text(this, b"txt_stat"), value, colour, everything));
        for (number, i, label, field, colour) in
            [(9, 1, b"txt_mayor" as &[u8], b"b_stats_greater" as &[u8], GREEN), (10, 2, b"txt_menor", b"b_stats_less", ORANGE)]
        {
            let limit = get(self, field);
            let (value, colour) = if limit > 0 { (self.to_game_text(&limit.to_string()), colour) } else { ("-".into(), DIM) };
            cells.push((number, right.0, row(i), right.1, self.own_text(this, label), value, colour, everything));
        }
        let ability = get(self, b"currentAlfabeticoAbility");
        let (value, colour) = if get(self, b"b_ABILITY") != 0 {
            let colour = self.call_number(context, ABILITY_COLOUR, &[ability.into()])?;
            (self.call_string(context, ABILITY_NAME, &[ability.into()])?, colour)
        } else {
            (any.clone(), DIM)
        };
        cells.push((11, right.0, row(3), right.1, self.own_text(this, b"txt_habilidad"), value, colour, everything));
        let regions: [&[u8]; 11] = [
            b"txt_star", b"txt_kanto", b"txt_johto", b"txt_hoenn", b"txt_sinnoh", b"txt_teselia", b"txt_kalos",
            b"txt_alola", b"txt_galar", b"txt_paldea", b"txt_hisui",
        ];
        let region = text_of(self, &regions, get(self, b"b_REGION") - 1);
        let (value, colour) = region.map_or((any.clone(), DIM), |r| (r, TEXT));
        cells.push((12, right.0, row(4), right.1, self.own_text(this, b"txt_region"), value, colour, everything));
        let shiny = get(self, b"b_SHINY") != 0;
        let value = self.own_text(this, if shiny { b"txt_on" } else { b"txt_off" });
        cells.push((13, right.0, row(5), right.1, self.own_text(this, b"txt_shiny"), value, if shiny { GREEN } else { DIM }, everything));

        let chosen = get(self, b"SEL");
        let changing = get(self, b"ABAJO") != 0;
        for (number, x, y, w, label, value, colour, usable) in cells {
            let selected = number == chosen;
            self.filter_box(x, y, w, 18.0, selected, changing, usable);
            let label = self.softer(label);
            let value = self.softer(value);
            let faded = mix(DIM, BACK, 0.55);
            let full = 0.7 * f64::from(self.text_width(label.clone(), FONT_SMALL));
            let taken = full.min(w * 0.45);
            self.line(x + 6.0, y + 9.0, label, taken, 0.7, if usable { DIM } else { faded }, Halign::Left);
            let end = if selected && changing { 11.0 } else { 6.0 };
            let value = if usable { value } else { gml::String::from("-") };
            let room = w - taken - 10.0 - end;
            self.line(x + w - end, y + 9.0, value, room, 0.85, if usable { colour } else { faded }, Halign::Right);
        }

        // the move, with how it is learnt
        let (x, y, w) = (left.0, row(2), left.1);
        let selected = chosen == 3;
        self.filter_box(x, y, w, 60.0, selected, changing, everything);
        let faded = mix(DIM, BACK, 0.55);
        let label = self.own_text(this, b"txt_ataque");
        let label = self.softer(label);
        self.line(x + 6.0, y + 9.0, label, 38.0, 0.7, if everything { DIM } else { faded }, Halign::Left);
        if everything {
            let ways: [&[u8]; 5] = [b"txt_aprende0", b"txt_aprende1", b"txt_aprende2", b"txt_aprende3", b"txt_aprende4"];
            if let Some(way) = text_of(self, &ways, get(self, b"b_APRENDE")) {
                let way = self.softer(way);
                self.line(x + w - 6.0, y + 9.0, way, 46.0, 0.75, TEXT, Halign::Right);
            }
            let number = get(self, b"currentAlfabeticoAttack");
            if get(self, b"b_ATACK") != 0 && number > 0 {
                let name = self.call_string(context, MOVE_NAME, &[number.into()])?;
                self.line(x + w / 2.0, y + 27.0, name, w - 24.0, 0.95, TEXT, Halign::Middle);
                let kind = self.call_number(context, MOVE_TYPE, &[number.into()])?;
                self.type_pill(context, kind, x + 12.0, y + 40.0, 48.0, 11.0)?;
                let class = self.call_number(context, MOVE_CLASS, &[number.into()])?;
                self.sprite(CLASSES, class, x + 65.0, y + 38.0);
            } else {
                self.line(x + w / 2.0, y + 33.0, any, w - 24.0, 0.85, DIM, Halign::Middle);
            }
        } else {
            self.line(x + w / 2.0, y + 33.0, "-".into(), 20.0, 0.85, faded, Halign::Middle);
        }

        for (x, y, help, align) in [
            (6.0, 162.0, b"txt_help1" as &[u8], Halign::Left),
            (6.0, 172.0, b"txt_help2", Halign::Left),
            (314.0, 162.0, b"txt_help3", Halign::Right),
            (314.0, 172.0, b"txt_help4", Halign::Right),
        ] {
            let help = self.own_text(this, help);
            let help = self.softer(help);
            self.line(x, y, help, 150.0, 0.7, DIM, align);
        }
        Ok(())
    }

    fn filter_box(&mut self, x: f64, y: f64, w: f64, h: f64, selected: bool, changing: bool, usable: bool) {
        let fill = if selected {
            PANEL_SELECTED
        } else if usable {
            PANEL
        } else {
            PANEL_EMPTY
        };
        let edge = if !selected { EDGE } else if changing { SWAP } else { GOLD };
        self.panel(x, y, w, h, 5.0, fill, edge, if selected { 1.0 } else { 0.5 });
        if selected && changing {
            // the arrows change it
            let (x, y) = (x + w - 6.0, y + 9.0);
            self.triangle([(x, y - 5.0), (x - 2.5, y - 1.5), (x + 2.5, y - 1.5)], SWAP);
            self.triangle([(x, y + 5.0), (x - 2.5, y + 1.5), (x + 2.5, y + 1.5)], SWAP);
        }
    }

    fn dex_places(&mut self, context: &mut Context) -> gml::Result<()> {
        let this = context.this;
        let view = self.value(this, b"VistaActual");
        let page = self.value(this, b"Pagina");
        // what the game calls each way of finding them
        let ways: [(&[u8], i32); 9] = [
            (b"txt_caminando", 1),
            (b"txt_surf", 2),
            (b"txt_pescando_vieja", 5),
            (b"txt_pescando_buena", 6),
            (b"txt_pescando_super", 7),
            (b"txt_pescando_buceando", 4),
            (b"txt_pescando_barro", 3),
            (b"txt_pescando_arena", 8),
            (b"txt_lava", 9),
        ];
        let (way, wanted) = ways[view.clamp(0, 8) as usize];
        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
        self.panel(5.0, 4.0, 310.0, 20.0, 6.0, PANEL, EDGE, 0.5);
        let place = self.number(b"lugar", 0);
        let mut title = self.call_string(context, PLACE_NAME, &[place.into()])?.as_ref().to_vec();
        title.extend_from_slice(b" - ");
        title.extend_from_slice(self.own_text(this, way).as_ref());
        self.line(160.0, 14.0, title.as_slice().into(), 290.0, 0.95, TEXT, Halign::Middle);

        let mut index = Vec::new();
        for i in 0..self.value(this, b"INDEX").min(201) {
            let p = self.field(this, b"ListaOrden", i as u32).map_or(0, |v| v.round()) as u32;
            let at = |name: &[u8]| self.field(this, name, p).map_or(0, |v| v.round());
            if at(b"ListaPokemon") > 0 && at(b"ListaModo") == wanted {
                index.push((at(b"ListaPokemon"), at(b"ListaHorario"), at(b"ListaPorcentaje")));
            }
        }
        let show_all = self.number(b"mod_dexnav_all", 0) != 0;
        for (i, &(pokemon, time, chance)) in index.iter().skip(12 * page.max(0) as usize).take(12).enumerate() {
            let x = if i < 6 { 5.0 } else { 162.0 };
            let y = 29.0 + 22.0 * (i % 6) as f64;
            let seen = self.yes(context, SEEN, pokemon)?;
            let caught = self.yes(context, CAUGHT, pokemon)?;
            let shown = seen || show_all;
            self.panel(x, y, 153.0, 20.0, 5.0, PANEL, EDGE, 0.5);
            if shown {
                let icon = [pokemon.into(), (x + 17.0).into(), (y + 10.0).into(), 1.into(), (-1).into(), 1.into()];
                self.call(context, POKEMON_ICON, &icon)?;
            } else {
                self.sprite(UNSEEN, 0, x + 17.0, y + 10.0);
            }
            let mut name_at = x + 34.0;
            if time != -1 && shown {
                self.sprite(DAY_NIGHT, time, x + 39.0, y + 10.0);
                name_at += 13.0;
            }
            let mut end = x + 148.0;
            if caught {
                let chance = self.to_game_text(&format!("{} %", f64::from(chance) / 10.0));
                self.line(end, y + 10.0, chance, 34.0, 0.7, DIM, Halign::Right);
                end -= 34.0;
            }
            let colour = if caught {
                GREEN
            } else if seen {
                YELLOW
            } else {
                RED
            };
            let name = if shown { self.call_string(context, NAME, &[pokemon.into()])? } else { "???".into() };
            self.line(name_at, y + 10.0, name, end - name_at - 2.0, 0.85, colour, Halign::Left);
        }
        if index.is_empty() {
            let text = self.own_text(this, b"txt_noResults");
            self.line(160.0, 90.0, text, 290.0, 0.9, DIM, Halign::Middle);
        }
        for (x, label, colour) in [(10.0, "Atrapado", GREEN), (58.0, "Visto", YELLOW), (92.0, "Sin ver", RED)] {
            self.box_shape(x, 168.5, 4.0, 4.0, 2.0, colour);
            let label = self.to_game_text(label);
            self.line(x + 7.0, 170.5, label, 40.0, 0.7, DIM, Halign::Left);
        }
        let pages = (index.len() as i32 + 11) / 12;
        if pages > 1 {
            self.text(314.0, 165.5, &format!("{}/{}", page + 1, pages), FONT_SMALL, 0.7, DIM, Halign::Right);
        }
        Ok(())
    }
}
