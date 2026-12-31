//! What is seen over a battle, drawn again: the card of each Pokémon, the two teams, the moves, the
//! party, the changes of stats and the clocks. Battles are the game's: the field, the Pokémon, the
//! attacks and the messages are drawn by its own scripts, and nothing here decides anything.
//! Between two players the rival's card has all that the player's has. The safari uses the same cards.

use super::*;
use std::{cell::RefCell, collections::HashMap, time::Instant};

pub(super) const LEFT: usize = 5952;
pub(super) const RIGHT: usize = 5953;
/// The mods since v10.25 ask for the names of the Max moves in it; nothing else changes.
const LEFT_HASHES: [u64; 2] = [0xf9c04999642cf030, 0xbdba3dd88c789cd8];
/// The panels with the player on the left and on the right, and the scripts that they use to draw.
const SCRIPTS: [(usize, u64); 7] = [
    (LEFT, LEFT_HASHES[0]),
    (RIGHT, 0xfef5bd5cb939850f),
    (5916, 0x9f7ecc86e3d23aee),
    (5917, 0x14de01dccaf6f434),
    (7212, 0xcbed32c81186ae8b),
    (7213, 0x6cf4d2e0629bc27d),
    (7235, 0x96f7a83aa1e5119),
];

/// The health bar over a Pokémon.
const FLOATING: (usize, u64) = (7236, 0xbe7c3bb0106e88ac);
const MASK_SIZE: usize = 7113;

/// Scripts of the game.
const POKEMON_NAME: usize = 6662;
const CAUGHT: usize = 6967;
const IS_SHINY: usize = 6130;
const EXPERIENCE: usize = 5447;
const IN_FRONTIER: usize = 7351;
const EFFECT_EXISTS: usize = 6154;
const EFFECT: usize = 6231;
const EVASION: usize = 6232;
const ITEM_NAME: usize = 6661;
const MOVE_NAME: usize = 6648;
const MOVE_TYPE: usize = 7070;
const MOVE_PP: usize = 7066;
const Z_MOVE: usize = 7115;
const Z_MOVE_PP: usize = 7068;
const ORIGINAL_MOVE: usize = 7081;
const CLOCK: usize = 10076;
/// The instance of a Pokémon on the field, for each side.
const ON_FIELD: [usize; 2] = [6281, 6282];
const HAS_OWNER: usize = 6155;
const TO_Z_MOVE: usize = 7114;
const CAN_ATTACK: usize = 6415;
const MOVE_CLASS: usize = 7072;
const MENU_TEXT: usize = 10109;

/// The mod's script with what is seen of a move while Dinamax or Gigamax last. Its place could be another in a
/// later mod: then the name doesn't match and the moves are seen as always.
const MAX_MOVE: (usize, &[u8]) = (4946, b"NetMaxDato");

/// What `MAX_MOVE` is asked for.
#[derive(Clone, Copy)]
pub(super) enum MaxMove {
    Name = 0,
    Kind = 1,
    Energy = 3,
}

/// Objects: the Pokémon of each side, and things that change what is seen.
const OURS: i32 = 0;
const THEIRS: i32 = 4;
/// Others that fight on each side.
const COMMANDED: [i32; 2] = [208, 1118];
const TRANSFORMED: [i32; 2] = [1013, 1014];
const LOCKED: i32 = 85;
const BATTLE: i32 = 17;
const BIG_ZONE: i32 = 542;
const TWO_PLAYERS: i32 = 1172;
const Z_POWER: [i32; 2] = [1372, 1373];
const PARK: i32 = 732;
const BOSSES: [i32; 2] = [265, 1313];
const BOSS_BELOW: i32 = 1449;
const CAPTURE: i32 = 21;

/// Pictures.
const BALLS: i32 = 63;
const TEAM_BALL: i32 = 17;
const TEAM_WILD: i32 = 3155;
const TEAM_CHOSEN: i32 = 28;
const WILD_CHOSEN: i32 = 3161;
const LOCK: i32 = 3744;
const TYPE_ICONS: i32 = 2482;
const STATUS: i32 = 49;
const SHINY: i32 = 1451;
const MEGA: i32 = 1734;
const CARRIES: i32 = 775;
const CLASS_MARKS: [i32; 3] = [2503, 2504, 2505];
const ENERGY_MARK: i32 = 1735;
const ARROWS: i32 = 3082;
const WATCH: i32 = 1726;
const FAINTED: i32 = 10;

/// The game's own colours for a move: it can be used, there is no energy for it, it is blocked.
const NO_ENERGY: i32 = rgb(128, 128, 128);
const BLOCKED: i32 = rgb(255, 0, 0);
const CAN_USE: i32 = rgb(0, 0, 255);

const MALE: i32 = rgb(96, 176, 255);
const FEMALE: i32 = rgb(255, 122, 160);
const BAR_BACK: i32 = rgb(25, 29, 45);
const BAR_EDGE: i32 = rgb(86, 94, 122);
const ENERGY: i32 = rgb(176, 124, 240);
const LEARNT: i32 = rgb(92, 190, 255);
const BAD: i32 = rgb(236, 92, 92);
const WARN: i32 = rgb(255, 146, 60);

/// Width of the small cards of the open areas.
const ZONE_WIDTH: f64 = 152.0;

/// Size of a card.
const WIDTH: f64 = 137.0;
const HEIGHT: f64 = 45.0;

/// What the card of a Pokémon shows.
pub(super) struct Card {
    pub x: f64,
    pub y: f64,
    pub name: gml::String,
    pub level: i32,
    pub sex: i32,
    pub mega: bool,
    pub shiny: bool,
    /// What it has and the most that it can have.
    pub hp: (f64, f64),
    pub energy: (f64, f64),
    /// The player's option: 1 for the numbers of its health, 2 for those of its energy, 3 for both.
    pub numbers: i32,
    pub kinds: Vec<i32>,
    pub status: i32,
    pub item: bool,
}

/// One of the two sides of the battle.
struct Side {
    /// 0 for the player, 1 for the rival: the game's names end in 1 and 2.
    team: usize,
    active: i32,
    /// Where its card starts, and what the original positions have to move.
    x: f64,
    shift: f64,
    y: f64,
}

/// Stats that go up and down, abbreviated for the side of the cards.
const STATS: [&str; 7] = ["ATQ", "DEF", "ATE", "DFE", "VEL", "PRE", "EVA"];
/// The game keeps them in halves of a step.
const STAT_LIMIT: i32 = 12;
/// Width of the list of stats at the side of a card, how long it stays after a change and how long the change is marked.
const STATS_WIDTH: f64 = 58.0;
const STATS_SHOWN: f64 = 4.0;
const STAT_MARK: f64 = 1.6;
/// Changes of a stat closer than this are of the same move, and are added up.
const STAT_TOGETHER: f64 = 1.0;
/// In what the partner holds (`co_t`): the key that shows the stats. The first four are the arrows.
const PARTNER_LOOKS: i32 = 16;
/// Not drawn for this long, the Pokémon was out of the battle: what it had before doesn't count as a change.
const STATS_AWAY: f64 = 1.0;

/// The last amounts seen of the stats of a Pokémon and when each one changed.
#[derive(Default)]
struct StatsSeen {
    amounts: [i32; 7],
    /// What each one was before its last change.
    before: [i32; 7],
    changed: [Option<Instant>; 7],
    drawn: Option<Instant>,
}

