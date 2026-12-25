//! Everything that is a list of things with a description: the shops (to buy, to sell, decorations and
//! those of battle points), the objects kept in the PC and the pocket of the Battle Frontier. The seven rows
//! are the ones that the game counts; keys, prices and amounts are the game's.

use super::*;

const BUY: usize = 9504;
const SELL: usize = 9510;
const SELL_DECORATIONS: usize = 9517;
const KEEP: usize = 9532;
const TAKE: usize = 9542;
const POINTS: usize = 5928;
const POINTS_TOYS: usize = 5929;
const POINTS_MOVES: usize = 5930;
/// The rest of the drawing to keep an object, one script for each kind of pocket.
const KEEP_POCKETS: std::ops::RangeInclusive<usize> = 9533..=9538;
pub(super) const SCRIPTS: [(usize, u64); 14] = [
    (BUY, 0x7f463bfce517adef),
    (SELL, 0x14f84530ce3d796e),
    (SELL_DECORATIONS, 0x2f6fb41127e871e6),
    (KEEP, 0xc84769665f33f4f1),
    (9533, 0xf4224b0e3ae72cfe),
    (9534, 0x7900a15edf0e5881),
    (9535, 0xf1cfc5eecdf70b05),
    (9536, 0x52c8d818ae2eaeab),
    (9537, 0x1781f4929016324e),
    (9538, 0xcfb1813ee0ffbd0a),
    (TAKE, 0xeb383fc9f985cd61),
    (POINTS, 0x2b663a3e76744c9b),
    (POINTS_TOYS, 0x99d88d3ec26c0b93),
    (POINTS_MOVES, 0x14dfe8e24eff1e07),
];

/// Scripts of the game.
const ITEM_PICTURE: usize = 5966;
const DECORATION: usize = 5967;
const ITEM_NAME: usize = 6661;
const QUANTITY: usize = 6688;
const PRICE: usize = 6841;
const POINTS_OF_ITEM: usize = 7389;
const POINTS_OF_MOVE: usize = 7388;
const DECIMAL: usize = 5479;
const MENU_TEXT: usize = 10109;
const WITH_VALUE: usize = 7301;
const WRAP: usize = 7304;
const IN_POCKET: usize = 5342;
const MOVE_NAME: usize = 6648;
const MOVE_TYPE: usize = 7070;
const MOVE_CLASS: usize = 7072;

/// The text of the menus with the sign of the money.
const MONEY_TEXT: i32 = 240;
const FRONTIER_BAG: i32 = 1003;

const POCKET_ROW: i32 = 167;
const TYPE_ICONS: i32 = 2482;
const CLASSES: i32 = 75;
const READY_MARK: i32 = 1464;

/// Decorations are kept with the other objects, after this number.
const DECORATIONS: i32 = 1000;
const LAST_DECORATION: i32 = 2087;

const ROWS: i32 = 7;
const SHADE: i32 = rgb(8, 9, 16);

const POCKETS: [&str; 13] = [
    "Item", "Clave", "MT", "Ball", "Baya", "Botiquin", "Mejoras", "Utilidades", "Evolucion", "Estrategia", "Valioso",
    "Megapiedras", "CristalesZ",
];

/// One row: the object (or the move) and what is written at the right.
struct Goods {
    id: i32,
    right: gml::String,
}

