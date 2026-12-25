//! The room where two players prepare a battle: players, rules, place of the battle and both teams. As in
//! the other menus only the drawing is here; the mouse regions are the game's and nothing moves from them.

use super::*;

pub(super) const VERSUS: usize = 5991;
const VERSUS_HASH: u64 = 0x7fb6ba4885b5b241;
const VERSUS_ROOM: i32 = 461;

/// Scripts of the game.
const PLAYER_NAME: usize = 6975;
const WITH_TWO: usize = 7302;
const ITEM_PICTURE: usize = 5966;
const ITEM_NAME: usize = 6661;
const MOVE_NAME: usize = 6648;
const MOVE_TYPE: usize = 7070;
const MOVE_CLASS: usize = 7072;
const MOVE_POWER: usize = 7063;
const MOVE_PP: usize = 7067;

const BALLS: i32 = 63;
const CLASS_WIDE: i32 = 75;
const SPEECH: i32 = 161;
const SEXES: i32 = 835;
const VS: i32 = 1727;
const LOCK: i32 = 1730;
const SAVE: i32 = 1731;
const LOAD: i32 = 1732;
const DAY_NIGHT: i32 = 2817;
const NO_PLACE: i32 = 3459;

/// The middle of the room.
const MIDDLE: f64 = 288.0;
const ROW: u32 = 32000;
/// One colour for each player.
const PLAYERS: [i32; 2] = [rgb(92, 190, 255), rgb(120, 220, 140)];

/// Lines of a text of the game; "\#" is the sign itself.
fn text_lines(text: &gml::String) -> Vec<gml::String> {
    let mut lines = vec![Vec::new()];
    for &b in text.as_ref() {
        let current = lines.last_mut().unwrap();
        if b == b'#' && current.last() != Some(&b'\\') {
            lines.push(Vec::new());
        } else {
            current.push(b);
        }
    }
    while lines.len() > 1 && lines.last().map_or(false, |l| l.is_empty()) {
        lines.pop();
    }
    lines.iter().map(|l| gml::String::from(l.as_slice())).collect()
}

impl Game {
    pub(super) fn versus(&mut self, context: &mut Context) -> gml::Result<bool> {
        let unchanged =
            self.assets.scripts.get_asset(VERSUS as i32).map_or(false, |s| hash(s.source.as_ref()) == VERSUS_HASH);
        if !unchanged || self.room.id != VERSUS_ROOM {
            return Ok(false)
        }
        let context = &*context;
        self.keeping_style(|game| game.draw_versus(context))?;
        Ok(true)
    }

    fn mark(&self, this: usize, name: &str) -> bool {
        self.field(this, name.as_bytes(), 0).map_or(false, |v| v.is_truthy())
    }

    fn column(&mut self, text: &gml::String, x: f64, y: f64, step: f64, width: f64, size: f64, colour: i32, align: Halign) {
        for (i, line) in text_lines(text).into_iter().enumerate() {
            self.line(x, y + step * i as f64, line, width, size, colour, align);
        }
    }

    fn versus_button(&mut self, area: (f64, f64, f64, f64), text: gml::String, over: bool, size: f64) {
        let (x, y, x2, y2) = area;
        let (fill, edge, colour) = if over { (PANEL_SELECTED, GOLD, PICKED) } else { (BUTTON, EDGE, TEXT) };
        self.panel(x, y, x2 - x + 1.0, y2 - y + 1.0, 5.0, fill, edge, 0.75);
        self.line((x + x2 + 1.0) / 2.0, (y + y2 + 1.0) / 2.0, text, x2 - x - 7.0, size, colour, Halign::Middle);
    }

    fn versus_tab(&mut self, area: (f64, f64, f64, f64), text: gml::String, active: bool, over: bool) {
        let (x, y, x2, y2) = area;
        let (w, h) = (x2 - x + 1.0, y2 - y - 1.0);
        let fill = if active { PANEL_SELECTED } else { PANEL_EMPTY };
        self.panel(x, y, w, h, 5.0, fill, if active || over { GOLD } else { EDGE }, 0.75);
        let colour = if active { PICKED } else if over { TEXT } else { DIM };
        self.line(x + w / 2.0, y + h / 2.0, text, w - 10.0, 0.95, colour, Halign::Middle);
    }

    fn heading(&mut self, this: usize, name: &[u8], x: f64, y: f64, width: f64) {
        let text = self.own_text(this, name);
        self.line(x, y, text, width, 0.95, GOLD, Halign::Middle);
    }

