//! What a battle tells: its messages and questions, the line of events, the stats of a level gained and
//! the arrows of the stats that change. Also what is seen in the open areas (goals and map) and in the
//! safari. As in the rest of the menus only the drawing is here: when each thing is seen, its keys and
//! its mouse regions are the game's. The messages and questions are the same outside of battles.

use super::{
    battle::Card,
    search::{position, rposition, MODAL},
    *,
};

const EVENTS: usize = 5997;
const LEVEL_UP: usize = 7238;
const STAT_CHANGE: usize = 6018;
const GOALS: usize = 5988;
const AREA_MAP: usize = 5976;
const AREA_ICONS: usize = 5963;
const SAFARI: usize = 9607;
const SAFARI_BATTLE: usize = 9615;
/// Messages that go over another window.
const PRIOR_MODAL: usize = 6010;
pub(super) const SCRIPTS: [(usize, u64); 8] = [
    (EVENTS, 0xc0d771460d83b13b),
    (LEVEL_UP, 0x10911ec07c3370fd),
    (STAT_CHANGE, 0x147ec487f4dd3f93),
    (GOALS, 0xefae83e444a88ca0),
    (AREA_MAP, 0x6bd7160820c905a4),
    (SAFARI, 0x3a8cc42c4ec4fe95),
    (SAFARI_BATTLE, 0x460e6638d65c061),
    (PRIOR_MODAL, 0x8d74d533580479e0),
];

/// The branches of the modal drawing for messages, questions and people who talk.
const TALK_WITH_FACE: i32 = 7292;
const TALK: i32 = 7293;
/// What is said by telephone, in the colour that the game chooses.
const TELEPHONE: i32 = 7294;
const MESSAGE: i32 = 7278;
const BIG_MESSAGE: i32 = 7279;
const QUESTION: i32 = 7280;
const BIG_QUESTION: i32 = 7281;
const RESTART: i32 = 6927;
const QUIT: i32 = 6965;
const BRANCHES: &[u8] = b"if(global.drawModalSystem=(7292))";
const BRANCHES_END: &[u8] = b"if(global.drawModalSystem=(6241))";
const BRANCHES_HASH: u64 = 0x29321cf53cf9dc25;
/// Where the first window of the modal drawing starts: before it the game only prepares the view.
const FIRST_WINDOW: &[u8] = b"if(global.drawModalSystem=(-779))";
/// The end of those scripts, that puts the view back.
const LEAVE_VIEW: &[u8] = b"global.mod_tf-=1;";

/// Scripts of the game.
const BIG_VIEW: usize = 7264;
const FACE: usize = 5920;
const BATTLE_TEXT: usize = 7295;
const CAUGHT: usize = 6967;
const POKEMON_NAME: usize = 6662;
const ITEM_NAME: usize = 6661;

/// Objects.
const DARK_FLOOR: i32 = 1559;
const EXPLORER: i32 = 16;
const TRANSITION: i32 = 273;
const SAFARI_CONTROL: i32 = 349;
const SAFARI_FIGHT: i32 = 352;
const SAFARI_POKEMON: i32 = 353;
const CAPTURE: i32 = 21;
const PARTNERS: [i32; 2] = [209, 210];

const BALLS: i32 = 63;
const SAFARI_BALL: i32 = 4;
const CHANGE_ARROWS: i32 = 2670;

const WARN: i32 = rgb(255, 146, 60);
const BAD: i32 = rgb(236, 92, 92);

/// A text of the game in its lines, without the empty ones at the end.
pub(super) fn split_lines(text: &gml::String) -> Vec<gml::String> {
    let mut lines: Vec<&[u8]> = text.as_ref().split(|b| *b == b'#').collect();
    while lines.len() > 1 && lines.last().map_or(false, |l| l.iter().all(|b| *b == b' ')) {
        lines.pop();
    }
    lines.into_iter().map(gml::String::from).collect()
}

impl Game {
    /// What the game's script does before drawing, `draw`, and what it does at the end.
    pub(super) fn inside_view(
        &mut self,
        context: &Context,
        script: usize,
        until: &[u8],
        draw: impl FnOnce(&mut Self) -> gml::Result<()>,
    ) -> gml::Result<bool> {
        self.inside_view_until(context, script, until, LEAVE_VIEW, draw)
    }