impl StatsSeen {
    /// The stats that have changed lately: which, how much it went up or down, and how marked it is, from 1 to 0.
    fn look(&mut self, amounts: &[i32; 7], now: Instant) -> Vec<(usize, i32, f64)> {
        let since = |t: Instant| now.duration_since(t).as_secs_f64();
        if self.drawn.map_or(true, |t| since(t) > STATS_AWAY) {
            *self = Self::default();
        }
        self.drawn = Some(now);
        for i in 0..7 {
            if self.amounts[i] != amounts[i] {
                if self.changed[i].map_or(true, |t| since(t) > STAT_TOGETHER) {
                    self.before[i] = self.amounts[i];
                }
                (self.amounts[i], self.changed[i]) = (amounts[i], Some(now));
            }
        }
        (0..7)
            .filter_map(|i| {
                let age = self.changed[i].map(since).filter(|a| *a < STATS_SHOWN)?;
                let change = self.amounts[i] - self.before[i];
                (change != 0).then(|| (i, change, (1.0 - age / STAT_MARK).max(0.0)))
            })
            .collect()
    }
}

thread_local! {
    /// For each side and Pokémon.
    static SEEN: RefCell<HashMap<(usize, i32), StatsSeen>> = RefCell::new(HashMap::new());
}

/// An amount in steps, as "+2" or "-0,5".
fn stat_steps(amount: i32) -> String {
    let steps = amount.abs().min(STAT_LIMIT);
    let sign = if amount < 0 { "-" } else { "+" };
    format!("{}{}{}", sign, steps / 2, if steps % 2 != 0 { ",5" } else { "" })
}

/// How much of a bar is full.
fn share_of(value: f64, max: f64) -> f64 {
    if max > 0.0 { (value / max).clamp(0.0, 1.0) } else { 0.0 }
}

fn hp_colour(share: f64) -> i32 {
    if share >= 0.5 { HP_GOOD } else if share > 0.15 { HP_HALF } else { HP_LOW }
}

impl Side {
    fn name(&self, name: &str) -> Vec<u8> {
        name.replace('#', if self.team == 0 { "1" } else { "2" }).into_bytes()
    }

    fn number(&self) -> Value {
        (self.team as i32 + 1).into()
    }
}

impl Game {
    pub(super) fn battle(&mut self, script: usize, context: &mut Context) -> gml::Result<bool> {
        let unchanged = SCRIPTS.iter().all(|&(id, expected)| {
            self.assets.scripts.get_asset(id as i32).map_or(false, |s| {
                let found = hash(s.source.as_ref());
                found == expected || (id == LEFT && LEFT_HASHES.contains(&found))
            })
        });
        let truthy = |name: &[u8]| self.global(name, 0).map_or(false, |v| v.is_truthy());
        if !unchanged || truthy(b"mod_cz_act") {
            return Ok(false)
        }
        // as the game: nothing is seen outside of a battle, or when it is over
        let room = self.room.id;
        if self.value(context.this, b"FIN") != 0 || !self.call(context, IS_BATTLE, &[room.into()])?.is_truthy() {
            return Ok(true)
        }
        self.draw_valign = Valign::Top;
        self.draw_alpha = Real::from(1.0);
        let (x, y) = self.room.views.first().map_or((0.0, 0.0), |v| (f64::from(v.source_x), f64::from(v.source_y)));
        let swapped = script == RIGHT;
        let side = |team: usize, active: i32| {
            let shift = if (team == 0) == swapped { 224.0 } else { 0.0 };
            Side { team, active, x: x + 85.0 + shift, shift: x + shift, y }
        };
        let ours = side(0, self.number(b"actual1", 0));
        let theirs = side(1, self.number(b"actual2", 0));
        let result = self.draw_battle(context, &ours, &theirs, x, y);
        self.rules_mark(x, y);
        // as the game leaves them
        self.draw_font_id = FONT_NAMES;
        self.draw_halign = Halign::Left;
        self.draw_alpha = Real::from(1.0);
        result.map(|()| true)
    }

    /// The rules of the run that are on (mods since v10.41 leave them written in `mod_rg_hud`).
    fn rules_mark(&mut self, x: f64, y: f64) {
        let Some(Value::Str(text)) = self.global(b"mod_rg_hud", 0) else { return };
        let text = text.as_ref().to_vec();
        if text.iter().all(|c| *c == b' ') {
            return
        }
        // the cards of the partner and of the second rival go where this is
        let y = if self.together() { y - 257.0 } else { y };
        self.panel(x + 188.0, y + 309.0, 200.0, 12.0, 4.0, PANEL, EDGE, 0.7);
        self.line(x + 288.0, y + 315.0, gml::String::from(text), 192.0, 0.7, TEXT, Halign::Middle);
    }

    /// Online: two players against trainers, on the same side.
    pub(super) fn together(&self) -> bool {
        self.number(b"co_bt", 0) == 2
    }

    /// Online: one player against the other.
    fn duel(&self) -> bool {
        self.number(b"co_pv", 0) == 2
    }

