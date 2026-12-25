//! The card of the player with its medals and achievements, the telephone, the signs with the name of a
//! place or a mission, and the party when it is seen in two rows. Keys and scrolling are the game's.

use super::*;

const CARD: usize = 9551;
const CARD_BACK: usize = 9555;
const ACHIEVEMENT: usize = 9554;
const PHONE: usize = 9565;
const PLACE_SIGN: usize = 7654;
const MISSION_SIGN: usize = 7660;
pub(super) const SCRIPTS: [(usize, u64); 6] = [
    (CARD, 0x554e5e85a8469c59),
    (CARD_BACK, 0x5098fd3130b7ccb9),
    (ACHIEVEMENT, 0xafd4c9e3b7d10017),
    (PHONE, 0xf9c4e0fbb5316a56),
    (PLACE_SIGN, 0xf0fbfe6b6413f88f),
    (MISSION_SIGN, 0xd8f098a4ac262379),
];

/// Scripts of the game.
const BIG_HERO: usize = 6011;
const MY_NAME: usize = 6975;
const IS_BOY: usize = 10143;
const DECIMAL: usize = 5479;
const CONTACT_NAME: usize = 6651;
const FACE_AT: usize = 5921;

/// Objects.
const CARD_CONTROL: i32 = 128;
const ACHIEVEMENTS: i32 = 1292;
const ADVENTURE: i32 = 18;
const FRONTIER_BAG: i32 = 1003;
const CLOCK: i32 = 66;
const EXPLORER: i32 = 16;

const SEXES: i32 = 835;
const EMBLEMS: i32 = 2428;
const BALLS: i32 = 2634;
const STATES: i32 = 49;

/// The colours of the card that the player can choose, two pictures of the game for each one.
const CARD_COLOURS: [i32; 8] = [
    rgb(150, 70, 230),
    rgb(50, 140, 240),
    rgb(50, 190, 110),
    rgb(230, 90, 160),
    rgb(220, 70, 65),
    rgb(120, 122, 135),
    rgb(70, 72, 84),
    rgb(235, 175, 50),
];

/// The leagues in the order of the game: badges, title of its row, times won, its text and the pictures.
const LEAGUES: [(&str, &str, &str, &str, i32); 8] = [
    ("MEDALLA_STAR", "txt_medallaStar", "LIGA_STAR", "txt_campeonStar", 211),
    ("MEDALLA_KANTO", "txt_medallaKanto", "LIGA_KANTO", "txt_campeonKanto", 212),
    ("MEDALLA_JOHTO", "txt_medallaJohto", "LIGA_JOHTO", "txt_campeonJohto", 213),
    ("MEDALLA_HOENN", "txt_medallaHoenn", "LIGA_HOENN", "txt_campeonHoenn", 214),
    ("MEDALLA_SINNOH", "txt_medallaSinnoh", "LIGA_SINNOH", "txt_campeonSinnoh", 215),
    ("MEDALLA_TESELIA", "txt_medallaTeselia", "LIGA_TESELIA", "txt_campeonTeselia", 1546),
    ("MEDALLA_KALOS", "txt_medallaKalos", "LIGA_KALOS", "txt_campeonKalos", 2821),
    ("MEDALLA_ALOLA", "txt_medallaAlola", "LIGA_ALOLA", "txt_campeonAlola", 3317),
];

const DAYS: [&str; 7] = ["Domingo", "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado"];

impl Game {
    pub(super) fn trainer(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let unchanged = |id: usize| {
            let expected = SCRIPTS.iter().find(|s| s.0 == id).map(|s| s.1);
            self.assets.scripts.get_asset(id as i32).map(|s| hash(s.source.as_ref())) == expected
        };
        let card = matches!(script, CARD | CARD_BACK | ACHIEVEMENT);
        let same = if card { [CARD, CARD_BACK, ACHIEVEMENT].into_iter().all(unchanged) } else { unchanged(script) };
        if !same {
            return Ok(false)
        }
        let context = &*context;
        let this = context.this;
        match script {
            PLACE_SIGN => self.inside_view(context, script, b"draw_set_font((9));", |game| {
                game.place_sign(this);
                Ok(())
            }),
            MISSION_SIGN => {
                let hidden = self.all_of(EXPLORER).is_empty() || self.global(b"wait", 0).map_or(false, |v| v.is_truthy());
                if hidden {
                    return Ok(true)
                }
                self.inside_view(context, script, b"if(!instance_exists((16)))", |game| {
                    game.mission_sign(this);
                    Ok(())
                })
            },
            _ => {
                self.keeping_style(|game| match script {
                    CARD => game.card(context),
                    CARD_BACK => {
                        game.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
                        Ok(())
                    },
                    ACHIEVEMENT => {
                        game.achievement(this);
                        Ok(())
                    },
                    _ => game.phone(context),
                })?;
                Ok(true)
            },
        }
    }