    /// The same, for the scripts that do something else before putting the view back.
    pub(super) fn inside_view_until(
        &mut self,
        context: &Context,
        script: usize,
        until: &[u8],
        from: &[u8],
        draw: impl FnOnce(&mut Self) -> gml::Result<()>,
    ) -> gml::Result<bool> {
        let Some(Some(s)) = self.assets.scripts.get(script) else { return Ok(false) };
        let source = s.source.clone();
        let source: &[u8] = source.as_ref();
        let (Some(start), Some(end)) = (position(source, until), rposition(source, from)) else { return Ok(false) };
        let (Ok(before), Ok(after)) = (self.compiler.compile(&source[..start]), self.compiler.compile(&source[end..]))
        else {
            return Ok(false)
        };
        let mut own = Context::copy_with_args(context, Default::default(), 0);
        self.execute(&before, &mut own)?;
        self.keeping_style(draw)?;
        self.execute(&after, &mut own)?;
        Ok(true)
    }

    pub(super) fn keeping_style(&mut self, draw: impl FnOnce(&mut Self) -> gml::Result<()>) -> gml::Result<()> {
        let saved = (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha);
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let result = draw(self);
        (self.draw_font_id, self.draw_halign, self.draw_valign, self.draw_alpha) = saved;
        result
    }

    pub(super) fn in_battle(&mut self, context: &Context) -> gml::Result<bool> {
        let room = self.room.id;
        Ok(self.call(context, IS_BATTLE, &[room.into()])?.is_truthy())
    }

    pub(super) fn view_corner(&self) -> (f64, f64, f64, f64) {
        self.room.views.first().map_or((0.0, 0.0, 320.0, 180.0), |v| {
            (f64::from(v.source_x), f64::from(v.source_y), f64::from(v.source_w), f64::from(v.source_h))
        })
    }

    /// Messages, questions and people who talk, anywhere in the game.
    pub(super) fn message_window(&mut self, context: &mut Context) -> gml::Result<bool> {
        let kind = self.number(b"drawModalSystem", 0);
        if !matches!(kind, TALK_WITH_FACE | TALK | TELEPHONE | MESSAGE | BIG_MESSAGE | QUESTION | BIG_QUESTION)
        {
            return Ok(false)
        }
        let Some(Some(script)) = self.assets.scripts.get(MODAL) else { return Ok(false) };
        let source: &[u8] = script.source.as_ref();
        let unchanged = match (position(source, BRANCHES), position(source, BRANCHES_END)) {
            (Some(start), Some(end)) => start < end && hash(&source[start..end]) == BRANCHES_HASH,
            _ => false,
        };
        if !unchanged {
            return Ok(false)
        }
        let context = &*context;
        self.inside_view(context, MODAL, FIRST_WINDOW, |game| {
            let text = game.global_string(b"drawModalText", 0);
            if matches!(kind, TALK_WITH_FACE | TALK) {
                return game.talk(context, text, kind == TALK_WITH_FACE)
            }
            if kind == TELEPHONE {
                let (x, y, ..) = game.view_corner();
                let colour = mix(game.number(b"drawModalParam", 0), TEXT, 0.25);
                game.phone_text(x, y, &text, colour);
                return Ok(())
            }
            let wide = matches!(kind, BIG_MESSAGE | BIG_QUESTION);
            let yes = game.global_string(b"optionSelection", 1);
            let no = matches!(kind, QUESTION | BIG_QUESTION).then(|| game.global_string(b"optionSelection", 2));
            game.message_box(context, text, wide, yes, no)
        })
    }

