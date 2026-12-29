//! The windows of the mod (v10.57): the main menu with its sections, the long lists, the windows of
//! options and "Modos de juego". One frame with rounded rows that is measured from what can be seen and
//! from the letters in use. What is open, what is chosen and what the keys do are the game's; the places
//! for the mouse are given to it, so that they are the ones that are drawn.

use super::{search::MODAL, *};

pub(super) const BG: i32 = rgb(10, 18, 32);
pub(super) const PANEL_BACK: i32 = rgb(16, 28, 46);
pub(super) const ROW: i32 = rgb(24, 40, 64);
pub(super) const CHOSEN: i32 = rgb(38, 70, 110);
pub(super) const LINE: i32 = rgb(120, 170, 220);
pub(super) const TITLE: i32 = rgb(200, 225, 255);
pub(super) const WORDS: i32 = rgb(220, 230, 240);
pub(super) const FAINT: i32 = rgb(140, 160, 190);
const ON: i32 = rgb(110, 200, 170);
pub(super) const ACCENT: i32 = rgb(230, 170, 110);
const DANGER_WORDS: i32 = rgb(255, 176, 160);
const DANGER_BACK: i32 = rgb(110, 40, 48);

/// Size of the letters of the rows (all columns the same) and of the lines below.
const SIZE: f64 = 0.82;
const SMALL: f64 = 0.75;
const GAP: f64 = 1.5;
/// Frames that the last window is kept while the mod opens the next one.
const KEPT: u8 = 8;

const LONG_LIST: i32 = -777;
const POKEMON_NAME: usize = 6662;
const FIRST_WINDOW: &[u8] = b"if(global.drawModalSystem=(-779))";

/// `mf_d` of the windows of "Modos de juego" that have something of their own.
const DIFFICULTY: i32 = 2;
const INCUBATOR: i32 = 4;
const RECORD: i32 = 5;
const PICK: i32 = 7;
/// "Personaje y rival" (mods since v10.61): `mf_pt` is a sprite to preview, `mf_dn` > 0 a row that changes something.
const CHARS: i32 = 8;

/// What a click does, as the scripts of the mod understand it.
const PICK_ROW: i32 = 1;
const PICK_SECTION: i32 = 2;
const CLOSE: i32 = 3;
const LESS: i32 = 4;
const MORE: i32 = 5;
const ENTER_SECTION: i32 = 6;

#[derive(Clone)]
enum Kind {
    Plain,
    Info,
    Danger,
    Button { sure: bool, danger: bool },
    Value { text: gml::String, arrows: bool },
    Opens,
    Switch { on: bool, dim: bool },
    Egg(i32),
}

#[derive(Clone)]
struct Item {
    text: gml::String,
    kind: Kind,
    click: Option<(i32, i32)>,
}

#[derive(Clone)]
struct Column {
    items: Vec<Item>,
    chosen: Option<usize>,
    /// The keys move in this column.
    focused: bool,
}

#[derive(Clone)]
struct Detail {
    name: gml::String,
    pictures: Vec<i32>,
    eggs: bool,
    short: gml::String,
    egg: Option<i32>,
    level: i32,
    chip: Option<(gml::String, i32)>,
    /// Sprite shown above the text, only in "Personaje y rival".
    portrait: Option<i32>,
    chars: bool,
}

#[derive(Clone)]
enum Side {
    None,
    Pokemon { sprite: i32, frame: i32, name: gml::String },
    Mode(Detail),
    Stock(Stock),
}

/// "Completar mochila" (mods since v10.62): what is missing of the category that is chosen.
#[derive(Clone)]
struct Stock {
    name: gml::String,
    items: Vec<i32>,
    total: i32,
    missing: i32,
}

#[derive(Clone)]
pub struct Window {
    title: gml::String,
    counter: Option<(gml::String, i32)>,
    close: bool,
    sections: Option<Column>,
    list: Option<Column>,
    side: Side,
    /// The long explanation of the chosen row; without one its whole name is shown.
    about: Option<gml::String>,
    help: gml::String,
}

/// The number that the mod writes in front of its rows ("3. ").
fn without_number(text: &gml::String) -> gml::String {
    let bytes = text.as_ref();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && bytes[digits..].starts_with(b". ") {
        bytes[digits + 2..].into()
    } else {
        text.clone()
    }
}

#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Words {
    x: f64,
    y: f64,
    text: gml::String,
    size: f64,
    colour: i32,
    align: Halign,
}

/// What is left to draw when every background is done.
#[derive(Default)]
struct Page {
    words: Vec<Words>,
    icons: Vec<[Value; 6]>,
    items: Vec<[Value; 4]>,
    sprites: Vec<(i32, i32, f64, f64, f64, f64)>,
    crosses: Vec<(f64, f64)>,
    clicks: Vec<(i32, i32, Area)>,
}

impl Page {
    fn say(&mut self, x: f64, y: f64, text: gml::String, size: f64, colour: i32, align: Halign) {
        self.words.push(Words { x, y, text, size, colour, align });
    }
}