    /// "Name: value", with the name softer than the value.
    fn fact(&mut self, x: f64, y: f64, width: f64, text: gml::String) {
        let bytes: &[u8] = text.as_ref();
        let at = bytes.iter().position(|b| *b == b':').filter(|at| at + 1 < bytes.len());
        self.box_shape(x, y - 8.5, width, 17.0, 5.0, PANEL_EMPTY);
        match at {
            Some(at) => {
                let value: Vec<u8> = bytes[at + 1..].iter().copied().skip_while(|b| *b == b' ').collect();
                let taken = 0.95 * f64::from(self.text_width(bytes[..at].into(), FONT_SMALL));
                self.line(x + 8.0, y, bytes[..at].into(), width * 0.6, 0.8, DIM, Halign::Left);
                let space = width - 18.0 - taken * 0.85;
                self.line(x + width - 8.0, y, value.as_slice().into(), space, 0.95, TEXT, Halign::Right);
            },
            None => self.line(x + width / 2.0, y, text, width - 14.0, 0.9, TEXT, Halign::Middle),
        }
    }

    fn card(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let view = self.value(this, b"VIEW");
        let moving = self.value(this, b"ACTIVA") == 1;
        let accent = CARD_COLOURS[(self.number(b"bck_trainer_card", 0) / 2).rem_euclid(8) as usize];
        if view != 0 {
            // what has been scrolled out of the list
            self.box_shape(-2.0, -2.0, 324.0, 47.0, 0.0, BACK);
            self.box_shape(-2.0, 166.0, 324.0, 16.0, 0.0, BACK);
        }
        self.panel(6.0, 6.0, 308.0, 25.0, 6.0, mix(accent, 0, 0.35), accent, 0.75);
        let title = self.own_text(this, format!("txt_titulo{}", view.clamp(0, 2)).as_bytes());
        self.line(16.0, 18.5, title, 190.0, 1.05, TEXT, Halign::Left);

        // the pages, marked while the keys are inside of one
        for i in 0..3 {
            let (x, open) = (140.0 + 16.0 * f64::from(i), view == i);
            let colour = if !open { mix(DIM, BACK, 0.6) } else if moving { GOLD } else { TEXT };
            self.box_shape(x, 36.5, 12.0, 3.0, 1.5, colour);
        }
        for (x, text, align) in [
            (10.0, b"txt_help1" as &[u8], Halign::Left),
            (160.0, b"txt_help3", Halign::Middle),
            (310.0, b"txt_help2", Halign::Right),
        ] {
            let text = self.own_text(this, text);
            let text = self.softer(text);
            self.line(x, 173.5, text, 98.0, 0.7, DIM, align);
        }

        if view != 0 {
            let limit = self.value(this, format!("LIMITE_VIEW{}", view).as_bytes()).max(1);
            let place = f64::from(self.value(this, b"POS_VIEW")) / f64::from(limit);
            self.box_shape(311.0, 47.0, 2.0, 117.0, 1.0, PANEL);
            self.box_shape(311.0, 47.0 + 103.0 * place.clamp(0.0, 1.0), 2.0, 14.0, 1.0, GOLD);
            if self.all_of(ACHIEVEMENTS).is_empty() {
                let text = self.own_text(this, b"txt_cargando");
                self.middle_lines(&text, 160.0, 105.0, 240.0, 60.0, DIM);
            }
            return Ok(())
        }

        let number = self.own_text(this, b"txt_idEntr");
        let mut id = number.as_ref().to_vec();
        id.extend_from_slice(self.shown(b"prota_ID", 0).as_ref());
        self.line(304.0, 18.5, id.as_slice().into(), 90.0, 0.85, TEXT, Halign::Right);

        // the player
        self.panel(214.0, 44.0, 100.0, 86.0, 7.0, PANEL, EDGE, 0.5);
        self.ring(264.0, 88.0, 36.0, 34.0, mix(accent, PANEL, 0.3));
        let picture = self.number(b"TRAINER_SPR", 0);
        self.call(context, BIG_HERO, &[264.into(), 88.into(), 1.into(), 1.into(), picture.into()])?;
        let boy = self.call(context, IS_BOY, &[])?.is_truthy();
        self.sprite(SEXES, if boy { 1 } else { 2 }, 302.0, 118.0);

        let medals = self.number(b"medals", 0);
        let frontier = self.all_of(FRONTIER_BAG).first().copied();
        let adventure = self.all_of(ADVENTURE).first().copied();
        let badge = self.value(this, b"MEDSEL");
        let mut name = self.own_text(this, b"txt_name").as_ref().to_vec();
        name.extend_from_slice(self.call_string(context, MY_NAME, &[])?.as_ref());
        let mut facts: Vec<gml::String> = vec![name.as_slice().into()];
        if !moving {
            let money = self.shared("dinero", 0);
            let money = self.call(context, DECIMAL, &[money])?;
            let text = self.own_text(this, b"txt_money");
            facts.push(self.with_value(context, text, money)?);
            for (label, value) in
                [(b"txt_porcentaje" as &[u8], b"PORCENTAJE_JUEGO" as &[u8]), (b"txt_tiempoJugado", b"tiempojugado")]
            {
                let mut text = self.own_text(this, label).as_ref().to_vec();
                text.extend_from_slice(self.own_text(this, value).as_ref());
                facts.push(text.as_slice().into());
            }
        } else {
            let won = match (medals, adventure, frontier) {
                (0..=7, Some(adventure), _) => {
                    let league = LEAGUES[medals as usize];
                    let times = self.value(adventure, league.2.as_bytes());
                    (times > 0).then(|| {
                        let mut text = self.own_text(this, league.3.as_bytes()).as_ref().to_vec();
                        text.extend_from_slice(format!(" ({})", times).as_bytes());
                        text
                    })
                },
                (10 | 20, _, Some(bag)) => {
                    let mut text = self.own_text(this, b"txt_puntosBatalla").as_ref().to_vec();
                    text.extend_from_slice(self.value(bag, b"PB").to_string().as_bytes());
                    Some(text)
                },
                _ => None,
            };
            facts.extend(won.map(|t| t.as_slice().into()));
            if badge > 0 {
                facts.push(self.own_text(this, b"MED"));
                facts.push(self.own_text(this, b"LID"));
            }
        }
        self.panel(6.0, 44.0, 204.0, 86.0, 7.0, PANEL, EDGE, 0.5);
        for (i, fact) in facts.into_iter().enumerate() {
            self.fact(11.0, 57.0 + 20.0 * i as f64, 194.0, fact);
        }

        // the badges of a region or the symbols of the Frontier
        let (owner, won, title, pictures) = match medals {
            0..=7 => {
                let league = LEAGUES[medals as usize];
                (adventure, league.0, league.1, league.4)
            },
            10 => (frontier, "SIMBOLO_PLATA", "txt_simbolosPlata", 1334),
            _ => (frontier, "SIMBOLO_ORO", "txt_simbolosOro", 1335),
        };
        self.panel(6.0, 133.0, 308.0, 33.0, 7.0, PANEL, EDGE, 0.5);
        let title = self.own_text(this, title.as_bytes());
        self.line(14.0, 149.5, title, 70.0, 0.8, DIM, Halign::Left);
        for i in 1..=8 {
            let x = 74.0 + 27.0 * f64::from(i);
            let chosen = badge == i;
            let (fill, edge) = if chosen { (PANEL_SELECTED, GOLD) } else { (PANEL_EMPTY, EDGE) };
            self.panel(x - 12.0, 137.5, 24.0, 24.0, 5.0, fill, edge, 0.75);
            let has = owner.and_then(|o| self.field(o, won.as_bytes(), i as u32)).map_or(false, |v| v.is_truthy());
            if has {
                self.sprite(pictures, i, x, 149.0 + 1.0);
            }
        }
        Ok(())
    }