    pub(super) fn battle_extra(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let unchanged = |id: usize| {
            let expected = SCRIPTS.iter().find(|s| s.0 == id).map(|s| s.1);
            self.assets.scripts.get_asset(id as i32).map(|s| hash(s.source.as_ref())) == expected
        };
        if !unchanged(script) {
            return Ok(false)
        }
        let context = &*context;
        let this = context.this;
        match script {
            PRIOR_MODAL => {
                let kind = self.number(b"drawPriorModalSystem", 0);
                if !matches!(kind, MESSAGE | BIG_MESSAGE | RESTART | QUIT) {
                    return Ok(false)
                }
                self.inside_view(context, script, b"var offX, offY, Col;", |game| {
                    let text = game.global_string(b"drawModalQuestionText", 0);
                    let last = game.global_string(b"optionSelection", 50);
                    if matches!(kind, RESTART | QUIT) {
                        let yes = game.global_string(b"optionSelection", 49);
                        game.message_box(context, text, false, yes, Some(last))
                    } else {
                        game.message_box(context, text, kind == BIG_MESSAGE, last, None)
                    }
                })
            },
            EVENTS => {
                // with a partner, two cards more go in that place
                if self.number(b"showbattleevents", 0) != 0 && !self.dark_floor() && !self.together() {
                    self.keeping_style(|game| {
                        game.events(this);
                        Ok(())
                    })?;
                }
                Ok(true)
            },
            LEVEL_UP => {
                let seen = self.value(this, b"drawstats") == 1 && self.number(b"showwinexp", 0) == 1;
                if seen && self.in_battle(context)? {
                    self.keeping_style(|game| game.level_up(context))?;
                }
                Ok(true)
            },
            STAT_CHANGE => {
                if self.value(this, b"index") != -100 && !self.dark_floor() {
                    self.keeping_style(|game| {
                        game.stat_change(this);
                        Ok(())
                    })?;
                }
                Ok(true)
            },
            GOALS => self.inside_view(context, script, b"draw_set_halign(fa_left);", |game| {
                game.area_goals(this);
                Ok(())
            }),
            AREA_MAP => self.inside_view(context, script, b"draw_set_halign(fa_left);", |game| game.area_map(context)),
            SAFARI => {
                self.inside_view(context, script, b"if(instance_exists((352)))", |game| game.safari_marks(context))
            },
            _ => {
                self.keeping_style(|game| game.safari_battle(context))?;
                Ok(true)
            },
        }
    }

    /// One floor of a tower is played in the dark, without any of these marks.
    fn dark_floor(&self) -> bool {
        self.all_of(DARK_FLOOR).first().map_or(false, |&i| self.value(i, b"PISO") == 38)
    }

    /// A message with its button, or a question with its two answers. The buttons are where the game's mouse looks.
    fn message_box(
        &mut self,
        context: &Context,
        text: gml::String,
        wide: bool,
        yes: gml::String,
        no: Option<gml::String>,
    ) -> gml::Result<()> {
        let (view_x, view_y, view_w, _) = self.view_corner();
        let big = self.call(context, BIG_VIEW, &[])?.is_truthy();
        let mut x = view_x + view_w / 2.0 - 120.0;
        let y = view_y + if big { 99.0 } else { 16.0 };
        // the stats of a level gained go next to the message
        let stats = self.all_of(CONTROL).first().map_or(false, |&c| self.value(c, b"drawstats") != 0);
        if no.is_none() && stats {
            x += 50.0;
        }
        let width = if wide { 236.0 } else { 164.0 };
        let middle = x + 120.0;
        self.panel(middle - width / 2.0, y + 9.0, width, 118.0, 8.0, PANEL, EDGE, 0.75);

        let lines = split_lines(&text);
        let count = lines.len() as f64;
        let step = (84.0 / count).min(14.0);
        for (i, line) in lines.into_iter().enumerate() {
            let at = y + 57.0 + step * (i as f64 - (count - 1.0) / 2.0);
            self.line(middle, at, line, width - 16.0, (step / 14.0).min(0.95), TEXT, Halign::Middle);
        }

        let chosen = match self.global(b"drawModalSel", 0) {
            Some(Value::Real(r)) => Value::Real(r).round(),
            _ => -1,
        };
        let touch = self.number(b"touch_control", 0) != 0;
        let (touch_y, right) = if big { (259.0, 456.0) } else { (144.0, 253.0) };
        if let Some(no) = no {
            self.answer(x + 51.0, y + 105.0, 37.0, yes, chosen == 1);
            self.answer(x + 151.0, y + 105.0, 37.0, no, chosen == 0);
            if touch {
                self.touch_button(30, view_x + if big { 120.0 } else { 67.0 }, view_y + touch_y);
                self.touch_button(31, view_x + right, view_y + touch_y);
            }
        } else {
            self.answer(x + 51.0, y + 105.0, 137.0, yes, true);
            if touch {
                self.touch_button(30, view_x + right, view_y + touch_y);
            }
        }
        Ok(())
    }

