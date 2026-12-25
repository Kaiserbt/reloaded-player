//! The bag, drawn again. Its keys and mouse are the game's: the seven rows stay where the mouse looks for them.

use super::*;
use crate::instance::Field;

/// Drawing scripts of the bag. The first one runs first; all the drawing is done in its place.
pub(super) const GENERAL: usize = 5982;
const SCRIPTS: [(usize, u64); 8] = [
    (GENERAL, 0xe404133b61a1fa5),
    (5983, 0xfc68ade771e1db15),
    (5980, 0xd1de1b77d43cc343),
    (5984, 0x6bd5607b19b02fa1),
    (5978, 0xf17b5ad06d22780d),
    (5979, 0xfdcf881990efaf1f),
    (5985, 0x91d9c3cf73505fc0),
    (5981, 0xcc07c89ef4058595),
];

/// Scripts of the game used by the bag.
const ITEM_PICTURE: usize = 5966;
const ITEM_NAME: usize = 6661;
const QUANTITY: usize = 6688;
const WRAP: usize = 7304;
const BERRY_NUMBER: usize = 6257;
const KEY_NAME: usize = 9488;
const IN_POCKET: usize = 5342;
const MOVE_OF_MACHINE: usize = 7122;
const MOVE_TYPE: usize = 7070;
const MOVE_CATEGORY: usize = 7072;
const MOVE_POWER: usize = 7063;
const MOVE_PP: usize = 7067;
const TYPE_BADGE: usize = 7217;
const LEARNS_MACHINE: usize = 5181;
const LEARNS_RECORD: usize = 5184;
const JOIN_1: usize = 7301;
const JOIN_2: usize = 7302;
const EVERY: usize = 7194;

const CATEGORY_SPRITE: i32 = 75;
const MARK_SPRITE: i32 = 1464;
const SAFARI: i32 = 349;
const BAG_CONTROL_18: i32 = 18;

/// The pocket of the Battle Frontier.
const FRONTIER: i32 = 100;

const ROWS: i32 = 7;
const SHADE: i32 = rgb(8, 9, 16);

/// Pockets 5 to 12 share the items' arrays; each has its own list of positions in them.
const POCKETS: [&str; 13] = [
    "Item", "Clave", "MT", "Ball", "Baya", "Botiquin", "Mejoras", "Utilidades", "Evolucion", "Estrategia", "Valioso",
    "Megapiedras", "CristalesZ",
];
const TITLES: [&[u8]; 13] = [
    b"txt_obj", b"txt_clave", b"txt_mtmo", b"txt_ball", b"txt_baya", b"txt_botiquin", b"txt_mejoras",
    b"txt_utilidades", b"txt_evolucion", b"txt_estrategia", b"txt_valioso", b"txt_megapiedras", b"txt_cristalesZ",
];

impl Game {
    /// Whether the bag is drawn here instead of by the game's scripts.
    pub(super) fn bag(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        if !SCRIPTS.iter().any(|&(id, _)| id == script) {
            return Ok(false)
        }
        let unchanged = SCRIPTS.iter().all(|&(id, expected)| {
            self.assets.scripts.get_asset(id as i32).map_or(false, |s| hash(s.source.as_ref()) == expected)
        });
        let view = self.number(b"BagVIEW", 0);
        let ready = self.field(context.this, b"FIRST_INIC", 0).map_or(false, |v| v.is_truthy());
        if !unchanged || !ready || !((0..13).contains(&view) || view == FRONTIER) {
            return Ok(false)
        }
        if script == GENERAL {
            let saved = (self.draw_valign, self.draw_alpha);
            self.draw_valign = Valign::Top;
            self.draw_alpha = Real::from(1.0);
            let result = if view == FRONTIER {
                self.frontier_pocket(context).and_then(|()| self.bag_help(context))
            } else {
                self.draw_bag(context, view as usize)
            };
            (self.draw_valign, self.draw_alpha) = saved;
            // as the game leaves them
            self.draw_font_id = FONT_SMALL;
            self.draw_halign = Halign::Left;
            result?;
        }
        Ok(true)
    }

    pub(super) fn own(&self, context: &Context, name: &str, index: i32) -> Value {
        self.field(context.this, name.as_bytes(), index.max(0) as u32).unwrap_or_else(|| Value::from(0))
    }

    pub(super) fn shared(&self, name: &str, index: i32) -> Value {
        self.global(name.as_bytes(), index.max(0) as u32).unwrap_or_else(|| Value::from(0))
    }

    pub(super) fn call_string(&mut self, context: &Context, script: usize, args: &[Value]) -> gml::Result<gml::String> {
        Ok(match self.call(context, script, args)? {
            Value::Str(s) => s,
            Value::Real(_) => gml::String::from(""),
        })
    }

