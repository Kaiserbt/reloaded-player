//! Reloaded Player: live map overlay for Pokémon Reloaded.
//!
//! Draws the current room's map (from `livemap_mapas\mapas_N.dat` in the game folder) in the
//! top-right corner of the game screen, with the player and other markers read straight from
//! the engine. The overlay never moves: when the player walks under it, it fades out.
//!
//! - Right click on the map: teleport the player there (same rules as the mod's own live map:
//!   only in the current room, outside battles and cutscenes, never into walls or water).
//! All kinds of markers are always shown.
//!
//! Map pack format ("LMPK"): u32 magic, u32 count, then `count` entries of
//! (u32 room id, u32 offset, u32 size), each pointing at a PNG of the whole room.

use crate::{
    game::{Game, GetAsset},
    gml::{self, runtime::Instruction, Context},
    instance::Instance,
    render::atlas::AtlasRef,
};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    rc::Rc,
};

const PLAYER_OBJECT: &str = "obj_Prota";

/// Kinds of markers.
pub const KIND_COUNT: usize = 6;
const NPC: usize = 0;
const TRAINER: usize = 1;
const ITEM: usize = 2;
const HIDDEN: usize = 3;
const MARK: usize = 4;
const CELL: usize = 5;

/// Marker colours (GM colours are BGR).
const KIND_COLOURS: [i32; KIND_COUNT] = [
    0xB0B0B0, // NPCs: grey
    0x3030E0, // trainers: red
    0x008CFF, // items on the ground: orange
    0xC050A0, // hidden items: purple
    0xFFA046, // mission marks: blue (item marks use gold, see MARK_ITEM_COLOUR)
    0x40D040, // Zygarde cells: green
];
const MARK_ITEM_COLOUR: i32 = 0x28D7FF;
/// The other player of the multiplayer: cyan.
const PARTNER_COLOUR: i32 = 0xFFE000;

/// How long a finger has to stay on the map to teleport.
const HOLD: std::time::Duration = std::time::Duration::from_millis(500);

/// Frames between marker scans.
const SCAN_INTERVAL: u32 = 8;

pub struct LiveMap {
    pub enabled: bool,
    /// Width asked for, as a part of the screen.
    pub size: Option<f64>,
    /// Where the other player of the multiplayer is: room and spot.
    partner: Option<(i32, f64, f64)>,
    /// The map of the room the other player is in, when it isn't ours.
    partner_texture: Option<Texture>,
    /// Which kinds of markers are shown (indexed by kind).
    pub filters: [bool; KIND_COUNT],
    index: HashMap<i32, (PathBuf, u64, u32)>,
    player_obj: Option<i32>,
    texture: Option<Texture>,
    failed_room: Option<i32>,
    alpha: f64,
    scan_code: Option<Result<Rc<[Instruction]>, ()>>,
    scan_timer: u32,
    scan_room: i32,
    markers: Vec<(usize, i32, f64, f64)>, // kind, colour, x, y
    hit: Option<HitArea>,
    pending_teleport: Option<(f64, f64)>,
    flash: u32,
    swallow: Vec<ramen::input::MouseButton>,
    /// When and where a finger touched the map: on a phone, holding it is the right click.
    touch: Option<(std::time::Instant, f64, f64)>,
}

struct Texture {
    room: i32,
    atlas: AtlasRef,
    width: u32,
    height: u32,
}

/// Where the overlay was last drawn, in the game's unscaled screen coordinates.
#[derive(Clone, Copy)]
struct HitArea {
    bx: f64,
    by: f64,
    w: f64,
    h: f64,
    room_w: f64,
    room_h: f64,
}

pub enum Hit {
    Map(f64, f64),
}