    pub(super) fn answer(&mut self, x: f64, y: f64, width: f64, text: gml::String, chosen: bool) {
        let (fill, edge, colour) = if chosen { (PANEL_SELECTED, GOLD, PICKED) } else { (BUTTON, EDGE, TEXT) };
        self.panel(x, y, width, 16.0, 5.0, fill, edge, 0.75);
        self.line(x + width / 2.0, y + 8.0, text, width - 10.0, 0.85, colour, Halign::Middle);
    }

    pub(super) fn sprite_faded(&mut self, id: i32, frame: i32, x: f64, y: f64, size: f64, alpha: f64) {
        if let Some(atlas) = self.assets.sprites.get_asset(id).and_then(|s| s.get_atlas_ref(frame)) {
            self.renderer.draw_sprite(atlas, x, y, size, size, 0.0, 0xffffff, alpha);
        }
    }

    /// Someone who talks. The letters come one by one, so the lines start always at the same place.
    fn talk(&mut self, context: &Context, text: gml::String, face: bool) -> gml::Result<()> {
        let (x, y, ..) = self.view_corner();
        let nothing = gml::String::from("");
        if face {
            self.panel(x + 2.0, y + 98.0, 42.0, 40.0, 7.0, PANEL, EDGE, 0.75);
        }
        self.said(x, y, if face { &nothing } else { &text });
        if face {
            // without the edge between the picture and the text
            self.box_shape(x + 2.75, y + 131.0, 40.5, 8.0, 0.0, PANEL);
            let who = self.global(b"drawModalParam", 0).unwrap_or_else(|| Value::from(0));
            self.call(context, FACE, &[who])?;
            self.draw_valign = Valign::Top;
            let name = self.global_string(b"drawModalMenuText", 0);
            let width = (f64::from(self.text_width(name.clone(), FONT_SMALL)) * 0.85 + 18.0).clamp(60.0, 200.0);
            self.panel(x + 48.0, y + 115.0, width, 16.0, 5.0, BUTTON, EDGE, 0.75);
            self.line(x + 48.0 + width / 2.0, y + 123.0, name, width - 12.0, 0.85, PICKED, Halign::Middle);
        }
        if face {
            self.said_lines(x, y, &text);
        }
        Ok(())
    }

    /// The box of what is said, at the bottom.
    pub(super) fn said(&mut self, x: f64, y: f64, text: &gml::String) {
        self.panel(x + 2.0, y + 134.0, 316.0, 42.0, 7.0, PANEL, EDGE, 0.75);
        self.said_lines(x, y, text);
    }

    fn said_lines(&mut self, x: f64, y: f64, text: &gml::String) {
        for (i, line) in split_lines(text).into_iter().enumerate() {
            self.line(x + 14.0, y + 147.5 + 15.0 * i as f64, line, 292.0, 0.95, TEXT, Halign::Left);
        }
    }

    /// A line that is not fully seen.
    pub(super) fn faded_line(&mut self, x: f64, y: f64, text: gml::String, width: f64, size: f64, colour: i32, alpha: f64, align: Halign) {
        let full = f64::from(self.text_width(text.clone(), FONT_SMALL)).max(1.0);
        let size = (width / full).min(size);
        self.menu_string_faded(x, y - 7.3 * size, text, FONT_SMALL, size, colour, align, alpha.clamp(0.0, 1.0));
    }

    /// The last two things that have happened, the newest one above. A new one pushes them down.
    fn events(&mut self, this: usize) {
        let alpha = self.field(this, b"ALPHA", 0).map_or(1.0, f64::from);
        let moved = self.field(this, b"movimiento", 0).map_or(0.0, f64::from);
        let share = (moved / 16.0).clamp(0.0, 1.0);
        let coming = if moved != 0.0 { self.field(this, b"buffer", 0) } else { None };
        let mut rows = Vec::new();
        for (value, y, size, colour, seen) in [
            (coming, 273.0, 0.9, TEXT, share),
            (self.field(this, b"spr1", 0), 289.0, 0.9 - 0.1 * share, mix(TEXT, DIM, share), 1.0),
            (self.field(this, b"spr2", 0), 305.0, 0.8, DIM, 1.0 - share),
        ] {
            if let Some(Value::Str(text)) = value {
                if !text.as_ref().is_empty() {
                    rows.push((text, y + moved, size, colour, seen));
                }
            }
        }
        if rows.is_empty() {
            return
        }
        self.box_alpha(69.0, 279.0, 438.0, 37.0, 7.0, BACK, (alpha - 0.2).max(0.0));
        for (text, y, size, colour, seen) in rows {
            let bytes: Vec<u8> = text.as_ref().iter().map(|b| if *b == b'#' { b' ' } else { *b }).collect();
            self.faded_line(81.0, y, bytes.as_slice().into(), 414.0, size, colour, alpha * seen, Halign::Left);
        }
    }

