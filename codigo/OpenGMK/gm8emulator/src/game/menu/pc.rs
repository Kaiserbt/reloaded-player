//! The boxes of the PC, drawn again. The game draws the menu after its buttons, so everything is drawn
//! in its place. The slots, the buttons and the marks of the boxes stay where the mouse looks for them,
//! and each box keeps the wallpaper chosen by the player.

use super::*;

pub(super) const PC: usize = 9459;
/// The menu, and the drawing of its buttons and marks.
const SCRIPTS: [(usize, u64); 4] = [
    (PC, 0x807cbf5b0b84c393),
    (9466, 0x3614b31e2168eba7),
    (9475, 0x2c28099e7dd4aa28),
    (9480, 0x30ba59bc178263dc),
];

const POKEMON_NAME: usize = 6662;
const ITEM_NAME: usize = 6661;
const IS_SHINY: usize = 6130;

/// Objects: the two buttons, the two arrows and the marks of the boxes.
const CLOSE: i32 = 44;
const TEAM: i32 = 45;
const NEXT: i32 = 46;
const PREVIOUS: i32 = 47;
const MARK: i32 = 1391;

const BALLS: i32 = 63;
const SEXES: i32 = 835;
const SHINY: i32 = 1451;
const TOUCH_MODE: i32 = 3898;

/// The value of `PKMN` when the mouse is on the name of the box.
const TITLE: i32 = 100;
const LOCK: i32 = rgb(255, 96, 110);
/// Script of the mod that tells which Pokémon can't be taken out because of the rules of the run.
const LOCKED: &[u8] = b"NetRgBloq";
/// Second index of the game's arrays.
const ROW: i32 = 32000;

impl Game {
    pub(super) fn pc(&mut self, context: &mut Context) -> gml::Result<bool> {
        let unchanged = SCRIPTS.iter().all(|&(id, expected)| {
            self.assets.scripts.get_asset(id as i32).map_or(false, |s| hash(s.source.as_ref()) == expected)
        });
        if !unchanged {
            return Ok(false)
        }
        let saved = (self.draw_valign, self.draw_alpha);
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let result = self.draw_pc(context);
        (self.draw_valign, self.draw_alpha) = saved;
        // as the game leaves them
        self.draw_font_id = FONT_SMALL;
        self.draw_halign = Halign::Right;
        result.map(|()| true)
    }

    pub(super) fn value(&self, instance: usize, name: &[u8]) -> i32 {
        self.field(instance, name, 0).map_or(0, |v| v.round())
    }

    pub(super) fn all_of(&self, object: i32) -> Vec<usize> {
        let mut iter = self.room.instance_list.iter_by_identity(object);
        std::iter::from_fn(|| iter.next(&self.room.instance_list)).collect()
    }

    pub(super) fn place(&self, instance: usize) -> (f64, f64) {
        let instance = self.room.instance_list.get(instance);
        (f64::from(instance.x.get()), f64::from(instance.y.get()))
    }

    fn pc_icon(&mut self, context: &Context, pokemon: i32, x: f64, y: f64) -> gml::Result<()> {
        if pokemon == 0 {
            return Ok(())
        }
        let blend = if pokemon < 0 { self.call(context, EGG_PICTURE, &[pokemon.into()])?.round() } else { -1 };
        self.call(context, POKEMON_ICON, &[pokemon.into(), x.into(), y.into(), 1.into(), blend.into(), 1.into()])?;
        Ok(())
    }

    fn padlock(&mut self, x: f64, y: f64) {
        self.box_shape(x - 3.6, y - 4.6, 7.2, 8.6, 1.8, BACK);
        self.ring(x, y - 1.2, 2.4, 1.2, LOCK);
        self.box_shape(x - 2.8, y - 0.9, 5.6, 4.2, 0.8, LOCK);
    }

