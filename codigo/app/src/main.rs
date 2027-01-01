#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actualizar;
mod actualizar_ui;
mod config;
mod datos;
mod datos_ui;
mod diferencias;
mod modpack;
mod mods;
mod novedades;
mod parches;
mod pokedex;
mod pruebas;
mod publicar;
mod reglas;
mod saves;
mod sprites;

use config::{Config, Game};
use eframe::egui;
use saves::{Backup, Slot};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Library,
    Saves,
    Mods,
    Data,
    Tests,
    Export,
    Options,
}

const TABS: [(Tab, &str); 7] = [
    (Tab::Library, "Biblioteca"),
    (Tab::Saves, "Partidas"),
    (Tab::Mods, "Mods"),
    (Tab::Data, "Datos"),
    (Tab::Tests, "Pruebas"),
    (Tab::Export, "Exportar"),
    (Tab::Options, "Opciones"),
];

impl Tab {
    /// ¿Sale en el modo jugador? Las demás son solo del modo autor (ver config::author_mode).
    fn for_players(self) -> bool {
        matches!(self, Tab::Library | Tab::Saves | Tab::Options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pestanas_del_modo_jugador() {
        let shown: Vec<&str> = TABS.iter().filter(|t| t.0.for_players()).map(|t| t.1).collect();
        assert_eq!(shown, ["Biblioteca", "Partidas", "Opciones"]);
    }
}

/// Lo que se puede sacar en la pestaña Exportar.
#[derive(PartialEq, Clone, Copy)]
enum Export {
    Sprites,
    Pokedex,
}

/// Versión de Reloaded Player, abajo a la derecha (súbela en cada entrega).
const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// Versión del mod que va dentro, como se le muestra al jugador.
fn mod_version() -> String {
    format!("v{}.{}", modpack::MOD_VERSION.0, modpack::MOD_VERSION.1)
}

/// Para qué se abre el emulador.
#[derive(Clone)]
enum Run {
    Play,
    /// Grabar una prueba nueva en esta carpeta.
    Record(PathBuf),
    /// Repetir una prueba y comparar el resultado.
    Check(pruebas::Test),
}

/// Acción pendiente de confirmar por el usuario.
enum Confirm {
    RemoveGame(usize),
    Restore { backup: Backup, slot: Option<u32> },
    DeleteState(saves::StateFile),
    DeleteTest(pruebas::Test),
    /// Poner el mod completo sobre un exe que no se reconoce.
    ReplaceMod(PathBuf),
}

struct App {
    config: Config,
    /// Muestra también Mods, Datos, Pruebas, Exportar y la elección de emulador.
    author: bool,
    tab: Tab,
    selected: Option<usize>,
    status: String,
    error: bool,
    running: Option<(String, Child)>,
    /// Para qué se abrió el juego que está en `running`.
    run: Run,
    // pestaña Datos
    editor: datos_ui::Editor,
    // pestaña Pruebas
    tests: Vec<pruebas::Test>,
    test_name: String,
    /// Pruebas que faltan por comprobar.
    test_queue: Vec<pruebas::Test>,
    /// Imágenes "antes" y "ahora" de la prueba que se está viendo.
    test_pictures: Option<(String, [egui::TextureHandle; 2])>,
    confirm: Option<Confirm>,
    // caché de la pestaña Partidas
    slots: Vec<Slot>,
    backups: Vec<Backup>,
    backup_sel: Option<usize>,
    backup_slots: Vec<Slot>,
    renaming: Option<(usize, String)>,
    states: Vec<saves::StateFile>,
    /// Final del registro del emulador cuando el juego se cerró con un error.
    crash_log: Option<String>,
    /// Instalación del mod en marcha: carpeta del juego y aviso de fin.
    installing: Option<(PathBuf, Receiver<Result<(usize, Option<String>), String>>)>,
    /// Carpetas donde no se pudo actualizar el exe: se juega con el que tienen.
    patch_failed: Vec<PathBuf>,
    /// Abrir el juego de esta carpeta cuando termine de actualizarse.
    play_after: Option<PathBuf>,
    /// Exportación en marcha: qué, avance y aviso de fin.
    exporting: Option<(Export, Arc<sprites::Progress>, Receiver<Result<sprites::Summary, String>>)>,
    /// Búsqueda, aviso e instalación de actualizaciones.
    update: actualizar_ui::Updater,
    /// Carpetas con un mod más viejo que el de la app, para ponérselo en cuanto no se esté jugando.
    upgrades: Vec<PathBuf>,
    /// Falta mirar si hay exe viejos del mod que apartar.
    tidy: bool,
    /// Cuándo volver a mirar si el juego sigue abierto.
    next_look: Option<std::time::Instant>,
    /// La ventana de novedades está abierta.
    news: bool,
}

impl App {
    fn new() -> Self {
        let mut config = Config::load();
        let author = config::author_mode();
        if !author {
            // en modo jugador no se puede elegir otro emulador: siempre el integrado
            config.options.emulator = Default::default();
        }
        let selected = if config.games.is_empty() { None } else { Some(0) };
        let news = config.has_news(APP_VERSION);
        if !news {
            // recién instalado: no hay nada que contar hasta la próxima versión
            config.news_seen = APP_VERSION.into();
        }
        let mut app = Self {
            config,
            author,
            tab: Tab::Library,
            selected,
            status: String::new(),
            error: false,
            running: None,
            run: Run::Play,
            editor: datos_ui::Editor::default(),
            tests: Vec::new(),
            test_name: String::new(),
            test_queue: Vec::new(),
            test_pictures: None,
            confirm: None,
            slots: Vec::new(),
            backups: Vec::new(),
            backup_sel: None,
            backup_slots: Vec::new(),
            renaming: None,
            states: Vec::new(),
            crash_log: None,
            installing: None,
            patch_failed: Vec::new(),
            play_after: None,
            exporting: None,
            update: actualizar_ui::Updater::new(),
            upgrades: Vec::new(),
            tidy: false,
            next_look: None,
            news,
        };
        reglas::fetch_codes();
        app.refresh_saves();
        app.queue_upgrades();
        app
    }

    fn info(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.error = false;
    }

    fn fail(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.error = true;
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.fail(format!("No se pudo guardar la biblioteca: {}", e));
        }
    }

    fn game(&self) -> Option<&Game> {
        self.selected.and_then(|i| self.config.games.get(i))
    }

    fn refresh_saves(&mut self) {
        match self.game().cloned() {
            Some(g) => {
                self.slots = saves::list_slots(&g.saves_dir());
                self.backups = saves::list_backups(&g);
                self.states = saves::list_states(&g);
                self.tests = pruebas::list(&g);
            },
            None => {
                self.slots.clear();
                self.backups.clear();
                self.states.clear();
                self.tests.clear();
            },
        }
        self.backup_sel = None;
        self.backup_slots.clear();
    }

    fn import(&mut self) {
        let Some(exe) = rfd::FileDialog::new()
            .set_title("Elige el .exe de Pokémon Reloaded")
            .add_filter("Juego GameMaker 8", &["exe"])
            .pick_file()
        else {
            return
        };
        if exe.file_name().map(|n| n.eq_ignore_ascii_case("gm8emulator.exe")).unwrap_or(false) {
            return self.fail("Ese es el emulador, no el juego.")
        }
        match config::validate_import(&exe) {
            Ok(name) => {
                let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
                if self.has_mod(&dir) {
                    let new = self.add_game(name.clone(), exe);
                    self.queue_upgrades();
                    return self.info(if new { format!("Importado: {}.", name) } else { "Ese juego ya estaba en la biblioteca.".into() })
                }
                if modpack::same_version(&dir) {
                    return self.start_install(dir)
                }
                self.add_game(name.clone(), exe);
                self.info(format!("Importado: {}. No parece la versión 1.9.3.2, así que no se instaló el mod.", name));
            },
            Err(e) => self.fail(e),
        }
    }

    /// ¿El juego usa, o le falta el mod por culpa de, un "Pokemon Reloaded Mod.exe" que no se reconoce?
    fn has_unknown_mod(&self, game: &Game) -> bool {
        let dir = game.dir();
        let uses = game.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(modpack::MOD_FILE));
        (uses || !self.has_mod(&dir))
            && modpack::installed(&dir, self.update.mod_hash(&dir).as_deref()) == modpack::Installed::Foreign
            && modpack::same_version(&dir)
    }