    /// An option between the two arrows that change it.
    fn chooser(&mut self, this: usize, names: (&str, &str), arrows: (f64, f64), y: f64, text: gml::String) {
        let (left, right) = arrows;
        self.box_shape(left + 7.0, y - 5.5, right - left - 8.0, 11.0, 3.5, PANEL_EMPTY);
        self.line((left + right + 6.0) / 2.0, y, text, right - left - 16.0, 0.8, TEXT, Halign::Middle);
        for (name, x, way) in [(names.0, left + 2.5, -1.0), (names.1, right + 2.5, 1.0)] {
            let colour = if self.mark(this, name) { GOLD } else { DIM };
            self.triangle([(x + 3.0 * way, y), (x - 2.0 * way, y - 4.5), (x - 2.0 * way, y + 4.5)], colour);
        }
    }

    fn draw_versus(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let view = self.value(this, b"VIEW");
        let title = self.own_text(this, b"txt_titulomulti");
        let title: Vec<u8> = title.as_ref().iter().map(|b| if *b == b'#' { b' ' } else { *b }).collect();
        self.line(MIDDLE, 40.0, title.as_slice().into(), 420.0, 2.2, TEXT, Halign::Middle);
        if view <= 5 {
            self.panel(33.0, 93.0, 510.0, 184.0, 7.0, PANEL, EDGE, 0.75);
            let tabs: [(&[u8], f64, f64); 5] = [
                (b"txt_principal", 33.0, 128.0),
                (b"txt_Reglas", 136.0, 231.0),
                (b"txt_Combate", 239.0, 334.0),
                (b"txt_team1", 343.0, 438.0),
                (b"txt_team2", 446.0, 541.0),
            ];
            for (i, (name, x, x2)) in tabs.into_iter().enumerate() {
                let text = self.own_text(this, name);
                let over = self.mark(this, &format!("SEL_PEST{}", i + 1));
                self.versus_tab((x, 71.0, x2, 93.0), text, view == i as i32 + 1, over);
            }
        }
        match view {
            1 | 6 => self.versus_players(context, view == 6),
            2 => {
                self.versus_rules(this);
                Ok(())
            },
            3 => {
                self.versus_place(this);
                Ok(())
            },
            4 | 5 => self.versus_team(context, view as usize - 3),
            _ => Ok(()),
        }
    }

