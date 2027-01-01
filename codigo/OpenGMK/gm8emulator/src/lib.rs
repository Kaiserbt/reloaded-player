//! The emulator. The Windows program (main.rs) and the Android app (android_main.rs) both start it with [`run_game`].

mod action;
#[cfg(target_os = "android")]
mod android_main;
mod asset;
mod game;
mod gamepad;
mod gml;
mod handleman;
mod imgui_key_utils;
mod imgui_utils;
mod input;
mod instance;
mod instancelist;
mod main_impl;
mod math;
mod render;
mod rpmod;
mod tile;
mod types;
mod util;

pub use main_impl::run_game;