impl Game {
    /// The window of options or the long list of the mod that is open.
    pub(super) fn panel_window(&mut self, context: &Context, kind: i32) -> gml::Result<()> {
        let window = match kind {
            LONG_LIST => self.panel_list(context)?,
            _ => {
                self.set_global(b"mf_ok", 1.into());
                self.panel_options(context)?
            },
        };
        self.panel_draw(context, &window, true)?;
        self.panel_kept = Some((window, 0));
        // tells the mod's draw script to call between two windows
        self.set_global(b"mod_keep", 1.into());
        Ok(())
    }

    /// Between one window of the mod and the next one the last one stays on screen.
    pub(super) fn panel_between(&mut self, context: &mut Context) -> gml::Result<bool> {
        if self.number(b"drawModalSystem", 0) != -1 {
            return Ok(false)
        }
        // with no window open the mod's draw script only calls to keep the panel: nothing else to do
        if !self.global(b"mod_go", 0).map_or(false, |v| v.is_truthy()) {
            return Ok(true)
        }
        let Some((window, frames)) = self.panel_kept.take() else { return Ok(true) };
        if frames >= KEPT {
            return Ok(true)
        }
        // the script stops at once when no window is open
        self.set_global(b"drawModalSystem", LONG_LIST.into());
        let context = &*context;
        let drawn = self.inside_view(context, MODAL, FIRST_WINDOW, |game| game.panel_draw(context, &window, false));
        self.set_global(b"drawModalSystem", (-1).into());
        self.panel_kept = Some((window, frames + 1));
        drawn.map(|_| true)
    }

    fn panel_words(&mut self, text: &str) -> gml::String {
        self.to_game_text(text)
    }

    fn panel_width(&mut self, text: &gml::String, size: f64) -> f64 {
        f64::from(self.text_width(text.clone(), FONT_SMALL)) * size
    }

    /// The text, cut with "..." when it doesn't fit: the letters are never made smaller.
    fn panel_cut(&mut self, text: &gml::String, width: f64, size: f64) -> (gml::String, bool) {
        if self.panel_width(text, size) <= width {
            return (text.clone(), false)
        }
        let mut letters: Vec<char> = self.decode_str(text.as_ref()).chars().collect();
        loop {
            letters.pop();
            let shown: String = letters.iter().collect();
            let shown = self.panel_words(&format!("{}...", shown.trim_end()));
            if letters.is_empty() || self.panel_width(&shown, size) <= width {
                return (shown, true)
            }
        }
    }

    fn panel_keys(&mut self, context: &Context) -> gml::Result<(String, String)> {
        let yes = self.key_label(context, b"key_ex_dialogo1")?;
        let no = self.key_label(context, b"key_ex_dialogo2")?;
        Ok((self.decode_str(yes.as_ref()).into_owned(), self.decode_str(no.as_ref()).into_owned()))
    }

    /// The main menu, a section of it or any other long list.
    fn panel_list(&mut self, context: &Context) -> gml::Result<Window> {
        let total = self.number(b"drawModalParam", 0) + 1;
        let chosen = match self.number(b"drawModalSel", 0) {
            0 => total,
            n => n,
        };
        self.set_global(b"drawModalIni", 1.max((chosen - 4).min(total - 8)).into());
        let (yes, no) = self.panel_keys(context)?;
        let main = self.number(b"mod_pn", 0) == 1;
        let section = if main { self.number(b"mod_sidx", 0) } else { self.number(b"mod_sw", 0) };
        let inside = main && self.number(b"mod_pl", 0) == 1;
        let narrow = self.view_corner().2 < 270.0;

        let mut sections = (section > 0).then(|| {
            let count = self.number(b"mod_sn", 0);
            let click = |s: i32| main.then_some((PICK_SECTION, s));
            let mut items: Vec<Item> = (1..=count)
                .map(|s| Item { text: self.shown(b"mod_st", s), kind: Kind::Plain, click: click(s) })
                .collect();
            if main {
                let text = self.panel_words("Salir");
                items.push(Item { text, kind: Kind::Danger, click: click(count + 1) });
            }
            let last = items.len().saturating_sub(1);
            Column { items, chosen: Some((section.max(1) as usize - 1).min(last)), focused: main && !inside }
        });

        let list = if main && !inside {
            // what is inside the section under the cursor
            let preview = self.shown(b"mod_sp", section);
            let items: Vec<Item> = preview
                .as_ref()
                .split(|b| *b == b'|')
                .filter(|p| !p.is_empty())
                .map(|p| Item { text: p.into(), kind: Kind::Info, click: Some((ENTER_SECTION, section)) })
                .collect();
            (!narrow && !items.is_empty()).then_some(Column { items, chosen: None, focused: false })
        } else {
            // a row of the mod that ends in ": Sí" or ": No" shows a switch in place of the word
            let ends = [(self.to_game_text(": Sí"), true), (self.to_game_text(": No"), false)];
            let items: Vec<Item> = (1..=total)
                .map(|row| {
                    let last = row == total;
                    let text =
                        if last { self.shown(b"drawModalMenuText", 0) } else { self.shown(b"optionSelection", row) };
                    let mut text = without_number(&text);
                    let mut kind = if last { Kind::Danger } else { Kind::Plain };
                    if main && !last {
                        let found = ends.iter().find_map(|(end, on)| {
                            text.as_ref().strip_suffix(end.as_ref()).map(|label| (gml::String::from(label), *on))
                        });
                        if let Some((label, on)) = found {
                            text = label;
                            kind = Kind::Switch { on, dim: false };
                        }
                    }
                    Item { text, kind, click: Some((PICK_ROW, row)) }
                })
                .collect();
            Some(Column { items, chosen: Some((chosen - 1).max(0) as usize), focused: true })
        };
        if narrow && (inside || !main) {
            sections = None;
        }

        let help = if main && !inside {
            format!("{} / Der.: entrar  ·  {} / Esc: cerrar", yes, no)
        } else if main {
            format!("{}: elegir  ·  {} / Izq. / Esc: secciones", yes, no)
        } else {
            format!("{}: elegir  ·  {} / Izq.: volver  ·  Der.: avanzar", yes, no)
        };
        let counter = if main {
            None
        } else {
            Some((self.panel_words(&format!("{}/{}", chosen, total)), FAINT))
        };
        Ok(Window {
            title: self.global_string(b"drawModalText", 0),
            counter,
            close: true,
            sections,
            list,
            side: Side::None,
            about: None,
            help: self.panel_words(&help),
        })
    }