    /// The places in the team of the Pokémon that a side has on the field.
    fn fighting(&self, team: usize) -> Vec<i32> {
        let mut found: Vec<i32> = [[OURS, THEIRS][team], COMMANDED[team]]
            .iter()
            .flat_map(|&object| self.all_of(object))
            .map(|i| self.value(i, b"ACTUAL"))
            .filter(|i| (0..6).contains(i))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Four cards: each player's Pokémon on the left, the partner's below, and two rivals on the right.
    fn four_cards(&mut self, context: &Context, ours: &Side, theirs: &Side, rivals: usize) -> gml::Result<()> {
        let height = self.room.views.first().map_or(324.0, |v| f64::from(v.source_h));
        for side in [ours, theirs] {
            let fighting = self.fighting(side.team);
            // the first three of our side are of who began the battle and the others of the partner
            let places = if side.team == 0 {
                [fighting.iter().copied().find(|i| *i < 3), fighting.iter().copied().find(|i| *i >= 3)]
            } else {
                [fighting.first().copied(), fighting.get(1).copied()]
            };
            for (row, active) in places.into_iter().enumerate() {
                let below = row == 1;
                let y = if below { side.y + height - HEIGHT - 6.0 } else { side.y };
                let side = Side { team: side.team, active: active.unwrap_or(-1), x: side.x, shift: side.shift, y };
                if !below {
                    self.battle_team(context, &side, rivals)?;
                }
                if active.is_none() {
                    continue
                }
                self.battle_card(context, &side)?;
                if below && side.team == 0 {
                    if let Some(Value::Str(name)) = self.global(b"co_nom", 0) {
                        self.panel(side.x + 141.0, y + 15.0, 41.0, 14.0, 5.0, PANEL, EDGE, 0.75);
                        self.line(side.x + 161.5, y + 22.0, name, 35.0, 0.75, PICKED, Halign::Middle);
                    }
                }
                self.stats_beside(context, &side, below)?;
            }
        }
        Ok(())
    }

    fn side_number(&self, side: &Side, name: &str, index: i32) -> i32 {
        u32::try_from(index).map_or(0, |i| self.number(&side.name(name), i))
    }

    fn side_real(&self, side: &Side, name: &str) -> f64 {
        let index = side.active.max(0) as u32;
        self.global(&side.name(name), index).map_or(0.0, f64::from)
    }

    fn draw_battle(&mut self, context: &mut Context, ours: &Side, theirs: &Side, x: f64, y: f64) -> gml::Result<()> {
        let this = context.this;
        let have_ours = !self.all_of(OURS).is_empty();
        let rivals = self.all_of(THEIRS).len();
        let touch = self.number(b"touch_control", 0) != 0;

        // in the open areas the cards are smaller, and the rival's is only there while it can be seen
        let zone = self.room.id == BIG_ZONE;
        self.middle_marks(context, theirs, rivals, x, y, zone)?;
        if zone {
            if have_ours {
                self.zone_card(context, ours, x + 8.0, y + 6.0, false)?;
            }
            if rivals > 0 && self.rival_in_view(theirs, touch) {
                let width = self.room.views.first().map_or(576.0, |v| f64::from(v.source_w));
                self.zone_card(context, theirs, x + width - 8.0 - ZONE_WIDTH, y + 6.0, true)?;
            }
        } else if self.together() {
            // the messages are not seen, so the cards are always there
            self.four_cards(context, ours, theirs, rivals)?;
        } else if self.number(b"showpanelcombate", 0) != 0 {
            if have_ours {
                self.battle_card(context, ours)?;
            }
            self.battle_team(context, ours, rivals)?;
            if rivals > 0 {
                self.battle_card(context, theirs)?;
            }
            self.battle_team(context, theirs, rivals)?;
        }
        if !zone && self.duel() {
            if have_ours {
                self.stats_beside(context, ours, false)?;
            }
            if !self.fighting(1).is_empty() {
                self.stats_beside(context, theirs, false)?;
            }
        }
        if !zone && self.value(this, b"CASI_FIN") == 0 {
            self.limits(this, ours, have_ours);
            if self.number(b"battle", 0) != 0 || rivals > 0 {
                self.limits(this, theirs, rivals > 0);
            }
        }

        // what is seen while a key is held
        if self.value(this, b"DIBUJA_PORCENTAJE") != 0 && rivals == 0 {
            if let Some(&capture) = self.all_of(CAPTURE).first() {
                if self.value(capture, b"ACTUAL") != -1 {
                    let share = self.value(capture, b"POS");
                    self.panel(445.0, 46.0, 40.0, 17.0, 5.0, PANEL, EDGE, 0.75);
                    self.battle_text(465.0, 54.5, &format!("{}%", share), 34.0, 0.9, TEXT, Halign::Middle);
                }
            }
        }
        if self.two_players() {
            // neither can see what the other one has
        } else if self.value(this, b"DIBUJA_ATAQUES") != 0 && !touch {
            self.move_list(context, ours)?;
        } else if self.value(this, b"DIBUJA_PKMN") != 0 && !touch {
            self.party_list(context, ours)?;
        } else if self.value(this, b"show_battle_time") != 0 {
            let seconds = self.field(this, b"fight_time", 0).map_or(0.0, f64::from).floor() + 1.0;
            let time = self.call_string(context, CLOCK, &[(30.0 * seconds).into()])?;
            self.panel(x + 268.0, y + 35.0, 40.0, 14.0, 4.5, PANEL, EDGE, 0.75);
            self.line(x + 288.0, y + 42.0, time, 34.0, 0.8, TEXT, Halign::Middle);
            // online they are at the side of the cards
            let beside = !zone && (self.together() || self.duel());
            if have_ours && !beside {
                self.stat_changes(context, ours)?;
            }
            if rivals > 0 && !beside {
                self.stat_changes(context, theirs)?;
            }
        }
        Ok(())
    }

    fn two_players(&self) -> bool {
        self.global(b"PLAYER2", 0).map_or(false, |v| v.is_truthy())
    }

    fn battle_text(&mut self, x: f64, y: f64, text: &str, width: f64, size: f64, colour: i32, align: Halign) {
        let text = self.to_game_text(text);
        self.line(x, y, text, width, size, colour, align);
    }

    /// A Pokémon that has turned into another one shows the other's name, types and sex.
    fn transformed(&mut self, context: &Context, side: &Side) -> gml::Result<Option<usize>> {
        let object = TRANSFORMED[side.team];
        if self.all_of(object).is_empty() {
            return Ok(None)
        }
        let id = self.call(context, EFFECT, &[object.into(), side.number(), side.active.into()])?.round();
        Ok(self.room.instance_list.get_by_instid(id))
    }

    fn battle_card(&mut self, context: &Context, side: &Side) -> gml::Result<()> {
        let this = context.this;
        let (x, y) = (side.x, side.y + 3.0);
        let active = side.active;
        let pokemon = self.side_number(side, "pkmn#", active);
        let status = self.side_number(side, "STD#", active);
        let turned = self.transformed(context, side)?;

        let kinds: Vec<i32> = match turned {
            Some(other) => [b"TP_A" as &[u8], b"TP_B"].iter().map(|n| self.value(other, n)).collect(),
            None => ["tipoA#", "tipoB#", "tipoC#"].iter().map(|n| self.side_number(side, n, active)).collect(),
        };
        let kinds: Vec<i32> = kinds.into_iter().filter(|k| *k > 0).collect();
        // the player can hide the types, and the Battle Frontier always does
        let hidden =
            self.number(b"showTiposEnCombate", 0) == 0 || self.call(context, IN_FRONTIER, &[])?.is_truthy();
        // two players choose it before the battle
        let versus = self.two_players();
        let agreed = !versus || self.all_of(TWO_PLAYERS).first().map_or(true, |&i| self.value(i, b"SHOW_TYPE") != 0);
        let kinds = if hidden || !agreed { Vec::new() } else { kinds };

        let mut name = match turned {
            Some(other) => {
                let other = self.value(other, b"PK");
                self.call_string(context, POKEMON_NAME, &[other.into()])?
            },
            None => self.call_string(context, NAME_IN_PARTY, &[side.number(), active.into()])?,
        };
        let mega = self.value(this, &side.name("MEGAEVO#")) == active;
        if mega && self.call_string(context, POKEMON_NAME, &[pokemon.into()])? == name {
            let form = self.value(this, &side.name("MEGAEVO#_INDEX"));
            name = self.call_string(context, POKEMON_NAME, &[form.into()])?;
        }
        let (energy, max_energy) = (self.side_real(side, "PP_#"), self.side_real(side, "MAX_PP_#"));
        let card = Card {
            x,
            y,
            name,
            level: self.side_number(side, if side.team == 0 { "indexnivel" } else { "nivel#" }, active),
            sex: match turned {
                Some(other) => self.value(other, b"GENERO"),
                None => self.side_number(side, "pkmnsex#", active),
            },
            mega,
            shiny: pokemon > 1000 && self.call(context, IS_SHINY, &[pokemon.into()])?.is_truthy(),
            hp: (self.side_real(side, "PS_#"), self.side_real(side, "XTRA_PS_#")),
            energy: (energy, max_energy),
            // the numbers are an option of the game, and only for the player
            numbers: if side.team == 0 || versus { self.number(b"shownumberPS", 0) } else { 0 },
            kinds,
            status,
            item: self.side_number(side, "objpoke#", active) != 0,
        };
        self.draw_card(context, card)?;

        // experience, only of the players'
        if side.team == 0 || versus {
            let level = self.side_number(side, "nivel#", active);
            let now = self.side_real(side, "exp#");
            let from = f64::from(self.call(context, EXPERIENCE, &[pokemon.into(), level.into()])?);
            let to = f64::from(self.call(context, EXPERIENCE, &[pokemon.into(), (level + 1).into()])?);
            let gained = if now != from && to > from { share_of(now - from, to - from) } else { 0.0 };
            self.share_bar(x + 6.0, y + 40.5, WIDTH - 12.0, 2.0, gained, LEARNT);
        }

        // what kind each move is, and whether it can be used now
        if side.team == 0 && status != FAINTED {
            self.panel(x + 141.0, y + 30.0, 41.0, 12.0, 4.0, PANEL, EDGE, 0.75);
            if active == self.number(b"actual1", 0) {
                self.move_marks(this, x + 144.0, y + 34.0, energy, max_energy);
            } else {
                self.other_marks(context, side, x + 144.0, y + 34.0, energy, max_energy)?;
            }
        } else if side.team == 1 && versus && status != FAINTED {
            self.panel(x + 141.0, y + 30.0, 41.0, 12.0, 4.0, PANEL, EDGE, 0.75);
            self.other_marks(context, side, x + 144.0, y + 34.0, energy, max_energy)?;
        }
        Ok(())
    }

    /// What kind each move is and whether it can be used, in a space of 34 x 5.
    fn move_marks(&mut self, this: usize, x: f64, y: f64, energy: f64, max_energy: f64) {
        if self.value(this, b"MODOCOMBATE") != 0 {
            let ready = energy >= 50.0 || energy == max_energy;
            self.sprite(ENERGY_MARK, i32::from(!ready), x - 2.0, y - 3.0);
            return
        }
        for i in 0..4 {
            let (class, colour) = self.move_state(this, i);
            self.move_mark(class, colour, x + 9.0 * f64::from(i), y);
        }
    }

    fn move_mark(&mut self, class: i32, colour: i32, x: f64, y: f64) {
        let frame = [NO_ENERGY, CAN_USE, BLOCKED].iter().position(|c| *c == colour).map_or(0, |p| p as i32 + 1);
        self.sprite(CLASS_MARKS[class.clamp(0, 2) as usize], frame, x, y);
    }

    /// The same for the second player and for the partner; the game doesn't keep them, they are asked each time.
    fn other_marks(&mut self, context: &Context, side: &Side, x: f64, y: f64, energy: f64, max_energy: f64) -> gml::Result<()> {
        if self.value(context.this, b"MODOCOMBATE") != 0 {
            self.move_marks(context.this, x, y, energy, max_energy);
            return Ok(())
        }
        let active: Value = side.active.into();
        let rival = self.call(context, ON_FIELD[side.team], &[active.clone()])?;
        if self.room.instance_list.get_by_instid(rival.round()).is_none() {
            return Ok(())
        }
        let item = self.side_number(side, "objpoke#", side.active);
        let z_moves = self.call(context, HAS_OWNER, &[Z_POWER[side.team].into(), active.clone()])?.is_truthy();
        for i in 0..4 {
            let mut id = self.call(context, ORIGINAL_MOVE, &[side.number(), active.clone(), (i + 1).into()])?;
            if z_moves {
                id = self.call(context, TO_Z_MOVE, &[item.into(), id])?;
            }
            let state = [side.number(), active.clone(), id.clone(), rival.clone(), (i + 1).into()];
            let colour = self.call_number(context, CAN_ATTACK, &state)?;
            let class = self.call_number(context, MOVE_CLASS, &[id])?;
            self.move_mark(class, colour, x + 9.0 * f64::from(i), y);
        }
        Ok(())
    }

    /// The card of a Pokémon: name, sex and level; types, status and object; health and energy.
    pub(super) fn draw_card(&mut self, context: &Context, card: Card) -> gml::Result<()> {
        let (x, y) = (card.x, card.y);
        self.panel(x, y, WIDTH, HEIGHT, 6.0, PANEL, EDGE, 0.75);

        // name, sex and marks on the left; level on the right
        self.battle_text(x + WIDTH - 6.0, y + 8.5, &format!("Nv {}", card.level), 32.0, 0.8, DIM, Halign::Right);
        let room = 85.0 - if card.mega { 13.0 } else { 0.0 } - if card.shiny { 11.0 } else { 0.0 };
        let full = f64::from(self.text_width(card.name.clone(), FONT_SMALL)).max(1.0);
        let size = (room / full).min(1.0);
        self.menu_string(x + 6.0, y + 8.5 - 7.3 * size, card.name, FONT_SMALL, size, TEXT, Halign::Left);
        let mut at = (x + 8.5 + full * size).round();
        if card.sex != 0 {
            self.sex_sign(card.sex, at + 3.0, y + 8.5);
            at += 9.0;
        }
        if card.mega {
            self.sprite_sized(MEGA, 0, at + 6.0, y + 8.5, 0.75);
            at += 13.0;
        }
        if card.shiny {
            self.sprite(SHINY, 0, at, y + 5.0);
        }

        // status and object on the right, and the types in what is left of the row
        let mut end = x + WIDTH - 6.0;
        if card.item {
            self.sprite(CARRIES, 0, end - 7.0, y + 16.0);
            end -= 11.0;
        }
        if card.status != 0 {
            self.sprite(STATUS, card.status, end - 9.0, y + 20.0);
            end -= 21.0;
        }
        let count = card.kinds.len().max(1) as f64;
        let width = ((end - x - 6.0 - 3.0 * (count - 1.0)) / count).min(38.0);
        for (i, kind) in card.kinds.into_iter().enumerate() {
            let left = x + 6.0 + (width + 3.0) * i as f64;
            let colour = self.call_number(context, TYPE_COLOUR, &[kind.into()])?;
            let name = self.call_string(context, TYPE_NAME, &[kind.into()])?;
            self.box_shape(left, y + 15.5, width, 9.0, 4.5, mix(colour, 0, 0.15));
            self.line(left + width / 2.0, y + 20.0, name, width - 7.0, 0.65, TEXT, Halign::Middle);
        }

        // health and energy
        let ((hp, max_hp), (energy, max_energy)) = (card.hp, card.energy);
        let hp_share = share_of(hp, max_hp);
        let bars = [
            ("PS", 29.5, 4.5, hp_share, hp_colour(hp_share), card.numbers & 1 != 0, hp, max_hp),
            ("PP", 36.0, 3.5, share_of(energy, max_energy), ENERGY, card.numbers & 2 != 0, energy, max_energy),
        ];
        for (label, middle, height, share, colour, numbers, value, max) in bars {
            let middle = y + middle;
            self.battle_text(x + 6.0, middle, label, 12.0, 0.6, DIM, Halign::Left);
            let mut width = WIDTH - 26.0;
            if numbers {
                let numbers = format!("{}/{}", value.round(), max.round());
                self.battle_text(x + WIDTH - 6.0, middle, &numbers, 36.0, 0.65, TEXT, Halign::Right);
                width -= 38.0;
            }
            self.share_bar(x + 20.0, middle - height / 2.0, width, height, share, colour);
        }
        Ok(())
    }

    /// The sign of a male (1) or a female (2), with its middle at `x`, `y`.
    fn sex_sign(&mut self, sex: i32, x: f64, y: f64) {
        if sex == 1 {
            self.ring(x - 0.9, y + 1.0, 2.5, 1.5, MALE);
            self.stroke((x + 0.7, y - 0.6), (x + 2.9, y - 2.8), MALE);
            self.stroke((x + 0.7, y - 3.1), (x + 3.4, y - 3.1), MALE);
            self.stroke((x + 2.9, y - 3.6), (x + 2.9, y - 0.6), MALE);
        } else {
            self.ring(x, y - 1.4, 2.5, 1.5, FEMALE);
            self.stroke((x, y + 0.8), (x, y + 4.2), FEMALE);
            self.stroke((x - 1.7, y + 2.5), (x + 1.7, y + 2.5), FEMALE);
        }
    }

    /// A line one pixel wide.
    fn stroke(&mut self, from: (f64, f64), to: (f64, f64), colour: i32) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = dx.hypot(dy).max(0.01);
        let (nx, ny) = (-dy / long * 0.5, dx / long * 0.5);
        let corners =
            [(from.0 + nx, from.1 + ny), (to.0 + nx, to.1 + ny), (to.0 - nx, to.1 - ny), (from.0 - nx, from.1 - ny)];
        self.triangle([corners[0], corners[1], corners[2]], colour);
        self.triangle([corners[0], corners[2], corners[3]], colour);
    }

