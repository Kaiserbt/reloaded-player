//! Reloaded Player on Android: what the app (codigo/android) calls.
//!
//! `Motor.correr` runs the game in the thread that calls it, until it is closed. The rest arrive from the app's own
//! thread: the surface to draw on, the keys and touches (they go to ramen's queue) and the pauses.
//! The surface and the sound come from https://github.com/Klisee/pokemon-reloaded-android (GPL 2.0).

use crate::{game::audio::aaudio, render::opengl::egl};
use jni::{
    objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue},
    sys::{jboolean, jint, jstring},
    AttachGuard, JNIEnv, JavaVM,
};
use ramen::{
    input::Key,
    platform::android::{self, InputEvent},
};
use std::{
    cell::RefCell,
    ffi::c_void,
    io::{Read, Write},
    os::fd::FromRawFd,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

extern "C" {
    fn ANativeWindow_fromSurface(env: *mut jni::sys::JNIEnv, surface: jni::sys::jobject) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn __android_log_write(priority: i32, tag: *const libc::c_char, text: *const libc::c_char) -> i32;
}

/// The window being drawn on, kept alive until another one takes its place.
static WINDOW: Mutex<usize> = Mutex::new(0);

thread_local! {
    /// The surface being drawn on, for as long as the phone can't take it away.
    static SURFACE: RefCell<Option<std::sync::RwLockReadGuard<'static, ()>>> = const { RefCell::new(None) };
}

/// Lets the phone take the surface away or change it, and waits until there is one. False if the game has to end.
pub fn take_surface() -> bool {
    leave_surface();
    let surface = wait_for_surface();
    let taken = surface.is_some();
    SURFACE.set(surface);
    taken
}

pub fn leave_surface() {
    SURFACE.set(None);
}

fn wait_for_surface() -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    loop {
        if egl::context_lost() {
            eprintln!("[android] se perdieron los gráficos; se cierra el juego");
            return None
        }
        if !android::paused() {
            let guard = egl::frame_guard()?;
            unsafe { egl::bind_surface() };
            if egl::has_surface() {
                return Some(guard)
            }
        }
        if android::closing() {
            return None
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// What the engine prints goes to the phone's log and to a file that the player can send.
fn log_to(path: String) {
    let mut ends = [0; 2];
    unsafe {
        if libc::pipe(ends.as_mut_ptr()) != 0 {
            return
        }
        libc::dup2(ends[1], libc::STDOUT_FILENO);
        libc::dup2(ends[1], libc::STDERR_FILENO);
        libc::close(ends[1]);
    }
    std::thread::spawn(move || {
        const LIMIT: usize = 1 << 20;
        let mut pipe = unsafe { std::fs::File::from_raw_fd(ends[0]) };
        let mut file = std::fs::File::create(path).ok();
        let (mut chunk, mut line, mut written) = ([0; 4096], Vec::new(), 0);
        while let Ok(n @ 1..) = pipe.read(&mut chunk) {
            if let Some(file) = file.as_mut().filter(|_| written < LIMIT) {
                let _ = file.write_all(&chunk[..n]);
                written += n;
            }
            for &byte in &chunk[..n] {
                if byte == b'\n' {
                    line.push(0);
                    unsafe { __android_log_write(4, c"ReloadedPlayer".as_ptr(), line.as_ptr().cast()) };
                    line.clear();
                } else if byte != 0 {
                    line.push(byte);
                }
            }
        }
    });
}

/// The app's class that plays MIDI music. Only a thread that comes from the app can find it.
static MUSIC: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

/// The phone's MIDI player, for the thread that opens it.
pub struct Music(AttachGuard<'static>, &'static GlobalRef);

impl Music {
    pub fn open() -> Option<Self> {
        let (vm, class) = MUSIC.get()?;
        Some(Self(vm.attach_current_thread().ok()?, class))
    }

    fn call(&mut self, name: &str, signature: &str, args: &[JValue]) {
        let class: &JClass = self.1.as_obj().into();
        if let Err(e) = self.0.call_static_method(class, name, signature, args) {
            eprintln!("[android] música: {e}");
            let _ = self.0.exception_clear();
        }
    }

    pub fn play(&mut self, file: &[u8], looping: bool, volume: f32) {
        if let Ok(bytes) = self.0.byte_array_from_slice(file) {
            self.call("tocar", "([BZF)V", &[(&bytes).into(), looping.into(), volume.into()]);
            let _ = self.0.delete_local_ref(bytes); // this thread never goes back to Java, which would do it
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.call("volumen", "(F)V", &[volume.into()]);
    }

    pub fn stop(&mut self) {
        self.call("parar", "()V", &[]);
    }
}

/// `opciones`: the same ones as on a PC, with the game's file first. `registro`: file for the messages.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_correr<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    registro: JString<'a>,
    opciones: JObjectArray<'a>,
) -> jint {
    let mut args = vec!["gm8emulator".to_string()];
    for i in 0..env.get_array_length(&opciones).unwrap_or(0) {
        let option = env.get_object_array_element(&opciones, i).map(JString::from);
        if let Some(option) = option.ok().and_then(|o| env.get_string(&o).ok().map(String::from)) {
            args.push(option);
        }
    }
    if let Ok(path) = env.get_string(&registro).map(String::from) {
        // the game unpacks some files next to it when it starts
        if let Some(dir) = std::path::Path::new(&path).parent() {
            std::env::set_var("TMPDIR", dir);
        }
        log_to(path);
    }
    std::env::set_var("RUST_BACKTRACE", "1");
    let music = env.find_class("io/github/kaiserbt/reloadedplayer/Musica").and_then(|c| env.new_global_ref(c));
    match music.and_then(|c| Ok((env.get_java_vm()?, c))) {
        Ok(music) => drop(MUSIC.set(music)),
        Err(e) => {
            eprintln!("[android] música: {e}");
            let _ = env.exception_clear();
        },
    }

    // the first surface may still be upright while the phone turns
    let start = Instant::now();
    loop {
        let (w, h) = android::window_size();
        if w > h || (w > 0 && start.elapsed() > Duration::from_secs(3)) {
            break
        }
        if android::closing() {
            return 0
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let code = std::panic::catch_unwind(|| crate::run_game(args)).unwrap_or(101);
    leave_surface();
    eprintln!("[android] el juego terminó ({code})");
    std::thread::sleep(Duration::from_millis(100)); // the last messages are still on their way
    code
}

/// Makes `salida` out of `base` with one of the launcher's patches. Returns null, or what went wrong.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_parchar<'a>(
    mut env: JNIEnv<'a>,
    _: JClass<'a>,
    base: JString<'a>,
    parche: JString<'a>,
    salida: JString<'a>,
) -> jstring {
    let mut path = |p: &JString<'a>| env.get_string(p).map(String::from).unwrap_or_default();
    let (base, patch, out) = (path(&base), path(&parche), path(&salida));
    let read = |p: &str| std::fs::read(p).map_err(|e| e.to_string());
    let result = std::panic::catch_unwind(|| {
        let made = rp_parche::aplicar(&read(&base)?, &read(&patch)?)?;
        std::fs::write(&out, made).map_err(|e| e.to_string())
    });
    match result.unwrap_or_else(|_| Err("no se pudo aplicar el parche".into())) {
        Ok(()) => std::ptr::null_mut(),
        Err(e) => env.new_string(e).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
    }
}

/// `superficie`: null when the screen is taken away; then it doesn't return until nothing is being drawn.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_superficie<'a>(
    env: JNIEnv<'a>,
    _: JClass<'a>,
    superficie: JObject<'a>,
    ancho: jint,
    alto: jint,
) {
    if superficie.is_null() {
        unsafe { egl::detach_surface() };
        return
    }
    let window = unsafe { ANativeWindow_fromSurface(env.get_raw(), superficie.as_raw()) };
    if window.is_null() {
        return
    }
    android::set_native_window(window, ancho as u32, alto as u32);
    android::push_resize(ancho as u16, alto as u16);
    unsafe { egl::attach_surface(window) };
    let old = std::mem::replace(&mut *WINDOW.lock().unwrap(), window as usize);
    if old != 0 {
        unsafe { ANativeWindow_release(old as *mut c_void) };
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_pausa(_: JNIEnv, _: JClass, pausa: jboolean) {
    let paused = pausa != 0;
    android::set_paused(paused);
    aaudio::set_paused(paused);
    if paused {
        android::push_input(InputEvent::Focus(false));
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_cerrar(_: JNIEnv, _: JClass) {
    android::push_input(InputEvent::CloseRequest);
}

/// `codigo`: the same key codes as on Windows.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_tecla(_: JNIEnv, _: JClass, codigo: jint, baja: jboolean) {
    push_key(codigo, baja != 0, None);
}

/// The same with the letter it types (0 for none).
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_teclaLetra(
    _: JNIEnv,
    _: JClass,
    codigo: jint,
    baja: jboolean,
    letra: jint,
) {
    push_key(codigo, baja != 0, char::from_u32(letra as u32).filter(|c| *c >= ' '));
}

fn push_key(code: jint, down: bool, text: Option<char>) {
    let Some(key) = key(code) else { return };
    // deleting is also a letter, like on Windows
    let text = if code == 0x08 { Some('\u{8}') } else { text };
    android::push_input(if down { InputEvent::KeyDown { key, text } } else { InputEvent::KeyUp { key } });
}

/// Letters from the phone's keyboard.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_texto<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, texto: JString<'a>) {
    let Ok(text) = env.get_string(&texto).map(String::from) else { return };
    for c in text.chars() {
        let code = c.to_ascii_uppercase();
        // the key only says that something was typed: the letter itself goes apart
        let key = key(code as jint).filter(|_| code.is_ascii_alphanumeric()).unwrap_or(Key::Space);
        android::push_input(InputEvent::KeyDown { key, text: Some(c) });
        android::push_input(InputEvent::KeyUp { key });
    }
}

/// `que`: 0 moves, 1 presses and 2 lets go.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_toque(_: JNIEnv, _: JClass, que: jint, x: f32, y: f32) {
    let (x, y) = (x.max(0.0), y.max(0.0));
    android::push_input(match que {
        0 => InputEvent::PointerMoved { x, y },
        1 => InputEvent::PointerDown { x, y, button: 0 },
        _ => InputEvent::PointerUp { x, y, button: 0 },
    });
}

/// When the game last read the typed text, and what it was: the app shows the phone's keyboard while it keeps reading it.
static TYPING: Mutex<Option<(Instant, String)>> = Mutex::new(None);
/// When the game last asked for an arrow key the way it does to walk and to fight. Its menus ask in another way.
static WALKING: Mutex<Option<Instant>> = Mutex::new(None);
/// When the game last put a text to edit, or went on waiting for its next key.
static TEXT_SET: Mutex<Option<Instant>> = Mutex::new(None);
/// Text that the game copied, until the app takes it to the phone's clipboard.
static COPIED: Mutex<Option<String>> = Mutex::new(None);

pub fn typing(text: &[u8]) {
    // the game's text is Latin-1, as far as names go
    *TYPING.lock().unwrap() = Some((Instant::now(), text.iter().map(|b| char::from(*b)).collect()));
}

/// The game puts the text to edit back and then waits for a key without reading it: a wait that starts right after counts
/// as typing for as long as it lasts.
pub fn typing_starts() {
    *TEXT_SET.lock().unwrap() = Some(Instant::now());
}

/// Every time around in the game's own loops that wait for a key.
pub fn waiting(text: &[u8]) {
    let mut set = TEXT_SET.lock().unwrap();
    if set.map_or(false, |when| when.elapsed() < Duration::from_millis(200)) {
        *set = Some(Instant::now());
        typing(text);
    }
}

pub fn copy(text: String) {
    *COPIED.lock().unwrap() = Some(text);
}

/// What is being typed in the game, or null if nothing is.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_escribiendo(env: JNIEnv, _: JClass) -> jstring {
    let text = TYPING.lock().unwrap().clone().filter(|(when, _)| when.elapsed() < Duration::from_millis(400));
    to_java(&env, text.map(|t| t.1))
}

pub fn walking() {
    *WALKING.lock().unwrap() = Some(Instant::now());
}

/// Whether the game is taking arrows to move: only then two at once make sense.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_camina(_: JNIEnv, _: JClass) -> jboolean {
    WALKING.lock().unwrap().map_or(false, |when| when.elapsed() < Duration::from_millis(250)).into()
}

/// What the game has just copied, or null.
#[no_mangle]
pub extern "system" fn Java_io_github_kaiserbt_reloadedplayer_Motor_copiado(env: JNIEnv, _: JClass) -> jstring {
    to_java(&env, COPIED.lock().unwrap().take())
}

fn to_java(env: &JNIEnv, text: Option<String>) -> jstring {
    text.and_then(|t| env.new_string(t).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

fn key(code: jint) -> Option<Key> {
    const LETTERS: [Key; 26] = [
        Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J, Key::K, Key::L, Key::M,
        Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
    ];
    const NUMBERS: [Key; 10] = [
        Key::Alpha0, Key::Alpha1, Key::Alpha2, Key::Alpha3, Key::Alpha4, Key::Alpha5, Key::Alpha6, Key::Alpha7,
        Key::Alpha8, Key::Alpha9,
    ];
    const F: [Key; 12] = [
        Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
    ];
    Some(match code {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Return,
        0x10 => Key::LeftShift,
        0x11 => Key::LeftControl,
        0x12 => Key::LeftAlt,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::LeftArrow,
        0x26 => Key::UpArrow,
        0x27 => Key::RightArrow,
        0x28 => Key::DownArrow,
        0x2E => Key::Delete,
        0x30..=0x39 => NUMBERS[code as usize - 0x30],
        0x41..=0x5A => LETTERS[code as usize - 0x41],
        0x70..=0x7B => F[code as usize - 0x70],
        _ => return None,
    })
}
