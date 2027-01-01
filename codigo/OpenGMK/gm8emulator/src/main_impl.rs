//! Reads the options, loads the game and runs it until it is closed.

use crate::{
    game::{
        self,
        savestate::{self, SaveState},
        testrun::TestRun,
        Game, GameClock, PlayType, Replay,
    },
    gamepad, gml, rpmod,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const EXIT_SUCCESS: i32 = 0;
const EXIT_FAILURE: i32 = 1;

fn help(argv0: &str, opts: getopts::Options) {
    print!(
        "{}",
        opts.usage(&format!(
            "Usage: {} FILE [options]",
            match Path::new(argv0).file_name() {
                Some(file) => file.to_str().unwrap_or(argv0),
                None => argv0,
            }
        ))
    );
}

/// `args`: like the ones of a program, with its name first. Gives the exit code.
pub fn run_game(args: Vec<String>) -> i32 {
    let process = args[0].clone();

    let mut opts = getopts::Options::new();
    opts.optflag("h", "help", "prints this help message");
    opts.optflag("s", "strict", "enable various data integrity checks");
    opts.optflag("t", "singlethread", "parse gamedata synchronously");
    opts.optflag("v", "verbose", "enables verbose logging");
    opts.optflag("r", "realtime", "disables clock spoofing");
    opts.optflag("c", "capture", "captures a recording");
    opts.optflag("F", "fullscreen", "starts in borderless fullscreen (F11 switches)");
    opts.optflag("", "no-livemap", "starts with the live map overlay hidden (F9 switches)");
    opts.optopt("", "livemap-size", "width of the live map, as a part of the screen (0.1 to 0.9)", "SIZE");
    opts.optopt("", "gamepad", "12 key codes for A,B,X,Y,LB,RB,LT,RT,Back,Start,L3,R3", "KEYS");
    opts.optopt("", "letters", "letters for the game's text: tahoma, tahoma-plain, verdana, arial, segoe, trebuchet or pixel", "NAME");
    opts.optflag("", "original-font", "draws the text with the game's own letters");
    opts.optflag("", "modern-menus", "draws some menus with a new look");
    opts.optflag("", "smooth", "shows an extra picture between every two frames");
    opts.optflag("", "sharp", "draws the picture at the size of the window instead of stretching it");
    opts.optmulti("", "mod", "applies a Reloaded Player mod package (.rpmod) to the game's scripts", "FILE");
    opts.optopt("", "online", "connects to this multiplayer server", "HOST:PORT");
    opts.optopt("", "online-name", "name of the player in the multiplayer", "NAME");
    opts.optopt("", "online-account", "file with the player's multiplayer account", "FILE");
    opts.optopt("", "record", "plays normally and records a test run in this folder", "DIR");
    opts.optopt("", "check", "plays back the test run in this folder and compares the result", "DIR");
    opts.optopt("", "state-dir", "folder for quick save states (F5 saves, F8 loads)", "DIR");
    opts.optflagopt("l", "no-framelimit-until", "disables the frame-limiter until specified frame", "FRAME");
    opts.optopt("n", "project-name", "name of TAS project to create or load", "NAME");
    opts.optopt("f", "replay-file", "path to savestate file to replay", "FILE");
    opts.optopt("o", "output-file", "output savestate name in replay mode", "FILE.bin");
    opts.optmulti("a", "game-arg", "argument to pass to the game", "ARG");
    opts.optflagopt("p", "start-save", "Either loads the savestate specified after this parameter or starts at the first frame. If a .gmtas is specified by -f this will start the replay from this savestate instead", "savestate");

    let matches = match opts.parse(&args[1..]) {
        Ok(matches) => matches,
        Err(fail) => {
            use getopts::Fail::*;
            match fail {
                ArgumentMissing(arg) => eprintln!("missing argument {}", arg),
                UnrecognizedOption(opt) => eprintln!("unrecognized option {}", opt),
                OptionMissing(opt) => eprintln!("missing option {}", opt),
                OptionDuplicated(opt) => eprintln!("duplicated option {}", opt),
                UnexpectedArgument(arg) => eprintln!("unexpected argument {}", arg),
            }
            return EXIT_FAILURE;
        },
    };

    if args.len() < 2 || matches.opt_present("h") {
        help(&process, opts);
        return EXIT_SUCCESS;
    }

    let strict = matches.opt_present("s");
    let multithread = !matches.opt_present("t");
    let spoof_time = !matches.opt_present("r");
    let capture_recording = matches.opt_present("c");
    let start_fullscreen = matches.opt_present("F");
    let frame_limit_at = matches
        .opt_str("l")
        .map(|frame| match frame.parse::<usize>() {
            Ok(f) => f,
            Err(e) => {
                panic!("{}", e);
            },
        })
        .unwrap_or(0);
    let frame_limiter = !matches.opt_present("l");
    let verbose = matches.opt_present("v");
    let output_bin = matches.opt_str("o").map(PathBuf::from);
    let pause = matches.opt_present("p");
    let start_save_path = matches.opt_str("p").map(PathBuf::from);
    let project_path = matches.opt_str("n").map(|name| {
        let mut p = env::current_dir().expect("std::env::current_dir() failed");
        p.push("projects");
        p.push(name);
        p
    });

    if let Some(bin) = &output_bin {
        if bin.extension().and_then(|x| x.to_str()) != Some("bin") {
            eprintln!("invalid output file for -o: must be a .bin file");
            return EXIT_FAILURE;
        }
    }

    let temp_dir = project_path.as_ref().map(|proj_path| {
        // attempt to find temp dir in project path
        std::fs::read_dir(proj_path)
            .ok()
            .and_then(|iter| {
                iter.filter_map(|x| x.ok())
                    .find(|p| {
                        p.metadata().ok().filter(|p| p.is_dir()).is_some()
                            && p.file_name().to_str().filter(|s| s.starts_with("gm_ttt_")).is_some()
                    })
                    .map(|entry| entry.path())
            })
            // if we can't find one, make one
            .unwrap_or_else(|| {
                let mut random_int = [0u8; 4];
                getrandom::getrandom(&mut random_int).expect("Couldn't generate a random number");
                let path = [proj_path.clone(), format!("gm_ttt_{}", u32::from_le_bytes(random_int) % 100000).into()]
                    .iter()
                    .collect();
                if let Err(e) = std::fs::create_dir_all(&path) {
                    println!("Could not create temp folder: {}", e);
                    println!("If this game uses the temp folder, it will most likely crash.");
                }
                path
            })
    });
    let can_clear_temp_dir = temp_dir.is_none();
    let replay = match matches
        .opt_str("f")
        .map(|filename| {
            let filepath = PathBuf::from(&filename);
            match filepath.extension().and_then(|x| x.to_str()) {
                Some("bin") => match SaveState::from_file(&filepath, &mut savestate::Buffer::new()) {
                    Ok(state) => Ok(state.into_replay()),
                    Err(e) => Err(format!("couldn't load {:?}: {:?}", filepath, e)),
                },

                Some("gmtas") => match Replay::from_file(&filepath) {
                    Ok(replay) => Ok(replay),
                    Err(e) => Err(format!("couldn't load {:?}: {:?}", filepath, e)),
                },

                _ => Err("unknown filetype for -f, expected '.bin' or '.gmtas'".into()),
            }
        })
        .transpose()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{}", e);
            return EXIT_FAILURE;
        },
    };

    let input = {
        if matches.free.len() == 1 {
            &matches.free[0]
        } else if matches.free.len() > 1 {
            eprintln!("unexpected second input {}", matches.free[1]);
            return EXIT_FAILURE;
        } else {
            eprintln!("no input file");
            return EXIT_FAILURE;
        }
    };

    let mut game_args = matches.opt_strs("game-arg");
    game_args.insert(0, input.to_string());
    let game_args = game_args;

    let file_path = Path::new(&input);

    let mut file = match fs::read(file_path) {
        Ok(data) => data,
        Err(err) => {
            eprintln!("failed to open '{}': {}", input, err);
            return EXIT_FAILURE;
        },
    };

    if verbose {
        println!("loading '{}'...", input);
    }

    let mut game_mark = game::relink::fingerprint(0, &file);

    #[rustfmt::skip]
    let assets = gm8exe::reader::from_exe(
        &mut file,                              // mut exe: AsRef<[u8]>
        if verbose {                            // logger: Option<Fn(&str)>
            Some(|s: &str| println!("{}", s))
        } else {
            None
        },
        strict,                                 // strict: bool
        multithread,                            // multithread: bool
    );
    let mut assets = match assets {
        Ok(assets) => assets,
        Err(err) => {
            eprintln!("failed to load '{}' - {}", input, err);
            return EXIT_FAILURE;
        },
    };

    // Reloaded Player: mods (Dinamax, Tera...) que se aplican a los scripts antes de compilarlos
    for path in matches.opt_strs("mod") {
        let mut apply = |data: Vec<u8>| {
            game_mark = game::relink::fingerprint(game_mark, &data);
            rpmod::apply(&mut assets.scripts, &data)
        };
        match fs::read(&path).map_err(|e| e.to_string()).and_then(&mut apply) {
            Ok(n) => println!("[mods] {}: {} scripts cambiados o nuevos", path, n),
            Err(e) => eprintln!("[mods] {} no se aplicó: {}", path, e),
        }
    }

    let absolute_path = match file_path.canonicalize() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to resolve game path: {}", e);
            return EXIT_FAILURE;
        },
    };

    // Reloaded Player: Pokemon Reloaded is a Spanish game made on Windows-1252
    let encoding = encoding_rs::WINDOWS_1252;

    let play_type = if project_path.is_some() {
        PlayType::Record
    } else if replay.is_some() {
        PlayType::Replay
    } else {
        PlayType::Normal
    };

    // Reloaded Player: test runs. The files the game writes go to a copy inside the test's folder.
    let test_dir = |name: &str| matches.opt_str(name).and_then(|dir| PathBuf::from(dir).canonicalize().ok());
    let test_options = ["record", "check"].iter().any(|o| matches.opt_present(o));
    let test_run = if test_options {
        let (record, check) = (test_dir("record"), test_dir("check"));
        if let Some(dir) = absolute_path.parent() {
            let _ = env::set_current_dir(dir);
        }
        let letters = (!matches.opt_present("original-font"))
            .then(|| matches.opt_str("letters").unwrap_or_else(|| "tahoma".into()));
        let run = match (record, check) {
            (Some(dir), None) => TestRun::record(&dir, letters, start_fullscreen),
            (None, Some(dir)) => TestRun::check(&dir),
            _ => Err("la carpeta de la prueba no existe".into()),
        };
        match run {
            Ok(run) => Some(run),
            Err(e) => {
                eprintln!("Test run: {}", e);
                return EXIT_FAILURE;
            },
        }
    } else {
        None
    };

    let mut components = match Game::launch(
        assets,
        absolute_path,
        game_args,
        temp_dir,
        encoding,
        frame_limiter,
        frame_limit_at,
        capture_recording,
        play_type,
    ) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Failed to launch game: {}", e);
            return EXIT_FAILURE;
        },
    };

    if play_type == PlayType::Normal {
        if let Some(dir) = file_path.canonicalize().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            let mut map = game::livemap::LiveMap::new(&dir);
            map.enabled = !matches.opt_present("no-livemap");
            map.size = matches.opt_str("livemap-size").and_then(|s| s.parse().ok());
            components.smooth = matches.opt_present("smooth");
            components.modern_menus = matches.opt_present("modern-menus");
            components.renderer.set_sharp(matches.opt_present("sharp"));
            // the live map runs code of its own in the game, so test runs go without it
            components.livemap = test_run.is_none().then_some(map);
        }
        let name = match &test_run {
            Some(run) => run.letters.clone(),
            None if matches.opt_present("original-font") => None,
            None => Some(matches.opt_str("letters").unwrap_or_else(|| "tahoma".into())),
        };
        let new_letters = name.as_deref();
        components.letra = Some(game::letra::Letra::new(&mut components.assets.fonts, new_letters));
        let mut map = gamepad::DEFAULT_MAP;
        if let Some(keys) = matches.opt_str("gamepad") {
            for (slot, key) in map.iter_mut().zip(keys.split(',')) {
                *slot = key.trim().parse().unwrap_or(*slot);
            }
        }
        components.gamepad = Some(gamepad::Gamepad::new(map));
        // quick save states: the folder given by the app, or one next to the emulator
        components.state_dir = matches.opt_str("state-dir").map(PathBuf::from).or_else(|| {
            let exe_dir = env::current_exe().ok()?.parent()?.to_path_buf();
            let name = file_path.file_stem()?.to_string_lossy().into_owned();
            Some(exe_dir.join("ReloadedPlayer_datos").join("estados").join(name))
        });
        if test_run.is_some() {
            components.state_dir = None; // going back in time can't be played back
        } else {
            components.game_mark = game_mark;
            components.original = Some(game::relink::Original::of(&components.assets));
            let account = matches.opt_str("online-account").map(PathBuf::from).or_else(|| {
                Some(env::current_exe().ok()?.parent()?.join("ReloadedPlayer_datos").join("online").join("cuenta.bin"))
            });
            // every player of a match needs the same game with the same mods
            let version = format!("{game_mark:x}");
            components.online_setup = game::online::Setup { account: account.clone(), version: version.clone() };
            if let Some(address) = matches.opt_str("online") {
                let name = matches.opt_str("online-name").unwrap_or_default();
                match account.ok_or_else(|| "sin carpeta para la cuenta".to_string()).and_then(|account| {
                    game::online::Online::connect(address, name, version, &account).map_err(|e| e.to_string())
                }) {
                    Ok(online) => components.online = Some(online),
                    Err(e) => components.show_toast(format!("Multijugador: {e}")),
                }
            }
        }
    }

    if test_run.as_ref().map_or(start_fullscreen, |run| run.fullscreen) {
        components.fullscreen_locked = true;
        components.set_fullscreen(true);
        #[cfg(target_os = "android")]
        {
            components.window_inner_size = ramen::platform::android::window_size();
        }
    }

    let time_now = GameClock::SpoofedNanos(gml::datetime::now_as_nanos());

    if let Err(err) = if let Some(path) = project_path {
        components.clock = time_now;
        components.record(path, pause, start_save_path.as_ref());
        Ok(())
    } else {
        // cache temp_dir and included files because the other functions take ownership
        let temp_dir: Option<PathBuf> = if can_clear_temp_dir {
            Some(components.decode_str(components.temp_directory.as_ref()).into_owned().into())
        } else {
            None
        };
        let files_to_delete = components
            .included_files
            .iter()
            .filter(|i| i.remove_at_end)
            .map(|i| PathBuf::from(components.decode_str(i.name.as_ref()).into_owned()))
            .collect::<Vec<_>>();
        let result = if let Some(replay) = replay {
            components.replay(replay, output_bin, start_save_path.as_ref())
        } else {
            components.clock = if spoof_time { time_now } else { GameClock::StartupEpoch(std::time::Instant::now()) };
            let result = match test_run {
                Some(run) => {
                    components.testrun_start(run);
                    components.show_toast("Grabando una prueba. Tus partidas no van a cambiar. Cierra el juego para terminar");
                    let result = components.run();
                    components.testrun_stopped(result.as_ref().err().map(|e| e.to_string()).as_deref());
                    result
                },
                None => components.run(),
            };
            components.online_close();
            result
        };
        for file in files_to_delete.into_iter() {
            std::fs::remove_file(file).ok();
        }
        if let Some(temp_dir) = temp_dir {
            std::fs::remove_dir_all(temp_dir).ok();
        }
        result
    } {
        println!("Runtime error: {}", err);
        EXIT_FAILURE
    } else {
        EXIT_SUCCESS
    }
}