    fn panel_option(&self, row: i32) -> gml::String {
        let options = self.shown(b"mf_o", row);
        let at = self.number(b"mf_v", row.max(0) as u32).max(0) as usize;
        options.as_ref().split(|b| *b == b'|').nth(at).unwrap_or(b"").into()
    }

    /// The options of the mod: 1 a number, 2 one of several, 3 a button, 4 a button that asks twice,
    /// 5 something that is chosen in another window, 0 only text. With `mf_d` it is "Modos de juego".
    fn panel_options(&mut self, context: &Context) -> gml::Result<Window> {
        let total = self.number(b"mf_n", 0);
        let chosen = self.number(b"mf_s", 0);
        let window = self.number(b"mf_d", 0);
        let modes = window > 0;
        let eggs = window == INCUBATOR;
        // in the window of the difficulty the switches do nothing while the first row is "Normal"
        let sleeping = window == DIFFICULTY && self.number(b"mf_v", 1) == 0;
        // a row whose options are exactly "No|Sí", in any window of options
        let yes_no = self.to_game_text("No|Sí");
        let is_switch = |game: &Self, row: i32| {
            game.number(b"mf_k", row.max(0) as u32) == 2 && game.shown(b"mf_o", row).as_ref() == yes_no.as_ref()
        };

        let mut items = Vec::new();
        for row in 1..=total {
            let kind = self.number(b"mf_k", row as u32);
            let text = self.shown(b"mf_t", row);
            let mut click = (kind != 0).then_some((PICK_ROW, row));
            let item = match kind {
                1 => Kind::Value { text: self.shown(b"mf_v", row), arrows: true },
                2 if is_switch(self, row) => {
                    let on = self.number(b"mf_v", row as u32) == 1;
                    // a click anywhere in the row changes it
                    click = Some((MORE, row));
                    Kind::Switch { on, dim: sleeping }
                },
                2 => Kind::Value { text: self.panel_option(row), arrows: true },
                3 if modes && eggs && row <= 6 => {
                    if self.shown(b"mf_dp", row).as_ref().is_empty() {
                        Kind::Plain
                    } else {
                        Kind::Egg(self.number(b"mf_dn", row as u32))
                    }
                },
                3 if window == CHARS && self.number(b"mf_dn", row as u32) <= 0 => Kind::Plain,
                3 if modes => Kind::Opens,
                3 => Kind::Button { sure: false, danger: false },
                4 => Kind::Button { sure: self.number(b"mf_c", 0) == row, danger: true },
                5 => {
                    let value = self.shown(b"mf_o", row);
                    click = Some((PICK_ROW, row));
                    Kind::Value { text: value, arrows: false }
                },
                _ => Kind::Info,
            };
            items.push(Item { text: without_number(&text), kind: item, click });
        }
        let list = Some(Column { items, chosen: (chosen > 0).then(|| chosen as usize - 1), focused: true });

        let kind = self.number(b"mf_k", chosen.max(0) as u32);
        let (yes, no) = self.panel_keys(context)?;
        let action = match kind {
            1 => "Izq./Der. o escribe el número".to_string(),
            2 => "Izq./Der.: cambiar".to_string(),
            3 if modes && eggs && chosen <= 6 && !self.shown(b"mf_dp", chosen).as_ref().is_empty() => {
                format!("{}: adelantar", yes)
            },
            3 if modes && eggs && chosen <= 6 => "Hueco vacío".to_string(),
            3 if window == RECORD && chosen < total => "Solo para mirar".to_string(),
            3 if window == CHARS && self.number(b"mf_dn", chosen.max(0) as u32) > 0 => format!("{}: cambiar", yes),
            3 if window == CHARS => "Solo para mirar".to_string(),
            3 => format!("{}: aplicar", yes),
            4 => format!("{} dos veces: aplicar", yes),
            _ => format!("{}: elegir", yes),
        };
        let leave = if window == PICK {
            "Sale con ¡A combatir!".to_string()
        } else if kind == 1 || kind == 2 {
            format!("{} / Esc: volver", no)
        } else {
            format!("{} / Izq. / Esc: volver", no)
        };
        let help = self.panel_words(&format!("{}  ·  {}", action, leave));

        let counter = if window == 1 {
            // in every options row the first one is "off"
            let on = (1..=total)
                .filter(|row| self.number(b"mf_k", *row as u32) == 2 && self.number(b"mf_v", *row as u32) > 0)
                .count();
            Some((self.panel_words(&format!("Activas: {}", on)), ACCENT))
        } else if window == PICK {
            let on = (1..=total).filter(|row| is_switch(self, *row) && self.number(b"mf_v", *row as u32) > 0).count();
            Some((self.panel_words(&format!("Elegidos: {}/4", on)), if on == 4 { ON } else { FAINT }))
        } else {
            None
        };

        let pokemon = self.number(b"mf_p", 0);
        let stock = !modes && self.number(b"mf_b", 0) == 1;
        let side = if stock {
            // the category is the one of the first row, or a fixed one while the amount is asked
            let at = match self.number(b"mf_bs", 0) {
                n if n >= 0 => n,
                _ => self.number(b"mf_v", 1).max(0),
            };
            Side::Stock(Stock {
                name: self.shown(b"mf_bo", 0).as_ref().split(|b| *b == b'|').nth(at as usize).unwrap_or(b"").into(),
                items: String::from_utf8_lossy(self.shown(b"mf_bi", at).as_ref())
                    .split('|')
                    .filter_map(|n| n.parse().ok())
                    .collect(),
                total: self.number(b"mf_bt", at as u32),
                missing: self.number(b"mf_bf", at as u32),
            })
        } else if modes {
            let pictures: Vec<i32> = String::from_utf8_lossy(self.shown(b"mf_dp", chosen).as_ref())
                .split('|')
                .filter_map(|n| n.parse().ok())
                .take(if window == CHARS { 6 } else { 4 })
                .collect();
            let level = self.number(b"mf_dn", chosen.max(0) as u32);
            let chip = match kind {
                2 if is_switch(self, chosen) => {
                    let on = self.number(b"mf_v", chosen as u32) == 1;
                    Some((self.panel_words(if on { "ACTIVADO" } else { "DESACTIVADO" }), if on { ON } else { FAINT }))
                },
                1 => Some((self.shown(b"mf_v", chosen), ACCENT)),
                2 => Some((self.panel_option(chosen), ACCENT)),
                3 if eggs && !pictures.is_empty() => Some((self.panel_words(&format!("{}%", level)), ACCENT)),
                3 if level > 0 && window != CHARS => {
                    let word = ["", "Fácil", "Normal", "Difícil", "Extremo"][level.min(4) as usize];
                    Some((self.panel_words(word), ACCENT))
                },
                _ => None,
            };
            Side::Mode(Detail {
                name: without_number(&self.shown(b"mf_t", chosen)),
                egg: (eggs && !pictures.is_empty()).then_some(level),
                level: if kind == 3 && !eggs && window != CHARS { level.clamp(0, 4) } else { 0 },
                portrait: (window == CHARS).then(|| self.number(b"mf_pt", chosen.max(0) as u32)).filter(|s| *s >= 0),
                chars: window == CHARS,
                pictures,
                eggs,
                short: self.shown(b"mf_dr", chosen),
                chip,
            })
        } else if pokemon > 0 {
            Side::Pokemon {
                sprite: self.number(b"mf_l", 0),
                frame: self.number(b"mf_f", 0),
                name: self.call_string(context, POKEMON_NAME, &[pokemon.into()])?,
            }
        } else {
            Side::None
        };

        let section = self.number(b"mod_sw", 0);
        let narrow = self.view_corner().2 < 270.0;
        let sections = (section > 0 && !modes && !stock && pokemon <= 0 && !narrow).then(|| {
            let items: Vec<Item> = (1..=self.number(b"mod_sn", 0))
                .map(|s| Item { text: self.shown(b"mod_st", s), kind: Kind::Plain, click: None })
                .collect();
            Column { items, chosen: Some(section as usize - 1), focused: false }
        });

        Ok(Window {
            title: self.global_string(b"drawModalText", 0),
            counter,
            close: true,
            sections,
            list,
            side,
            about: modes.then(|| self.shown(b"mf_dt", chosen)),
            help,
        })
    }

