//! Reloaded Player: menus of the game drawn again, with a modern look. Only the drawing is replaced:
//! keys, mouse and everything they do are still the game's own code. A menu is only replaced while its
//! original drawing script is unchanged, so that a mod that changes it keeps its own look.

mod bag;
mod battle;
mod choices;
mod messages;
mod modes;
pub mod panel;
mod pc;
mod pokedex;
mod screens;
mod search;
mod stores;
mod touch;
mod trainer;
mod versus;
mod windows;

use crate::{
    game::{draw::Halign, draw::Valign, Game, GetAsset},
    gml::{self, Context, Value},
    math::Real,
    render::PrimitiveType,
};

/// Drawing scripts of the party menu: the menu itself and each of its six boxes.
const PARTY: usize = 9416;
const PARTY_SLOT: usize = 9436;
const PARTY_HASH: u64 = 0xd9d5bec56ab8d531;
const PARTY_SLOT_HASH: u64 = 0xfb1290b25fc56b85;

/// Scripts of the game used to get names, types and icons.
const IS_BATTLE: usize = 6413;
const NAME_IN_PARTY: usize = 6283;
const POKEMON_ICON: usize = 5903;
const ITEM_ICON: usize = 5962;
const TYPE_1: usize = 10156;
const TYPE_2: usize = 10157;
const TYPE_COLOUR: usize = 10124;
const TYPE_NAME: usize = 10125;
const EGG_PICTURE: usize = 5360;

/// Objects of the game.
const CONTROL: i32 = 3;
const PARTY_BOX: i32 = 35;

const FONT_NAMES: i32 = 1;
const FONT_SMALL: i32 = 3;

/// Colours are 0xBBGGRR, as in the game.
const fn rgb(r: i32, g: i32, b: i32) -> i32 {
    r | (g << 8) | (b << 16)
}
const BACK: i32 = rgb(19, 22, 34);
const PANEL: i32 = rgb(31, 36, 56);
const PANEL_SELECTED: i32 = rgb(46, 56, 92);
const PANEL_EMPTY: i32 = rgb(24, 28, 43);
const PANEL_DISABLED: i32 = rgb(58, 30, 40);
const EDGE: i32 = rgb(52, 58, 80);
const GOLD: i32 = rgb(255, 205, 80);
const SWAP: i32 = rgb(90, 220, 255);
const TEXT: i32 = rgb(240, 242, 248);
const DIM: i32 = rgb(172, 180, 206);
const PICKED: i32 = rgb(255, 236, 170);
const BUTTON: i32 = rgb(58, 66, 98);
const HP_GOOD: i32 = rgb(78, 214, 120);
const HP_HALF: i32 = rgb(240, 196, 60);
const HP_LOW: i32 = rgb(232, 74, 74);

