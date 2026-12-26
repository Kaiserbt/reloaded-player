//! The buttons of the touch controls. The icons are the game's, on buttons with the look of the other menus;
//! places, sizes and what each one does stay as they were. In a battle they are drawn here; everywhere else
//! the original drawing runs, and only the pictures that it uses change.

use super::*;

pub(super) const TOUCH: usize = 7573;
const TOUCH_HASH: u64 = 0x1013635675b1eaf1;
/// Where the original drawing starts and ends: what goes around prepares the view and draws the pointer.
const START: &[u8] = b"var compra_venta";
const END: &[u8] = b"if(global.touch_show_mouse";

/// Scripts of the game.
const JOYSTICK: usize = 7574;
const ITEM_FADED: usize = 5968;
const MOVE_TYPE_NOW: usize = 7069;
const MOVE_CLASS: usize = 7072;
const IN_FRONTIER: usize = 7351;

/// Objects.
const OURS: i32 = 0;
const THEIRS: i32 = 4;
const EXPLORER: i32 = 16;
const BATTLE: i32 = 17;
const CAPTURE: i32 = 21;
const MINIGAMES: [i32; 2] = [236, 663];
const BOSS: i32 = 265;
const SAFARI: i32 = 352;
const SAFARI_POKEMON: i32 = 353;
const FRONTIER_BAG: i32 = 1003;
const NO_ORDERS: i32 = 1055;
const AREA: i32 = 1528;

const AREA_ROOM: i32 = 542;

const BUTTONS: i32 = 3897;
const ARROW: i32 = 3896;
const JOYSTICK_PARTS: i32 = 3895;
const JOYSTICK_CROSS: i32 = 3899;
const BIG_TYPES: i32 = 2483;
const CLASS_ROUND: i32 = 2890;
const SAFARI_BALL: i32 = 5;

/// The game's colour for a move that can be used.
const CAN_USE: i32 = rgb(0, 0, 255);
/// What the icons have behind.
const ICON_BACK: i32 = rgb(77, 77, 77);

impl Game {
    pub(super) fn touch_controls(&mut self, context: &mut Context) -> gml::Result<bool> {
        let unchanged = self.assets.scripts.get_asset(TOUCH as i32).map(|s| hash(s.source.as_ref())) == Some(TOUCH_HASH);
        let battle = self.all_of(BATTLE).first().copied();
        let safari = !self.all_of(SAFARI).is_empty();
        if !unchanged {
            return Ok(false)
        }
        if self.number(b"touch_control", 0) == 0
            || (battle.is_none() && !safari)
            || battle.map_or(false, |b| self.value(b, b"TURNOS") != 0)
            || !self.all_of(EXPLORER).is_empty()
            || MINIGAMES.iter().any(|m| !self.all_of(*m).is_empty())
        {
            self.touch_look = true;
            let result = self.call(context, TOUCH, &[]);
            self.touch_look = false;
            return result.map(|_| true)
        }
        let Some(&control) = self.all_of(CONTROL).first() else { return Ok(false) };
        let alpha = self.field(control, b"current_button_alpha", 0).map_or(1.0, f64::from);
        let context = &*context;
        self.inside_view_until(context, TOUCH, START, END, |game| match battle {
            Some(battle) => game.battle_buttons(context, control, battle, alpha),
            None => game.safari_buttons(context, alpha),
        })
    }

    /// A picture of the original drawing of the touch controls. True: it is drawn here with the new look.
    pub fn touch_picture(&mut self, sprite: i32, frame: i32, x: f64, y: f64, scale: f64, angle: f64, alpha: f64) -> bool {
        if !self.touch_look {
            return false
        }
        match (sprite, frame) {
            (BUTTONS, _) => self.pad_button(frame, x, y, alpha),
            (ARROW, _) => self.arrow_button(angle.round() as i32, x, y, alpha),
            (JOYSTICK_PARTS, 0) | (JOYSTICK_CROSS, _) => self.joystick_back(x, y, scale / 2.0, alpha),
            (JOYSTICK_PARTS, _) => {
                let held = self.all_of(CONTROL).first().map_or(false, |&c| self.value(c, b"joystick_activo") != 0);
                self.joystick_stick(x, y, scale / 2.0, held, alpha);
            },
            _ => return false,
        }
        true
    }