impl Game {
    pub(super) fn store(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let unchanged = |id: usize| {
            let expected = SCRIPTS.iter().find(|s| s.0 == id).map(|s| s.1);
            self.assets.scripts.get_asset(id as i32).map(|s| hash(s.source.as_ref())) == expected
        };
        let together = script == KEEP || KEEP_POCKETS.contains(&script);
        if if together { !unchanged(KEEP) || !KEEP_POCKETS.into_iter().all(unchanged) } else { !unchanged(script) } {
            return Ok(false)
        }
        // all of it is drawn in the place of the first one
        if KEEP_POCKETS.contains(&script) {
            return Ok(true)
        }
        // nothing is seen yet: the game's script knows
        if script == POINTS && self.value(context.this, b"MODE") == -1 {
            return Ok(false)
        }
        let start: &[u8] = if script == SELL_DECORATIONS {
            b"C=make_color_rgb(6,57,100);"
        } else if script == POINTS {
            b"if(MODE=(-1))"
        } else {
            b"draw_sprite_ext(sprite_index"
        };
        let context = &*context;
        self.inside_view(context, script, start, |game| {
            let (x, y) = match script {
                SELL_DECORATIONS => {
                    let (x, y, ..) = game.view_corner();
                    (x, y)
                },
                _ => game.place(context.this),
            };
            game.draw_store(script, context, x, y)
        })
    }