    /// The health over each Pokémon of the field, when a side has more than one. The instance that
    /// draws it is the Pokémon. Seen in the same cases as the game's.
    pub fn floating_health(&mut self, context: &Context, team: Option<&Value>) -> gml::Result<bool> {
        let unchanged =
            self.assets.scripts.get_asset(FLOATING.0 as i32).map_or(false, |s| hash(s.source.as_ref()) == FLOATING.1);
        let team = match team.map(|t| t.round()) {
            Some(team @ (1 | 2)) => team as usize - 1,
            _ => return Ok(false),
        };
        if !self.modern_menus || !unchanged {
            return Ok(false)
        }
        let this = context.this;
        let object = self.room.instance_list.get(this).object_index.get();
        let first = [OURS, THEIRS][team];
        let coming = (object == first || object == COMMANDED[team]) && self.value(this, b"comandar") > 4;
        let shown = self.field(this, b"showsprite", 0).map_or(false, |v| v.is_truthy());
        if coming || !shown || (self.all_of(first).len() <= 1 && self.room.id != BIG_ZONE) {
            return Ok(true)
        }
        let index = self.value(this, b"ACTUAL");
        let side = Side { team, active: index, x: 0.0, shift: 0.0, y: 0.0 };
        let (hp, max_hp, most) =
            (self.side_real(&side, "PS_#"), self.side_real(&side, "MAX_PS_#"), self.side_real(&side, "XTRA_PS_#"));
        let mask = self.room.instance_list.get(this).mask_index.get();
        let tall = f64::from(self.call(context, MASK_SIZE, &[mask.into()])?);
        let (x, y) = self.place(this);
        // at the height of the original bar, but centred: that one started at the middle of the Pokémon
        let (x, y) = (x - 18.0, y - 3.0 * tall / 4.0 - 1.5);
        let edge = if index == self.number(&side.name("actual#"), 0) { GOLD } else { BAR_EDGE };
        self.box_alpha(x, y + 1.0, 36.0, 5.0, 2.5, 0, 0.35);
        self.panel(x, y, 36.0, 5.0, 2.5, BAR_BACK, edge, 0.75);
        if hp > 0.0 {
            let width = (34.5 * share_of(hp, most)).max(3.5);
            self.box_shape(x + 0.75, y + 0.75, width, 3.5, 1.75, hp_colour(share_of(hp, max_hp)));
            if width > 5.0 {
                self.box_alpha(x + 2.25, y + 1.35, width - 3.0, 0.7, 0.35, 0xffffff, 0.45);
            }
        }
        Ok(true)
    }