    /// One of the game's touch buttons, where the game places it (its middle).
    pub(super) fn touch_button(&mut self, frame: i32, x: f64, y: f64) {
        let alpha = self.global(b"touch_alpha", 0).map_or(1.0, f64::from);
        self.pad_button(frame, x, y, alpha);
    }

    /// An arrow of the touch controls: 0 up, 90 left, 180 down, 270 right.
    pub(super) fn touch_arrow(&mut self, turn: i32, x: f64, y: f64) {
        let alpha = self.global(b"touch_alpha", 0).map_or(1.0, f64::from);
        self.arrow_button(turn, x, y, alpha);
    }

    fn arrow_button(&mut self, turn: i32, x: f64, y: f64, alpha: f64) {
        self.box_alpha(x - 10.0, y - 10.0, 20.0, 20.0, 5.0, BACK, 0.6 * alpha);
        self.outline(x - 10.0, y - 10.0, 20.0, 20.0, 5.0, alpha);
        self.direction(turn, x, y, 4.5, alpha);
    }

    fn direction(&mut self, turn: i32, x: f64, y: f64, size: f64, alpha: f64) {
        let points = match turn {
            0 => [(0.0, -0.8), (-1.0, 0.7), (1.0, 0.7)],
            90 => [(-0.8, 0.0), (0.7, 1.0), (0.7, -1.0)],
            180 => [(0.0, 0.8), (-1.0, -0.7), (1.0, -0.7)],
            _ => [(0.8, 0.0), (-0.7, 1.0), (-0.7, -1.0)],
        };
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        for (dx, dy) in points {
            self.renderer.vertex_2d(x + size * dx, y + size * dy, 0.0, 0.0, TEXT, alpha);
        }
        self.renderer.draw_primitive_2d();
    }

    /// What is between two closed lines with the same number of points.
    fn between(&mut self, outer: &[(f64, f64)], inner: &[(f64, f64)], colour: i32, alpha: f64) {
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        for (a, b) in outer.windows(2).zip(inner.windows(2)) {
            for (x, y) in [a[0], a[1], b[1], a[0], b[1], b[0]] {
                self.renderer.vertex_2d(x, y, 0.0, 0.0, colour, alpha);
            }
        }
        self.renderer.draw_primitive_2d();
    }

    fn outline(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, alpha: f64) {
        let outer = round_edge(x, y, w, h, radius);
        let inner = round_edge(x + 1.0, y + 1.0, w - 2.0, h - 2.0, radius - 1.0);
        self.between(&outer, &inner, mix(EDGE, DIM, 0.55), alpha);
    }

    fn circle(&mut self, x: f64, y: f64, outer: f64, inner: f64, colour: i32, alpha: f64) {
        let around = |radius: f64| -> Vec<(f64, f64)> {
            (0..=48)
                .map(|step| {
                    let a = f64::from(step) / 48.0 * std::f64::consts::TAU;
                    (x + radius * a.cos(), y + radius * a.sin())
                })
                .collect()
        };
        self.between(&around(outer), &around(inner), colour, alpha);
    }