    fn draw_store(&mut self, script: usize, context: &Context, x: f64, y: f64) -> gml::Result<()> {
        let this = context.this;
        let pockets = matches!(script, SELL | KEEP);
        let ready = !pockets || self.value(this, b"FIRST_INIC") != 0;
        let view = if pockets { self.value(this, b"VIEW").clamp(0, 12) as usize } else { 0 };

        // what there is in the list
        let (count, selected) = match script {
            BUY | POINTS | POINTS_TOYS | POINTS_MOVES => (self.value(this, b"num_item") + 1, self.value(this, b"sel")),
            SELL_DECORATIONS => (self.value(this, b"NUM_VENDER"), self.value(this, b"SEL_VENDER")),
            TAKE => (self.value(this, b"num_item"), self.number(b"ObPCSEL", 0)),
            _ => (
                self.own(context, &format!("NumElem{}", POCKETS[view]), 0).round(),
                self.shared(&format!("SEL{}", POCKETS[view]), 0).round(),
            ),
        };
        let count = if ready { count } else { 0 };
        let first = first_row(count, selected);
        let mut goods = Vec::new();
        for i in first..(first + ROWS).min(count) {
            let row = match script {
                SELL | KEEP => self.pocket_goods(context, view, i)?,
                SELL_DECORATIONS => {
                    let id = DECORATIONS + self.own(context, "itemVenderItem", i).round();
                    Some(Goods { id, right: "".into() })
                },
                TAKE => {
                    let id = self.shared("ObPC", i).round();
                    let amount = self.shared("nObPC", i);
                    let right = if id > 0 { self.amount(context, amount)? } else { "".into() };
                    Some(Goods { id, right })
                },
                _ => {
                    let id = self.own(context, "item", i).round();
                    let right = match script {
                        BUY => {
                            let price = self.call(context, PRICE, &[id.into()])?;
                            self.money(context, price)?
                        },
                        POINTS_MOVES => self.points(context, POINTS_OF_MOVE, id)?,
                        _ => self.points(context, POINTS_OF_ITEM, id)?,
                    };
                    Some(Goods { id, right })
                },
            };
            goods.push(row);
        }

        self.box_shape(x - 2.0, y - 2.0, 324.0, 184.0, 0.0, BACK);
        let title: &[u8] = match script {
            BUY => b"txt_comprar",
            SELL | SELL_DECORATIONS => b"txt_vender",
            KEEP => b"txt_guardar",
            TAKE => b"txt_sacar",
            POINTS_MOVES => b"txt_aprende",
            _ => b"txt_canjear",
        };
        let title = self.own_text(this, title);
        self.panel(x + 6.0, y + 6.0, 93.0, 18.0, 5.0, PANEL_SELECTED, GOLD, 0.75);
        self.line(x + 52.5, y + 15.0, title, 80.0, 1.0, TEXT, Halign::Middle);

        // how much there is to spend
        let mut top = y + 27.0;
        if !matches!(script, KEEP | TAKE) {
            let (label, amount) = if matches!(script, POINTS | POINTS_TOYS | POINTS_MOVES) {
                let points = self.all_of(FRONTIER_BAG).first().map_or(0, |&bag| self.value(bag, b"PB"));
                let text = self.own_text(this, b"txt_pb");
                let points = self.to_game_text(&points.to_string());
                (b"txt_puntos" as &[u8], self.with_value(context, text, points.into())?)
            } else {
                let money = self.shared("dinero", 0);
                (b"txt_dinero" as &[u8], self.money(context, money)?)
            };
            let label = self.own_text(this, label);
            self.panel(x + 6.0, top, 93.0, 15.0, 5.0, PANEL, EDGE, 0.75);
            let taken = 0.85 * f64::from(self.text_width(amount.clone(), FONT_SMALL));
            self.line(x + 11.0, top + 7.5, label, (80.0 - taken).max(22.0), 0.75, DIM, Halign::Left);
            self.line(x + 94.0, top + 7.5, amount, 60.0, 0.85, GOLD, Halign::Right);
            top += 18.0;
        }
        if pockets {
            self.sprite(POCKET_ROW, view as i32, x + 53.0, (top + 7.0).round());
            top += 17.0;
        }

        let help = match script {
            BUY | SELL | SELL_DECORATIONS => self.own_text(this, b"txt_help1"),
            _ => "".into(),
        };
        let mut bottom = y + 125.0;
        if !help.as_ref().is_empty() {
            let help = self.softer(help);
            self.panel(x + 6.0, y + 111.0, 93.0, 14.0, 5.0, BUTTON, EDGE, 0.75);
            self.line(x + 52.5, y + 118.0, help, 82.0, 0.75, TEXT, Halign::Middle);
            bottom = y + 108.0;
        }

        self.panel(x + 6.0, top, 93.0, bottom - top, 6.0, PANEL, EDGE, 0.75);
        let current = usize::try_from(selected - first).ok().and_then(|i| goods.get(i)).and_then(Option::as_ref);
        if let Some(id) = current.map(|g| g.id) {
            let middle = (top + bottom - 13.0) / 2.0;
            if script == POINTS_MOVES {
                let kind = self.call_number(context, MOVE_TYPE, &[id.into()])?;
                let class = self.call_number(context, MOVE_CLASS, &[id.into()])?;
                self.type_pill(context, kind, x + 24.0, middle - 15.0, 57.0, 13.0)?;
                self.sprite(CLASSES, class, x + 42.0, (middle + 2.0).round());
            } else if (DECORATIONS + 1..=LAST_DECORATION).contains(&id) {
                let colour = self.decoration_colour(script, context, id - DECORATIONS, selected);
                let at = [(id - DECORATIONS).into(), (x + 52.0).into(), (middle + 2.0).round().into(), colour, 1.into()];
                self.call(context, DECORATION, &at)?;
            } else if id > 0 {
                self.ring(x + 52.5, middle, 17.0, 15.5, PANEL_SELECTED);
                self.call(context, ITEM_PICTURE, &[(x + 39.0).into(), (middle - 14.0).round().into(), id.into()])?;
            }
            let name = self.goods_name(script, context, id)?;
            self.line(x + 52.5, bottom - 8.0, name, 84.0, 0.95, PICKED, Halign::Middle);
        }
        if count > 0 {
            let place = self.to_game_text(&format!("{}/{}", selected + 1, count));
            self.line(x + 96.0, top + 6.5, place, 30.0, 0.65, DIM, Halign::Right);
        }

        self.panel(x + 6.0, y + 128.0, 309.0, 46.0, 5.0, PANEL, EDGE, 0.75);
        let text = self.own_string(context, b"DESC");
        let text = self.call_string(context, WRAP, &[text, 296.into(), FONT_SMALL.into()])?;
        self.menu_string(x + 13.0, y + 133.0, text, FONT_SMALL, 1.0, TEXT, Halign::Left);

        self.shelf(script, context, x, y, first, count, selected, -1, goods)
    }