    /// Añade el juego (si no estaba) y lo selecciona. Devuelve si es nuevo.
    fn add_game(&mut self, name: String, exe: PathBuf) -> bool {
        let found = self.config.games.iter().position(|g| g.exe == exe);
        if found.is_none() {
            self.config.games.push(Game { name, exe, id: None });
            self.save_config();
        }
        self.selected = found.or(Some(self.config.games.len() - 1));
        self.refresh_saves();
        found.is_none()
    }

    /// Instala en segundo plano los archivos del mod que falten en la carpeta del juego.
    fn start_install(&mut self, dir: PathBuf) {
        self.spawn_install(dir, false)
    }

    /// Con `force`, también reemplaza (con copia) un exe del mod que no se reconoce: solo tras confirmarlo.
    fn spawn_install(&mut self, dir: PathBuf, force: bool) {
        if self.installing.is_some() {
            return self.fail("Ya se está instalando el mod. Espera a que termine.")
        }
        let (tx, rx) = channel();
        let target = dir.clone();
        let updated = self.update.mod_hash(&dir);
        std::thread::spawn(move || {
            let backup = actualizar::backup_of(&actualizar::backup_root(), 0, &target);
            let _ = tx.send(if force {
                modpack::install_over_foreign(&target, updated.as_deref(), &backup).map(|n| (n, None))
            } else {
                parches::install(&target, updated.as_deref(), &backup)
            });
        });
        self.installing = Some((dir, rx));
        self.info(format!("Instalando el mod {}…", mod_version()));
    }