    /// A button with round corners: the icon keeps its place, without the white square around it.
    pub(super) fn pad_button(&mut self, frame: i32, x: f64, y: f64, alpha: f64) {
        let (left, top, w, h) = match frame {
            21 | 22 => (0.0, 0.0, 32.0, 16.0),
            28 => (0.0, 0.0, 16.0, 32.0),
            29 => (16.0, 0.0, 16.0, 32.0),
            _ => (0.0, 0.0, 32.0, 32.0),
        };
        // pictures are drawn half a pixel before their place
        let (at_x, at_y) = (x - 16.5 + left, y - 16.5 + top);
        self.box_alpha(at_x, at_y, w, h, 6.0, BACK, 0.45 * alpha);
        let (x1, y1, x2, y2) = (at_x + 2.0, at_y + 2.0, at_x + w - 2.0, at_y + h - 2.0);
        // the frame of the icon goes away, and what it has behind reaches the edge
        let outer = round_edge(at_x, at_y, w, h, 6.0);
        let inner: Vec<(f64, f64)> = outer.iter().map(|&(px, py)| (px.clamp(x1, x2), py.clamp(y1, y2))).collect();
        self.between(&outer, &inner, ICON_BACK, alpha * if frame == 27 { 0.125 } else { 0.5 });
        if let Some(atlas) = self.assets.sprites.get_asset(BUTTONS).and_then(|s| s.get_atlas_ref(frame)) {
            self.renderer.draw_sprite_partial(
                atlas,
                left + 2.0,
                top + 2.0,
                w - 4.0,
                h - 4.0,
                x1 + 0.5,
                y1 + 0.5,
                1.0,
                1.0,
                0.0,
                0xffffff,
                alpha,
            );
        }
        self.outline(at_x, at_y, w, h, 6.0, alpha);
    }

    /// A button with an object of the bag.
    fn item_button(&mut self, context: &Context, item: i32, frame: i32, x: f64, y: f64, alpha: f64) -> gml::Result<()> {
        self.pad_button(frame, x, y, alpha);
        if item > 0 {
            self.call(context, ITEM_FADED, &[(x - 14.0).into(), (y - 13.0).into(), item.into(), alpha.into()])?;
        }
        Ok(())
    }

    fn joystick_back(&mut self, x: f64, y: f64, size: f64, alpha: f64) {
        self.circle(x, y, 47.0 * size, 0.0, BACK, 0.5 * alpha);
        self.circle(x, y, 47.0 * size, 47.0 * size - 1.5, mix(EDGE, DIM, 0.55), alpha);
        for (turn, dx, dy) in [(0, 0.0, -38.0), (90, -38.0, 0.0), (180, 0.0, 38.0), (270, 38.0, 0.0)] {
            self.direction(turn, x + dx * size, y + dy * size, (5.0 * size).max(3.0), 0.7 * alpha);
        }
    }

    fn joystick_stick(&mut self, x: f64, y: f64, size: f64, held: bool, alpha: f64) {
        self.circle(x, y, 22.0 * size, 0.0, mix(BUTTON, TEXT, 0.2), 0.85 * alpha);
        self.circle(x, y, 22.0 * size, 22.0 * size - 1.5, if held { GOLD } else { DIM }, alpha);
    }

    fn joystick(&mut self, context: &Context, control: usize, x: f64, y: f64, alpha: f64) -> gml::Result<()> {
        // this also tells the game where the finger is
        let held = self.value(control, b"joystick_activo") != 0;
        if held {
            self.call(context, JOYSTICK, &[x.into(), y.into(), 48.into()])?;
        }
        self.joystick_back(x, y, 1.0, alpha);
        if self.number(b"touch_cruceta", 0) == 0 {
            let at = |game: &Self, name: &[u8], middle: f64| match game.field(control, name, 0) {
                Some(v) if held => f64::from(v),
                _ => middle,
            };
            let (x, y) = (at(self, b"touch_joy_x", x), at(self, b"touch_joy_y", y));
            self.joystick_stick(x, y, 1.0, held, alpha);
        }
        Ok(())
    }