    /// The list at the right, with a mark of how far it is.
    fn shelf(
        &mut self,
        script: usize,
        context: &Context,
        x: f64,
        y: f64,
        first: i32,
        count: i32,
        selected: i32,
        moving: i32,
        goods: Vec<Option<Goods>>,
    ) -> gml::Result<()> {
        self.panel(x + 102.0, y + 6.0, 213.0, 119.0, 5.0, PANEL_EMPTY, EDGE, 0.75);
        for (row, goods) in goods.into_iter().enumerate() {
            let Some(goods) = goods else { continue };
            let i = first + row as i32;
            let top = y + 9.0 + 16.0 * row as f64;
            let chosen = i == selected;
            let (fill, edge) = match (chosen, i == moving) {
                (_, true) => (PANEL_SELECTED, SWAP),
                (true, _) => (PANEL_SELECTED, GOLD),
                _ => (PANEL, EDGE),
            };
            self.panel(x + 104.0, top, 205.0, 15.0, 4.0, fill, edge, if chosen || i == moving { 1.0 } else { 0.5 });
            if script == POINTS_MOVES {
                let kind = self.call_number(context, MOVE_TYPE, &[goods.id.into()])?;
                self.sprite(TYPE_ICONS, kind, (x + 113.0).round(), (top + 2.0).round());
            } else {
                let at = [goods.id.into(), (x + 119.0).into(), (y + 15.0 + 16.0 * row as f64).into(), 1.into()];
                self.call(context, ITEM_ICON, &at)?;
            }
            let colour = if chosen { PICKED } else { TEXT };
            let taken = f64::from(self.text_width(goods.right.clone(), FONT_SMALL));
            let name = self.goods_name(script, context, goods.id)?;
            self.line(x + 131.0, top + 7.5, name, 168.0 - taken, 1.0, colour, Halign::Left);
            self.line(x + 303.0, top + 7.5, goods.right, 90.0, 1.0, colour, Halign::Right);
        }
        if count > ROWS {
            let height = (111.0 * f64::from(ROWS) / f64::from(count)).max(8.0);
            let at = y + 9.0 + (111.0 - height) * f64::from(selected.clamp(0, count - 1)) / f64::from(count - 1);
            self.box_shape(x + 311.0, y + 9.0, 2.0, 111.0, 1.0, SHADE);
            self.box_shape(x + 311.0, at, 2.0, height, 1.0, GOLD);
        }
        Ok(())
    }

    fn goods_name(&mut self, script: usize, context: &Context, id: i32) -> gml::Result<gml::String> {
        self.call_string(context, if script == POINTS_MOVES { MOVE_NAME } else { ITEM_NAME }, &[id.into()])
    }

    /// Pockets 5 to 12 are places of the first one; what is not of the pocket leaves its row empty.
    fn pocket_goods(&mut self, context: &Context, view: usize, i: i32) -> gml::Result<Option<Goods>> {
        let pocket = POCKETS[view];
        let (base, index) = if view >= 5 {
            ("Item", self.own(context, &format!("Elem{}", pocket), i).round())
        } else {
            (pocket, i)
        };
        let id = self.shared(&format!("Ob{}", base), index).round();
        if view >= 5 && !self.call(context, IN_POCKET, &[id.into(), (view as i32).into()])?.is_truthy() {
            return Ok(None)
        }
        let amount = self.shared(&format!("nOb{}", base), index);
        let right = if id > 0 { self.amount(context, amount)? } else { "".into() };
        Ok(Some(Goods { id, right }))
    }

    fn amount(&mut self, context: &Context, amount: Value) -> gml::Result<gml::String> {
        if amount.clone().round() <= 0 {
            return Ok("".into())
        }
        let mut text: Vec<u8> = b"x".to_vec();
        text.extend_from_slice(self.call_string(context, QUANTITY, &[amount])?.as_ref());
        Ok(text.as_slice().into())
    }

    pub(super) fn money(&mut self, context: &Context, amount: Value) -> gml::Result<gml::String> {
        let text = self.call(context, MENU_TEXT, &[MONEY_TEXT.into()])?;
        let amount = self.call(context, DECIMAL, &[amount])?;
        self.call_string(context, WITH_VALUE, &[text, amount])
    }