    /// The two trainers, how many battles each one has won, and the buttons to begin.
    fn versus_players(&mut self, context: &Context, starting: bool) -> gml::Result<()> {
        let this = context.this;
        let ready = [self.mark(this, "PLAYER1_INI"), self.mark(this, "PLAYER2_INI")];
        for player in 0..2 {
            if !ready[player] {
                continue
            }
            let x = [136.0, 440.0][player];
            let (picture, who): (&[u8], i32) = if player == 0 {
                (b"ENTR_SPR", self.number(b"prota_index", 0))
            } else {
                (b"TRAINER_SPR", self.value(this, b"index2"))
            };
            // they look at each other; one of the characters is drawn the other way round
            let way = if (player == 0) == (who == 10) { -1.0 } else { 1.0 };
            let id = self.number(picture, 0);
            if let Some(sprite) = self.assets.sprites.get_asset(id) {
                if let Some(atlas) = sprite.get_atlas_ref(sprite.frames.len() as i32 - 1) {
                    self.renderer.draw_sprite(atlas, x, 152.0, way, 1.0, 0.0, 0xffffff, 1.0);
                }
            }
            let (label, name, id): (&[u8], _, _) = if player == 0 {
                let id = self.global(b"prota_ID", 0).unwrap_or_else(|| Value::from(0));
                let id = match id {
                    Value::Str(s) => s,
                    v => v.repr(),
                };
                (b"txt_j1Id", self.call_string(context, PLAYER_NAME, &[])?, id)
            } else {
                (b"txt_j2Id", self.own_text(this, b"protaname2"), self.own_text(this, b"id2"))
            };
            let label = Value::Str(self.own_text(this, label));
            let text = self.call_string(context, WITH_TWO, &[label, Value::Str(name), Value::Str(id)])?;
            for (i, line) in text_lines(&text).into_iter().enumerate() {
                let (size, colour) = if i == 0 { (0.95, TEXT) } else { (0.75, DIM) };
                self.line(x, 212.0 + 13.0 * i as f64, line, 150.0, size, colour, Halign::Middle);
            }
            if !starting {
                let over = self.mark(this, ["SEL_DIG1", "SEL_DIG2"][player]);
                self.sprite(SPEECH, if over { 0 } else { 2 }, [72.0, 504.0][player], 102.0);
            }
        }
        let strength = if starting { 1.0 } else if ready[0] && ready[1] { 0.7 } else { 0.2 };
        self.sprite_faded(VS, 0, MIDDLE, 210.0, 1.0, strength);
        if starting {
            let text = self.own_text(this, b"txt_Enter");
            self.column(&text, MIDDLE, 136.0, 15.0, 260.0, 1.2, GOLD, Halign::Middle);
            return Ok(())
        }

        let begin = self.own_text(this, b"txt_Comenzar");
        let over = self.mark(this, "SEL_COMENZAR");
        self.versus_button((206.0, 245.0, 369.0, 272.0), begin, over, 1.1);
        let loads: [(&[u8], &str, (f64, f64), &str, (f64, f64)); 2] = [
            (b"txt_j1", "SEL_LOAD1", (144.0, 204.0), "SEL_UNLOAD1", (123.0, 142.0)),
            (b"txt_j2", "SEL_LOAD2", (371.0, 431.0), "SEL_UNLOAD2", (433.0, 452.0)),
        ];
        for (player, (text, load, at, unload, close)) in loads.into_iter().enumerate() {
            let text = self.own_text(this, text);
            let over = self.mark(this, load);
            self.versus_button((at.0, 255.0, at.1, 272.0), text, over, 0.85);
            if ready[player] {
                let text = self.own_text(this, b"txt_X");
                let over = self.mark(this, unload);
                self.versus_button((close.0, 255.0, close.1, 272.0), text, over, 0.85);
            }
        }

        self.panel(220.0, 102.0, 136.0, 72.0, 6.0, PANEL_EMPTY, EDGE, 0.75);
        self.heading(this, b"txt_registro", MIDDLE, 113.0, 124.0);
        let labels = self.own_text(this, b"txt_reginfo");
        self.column(&labels, 229.0, 129.0, 15.0, 90.0, 0.8, DIM, Halign::Left);
        for (i, name) in [b"VIC_J1" as &[u8], b"VIC_J2", b"EMPATES"].into_iter().enumerate() {
            let value = self.own_text(this, name);
            self.line(347.0, 129.0 + 15.0 * i as f64, value, 24.0, 0.95, TEXT, Halign::Right);
        }
        Ok(())
    }

    /// The buttons at the bottom of the options: put them as they were, save them and load them.
    fn versus_footer(&mut self, this: usize) {
        let text = self.own_text(this, b"txt_defecto");
        let over = self.mark(this, "SEL_REST");
        self.versus_button((206.0, 255.0, 369.0, 272.0), text, over, 0.9);
        for (picture, name, x) in [(SAVE, "SEL_SAVE", 194.0), (LOAD, "SEL_LOAD", 382.0)] {
            let over = self.mark(this, name);
            self.panel(x - 9.0, 255.0, 18.0, 18.0, 5.0, BUTTON, if over { GOLD } else { EDGE }, 0.75);
            self.sprite_faded(picture, 0, x, 264.0, 1.0, if over { 1.0 } else { 0.8 });
        }
    }

    fn versus_rules(&mut self, this: usize) {
        self.heading(this, b"txt_par", MIDDLE, 118.0, 150.0);
        let labels = text_lines(&self.own_text(this, b"txt_listapar"));
        let sides: [(&[u8], &[u8], f64, usize); 2] =
            [(b"txt_jug1", b"REGLAS_J1", 78.0, 1), (b"txt_jug2", b"REGLAS_J2", 408.0, 3)];
        let values = sides.map(|s| text_lines(&self.own_text(this, s.1)));
        for (player, (title, _, x, _)) in sides.into_iter().enumerate() {
            let text = self.own_text(this, title);
            self.line(x + 47.0, 118.0, text, 110.0, 0.95, PLAYERS[player], Halign::Middle);
        }
        for row in 0..8 {
            let y = 143.5 + 13.0 * row as f64;
            if let Some(label) = labels.get(row) {
                self.line(MIDDLE, y, label.clone(), 200.0, 0.8, DIM, Halign::Middle);
            }
            for (player, (_, _, x, first)) in sides.into_iter().enumerate() {
                let text = values[player].get(row).cloned().unwrap_or_else(|| gml::String::from(""));
                let names = (format!("SEL_OP{}_{}", row + 1, first), format!("SEL_OP{}_{}", row + 1, first + 1));
                self.chooser(this, (&names.0, &names.1), (x, x + 85.0), y, text);
            }
        }
        self.versus_footer(this);
    }