    pub(super) fn own_string(&self, context: &Context, name: &[u8]) -> Value {
        self.field(context.this, name, 0).unwrap_or_else(|| Value::from(gml::String::from("")))
    }

    fn draw_bag(&mut self, context: &mut Context, view: usize) -> gml::Result<()> {
        let pocket = POCKETS[view];
        let grouped = view >= 5;
        let base = if grouped { "Item" } else { pocket };
        let selected = self.shared(&format!("SEL{}", pocket), 0).round();
        let count = self.own(context, &format!("NumElem{}", pocket), 0).round();
        let moving = self.own(context, "MUEVE", 0).round();
        let item = self.shared(&format!("Ob{}", base), self.shared(&format!("SEL{}", base), 0).round()).round();

        self.renderer.draw_rectangle(-2.0, -2.0, 321.0, 181.0, BACK, 1.0);
        self.panel(102.0, 6.0, 213.0, 119.0, 5.0, PANEL_EMPTY, EDGE, 0.75);

        // pocket name and its place among the pockets
        self.panel(6.0, 6.0, 93.0, 21.0, 5.0, PANEL_SELECTED, GOLD, 0.75);
        let title = match self.own_string(context, TITLES[view]) {
            Value::Str(s) => s,
            Value::Real(_) => gml::String::from(""),
        };
        let width = self.text_width(title.clone(), FONT_NAMES);
        let size = (70.0 / f64::from(width.max(1))).min(1.0);
        self.menu_string(52.5, 10.5, title, FONT_NAMES, size, TEXT, Halign::Middle);
        // the row of pocket pictures under the name is drawn by the game itself

        // the chosen item
        self.panel(6.0, 36.0, 93.0, 62.0, 6.0, PANEL, EDGE, 0.75);
        self.ring(52.5, 56.0, 17.0, 15.5, PANEL_SELECTED);
        let shown = count > 0 && (!grouped || self.call(context, IN_POCKET, &[item.into(), (view as i32).into()])?.is_truthy());
        if shown {
            self.call(context, ITEM_PICTURE, &[39.into(), 42.into(), item.into()])?;
            let name = self.call_string(context, ITEM_NAME, &[item.into()])?;
            let width = self.text_width(name.clone(), FONT_SMALL);
            let size = (83.0 / f64::from(width.max(1))).min(1.0);
            self.menu_string(52.5, 76.0, name, FONT_SMALL, size, PICKED, Halign::Middle);
        }
        if count > 0 {
            self.text(95.0, 88.0, &format!("{}/{}", selected + 1, count), FONT_SMALL, 0.75, DIM, Halign::Right);
        }
        self.bag_marks(view, item)?;

        self.bag_help(context)?;

        let learns = self.shared("pkmochila", 0).round() == 1 && (0..6).contains(&self.shared("pokesel", 0).round());
        self.bag_description(context, view, count)?;

        // the list, in the same window the game's mouse code expects
        if count <= 0 {
            return Ok(())
        }
        let (first, last) = if (0..=3).contains(&selected) {
            (0, ROWS - 1)
        } else if selected <= count && selected >= count - 4 {
            ((count - ROWS).max(0), count)
        } else {
            (selected - 3, selected + 3)
        };
        for (row, i) in (first..=last).enumerate() {
            if i < 0 || i >= count || row >= ROWS as usize {
                break
            }
            let index = if grouped { self.own(context, &format!("Elem{}", pocket), i).round() } else { i };
            let ob = self.shared(&format!("Ob{}", base), index);
            if grouped && !self.call(context, IN_POCKET, &[ob.clone(), (view as i32).into()])?.is_truthy() {
                continue
            }
            let y = 9.0 + 16.0 * row as f64;
            let is_moving = moving == if grouped { index } else { i };
            let chosen = i == selected;
            let (fill, edge) = match (chosen, is_moving) {
                (_, true) => (PANEL_SELECTED, SWAP),
                (true, _) => (PANEL_SELECTED, GOLD),
                _ => (PANEL, EDGE),
            };
            self.panel(104.0, y, 205.0, 15.0, 4.0, fill, edge, if chosen || is_moving { 1.0 } else { 0.5 });

            let mut colour = if chosen { PICKED } else { TEXT };
            if view == 2 && learns && !self.can_learn(context, i, ob.clone().round())? {
                colour = mix(colour, fill, 0.65);
            }
            self.call(context, ITEM_ICON, &[ob.clone(), 119.into(), (15 + 16 * row as i32).into(), 1.into()])?;
            let mut name = self.call_string(context, ITEM_NAME, &[ob.clone()])?;
            if view == 4 {
                let number = self.call(context, BERRY_NUMBER, &[ob.clone()])?.round();
                let mut full = self.encode_str_maybe(&format!("Nº{:02} ", number)).map(|s| s.into_owned()).unwrap_or_default();
                full.extend_from_slice(name.as_ref());
                name = full.as_slice().into();
            }
            self.menu_string(131.0, y + 0.25, name, FONT_SMALL, 1.0, colour, Halign::Left);
            let amount = self.shared(&format!("nOb{}", base), index);
            if amount.round() > 0 || !(grouped || view == 0) {
                let mut text: Vec<u8> = b"x".to_vec();
                text.extend_from_slice(self.call_string(context, QUANTITY, &[amount])?.as_ref());
                self.menu_string(303.0, y + 0.25, text.as_slice().into(), FONT_SMALL, 1.0, colour, Halign::Right);
            }
        }
        if count > ROWS {
            let height = (111.0 * f64::from(ROWS) / f64::from(count)).max(8.0);
            let at = 9.0 + (111.0 - height) * f64::from(selected.clamp(0, count - 1)) / f64::from(count - 1);
            self.box_shape(311.0, 9.0, 2.0, 111.0, 1.0, SHADE);
            self.box_shape(311.0, at, 2.0, height, 1.0, GOLD);
        }
        Ok(())
    }