impl LiveMap {
    pub fn new(game_dir: &std::path::Path) -> Self {
        let mut index = HashMap::new();
        for n in 1..=9 {
            let path = game_dir.join("livemap_mapas").join(format!("mapas_{}.dat", n));
            if let Ok(entries) = read_index(&path) {
                for (id, offset, size) in entries {
                    index.insert(id, (path.clone(), offset, size));
                }
            }
        }
        if index.is_empty() {
            eprintln!("Live map: no map packs found in {}", game_dir.join("livemap_mapas").display());
        }
        Self {
            enabled: true,
            // everything is shown when the game starts
            filters: [true; KIND_COUNT],
            index,
            player_obj: None,
            texture: None,
            failed_room: None,
            size: None,
            partner: None,
            partner_texture: None,
            alpha: 0.0,
            scan_code: None,
            scan_timer: 0,
            scan_room: -1,
            markers: Vec::new(),
            hit: None,
            pending_teleport: None,
            flash: 0,
            swallow: Vec::new(),
            touch: None,
        }
    }

    /// Frees the map picture (it is uploaded again when next drawn).
    pub fn release_texture(&mut self, renderer: &mut crate::render::Renderer) {
        if let Some(t) = self.partner_texture.take() {
            renderer.delete_sprite(t.atlas);
        }
        if let Some(t) = self.texture.take() {
            renderer.delete_sprite(t.atlas);
        }
    }

    /// Forgets the map picture without freeing it, for when the renderer's textures were replaced.
    pub fn forget_texture(&mut self) {
        self.texture = None;
        self.partner_texture = None;
        self.scan_room = -1;
    }

    pub fn has_maps(&self) -> bool {
        !self.index.is_empty()
    }

    fn hit_test(&self, x: f64, y: f64) -> Option<Hit> {
        let h = self.hit?;
        if x >= h.bx && x < h.bx + h.w && y >= h.by && y < h.by + h.h {
            return Some(Hit::Map((x - h.bx) / h.w * h.room_w, (y - h.by) / h.h * h.room_h))
        }
        None
    }

    /// Handles a mouse press at the given unscaled screen position.
    /// Returns true if the overlay used it (the game should not see it).
    pub fn mouse_down(&mut self, button: ramen::input::MouseButton, x: i32, y: i32) -> bool {
        use ramen::input::MouseButton;
        if !self.enabled {
            return false
        }
        let used = match (self.hit_test(f64::from(x), f64::from(y)), button) {
            (Some(Hit::Map(rx, ry)), MouseButton::Right) => {
                self.pending_teleport = Some((rx, ry));
                true
            },
            (Some(Hit::Map(rx, ry)), MouseButton::Left) if cfg!(target_os = "android") => {
                self.touch = Some((std::time::Instant::now(), rx, ry));
                true
            },
            _ => false,
        };
        if used {
            self.swallow.push(button);
        }
        used
    }

    /// Returns true if this release belongs to a press the overlay used.
    pub fn mouse_up(&mut self, button: ramen::input::MouseButton) -> bool {
        if let Some(i) = self.swallow.iter().position(|b| *b == button) {
            self.swallow.remove(i);
            if let Some((_, x, y)) = self.touch.take().filter(|t| t.0.elapsed() >= HOLD) {
                self.pending_teleport = Some((x, y));
            }
            true
        } else {
            false
        }
    }

    pub fn take_pending_teleport(&mut self) -> Option<(f64, f64)> {
        self.pending_teleport.take()
    }
}

fn partner_dot(r: &mut crate::render::Renderer, x: f64, y: f64, a: f64) {
    r.draw_rectangle(x - 5.0, y - 5.0, x + 4.0, y + 4.0, 0x000000, a);
    r.draw_rectangle(x - 4.0, y - 4.0, x + 3.0, y + 3.0, 0xFFFFFF, a);
    r.draw_rectangle(x - 3.0, y - 3.0, x + 2.0, y + 2.0, PARTNER_COLOUR, a);
}

fn read_index(path: &std::path::Path) -> std::io::Result<Vec<(i32, u64, u32)>> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 8];
    f.read_exact(&mut head)?;
    if &head[0..4] != b"LMPK" {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "not an LMPK file"))
    }
    let count = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let mut table = vec![0u8; count * 12];
    f.read_exact(&mut table)?;
    Ok(table
        .chunks_exact(12)
        .map(|c| {
            let id = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i32;
            let off = u32::from_le_bytes([c[4], c[5], c[6], c[7]]) as u64;
            let size = u32::from_le_bytes([c[8], c[9], c[10], c[11]]);
            (id, off, size)
        })
        .collect())
}