    /// The new stats of the Pokémon that has gained a level.
    fn level_up(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let active = self.number(b"actual1", 0).max(0) as u32;
        let values = [
            self.number(b"MAX_PS_1", active),
            self.number(b"MAX_PP_1", active),
            self.value(this, b"sh_stat_atk"),
            self.value(this, b"sh_stat_def"),
            self.value(this, b"sh_stat_atk_sp"),
            self.value(this, b"sh_stat_def_sp"),
            self.value(this, b"sh_stat_vel"),
        ];
        self.panel(102.0, 108.0, 130.0, 118.0, 8.0, PANEL, EDGE, 0.75);
        for (i, value) in values.into_iter().enumerate() {
            let label = self.call_string(context, BATTLE_TEXT, &[(176 + i as i32).into()])?;
            let label: Vec<u8> = label.as_ref().iter().copied().filter(|b| !matches!(b, b'#' | b':')).collect();
            let y = 122.0 + 15.0 * i as f64;
            if i % 2 == 0 {
                self.box_shape(107.0, y - 7.0, 120.0, 14.0, 4.0, PANEL_EMPTY);
            }
            self.line(113.0, y, label.as_slice().into(), 72.0, 0.8, DIM, Halign::Left);
            let value = self.to_game_text(&value.to_string());
            self.line(221.0, y, value, 34.0, 0.9, TEXT, Halign::Right);
        }
        Ok(())
    }

    /// The name of a stat that goes up or down, over its Pokémon and over those that share its place.
    fn stat_change(&mut self, this: usize) {
        let target = self.value(this, b"OBJETIVO");
        let Some(target) = self.room.instance_list.get_by_instid(target).or_else(|| self.all_of(target).first().copied())
        else {
            return
        };
        let (rise, apart) = (self.value(this, b"ALTURA"), self.value(this, b"DIF"));
        let (x, y) = self.place(this);
        let mut places = vec![(x, y + f64::from(rise))];
        let partners = match self.room.instance_list.get(target).object_index.get() {
            0 | 208 => Some(PARTNERS[0]),
            4 | 1118 => Some(PARTNERS[1]),
            _ => None,
        };
        if let Some(object) = partners {
            let active = self.value(target, b"ACTUAL");
            for partner in self.all_of(object) {
                if self.value(partner, b"ACTUAL") == active {
                    let (x, y) = self.place(partner);
                    places.push((x, y + f64::from(rise - apart)));
                }
            }
        }
        let alpha = f64::from(self.room.instance_list.get(this).image_alpha.get()).clamp(0.0, 1.0);
        let colour = mix(self.value(this, b"color"), TEXT, 0.35);
        let index = self.value(this, b"index");
        let name = match self.field(this, b"stat_name", 0) {
            Some(Value::Str(s)) => s,
            _ => return,
        };
        let text = 0.8 * f64::from(self.text_width(name.clone(), FONT_SMALL));
        let width = 24.0 + text;
        for (x, y) in places {
            let left = x - width / 2.0;
            self.box_alpha(left - 5.0, y - 6.5, width + 10.0, 13.0, 5.0, BACK, 0.6 * alpha);
            self.sprite_faded(CHANGE_ARROWS, index, left + 9.6, y, 0.8, alpha);
            self.faded_line(left + 24.0, y, name.clone(), text + 1.0, 0.8, colour, alpha, Halign::Left);
        }
    }