    fn battle_buttons(&mut self, context: &Context, control: usize, battle: usize, alpha: f64) -> gml::Result<()> {
        let (view_x, view_y, ..) = self.view_corner();
        let area = self.room.id == AREA_ROOM;
        let map = area && self.all_of(AREA).first().map_or(false, |&a| self.value(a, b"DRAW_MAPA") != 0);
        let wild = self.number(b"battle", 0) == 0 && self.all_of(BOSS).is_empty();
        let party = self.value(battle, b"DIBUJA_PKMN") != 0;
        let alone = self.number(b"PkmnAuto", 0) != 0 || !self.all_of(NO_ORDERS).is_empty();
        let place = |game: &Self, name: &[u8]| game.global(name, 0).map_or(0.0, f64::from);
        if !alone {
            let (x, y) = (place(self, b"joy_bat_X"), place(self, b"joy_bat_Y"));
            self.joystick(context, control, view_x + x, view_y + y, alpha)?;
        }

        let active = self.number(b"actual1", 0).max(0);
        let held = self.number(b"objpoke1", active as u32);
        let special = self.value(battle, b"show_special_hability");
        if area {
            if !map {
                self.pad_button(3, view_x + 20.0, view_y + 60.0, alpha);
                self.pad_button(24, view_x + 20.0, view_y + 100.0, alpha);
                if !party {
                    if held > 0 {
                        let (item, frame) = if special == 1 { (0, 16) } else { (held, 0) };
                        self.item_button(context, item, frame, view_x + 556.0, view_y + 100.0, alpha)?;
                    }
                    self.pad_button(48, view_x + 556.0, view_y + 60.0, alpha);
                }
            }
        } else {
            let up = if wild { 0.0 } else { 40.0 };
            if wild {
                self.pad_button(27, 288.0, 21.0, alpha);
                self.pad_button(2, 20.0, 20.0, alpha);
            }
            self.pad_button(21 + self.value(battle, b"show_battle_time").clamp(0, 1), 58.0, 20.0, alpha);
            self.pad_button(4, 20.0, 100.0 - up, alpha);
            if !self.all_of(CAPTURE).is_empty() && self.all_of(THEIRS).is_empty() {
                self.pad_button(47, 556.0, 20.0, alpha);
            }
            self.pad_button(3, view_x + 20.0, view_y + 60.0 - up, alpha);
        }
        if map || self.all_of(OURS).is_empty() || (self.all_of(THEIRS).is_empty() && !area) {
            return Ok(())
        }

        let (x, y) = (view_x + place(self, b"but_bat_action_X"), view_y + place(self, b"but_bat_action_Y"));
        if !alone {
            if self.value(battle, b"one_key") != -1 || self.value(battle, b"MODOCOMBATE") != 0 {
                self.pad_button(1, x, y, alpha);
            } else {
                self.move_buttons(context, battle, active, x, y, alpha)?;
            }
        }
        if party {
            if !area {
                self.pad_button(22, 518.0, 20.0, alpha);
            }
            self.party_buttons(context, view_x, view_y, active, alpha)?;
            if area {
                self.pad_button(46, view_x + 556.0, view_y + 16.0, alpha);
            }
        } else if !area {
            self.pad_button(21, view_x + 518.0, view_y + 20.0, alpha);
            self.pad_button(46, view_x + 556.0, view_y + 20.0, alpha);
            match special {
                1 => self.pad_button(16, view_x + 556.0, view_y + 100.0, alpha),
                2 => self.item_button(context, held, 0, view_x + 556.0, view_y + 100.0, alpha)?,
                _ => {},
            }
            let ready = self.number(b"obj_asign", 0);
            let mut item = 0;
            if ready != -1 {
                let frontier = self.call(context, IN_FRONTIER, &[])?.is_truthy();
                item = match (ready, frontier) {
                    (0..=999, false) => self.number(b"ObItem", ready as u32),
                    (1000..=1999, false) => self.number(b"ObBaya", ready as u32 - 1000),
                    (2000.., true) => self.all_of(FRONTIER_BAG).first().map_or(0, |&bag| {
                        self.field(bag, b"ObItem", ready as u32 - 2000).map_or(0, |v| v.round())
                    }),
                    _ => 0,
                };
            }
            self.item_button(context, item, 0, 556.0, 60.0, alpha)?;
        }
        Ok(())
    }