    /// Whether the rival of an open area is on the screen, as the game asks it.
    fn rival_in_view(&self, side: &Side, touch: bool) -> bool {
        let rivals = self.all_of(THEIRS);
        let rival = match rivals.as_slice() {
            [only] => (self.number(b"actual2", 0) == side.active).then_some(*only),
            many => many.iter().copied().find(|&i| self.value(i, b"ACTUAL") == side.active),
        };
        let party = self.all_of(BATTLE).first().map_or(false, |&b| self.value(b, b"DIBUJA_PKMN") != 0);
        let (Some(rival), Some(view)) = (rival, self.room.views.first()) else { return false };
        let (x, y) = self.place(rival);
        let (left, top) = (f64::from(view.source_x), f64::from(view.source_y));
        let inside = x >= left
            && x <= left + f64::from(view.source_w)
            && y >= top
            && y <= top + f64::from(view.source_h);
        inside && !(touch && party)
    }

    /// The card of the open areas: picture, name, level and object; of the player's, also energy and moves.
    fn zone_card(&mut self, context: &Context, side: &Side, x: f64, y: f64, mirrored: bool) -> gml::Result<()> {
        let this = context.this;
        let active = side.active;
        let item = self.side_number(side, "objpoke#", active);
        let own = side.team == 0;
        let height = 18.0 + if item != 0 { 13.0 } else { 0.0 } + if own { 12.0 } else { 0.0 };
        let height = f64::max(height, 28.0);
        self.panel(x, y, ZONE_WIDTH, height, 6.0, PANEL, EDGE, 0.75);

        // the text goes beside the picture, that looks at the other side
        let (picture, left, way) = if mirrored { (x + ZONE_WIDTH - 19.0, x + 7.0, -1) } else { (x + 19.0, x + 38.0, 1) };
        let right = left + ZONE_WIDTH - 45.0;
        let mut pokemon = self.side_number(side, if own { "indexpkmn" } else { "pkmn#" }, active);
        let name = match self.transformed(context, side)? {
            Some(other) => {
                let other = self.value(other, b"PK");
                self.call_string(context, POKEMON_NAME, &[other.into()])?
            },
            None if own => self.call_string(context, NAME_IN_PARTY, &[1.into(), active.into()])?,
            None => self.call_string(context, POKEMON_NAME, &[pokemon.into()])?,
        };
        if own {
            // some Pokémon are shown as shiny by the mod
            if let Some(Value::Str(s)) = self.global(b"mod_vs", 0) {
                if String::from_utf8_lossy(s.as_ref()).contains(&format!("|{}|", pokemon)) {
                    pokemon += 1000;
                }
            }
        }
        let level = self.side_number(side, if own { "indexnivel" } else { "nivel#" }, active);
        let mut row = y + if item == 0 && !own { height / 2.0 } else { 10.0 };
        self.line(left, row, name, 76.0, 0.9, TEXT, Halign::Left);
        self.battle_text(right, row, &format!("Nv {}", level), 28.0, 0.7, DIM, Halign::Right);
        if item != 0 {
            row += 13.0;
            let icon = [item.into(), (left + 5.0).into(), row.into(), 0.6.into()];
            self.call(context, ITEM_ICON, &icon)?;
            let name = self.call_string(context, ITEM_NAME, &[item.into()])?;
            self.line(left + 13.0, row, name, right - left - 13.0, 0.7, DIM, Halign::Left);
        }
        if own {
            row = y + height - 8.0;
            let (energy, max_energy) = (self.side_real(side, "PP_#"), self.side_real(side, "MAX_PP_#"));
            self.battle_text(left, row, "PP", 12.0, 0.6, DIM, Halign::Left);
            self.share_bar(left + 13.0, row - 2.0, right - left - 53.0, 4.0, share_of(energy, max_energy), ENERGY);
            if self.side_number(side, "STD#", active) != FAINTED {
                self.move_marks(this, right - 34.0, row - 2.5, energy, max_energy);
            }
        }
        let at = [pokemon.into(), picture.round().into(), (y + height / 2.0 - 1.0).round().into(), way.into(), (-1).into(), 1.into()];
        self.call(context, POKEMON_ICON, &at)?;
        Ok(())
    }