    /// One achievement: its name, how much is done and the medal that it has.
    fn achievement(&mut self, this: usize) {
        let Some(&control) = self.all_of(CARD_CONTROL).first() else { return };
        let goal = self.field(this, b"OBJETIVO", 0).map_or(0.0, f64::from);
        if self.value(this, b"CALCULO") == 0 || goal == 0.0 {
            return
        }
        let (x, y) = self.place(this);
        if !(10.0..=205.0).contains(&y) {
            return
        }
        let id = self.room.instance_list.get(this).id.get();
        let selected = self.value(control, b"SEL_INSIGNIA");
        let chosen = selected >= 0 && self.field(control, b"INSIGNIA", selected as u32).map(|v| v.round()) == Some(id);
        let amount = self.field(this, b"VALOR", 0).unwrap_or_else(|| 0.into());
        let value = f64::from(amount.clone());
        let text_only = self.value(this, b"TEXTOVALOR") != 0;
        let endless = self.value(this, b"SIN_OBJETIVO") != 0;
        let secret = !text_only && self.value(this, b"DESBLOQUEABLE") != 0 && value == 0.0;

        let (fill, edge) = if chosen { (PANEL_SELECTED, GOLD) } else { (PANEL, EDGE) };
        self.panel(x - 34.5, y - 31.0, 69.0, 62.0, 6.0, fill, edge, if chosen { 1.0 } else { 0.5 });
        let name = if secret { self.to_game_text("???") } else { self.own_text(this, b"TextoLogro") };
        self.middle_lines_small(&name, x, y - 23.0, 63.0, if chosen { PICKED } else { TEXT });
        let written = |v: &Value| match v {
            Value::Str(s) => s.clone(),
            v => v.repr(),
        };
        let mut below = if secret { b"---".to_vec() } else { written(&amount).as_ref().to_vec() };
        if !secret && !endless {
            below.push(b'/');
            let goal = self.field(this, b"OBJETIVO", 0).map(|v| written(&v)).unwrap_or_else(|| "".into());
            below.extend_from_slice(goal.as_ref());
        }
        if !secret && self.value(this, b"PORCENTAJE") != 0 {
            below.extend_from_slice(b" %");
        }
        self.line(x, y + 24.0, below.as_slice().into(), 63.0, 0.75, DIM, Halign::Middle);

        self.ring(x, y, 15.5, 13.5, mix(DIM, PANEL, 0.7));
        if !endless && !text_only {
            let share = (value / goal).clamp(0.0, 1.0);
            self.arc(x, y, 15.5, 13.5, share, if share >= 1.0 { GOLD } else { HP_GOOD });
        }
        self.sprite(EMBLEMS, self.value(this, b"FASE"), x, y);
    }