    fn poll_install(&mut self) {
        let Some((dir, rx)) = &self.installing else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("La instalación se cortó.".into()),
        };
        let dir = dir.clone();
        self.installing = None;
        let play = self.play_after.take().as_ref() == Some(&dir);
        match result {
            Ok((n, notice)) => {
                self.note_own_content(&dir);
                self.use_mod(&dir);
                let exe = modpack::mod_exe(&dir);
                if !self.config.games.iter().any(|g| modpack::same_path(&g.exe, &exe)) {
                    self.add_game(modpack::MOD_NAME.into(), exe);
                }
                self.tidy = !self.author;
                self.info(format!("Mod {} listo: {} archivos nuevos. Tus partidas y tus archivos siguen igual.", mod_version(), n));
                self.offer_update();
                if play && self.game().is_some_and(|g| g.dir() == dir) {
                    self.play();
                }
                if let Some(notice) = notice {
                    self.fail(notice);
                }
            },
            Err(e) if parches::pendiente(&dir).is_some() && !actualizar::is_running(&modpack::mod_exe(&dir)) => {
                self.patch_failed.push(dir);
                self.fail(format!("{e} Pulsa Jugar para usar el que tienes."));
            },
            Err(e) if e == modpack::GAME_OPEN => self.fail(e),
            Err(e) => self.fail(format!("{} Puedes volver a intentarlo: sigue donde se quedó.", e)),
        }
    }

    /// Pregunta dónde y saca en segundo plano las imágenes o los datos del juego a una carpeta nueva.
    fn start_export(&mut self, what: Export) {
        if self.exporting.is_some() {
            return self.fail("Ya hay una exportación en marcha. Espera a que termine.")
        }
        let Some(game) = self.game().cloned() else { return };
        let title = match what {
            Export::Sprites => "¿Dónde guardo los sprites? Se crea una carpeta nueva ahí",
            Export::Pokedex => "¿Dónde guardo los datos de la Pokédex? Se crea una carpeta nueva ahí",
        };
        let Some(dest) = rfd::FileDialog::new().set_title(title).pick_folder() else { return };
        let progress = Arc::new(sprites::Progress::default());
        let (tx, rx) = channel();
        let shared = progress.clone();
        std::thread::spawn(move || {
            let run = match what {
                Export::Sprites => sprites::export,
                Export::Pokedex => pokedex::export,
            };
            let _ = tx.send(run(&game.exe, &game.name, &dest, &shared));
        });
        self.exporting = Some((what, progress, rx));
        self.info("");
    }

    fn poll_export(&mut self) {
        let Some((what, _, rx)) = &self.exporting else { return };
        let what = *what;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("La exportación se cortó.".into()),
        };
        self.exporting = None;
        match result {
            Ok(s) => {
                let _ = Command::new("explorer").arg(&s.dir).spawn();
                let done = match what {
                    Export::Sprites => format!("Sprites exportados: {} archivos.", s.files),
                    Export::Pokedex => format!("Datos exportados: {} Pokémon.", s.files),
                };
                if s.failed == 0 {
                    self.info(done);
                } else {
                    self.info(format!("{done} {} no se pudieron sacar (ver errores.txt).", s.failed));
                }
            },
            Err(e) => self.fail(e),
        }
    }

    fn play(&mut self) {
        self.launch(Run::Play)
    }

    /// Abre el emulador con las opciones elegidas.
    fn launch(&mut self, run: Run) {
        if self.running.is_some() {
            return self.fail("Ya hay un juego abierto.")
        }
        let Some(game) = self.game().cloned() else { return };
        // un exe del mod anterior se actualiza con su parche antes de jugar
        if matches!(run, Run::Play) && game.exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(modpack::MOD_FILE)) {
            let dir = game.dir();
            if self.installing.as_ref().is_some_and(|i| i.0 == dir) {
                return self.fail("Se está actualizando el mod. Espera a que termine.")
            }
            if !self.patch_failed.contains(&dir) && parches::pendiente(&dir).is_some() {
                if self.installing.is_none() {
                    self.play_after = Some(dir.clone());
                }
                return self.start_install(dir)
            }
        }
        let emu = if self.config.uses_embedded_emulator() {
            match config::extract_emulator() {
                Ok(p) => p,
                Err(e) => return self.fail(e),
            }
        } else {
            self.config.emulator_path()
        };
        if !emu.is_file() {
            return self.fail(format!(
                "No encuentro el emulador en {}. Revísalo en Opciones.",
                emu.display()
            ))
        }
        if !game.exe.is_file() {
            return self.fail(format!("El juego ya no está en {}.", game.exe.display()))
        }
        if matches!(run, Run::Play) && self.config.options.backup_before_play {
            match saves::create_backup(&game, "auto") {
                Ok(_) => saves::prune_auto_backups(&game, self.config.options.max_auto_backups),
                Err(e) => return self.fail(format!("No se pudo hacer la copia antes de jugar: {}", e)),
            }
        }
        if matches!(run, Run::Play) {
            // si no se puede apartar, se avisa y se juega igual: no debe impedir abrir el juego
            if let Err(e) = reglas::set_aside_old_rules(&game.dir()) {
                eprintln!("Aviso: no se pudo apartar reglas_nueva.txt: {e}");
            }
        }
        reglas::write_for_game(&game.dir());
        // el mod lo lee al empezar una partida nueva
        let marks = if self.config.options.npc_marks { "marcas=1" } else { "marcas=0" };
        if game.dir().join("data").is_dir() {
            if let Err(e) = std::fs::write(game.dir().join("data").join("mod_ayudas.txt"), marks) {
                return self.fail(format!("No se pudo guardar las ayudas visuales: {e}"))
            }
        }
        let options = self.config.options.look();
        let mut cmd = Command::new(&emu);
        match &run {
            Run::Play => {},
            Run::Record(dir) => _ = cmd.arg("--record").arg(dir),
            Run::Check(test) => _ = cmd.arg("--check").arg(&test.dir),
        }
        // siempre en pantalla completa (Alt+Enter cambia durante el juego), salvo las comprobaciones: no hay que jugar
        if !matches!(run, Run::Check(_)) {
            cmd.arg("--fullscreen");
        }
        if !options.livemap {
            cmd.arg("--no-livemap");
        }
        if options.smooth {
            cmd.arg("--smooth");
        }
        if options.sharp {
            cmd.arg("--sharp");
        }
        if options.modern_menus {
            cmd.arg("--modern-menus");
        }
        match options.font.as_str() {
            "original" => _ = cmd.arg("--original-font"),
            "tahoma" | "" => {},
            font => _ = cmd.arg("--letters").arg(font),
        }
        let pad: Vec<String> = self.config.options.gamepad.iter().map(|k| k.to_string()).collect();
        cmd.arg("--gamepad").arg(pad.join(","));
        cmd.arg("--state-dir").arg(saves::states_dir(&game));
        cmd.arg("--online-account").arg(config::data_dir().join("online").join("cuenta.bin"));
        // los mods del Online y los datos cambiados son del modo autor: el jugador juega con el mod tal cual
        if self.author && mods::any_enabled(&game.dir()) {
            match mods::package_path() {
                Ok(p) => _ = cmd.arg("--mod").arg(p),
                Err(e) => return self.fail(format!("No se pudieron preparar los mods: {}", e)),
            }
        }
        // los datos cambiados en la pestaña Datos van después de los mods
        let data = if self.author {
            self.editor.save(&game).and_then(|()| datos::package_path(&game))
        } else {
            Ok(None)
        };
        let warnings = match data {
            Ok(None) => Vec::new(),
            Ok(Some((path, warnings))) => {
                cmd.arg("--mod").arg(path);
                warnings
            },
            Err(e) => return self.fail(format!("No se pudieron preparar tus datos cambiados: {}", e)),
        };
        cmd.arg(&game.exe).current_dir(game.dir());
        // El emulador es una app de consola: ocultar la consola y guardar su salida en un registro.
        let _ = std::fs::create_dir_all(config::data_dir());
        if let Ok(log) = std::fs::File::create(config::data_dir().join("emulador.log")) {
            if let Ok(log2) = log.try_clone() {
                cmd.stdout(log).stderr(log2);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(child) => {
                self.info(match &run {
                    Run::Play => format!("Jugando a {}.", game.name),
                    Run::Record(_) => "Grabando la prueba. Cierra el juego para terminar.".into(),
                    Run::Check(test) => format!("Comprobando \"{}\"… No cierres la ventana del juego.", test.name),
                });
                if !warnings.is_empty() {
                    self.fail(format!("Hay {} datos cambiados que no encajan con el juego. Míralos en la pestaña Datos.", warnings.len()));
                }
                self.run = run;
                self.running = Some((game.name.clone(), child));
                self.refresh_saves();
            },
            Err(e) => self.fail(format!("No se pudo abrir el emulador: {}", e)),
        }
    }

    fn poll_running(&mut self) {
        if let Some((name, child)) = &mut self.running {
            if let Ok(Some(status)) = child.try_wait() {
                let msg = if status.success() {
                    format!("{} se cerró.", name)
                } else {
                    format!("{} se cerró con un error ({}).", name, status)
                };
                let ok = status.success();
                let run = std::mem::replace(&mut self.run, Run::Play);
                if let Run::Check(test) = run {
                    self.running = None;
                    return self.check_finished(test)
                }
                if !ok {
                    self.crash_log = Some(log_tail(40));
                }
                self.running = None;
                self.refresh_saves();
                match run {
                    Run::Record(dir) if ok => self.info(format!(
                        "Prueba \"{}\" guardada. Tus partidas no cambiaron.",
                        dir.file_name().unwrap_or_default().to_string_lossy()
                    )),
                    _ if ok => self.info(msg),
                    _ => self.fail(msg),
                }
            }
        }
    }

    /// Empieza a comprobar la siguiente prueba de la cola.
    fn check_next(&mut self) {
        if !self.test_queue.is_empty() {
            let test = self.test_queue.remove(0);
            self.launch(Run::Check(test));
            if self.running.is_none() {
                self.test_queue.clear();
            }
        }
    }

    fn check_finished(&mut self, test: pruebas::Test) {
        pruebas::ensure_report(&test);
        self.refresh_saves();
        if !self.test_queue.is_empty() {
            return self.check_next()
        }
        let failed = self.tests.iter().filter(|t| t.report.as_ref().is_some_and(|r| r.outcome != pruebas::Outcome::Same)).count();
        if failed == 0 {
            self.info("Comprobación terminada: todo sale igual que antes.")
        } else {
            self.fail(format!("Comprobación terminada: {failed} pruebas no salen igual que antes."))
        }
    }

    // ---------- pestañas ----------

    fn ui_library(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("➕ Importar juego…").clicked() {
                self.import();
            }
            ui.label(format!("Elige el .exe de Reloaded 1.9.3.2: se le añade solo el mod {} con sus archivos.", mod_version()));
        });
        self.version_picker(ui);
        ui.separator();
        if self.config.games.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.heading("La biblioteca está vacía");
                ui.label("Importa tu copia de Pokémon Reloaded para empezar.");
            });
            return
        }
        let mut action: Option<(usize, &'static str)> = None;
        // versión del mod de cada juego y si le falta el de la app
        let mods: Vec<_> = self
            .config
            .games
            .iter()
            .map(|g| (self.mod_version(g), !self.has_mod(&g.dir()), self.has_unknown_mod(g)))
            .collect();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, (game, (version, missing, unknown))) in self.config.games.iter().zip(&mods).enumerate() {
                let selected = self.selected == Some(i);
                egui::Frame::group(ui.style())
                    .fill(if selected { ui.visuals().selection.bg_fill.gamma_multiply(0.35) } else { egui::Color32::TRANSPARENT })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                if let Some((ri, text)) = &mut self.renaming {
                                    if *ri == i {
                                        let r = ui.text_edit_singleline(text);
                                        if r.lost_focus() {
                                            action = Some((i, "rename_done"));
                                        }
                                    } else {
                                        ui.strong(&game.name);
                                    }
                                } else if ui.add(egui::Label::new(egui::RichText::new(&game.name).strong()).sense(egui::Sense::click())).clicked() {
                                    action = Some((i, "select"));
                                }
                                let exists = game.exe.is_file();
                                ui.label(egui::RichText::new(game.dir().display().to_string()).small().weak());
                                if let Some(version) = version {
                                    ui.label(egui::RichText::new(format!("Mod v{version}")).small().weak());
                                }
                                if !exists {
                                    ui.colored_label(egui::Color32::LIGHT_RED, "No se encuentra el exe en esa ruta.");
                                } else if *unknown {
                                    ui.colored_label(egui::Color32::YELLOW, format!("\"{}\" no es un mod conocido: está alterado o es tuyo. No se ha tocado.", modpack::MOD_FILE));
                                    let can = self.installing.is_none() && self.running.is_none();
                                    if ui
                                        .add_enabled(can, egui::Button::new(format!("Poner la {} completa", mod_version().trim_start_matches('v'))).small())
                                        .on_hover_text("Pide confirmación y antes guarda una copia del exe actual. No cambia tus partidas.")
                                        .clicked()
                                    {
                                        action = Some((i, "replace_mod"));
                                    }
                                } else if *missing {
                                    ui.horizontal(|ui| {
                                        ui.colored_label(egui::Color32::YELLOW, format!("Falta el mod {}.", mod_version()));
                                        let can = self.installing.is_none() && self.running.is_none();
                                        if ui
                                            .add_enabled(can, egui::Button::new(format!("Instalar mod {}", mod_version())).small())
                                            .on_hover_text("Pone lo que falta y reemplaza el mod anterior. No cambia tus partidas. Es para la versión 1.9.3.2.")
                                            .clicked()
                                        {
                                            action = Some((i, "install"));
                                        }
                                    });
                                }
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Quitar").on_hover_text("Lo quita de la biblioteca. No borra nada del juego.").clicked() {
                                    action = Some((i, "remove"));
                                }
                                if ui.button("Renombrar").clicked() {
                                    action = Some((i, "rename"));
                                }
                                if ui.button("Partidas").clicked() {
                                    action = Some((i, "saves"));
                                }
                                let can_play = self.running.is_none() && self.installing.is_none();
                                if ui.add_enabled(can_play, egui::Button::new("▶ Jugar")).clicked() {
                                    action = Some((i, "play"));
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        });
        if let Some((i, what)) = action {
            if self.selected != Some(i) {
                self.selected = Some(i);
                self.refresh_saves();
            }
            match what {
                "play" => self.play(),
                "saves" => self.tab = Tab::Saves,
                "install" => {
                    let dir = self.config.games[i].dir();
                    if modpack::same_version(&dir) {
                        self.start_install(dir)
                    } else {
                        self.fail(format!("Ese juego no parece la versión 1.9.3.2: el mod {} no le sirve.", mod_version()))
                    }
                },
                "replace_mod" => self.confirm = Some(Confirm::ReplaceMod(self.config.games[i].dir())),
                "remove" => self.confirm = Some(Confirm::RemoveGame(i)),
                "rename" => self.renaming = Some((i, self.config.games[i].name.clone())),
                "rename_done" => {
                    if let Some((ri, text)) = self.renaming.take() {
                        let text = text.trim().to_string();
                        if !text.is_empty() {
                            self.config.games[ri].name = text;
                            self.save_config();
                        }
                    }
                },
                _ => {},
            }
        }
    }

    fn ui_saves(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game().cloned() else {
            ui.label("Primero importa un juego en la Biblioteca.");
            return
        };
        ui.horizontal(|ui| {
            ui.heading(&game.name);
            if ui.button("🔄 Actualizar").clicked() {
                self.refresh_saves();
            }
        });
        ui.label(egui::RichText::new(game.saves_dir().display().to_string()).small().weak());
        ui.separator();

        ui.strong("Partidas del juego");
        if self.slots.is_empty() {
            ui.label("No hay partidas guardadas todavía.");
        } else {
            egui::Grid::new("slots").striped(true).num_columns(6).show(ui, |ui| {
                for h in ["Slot", "Nombre", "Lugar", "Vistos", "Capturados", "Guardada"] {
                    ui.strong(h);
                }
                ui.end_row();
                for s in &self.slots {
                    ui.label(if s.is_auto() { format!("{} (auto)", s.number) } else { s.number.to_string() });
                    ui.label(&s.name);
                    ui.label(&s.location);
                    ui.label(&s.seen);
                    ui.label(&s.caught);
                    ui.label(&s.modified).on_hover_text(format!("Fecha guardada en la partida: {}", s.date));
                    ui.end_row();
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("💾 Hacer copia de seguridad ahora").clicked() {
                match saves::create_backup(&game, "manual") {
                    Ok(_) => {
                        self.refresh_saves();
                        self.info("Copia de seguridad hecha.");
                    },
                    Err(e) => self.fail(e),
                }
            }
            if ui.button("📂 Abrir carpeta de copias").clicked() {
                let dir = saves::backups_dir(&game);
                let _ = std::fs::create_dir_all(&dir);
                let _ = Command::new("explorer").arg(&dir).spawn();
            }
        });
        ui.separator();

        ui.strong("Estados rápidos");
        ui.label(
            egui::RichText::new(
                "Durante el juego, Ctrl+S guarda el momento exacto y Ctrl+L vuelve a él. Hay 5 más: Ctrl+1 a Ctrl+5 guardan y Alt+1 a Alt+5 cargan. Van aparte de las partidas del juego: no las cambian. Siguen sirviendo después de actualizar el mod.",
            )
            .small()
            .weak(),
        );
        if self.states.is_empty() {
            ui.label("Aún no hay estados guardados.");
        } else {
            let playing = self.running.is_some();
            let mut use_it: Option<saves::StateFile> = None;
            egui::Grid::new("states").striped(true).num_columns(6).show(ui, |ui| {
                for st in &mut self.states {
                    if let Some(picture) = st.picture.take() {
                        let name = st.path.to_string_lossy();
                        st.texture = Some(ui.ctx().load_texture(name, picture, egui::TextureOptions::LINEAR));
                    }
                    match &st.texture {
                        Some(t) => ui.add(egui::Image::new(t).max_height(72.0)).on_hover_ui(|ui| {
                            ui.image(t);
                        }),
                        None => ui.label(""),
                    };
                    ui.vertical(|ui| {
                        ui.set_width(280.0);
                        ui.label(&st.what);
                        let version = st.version.as_ref().map(|v| format!("mod v{v}"));
                        let battle = st.battle.then(|| "en un combate".to_string());
                        let old = st.old.then(|| "de una versión anterior: para cargarlo, pulsa «Usar con Ctrl+L»".to_string());
                        let notes: Vec<String> = [version, battle, old].into_iter().flatten().collect();
                        if !notes.is_empty() {
                            ui.label(egui::RichText::new(notes.join(" · ")).small().weak());
                        }
                    });
                    ui.label(&st.modified);
                    ui.label(format!("{:.0} MB", st.size_mb));
                    if !st.old && st.path.ends_with("estado.sav") {
                        ui.label("");
                    } else if ui
                        .add_enabled(!playing, egui::Button::new("Usar con Ctrl+L"))
                        .on_hover_text("Lo pone como el estado que carga Ctrl+L. El actual no se pierde: pasa a ser el anterior.")
                        .clicked()
                    {
                        use_it = Some(st.clone());
                    }
                    if ui.add_enabled(!playing, egui::Button::new("Borrar")).clicked() {
                        self.confirm = Some(Confirm::DeleteState(st.clone()));
                    }
                    ui.end_row();
                }
            });
            if let Some(st) = use_it {
                match saves::use_state(&game, &st) {
                    Ok(()) => {
                        self.refresh_saves();
                        self.info("Listo: Ctrl+L cargará ese estado la próxima vez que juegues.");
                    },
                    Err(e) => self.fail(e),
                }
            }
        }
        if ui.button("📂 Abrir carpeta de estados").clicked() {
            let dir = saves::states_dir(&game);
            let _ = std::fs::create_dir_all(&dir);
            let _ = Command::new("explorer").arg(&dir).spawn();
        }
        ui.separator();

        ui.strong("Copias de seguridad");
        if self.backups.is_empty() {
            ui.label("Aún no hay copias.");
            return
        }
        let playing = self.running.is_some();
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical().id_salt("backups").max_height(260.0).show(&mut cols[0], |ui| {
                for (i, b) in self.backups.iter().enumerate() {
                    if ui.selectable_label(self.backup_sel == Some(i), &b.label).clicked() {
                        self.backup_sel = Some(i);
                        self.backup_slots = saves::slots_in_backup(b);
                    }
                }
            });
            let ui = &mut cols[1];
            match self.backup_sel.and_then(|i| self.backups.get(i)).cloned() {
                None => {
                    ui.label("Elige una copia para ver qué partidas tiene.");
                },
                Some(b) => {
                    if playing {
                        ui.colored_label(egui::Color32::YELLOW, "Cierra el juego antes de restaurar.");
                    }
                    for s in self.backup_slots.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("Slot {}: {} · {} · {}", s.number, s.name, s.location, s.modified));
                            if ui.add_enabled(!playing, egui::Button::new("Restaurar")).clicked() {
                                self.confirm = Some(Confirm::Restore { backup: b.clone(), slot: Some(s.number) });
                            }
                        });
                    }
                    ui.add_space(6.0);
                    if ui.add_enabled(!playing, egui::Button::new("Restaurar todas las partidas de esta copia")).clicked() {
                        self.confirm = Some(Confirm::Restore { backup: b.clone(), slot: None });
                    }
                },
            }
        });
    }

    fn ui_mods(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game().cloned() else {
            ui.label("Primero añade el juego en la Biblioteca.");
            return;
        };
        let dir = game.dir();
        ui.strong("Mods de Pokémon Reloaded Online");
        ui.label(
            egui::RichText::new("Solo funcionan jugando desde Reloaded Player (el exe del juego no se toca). Usan los mismos archivos que el Online (data\\mods), así que las partidas son compatibles en los dos sentidos. Se aplican al abrir el juego.")
                .small()
                .weak(),
        );
        ui.add_space(6.0);
        for m in &mods::MODS {
            let mut on = mods::enabled(&dir, m.id);
            if ui.checkbox(&mut on, egui::RichText::new(m.name).strong()).changed() {
                match mods::set(&dir, m.id, on) {
                    Ok(()) => self.info(format!("{} {}.", m.name, if on { "activado" } else { "desactivado" })),
                    Err(e) => self.fail(format!("No se pudo cambiar {}: {}", m.name, e)),
                }
            }
            ui.indent(m.id, |ui| ui.label(egui::RichText::new(m.desc).small().weak()));
            ui.add_space(4.0);
        }
        ui.separator();
        if ui.button("Importar mod del Online (.zip o .mod)…").clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("Mod", &["zip", "mod"]).pick_file() {
                match mods::import(&dir, &p) {
                    Ok(list) => self.info(format!("Activado: {}.", list.join(", "))),
                    Err(e) => self.fail(e),
                }
            }
        }
        if self.running.is_some() {
            ui.label(egui::RichText::new("Los cambios se notan la próxima vez que abras el juego.").small().weak());
        }
    }

    fn ui_tests(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game().cloned() else {
            ui.label("Primero importa un juego en la Biblioteca.");
            return
        };
        ui.heading(&game.name);
        ui.label(
            "Graba un rato de juego y después haz que se repita solo: avisa si algo ya no sale igual que cuando lo grabaste. Sirve para saber si una versión nueva del mod o del launcher rompió algo.",
        );
        ui.label(
            egui::RichText::new("Se juega con una copia de tus partidas: lo que hagas al grabar no se guarda en ellas. Mientras grabas no hay mapa en vivo ni estados rápidos. Graba sin conexión: el juego en línea no se puede repetir.")
                .small()
                .weak(),
        );
        ui.add_space(6.0);
        let free = self.running.is_none() && self.installing.is_none() && game.exe.is_file();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.test_name).hint_text("Nombre, por ejemplo: Combate salvaje").desired_width(260.0));
            if ui.add_enabled(free, egui::Button::new("⏺ Grabar prueba")).clicked() {
                match pruebas::create(&game, &self.test_name) {
                    Ok(dir) => {
                        self.test_name.clear();
                        self.launch(Run::Record(dir));
                    },
                    Err(e) => self.fail(e),
                }
            }
            if ui.add_enabled(free && !self.tests.is_empty(), egui::Button::new("▶ Comprobar todas")).clicked() {
                self.test_queue = self.tests.clone();
                self.check_next();
            }
            if !self.test_queue.is_empty() && ui.button(format!("Parar (faltan {})", self.test_queue.len())).clicked() {
                self.test_queue.clear();
            }
        });
        ui.separator();
        if self.tests.is_empty() {
            ui.label("Todavía no hay pruebas.");
        }
        let mut action: Option<(usize, &'static str)> = None;
        for (i, test) in self.tests.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(&test.name);
                match &test.report {
                    None => _ = ui.weak("sin comprobar"),
                    Some(r) => {
                        let (colour, text) = match r.outcome {
                            pruebas::Outcome::Same => (egui::Color32::LIGHT_GREEN, "✔ Sale igual".to_string()),
                            pruebas::Outcome::Picture => (egui::Color32::YELLOW, format!("Se ve distinto en el segundo {}: {}", r.second, r.detail)),
                            pruebas::Outcome::Different => (egui::Color32::LIGHT_RED, format!("Cambia en el segundo {}: {}", r.second, r.detail)),
                            pruebas::Outcome::Error => (egui::Color32::LIGHT_RED, format!("Falló en el segundo {}: {}", r.second, r.detail)),
                        };
                        ui.colored_label(colour, text);
                    },
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(free, egui::Button::new("Comprobar").small()).clicked() {
                    action = Some((i, "check"));
                }
                if test.pictures().is_some() && ui.small_button("Ver antes y ahora").clicked() {
                    action = Some((i, "pictures"));
                }
                if ui.add_enabled(free, egui::Button::new("Borrar").small()).clicked() {
                    action = Some((i, "delete"));
                }
            });
            ui.add_space(6.0);
        }
        let Some((i, what)) = action else { return };
        let test = self.tests[i].clone();
        match what {
            "check" => self.launch(Run::Check(test)),
            "delete" => self.confirm = Some(Confirm::DeleteTest(test)),
            _ => {
                let Some(files) = test.pictures() else { return };
                match files.map(|f| pruebas::load_picture(&f)) {
                    [Ok(before), Ok(now)] => {
                        let load = |name: &str, image| ui.ctx().load_texture(name, image, egui::TextureOptions::NEAREST);
                        self.test_pictures = Some((test.name, [load("antes", before), load("ahora", now)]));
                    },
                    [Err(e), _] | [_, Err(e)] => self.fail(e),
                }
            },
        }
    }

    fn ui_data(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game().cloned() else {
            ui.label("Primero importa un juego en la Biblioteca.");
            return
        };
        if let Some(e) = self.editor.ui(ui, &game, self.running.is_none()) {
            self.fail(e);
        }
    }

    fn ui_test_pictures(&mut self, ctx: &egui::Context) {
        let Some((name, pictures)) = &self.test_pictures else { return };
        let mut open = true;
        egui::Window::new(name.as_str()).id(egui::Id::new("test_pictures")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (title, picture) in ["Antes", "Ahora"].iter().zip(pictures) {
                    ui.vertical(|ui| {
                        ui.strong(*title);
                        ui.add(egui::Image::new(picture).fit_to_exact_size(picture.size_vec2()));
                    });
                }
            });
        });
        if !open {
            self.test_pictures = None;
        }
    }

    fn ui_export(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game().cloned() else {
            ui.label("Primero importa un juego en la Biblioteca.");
            return
        };
        ui.heading(&game.name);
        ui.label(egui::RichText::new("Cada exportación crea una carpeta nueva. No cambia nada del juego.").small().weak());
        let exists = game.exe.is_file();
        if !exists {
            ui.colored_label(egui::Color32::LIGHT_RED, "No se encuentra el exe en esa ruta.");
        }
        let can = exists && self.exporting.is_none();
        let options = [
            (Export::Sprites, "Sprites", "🖼 Exportar sprites", "Todas las imágenes del juego en PNG, ordenadas en carpetas."),
            (
                Export::Pokedex,
                "Datos de la Pokédex",
                "📄 Exportar datos",
                "Un .txt por cada Pokémon del juego, con sus formas, megas y tus Fakemon. Es el formato de pikachu.txt: se puede importar en el Generador de Fakemon.",
            ),
        ];
        for (what, title, button, desc) in options {
            ui.separator();
            ui.strong(title);
            ui.label(desc);
            if ui.add_enabled(can, egui::Button::new(button)).clicked() {
                self.start_export(what);
            }
            ui.add_space(4.0);
        }
    }

    /// Desplegable para jugar con el aspecto original del juego o con el renovado.
    fn version_picker(&mut self, ui: &mut egui::Ui) {
        let name = |classic: bool| if classic { "Legacy (clásico)" } else { "Renovada" };
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Versión del juego:");
            let classic = &mut self.config.options.classic;
            egui::ComboBox::from_id_salt("version").width(160.0).selected_text(name(*classic)).show_ui(ui, |ui| {
                for value in [false, true] {
                    changed |= ui.selectable_value(classic, value, name(value)).changed();
                }
            });
            let about = if *classic { "Con la letra, los menús y los combates originales." } else { "Con la letra, los menús y los combates nuevos." };
            ui.label(egui::RichText::new(format!("{about} Se nota al volver a abrir el juego.")).small().weak());
        });
        if changed {
            self.save_config();
        }
    }

    fn ui_options(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        self.version_picker(ui);
        ui.separator();
        if self.author {
            ui.strong("Emulador");
            ui.horizontal(|ui| {
                if self.config.uses_embedded_emulator() {
                    ui.label("El que va dentro de Reloaded Player (recomendado)");
                } else {
                    let path = self.config.emulator_path();
                    ui.label(path.display().to_string());
                    if !path.is_file() {
                        ui.colored_label(egui::Color32::LIGHT_RED, "(no existe)");
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Elegir gm8emulator.exe…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Emulador", &["exe"]).pick_file() {
                        self.config.options.emulator = p;
                        changed = true;
                    }
                }
                if ui.button("Usar el integrado").clicked() {
                    self.config.options.emulator = Default::default();
                    changed = true;
                }
            });
            ui.separator();
        }
        ui.strong("Ayudas visuales");
        changed |= ui
            .checkbox(&mut self.config.options.npc_marks, "Marcas ! en los NPC (solo para partidas nuevas)")
            .on_hover_text("Azul: parte de una misión. Amarillo: te da un objeto. Las partidas ya empezadas conservan lo que tenían.")
            .changed();
        ui.separator();
        // en Legacy no se usan: salen solo con la versión renovada
        if !self.config.options.classic {
            ui.strong("Pantalla");
            changed |= ui
                .checkbox(&mut self.config.options.modern_menus, "Menús nuevos (equipo, mochila y buscadores)")
                .changed();
            changed |= ui
                .checkbox(&mut self.config.options.livemap, "Mostrar el mapa en vivo arriba a la derecha (Ctrl+M cambia durante el juego)")
                .changed();
            ui.label(
                egui::RichText::new("El mapa usa la carpeta livemap_mapas del juego y se oculta cuando pasas por debajo. Clic derecho en el mapa: teletransporte. Muestra personas, entrenadores, objetos, objetos ocultos, marcas y células.")
                    .small()
                    .weak(),
            );
            ui.horizontal(|ui| {
                ui.label("Letra del juego:");
                let font = &mut self.config.options.font;
                let shown = config::FONTS.iter().find(|f| f.0 == *font).map_or("", |f| f.1);
                egui::ComboBox::from_id_salt("letra").width(220.0).selected_text(shown).show_ui(ui, |ui| {
                    for (id, name) in config::FONTS {
                        changed |= ui.selectable_value(font, id.to_string(), name).changed();
                    }
                });
                ui.label(egui::RichText::new("El cambio se ve al volver a abrir el juego.").small().weak());
            });
            changed |= ui
                .checkbox(&mut self.config.options.sharp, "Imagen nítida (experimental)")
                .on_hover_text("Dibuja el juego al tamaño de la ventana en vez de estirarlo: el texto y los giros se ven definidos. Los dibujos del juego no cambian. Con la letra original o la de píxeles, el texto sigue igual. Si algo se ve raro, desactívalo.")
                .changed();
            changed |= ui
                .checkbox(&mut self.config.options.smooth, "Movimiento suave a 60 fps (experimental)")
                .on_hover_text("El juego va a la misma velocidad: solo se dibuja una imagen intermedia entre cada dos. Si algo se ve raro, desactívalo.")
                .changed();
            ui.separator();
        }
        ui.horizontal(|ui| {
            ui.strong("Mando (compatible con Xbox)");
            if ui.button("Restablecer").clicked() {
                self.config.options.gamepad = config::PAD_DEFAULT;
                changed = true;
            }
        });
        ui.label(egui::RichText::new("La cruceta y la palanca izquierda mueven. Cada botón pulsa esta tecla:").small().weak());
        egui::Grid::new("pad").num_columns(8).show(ui, |ui| {
            for (i, name) in config::PAD_BUTTONS.iter().enumerate() {
                ui.label(*name);
                let key = &mut self.config.options.gamepad[i];
                egui::ComboBox::from_id_salt(("pad", i)).width(70.0).selected_text(config::key_name(*key)).show_ui(ui, |ui| {
                    for k in config::pad_keys() {
                        changed |= ui.selectable_value(key, k, config::key_name(k)).changed();
                    }
                });
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
        ui.separator();
        ui.strong("Durante el juego");
        ui.label("Ctrl+S guarda un estado rápido · Ctrl+L vuelve a él · Ctrl+M muestra u oculta el mapa · Alt+Enter pantalla completa");
        ui.label(egui::RichText::new("Avance rápido: mantén Tab durante el juego (x4). También se puede poner en un botón del mando.").small().weak());
        ui.separator();
        ui.strong("Copias de seguridad");
        changed |= ui
            .checkbox(&mut self.config.options.backup_before_play, "Copiar las partidas antes de cada sesión de juego")
            .changed();
        ui.horizontal(|ui| {
            ui.label("Copias automáticas que se guardan por juego:");
            changed |= ui.add(egui::DragValue::new(&mut self.config.options.max_auto_backups).range(0..=200)).changed();
            ui.label("(0 = todas)");
        });
        ui.label(
            egui::RichText::new("Las copias manuales y las de \"antes de restaurar\" no se borran nunca solas.")
                .small()
                .weak(),
        );
        ui.separator();
        self.update_options(ui);
        ui.separator();
        ui.label(egui::RichText::new(format!("Datos de la app: {}", config::data_dir().display())).small().weak());
        if changed {
            self.save_config();
        }
    }

    fn ui_crash(&mut self, ctx: &egui::Context) {
        let Some(log) = &self.crash_log else { return };
        let mut close = false;
        egui::Window::new("El juego se cerró con un error")
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label("Tus partidas no se tocaron, y antes de jugar se hizo una copia de seguridad (pestaña Partidas).");
                ui.label("Esto es lo último que anotó el emulador:");
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(log.as_str()).monospace().small()).wrap());
                });
                ui.horizontal(|ui| {
                    if ui.button("Abrir el registro completo").clicked() {
                        let _ = Command::new("notepad").arg(config::data_dir().join("emulador.log")).spawn();
                    }
                    if ui.button("Cerrar").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.crash_log = None;
        }
    }

    fn ui_news(&mut self, ctx: &egui::Context) {
        // espera a que no haya otra ventana delante
        if !self.news || self.confirm.is_some() || self.crash_log.is_some() || self.update.is_open() {
            return
        }
        let mut close = false;
        let versions = novedades::all();
        egui::Window::new("Novedades")
            .id(egui::Id::new("novedades"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    ui.set_width(520.0);
                    for (i, v) in versions.iter().enumerate() {
                        let title = egui::RichText::new(v.title()).strong();
                        egui::CollapsingHeader::new(title).id_salt(i).default_open(i == 0).show(ui, |ui| news_version(ui, v));
                    }
                });
                ui.add_space(8.0);
                close = ui.button("Entendido").clicked();
            });
        if close {
            self.news = false;
            if self.config.news_seen != APP_VERSION {
                self.config.news_seen = APP_VERSION.into();
                self.save_config();
            }
        }
    }

    fn ui_confirm(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let (title, text) = match confirm {
            Confirm::RemoveGame(i) => (
                "Quitar de la biblioteca",
                format!(
                    "¿Quitar \"{}\" de la biblioteca?\nNo se borra ningún archivo del juego ni de tus partidas.",
                    self.config.games.get(*i).map(|g| g.name.as_str()).unwrap_or("")
                ),
            ),
            Confirm::ReplaceMod(dir) => (
                "Reemplazar el mod",
                format!(
                    "¿Poner el mod {} completo en {}?\nReemplaza el \"{}\" actual, que antes se copia en ReloadedPlayer_datos\\copias_contenido. Tus partidas no se tocan.",
                    mod_version(),
                    dir.display(),
                    modpack::MOD_FILE
                ),
            ),
            Confirm::DeleteState(st) => (
                "Borrar estado",
                format!("¿Borrar \"{}\" del {}?\nNo se puede recuperar. Tus partidas no se tocan.", st.what, st.modified),
            ),
            Confirm::DeleteTest(test) => ("Borrar prueba", format!("¿Borrar la prueba \"{}\"?\nNo se puede recuperar. Tus partidas no se tocan.", test.name)),
            Confirm::Restore { backup, slot } => (
                "Restaurar copia",
                match slot {
                    Some(n) => format!(
                        "¿Restaurar el slot {} desde la copia del {}?\nLa partida actual de ese slot se reemplaza. Antes se guarda una copia \"antes de restaurar\".",
                        n, backup.label
                    ),
                    None => format!(
                        "¿Restaurar todas las partidas desde la copia del {}?\nSe reemplazan las partidas actuales. Antes se guarda una copia \"antes de restaurar\".",
                        backup.label
                    ),
                },
            ),
        };
        let mut answer = None;
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(
            ctx,
            |ui| {
                ui.label(text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Sí").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancelar").clicked() {
                        answer = Some(false);
                    }
                });
            },
        );
        match answer {
            Some(true) => match self.confirm.take() {
                Some(Confirm::RemoveGame(i)) => {
                    if i < self.config.games.len() {
                        let g = self.config.games.remove(i);
                        self.selected = if self.config.games.is_empty() { None } else { Some(0) };
                        self.save_config();
                        self.refresh_saves();
                        self.info(format!("{} se quitó de la biblioteca.", g.name));
                    }
                },
                Some(Confirm::ReplaceMod(dir)) => self.spawn_install(dir, true),
                Some(Confirm::DeleteState(st)) => match saves::delete_state(&st) {
                    Ok(()) => {
                        self.refresh_saves();
                        self.info("Estado borrado.");
                    },
                    Err(e) => self.fail(e),
                },
                Some(Confirm::DeleteTest(test)) => match pruebas::delete(&test) {
                    Ok(()) => {
                        self.refresh_saves();
                        self.info("Prueba borrada.");
                    },
                    Err(e) => self.fail(e),
                },
                Some(Confirm::Restore { backup, slot }) => {
                    if let Some(game) = self.game().cloned() {
                        match saves::restore_backup(&game, &backup, slot) {
                            Ok(n) => {
                                self.refresh_saves();
                                self.info(format!("Restaurado ({} archivos).", n));
                            },
                            Err(e) => self.fail(e),
                        }
                    }
                },
                None => {},
            },
            Some(false) => self.confirm = None,
            None => {},
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_running();
        self.poll_install();
        self.poll_export();
        self.poll_upgrades(ctx);
        self.poll_update(ctx);
        if self.installing.is_some() || self.exporting.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("Reloaded Player");
                ui.add_space(16.0);
                let before = self.tab;
                for (tab, name) in TABS {
                    if self.author || tab.for_players() {
                        ui.selectable_value(&mut self.tab, tab, name);
                    }
                }
                if before != self.tab && self.tab == Tab::Saves {
                    self.refresh_saves();
                }
                if self.config.games.len() > 1 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let current = self.game().map(|g| g.name.clone()).unwrap_or_default();
                        let mut sel = self.selected;
                        egui::ComboBox::from_id_salt("game").selected_text(current).show_ui(ui, |ui| {
                            for (i, g) in self.config.games.iter().enumerate() {
                                ui.selectable_value(&mut sel, Some(i), &g.name);
                            }
                        });
                        if sel != self.selected {
                            self.selected = sel;
                            self.refresh_saves();
                        }
                    });
                }
            });
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            // the version goes first, so that a long message is cut before it instead of over it
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("Reloaded Player {}", APP_VERSION)).small().weak());
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some((name, _)) = &self.running {
                            ui.colored_label(egui::Color32::LIGHT_GREEN, format!("▶ En juego: {}", name));
                            ui.separator();
                        }
                        if let Some((what, progress, _)) = &self.exporting {
                            let total = progress.total.load(Relaxed);
                            if total == 0 {
                                ui.label("Leyendo el juego…");
                            } else {
                                let name = if *what == Export::Sprites { "sprites" } else { "datos" };
                                ui.label(format!("Exportando {name}: {} de {}", progress.done.load(Relaxed), total));
                                if ui.small_button("Cancelar").clicked() {
                                    progress.cancel.store(true, Relaxed);
                                }
                            }
                            ui.separator();
                        }
                        if self.error {
                            ui.add(egui::Label::new(egui::RichText::new(&self.status).color(egui::Color32::LIGHT_RED)).truncate());
                        } else {
                            ui.add(egui::Label::new(&self.status).truncate());
                        }
                    });
                });
            });
        });

        // mientras hay una confirmación abierta, el resto de la ventana no responde
        let modal = self.confirm.is_some() || self.crash_log.is_some() || self.update.is_open() || self.news;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_enabled_ui(!modal, |ui| match self.tab {
                Tab::Library => self.ui_library(ui),
                Tab::Saves => {
                    egui::ScrollArea::vertical().id_salt("saves").auto_shrink([false, true]).show(ui, |ui| self.ui_saves(ui));
                },
                Tab::Mods => {
                    egui::ScrollArea::vertical().id_salt("mods").show(ui, |ui| self.ui_mods(ui));
                },
                Tab::Data => self.ui_data(ui),
                Tab::Tests => {
                    egui::ScrollArea::vertical().id_salt("tests").auto_shrink([false, true]).show(ui, |ui| self.ui_tests(ui));
                },
                Tab::Export => {
                    egui::ScrollArea::vertical().id_salt("export").show(ui, |ui| self.ui_export(ui));
                },
                Tab::Options => {
                    egui::ScrollArea::vertical().show(ui, |ui| self.ui_options(ui));
                },
            });
        });

        self.ui_test_pictures(ctx);
        self.ui_confirm(ctx);
        self.ui_crash(ctx);
        self.ui_update(ctx);
        self.ui_news(ctx);
    }
}