    /// What has to be done in an open area.
    fn area_goals(&mut self, this: usize) {
        let place = self.number(b"index_place", 0).max(0) as u32;
        let (title, texts, done, count): (&[u8], &[u8], &[u8], u32) =
            match self.field(this, b"labCompleted", place).map_or(0, |v| v.round()) {
                0 => (b"txt_objetivo", b"TXT_MISSION", b"missionCompleted", 3),
                2 => (b"txt_objetivo_fin", b"TXT_FINAL", b"finalCompleted", 2),
                _ => return,
            };
        let (x, y, ..) = self.view_corner();
        let (x, y) = (x + 8.0, y + 54.0);
        let height = 30.0 + 20.0 * f64::from(count);
        self.panel(x, y, 226.0, height, 7.0, PANEL, EDGE, 0.75);
        let title = match self.field(this, title, 0) {
            Some(Value::Str(s)) => s,
            _ => gml::String::from(""),
        };
        self.line(x + 113.0, y + 12.5, title, 200.0, 0.95, GOLD, Halign::Middle);
        for i in 0..count {
            let Some(Value::Str(text)) = self.field(this, texts, i) else { continue };
            if text.as_ref().is_empty() {
                continue
            }
            // the goals of a place are kept in two dimensions
            let index = if count == 3 { i * 32000 + place } else { i };
            let ready = self.field(this, done, index).map_or(false, |v| v.is_truthy());
            let middle = y + 33.0 + 20.0 * f64::from(i);
            self.box_shape(x + 6.0, middle - 8.5, 214.0, 17.0, 5.0, PANEL_EMPTY);
            self.box_shape(x + 12.0, middle - 2.5, 5.0, 5.0, 2.5, if ready { HP_GOOD } else { mix(DIM, PANEL, 0.5) });
            // how many are done goes apart, small
            let bytes: &[u8] = text.as_ref();
            let (name, amount) = match rposition(bytes, b" (") {
                Some(at) if bytes.last() == Some(&b')') => (&bytes[..at], &bytes[at + 2..bytes.len() - 1]),
                _ => (bytes, &b""[..]),
            };
            let colour = if ready { HP_GOOD } else { TEXT };
            self.line(x + 24.0, middle, name.into(), 150.0, 0.85, colour, Halign::Left);
            self.line(x + 213.0, middle, amount.into(), 34.0, 0.7, DIM, Halign::Right);
        }
    }

    /// The map of the open area; the marks on it are placed by the game.
    fn area_map(&mut self, context: &Context) -> gml::Result<()> {
        let (x, y, ..) = self.view_corner();
        self.panel(x + 456.0, y + 188.0, 114.0, 130.0, 7.0, PANEL, EDGE, 0.75);
        let title = match self.field(context.this, b"txt_map", 0) {
            Some(Value::Str(s)) => s,
            _ => gml::String::from(""),
        };
        self.line(x + 513.0, y + 200.5, title, 100.0, 0.9, GOLD, Halign::Middle);
        self.box_shape(x + 460.0, y + 212.0, 106.0, 102.0, 5.0, mix(DIM, PANEL_EMPTY, 0.75));
        let marks = [
            (1555, 7),
            (1553, 7),
            (1554, 7),
            (1544, 2),
            (4, 2),
            (210, 2),
            (1550, 3),
            (1539, 6),
            (1546, 6),
            (1540, 4),
            (1542, 5),
            (1543, 1),
            (0, 0),
        ];
        for (object, mark) in marks {
            self.call(context, AREA_ICONS, &[object.into(), mark.into()])?;
        }
        Ok(())
    }

    fn few_left(amount: i32) -> i32 {
        match amount {
            6.. => TEXT,
            1..=5 => HP_HALF,
            _ => BAD,
        }
    }