fn load_picture(path: &std::path::Path, offset: u64, size: u32) -> Result<image::RgbaImage, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; size as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    // PNG on a PC; small JPEG on Android (codigo/android/mapas.py)
    image::load_from_memory(&buf)
        .map(|i| i.to_rgba8())
        .map_err(|e| e.to_string())
}

impl Game {
    fn find_object(&self, name: &str) -> i32 {
        self.assets
            .objects
            .iter()
            .position(|o| o.as_ref().map(|o| o.name.to_string() == name).unwrap_or(false))
            .map(|i| i as i32)
            .unwrap_or(-1)
    }

    /// Converts a room position to framebuffer (screen) coordinates using the room's views.
    fn room_to_screen(&self, x: f64, y: f64) -> (f64, f64) {
        if self.room.views_enabled {
            if let Some(v) = self.room.views.iter().find(|v| v.visible) {
                if v.source_w > 0 && v.source_h > 0 {
                    let sx = f64::from(v.port_x) + (x - f64::from(v.source_x)) * f64::from(v.port_w) / f64::from(v.source_w);
                    let sy = f64::from(v.port_y) + (y - f64::from(v.source_y)) * f64::from(v.port_h) / f64::from(v.source_h);
                    return (sx, sy)
                }
            }
        }
        (x, y)
    }