/// Una versión en la ventana de novedades: fecha, aviso y temas.
fn news_version(ui: &mut egui::Ui, v: &novedades::Version) {
    ui.label(egui::RichText::new(v.when()).weak());
    if v.together {
        ui.label(egui::RichText::new(novedades::TOGETHER).strong().color(ui.visuals().warn_fg_color));
    }
    for (topic, lines) in &v.topics {
        ui.add_space(6.0);
        ui.strong(topic);
        for line in lines {
            ui.horizontal_top(|ui| {
                ui.label("•");
                ui.add(egui::Label::new(line).wrap());
            });
        }
    }
}

/// Las últimas líneas del registro del emulador.
fn log_tail(lines: usize) -> String {
    let bytes = std::fs::read(config::data_dir().join("emulador.log")).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    let tail = all[all.len().saturating_sub(lines)..].join("\n");
    if tail.trim().is_empty() { "(el registro está vacío)".to_string() } else { tail }
}

fn main() -> eframe::Result {
    std::hint::black_box(publicar::MARK);
    #[cfg(feature = "prueba_local")]
    if let [_, order, game, notes] = std::env::args().collect::<Vec<_>>().as_slice() {
        if order == "--preparar" {
            let notes = novedades::release_notes(&std::fs::read_to_string(notes).unwrap(), APP_VERSION).unwrap();
            println!("{}", publicar::prepare(Path::new(game), &notes, APP_VERSION).unwrap().display());
            return Ok(())
        }
    }
    std::thread::spawn(actualizar::clean_up);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Reloaded Player")
            .with_inner_size([820.0, 560.0])
            .with_min_inner_size([600.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native("Reloaded Player", options, Box::new(|_cc| Ok(Box::new(App::new()))))
}