fn hash(source: &[u8]) -> u64 {
    source.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// What is known about a Pokémon of the party.
struct Member {
    slot: usize,
    pokemon: i32,
    name: gml::String,
    level: i32,
    hp: i32,
    max_hp: i32,
    sex: i32,
    status: i32,
    item: i32,
}

impl Game {
    /// Draws `script` in Rust if it is one of the menus. False: the game's script has to run.
    pub fn modern_menu(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        if !self.modern_menus {
            return Ok(false)
        }
        if script == search::MODAL {
            return Ok(self.panel_between(context)?
                || self.search_window(context)?
                || self.message_window(context)?
                || self.choice_window(context)?
                || self.other_window(context)?)
        }
        if script == windows::SIGN {
            return self.sign_text(context)
        }
        if script == touch::TOUCH {
            return self.touch_controls(context)
        }
        if script == versus::VERSUS {
            return self.versus(context)
        }
        if script == battle::LEFT || script == battle::RIGHT {
            return self.battle(script, context)
        }
        if messages::SCRIPTS.iter().any(|s| s.0 == script) {
            return self.battle_extra(script, context)
        }
        if script == pc::PC {
            return self.pc(context)
        }
        if pokedex::SCRIPTS.iter().any(|s| s.0 == script) {
            return self.pokedex(script, context)
        }
        if stores::SCRIPTS.iter().any(|s| s.0 == script) {
            return self.store(script, context)
        }
        if screens::SCRIPTS.iter().any(|s| s.0 == script) {
            return self.screen(script, context)
        }
        if trainer::SCRIPTS.iter().any(|s| s.0 == script) {
            return self.trainer(script, context)
        }
        if script != PARTY && script != PARTY_SLOT {
            return self.bag(script, context)
        }
        let unchanged = |id: usize, expected: u64| {
            self.assets.scripts.get_asset(id as i32).map_or(false, |s| hash(s.source.as_ref()) == expected)
        };
        if !unchanged(PARTY, PARTY_HASH) || !unchanged(PARTY_SLOT, PARTY_SLOT_HASH) {
            return Ok(false)
        }
        // what the game had set is put back afterwards
        let saved = (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha);
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let result = if script == PARTY { self.draw_party(context) } else { self.party_box_state(context) };
        (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha) = saved;
        result.map(|()| true)
    }

    fn field(&self, instance: usize, name: &[u8], index: u32) -> Option<Value> {
        let id = self.compiler.find_field_id(name)?;
        self.room.instance_list.get(instance).fields.borrow().get(&id).and_then(|f| f.get(index))
    }

    fn global(&self, name: &[u8], index: u32) -> Option<Value> {
        let id = self.compiler.find_field_id(name)?;
        self.globals.fields.get(&id).and_then(|f| f.get(index))
    }

    fn number(&self, name: &[u8], index: u32) -> i32 {
        self.global(name, index).map_or(0, |v| v.round())
    }

    fn call(&mut self, context: &Context, script: usize, args: &[Value]) -> gml::Result<Value> {
        let Some(Some(s)) = self.assets.scripts.get(script) else { return Ok(Value::from(0)) };
        let instructions = s.compiled.clone();
        let mut values: [Value; 16] = Default::default();
        for (from, to) in args.iter().zip(values.iter_mut()) {
            *to = from.clone();
        }
        let mut new_context = Context::copy_with_args(context, values, args.len());
        self.execute(&instructions, &mut new_context)?;
        Ok(new_context.return_value)
    }

    /// The game has a second layout for this menu, in two columns, moved with other keys.
    fn party_grid(&mut self, context: &Context) -> gml::Result<bool> {
        let mut iter = self.room.instance_list.iter_by_identity(CONTROL);
        let Some(control) = iter.next(&self.room.instance_list) else { return Ok(true) };
        let room = self.field(control, b"room_actual", 0).unwrap_or_else(|| Value::from(0));
        let battle = self.call(context, IS_BATTLE, &[room])?.is_truthy();
        let name: &[u8] = if battle { b"bck_pkmn_menu_battle" } else { b"bck_pkmn_menu" };
        Ok(self.number(name, 0) % 2 == 0)
    }

    /// The boxes aren't drawn, but the game's drawing also chooses the picture each one is on.
    fn party_box_state(&mut self, context: &Context) -> gml::Result<()> {
        let number = self.field(context.this, b"number", 0).map_or(-1, |v| v.round());
        if number < 0 || !self.field(context.this, b"START", 0).map_or(false, |v| v.is_truthy()) {
            return Ok(())
        }
        let chosen = self.number(b"pokesel", 0) == number;
        let mut iter = self.room.instance_list.iter_by_identity(37);
        let swapping = iter
            .next(&self.room.instance_list)
            .and_then(|i| self.field(i, b"SEL", 0))
            .map_or(false, |v| v.round() == number);
        let item_mode = matches!(self.number(b"objpk", 0), 1 | 2);
        let useless = item_mode && !self.field(context.this, b"POSIBLE", 0).map_or(false, |v| v.is_truthy());
        let image = if useless {
            2 + i32::from(chosen)
        } else if swapping {
            4 + i32::from(chosen)
        } else {
            i32::from(chosen)
        };
        self.room.instance_list.get(context.this).image_index.set(Real::from(image));
        Ok(())
    }

    fn draw_party(&mut self, context: &mut Context) -> gml::Result<()> {
        let selected = self.number(b"pokesel", 0);
        let swapping = self.field(context.this, b"SEL", 0).map_or(-1, |v| v.round());
        let prompt = match self.field(context.this, b"str", 0) {
            Some(Value::Str(s)) => s,
            _ => "".into(),
        };

        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);

        // the six boxes, and what each one knows
        let mut boxes = Vec::new();
        let mut iter = self.room.instance_list.iter_by_identity(PARTY_BOX);
        while let Some(handle) = iter.next(&self.room.instance_list) {
            boxes.push(handle);
        }
        let mut members = Vec::new();
        for handle in boxes {
            let number = self.field(handle, b"number", 0).map_or(-1, |v| v.round());
            if !(0..6).contains(&number) || !self.field(handle, b"START", 0).map_or(false, |v| v.is_truthy()) {
                continue
            }
            let n = number as u32;
            let name = match self.call(context, NAME_IN_PARTY, &[Value::from(1), Value::from(number)])? {
                Value::Str(s) => s,
                v => v.repr(),
            };
            let offset = |game: &Self, field: &[u8]| game.field(handle, field, 0).map_or(0.0, |v| f64::from(v));
            let (dx, dy) = (offset(self, b"offsetX"), offset(self, b"offsetY"));
            let usable = !matches!(self.number(b"objpk", 0), 1 | 2)
                || self.field(handle, b"POSIBLE", 0).map_or(false, |v| v.is_truthy());
            let member = Member {
                slot: n as usize,
                pokemon: self.number(b"indexpkmn", n),
                name,
                level: self.number(b"indexnivel", n),
                hp: self.number(b"PS_1", n),
                max_hp: self.field(handle, b"PSMAX", 0).map_or(0, |v| v.round()),
                sex: self.number(b"pkmnsex1", n),
                status: self.number(b"STD1", n),
                item: self.number(b"objpoke1", n),
            };
            members.push((member, dx, dy, usable, self.number(b"pkmn1", n)));
        }

        if self.party_grid(context)? {
            self.draw_party_grid(context, &members)?;
            self.party_way_out(selected, prompt);
            return Ok(())
        }

        for slot in 0..6 {
            let top = 9.0 + 24.0 * slot as f64;
            let found = members.iter().position(|m| m.0.slot == slot);
            let chosen = selected == slot as i32;
            let fill = match found {
                None => PANEL_EMPTY,
                Some(i) if !members[i].3 => PANEL_DISABLED,
                Some(_) if chosen => PANEL_SELECTED,
                Some(_) => PANEL,
            };
            let edge = if swapping == slot as i32 { SWAP } else if chosen { GOLD } else { EDGE };
            let thick = if chosen || swapping == slot as i32 { 1.5 } else { 0.5 };
            self.panel(123.0, top, 190.0, 22.0, 5.0, fill, edge, thick);
            let Some(i) = found else {
                self.text(218.0, top + 5.0, "Vacío", FONT_SMALL, 1.0, DIM, Halign::Middle);
                continue
            };
            let (m, dx, dy, _, state) = &members[i];
            let (dx, dy, state) = (*dx, *dy, *state);
            let y = 20.0 + 24.0 * slot as f64;
            // as the game chooses them: marked Pokémon have 1000 more, eggs ask which picture to use
            let marked = match self.global(b"mod_vs", 0) {
                Some(Value::Str(s)) => String::from_utf8_lossy(s.as_ref()).contains(&format!("|{}|", m.pokemon)),
                _ => false,
            };
            let pokemon = m.pokemon + if marked { 1000 } else { 0 };
            let shape = if m.pokemon > 0 { -1 } else { self.call(context, EGG_PICTURE, &[m.pokemon.into()])?.round() };
            self.call(
                context,
                POKEMON_ICON,
                &[pokemon.into(), (137.0 + dx).into(), (y + dy).into(), 1.into(), shape.into(), 1.into()],
            )?;
            self.menu_string(153.0, top + 0.5, m.name.clone(), FONT_NAMES, 1.0, TEXT, Halign::Left);
            let width = f64::from(self.text_width(m.name.clone(), FONT_NAMES));
            self.text(309.0, top + 0.5, &format!("Nv {}", m.level), FONT_SMALL, 1.0, DIM, Halign::Right);
            if state > 0 {
                self.sprite(835, m.sex, 158.0 + width, top + 7.0);
                self.hp_bar(153.0, top + 15.0, 88.0, m.hp, m.max_hp);
                self.text(309.0, top + 9.5, &format!("{}/{}", m.hp, m.max_hp), FONT_SMALL, 1.0, TEXT, Halign::Right);
                if m.status != 0 {
                    self.sprite(49, m.status, 262.0, top + 6.0);
                }
                if m.item != 0 {
                    self.call(context, ITEM_ICON, &[m.item.into(), 253.0.into(), (top + 15.0).into(), 1.into()])?;
                }
            }
            if self.number(b"actual1", 0) == slot as i32 {
                let ball = self.number(b"info", (slot as u32) * 32000);
                self.sprite(2634, ball, 170.0 + width, top + 7.0);
            }
        }

        // the chosen one, big
        self.panel(6.0, 9.0, 112.0, 142.0, 7.0, PANEL, EDGE, 0.5);
        if let Some((m, ..)) = members.iter().find(|m| m.0.slot as i32 == selected) {
            let (first, second) = if m.pokemon > 0 {
                let a = self.call(context, TYPE_1, &[m.pokemon.into()])?.round();
                let b = self.call(context, TYPE_2, &[m.pokemon.into()])?.round();
                (a, b)
            } else {
                (0, 0)
            };
            let main = if first > 0 { self.call(context, TYPE_COLOUR, &[first.into()])?.round() } else { EDGE };
            self.box_shape(10.0, 13.0, 104.0, 86.0, 6.0, mix(main, PANEL, 0.62));
            self.ring(62.0, 56.0, 33.0, 31.0, mix(main, PANEL, 0.3));
            self.big_picture(context.this, 62.0, 56.0, 100.0, 84.0);
            let name = m.name.clone();
            let size = (70.0 / f64::from(self.text_width(name.clone(), FONT_NAMES)).max(1.0)).min(1.5);
            self.menu_string(12.0, 101.0, name, FONT_NAMES, size, TEXT, Halign::Left);
            let level = format!("Nv {}", m.level);
            let (hp, max_hp) = (m.hp, m.max_hp);
            let alive = self.number(b"pkmn1", m.slot as u32) > 0;
            for (i, kind) in [first, second].into_iter().filter(|k| *k > 0).enumerate() {
                let x = 10.0 + 53.0 * i as f64;
                let colour = self.call(context, TYPE_COLOUR, &[kind.into()])?.round();
                let label = match self.call(context, TYPE_NAME, &[kind.into()])? {
                    Value::Str(s) => s,
                    v => v.repr(),
                };
                self.box_shape(x, 119.0, 51.0, 11.0, 5.0, mix(colour, 0, 0.15));
                self.menu_string(x + 25.5, 117.5, label, FONT_SMALL, 1.0, TEXT, Halign::Middle);
            }
            self.text(112.0, 103.0, &level, FONT_SMALL, 1.0, DIM, Halign::Right);
            if alive {
                self.text(12.0, 132.0, "PS", FONT_SMALL, 1.0, rgb(255, 190, 70), Halign::Left);
                self.hp_bar(24.0, 135.0, 88.0, hp, max_hp);
                self.text(112.0, 138.0, &format!("{}/{}", hp, max_hp), FONT_SMALL, 1.0, TEXT, Halign::Right);
            }
        }

        self.party_way_out(selected, prompt);
        Ok(())
    }

    /// What has to be chosen and the button to leave.
    fn party_way_out(&mut self, selected: i32, prompt: gml::String) {
        self.menu_string(8.0, 158.0, prompt, FONT_NAMES, 1.0, TEXT, Halign::Left);
        let out = selected == 6;
        let edge = if out { GOLD } else { EDGE };
        let fill = if out { PANEL_SELECTED } else { BUTTON };
        self.panel(247.0, 155.0, 66.0, 18.0, 7.0, fill, edge, if out { 1.5 } else { 0.5 });
        // the word "Salir" is written over it by the game
    }

    /// The picture of the chosen Pokémon (the game loads it in global.SPRITE_POKEMON), centred in a box.
    fn big_picture(&mut self, control: usize, x: f64, y: f64, width: f64, height: f64) {
        let id = self.number(b"SPRITE_POKEMON", 0);
        let frame = self.field(control, b"IMAGE_INDEX", 0).map_or(0, |v| v.round());
        self.picture(id, frame, x, y, width, height);
    }

    /// A picture of the game as big as it fits in a box, without its empty edges.
    fn picture(&mut self, id: i32, frame: i32, x: f64, y: f64, width: f64, height: f64) {
        let Some(sprite) = self.assets.sprites.get_asset(id) else { return };
        let (left, right) = (f64::from(sprite.bbox_left), f64::from(sprite.bbox_right) + 1.0);
        let (top, bottom) = (f64::from(sprite.bbox_top), f64::from(sprite.bbox_bottom) + 1.0);
        // steps of half a pixel stay even when the menu is drawn six times bigger
        let fit = (width / (right - left)).min(height / (bottom - top)).min(1.5);
        let scale = if fit >= 1.0 { (fit * 2.0).floor() / 2.0 } else { fit };
        let (ox, oy) = (f64::from(sprite.origin_x), f64::from(sprite.origin_y));
        let at_x = (x - ((left + right) / 2.0 - ox) * scale).round();
        let at_y = (y - ((top + bottom) / 2.0 - oy) * scale).round();
        if let Some(atlas) = sprite.get_atlas_ref(frame) {
            self.renderer.draw_sprite(atlas, at_x, at_y, scale, scale, 0.0, 0xffffff, 1.0);
        }
    }

    fn sprite(&mut self, id: i32, frame: i32, x: f64, y: f64) {
        if let Some(atlas) = self.assets.sprites.get_asset(id).and_then(|s| s.get_atlas_ref(frame)) {
            self.renderer.draw_sprite(atlas, x, y, 1.0, 1.0, 0.0, 0xffffff, 1.0);
        }
    }

    fn text_width(&mut self, string: gml::String, font: i32) -> i32 {
        self.draw_font_id = font;
        self.get_string_size(string, None, None).0
    }

    fn text(&mut self, x: f64, y: f64, text: &str, font: i32, size: f64, colour: i32, align: Halign) {
        let encoded = self.encode_str_maybe(text).map(|s| s.into_owned()).unwrap_or_else(|| text.as_bytes().to_vec());
        self.menu_string(x, y, encoded.as_slice().into(), font, size, colour, align);
    }

    /// Text with a soft shadow.
    fn menu_string(&mut self, x: f64, y: f64, string: gml::String, font: i32, size: f64, colour: i32, align: Halign) {
        self.menu_string_faded(x, y, string, font, size, colour, align, 1.0);
    }

    fn menu_string_faded(
        &mut self,
        x: f64,
        y: f64,
        string: gml::String,
        font: i32,
        size: f64,
        colour: i32,
        align: Halign,
        alpha: f64,
    ) {
        self.draw_font_id = font;
        self.draw_halign = align;
        let shadow = rgb(8, 9, 16);
        for (offset, c) in [(0.5, shadow), (0.0, colour)] {
            self.draw_string(
                Real::from(x + offset),
                Real::from(y + offset),
                string.clone(),
                None,
                None,
                Real::from(size),
                Real::from(size),
                Real::from(0.0),
                Some((c, c, c, c)),
                Real::from(alpha),
            );
        }
    }

    fn hp_bar(&mut self, x: f64, y: f64, width: f64, hp: i32, max: i32) {
        self.box_shape(x, y, width, 4.0, 2.0, EDGE);
        if max > 0 && hp > 0 {
            let share = (f64::from(hp) / f64::from(max)).min(1.0);
            let colour = if share >= 0.5 { HP_GOOD } else if share > 0.15 { HP_HALF } else { HP_LOW };
            self.box_shape(x, y, (width * share).max(4.0), 4.0, 2.0, colour);
        }
    }

    fn panel(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, fill: i32, edge: i32, thick: f64) {
        self.box_shape(x, y, w, h, radius, edge);
        self.box_shape(x + thick, y + thick, w - 2.0 * thick, h - 2.0 * thick, radius - thick, fill);
    }

    /// A filled box with round corners.
    fn box_shape(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, colour: i32) {
        self.box_alpha(x, y, w, h, radius, colour, 1.0);
    }

    fn box_alpha(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, colour: i32, alpha: f64) {
        if radius <= 0.0 {
            self.renderer.draw_rectangle(x, y, x + w - 1.0, y + h - 1.0, colour, alpha);
            return
        }
        let edge = round_edge(x, y, w, h, radius);
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        for pair in edge.windows(2) {
            for (px, py) in [(x + w / 2.0, y + h / 2.0), pair[0], pair[1]] {
                self.renderer.vertex_2d(px, py, 0.0, 0.0, colour, alpha);
            }
        }
        self.renderer.draw_primitive_2d();
    }

    fn ring(&mut self, x: f64, y: f64, outer: f64, inner: f64, colour: i32) {
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        let at = |radius: f64, step: i32| {
            let a = f64::from(step) / 48.0 * std::f64::consts::TAU;
            (x + radius * a.cos(), y + radius * a.sin())
        };
        for step in 0..48 {
            let quad = [at(outer, step), at(outer, step + 1), at(inner, step + 1), at(outer, step), at(inner, step + 1), at(inner, step)];
            for (px, py) in quad {
                self.renderer.vertex_2d(px, py, 0.0, 0.0, colour, 1.0);
            }
        }
        self.renderer.draw_primitive_2d();
    }
}

/// The points of a box with round corners; the first one is repeated at the end.
fn round_edge(x: f64, y: f64, w: f64, h: f64, radius: f64) -> Vec<(f64, f64)> {
    let mut edge = Vec::new();
    let corners = [(x + w - radius, y + h - radius), (x + radius, y + h - radius), (x + radius, y + radius), (x + w - radius, y + radius)];
    for (i, (cx, cy)) in corners.into_iter().enumerate() {
        for step in 0..=6 {
            let a = (i as f64 + f64::from(step) / 6.0) * std::f64::consts::FRAC_PI_2;
            edge.push((cx + radius * a.cos(), cy + radius * a.sin()));
        }
    }
    edge.push(edge[0]);
    edge
}

/// `share` of `b` in `a`.
fn mix(a: i32, b: i32, share: f64) -> i32 {
    let part = |shift: i32| {
        let (a, b) = (f64::from((a >> shift) & 0xff), f64::from((b >> shift) & 0xff));
        ((a + (b - a) * share).round() as i32) << shift
    };
    part(0) | part(8) | part(16)
}
