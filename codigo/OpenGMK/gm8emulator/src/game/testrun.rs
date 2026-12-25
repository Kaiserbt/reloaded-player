//! Reloaded Player: recorded test runs, to find out whether a change breaks the game.
//!
//! `--record DIR` plays normally and writes down everything the player does.
//! `--check DIR` plays it again on its own, as fast as it can, and compares the result.
//!
//! The clock and the random numbers start from the same values, so the same input gives the same
//! game. Every few frames the state of the game (room, random seed, instances) is noted, and every
//! second a small picture of the screen, without the live map or messages.
//!
//! Files the game writes (saves, options, screenshots) go to a copy inside DIR, both when recording
//! and when checking: the player's own saves are never touched.
//!
//! Contents of DIR:
//! - `inicio\`: the writable files as they were when the recording started
//! - `juego\`: working copy of `inicio\`
//! - `prueba.bin`: the recording (a list of `Entry`)
//! - `resultado.txt`: what the last check found, as `name=value` lines
//! - `antes.png`, `ahora.png`: the first screen that came out different, if any

use crate::{game::Game, gml::datetime, input::Input};
use serde::{Deserialize, Serialize};
use std::{
    collections::{hash_map::DefaultHasher, VecDeque},
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{BufReader, BufWriter, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        OnceLock,
    },
};

const RECORDING: &str = "prueba.bin";
const RESULT: &str = "resultado.txt";
const START_DIR: &str = "inicio";
const WORK_DIR: &str = "juego";
const FORMAT: u32 = 2;

/// Frames between two notes of the game's state, and between two pictures (the game runs at 30 fps).
const STATE_INTERVAL: u32 = 15;
const PICTURE_INTERVAL: u32 = 30;
/// Many menus don't let the frame end: they draw the screen again and again until they are closed.
/// Pictures of those are taken every so many times.
const REDRAW_INTERVAL: u32 = 15;
/// Width of the pictures.
const PICTURE_WIDTH: u32 = 320;
/// Two pictures are different when more than this share of their pixels differs clearly. The same
/// computer draws the same thing twice, so it only has to forgive a stray pixel or two.
const PICTURE_TOLERANCE: f64 = 0.0001;
const PIXEL_TOLERANCE: u8 = 16;

/// Files and folders the game writes to, relative to its folder.
const WRITABLE: [&str; 6] =
    ["data/partidas", "data/capturas", "data/text/config.ini", "data/audio/config.ini", "livemap", "LogBattle.txt"];
/// Of those, the ones that only grow and that the game doesn't need: they start empty.
const START_EMPTY: [&str; 3] = ["data/capturas", "livemap", "LogBattle.txt"];

static SANDBOX: OnceLock<PathBuf> = OnceLock::new();
static CHECKING: AtomicBool = AtomicBool::new(false);
static GAME_ERRORS: AtomicU32 = AtomicU32::new(0);

/// True while a recording is being played back: nothing should wait, make noise or open programs.
pub fn checking() -> bool {
    CHECKING.load(Ordering::Relaxed)
}

/// Counts an error in the game's code (the game goes on after most of them).
pub fn note_game_error() {
    GAME_ERRORS.fetch_add(1, Ordering::Relaxed);
}