    fn middle_lines_small(&mut self, text: &gml::String, x: f64, y: f64, width: f64, colour: i32) {
        let bytes: Vec<u8> = text.as_ref().iter().map(|b| if *b == b'#' { b' ' } else { *b }).collect();
        self.line(x, y, bytes.as_slice().into(), width, 0.75, colour, Halign::Middle);
    }

    /// Part of a ring, from the top and to the right.
    fn arc(&mut self, x: f64, y: f64, outer: f64, inner: f64, share: f64, colour: i32) {
        if share <= 0.0 {
            return
        }
        let steps = (48.0 * share).ceil() as i32;
        let at = |radius: f64, step: i32| {
            let a = f64::from(step) / f64::from(steps) * share * std::f64::consts::TAU;
            (x + radius * a.sin(), y - radius * a.cos())
        };
        self.renderer.reset_primitive_2d(PrimitiveType::TriList, None);
        for step in 0..steps {
            let (a, b, c, d) = (at(outer, step), at(outer, step + 1), at(inner, step + 1), at(inner, step));
            for (px, py) in [a, b, c, a, c, d] {
                self.renderer.vertex_2d(px, py, 0.0, 0.0, colour, 1.0);
            }
        }
        self.renderer.draw_primitive_2d();
    }

    fn phone(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let state = self.value(this, b"ESTADO");
        let calling = matches!(state, 1 | 3 | 5);
        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);

        // who talks and what is said
        self.panel(6.0, 10.0, 42.0, 48.0, 7.0, PANEL, EDGE, 0.75);
        self.panel(51.0, 10.0, 263.0, 56.0, 7.0, PANEL, EDGE, 0.75);
        let who = self.value(this, b"SEL_TRAINER");
        if who > 0 {
            self.call(context, FACE_AT, &[who.into(), 43.into(), 18.into(), false.into()])?;
            self.draw_valign = Valign::Top;
        }
        if self.value(this, b"text_visible") != 0 {
            let colour = if state == 5 { rgb(236, 92, 92) } else { TEXT };
            let text = self.own_text(this, b"TEXT");
            self.phone_text(0.0, 0.0, &text, colour);
        }