    fn versus_place(&mut self, this: usize) {
        self.heading(this, b"txt_lugcombate", 143.0, 108.0, 130.0);
        self.heading(this, b"txt_opccombate", 422.0, 108.0, 190.0);

        // the place, with its picture
        self.panel(57.5, 126.5, 163.0, 93.0, 3.0, PANEL_EMPTY, EDGE, 1.0);
        let picture = self.value(this, b"BATTLE_BACK");
        if picture != -1 && !self.mark(this, "NO_BACK") {
            self.sprite(picture, 0, 59.0, 128.0);
        } else {
            self.sprite_faded(NO_PLACE, 0, 59.0, 128.0, 1.0, 0.25);
            let text = self.own_text(this, b"text_no_back");
            self.line(139.0, 173.0, text, 150.0, 0.85, DIM, Halign::Middle);
        }
        let day = i32::from(!self.mark(this, "DAY"));
        self.sprite(DAY_NIGHT, day, 67.0, 119.0);
        let background = self.own_text(this, b"BTTBACK_INDEX");
        let background: Vec<u8> = {
            let text = self.own_text(this, b"txt_fondo");
            let text = String::from_utf8_lossy(text.as_ref()).into_owned();
            text.replace("$par1$", &String::from_utf8_lossy(background.as_ref())).into_bytes()
        };
        let mode: &[u8] = match self.value(this, b"BATTLE_MODE") {
            0 => b"txt_trad",
            1 => b"txt_real",
            _ => b"txt_simp",
        };
        let rows = [
            (7, background.as_slice().into(), 234.0),
            (10, self.own_text(this, mode), 247.0),
            (11, self.own_text(this, b"txt_clima"), 260.0),
        ];
        for (option, text, y) in rows {
            let names = (format!("SEL_COM{}_1", option), format!("SEL_COM{}_2", option));
            self.chooser(this, (&names.0, &names.1), (53.0, 161.0), y, text);
        }

        // the options, each one with its name on the left
        let labels = text_lines(&self.own_text(this, b"txt_listaconfig"));
        let values = text_lines(&self.own_text(this, b"OPTIONS_BT"));
        for (row, option) in [1, 2, 3, 4, 5, 6, 9].into_iter().enumerate() {
            let y = 133.0 + 13.0 * row as f64;
            if let Some(label) = labels.get(row) {
                self.line(430.0, y, label.clone(), 196.0, 0.8, DIM, Halign::Right);
            }
            let text = values.get(row).cloned().unwrap_or_else(|| gml::String::from(""));
            let names = (format!("SEL_COM{}_1", option), format!("SEL_COM{}_2", option));
            self.chooser(this, (&names.0, &names.1), (440.0, 508.0), y, text);
        }
        let label = self.own_text(this, b"txt_music");
        self.line(236.0, 234.0, label, 60.0, 0.8, DIM, Halign::Right);
        let music = self.own_text(this, b"MUSIC_NAME");
        self.chooser(this, ("SEL_COM8_1", "SEL_COM8_2"), (241.0, 508.0), 234.0, music);
        self.versus_footer(this);
    }