    /// Kind of a move of the active Pokémon (physical, status or special) and its colour, as the game keeps them.
    fn move_state(&self, this: usize, i: i32) -> (i32, i32) {
        let get = |what: &str| self.value(this, format!("At1_{}{}", i + 1, what).as_bytes());
        (get("_modo"), get("_col"))
    }

    fn share_bar(&mut self, x: f64, y: f64, width: f64, height: f64, share: f64, colour: i32) {
        self.box_shape(x, y, width, height, height / 2.0, EDGE);
        if share > 0.0 {
            self.box_shape(x, y, (width * share).max(height), height, height / 2.0, colour);
        }
    }

    fn sprite_sized(&mut self, id: i32, frame: i32, x: f64, y: f64, size: f64) {
        if let Some(atlas) = self.assets.sprites.get_asset(id).and_then(|s| s.get_atlas_ref(frame)) {
            self.renderer.draw_sprite(atlas, x, y, size, size, 0.0, 0xffffff, 1.0);
        }
    }

    /// The six Pokémon of a side. Of a wild Pokémon only whether its species is already caught.
    fn battle_team(&mut self, context: &Context, side: &Side, rivals: usize) -> gml::Result<()> {
        let (x, y) = (side.x + 141.0, side.y + 3.0);
        let trainer = side.team == 0 || self.number(b"battle", 0) != 0;
        if !trainer && rivals <= 1 {
            let pokemon = self.side_number(side, "pkmn#", side.active);
            let caught = self.call(context, CAUGHT, &[pokemon.into()])?.is_truthy();
            let locked = self.locked(context, side, side.active)?;
            if caught || locked {
                self.panel(x, y, 41.0, 27.0, 5.0, PANEL, EDGE, 0.75);
            }
            if caught {
                self.sprite(BALLS, 0, x + 20.0, y + 13.0);
            }
            if locked {
                self.sprite(LOCK, 0, x + 6.0, y + 5.0);
            }
            return Ok(())
        }
        self.panel(x, y, 41.0, 27.0, 5.0, PANEL, EDGE, 0.75);
        let (ball, chosen) = if trainer { (TEAM_BALL, TEAM_CHOSEN) } else { (TEAM_WILD, WILD_CHOSEN) };
        let next = if side.team == 0 { self.number(b"cambio_pkmn", 0) } else { -1 };
        let fighting = if self.together() { self.fighting(side.team) } else { Vec::new() };
        for i in 0..6 {
            let (at_x, at_y) = (x + 6.0 + 11.0 * f64::from(i % 3), y + 5.0 + 10.0 * f64::from(i / 3));
            let state = match (self.side_number(side, "pkmn#", i) > 0, self.side_number(side, "PS_#", i) > 0) {
                (false, _) => 0,
                (true, true) => 1,
                (true, false) => 2,
            };
            if state == 0 {
                self.box_shape(at_x + 1.5, at_y + 1.5, 4.0, 4.0, 2.0, mix(DIM, PANEL, 0.65));
            } else {
                self.sprite(ball, state, at_x, at_y);
            }
            if next == i {
                self.sprite(TEAM_CHOSEN, 1, at_x, at_y);
            }
            if side.active == i || fighting.contains(&i) {
                self.sprite(chosen, 0, at_x, at_y);
            }
            if self.locked(context, side, i)? {
                self.sprite(LOCK, 0, at_x, at_y);
            }
        }
        Ok(())
    }

    fn locked(&mut self, context: &Context, side: &Side, i: i32) -> gml::Result<bool> {
        if self.all_of(LOCKED).is_empty() {
            return Ok(false)
        }
        Ok(self.call(context, EFFECT_EXISTS, &[LOCKED.into(), side.number(), i.into()])?.is_truthy())
    }

    /// Small bars for the limits of the battle, that the player can hide.
    fn limits(&mut self, this: usize, side: &Side, present: bool) {
        let trainer = side.team == 0 || self.number(b"battle", 0) != 0;
        let used = if side.team == 0 { b"objetos_usados" as &[u8] } else { b"objetos_rival" };
        let bars: [(&[u8], i32, i32, f64, f64, bool); 5] = [
            (b"showLimitChanges", 3711, self.value(this, &side.name("limiteCambEnt#")), 270.0, 7.0, trainer),
            (b"showLimitObjects", 3713, self.number(used, 0), 199.0, 50.0, trainer && present),
            (b"showLimitRecovery", 3712, self.value(this, &side.name("limiteRec#")), 178.0, 50.0, present),
            (b"showLimitChangesByAttack", 3714, self.value(this, &side.name("limiteCamb#")), 158.0, 50.0, present),
            (b"showLimitNonStatsDamage", 3715, self.value(this, &side.name("limiteNonStatsDamage#")), 138.0, 50.0, present),
        ];
        for (option, picture, amount, x, y, here) in bars {
            let option = self.number(option, 0);
            if here && (option == 1 || option == 2 && amount > 0) {
                self.sprite(picture, amount, side.shift + x, side.y + y);
            }
        }
    }

    /// What goes between the two sides: the ball that will be thrown, the clock or the word for a boss.
    fn middle_marks(&mut self, context: &Context, theirs: &Side, rivals: usize, x: f64, y: f64, zone: bool) -> gml::Result<()> {
        let this = context.this;
        if !zone && self.side_number(theirs, "PS_#", theirs.active) > 0 {
            let boss = BOSSES.iter().any(|b| !self.all_of(*b).is_empty());
            let wild = self.number(b"battle", 0) == 0;
            let ball = self.number(b"ball_asign", 0);
            let shown = if let Some(&park) = self.all_of(PARK).first() {
                Some((13, self.value(park, b"parqueballs")))
            } else if self.number(b"showasignball", 0) != 0 && rivals <= 1 && wild && !boss && ball >= 0 {
                let picture = match self.number(b"ObBall", ball as u32) {
                    id @ i32::MIN..=13 => id - 1,
                    id @ 472..=483 => id - 458,
                    522 => 26,
                    _ => 0,
                };
                Some((picture, self.number(b"nObBall", ball as u32)))
            } else {
                None
            };
            if let Some((picture, left)) = shown {
                let colour = match left {
                    11.. => TEXT,
                    6..=10 => HP_HALF,
                    2..=5 => WARN,
                    _ => BAD,
                };
                self.panel(x + 275.0, y + 3.0, 26.0, 27.0, 5.0, PANEL, EDGE, 0.75);
                self.sprite_sized(BALLS, picture, x + 288.0, y + 12.0, 0.85);
                self.battle_text(x + 288.0, y + 23.5, &left.to_string(), 21.0, 0.75, colour, Halign::Middle);
            }
            if wild && boss && self.all_of(PARK).is_empty() {
                let below = !self.all_of(BOSS_BELOW).is_empty();
                let text = match self.field(this, b"txt_boss", 0) {
                    Some(Value::Str(s)) => s,
                    _ => gml::String::from(""),
                };
                let kind = self.side_number(theirs, "tipoA#", theirs.active);
                let colour = self.call(context, TYPE_COLOUR, &[kind.into()])?.round();
                let top = y + if below { 37.5 } else { 20.5 };
                self.line(x + 288.0, top, text, 40.0, 0.95, mix(colour, TEXT, 0.35), Halign::Middle);
            }
        }
        if self.value(this, b"cronocombate") != 0 {
            self.panel(x + 270.0, y + 3.0, 36.0, 30.0, 5.0, PANEL, EDGE, 0.75);
            self.sprite_sized(WATCH, 0, x + 288.0, y + 13.0, 0.85);
            let time = match self.field(this, b"text_timer", 0) {
                Some(Value::Str(s)) => s,
                Some(v) => v.repr(),
                None => gml::String::from(""),
            };
            self.line(x + 288.0, y + 26.5, time, 31.0, 0.75, TEXT, Halign::Middle);
        }
        Ok(())
    }