        self.panel(6.0, 70.0, 308.0, 72.0, 7.0, PANEL, EDGE, 0.75);
        if calling {
            let name = self.own_text(this, b"NAME_TRAINER");
            self.line(160.0, 95.0, name, 280.0, 1.15, GOLD, Halign::Middle);
            let text = self.own_text(this, b"txt_llamada");
            self.line(160.0, 116.0, text, 280.0, 0.9, DIM, Halign::Middle);
        } else {
            let (first, chosen) = (self.value(this, b"VISTA").max(0), self.value(this, b"SEL"));
            for i in 0..8 {
                let contact = self.field(this, b"CONTACTOS", (first + i) as u32).unwrap_or_else(|| 0.into());
                let name = self.call_string(context, CONTACT_NAME, &[contact])?;
                let (x, y) = (11.0 + 150.5 * f64::from(i % 2), 74.0 + 16.5 * f64::from(i / 2));
                let here = chosen == i + 1;
                self.row_box(x, y, 147.5, 14.5, here);
                self.line(x + 10.0, y + 7.25, name, 128.0, 0.9, if here { PICKED } else { TEXT }, Halign::Left);
            }
        }

        // coverage, day and hour
        self.panel(6.0, 146.0, 308.0, 24.0, 7.0, PANEL, EDGE, 0.75);
        let bars = self.value(this, b"COB");
        for i in 0..5 {
            let height = 3.0 + 2.5 * f64::from(i);
            let colour = if i <= bars && bars > 0 { HP_GOOD } else { EDGE };
            self.box_shape(16.0 + 5.0 * f64::from(i), 164.0 - height, 3.5, height, 1.0, colour);
        }
        let day = self.all_of(CLOCK).first().map_or(0, |&c| self.value(c, b"WeekDay"));
        if let Some(day) = usize::try_from(day - 1).ok().and_then(|d| DAYS.get(d)) {
            let day = self.to_game_text(day);
            self.line(52.0, 158.0, day, 70.0, 0.9, TEXT, Halign::Left);
        }
        let date = self.own_text(this, b"DATE");
        self.line(170.0, 158.0, date, 90.0, 0.9, DIM, Halign::Middle);
        let hour = self.own_text(this, b"HOUR");
        self.line(304.0, 158.0, hour, 80.0, 1.1, GOLD, Halign::Right);
        Ok(())
    }

    /// What is said by telephone; the letters come one by one.
    pub(super) fn phone_text(&mut self, x: f64, y: f64, text: &gml::String, colour: i32) {
        let lines = messages::split_lines(text);
        let step = (48.0 / lines.len() as f64).min(14.5);
        for (i, line) in lines.into_iter().enumerate() {
            self.line(x + 60.0, y + 21.0 + step * i as f64, line, 246.0, (step / 14.5).min(0.95), colour, Halign::Left);
        }
    }

    /// The name of the place that has been reached.
    fn place_sign(&mut self, this: usize) {
        let (view_x, view_y, ..) = self.view_corner();
        let (alpha, down) = (
            self.field(this, b"ALPHA", 0).map_or(1.0, f64::from).clamp(0.0, 1.0),
            self.field(this, b"BAJA", 0).map_or(0.0, f64::from),
        );
        // the game leaves the sign there
        let instance = self.room.instance_list.get(this);
        instance.x.set(Real::from(view_x + 72.0));
        instance.y.set(Real::from(view_y + 152.0 + down));
        let frame = instance.image_index.get().floor().to_i32();
        let colour = match frame {
            1 | 7 => rgb(230, 190, 90),
            2 => rgb(150, 160, 185),
            3..=5 | 9 => rgb(90, 190, 110),
            6 => rgb(200, 225, 240),
            10 => rgb(190, 140, 95),
            8 | 11 | 12 => rgb(80, 165, 240),
            13 => rgb(165, 100, 235),
            _ => rgb(120, 175, 215),
        };
        let text = self.own_text(this, b"TEXT");
        let width = (0.95 * f64::from(self.text_width(text.clone(), FONT_SMALL)) + 28.0).clamp(90.0, 200.0);
        let (x, y) = (view_x + 6.0, view_y + 143.0 + down);
        self.box_alpha(x, y, width, 20.0, 6.0, EDGE, alpha);
        self.box_alpha(x + 0.75, y + 0.75, width - 1.5, 18.5, 5.25, PANEL, alpha);
        self.box_alpha(x + 6.0, y + 4.5, 3.0, 11.0, 1.5, colour, alpha);
        self.faded_line(x + 9.0 + (width - 9.0) / 2.0, y + 10.0, text, width - 24.0, 0.95, TEXT, alpha, Halign::Middle);
    }

    /// The notice of a mission.
    fn mission_sign(&mut self, this: usize) {
        let (view_x, view_y, ..) = self.view_corner();
        let alpha = self.field(this, b"ALPHA", 0).map_or(1.0, f64::from).clamp(0.0, 1.0);
        let up = self.field(this, b"BAJA", 0).map_or(0.0, f64::from);
        let colour = match self.room.instance_list.get(this).image_index.get().floor().to_i32() {
            1 => rgb(176, 124, 240),
            2 => rgb(92, 164, 255),
            3 => HP_GOOD,
            _ => DIM,
        };
        let text = self.own_text(this, b"TEXT");
        let lines = messages::split_lines(&text);
        let widest = lines.iter().map(|l| self.text_width(l.clone(), FONT_SMALL)).max().unwrap_or(0);
        let width = (0.95 * f64::from(widest) + 36.0).clamp(140.0, 256.0);
        let height = 14.0 + 13.5 * lines.len() as f64;
        let (x, middle) = (view_x + 160.0, (view_y + 30.0 - up).round());
        let (left, top) = (x - width / 2.0, middle - height / 2.0);
        self.box_alpha(left, top, width, height, 7.0, EDGE, alpha);
        self.box_alpha(left + 0.75, top + 0.75, width - 1.5, height - 1.5, 6.25, PANEL, alpha);
        self.box_alpha(left + 7.0, top + 6.0, 3.0, height - 12.0, 1.5, colour, alpha);
        let count = lines.len() as f64;
        for (i, line) in lines.into_iter().enumerate() {
            let at = middle + 13.5 * (i as f64 - (count - 1.0) / 2.0);
            self.faded_line(x + 4.0, at, line, width - 32.0, 0.95, TEXT, alpha, Halign::Middle);
        }
    }

    /// The party in two rows of three, in the boxes that the mouse touches.
    pub(super) fn draw_party_grid(&mut self, context: &Context, members: &[(Member, f64, f64, bool, i32)]) -> gml::Result<()> {
        let selected = self.number(b"pokesel", 0);
        let swapping = self.value(context.this, b"SEL");
        let active = self.number(b"actual1", 0);
        for slot in 0..6 {
            let (x, y) = (25.0 + 97.5 * (slot % 3) as f64, 8.0 + 73.5 * (slot / 3) as f64);
            let found = members.iter().find(|m| m.0.slot == slot);
            let chosen = selected == slot as i32;
            let moving = swapping == slot as i32;
            let fill = match found {
                None => PANEL_EMPTY,
                Some(m) if !m.3 => PANEL_DISABLED,
                Some(_) if chosen => PANEL_SELECTED,
                Some(_) => PANEL,
            };
            let edge = if moving { SWAP } else if chosen { GOLD } else { EDGE };
            let (x, w, h) = (x - 7.0, 91.0, 71.0);
            self.panel(x, y, w, h, 6.0, fill, edge, if chosen || moving { 1.5 } else { 0.5 });
            let Some((m, dx, dy, _, state)) = found else {
                self.text(x + w / 2.0, y + 28.0, "Vacío", FONT_SMALL, 1.0, DIM, Halign::Middle);
                continue
            };
            let level = self.to_game_text(&format!("Nv {}", m.level));
            self.line(x + w - 6.0, y + 9.0, level, 26.0, 0.75, DIM, Halign::Right);
            self.line(x + 6.0, y + 9.0, m.name.clone(), 52.0, 0.9, TEXT, Halign::Left);
            let sprite = self.number(b"teamSprite", slot as u32);
            let (at_x, at_y) = (x + 36.0 + dx, y + 33.0 + dy);
            self.picture(sprite, 0, at_x, at_y, 58.0, 34.0);
            if m.item != 0 {
                let at = [m.item.into(), (x + w - 14.0).into(), (y + 40.0).into(), 1.into()];
                self.call(context, ITEM_ICON, &at)?;
            }
            if active == slot as i32 {
                let ball = self.number(b"info", (slot as u32) * 32000);
                self.sprite(BALLS, ball, x + w - 14.0, y + 23.0);
            }
            if *state > 0 {
                self.hp_bar(x + 6.0, y + 52.5, w - 12.0, m.hp, m.max_hp);
                self.sprite(SEXES, m.sex, x + 6.0, (y + 59.0).round());
                if m.status != 0 {
                    self.sprite(STATES, m.status, x + 18.0, (y + 58.0).round());
                }
                let hp = self.to_game_text(&format!("{}/{}", m.hp, m.max_hp));
                self.line(x + w - 6.0, y + 63.0, hp, 40.0, 0.75, TEXT, Halign::Right);
            }
        }
        Ok(())
    }
}