    fn panel_draw(&mut self, context: &Context, window: &Window, live: bool) -> gml::Result<()> {
        let (vx, vy, vw, vh) = self.view_corner();
        let tall = self.panel_words("Ágj");
        self.draw_font_id = FONT_SMALL;
        let letter = f64::from(self.get_string_size(tall, None, None).1).max(8.0);
        let row_h = (letter * SIZE).round() + 2.0;
        let line_h = (letter * SMALL).round();

        let widest = if window.sections.is_some() || !matches!(window.side, Side::None) { 400.0 } else { 340.0 };
        let w = (vw - 10.0).min(widest).floor();
        let h = (vh - 6.0).min(230.0).floor();
        let x = vx + ((vw - w) / 2.0).floor();
        let y = vy + ((vh - h) / 2.0).floor();
        let inner = w - 14.0;
        let mut page = Page::default();

        // the columns: sections on the left, rows in the middle, detail on the right
        let side_w = match window.side {
            Side::None => 0.0,
            Side::Pokemon { .. } => (inner * 0.3).min(96.0).floor(),
            Side::Mode(ref detail) if detail.chars => (inner * 0.44).min(150.0).floor(),
            Side::Mode(_) | Side::Stock(_) => (inner * 0.34).min(128.0).floor(),
        };
        let sections_w = match &window.sections {
            Some(column) if window.list.is_some() => {
                let mut longest: f64 = 0.0;
                for item in &column.items {
                    longest = longest.max(self.panel_width(&item.text, SIZE));
                }
                (longest + 23.0).clamp(84.0, (inner * 0.42).max(84.0)).ceil()
            },
            Some(_) => inner,
            None => 0.0,
        };
        let taken = if sections_w > 0.0 && window.list.is_some() { sections_w + 4.0 } else { 0.0 };
        let list_w = inner - taken - if side_w > 0.0 { side_w + 4.0 } else { 0.0 };

        // below: the whole name or the explanation, and the keys
        let chosen_name = |column: &Option<Column>| {
            column.as_ref().filter(|c| c.focused).and_then(|c| Some(c.items.get(c.chosen?)?.text.clone()))
        };
        let mut about: Vec<gml::String> = match &window.about {
            Some(text) => {
                let most = if matches!(window.side, Side::Mode(ref d) if d.chars) { 3 } else { 2 };
                self.mode_lines(text, inner - 8.0, SMALL).into_iter().take(most).collect()
            },
            None => {
                let name = chosen_name(&window.list).or_else(|| chosen_name(&window.sections));
                vec![name.unwrap_or_else(|| gml::String::from(""))]
            },
        };
        let lines = if window.about.is_some() { about.len().max(2) } else { 1 };
        about.resize(lines, gml::String::from(""));
        let footer_h = line_h * (lines as f64 + 1.0) + 5.0;

        // every background first
        self.panel(x, y, w, h, 8.0, BG, LINE, 0.75);
        let top = y + 21.0;
        let body = Area { x: x + 7.0, y: top, w: inner, h: h - 21.0 - footer_h - 4.0 };
        let footer = Area { x: x + 7.0, y: body.y + body.h + 3.0, w: inner, h: footer_h };
        self.box_shape(footer.x, footer.y, footer.w, footer.h, 5.0, PANEL_BACK);

        let mut right = x + w - 7.0;
        if window.close {
            let area = Area { x: right - 13.0, y: y + 5.0, w: 13.0, h: 13.0 };
            self.box_shape(area.x, area.y, area.w, area.h, 4.0, CHOSEN);
            self.mode_stroke((area.x + 4.0, area.y + 4.0), (area.x + 9.0, area.y + 9.0), 1.1, WORDS);
            self.mode_stroke((area.x + 9.0, area.y + 4.0), (area.x + 4.0, area.y + 9.0), 1.1, WORDS);
            page.clicks.push((CLOSE, 0, area));
            right = area.x - 6.0;
        }
        if let Some((counter, colour)) = &window.counter {
            page.say(right, y + 11.5, counter.clone(), SMALL, *colour, Halign::Right);
            right -= self.panel_width(counter, SMALL) + 8.0;
        }
        let (title, _) = self.panel_cut(&window.title, right - (x + 10.0), 1.0);
        page.say(x + 10.0, y + 11.5, title, 1.0, TITLE, Halign::Left);

        let mut left = body.x;
        if let Some(column) = &window.sections {
            self.panel_column(&mut page, column, Area { x: left, w: sections_w, ..body }, row_h);
            left += sections_w + 4.0;
        }
        if let Some(column) = &window.list {
            self.panel_column(&mut page, column, Area { x: left, w: list_w, ..body }, row_h);
        }
        let side = Area { x: body.x + body.w - side_w, w: side_w, ..body };
        match &window.side {
            Side::None => (),
            Side::Pokemon { sprite, frame, name } => {
                self.box_shape(side.x, side.y, side.w, side.h, 5.0, PANEL_BACK);
                let room = side.h - line_h - 10.0;
                page.sprites.push((*sprite, *frame, side.x + side.w / 2.0, side.y + 2.0 + room / 2.0, side.w - 6.0, room));
                let (name, _) = self.panel_cut(name, side.w - 6.0, SIZE);
                page.say(side.x + side.w / 2.0, side.y + side.h - line_h / 2.0 - 3.0, name, SIZE, WORDS, Halign::Middle);
            },
            Side::Mode(detail) => self.panel_detail(&mut page, detail, side, row_h),
            Side::Stock(stock) => self.panel_stock(&mut page, stock, side, row_h),
        }
        let mut at = footer.y + 2.5 + line_h / 2.0;
        for (i, line) in about.into_iter().enumerate() {
            let (line, _) = self.panel_cut(&line, footer.w - 8.0, SMALL);
            let colour = if window.about.is_some() && i > 0 { WORDS } else { TITLE };
            page.say(footer.x + 4.0, at, line, SMALL, colour, Halign::Left);
            at += line_h;
        }
        let (help, _) = self.panel_cut(&window.help, footer.w - 8.0, SMALL);
        page.say(footer.x + 4.0, at, help, SMALL, FAINT, Halign::Left);

        // then pictures and letters
        for (sprite, frame, cx, cy, width, height) in std::mem::take(&mut page.sprites) {
            let Some(asset) = self.assets.sprites.get_asset(sprite) else { continue };
            let (pw, ph) = (f64::from(asset.width).max(1.0), f64::from(asset.height).max(1.0));
            let mut scale = (width / pw).min(height / ph).min(3.0);
            if scale > 1.0 {
                scale = scale.floor();
            }
            let at_x = (cx - scale * (pw / 2.0 - f64::from(asset.origin_x))).round();
            let at_y = (cy - scale * (ph / 2.0 - f64::from(asset.origin_y))).round();
            let frames = asset.frames.len().max(1) as i32;
            if let Some(atlas) = asset.get_atlas_ref(frame.rem_euclid(frames)) {
                self.renderer.draw_sprite(atlas, at_x, at_y, scale, scale, 0.0, 0xffffff, 1.0);
            }
        }
        for icon in std::mem::take(&mut page.icons) {
            self.call(context, POKEMON_ICON, &icon)?;
        }
        for icon in std::mem::take(&mut page.items) {
            self.call(context, ITEM_ICON, &icon)?;
        }
        for (cx, cy) in std::mem::take(&mut page.crosses) {
            self.mode_stroke((cx - 8.0, cy - 8.0), (cx + 8.0, cy + 8.0), 2.2, rgb(255, 84, 100));
            self.mode_stroke((cx + 8.0, cy - 8.0), (cx - 8.0, cy + 8.0), 2.2, rgb(255, 84, 100));
        }
        for words in std::mem::take(&mut page.words) {
            let at = words.y - letter * words.size / 2.0;
            self.menu_string(words.x, at, words.text, FONT_SMALL, words.size, words.colour, words.align);
        }
        if live {
            self.panel_clicks(&page.clicks);
        }
        Ok(())
    }