    /// Which of these slots hold a Pokémon that has to stay in the PC (mods since v10.47).
    fn locked_slots(&mut self, context: &Context, current: i32, inside: &[i32]) -> gml::Result<Vec<bool>> {
        let mut locked = vec![false; inside.len()];
        let script = self.assets.scripts.iter().position(|s| s.as_ref().map_or(false, |s| s.name.as_ref() == LOCKED));
        let Some(script) = script.filter(|_| current > 0) else { return Ok(locked) };
        for (i, pokemon) in inside.iter().enumerate().filter(|(_, p)| **p > 0) {
            let at = (current * ROW + i as i32) as u32;
            let caught = self.number(b"boxinfo15", at);
            let nature = self.number(b"boxinfo13", at);
            locked[i] = self.call(context, script, &[(*pokemon).into(), caught.into(), nature.into()])?.is_truthy();
        }
        Ok(locked)
    }

    fn draw_pc(&mut self, context: &mut Context) -> gml::Result<()> {
        let this = context.this;
        let current = self.number(b"CAJA", 0).max(0);
        let selected = self.value(this, b"PKMN");
        let held = self.value(this, b"pkmnC");
        let marked = match self.global(b"mod_vs", 0) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s.as_ref()).into_owned(),
            _ => String::new(),
        };
        // some Pokémon are shown as shiny by the mod
        let shown = |pokemon: i32| if marked.contains(&format!("|{}|", pokemon)) { pokemon + 1000 } else { pokemon };

        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);

        // the box, with its wallpaper as the player chose it
        let wallpaper = self.number(b"CAJA_POKEMON", 0);
        self.sprite(wallpaper, 0, 138.0, 17.0);
        self.box_shape(153.0, 16.0, 125.0, 23.0, 0.0, BACK);

        let slots: Vec<(f64, f64, f64, f64)> = if current == 0 {
            (0..6).map(|i| (149.0 + 48.0 * f64::from(i % 3), 66.0 + 32.0 * f64::from(i / 3), 35.0, 27.0)).collect()
        } else {
            (0..30).map(|i| (138.0 + 26.0 * f64::from(i % 6), 43.0 + 23.0 * f64::from(i / 6), 24.0, 21.0)).collect()
        };
        let inside: Vec<i32> = (0..slots.len() as i32)
            .map(|i| {
                if current > 0 {
                    return self.number(b"boxpkmn", (current * ROW + i) as u32)
                }
                let seen = self.number(b"indexpkmn", i as u32);
                if seen > 0 { seen } else { self.number(b"pkmn1", i as u32) }
            })
            .collect();
        // the slot under the mouse is filled: icons are bigger than their slot and would cut a frame
        if let Some(&(x, y, w, h)) = usize::try_from(selected - 1).ok().and_then(|i| slots.get(i)) {
            self.box_shape(x, y, w, h, 5.0, if held != 0 { SWAP } else { GOLD });
        }
        for (i, &(x, y, w, h)) in slots.iter().enumerate() {
            self.pc_icon(context, shown(inside[i]), (x + w / 2.0).floor(), (y + h / 2.0).floor())?;
        }
        let locked = self.locked_slots(context, current, &inside)?;
        for (&(x, y, w, h), _) in slots.iter().zip(&locked).filter(|(_, locked)| **locked) {
            self.padlock(x + w - 4.0, y + h - 4.0);
        }

        // buttons
        for (object, active) in [(TEAM, current == 0), (CLOSE, false)] {
            for button in self.all_of(object) {
                let (x, y) = self.place(button);
                let over = self.value(button, b"SEL") != 0;
                let fill = if over || active { PANEL_SELECTED } else { BUTTON };
                self.panel(x - 35.0, y - 7.0, 70.0, 15.0, 5.0, fill, if over { GOLD } else { EDGE }, 0.75);
                if let Some(Value::Str(label)) = self.field(button, b"txt", 0) {
                    self.centred(x, y + 0.5, label, 58.0, 0.85, if over { PICKED } else { TEXT });
                }
            }
        }
        for (object, side) in [(PREVIOUS, -1.0), (NEXT, 1.0)] {
            for button in self.all_of(object) {
                let (x, y) = self.place(button);
                let over = self.value(button, b"SEL") != 0;
                let (fill, edge) = if over { (PANEL_SELECTED, GOLD) } else { (BUTTON, EDGE) };
                self.panel(x - 5.0, y - 7.0, 10.0, 14.0, 3.0, fill, edge, 0.75);
                self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
                for (dx, dy) in [(2.0 * side, 0.0), (-1.5 * side, -3.5), (-1.5 * side, 3.5)] {
                    self.renderer.vertex_2d(x + dx, y + dy, 0.0, 0.0, if over { GOLD } else { TEXT }, 1.0);
                }
                self.renderer.draw_primitive_2d();
            }
        }

        // one mark for each box; pointing at one shows its name
        let mut named = current;
        for mark in self.all_of(MARK) {
            let (x, y) = self.place(mark);
            let number = self.value(mark, b"index");
            let over = self.value(mark, b"SEL") != 0;
            if over {
                named = number;
            }
            let colour = if number == current { GOLD } else if over { SWAP } else { mix(DIM, BACK, 0.45) };
            self.box_shape(x, y, 4.0, 2.25, 0.75, colour);
        }

        // name of the box, which the player can change by clicking on it
        let edge = if selected == TITLE && current > 0 { GOLD } else { EDGE };
        self.panel(155.0, 18.0, 120.0, 19.0, 6.0, PANEL, edge, 0.75);
        let title = if named == 0 { self.field(this, b"txt_team", 0) } else { self.global(b"boxname", named as u32) };
        if let Some(Value::Str(title)) = title {
            self.centred(215.0, 27.5, title, 106.0, 1.0, if named == current { TEXT } else { SWAP });
        }
        let used = inside.iter().filter(|p| **p != 0).count();
        self.text(315.0, 162.0, &format!("{}/{}", used, slots.len()), FONT_SMALL, 0.75, DIM, Halign::Right);

        self.pc_card(context, current, selected, held)?;
        if usize::try_from(selected - 1).ok().and_then(|i| locked.get(i)) == Some(&true) && self.value(this, b"PK") != 0 {
            self.box_shape(12.0, 93.0, 102.0, 11.0, 4.0, BACK);
            self.padlock(19.0, 98.8);
            self.text(67.0, 93.2, "No puede salir", FONT_SMALL, 0.8, LOCK, Halign::Middle);
        }

        if self.number(b"touch_control", 0) != 0 {
            let mode = self.value(this, b"click_to_move");
            self.sprite(TOUCH_MODE, mode, 126.0, 28.0);
        }
        // the one being moved goes with the mouse
        if held != 0 {
            let (x, y) = self.get_mouse_in_room();
            self.pc_icon(context, held, x.into(), y.into())?;
        }
        Ok(())
    }

    /// The Pokémon under the mouse, big, and what it carries.
    fn pc_card(&mut self, context: &Context, current: i32, selected: i32, held: i32) -> gml::Result<()> {
        let this = context.this;
        self.panel(6.0, 6.0, 114.0, 168.0, 7.0, PANEL, EDGE, 0.5);
        let pokemon = self.value(this, b"PK");
        let count = if current == 0 { 6 } else { 30 };
        if !(1..=count).contains(&selected) || pokemon == 0 {
            self.box_shape(10.0, 10.0, 106.0, 96.0, 6.0, PANEL_EMPTY);
            self.ring(63.0, 58.0, 33.0, 31.0, PANEL);
            if held != 0 {
                self.pc_icon(context, held, 63.0, 58.0)?;
                let own_name = match self.field(this, b"infoC", 5) {
                    Some(Value::Str(s)) => s,
                    _ => gml::String::from(""),
                };
                let name = if held > 0 && own_name.as_ref().is_empty() {
                    self.call_string(context, POKEMON_NAME, &[held.into()])?
                } else {
                    own_name
                };
                self.centred(63.0, 118.0, name, 98.0, 1.0, TEXT);
                self.text(63.0, 129.0, "Elige dónde dejarlo", FONT_SMALL, 0.8, DIM, Halign::Middle);
            } else {
                self.text(63.0, 129.0, "Señala un Pokémon", FONT_SMALL, 0.8, DIM, Halign::Middle);
            }
            return Ok(())
        }

        let slot = selected - 1;
        let at = if current == 0 { slot * ROW } else { current * ROW + slot };
        let (name, ball, sex) = if current == 0 {
            let name = self.call_string(context, NAME_IN_PARTY, &[1.into(), slot.into()])?;
            (name, self.number(b"info", at as u32), self.number(b"pkmnsex1", slot as u32))
        } else {
            let name = self.call_string(context, NAME_IN_PARTY, &[3.into(), slot.into(), current.into()])?;
            (name, self.number(b"boxinfo0", at as u32), self.number(b"boxpkmnsex", at as u32))
        };
        let (level, item) = (self.value(this, b"NV"), self.value(this, b"OB"));
        let (first, second) = if pokemon > 0 {
            let first = self.call(context, TYPE_1, &[pokemon.into()])?.round();
            (first, self.call(context, TYPE_2, &[pokemon.into()])?.round())
        } else {
            (0, 0)
        };

        let main = if first > 0 { self.call(context, TYPE_COLOUR, &[first.into()])?.round() } else { EDGE };
        self.box_shape(10.0, 10.0, 106.0, 96.0, 6.0, mix(main, PANEL, 0.62));
        self.ring(63.0, 58.0, 33.0, 31.0, mix(main, PANEL, 0.3));
        self.big_picture(this, 63.0, 58.0, 102.0, 92.0);
        if level != 0 {
            self.sprite(BALLS, ball, 20.0, 19.0);
        }
        if pokemon > 0 && self.call(context, IS_SHINY, &[pokemon.into()])?.is_truthy() {
            self.sprite(SHINY, 0, 103.0, 14.0);
        }

        let full = f64::from(self.text_width(name.clone(), FONT_NAMES)).max(1.0);
        let size = (62.0 / full).min(1.2);
        self.menu_string(12.0, 117.0 - 8.0 * size, name, FONT_NAMES, size, TEXT, Halign::Left);
        if pokemon > 0 {
            self.sprite(SEXES, sex, (15.0 + full * size).round(), 113.0);
        }
        if level != 0 {
            self.text(114.0, 110.5, &format!("Nv {}", level), FONT_SMALL, 0.9, DIM, Halign::Right);
        }
        let kinds: Vec<i32> = [first, second].into_iter().filter(|k| *k > 0).collect();
        for (i, kind) in kinds.into_iter().enumerate() {
            let x = 10.0 + 54.0 * i as f64;
            let colour = self.call(context, TYPE_COLOUR, &[kind.into()])?.round();
            let label = self.call_string(context, TYPE_NAME, &[kind.into()])?;
            self.box_shape(x, 128.0, 52.0, 12.0, 5.0, mix(colour, 0, 0.15));
            self.centred(x + 26.0, 134.0, label, 46.0, 0.85, TEXT);
        }

        self.panel(10.0, 147.0, 106.0, 20.0, 5.0, PANEL_EMPTY, EDGE, 0.5);
        if item != 0 {
            self.call(context, ITEM_ICON, &[item.into(), 21.into(), 157.into(), 1.into()])?;
            let name = self.call_string(context, ITEM_NAME, &[item.into()])?;
            self.centred(72.0, 157.0, name, 80.0, 0.9, TEXT);
        } else {
            self.text(63.0, 151.0, "Sin objeto", FONT_SMALL, 0.8, DIM, Halign::Middle);
        }
        Ok(())
    }

    /// Small text with its middle at a point, made smaller if it is wider than `width`.
    fn centred(&mut self, x: f64, y: f64, text: gml::String, width: f64, size: f64, colour: i32) {
        let full = f64::from(self.text_width(text.clone(), FONT_SMALL)).max(1.0);
        let size = (width / full).min(size);
        self.menu_string(x, y - 7.3 * size, text, FONT_SMALL, size, colour, Halign::Middle);
    }
}