    /// The back of the lists that open over the field: the Pokémon that fight behind them can still be seen.
    fn glass(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.box_alpha(x, y, w, h, 6.0, BACK, 0.65);
    }

    /// A key, as it is drawn next to what it does.
    fn key_cap(&mut self, this: usize, name: &str, x: f64, y: f64) {
        self.panel(x, y - 6.5, 24.0, 13.0, 3.5, BUTTON, EDGE, 0.75);
        if let Some(Value::Str(key)) = self.field(this, name.as_bytes(), 0) {
            self.line(x + 12.0, y, key, 20.0, 0.8, PICKED, Halign::Middle);
        }
    }

    /// What a move of the player's Pokémon is while it is Dinamax or Gigamax; `normal` when it isn't,
    /// or when the mod is older than v10.25 and doesn't have the script.
    pub(super) fn max_move(&mut self, context: &Context, active: i32, id: i32, what: MaxMove, normal: Value) -> gml::Result<Value> {
        let there = self.assets.scripts.get_asset(MAX_MOVE.0 as i32).map_or(false, |s| s.name.as_ref() == MAX_MOVE.1);
        if !there {
            return Ok(normal)
        }
        self.call(context, MAX_MOVE.0, &[1.into(), active.into(), id.into(), (what as i32).into(), normal])
    }

    pub(super) fn move_name(&mut self, context: &Context, active: i32, id: i32) -> gml::Result<gml::String> {
        let name = self.call(context, MOVE_NAME, &[id.into()])?;
        Ok(match self.max_move(context, active, id, MaxMove::Name, name)? {
            Value::Str(s) => s,
            v => v.repr(),
        })
    }

    /// The moves of the active Pokémon: key, type, kind and energy that they need.
    fn move_list(&mut self, context: &Context, side: &Side) -> gml::Result<()> {
        let this = context.this;
        let moves: Vec<(i32, i32)> = (0..4)
            .map(|i| (i, self.value(this, format!("At1_{}", i + 1).as_bytes())))
            .filter(|m| m.1 > 0)
            .collect();
        let (x, y) = (side.x, side.y + 61.0);
        self.glass(x, y, 182.0, 7.0 + 18.0 * moves.len().max(1) as f64);
        for (row, (i, id)) in moves.into_iter().enumerate() {
            let middle = y + 12.5 + 18.0 * row as f64;
            let (class, state) = self.move_state(this, i);
            // the last kinds of move are not in the game's list of types
            let kind = self.call(context, MOVE_TYPE, &[id.into()])?;
            let kind = self.max_move(context, side.active, id, MaxMove::Kind, kind)?.round();
            let colour = if kind > 0 { self.call_number(context, TYPE_COLOUR, &[kind.into()])? } else { BUTTON };
            let usable = state != NO_ENERGY && state != BLOCKED;
            let fill = mix(colour, PANEL, if usable { 0.25 } else { 0.75 });
            self.key_cap(this, &format!("TC_AT{}", i + 1), x + 5.0, middle);
            self.box_alpha(x + 32.0, middle - 7.5, 145.0, 15.0, 5.0, fill, 0.8);
            if kind > 0 {
                self.sprite(TYPE_ICONS, kind, x + 34.0, middle - 6.0);
            }
            let name = self.move_name(context, side.active, id)?;
            self.line(x + 50.0, middle, name, 80.0, 0.9, if usable { TEXT } else { DIM }, Halign::Left);
            self.sprite(CLASS_MARKS[class.clamp(0, 2) as usize], if state == BLOCKED { 3 } else { 0 }, x + 134.0, middle - 2.5);
            let cost = if self.call(context, Z_MOVE, &[id.into()])?.is_truthy() {
                let original = self.call(context, ORIGINAL_MOVE, &[1.into(), side.active.into(), (i + 1).into()])?;
                self.call(context, Z_MOVE_PP, &[id.into(), original])?
            } else {
                self.call(context, MOVE_PP, &[id.into()])?
            };
            let cost = self.max_move(context, side.active, id, MaxMove::Energy, cost)?.round();
            let colour = if state == NO_ENERGY { WARN } else if usable { TEXT } else { DIM };
            self.battle_text(x + 173.0, middle, &format!("{} PP", cost), 30.0, 0.75, colour, Halign::Right);
        }
        Ok(())
    }

    /// The player's party: key, picture, name, level and health.
    fn party_list(&mut self, context: &Context, side: &Side) -> gml::Result<()> {
        let this = context.this;
        let members: Vec<i32> = (0..6).filter(|i| self.side_number(side, "pkmn#", *i) > 0).collect();
        let (x, y) = (side.x, side.y + 61.0);
        self.glass(x, y, 182.0, 7.0 + 21.0 * members.len().max(1) as f64);
        for (row, i) in members.into_iter().enumerate() {
            let middle = y + 14.0 + 21.0 * row as f64;
            let hp = self.side_number(side, "PS_#", i);
            let max_hp = self.side_number(side, "MAX_PS_#", i);
            let fill = if i == side.active { PANEL_SELECTED } else if hp > 0 { PANEL_EMPTY } else { PANEL_DISABLED };
            self.key_cap(this, &format!("TC_PK{}", i + 1), x + 5.0, middle);
            self.box_alpha(x + 32.0, middle - 9.5, 145.0, 19.0, 5.0, fill, 0.7);
            let name = self.call_string(context, NAME_IN_PARTY, &[side.number(), i.into()])?;
            self.line(x + 58.0, middle - 3.0, name, 84.0, 0.85, if hp > 0 { TEXT } else { DIM }, Halign::Left);
            let level = self.number(b"indexnivel", i as u32);
            self.battle_text(x + 173.0, middle - 3.0, &format!("Nv {}", level), 28.0, 0.7, DIM, Halign::Right);
            self.hp_bar(x + 58.0, middle + 4.0, 115.0, hp, max_hp);
        }
        // the pictures are bigger than their rows, so they go over all of them
        let marked = match self.global(b"mod_vs", 0) {
            Some(Value::Str(s)) => String::from_utf8_lossy(s.as_ref()).into_owned(),
            _ => String::new(),
        };
        let members: Vec<i32> = (0..6).filter(|i| self.side_number(side, "pkmn#", *i) > 0).collect();
        for (row, i) in members.into_iter().enumerate() {
            let pokemon = self.number(b"indexpkmn", i as u32);
            // some Pokémon are shown as shiny by the mod
            let pokemon = if marked.contains(&format!("|{}|", pokemon)) { pokemon + 1000 } else { pokemon };
            let middle = (y + 13.0 + 21.0 * row as f64).floor();
            let icon = [pokemon.into(), (x + 44.0).into(), middle.into(), 1.into(), (-1).into(), 1.into()];
            self.call(context, POKEMON_ICON, &icon)?;
        }
        Ok(())
    }