    /// What the game's help key does.
    fn bag_help(&mut self, context: &Context) -> gml::Result<()> {
        let help = self.own(context, "count_helper", 0).round();
        if (1..=4).contains(&help) {
            let key = ["key_obj_accion", "key_obj_cancel", "key_obj_orden", "key_obj_buscar"][help as usize - 1];
            let mut iter = self.room.instance_list.iter_by_identity(CONTROL);
            if let Some(control) = iter.next(&self.room.instance_list) {
                let code = self.field(control, key.as_bytes(), 0).unwrap_or_else(|| Value::from(0));
                let name = self.call_string(context, KEY_NAME, &[code])?;
                let label = match self.own_string(context, format!("txt_help{}", help).as_bytes()) {
                    Value::Str(s) => s,
                    Value::Real(_) => gml::String::from(""),
                };
                // one small line: the key and what it does
                let key_width = f64::from(self.text_width(name.clone(), FONT_SMALL));
                let label_width = f64::from(self.text_width(label.clone(), FONT_SMALL));
                let size = (70.0 / (key_width + label_width + 6.0)).min(0.85);
                let start = 52.5 - size * (key_width + label_width + 6.0) / 2.0;
                self.panel(6.0, 104.0, 93.0, 17.0, 5.0, BUTTON, EDGE, 0.75);
                let top = 112.5 - 7.3 * size;
                self.menu_string(start, top, name, FONT_SMALL, size, GOLD, Halign::Left);
                self.menu_string(start + size * (key_width + 6.0), top, label, FONT_SMALL, size, TEXT, Halign::Left);
            }
        }
        Ok(())
    }

    /// Small signs of the chosen item: registered to a key, or the experience share being on.
    fn bag_marks(&mut self, view: usize, item: i32) -> gml::Result<()> {
        let assigned = self.shared("obj_asign", 0).round();
        match view {
            0 | 5..=12 if assigned == self.shared("SELItem", 0).round() => self.sprite(MARK_SPRITE, 0, 10.0, 43.0),
            1 if item == 163 => {
                let mut iter = self.room.instance_list.iter_by_identity(BAG_CONTROL_18);
                let on = iter
                    .next(&self.room.instance_list)
                    .and_then(|i| self.field(i, b"activoRepartirEXP", 0))
                    .map_or(false, |v| v.is_truthy());
                self.sprite(MARK_SPRITE, if on { 4 } else { 3 }, 10.0, 43.0);
            },
            3 if self.shared("ball_asign", 0).round() == self.shared("SELBall", 0).round() => {
                self.sprite(MARK_SPRITE, 1, 10.0, 43.0)
            },
            4 => {
                let selected = self.shared("SELBaya", 0).round();
                let safari = self.room.instance_list.iter_by_identity(SAFARI).next(&self.room.instance_list).is_some();
                if safari && self.shared("baya_asign", 0).round() == selected {
                    self.sprite(MARK_SPRITE, 2, 10.0, 43.0);
                }
                if assigned - 1000 == selected {
                    self.sprite(MARK_SPRITE, 0, 80.0, 43.0);
                }
            },
            _ => (),
        }
        Ok(())
    }