    /// The rows of a column, as many as fit, with the chosen one in sight.
    fn panel_column(&mut self, page: &mut Page, column: &Column, area: Area, row_h: f64) {
        self.box_shape(area.x, area.y, area.w, area.h, 5.0, PANEL_BACK);
        let pitch = row_h + GAP;
        let fit = (((area.h - 6.0 + GAP) / pitch).floor() as usize).max(1);
        let total = column.items.len();
        let first = column.chosen.unwrap_or(0).saturating_sub(fit / 2).min(total.saturating_sub(fit));
        let scrolls = total > fit;
        let row_x = area.x + 3.0;
        let row_w = area.w - 6.0 - if scrolls { 4.0 } else { 0.0 };

        // the values of a column are all in boxes as wide as the longest one needs
        let mut value_w: f64 = 0.0;
        for item in &column.items {
            if let Kind::Value { text, .. } = &item.kind {
                value_w = value_w.max(self.panel_width(text, SIZE) + 20.0);
            }
        }
        let value_w = value_w.max(44.0).min(row_w * 0.55).floor();

        for (at, item) in column.items.iter().enumerate().skip(first).take(fit) {
            let row = Area { x: row_x, y: area.y + 3.0 + pitch * (at - first) as f64, w: row_w, h: row_h };
            let middle = row.y + row.h / 2.0;
            let chosen = column.chosen == Some(at);
            let fill = match item.kind {
                Kind::Button { sure: true, .. } if chosen => DANGER_BACK,
                _ if chosen => CHOSEN,
                Kind::Info => PANEL_BACK,
                _ => ROW,
            };
            self.box_shape(row.x, row.y, row.w, row.h, 3.5, fill);
            if chosen {
                let mark = if column.focused { ACCENT } else { FAINT };
                self.box_shape(row.x + 1.0, row.y + 2.0, 2.0, row.h - 4.0, 1.0, mark);
            }
            let mut words = row.w - 11.0;
            let mut colour = match item.kind {
                Kind::Info => FAINT,
                Kind::Danger => DANGER_WORDS,
                Kind::Button { danger: true, .. } => DANGER_WORDS,
                Kind::Button { .. } => ACCENT,
                Kind::Switch { dim: true, .. } => FAINT,
                _ if chosen => TITLE,
                _ => WORDS,
            };
            let mut text = item.text.clone();
            match &item.kind {
                Kind::Value { text: value, arrows } => {
                    let from = row.x + row.w - value_w - 2.0;
                    words = from - row.x - 11.0;
                    self.box_shape(from, row.y + 1.5, value_w, row.h - 3.0, 3.0, BG);
                    let tone = if chosen { ACCENT } else { FAINT };
                    let room = value_w - if *arrows { 17.0 } else { 6.0 };
                    if *arrows {
                        let (l, r) = (from + 2.5, from + value_w - 2.5);
                        self.triangle([(l, middle), (l + 3.5, middle - 3.0), (l + 3.5, middle + 3.0)], tone);
                        self.triangle([(r, middle), (r - 3.5, middle - 3.0), (r - 3.5, middle + 3.0)], tone);
                        if let Some((_, value)) = item.click {
                            let half = Area { x: from, w: value_w / 2.0, ..row };
                            page.clicks.push((LESS, value, half));
                            page.clicks.push((MORE, value, Area { x: from + value_w / 2.0, ..half }));
                        }
                    }
                    let (value, _) = self.panel_cut(value, room, SIZE);
                    page.say(from + value_w / 2.0, middle, value, SIZE, if chosen { ACCENT } else { WORDS }, Halign::Middle);
                },
                Kind::Switch { on, dim } => {
                    words = row.w - 37.0;
                    let at = row.x + row.w - 25.0;
                    self.mode_switch(at, middle, *on, *dim);
                },
                Kind::Egg(percent) => {
                    words = row.w - 79.0;
                    let at = row.x + row.w - 66.0;
                    self.egg_bar(at, middle - 3.0, 36.0, 6.0, *percent);
                    let value = self.panel_words(&format!("{}%", percent));
                    page.say(row.x + row.w - 3.0, middle, value, SIZE, WORDS, Halign::Right);
                },
                Kind::Opens => {
                    words = row.w - 19.0;
                    let r = row.x + row.w - 4.0;
                    self.triangle([(r - 3.0, middle - 2.5), (r, middle), (r - 3.0, middle + 2.5)], if chosen { ACCENT } else { LINE });
                },
                Kind::Button { sure: true, .. } if chosen => {
                    text = self.panel_words("Pulsa otra vez para confirmar");
                    colour = WORDS;
                },
                _ => (),
            }
            let (text, _) = self.panel_cut(&text, words, SIZE);
            page.say(row.x + 6.0, middle, text, SIZE, colour, Halign::Left);
            if let Some((kind, value)) = item.click {
                page.clicks.push((kind, value, row));
            }
        }
        if scrolls {
            let track = Area { x: area.x + area.w - 5.0, y: area.y + 3.0, w: 2.0, h: area.h - 6.0 };
            self.box_shape(track.x, track.y, track.w, track.h, 1.0, ROW);
            let share = track.h / total as f64;
            self.box_shape(track.x, track.y + share * first as f64, track.w, share * fit as f64, 1.0, LINE);
        }
    }