    /// The team of one of the players (1 or 2): the whole team, or one Pokémon in detail.
    fn versus_team(&mut self, context: &Context, player: usize) -> gml::Result<()> {
        let this = context.this;
        let own = |name: &str| name.replace('$', &player.to_string());
        let page = self.value(this, own("SUBVIEW$").as_bytes());
        let tabs: [(&[u8], f64, f64); 4] = [
            (b"txt_equipo", 138.0, 225.0),
            (b"txt_info", 229.0, 316.0),
            (b"txt_habil", 320.0, 407.0),
            (b"txt_movim", 411.0, 498.0),
        ];
        for (i, (name, x, x2)) in tabs.into_iter().enumerate() {
            let text = self.own_text(this, name);
            let over = self.mark(this, &format!("SEL_SUBPEST{}", i + 1));
            self.versus_tab((x, 97.0, x2, 118.0), text, page == i as i32 + 1, over);
        }

        // a team can be hidden from the other player
        let shown = self.mark(this, &own("SHOW_TEAM$"));
        let over = self.mark(this, "SEL_CANDADO");
        self.sprite_faded(LOCK, i32::from(shown), 534.0, 268.0, 1.0, if over { 1.0 } else { 0.7 });
        if !shown {
            let text = self.own_text(this, own("txt_candado$").as_bytes());
            self.line(522.0, 267.0, text, 330.0, 0.85, DIM, Halign::Right);
            return Ok(())
        }
        if self.mark(this, "SHOW_DATA") {
            self.box_shape(38.0, 98.0, 95.0, 96.0, 6.0, PANEL_EMPTY);
            self.big_picture(this, 85.5, 146.0, 88.0, 88.0);
            if page == 1 {
                let text = self.own_text(this, b"DEX_DATA");
                self.column(&text, 41.0, 206.0, 13.0, 104.0, 0.75, DIM, Halign::Left);
            }
        }
        if !self.mark(this, &own("PLAYER$_INI")) {
            return Ok(())
        }

        let count = self.value(this, own("NUM_POKEMON$").as_bytes());
        let chosen = self.value(this, own("POKESEL$").as_bytes());
        let team: Vec<i32> = (0..6)
            .map(|i| self.field(this, own("PKMN$").as_bytes(), i).map_or(0, |v| v.round()))
            .collect();
        let place = |i: usize| {
            if page == 1 {
                (153.0 + 42.0 * i as f64, 129.0)
            } else {
                (38.0 + 42.0 * (i % 3) as f64, 204.0 + 34.0 * (i / 3) as f64)
            }
        };
        for i in 0..6 {
            let (x, y) = place(i);
            let over = self.mark(this, &format!("SEL_PK{}", i + 1));
            let selected = chosen == i as i32;
            let fill = if selected { GOLD } else if over { PANEL_SELECTED } else { PANEL_EMPTY };
            self.box_shape(x, y, 40.0, 32.0, 5.0, fill);
        }
        for (i, &pokemon) in team.iter().enumerate() {
            let (x, y) = place(i);
            // only the first ones play, if the rules say so
            let alpha = if i as i32 >= count { 0.5 } else { 1.0 };
            let icon = [pokemon.into(), (x + 20.0).into(), (y + 16.0).into(), 1.into(), (-1).into(), alpha.into()];
            self.call(context, POKEMON_ICON, &icon)?;
        }

        let level: &[u8] = if player == 1 { b"indexnivel" } else { b"nivel2" };
        if page == 1 {
            for i in 0..6 {
                let y = 181.0 + 13.0 * f64::from(i);
                let selected = chosen == i;
                if selected {
                    self.box_shape(200.0, y - 6.25, 160.0, 12.5, 4.0, PANEL_SELECTED);
                }
                let out = i >= count;
                let colour = if selected { PICKED } else if out { mix(DIM, PANEL, 0.4) } else { TEXT };
                let name = self.call_string(context, NAME_IN_PARTY, &[(player as i32).into(), i.into()])?;
                self.line(206.0, y, name, 88.0, 0.85, colour, Halign::Left);
                self.sprite(SEXES, self.number(own("pkmnsex$").as_bytes(), i as u32), 300.0, y - 3.0);
                if team[i as usize] != 0 {
                    let text = self.to_game_text(&format!("Nv {}", self.number(level, i as u32)));
                    self.line(354.0, y, text, 32.0, 0.7, DIM, Halign::Right);
                }
                for (name, x, way) in [("FLECHA1", 370.0, -1.0), ("FLECHA2", 384.0, 1.0)] {
                    let over = self.mark(this, &format!("SEL_{}_{}", name, i + 1));
                    let colour = if over { GOLD } else { DIM };
                    self.triangle([(x, y + 4.0 * way), (x - 4.0, y - 3.0 * way), (x + 4.0, y - 3.0 * way)], colour);
                }
            }
            return Ok(())
        }

        let slot = chosen.max(0) as u32;
        let name = self.call_string(context, NAME_IN_PARTY, &[(player as i32).into(), chosen.into()])?;
        self.line(346.0, 131.0, name, 200.0, 1.05, PLAYERS[player - 1], Halign::Middle);
        let text = self.to_game_text(&format!("Nv {}", self.number(level, slot)));
        self.line(524.0, 131.0, text, 40.0, 0.75, DIM, Halign::Right);
        self.box_shape(170.0, 141.0, 362.0, 115.0, 6.0, PANEL_EMPTY);
        match page {
            2 => self.versus_facts(context, player, slot),
            3 => self.versus_stats(context, team.get(slot as usize).copied().unwrap_or(0)),
            _ => self.versus_moves(context, player, slot),
        }
    }