    /// The four moves in a cross, with the colour of their type; those that can't be used are fainter.
    fn move_buttons(&mut self, context: &Context, battle: usize, active: i32, x: f64, y: f64, alpha: f64) -> gml::Result<()> {
        let places = [(0.0, 30.0), (50.0, 0.0), (0.0, -30.0), (-50.0, 0.0)];
        let names = self.value(battle, b"DIBUJA_ATAQUES") != 0;
        let mut labels = Vec::new();
        for (i, (dx, dy)) in places.into_iter().enumerate() {
            let id = self.value(battle, format!("At1_{}", i + 1).as_bytes());
            if id <= 0 {
                continue
            }
            let usable = self.value(battle, format!("At1_{}_col", i + 1).as_bytes()) == CAN_USE;
            let alpha = if usable { alpha } else { alpha / 2.0 };
            let kind = self.call(context, MOVE_TYPE_NOW, &[id.into(), 1.into(), active.into()])?;
            let kind = self.max_move(context, active, id, battle::MaxMove::Kind, kind)?.round();
            let class = self.call_number(context, MOVE_CLASS, &[id.into()])?;
            let (x, y) = (x + dx, y + dy);
            self.sprite_faded(BIG_TYPES, kind, x - 21.0, y - 21.0, 42.0 / 44.0, alpha);
            self.circle(x, y, 22.0, 20.0, BACK, 0.8 * alpha);
            self.circle(x, y, 20.5, 19.5, TEXT, 0.6 * alpha);
            self.circle(x + 14.0, y + 14.0, 8.0, 0.0, BACK, 0.9 * alpha);
            self.sprite_faded(CLASS_ROUND, class, x + 8.5, y + 8.5, 1.0, alpha);
            if names {
                labels.push((x, y + 27.0, self.move_name(context, active, id)?));
            }
        }
        for (x, y, name) in labels {
            let width = (0.8 * f64::from(self.text_width(name.clone(), FONT_SMALL)) + 10.0).min(82.0);
            self.box_alpha(x - width / 2.0, y - 6.5, width, 13.0, 5.0, BACK, 0.8);
            self.line(x, y, name, width - 8.0, 0.8, TEXT, Halign::Middle);
        }
        Ok(())
    }

    fn party_buttons(&mut self, context: &Context, view_x: f64, view_y: f64, active: i32, alpha: f64) -> gml::Result<()> {
        let marked = match self.global(b"mod_vs", 0) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s.as_ref()).into_owned(),
            _ => String::new(),
        };
        let place = |i: u32| (view_x + 452.0 + 41.5 * f64::from(i % 3), view_y + 34.0 + 31.0 * f64::from(i / 3));
        let there: Vec<(u32, i32)> = (0..6).map(|i| (i, self.number(b"pkmn1", i))).filter(|p| p.1 > 0).collect();
        for &(i, _) in &there {
            let (x, y) = place(i);
            let (hp, max_hp) = (self.number(b"PS_1", i), self.number(b"MAX_PS_1", i));
            let fill = if i as i32 == active { PANEL_SELECTED } else if hp > 0 { PANEL } else { PANEL_DISABLED };
            self.box_alpha(x, y, 40.0, 30.0, 5.0, fill, 0.8);
            self.outline(x, y, 40.0, 30.0, 5.0, alpha);
            self.hp_bar(x + 4.0, y + 24.0, 32.0, hp, max_hp);
        }
        for (i, pokemon) in there {
            let (x, y) = place(i);
            let picture = pokemon + if marked.contains(&format!("|{}|", pokemon)) { 1000 } else { 0 };
            let at = [picture.into(), (x + 20.5).round().into(), (y + 13.0).into(), 1.into(), 0.into(), alpha.into()];
            self.call(context, POKEMON_ICON, &at)?;
        }
        Ok(())
    }

    fn safari_buttons(&mut self, context: &Context, alpha: f64) -> gml::Result<()> {
        self.pad_button(2, 20.0, 20.0, alpha);
        self.pad_button(4, 20.0, 60.0, alpha);
        self.item_button(context, SAFARI_BALL, 27, 549.0, 304.0, alpha)?;
        let berry = u32::try_from(self.number(b"baya_asign", 0)).map_or(0, |i| self.number(b"ObBaya", i));
        self.item_button(context, berry, 27, 20.0, 304.0, alpha)?;
        if !self.all_of(CAPTURE).is_empty() && self.all_of(SAFARI_POKEMON).is_empty() {
            self.pad_button(47, 556.0, 20.0, alpha);
        }
        Ok(())
    }
}