/// Windows gives full paths as `\\?\C:\...`, which can't be compared or searched like the usual ones.
fn plain(path: &Path) -> PathBuf {
    path.to_str().and_then(|p| p.strip_prefix(r"\\?\")).map_or_else(|| path.into(), PathBuf::from)
}

/// `path` relative to the game's folder, with `/` and without `.` or `..`. None if it's outside.
fn relative(path: &str) -> Option<String> {
    let path = plain(Path::new(path));
    let path = if path.is_absolute() { path.strip_prefix(plain(&std::env::current_dir().ok()?)).ok()?.into() } else { path };
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => (),
            Component::ParentDir => drop(parts.pop()?),
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

fn is_writable(relative: &str) -> bool {
    let path = relative.to_lowercase();
    WRITABLE.iter().any(|w| {
        let w = w.to_lowercase();
        path.strip_prefix(&w).map_or(false, |rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// Where a file of the game really is: its copy in the test's folder if it's one the game writes.
pub fn redirect(path: String) -> String {
    match SANDBOX.get().and_then(|dir| relative(&path).filter(|p| is_writable(p)).map(|p| dir.join(p))) {
        Some(p) => p.to_string_lossy().into_owned(),
        None => path,
    }
}

/// Like `redirect`, for files about to be written, moved or deleted: during a test, nothing outside
/// the test's folder can change, so any other file goes to `otros\`.
pub fn redirect_write(path: &str) -> PathBuf {
    let Some(dir) = SANDBOX.get() else { return path.into() };
    if Path::new(path).starts_with(dir) {
        return path.into()
    }
    let others = dir.join("otros");
    let _ = fs::create_dir_all(&others);
    others.join(Path::new(path).file_name().unwrap_or_default())
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if from.is_file() {
        fs::create_dir_all(to.parent().unwrap_or(to))?;
        fs::write(to, fs::read(from)?)?; // not fs::copy: a read-only file would stay read-only
    }
    Ok(())
}

/// What the player did between two moments of the game. `call` counts the times the game looked at
/// the keyboard and mouse within the same frame (some of its scripts do it on their own).
#[derive(Clone, Serialize, Deserialize)]
struct Action {
    frame: u32,
    call: u32,
    input: Input,
    typed: Vec<u8>,
    last_char: Vec<u8>,
    fast_forward: bool,
    fullscreen: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct State {
    frame: u32,
    room: i32,
    seed: i32,
    instances: u32,
    hash: u64,
    errors: u32,
}

#[derive(Clone, Serialize, Deserialize)]
struct Picture {
    frame: u32,
    /// How many times the screen had been drawn before within the frame.
    draw: u32,
    png: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
enum Entry {
    Start { format: u32, seed: i32, time: u128, letters: Option<String>, fullscreen: bool },
    Action(Action),
    State(State),
    Picture(Picture),
    End { frame: u32 },
}

enum Mode {
    Record { out: BufWriter<File> },
    Check { actions: VecDeque<Action>, states: VecDeque<State>, pictures: VecDeque<Picture>, last_frame: u32, found: Found },
}

#[derive(Default)]
struct Found {
    states: u32,
    pictures: u32,
    different_pictures: u32,
    first_different_picture: Option<u32>,
}

pub struct TestRun {
    dir: PathBuf,
    mode: Mode,
    seed: i32,
    time: u128,
    /// Letters for the game's text (they change the size of the text boxes). None = the game's own.
    pub letters: Option<String>,
    pub fullscreen: bool,
    frame: u32,
    call: u32,
    draw: u32,
    /// The check has its result already.
    finished: bool,
    /// The input before reading what the player did, to write down only the changes.
    before: Vec<u8>,
}

impl TestRun {
    /// Prepares a recording in `dir`. The game's folder must be the current one.
    pub fn record(dir: &Path, letters: Option<String>, fullscreen: bool) -> Result<Self, String> {
        let text = |e: std::io::Error| format!("no se pudo preparar {}: {}", dir.display(), e);
        if dir.join(RECORDING).exists() {
            return Err(format!("{} ya tiene una grabación", dir.display()))
        }
        let start = dir.join(START_DIR);
        for path in WRITABLE.iter().filter(|p| !START_EMPTY.contains(p)) {
            copy_all(Path::new(path), &start.join(path)).map_err(text)?;
        }
        let mut out = BufWriter::new(File::create(dir.join(RECORDING)).map_err(text)?);
        let (time, seed) = (datetime::now_as_nanos(), crate::gml::rand::Random::new().seed());
        let entry = Entry::Start { format: FORMAT, seed, time, letters: letters.clone(), fullscreen };
        bincode::serialize_into(&mut out, &entry).map_err(|e| e.to_string())?;
        Self::new(dir, Mode::Record { out }, seed, time, letters, fullscreen)
    }

    /// Reads the recording in `dir` to play it back.
    pub fn check(dir: &Path) -> Result<Self, String> {
        let _ = fs::remove_file(dir.join(RESULT));
        let _ = fs::remove_file(dir.join("antes.png"));
        let _ = fs::remove_file(dir.join("ahora.png"));
        let mut file = BufReader::new(File::open(dir.join(RECORDING)).map_err(|e| format!("no se pudo leer la grabación: {}", e))?);
        let Ok(Entry::Start { format: FORMAT, seed, time, letters, fullscreen }) = bincode::deserialize_from(&mut file) else {
            return Err("la grabación no se pudo leer o es de otra versión".into())
        };
        let (mut actions, mut states, mut pictures) = (VecDeque::new(), VecDeque::new(), VecDeque::new());
        let mut last_frame = 0;
        // a recording cut short (the game crashed) is good up to where it was written
        while let Ok(entry) = bincode::deserialize_from::<_, Entry>(&mut file) {
            match entry {
                Entry::Start { .. } => break,
                Entry::Action(a) => actions.push_back(a),
                Entry::State(s) => {
                    last_frame = s.frame;
                    states.push_back(s)
                },
                Entry::Picture(p) => pictures.push_back(p),
                Entry::End { frame } => last_frame = frame,
            }
        }
        if states.is_empty() {
            return Err("la grabación está vacía".into())
        }
        CHECKING.store(true, Ordering::Relaxed);
        Self::new(dir, Mode::Check { actions, states, pictures, last_frame, found: Found::default() }, seed, time, letters, fullscreen)
    }

    fn new(dir: &Path, mode: Mode, seed: i32, time: u128, letters: Option<String>, fullscreen: bool) -> Result<Self, String> {
        let text = |e: std::io::Error| format!("no se pudo preparar {}: {}", dir.display(), e);
        let dir = plain(&dir.canonicalize().map_err(text)?);
        let work = dir.join(WORK_DIR);
        if work.exists() {
            fs::remove_dir_all(&work).map_err(text)?;
        }
        copy_all(&dir.join(START_DIR), &work).map_err(text)?;
        for path in WRITABLE {
            let path = work.join(path);
            fs::create_dir_all(if path.extension().is_some() { path.parent().unwrap_or(&work) } else { &path }).map_err(text)?;
        }
        let _ = SANDBOX.set(work);
        Ok(Self { dir, mode, seed, time, letters, fullscreen, frame: 0, call: 0, draw: 0, finished: false, before: Vec::new() })
    }

    /// Writes the result of a check. `outcome` is `igual`, `imagen`, `distinto` or `error`.
    fn write_result(&mut self, outcome: &str, detail: &str) {
        let Mode::Check { last_frame, found, .. } = &self.mode else { return };
        if std::mem::replace(&mut self.finished, true) {
            return
        }
        let text = format!(
            "resultado={}\ndetalle={}\nsegundo={}\nduracion={}\nestados={}\nimagenes={}\nimagenes_distintas={}\nprimera_imagen={}\n",
            outcome,
            detail.replace(['\r', '\n'], " "),
            self.frame / 30,
            last_frame / 30,
            found.states,
            found.pictures,
            found.different_pictures,
            found.first_different_picture.map_or(String::new(), |f| (f / 30).to_string()),
        );
        println!("{}", text);
        if let Err(e) = fs::write(self.dir.join(RESULT), text) {
            eprintln!("Test run: could not write the result: {}", e);
        }
    }

    fn write_entry(&mut self, entry: &Entry) {
        if let Mode::Record { out } = &mut self.mode {
            if let Err(e) = bincode::serialize_into(out, entry) {
                eprintln!("Test run: could not write the recording: {}", e);
            }
        }
    }
}

impl Drop for TestRun {
    fn drop(&mut self) {
        let frame = self.frame;
        self.write_entry(&Entry::End { frame });
        if let Mode::Record { out } = &mut self.mode {
            let _ = out.flush();
        }
        let _ = fs::remove_dir_all(self.dir.join(WORK_DIR));
    }
}

fn different_share(a: &image::RgbImage, b: &image::RgbImage) -> f64 {
    if a.dimensions() != b.dimensions() {
        return 1.0
    }
    let differ = a.pixels().zip(b.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > PIXEL_TOLERANCE));
    differ.count() as f64 / f64::from(a.width() * a.height()).max(1.0)
}

impl Game {
    /// Same clock and random numbers as in the recording. Call before starting the game.
    pub fn testrun_start(&mut self, run: TestRun) {
        self.rand.set_seed(run.seed);
        self.clock = super::GameClock::SpoofedNanos(run.time);
        self.testrun = Some(run);
    }

    /// Call before reading the player's input.
    pub fn testrun_before_input(&mut self) {
        if let Some(run) = self.testrun.as_mut() {
            if let Mode::Record { .. } = run.mode {
                run.before = bincode::serialize(&(&self.input, &self.keyboard_string, &self.keyboard_lastchar, self.fast_forward, self.fullscreen))
                    .unwrap_or_default();
            }
        }
    }

    /// Call after reading the player's input: writes it down, or replaces it with the recorded one.
    pub fn testrun_after_input(&mut self) {
        let Some(mut run) = self.testrun.take() else { return };
        let (frame, call) = (run.frame, run.call);
        run.call += 1;
        // the player's keys only take the script to the place where it starts
        #[cfg(feature = "fotos")]
        if frame >= 60 && std::env::var_os("FOTOS_LIBRE").is_some() {
            // keys that the script itself presses
            self.input.flush_synthetic_keys();
            self.testrun = Some(run);
            return
        }
        let mut fullscreen = None;
        match &mut run.mode {
            Mode::Record { .. } => {
                let now = bincode::serialize(&(&self.input, &self.keyboard_string, &self.keyboard_lastchar, self.fast_forward, self.fullscreen))
                    .unwrap_or_default();
                if now != run.before {
                    run.write_entry(&Entry::Action(Action {
                        frame,
                        call,
                        input: self.input.clone(),
                        typed: self.keyboard_string.clone(),
                        last_char: self.keyboard_lastchar.clone(),
                        fast_forward: self.fast_forward,
                        fullscreen: self.fullscreen,
                    }));
                }
            },
            Mode::Check { actions, .. } => {
                let mut last = None;
                while actions.front().map_or(false, |a| (a.frame, a.call) <= (frame, call)) {
                    last = actions.pop_front();
                }
                if let Some(a) = last {
                    self.input = a.input;
                    self.keyboard_string = a.typed;
                    self.keyboard_lastchar = a.last_char;
                    self.fast_forward = a.fast_forward;
                    fullscreen = Some(a.fullscreen);
                }
            },
        }
        self.testrun = Some(run);
        if let Some(on) = fullscreen {
            self.set_fullscreen(on);
        }
    }

    /// The game's screen, before the live map and messages are drawn over it.
    fn testrun_picture(&mut self) -> Option<image::RgbImage> {
        let (w, h) = (self.unscaled_width, self.unscaled_height);
        if w == 0 || h == 0 {
            return None
        }
        self.renderer.flush_queue();
        let pixels = self.renderer.get_pixels(0, 0, w as _, h as _).into_vec();
        let rgb = pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let image = image::RgbImage::from_vec(w, h, rgb)?;
        if w <= PICTURE_WIDTH {
            return Some(image)
        }
        Some(image::imageops::resize(&image, PICTURE_WIDTH, (PICTURE_WIDTH * h / w).max(1), image::imageops::FilterType::Triangle))
    }

    /// Call once per frame when the game has drawn its screen.
    pub fn testrun_drawn(&mut self) {
        let Some(run) = self.testrun.as_mut() else { return };
        let (frame, draw) = (run.frame, run.draw);
        run.draw += 1;
        let wanted = if draw == 0 { frame % PICTURE_INTERVAL == 0 } else { draw % REDRAW_INTERVAL == 0 };
        if !wanted {
            return
        }
        let Some(image) = self.testrun_picture() else { return };
        let Some(run) = self.testrun.as_mut() else { return };
        match &mut run.mode {
            Mode::Record { .. } => {
                let mut png = std::io::Cursor::new(Vec::new());
                if image.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                    run.write_entry(&Entry::Picture(Picture { frame, draw, png: png.into_inner() }));
                }
            },
            Mode::Check { pictures, found, .. } => {
                while pictures.front().map_or(false, |p| (p.frame, p.draw) < (frame, draw)) {
                    pictures.pop_front();
                }
                if pictures.front().map_or(true, |p| (p.frame, p.draw) != (frame, draw)) {
                    return
                }
                let Some(expected) = pictures.pop_front() else { return };
                let Ok(before) = image::load_from_memory(&expected.png) else { return };
                found.pictures += 1;
                let share = different_share(&before.to_rgb8(), &image);
                if share > PICTURE_TOLERANCE {
                    println!("Test run: the picture of frame {} differs in {:.1}% of its pixels", frame, share * 100.0);
                    found.different_pictures += 1;
                    if found.first_different_picture.is_none() {
                        found.first_different_picture = Some(frame);
                        let _ = fs::write(run.dir.join("antes.png"), &expected.png);
                        let _ = image.save(run.dir.join("ahora.png"));
                    }
                }
            },
        }
    }

    fn testrun_state(&self, frame: u32) -> State {
        let mut hasher = DefaultHasher::new();
        let mut instances = 0;
        let mut iter = self.room.instance_list.iter_by_drawing();
        while let Some(handle) = iter.next(&self.room.instance_list) {
            let i = self.room.instance_list.get(handle);
            instances += 1;
            (i.object_index.get(), i.sprite_index.get(), i.visible.get()).hash(&mut hasher);
            for value in [i.x.get(), i.y.get(), i.image_index.get()] {
                value.into_inner().to_bits().hash(&mut hasher);
            }
        }
        State {
            frame,
            room: self.room.id,
            seed: self.rand.seed(),
            instances,
            hash: hasher.finish(),
            errors: GAME_ERRORS.load(Ordering::Relaxed),
        }
    }

    /// Call at the end of each frame. Returns true when the check is over.
    pub fn testrun_frame_end(&mut self) -> bool {
        let Some(mut run) = self.testrun.take() else { return false };
        let frame = run.frame;
        let state = (frame % STATE_INTERVAL == 0).then(|| self.testrun_state(frame));
        let mut over = false;
        let mut different = None;
        match (&mut run.mode, state) {
            (Mode::Record { .. }, Some(state)) => {
                run.write_entry(&Entry::State(state));
                if let Mode::Record { out } = &mut run.mode {
                    let _ = out.flush(); // so that a crash doesn't lose the recording
                }
            },
            (Mode::Record { .. }, None) => (),
            (Mode::Check { states, last_frame, found, pictures, .. }, state) => {
                over = frame >= *last_frame;
                if let (Some(now), Some(before)) = (state, states.front().filter(|s| s.frame == frame).cloned()) {
                    states.pop_front();
                    found.states += 1;
                    if now != before {
                        different = Some((self.testrun_difference(&before, &now), pictures.front().cloned()));
                    }
                }
            },
        }
        // a script that takes pictures goes its own way, and ends the game itself
        #[cfg(feature = "fotos")]
        if std::env::var_os("FOTOS_LIBRE").is_some() {
            (over, different) = (false, None);
        }
        if let Some((text, picture)) = different {
            if let (Some(image), Some(picture)) = (self.testrun_picture(), picture) {
                let _ = fs::write(run.dir.join("antes.png"), &picture.png);
                let _ = image.save(run.dir.join("ahora.png"));
            }
            run.write_result("distinto", &text);
            over = true;
        } else if over {
            let Mode::Check { found, .. } = &run.mode else { return false };
            match found.different_pictures {
                0 => run.write_result("igual", ""),
                n => {
                    let text = format!("{} imágenes de {} se ven distintas", n, found.pictures);
                    run.write_result("imagen", &text)
                },
            }
        }
        run.frame += 1;
        run.call = 0;
        run.draw = 0;
        self.testrun = Some(run);
        over
    }

    fn testrun_difference(&self, before: &State, now: &State) -> String {
        let room = |id: i32| {
            use super::GetAsset;
            self.assets.rooms.get_asset(id).map_or_else(|| id.to_string(), |r| r.name.to_string())
        };
        if now.room != before.room {
            format!("el juego está en {} y antes estaba en {}", room(now.room), room(before.room))
        } else if now.errors > before.errors {
            format!("hay {} errores nuevos en el código del juego, en {}", now.errors - before.errors, room(now.room))
        } else if now.instances != before.instances {
            format!("hay {} objetos en {} y antes había {}", now.instances, room(now.room), before.instances)
        } else if now.seed != before.seed {
            format!("el azar ya no sale igual, en {}", room(now.room))
        } else {
            format!("los objetos de {} no están igual", room(now.room))
        }
    }

    /// The game stopped before the end of the check, because of an error or because it closed itself.
    pub fn testrun_stopped(&mut self, error: Option<&str>) {
        let Some(run) = self.testrun.as_mut() else { return };
        match (error, &run.mode) {
            (Some(e), _) => run.write_result("error", e),
            // the recording also ends when the game closes itself
            (None, Mode::Check { last_frame, .. }) if run.frame + STATE_INTERVAL >= *last_frame => run.write_result("igual", ""),
            (None, _) => run.write_result("distinto", "el juego se cerró antes de tiempo"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_the_game_writes_are_moved() {
        for path in ["data/partidas/reloaded1.savc", "./Data/Partidas/x", "data/partidas", "LogBattle.txt", "data/text/config.ini"] {
            assert!(is_writable(&relative(path).unwrap()), "{path}");
        }
        for path in ["data/partidas2/x", "data/text/es/a.dll", "data/minimapas/1.png", "data"] {
            assert!(!is_writable(&relative(path).unwrap()), "{path}");
        }
        assert_eq!(relative("../x"), None);
        assert_eq!(relative("data/../data/partidas/a").unwrap(), "data/partidas/a");
    }

    #[test]
    fn small_changes_of_colour_are_not_differences() {
        let a = image::RgbImage::from_pixel(10, 10, image::Rgb([100, 100, 100]));
        let mut b = image::RgbImage::from_pixel(10, 10, image::Rgb([110, 100, 100]));
        assert_eq!(different_share(&a, &b), 0.0);
        b.put_pixel(0, 0, image::Rgb([200, 0, 0]));
        assert_eq!(different_share(&a, &b), 0.01);
    }
}
