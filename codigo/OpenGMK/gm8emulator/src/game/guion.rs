//! Reloaded Player, only for testing (feature `fotos`): plays on its own what a text file says.
//!
//! `GUION=file`, one order per line: `<time> <order> [argument]`. The time counts the times the game
//! looked at the keyboard; `+n` is n after the line before.
//! Orders: `tecla <vk>` (pressed for 3), `clic <x y>`, `guarda <0-5>`, `carga <0-5>`, `gml <code>` (prints what it
//! returns), `foto <file>`, `vuelca <file>` (every variable, to compare), `viejo <file>` (saves a state
//! as launchers before v1.19.4 did), `fin`, `vivo <file>` (from then on, whenever that file appears, does its
//! orders and deletes it; write it with another name and rename it).

use crate::{
    game::{quickstate::StateRequest, replay::Replay, savestate::SaveState, Game},
    gml::Value,
    instance::Field,
};
use std::cell::RefCell;

#[derive(Default)]
struct Script {
    lines: Vec<(u32, String, String)>,
    now: u32,
    release: Vec<(u32, u8)>,
    live: Option<String>,
}

thread_local!(static SCRIPT: RefCell<Option<Script>> = RefCell::new(read()));

fn read() -> Option<Script> {
    let text = std::fs::read_to_string(std::env::var_os("GUION")?).expect("GUION");
    Some(Script { lines: parse(&text, 0), ..Default::default() })
}

fn parse(text: &str, mut last: u32) -> Vec<(u32, String, String)> {
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut parts = line.splitn(3, ' ');
        let time = parts.next().unwrap();
        last = time.strip_prefix('+').map_or_else(|| time.parse().unwrap(), |n| last + n.parse::<u32>().unwrap());
        lines.push((last, parts.next().unwrap().into(), parts.next().unwrap_or("").into()));
    }
    lines.reverse();
    lines
}

pub fn active() -> bool {
    SCRIPT.with(|s| s.borrow().is_some())
}

impl Game {
    fn variables_as_text(&self) -> String {
        let show = |v: &Value| match v {
            Value::Real(r) => format!("{:?}", f64::from(*r)),
            Value::Str(s) => format!("{:?}", s.to_string()),
        };
        let mut lines = Vec::new();
        let mut add = |owner: &str, name: &str, field: &Field| match field {
            Field::Single(v) => lines.push(format!("{owner}.{name} = {}", show(v))),
            Field::Array(a) => lines.extend(a.iter().map(|(i, v)| format!("{owner}.{name}[{i:06}] = {}", show(v)))),
        };
        let name = |id: &usize| self.compiler.field_names().get(*id).map_or("?".into(), |n| String::from_utf8_lossy(n));
        for (id, field) in &self.globals.fields {
            add("global", &name(id), field);
        }
        for (var, field) in &self.globals.vars {
            add("global", &format!("{var:?}"), field);
        }
        let mut instances = Vec::new();
        let mut iter = self.room.instance_list.iter_by_drawing();
        while let Some(handle) = iter.next(&self.room.instance_list) {
            let i = self.room.instance_list.get(handle);
            let owner = format!("{}#{}", i.object_index.get(), i.id.get());
            for (id, field) in i.fields.borrow().iter() {
                add(&owner, &name(id), field);
            }
            instances.push(format!(
                "{owner}: x={:?} y={:?} sprite={} image={:?} alarms={:?}",
                f64::from(i.x.get()),
                f64::from(i.y.get()),
                i.sprite_index.get(),
                f64::from(i.image_index.get()),
                i.alarms.borrow().iter().collect::<std::collections::BTreeMap<_, _>>()
            ));
        }
        lines.extend(instances);
        lines.push(format!("sala = {}", self.room.id));
        lines.sort();
        lines.join("\n")
    }

    pub fn guion_step(&mut self) {
        let Some(mut script) = SCRIPT.with(|s| s.borrow_mut().take()) else { return };
        script.now += 1;
        let now = script.now;
        if let Some(text) = script.live.as_ref().filter(|_| script.lines.is_empty()).and_then(|f| {
            let text = std::fs::read_to_string(f).ok()?;
            std::fs::remove_file(f).ok()?;
            Some(text)
        }) {
            script.lines = parse(&text, now);
        }
        script.release.retain(|(time, vk)| {
            let keep = *time > now;
            if !keep && *vk == 0 {
                self.input.mouse_release(1, true);
            } else if !keep {
                self.input.button_release(*vk, true);
            }
            keep
        });
        while script.lines.last().map_or(false, |l| l.0 <= now) {
            let (_, order, arg) = script.lines.pop().unwrap();
            match order.as_str() {
                "tecla" => {
                    let vk = arg.parse().unwrap();
                    self.input.button_press(vk, true);
                    script.release.push((now + 3, vk));
                },
                // `clic x y`: left click at that point of the window
                "clic" => {
                    let (x, y) = arg.split_once(' ').unwrap();
                    let (x, y): (i32, i32) = (x.parse().unwrap(), y.parse().unwrap());
                    self.input.mouse_move_to((x, y));
                    // as when the mouse of the person stays there
                    let (w, h) = self.window_inner_size;
                    let at = (x * w as i32 / self.unscaled_width as i32, y * h as i32 / self.unscaled_height as i32);
                    self.last_window_mouse = Some(at);
                    self.last_game_mouse = self.window_to_game_coords(at.0, at.1);
                    self.input.mouse_press(1, true);
                    script.release.push((now + 3, 0));
                },
                "guarda" => self.state_request = Some(StateRequest::Save(arg.parse().unwrap())),
                "carga" => self.state_request = Some(StateRequest::Load(arg.parse().unwrap())),
                "gml" => {
                    let code = self.compiler.compile(arg.as_bytes()).map_err(|e| e.message);
                    // the code can stop the game with a dialog: the rest of the orders go on inside it
                    SCRIPT.with(|s| *s.borrow_mut() = Some(script));
                    let result = code.and_then(|c| self.livemap_run_gml(&c).map_err(|e| e.to_string()));
                    script = SCRIPT.with(|s| s.borrow_mut().take()).unwrap();
                    match result {
                        Ok(text) => eprintln!("[guion {now}] {}", encoding_rs::WINDOWS_1252.decode(&text).0),
                        Err(e) => eprintln!("[guion {now}] ERROR {e}"),
                    }
                },
                "foto" => {
                    self.renderer.flush_queue();
                    let (w, h) = (self.unscaled_width, self.unscaled_height);
                    let mut pixels = self.renderer.get_pixels(0, 0, w as _, h as _).into_vec();
                    pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
                    image::RgbaImage::from_vec(w, h, pixels).unwrap().save(&arg).unwrap();
                },
                "vuelca" => std::fs::write(&arg, self.variables_as_text()).unwrap(),
                "viejo" => {
                    let state = SaveState::from(self, Replay::new(0, 0), self.renderer.state(), false);
                    state.save_to_file(&arg.into(), &mut crate::game::savestate::Buffer::new()).unwrap();
                },
                "vivo" => script.live = Some(arg),
                "fin" => self.close_requested = true,
                _ => panic!("orden desconocida: {order}"),
            }
        }
        SCRIPT.with(|s| *s.borrow_mut() = Some(script));
    }
}