    fn bag_description(&mut self, context: &Context, view: usize, count: i32) -> gml::Result<()> {
        self.panel(6.0, 128.0, 309.0, 46.0, 5.0, PANEL, EDGE, 0.75);
        let mut text = self.own_string(context, b"DESC");
        let (mut x, mut width) = (13.0, 296);
        if view == 2 {
            let ob = self.shared("ObMT", self.shared("SELMT", 0).round()).round();
            let id: Value = if ob <= 5000 {
                self.call(context, MOVE_OF_MACHINE, &[ob.into()])?
            } else {
                (ob - 5000).into()
            };
            let mut kind = self.call(context, MOVE_TYPE, &[id.clone()])?.round();
            let category = self.call(context, MOVE_CATEGORY, &[id.clone()])?.round();
            let mut power = self.call(context, MOVE_POWER, &[id.clone()])?.round();
            let mut pp = self.call(context, MOVE_PP, &[id])?.round();
            if ob == 5666 {
                kind = 19;
                power = 0;
                pp = 0;
            }
            if count > 0 && kind != 0 {
                self.call(context, TYPE_BADGE, &[kind.into(), 29.into(), 140.into()])?;
                self.sprite(CATEGORY_SPRITE, category, 18.0, 156.0);
            }
            if ob > 0 {
                x = 62.0;
                width = 190;
            }
            let shown = |v: i32| if v == 0 { "--".to_string() } else { v.to_string() };
            self.text(266.0, 136.0, &format!("PB: {}", shown(power)), FONT_SMALL, 1.0, GOLD, Halign::Left);
            self.text(266.0, 154.0, &format!("PP: {}", shown(pp)), FONT_SMALL, 1.0, GOLD, Halign::Left);
        } else if view == 3 {
            let ob = self.shared("ObBall", self.shared("SELBall", 0).round()).round();
            let safari = self.room.instance_list.iter_by_identity(SAFARI).next(&self.room.instance_list).is_some();
            if self.shared("ball_asign", 0).round() == self.shared("SELBall", 0).round() {
                let intro = self.own_string(context, b"txt_descball");
                let end = self.own_string(context, if safari { b"txt_ball_safari" } else { b"txt_ball_battle" });
                text = self.call(context, JOIN_2, &[intro, text, end])?;
                if !safari {
                    width = 220;
                }
            } else if ob > 0 && ob != 14 {
                let intro = self.own_string(context, b"txt_asignaBall");
                text = self.call(context, JOIN_1, &[intro, text])?;
                width = 220;
            }
        } else if view == 4 {
            let safari = self.room.instance_list.iter_by_identity(SAFARI).next(&self.room.instance_list).is_some();
            let image = self.room.instance_list.get(context.this).image_index.get();
            if safari && self.call(context, EVERY, &[image.into(), 60.into()])?.round() < 30 {
                if self.shared("baya_asign", 0).round() != self.shared("SELBaya", 0).round() {
                    text = self.own_string(context, b"txt_asigna");
                } else {
                    let intro = self.own_string(context, b"txt_usa");
                    let key = self.own_string(context, b"txt_tecla_safari");
                    text = self.call(context, JOIN_1, &[intro, key])?;
                }
            }
        }
        let wrapped = self.call_string(context, WRAP, &[text, width.into(), FONT_SMALL.into()])?;
        self.menu_string(x, 133.0, wrapped, FONT_SMALL, 1.0, TEXT, Halign::Left);
        Ok(())
    }

    /// Whether the chosen Pokémon can learn the machine in row `i`, kept where the game keeps it.
    fn can_learn(&mut self, context: &Context, i: i32, ob: i32) -> gml::Result<bool> {
        let mut known = self.own(context, "AprendizajeCache", i);
        if known.clone().round() == -1 {
            let pokemon = self.shared("pokesel", 0).round();
            if self.shared("pkmn1", pokemon).round() <= 0 {
                return Ok(true)
            }
            let species = self.shared("indexpkmn", pokemon);
            if ob > 0 && ob < 5000 {
                let attack = self.call(context, MOVE_OF_MACHINE, &[ob.into()])?;
                known = self.call(context, LEARNS_MACHINE, &[species, attack, 1.into()])?;
            } else if ob > 5000 && ob <= 5866 {
                known = self.call(context, LEARNS_RECORD, &[species, (ob - 5000).into()])?;
            } else {
                return Ok(true)
            }
            if let Some(id) = self.compiler.find_field_id(b"AprendizajeCache") {
                let mut fields = self.room.instance_list.get(context.this).fields.borrow_mut();
                match fields.get_mut(&id) {
                    Some(field) => field.set(i as u32, known.clone()),
                    None => {
                        fields.insert(id, Field::new(i as u32, known.clone()));
                    },
                }
            }
        }
        Ok(known.round() != 0)
    }
}