    fn points(&mut self, context: &Context, script: usize, id: i32) -> gml::Result<gml::String> {
        let points = self.call_number(context, script, &[id.into()])?;
        let points = self.to_game_text(&points.to_string());
        let text = self.own_text(context.this, b"txt_pb");
        self.with_value(context, text, points.into())
    }

    /// Some decorations can be of several colours.
    fn decoration_colour(&self, script: usize, context: &Context, decoration: i32, selected: i32) -> Value {
        let coloured = decoration == 8 || (73..=76).contains(&decoration);
        match script {
            SELL_DECORATIONS if coloured => self.own(context, "itemVenderExtra", selected),
            BUY if decoration == 8 => self.own(context, "COLOR_TIENDA", 0),
            BUY if coloured => self.own(context, &format!("COLOR_ALF{}", decoration - 72), 0),
            _ => (-1).into(),
        }
    }

    /// The pocket of the Battle Frontier, with the look of the other ones.
    pub(super) fn frontier_pocket(&mut self, context: &Context) -> gml::Result<()> {
        let Some(&bag) = self.all_of(FRONTIER_BAG).first() else { return Ok(()) };
        let count = self.value(context.this, b"NumElemFrente");
        let selected = self.value(bag, b"SELItem");
        let first = first_row(count, selected);
        let mut goods = Vec::new();
        for i in first..(first + ROWS).min(count) {
            let id = self.field(bag, b"ObItem", i as u32).map_or(0, |v| v.round());
            let amount = self.field(bag, b"nObItem", i as u32).unwrap_or_else(|| 0.into());
            goods.push(Some(Goods { id, right: self.amount(context, amount)? }));
        }
        self.box_shape(-2.0, -2.0, 324.0, 184.0, 0.0, BACK);
        self.panel(6.0, 6.0, 93.0, 21.0, 5.0, PANEL_SELECTED, GOLD, 0.75);
        let title = self.own_text(context.this, b"txt_frente");
        self.line(52.5, 16.5, title, 80.0, 1.0, TEXT, Halign::Middle);

        self.panel(6.0, 36.0, 93.0, 62.0, 6.0, PANEL, EDGE, 0.75);
        self.ring(52.5, 60.0, 17.0, 15.5, PANEL_SELECTED);
        if let Some(id) = goods.get((selected - first).max(0) as usize).and_then(Option::as_ref).map(|g| g.id) {
            self.call(context, ITEM_PICTURE, &[39.into(), 46.into(), id.into()])?;
            let name = self.goods_name(TAKE, context, id)?;
            self.line(52.5, 88.0, name, 84.0, 0.95, PICKED, Halign::Middle);
            let place = self.to_game_text(&format!("{}/{}", selected + 1, count));
            self.line(96.0, 42.5, place, 30.0, 0.65, DIM, Halign::Right);
        }
        if self.number(b"obj_asign", 0) - 2000 == selected {
            self.sprite(READY_MARK, 0, 10.0, 43.0);
        }
        self.panel(6.0, 128.0, 309.0, 46.0, 5.0, PANEL, EDGE, 0.75);
        let text = self.own_string(context, b"DESC");
        let text = self.call_string(context, WRAP, &[text, 296.into(), FONT_SMALL.into()])?;
        self.menu_string(13.0, 133.0, text, FONT_SMALL, 1.0, TEXT, Halign::Left);
        let moving = self.value(context.this, b"MUEVE");
        self.shelf(TAKE, context, 0.0, 0.0, first, count, selected, moving, goods)
    }
}

/// The first of the seven rows that are seen, as the game counts them.
fn first_row(count: i32, selected: i32) -> i32 {
    if selected <= 3 {
        0
    } else if selected >= count - 4 {
        (count - ROWS).max(0)
    } else {
        selected - 3
    }
}