    /// The berry that will be thrown, in a battle of the safari; the time and the balls, while walking.
    fn safari_marks(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let (x, y, _, view_h) = self.view_corner();
        if !self.all_of(SAFARI_FIGHT).is_empty() {
            let (x, y) = (x + 78.0, y + view_h - 28.0);
            let chosen = self.number(b"baya_asign", 0);
            let berry = u32::try_from(chosen).map_or(0, |i| self.number(b"ObBaya", i));
            self.panel(x, y, 140.0, 20.0, 6.0, PANEL, EDGE, 0.75);
            if berry > 0 {
                let left = self.number(b"nObBaya", chosen as u32);
                self.call(context, ITEM_ICON, &[berry.into(), (x + 13.0).into(), (y + 10.0).into(), 0.8.into()])?;
                let name = self.call_string(context, ITEM_NAME, &[berry.into()])?;
                self.line(x + 68.0, y + 10.0, name, 82.0, 0.85, TEXT, Halign::Middle);
                let left = self.to_game_text(&format!("x{}", left));
                self.line(x + 134.0, y + 10.0, left, 22.0, 0.7, DIM, Halign::Right);
            } else {
                let text = self.to_game_text("Sin baya asignada");
                self.line(x + 70.0, y + 10.0, text, 120.0, 0.8, DIM, Halign::Middle);
            }
        } else if self.all_of(EXPLORER).is_empty() {
            return Ok(())
        }
        if !self.all_of(TRANSITION).is_empty() || self.value(this, b"show_more_info") == 0 {
            return Ok(())
        }
        let seconds = self.value(this, b"tiempo").max(0) / 30;
        let balls = self.value(this, b"safariballs");
        let (x, y) = (x + 4.0, y + 6.0);
        self.panel(x, y, 96.0, 38.0, 6.0, PANEL, EDGE, 0.75);
        let time_colour = match seconds {
            60.. => TEXT,
            20..=59 => HP_HALF,
            _ => WARN,
        };
        let rows = [
            (11.5, "Tiempo", format!("{}:{:02}", seconds / 60, seconds % 60), time_colour),
            (26.5, "Safari Balls", balls.to_string(), Self::few_left(balls)),
        ];
        for (at, label, value, colour) in rows {
            let (label, value) = (self.to_game_text(label), self.to_game_text(&value));
            self.line(x + 8.0, y + at, label, 52.0, 0.75, DIM, Halign::Left);
            self.line(x + 88.0, y + at, value, 28.0, 0.9, colour, Halign::Right);
        }
        Ok(())
    }

    /// The same cards as in the other battles, with what is known of a Pokémon of the safari.
    fn safari_battle(&mut self, context: &Context) -> gml::Result<()> {
        let this = context.this;
        let pokemon = self.number(b"pkmn2", 0);
        let present = !self.all_of(SAFARI_POKEMON).is_empty();
        if self.call(context, CAUGHT, &[pokemon.into()])?.is_truthy() {
            self.panel(450.0, 6.0, 41.0, 27.0, 5.0, PANEL, EDGE, 0.75);
            self.sprite(BALLS, 0, 470.0, 19.0);
        }
        if present {
            let real = |game: &Self, name: &[u8]| game.global(name, 0).map_or(0.0, f64::from);
            // the types are only known in the easier games
            let kinds = if self.number(b"dificultad", 0) <= 2 {
                [b"tipoA2", b"tipoB2"].iter().map(|n| self.number(*n, 0)).filter(|k| *k > 0).collect()
            } else {
                Vec::new()
            };
            let card = Card {
                x: 309.0,
                y: 6.0,
                name: self.call_string(context, POKEMON_NAME, &[pokemon.into()])?,
                level: self.number(b"nivel2", 0),
                sex: self.number(b"pkmnsex2", 0),
                mega: false,
                shiny: false,
                hp: (real(self, b"PS_2"), real(self, b"MAX_PS_2")),
                energy: (real(self, b"PP_2"), real(self, b"MAX_PP_2")),
                numbers: 0,
                kinds,
                status: self.number(b"STD2", 0),
                item: self.number(b"objpoke2", 0) != 0,
            };
            self.draw_card(context, card)?;
        } else if self.value(this, b"DIBUJA_PORCENTAJE") != 0 {
            if let Some(&capture) = self.all_of(CAPTURE).first() {
                let share = self.to_game_text(&format!("{}%", self.value(capture, b"POS")));
                self.panel(445.0, 46.0, 40.0, 17.0, 5.0, PANEL, EDGE, 0.75);
                self.line(465.0, 54.5, share, 34.0, 0.9, TEXT, Halign::Middle);
            }
        }
        if let Some(&control) = self.all_of(SAFARI_CONTROL).first() {
            let balls = self.value(control, b"safariballs");
            self.panel(275.0, 6.0, 26.0, 27.0, 5.0, PANEL, EDGE, 0.75);
            self.sprite_faded(BALLS, SAFARI_BALL, 288.0, 15.0, 0.85, 1.0);
            let left = self.to_game_text(&balls.to_string());
            self.line(288.0, 26.5, left, 21.0, 0.75, Self::few_left(balls), Halign::Middle);
        }
        Ok(())
    }
}