    /// How much each stat of the Pokémon has gone up or down, in halves of a step and in the order of `STATS`.
    fn stat_amounts(&mut self, context: &Context, side: &Side) -> gml::Result<[i32; 7]> {
        let this = context.this;
        let at = side.active.max(0) as u32;
        let own = |name: &str| self.field(this, &side.name(name), at).map_or(0, |v| v.round());
        let [attack, defence] = [own("Mod_At#"), own("Mod_Def#")];
        let [special, special_defence, speed] = [own("Mod_AtSp#"), own("Mod_DefSp#"), own("Mod_Vel#")];
        let accuracy = (2.0 * self.side_real(side, "prec#")).round() as i32;
        let evasion = self.call_number(context, EVASION, &[side.number(), side.active.into()])?;
        Ok([attack, defence, special, special_defence, speed, accuracy, evasion])
    }

    /// Whether any of the two players holds the key that shows the clock and the stats.
    fn stats_wanted(&self, this: usize) -> bool {
        self.value(this, b"show_battle_time") != 0 || self.number(b"co_t", 0) & PARTNER_LOOKS != 0
    }

    /// At the outer side of the card: for a few seconds, only the stats that have just changed and how much, in
    /// green or red. While the key is held, all of them as they are, golden at the limit, or a dash if unchanged.
    /// They go down from the top or up from the bottom. One that has just changed is marked for a moment.
    fn stats_beside(&mut self, context: &Context, side: &Side, below: bool) -> gml::Result<()> {
        let amounts = self.stat_amounts(context, side)?;
        let key = (side.team, side.active);
        let changes = SEEN.with(|s| s.borrow_mut().entry(key).or_default().look(&amounts, Instant::now()));
        let all = self.stats_wanted(context.this);
        let rows = if all { amounts.into_iter().enumerate().map(|(i, a)| (i, a, 0.0)).collect() } else { changes };
        if rows.is_empty() {
            return Ok(())
        }
        let height = 5.0 + 11.0 * rows.len() as f64;
        let on_right = side.shift - self.room.views.first().map_or(0.0, |v| f64::from(v.source_x)) > 100.0;
        let x = if on_right { side.x + 185.0 } else { side.x - 3.0 - STATS_WIDTH };
        let y = if below { side.y + 3.0 + HEIGHT - height } else { side.y + 3.0 };
        self.panel(x, y, STATS_WIDTH, height, 5.0, PANEL, EDGE, 0.75);
        for (row, (stat, amount, mark)) in rows.into_iter().enumerate() {
            let middle = y + 8.0 + 11.0 * row as f64;
            let colour = if amount > 0 { HP_GOOD } else { BAD };
            if mark > 0.0 {
                self.box_alpha(x + 2.0, middle - 5.0, STATS_WIDTH - 4.0, 10.0, 3.0, colour, 0.35 * mark);
            }
            self.battle_text(x + 5.0, middle, STATS[stat], 24.0, 1.0, TEXT, Halign::Left);
            if amount == 0 {
                self.box_alpha(x + 33.0, middle - 1.0, 9.0, 2.0, 1.0, TEXT, 0.6);
                continue
            }
            self.sprite(ARROWS, i32::from(amount < 0), x + 35.0, middle);
            let value = if all && amount.abs() >= STAT_LIMIT { GOLD } else { mix(colour, TEXT, 0.25) };
            self.battle_text(x + STATS_WIDTH - 4.0, middle, &stat_steps(amount), 17.0, 1.0, value, Halign::Right);
        }
        Ok(())
    }

    /// How many steps each stat has gone up or down.
    fn stat_changes(&mut self, context: &Context, side: &Side) -> gml::Result<()> {
        let labels = [804, 805, 806, 807, 808, 2436, 2437];
        let mut changes: Vec<(i32, i32)> = labels.into_iter().zip(self.stat_amounts(context, side)?).collect();
        changes.retain(|c| c.1 != 0);
        if changes.is_empty() {
            return Ok(())
        }
        let (x, y) = (side.x, side.y + 61.0);
        self.glass(x, y, 153.0, 6.0 + 12.0 * changes.len() as f64);
        for (row, (label, amount)) in changes.into_iter().enumerate() {
            let middle = y + 9.0 + 12.0 * row as f64;
            let label = self.call_string(context, MENU_TEXT, &[label.into()])?;
            self.line(x + 6.0, middle, label, 50.0, 0.8, TEXT, Halign::Left);
            for i in 0..amount.abs().min(12) {
                self.sprite(ARROWS, i32::from(amount < 0), x + 64.0 + 7.0 * f64::from(i), middle);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_stats_that_change_are_shown() {
        let start = Instant::now();
        let at = |s: f64| start + std::time::Duration::from_secs_f64(s);
        let which = |v: Vec<(usize, i32, f64)>| v.into_iter().map(|(i, a, _)| (i, a)).collect::<Vec<_>>();
        let (none, up, down) = ([0; 7], [4, 0, 0, 0, 0, 0, 0], [2, -2, 0, 0, 0, 0, 0]);
        let mut seen = StatsSeen::default();
        assert!(seen.look(&none, at(0.0)).is_empty());
        assert_eq!(seen.look(&up, at(0.5)), [(0, 4, 1.0)]);
        // what it went down by, not what is left
        assert_eq!(which(seen.look(&up, at(1.4))), [(0, 4)]);
        assert_eq!(which(seen.look(&up, at(2.2))), [(0, 4)]);
        assert_eq!(which(seen.look(&down, at(3.0))), [(0, -2), (1, -2)]);
        // two changes of the same move are added up
        assert_eq!(which(seen.look(&[2, -4, 0, 0, 0, 0, 0], at(3.5))), [(0, -2), (1, -4)]);
        for i in 0..7 {
            seen.look(&[2, -4, 0, 0, 0, 0, 0], at(4.0 + 0.5 * f64::from(i)));
        }
        assert_eq!(which(seen.look(&[2, -4, 0, 0, 0, 0, 0], at(7.4))), [(1, -4)]);
        assert!(seen.look(&[2, -4, 0, 0, 0, 0, 0], at(7.6)).is_empty());
        // back to normal is a change too
        assert_eq!(which(seen.look(&none, at(8.0))), [(0, -2), (1, 4)]);
        // the next battle starts clean, but whoever comes in with changes shows them
        assert!(seen.look(&none, at(20.0)).is_empty());
        assert_eq!(which(seen.look(&up, at(40.0))), [(0, 4)]);
    }

    #[test]
    fn stats_are_shown_in_steps_with_their_limit() {
        assert_eq!(stat_steps(4), "+2");
        assert_eq!(stat_steps(1), "+0,5");
        assert_eq!(stat_steps(-3), "-1,5");
        assert_eq!(stat_steps(12), "+6");
        assert_eq!(stat_steps(-14), "-6");
    }
}