    /// The category of "Completar mochila": some of its items, how many the player has and how many are missing.
    fn panel_stock(&mut self, page: &mut Page, stock: &Stock, area: Area, row_h: f64) {
        self.box_shape(area.x, area.y, area.w, area.h, 5.0, PANEL_BACK);
        let middle = area.x + area.w / 2.0;
        let width = area.w - 8.0;
        let (name, _) = self.panel_cut(&stock.name, width, SIZE);
        page.say(middle, area.y + 3.0 + row_h / 2.0, name, SIZE, TITLE, Halign::Middle);
        self.box_shape(area.x + 6.0, area.y + row_h + 5.0, area.w - 12.0, 0.8, 0.0, LINE);
        let mut y = area.y + row_h + 11.0;
        for (at, item) in stock.items.iter().enumerate() {
            let place = middle + 26.0 * (at as f64 - (stock.items.len() as f64 - 1.0) / 2.0);
            self.box_shape(place - 11.0, y, 22.0, 22.0, 4.0, ROW);
            page.items.push([(*item).into(), place.round().into(), (y + 11.0).round().into(), 1.into()]);
        }
        y += 28.0;
        let have = (stock.total - stock.missing).max(0);
        self.egg_bar(area.x + 10.0, y, area.w - 20.0, 7.0, have * 100 / stock.total.max(1));
        y += 10.0 + row_h / 2.0;
        let count = self.panel_words(&format!("Tienes {} de {}", have, stock.total));
        page.say(middle, y, count, SIZE, WORDS, Halign::Middle);
        let (text, tone) = match stock.missing {
            n if n <= 0 => ("Completa".to_string(), ON),
            1 => ("Falta 1".to_string(), ACCENT),
            n => (format!("Faltan {}", n), ACCENT),
        };
        let text = self.panel_words(&text);
        page.say(middle, y + row_h, text, SIZE, tone, Halign::Middle);
    }