    fn instance_positions(&self, object: i32) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        if object < 0 {
            return out
        }
        let mut iter = self.room.instance_list.iter_by_identity(object);
        while let Some(h) = iter.next(&self.room.instance_list) {
            let inst = self.room.instance_list.get(h);
            out.push((inst.x.get().into(), inst.y.get().into()));
        }
        out
    }

    /// Runs a piece of GML in a dummy instance (like room creation code) and returns its
    /// return value as text.
    /// Runs some code of our own in the game and returns what it returns, as text.
    pub fn livemap_run_gml(&mut self, code: &[Instruction]) -> gml::Result<Vec<u8>> {
        let dummy = self
            .room
            .instance_list
            .insert_dummy(Instance::new_dummy(self.assets.objects.get_asset(0).map(|x| x.as_ref())));
        let mut context = Context::with_single_instance(dummy);
        let result = self.execute(code, &mut context);
        self.room.instance_list.remove_dummy(dummy);
        result?;
        Ok(match &context.return_value {
            gml::Value::Str(s) => s.as_ref().to_vec(),
            gml::Value::Real(r) => r.to_string().into_bytes(),
        })
    }

    /// GML that lists the markers of the current room, built from the objects this game has.
    /// Mirrors what the mod writes for its external live map (livemap\ent.txt).
    fn livemap_scan_source(&self) -> String {
        let o = |name: &str| self.find_object(name);
        let (prota, people, trainer) = (o(PLAYER_OBJECT), o("obj_people"), o("obj_Entrenador"));
        let (item, hidden, cell) = (o("obj_SueloObject"), o("obj_SueloObjectINV"), o("obj_ZygardeCell"));
        let mut src = String::from("var s; s=\"\";");
        if people >= 0 {
            let is_trainer = if trainer >= 0 {
                format!("object_index={0} || object_is_ancestor(object_index,{0}) || ", trainer)
            } else {
                String::new()
            };
            let not_player = if prota >= 0 { format!(" && object_index!={}", prota) } else { String::new() };
            src += &format!(
                "with({people}){{ if(visible{not_player}){{ if({is_trainer}variable_local_exists(\"TRAINER\"))s+=\"1 \"; else s+=\"0 \"; s+=string(round(x))+\" \"+string(round(y))+\";\"; }} }}"
            );
        }
        // mission/item marks ("!" over people and things), only if the mod's marks are on
        src += "if(variable_global_exists(\"mod_mkl\")){ var i,show; show=true; \
                if(variable_global_exists(\"mod_marcas\"))show=global.mod_marcas; \
                if(show){ for(i=0;i<ds_list_size(global.mod_mkl);i+=1){ with(ds_list_find_value(global.mod_mkl,i)){ \
                if(variable_local_exists(\"mod_mk\")){ if(mod_mk>0)s+=string(3+mod_mk)+\" \"+string(round(x))+\" \"+string(round(y))+\";\"; } } } } }";
        for (obj, code) in [(item, 2), (hidden, 3), (cell, 6)] {
            if obj >= 0 {
                src += &format!("with({obj}){{ s+=\"{code} \"+string(round(x))+\" \"+string(round(y))+\";\"; }}");
            }
        }
        // the other player of the mod's multiplayer, wherever they are
        src += "if(variable_global_exists(\"co_on\")){ if(global.co_on){ if(global.co_vi) \
                s+=\"7 \"+string(round(global.co_x))+\" \"+string(round(global.co_y))+\" \"+string(global.co_rm)+\";\"; } }";
        src += "return s;";
        src
    }

    fn livemap_scan(&mut self, map: &mut LiveMap) {
        if map.scan_code.is_none() {
            let src = self.livemap_scan_source();
            map.scan_code = Some(self.compiler.compile(src.as_bytes()).map_err(|e| {
                eprintln!("Live map: could not compile the marker scan: {}", e);
            }));
        }
        let Some(Ok(code)) = map.scan_code.clone() else { return };
        match self.livemap_run_gml(&code) {
            Ok(text) => {
                map.markers.clear();
                map.partner = None;
                for entry in text.split(|&b| b == b';') {
                    let entry = String::from_utf8_lossy(entry);
                    let mut parts = entry.split_whitespace();
                    let (Some(k), Some(x), Some(y)) = (parts.next(), parts.next(), parts.next()) else { continue };
                    let (Ok(k), Ok(x), Ok(y)) = (k.parse::<usize>(), x.parse::<f64>(), y.parse::<f64>()) else { continue };
                    if k == 7 {
                        if let Some(Ok(room)) = parts.next().map(str::parse::<i32>) {
                            map.partner = Some((room, x, y));
                        }
                        continue
                    }
                    let (kind, colour) = match k {
                        0 => (NPC, KIND_COLOURS[NPC]),
                        1 => (TRAINER, KIND_COLOURS[TRAINER]),
                        2 => (ITEM, KIND_COLOURS[ITEM]),
                        3 => (HIDDEN, KIND_COLOURS[HIDDEN]),
                        4 => (MARK, KIND_COLOURS[MARK]),
                        5 => (MARK, MARK_ITEM_COLOUR),
                        6 => (CELL, KIND_COLOURS[CELL]),
                        _ => continue,
                    };
                    map.markers.push((kind, colour, x, y));
                }
            },
            Err(e) => {
                eprintln!("Live map: marker scan failed, markers disabled: {}", e);
                map.scan_code = Some(Err(()));
                map.markers.clear();
            },
        }
    }

    /// Teleports the player to a spot in the current room, with the same checks as the mod's
    /// own live map: only while walking around (no battle, no cutscene), and to the nearest free
    /// spot (8px steps, up to 64px away) that is not a wall or water. Returns true if moved.
    fn livemap_teleport_to(&mut self, x: f64, y: f64) -> bool {
        let o = |name: &str| self.find_object(name);
        let (prota, explorer, battle, water) = (o(PLAYER_OBJECT), o("EXPLORER"), o("BATTLE"), o("obj_agua1"));
        if prota < 0 {
            return false
        }
        let mut cond = format!("instance_exists({})", prota);
        if explorer >= 0 {
            cond += &format!(" && instance_exists({})", explorer);
        }
        if battle >= 0 {
            cond += &format!(" && !instance_exists({})", battle);
        }
        let water_check =
            if water >= 0 { format!(" && !place_meeting(tx,ty,{})", water) } else { String::new() };
        let src = format!(
            "var tx,ty,d,i,j,ok,busy; ok=false; busy=false; \
             if(variable_global_exists(\"wait\"))busy=global.wait; \
             if(!({cond}) || busy)return \"0\"; \
             for(d=0;d<=64 && !ok;d+=8){{ for(i=-d;i<=d && !ok;i+=8){{ for(j=-d;j<=d && !ok;j+=8){{ \
               if(max(abs(i),abs(j))=d){{ tx={x}+i; ty={y}+j; \
                 if(tx>8 && ty>8 && tx<room_width-8 && ty<room_height-8){{ \
                   with({prota}){{ if(!place_meeting(tx,ty,1){water_check})ok=true; }} }} }} }} }} }} \
             if(!ok)return \"0\"; \
             with({prota}){{ x=tx; y=ty; xprevious=tx; yprevious=ty; speed=0; }} return \"1\";",
            x = x.round(),
            y = y.round(),
        );
        let code = match self.compiler.compile(src.as_bytes()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Live map: could not compile the teleport: {}", e);
                return false
            },
        };
        match self.livemap_run_gml(&code) {
            Ok(r) => r == b"1",
            Err(e) => {
                eprintln!("Live map: teleport failed: {}", e);
                false
            },
        }
    }

    /// Carries out a teleport requested by a right click on the map, if any.
    /// Call between frames (from the window event handling).
    pub fn livemap_apply_teleport(&mut self) {
        let Some(mut map) = self.livemap.take() else { return };
        if let Some((x, y)) = map.take_pending_teleport() {
            if self.livemap_teleport_to(x, y) {
                map.scan_timer = 0; // refresh markers right away
            } else {
                map.flash = 20; // red outline: could not teleport there
            }
        }
        self.livemap = Some(map);
    }

    /// Draws the live map overlay. Call after the room has been drawn, before presenting.
    /// Reads one of the game's global variables (missing = None).
    pub fn mod_global(&self, name: &[u8]) -> Option<gml::Value> {
        let id = self.compiler.find_field_id(name)?;
        self.globals.fields.get(&id).and_then(|f| f.get(0))
    }

    /// True while the game shows a menu, a dialog or a cutscene (the player can't walk).
    pub fn mod_menu_open(&self) -> bool {
        let real = |name: &[u8]| self.mod_global(name).map(|v| f64::from(v));
        real(b"drawModalSystem").map_or(false, |v| v != -1.0)
            || real(b"drawPriorModalSystem").map_or(false, |v| v != -1.0)
            || real(b"wait").map_or(false, |v| v != 0.0)
    }

    pub fn draw_livemap(&mut self) {
        let mut map = match self.livemap.take() {
            Some(m) => m,
            None => return,
        };
        map.hit = None;
        self.draw_livemap_inner(&mut map);
        self.livemap = Some(map);
    }

    /// Under the map, a smaller one of the room of the other player when it is another one.
    fn draw_partner_room(&mut self, map: &mut LiveMap, room_id: i32, corner: (f64, f64), max: (f64, f64), a: f64) {
        let Some((room, x, y)) = map.partner.filter(|p| p.0 != room_id) else { return };
        let Some((w, h)) = usize::try_from(room)
            .ok()
            .and_then(|i| self.assets.rooms.get(i))
            .and_then(|r| r.as_ref())
            .map(|r| (r.width.max(1) as f64, r.height.max(1) as f64))
        else {
            return
        };
        let scale = (max.0 * 0.7 / w).min(max.1 * 0.7 / h);
        let (bw, bh) = ((w * scale).floor().max(8.0), (h * scale).floor().max(8.0));
        let (bx, by) = (corner.0 - bw, corner.1 + 8.0);
        if map.partner_texture.as_ref().map_or(true, |t| t.room != room || t.width != bw as u32) {
            if let Some(t) = map.partner_texture.take() {
                self.renderer.delete_sprite(t.atlas);
            }
            let Some((path, off, size)) = map.index.get(&room).cloned() else { return };
            let Ok(img) = load_picture(&path, off, size) else { return };
            let img = image::imageops::resize(&img, bw as u32, bh as u32, image::imageops::FilterType::Triangle);
            let Ok(atlas) =
                self.renderer.upload_sprite(img.into_raw().into_boxed_slice(), bw as i32, bh as i32, 0, 0)
            else {
                return
            };
            map.partner_texture = Some(Texture { room, atlas, width: bw as u32, height: bh as u32 });
        }
        let Some(tex) = map.partner_texture.as_ref() else { return };
        let r = &mut self.renderer;
        r.draw_sprite(tex.atlas, bx, by, 1.0, 1.0, 0.0, 0xFFFFFF, a);
        r.draw_rectangle_outline(bx - 2.0, by - 2.0, bx + bw + 1.0, by + bh + 1.0, PARTNER_COLOUR, a);
        partner_dot(r, bx + x / w * bw, by + y / h * bh, a);
    }

    fn draw_livemap_inner(&mut self, map: &mut LiveMap) {
        if !map.enabled || !map.has_maps() {
            return
        }
        // hidden while a menu, dialog or cutscene is open (it would cover the menu)
        if self.mod_menu_open() {
            map.alpha = 0.0;
            return
        }
        let player_obj = *map.player_obj.get_or_insert_with(|| self.find_object(PLAYER_OBJECT));
        // only rooms where the player exists and that have a map image
        let player = match self.instance_positions(player_obj).first() {
            Some(&p) => p,
            None => return,
        };
        let room_id = self.room.id;
        let (room_w, room_h) = (self.room.width.max(1) as f64, self.room.height.max(1) as f64);
        let (mut fb_w, mut fb_h) = (self.unscaled_width as f64, self.unscaled_height as f64);
        // stay inside the area the game actually draws to (its view ports), not the whole framebuffer
        if self.room.views_enabled {
            let (mut right, mut bottom) = (0.0f64, 0.0f64);
            for v in self.room.views.iter().filter(|v| v.visible) {
                right = right.max(f64::from(v.port_x) + f64::from(v.port_w));
                bottom = bottom.max(f64::from(v.port_y) + f64::from(v.port_h));
            }
            if right > 0.0 && bottom > 0.0 {
                fb_w = fb_w.min(right);
                fb_h = fb_h.min(bottom);
            }
        }
        if fb_w < 32.0 || fb_h < 32.0 {
            return
        }

        // overlay box: top-right, keeps the room's proportions
        // RELOADED_LIVEMAP_SIZE (e.g. 0.5) overrides the size, mainly for testing
        let size = std::env::var("RELOADED_LIVEMAP_SIZE").ok().and_then(|s| s.parse::<f64>().ok()).or(map.size).unwrap_or(0.28);
        let size = size.clamp(0.1, 0.9);
        let max_w = (fb_w * size).floor();
        let max_h = (fb_h * (size * 1.43).min(0.95)).floor();
        let scale = (max_w / room_w).min(max_h / room_h);
        let (box_w, box_h) = ((room_w * scale).floor().max(8.0), (room_h * scale).floor().max(8.0));
        let margin = (fb_w * 0.01).max(4.0).floor();
        // on a phone, the buttons of the corner go over the edge of the picture
        let side = if cfg!(target_os = "android") { (fb_w * 0.05).floor() } else { margin };
        let (bx, by) = (fb_w - side - box_w, margin);


        // (re)load the room texture
        let needs_load = match &map.texture {
            Some(t) => t.room != room_id || t.width != box_w as u32 || t.height != box_h as u32,
            None => true,
        };
        if needs_load {
            if let Some(t) = map.texture.take() {
                self.renderer.delete_sprite(t.atlas);
            }
            if map.failed_room == Some(room_id) {
                return
            }
            let Some((path, off, size)) = map.index.get(&room_id).cloned() else {
                map.failed_room = Some(room_id);
                return
            };
            let img = match load_picture(&path, off, size) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("Live map: could not load room {}: {}", room_id, e);
                    map.failed_room = Some(room_id);
                    return
                },
            };
            let img = image::imageops::resize(&img, box_w as u32, box_h as u32, image::imageops::FilterType::Triangle);
            match self.renderer.upload_sprite(img.into_raw().into_boxed_slice(), box_w as i32, box_h as i32, 0, 0) {
                Ok(atlas) => {
                    map.failed_room = None;
                    map.texture = Some(Texture { room: room_id, atlas, width: box_w as u32, height: box_h as u32 })
                },
                Err(e) => {
                    eprintln!("Live map: upload failed: {}", e);
                    map.failed_room = Some(room_id);
                    return
                },
            }
        }
        if map.texture.is_none() {
            return
        }

        // hide (without moving) while the player is under the overlay
        let (px, py) = self.room_to_screen(player.0, player.1);
        let pad = 16.0;
        let under = px >= bx - pad && px <= bx + box_w + pad && py >= by - pad && py <= by + box_h + pad;
        let target = if under { 0.0 } else { 0.9 };
        map.alpha += (target - map.alpha).clamp(-0.15, 0.15);
        if map.alpha <= 0.01 {
            return
        }
        let a = map.alpha;
        if a >= 0.5 {
            map.hit = Some(HitArea { bx, by, w: box_w, h: box_h, room_w, room_h });
        }

        // refresh the markers every few frames (and right away in a new room)
        if map.scan_room != room_id || map.scan_timer == 0 {
            map.scan_room = room_id;
            map.scan_timer = SCAN_INTERVAL;
            self.livemap_scan(map);
        }
        map.scan_timer -= 1;

        // draw in plain screen space, then restore the game's render state
        let model = self.renderer.get_model_matrix();
        let blend = self.renderer.get_alpha_blending();
        let depth_test = self.renderer.get_depth_test();
        let fog = self.renderer.get_fog();
        let lighting = self.renderer.get_lighting_enabled();
        #[rustfmt::skip]
        self.renderer.set_model_matrix([
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ]);
        self.renderer.set_alpha_blending(true);
        self.renderer.set_depth_test(false);
        self.renderer.set_fog(None);
        self.renderer.set_lighting_enabled(false);

        let tex = map.texture.as_ref().unwrap();
        let outline = if map.flash > 0 { 0x2020FF } else { 0xE0E0E0 };
        map.flash = map.flash.saturating_sub(1);
        let r = &mut self.renderer;
        r.draw_rectangle(bx - 2.0, by - 2.0, bx + box_w + 1.0, by + box_h + 1.0, 0x202020, a);
        r.draw_sprite(tex.atlas, bx, by, 1.0, 1.0, 0.0, 0xFFFFFF, a);
        r.draw_rectangle_outline(bx - 2.0, by - 2.0, bx + box_w + 1.0, by + box_h + 1.0, outline, a);

        let to_map = |x: f64, y: f64| (bx + x / room_w * box_w, by + y / room_h * box_h);
        let dot = |r: &mut crate::render::Renderer, x: f64, y: f64, size: f64, colour: i32| {
            let (mx, my) = to_map(x, y);
            let h = size / 2.0;
            r.draw_rectangle(mx - h - 1.0, my - h - 1.0, mx + h, my + h, 0x000000, a);
            r.draw_rectangle(mx - h, my - h, mx + h - 1.0, my + h - 1.0, colour, a);
        };
        // marks go last so they stay on top of the person or thing they belong to
        for pass in [false, true] {
            for &(kind, colour, x, y) in map.markers.iter() {
                if (kind == MARK) == pass && map.filters[kind] {
                    dot(r, x, y, if kind == MARK { 4.0 } else { 3.0 }, colour);
                }
            }
        }
        dot(r, player.0, player.1, 5.0, 0xFFFFFF); // player: white
        if let Some((_, x, y)) = map.partner.filter(|p| p.0 == room_id) {
            let (mx, my) = to_map(x, y);
            partner_dot(r, mx, my, a);
        }
        self.draw_partner_room(map, room_id, (bx + box_w, by + box_h), (max_w, max_h), a);

        self.renderer.set_model_matrix(model);
        self.renderer.set_alpha_blending(blend);
        self.renderer.set_depth_test(depth_test);
        self.renderer.set_fog(fog);
        self.renderer.set_lighting_enabled(lighting);
    }
}