    fn versus_facts(&mut self, context: &Context, player: usize, slot: u32) -> gml::Result<()> {
        let this = context.this;
        let lines = text_lines(&self.own_text(this, b"INFO_POKE"));
        let step = (107.0 / lines.len().max(1) as f64).min(14.0);
        for (i, line) in lines.into_iter().enumerate() {
            self.line(180.0, 145.0 + step * (i as f64 + 0.5), line, 286.0, (step / 14.0).min(0.85), TEXT, Halign::Left);
        }
        let (info, held): (&[u8], &[u8]) =
            if player == 1 { (b"info", b"objpoke1") } else { (b"info2", b"objpoke2") };
        let ball = self.number(info, slot * ROW);
        self.sprite(BALLS, ball, 500.0, 160.0);
        let item = self.number(held, slot);
        if item > 0 {
            self.box_shape(474.0, 182.0, 52.0, 60.0, 5.0, PANEL);
            self.call(context, ITEM_PICTURE, &[486.into(), 188.into(), item.into()])?;
            let name = self.call_string(context, ITEM_NAME, &[item.into()])?;
            self.line(500.0, 230.0, name, 48.0, 0.75, DIM, Halign::Middle);
        }
        Ok(())
    }

    fn versus_stats(&mut self, context: &Context, pokemon: i32) -> gml::Result<()> {
        let this = context.this;
        let kinds = [
            self.call_number(context, TYPE_1, &[pokemon.into()])?,
            self.call_number(context, TYPE_2, &[pokemon.into()])?,
        ];
        let kinds: Vec<i32> = kinds.into_iter().filter(|k| *k > 0).collect();
        let left = 351.0 - 34.0 * kinds.len() as f64;
        for (i, kind) in kinds.into_iter().enumerate() {
            self.type_pill(context, kind, left + 68.0 * i as f64 + 2.0, 146.0, 64.0, 13.0)?;
        }
        let labels = text_lines(&self.own_text(this, b"txt_stats"));
        let values = text_lines(&self.own_text(this, b"HAB_POKE"));
        for (i, label) in labels.into_iter().enumerate() {
            let y = 172.0 + 15.0 * i as f64;
            if i % 2 == 0 {
                self.box_shape(240.0, y - 7.0, 222.0, 14.0, 4.0, PANEL);
            }
            self.line(250.0, y, label, 130.0, 0.85, DIM, Halign::Left);
            if let Some(value) = values.get(i) {
                self.line(452.0, y, value.clone(), 60.0, 0.95, TEXT, Halign::Right);
            }
        }
        Ok(())
    }

    fn versus_moves(&mut self, context: &Context, player: usize, slot: u32) -> gml::Result<()> {
        let this = context.this;
        let moves: &[u8] = if player == 1 { b"attack1" } else { b"attack2" };
        for i in 1..=4u32 {
            let id = self.number(moves, slot * ROW + i);
            if id <= 0 {
                continue
            }
            let y = 157.0 + 27.5 * f64::from(i - 1);
            let id: Value = id.into();
            let kind = self.call_number(context, MOVE_TYPE, &[id.clone()])?;
            let colour = if kind > 0 { self.call_number(context, TYPE_COLOUR, &[kind.into()])? } else { BUTTON };
            self.box_shape(175.0, y - 12.0, 352.0, 24.0, 5.0, mix(colour, PANEL, 0.72));
            let name = self.call_string(context, MOVE_NAME, &[id.clone()])?;
            self.line(184.0, y, name, 136.0, 0.95, TEXT, Halign::Left);
            self.type_pill(context, kind, 326.0, y - 6.5, 58.0, 13.0)?;
            let class = self.call_number(context, MOVE_CLASS, &[id.clone()])?;
            self.sprite(CLASS_WIDE, class, 392.0, y - 7.5);
            let power = self.call_number(context, MOVE_POWER, &[id.clone()])?;
            let power = if power > 0 { power.to_string() } else { "--".to_string() };
            let cost = self.call_number(context, MOVE_PP, &[id])?;
            let power = self.to_game_text(&format!("PB {}", power));
            let cost = self.to_game_text(&format!("{} PP", cost));
            self.line(468.0, y, power, 44.0, 0.75, DIM, Halign::Right);
            self.line(518.0, y, cost, 40.0, 0.75, DIM, Halign::Right);
        }
        let label = self.own_text(this, b"txt_habPkmn");
        let ability = self.own_text(this, b"MOV_HAB");
        let text = self.with_value(context, label, Value::Str(ability))?;
        self.line(180.0, 266.5, text, 330.0, 0.85, TEXT, Halign::Left);
        Ok(())
    }
}