    /// What the chosen row of "Modos de juego" is.
    fn panel_detail(&mut self, page: &mut Page, detail: &Detail, area: Area, row_h: f64) {
        self.box_shape(area.x, area.y, area.w, area.h, 5.0, PANEL_BACK);
        let middle = area.x + area.w / 2.0;
        let width = area.w - 8.0;
        // in "Personaje y rival" a long name takes two lines instead of being cut
        let titles = if detail.chars {
            self.mode_lines(&detail.name, width, SIZE).into_iter().take(2).collect()
        } else {
            vec![detail.name.clone()]
        };
        let extra = row_h * (titles.len().max(1) - 1) as f64;
        for (at, title) in titles.iter().enumerate() {
            let (title, _) = self.panel_cut(title, width, SIZE);
            page.say(middle, area.y + 3.0 + row_h * (at as f64 + 0.5), title, SIZE, TITLE, Halign::Middle);
        }
        self.box_shape(area.x + 6.0, area.y + extra + row_h + 5.0, area.w - 12.0, 0.8, 0.0, LINE);
        let mut y = area.y + extra + row_h + 9.0;
        let mut bottom = area.y + area.h - 3.0;

        if let Some((text, tone)) = &detail.chip {
            bottom -= row_h;
            self.box_shape(area.x + 6.0, bottom, area.w - 12.0, row_h, 3.5, ROW);
            let (text, _) = self.panel_cut(text, width - 8.0, SIZE);
            page.say(middle, bottom + row_h / 2.0, text, SIZE, *tone, Halign::Middle);
            bottom -= 2.0;
        }
        if let Some(percent) = detail.egg {
            bottom -= 9.0;
            self.egg_bar(area.x + 10.0, bottom + 1.0, area.w - 20.0, 7.0, percent);
        } else if detail.level > 0 {
            bottom -= 9.0;
            for at in 0..4 {
                let (cx, cy) = (middle + 11.0 * (f64::from(at) - 1.5), bottom + 4.5);
                let colour = if at < detail.level { ACCENT } else { ROW };
                self.triangle([(cx - 3.2, cy), (cx, cy - 3.2), (cx + 3.2, cy)], colour);
                self.triangle([(cx - 3.2, cy), (cx, cy + 3.2), (cx + 3.2, cy)], colour);
            }
        }
        if let Some(sprite) = detail.portrait {
            let tall = (bottom - y - row_h).min(40.0);
            if tall >= 16.0 {
                page.sprites.push((sprite, 0, middle, y + tall / 2.0, width, tall));
                y += tall + 2.0;
            }
        }
        let mut count = detail.pictures.len();
        if detail.chars && count > 3 {
            // a team: rows of three, as many rows as fit
            for (at, pokemon) in detail.pictures.iter().enumerate() {
                let (line, column) = (at / 3, at % 3);
                let across = 3.min(count - line * 3);
                let apart = 30.0_f64.min((area.w - 24.0) / 2.0);
                let place = (middle + apart * (column as f64 - (across as f64 - 1.0) / 2.0)).round();
                let place_y = (y + 12.0 + 22.0 * line as f64).round();
                if place_y + 12.0 <= bottom {
                    page.icons.push([pokemon.abs().into(), place.into(), place_y.into(), 1.into(), (-1).into(), 1.into()]);
                }
            }
            y += 22.0 * ((count + 2) / 3) as f64 + 4.0;
            count = 0;
        }
        if count > 0 && bottom - y >= 24.0 {
            let apart = (if count > 3 { 22.0 } else { 28.0_f64 }).min((area.w - 24.0) / (count.max(2) - 1) as f64);
            for (at, pokemon) in detail.pictures.iter().enumerate() {
                let place = (middle + apart * (at as f64 - (count as f64 - 1.0) / 2.0)).round();
                // the game draws an egg for a negative number
                let id = if detail.eggs { *pokemon } else { pokemon.abs() };
                let place_y = (y + 12.0).round();
                page.icons.push([id.into(), place.into(), place_y.into(), 1.into(), (-1).into(), 1.into()]);
                // a negative number is one that is lost or not allowed
                if *pokemon < 0 && !detail.eggs {
                    page.crosses.push((place, place_y + 2.0));
                }
            }
            y += 26.0;
        }
        let line_h = row_h - 1.0;
        let room = ((bottom - y) / line_h).floor().max(0.0) as usize;
        let lines = self.mode_lines(&detail.short, width, SIZE);
        for (at, line) in lines.into_iter().take(room).enumerate() {
            let (line, _) = self.panel_cut(&line, width, SIZE);
            let colour = if at == 0 { WORDS } else { FAINT };
            page.say(middle, y + line_h * at as f64 + line_h / 2.0, line, SIZE, colour, Halign::Middle);
        }
    }

    fn set_item(&mut self, name: &[u8], index: usize, value: f64) {
        if let Some(id) = self.compiler.find_field_id(name) {
            let value = Value::from(Real::from(value));
            match self.globals.fields.get_mut(&id) {
                Some(field) => field.set(index as u32, value),
                None => {
                    self.globals.fields.insert(id, crate::instance::Field::new(index as u32, value));
                },
            }
        }
    }

    /// Where the mouse can click. In big rooms the game's `Mouse_Position` already undoes the scaling.
    fn panel_clicks(&mut self, clicks: &[(i32, i32, Area)]) {
        for (i, (kind, value, area)) in clicks.iter().enumerate() {
            let i = i + 1;
            self.set_item(b"mod_hk", i, f64::from(*kind));
            self.set_item(b"mod_hv", i, f64::from(*value));
            self.set_item(b"mod_hx1", i, area.x);
            self.set_item(b"mod_hy1", i, area.y);
            self.set_item(b"mod_hx2", i, area.x + area.w - 0.1);
            self.set_item(b"mod_hy2", i, area.y + area.h - 0.1);
        }
        self.set_global(b"mod_hn", (clicks.len() as i32).into());
    }
}
