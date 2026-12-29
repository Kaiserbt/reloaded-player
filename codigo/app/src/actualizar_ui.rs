//! Ventanas de la actualización: aviso, avance y pregunta por los archivos del jugador (ver actualizar.rs).

use crate::actualizar::{self, Applied, Offer, Progress, Ready, Records, Release};
use crate::config::Game;
use crate::modpack::{self, Installed};
use crate::{APP_VERSION, App, publicar, saves};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

enum Step {
    Idle,
    Offer(Offer),
    Downloading(Arc<Progress>, Receiver<Result<Ready, String>>),
    /// Hay archivos del jugador que se reemplazarían.
    Ask(Ready, Vec<PathBuf>),
    Content(Receiver<(Ready, Records, Applied)>),
    Launcher(Receiver<Result<(), String>>),
    /// Aviso final.
    Message(String),
    // modo autor
    Notes(String),
    Preparing(Receiver<Result<PathBuf, String>>),
}

pub struct Updater {
    step: Step,
    /// Búsqueda en marcha y si la pidió el jugador (entonces se dice el resultado).
    check: Option<(Receiver<Result<Release, String>>, bool)>,
    /// Lo último que se leyó de la página.
    release: Option<Release>,
    records: Records,
    /// Hay que mirar si hay algo que ofrecer en cuanto no se esté jugando.
    pending: bool,
    /// El launcher nuevo ya está abierto: cerrar este.
    leaving: bool,
}

/// Hace algo en segundo plano y avisa al terminar.
fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    std::thread::spawn(move || _ = tx.send(work()));
    rx
}

/// Lo que llegó, o None si sigue en marcha. Si el hilo se cortó, `lost`.
fn received<T>(rx: &Receiver<T>, lost: impl FnOnce() -> T) -> Option<T> {
    match rx.try_recv() {
        Ok(v) => Some(v),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(lost()),
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

impl Updater {
    /// Busca al abrir, sin molestar si no se puede.
    pub fn new() -> Self {
        Self { step: Step::Idle, check: Some((background(actualizar::check), false)), release: None, records: Records::load(), pending: false, leaving: false }
    }

    /// Huella del exe del mod que puso una actualización en esa carpeta.
    pub fn mod_hash(&self, dir: &Path) -> Option<String> {
        self.records.mod_hash(dir).map(Into::into)
    }

    /// ¿Hay una ventana de la actualización abierta?
    pub fn is_open(&self) -> bool {
        !matches!(self.step, Step::Idle)
    }

    /// ¿Se están cambiando archivos? No se puede cerrar el launcher a medias.
    fn is_writing(&self) -> bool {
        !self.leaving && matches!(self.step, Step::Content(_) | Step::Launcher(_) | Step::Preparing(_))
    }
}

impl App {
    /// Carpetas de los juegos importados que tienen el mod instalado.
    fn update_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        for dir in self.config.games.iter().map(|g| g.dir()) {
            if !dirs.contains(&dir) && modpack::same_version(&dir) && self.has_mod(&dir) {
                dirs.push(dir);
            }
        }
        dirs
    }

    /// Mira si lo publicado trae algo nuevo para lo que hay ahora en la biblioteca.
    pub fn offer_update(&mut self) {
        self.update.pending = self.update.release.is_some();
    }

    /// ¿Tiene la carpeta el mod de la app o uno más nuevo?
    pub fn has_mod(&self, dir: &Path) -> bool {
        modpack::is_installed(dir, self.update.records.mod_hash(dir))
    }

    /// Versión del mod que usa un juego, para mostrarla.
    pub fn mod_version(&self, game: &Game) -> Option<String> {
        let name = game.exe.file_name()?.to_string_lossy().into_owned();
        let text = |v: (u32, u32)| format!("{}.{}", v.0, v.1);
        if !name.eq_ignore_ascii_case(modpack::MOD_FILE) {
            return modpack::version_of(&name).map(text)
        }
        let (dir, records) = (game.dir(), &self.update.records);
        match modpack::installed(&dir, records.mod_hash(&dir)) {
            Installed::Current => Some(text(modpack::MOD_VERSION)),
            Installed::Old => modpack::published(&modpack::exe_hash(&game.exe)?).map(text),
            Installed::Newer => records.mod_version(&dir).map(Into::into),
            _ => None,
        }
    }

    /// Apunta las carpetas de la biblioteca con un mod más viejo que el de la app, para ponérselo solo.
    /// En modo autor no: ahí conviven varios exe a propósito.
    pub fn queue_upgrades(&mut self) {
        if self.author {
            return
        }
        self.tidy = true;
        for game in &self.config.games {
            let dir = game.dir();
            if modpack::is_outdated(game, self.update.records.mod_hash(&dir)) && game.exe.is_file() && !self.upgrades.contains(&dir) && modpack::same_version(&dir) {
                self.upgrades.push(dir);
            }
        }
    }

    /// Pone el mod nuevo en la siguiente carpeta apuntada y, al acabar, aparta los exe viejos. Espera a que no se juegue.
    pub fn poll_upgrades(&mut self, ctx: &egui::Context) {
        if (self.upgrades.is_empty() && !self.tidy) || self.installing.is_some() || self.running.is_some() || self.update.is_open() {
            return
        }
        if self.next_look.is_some_and(|t| Instant::now() < t) {
            return ctx.request_repaint_after(Duration::from_millis(500))
        }
        if self.game_is_open() {
            // se avisa una vez, y no de la propia partida abierta desde aquí (esa ya se ve abajo)
            if self.next_look.is_none() && !self.upgrades.is_empty() {
                self.fail(modpack::GAME_OPEN);
            }
            self.next_look = Some(Instant::now() + Duration::from_secs(3));
            return ctx.request_repaint_after(Duration::from_secs(3))
        }
        self.next_look = None;
        if !self.upgrades.is_empty() {
            let dir = self.upgrades.remove(0);
            return self.start_install(dir)
        }
        self.tidy = false;
        self.retire_old_mods();
    }

    fn retire_old_mods(&mut self) {
        let mut dirs: Vec<PathBuf> = Vec::new();
        for dir in self.config.games.iter().map(|g| g.dir()) {
            if !dirs.contains(&dir) && modpack::same_version(&dir) {
                dirs.push(dir);
            }
        }
        let root = actualizar::backup_root();
        for (i, dir) in dirs.iter().enumerate() {
            let hash = self.update.records.mod_hash(dir);
            match modpack::retire_old(dir, &self.config.games, hash, &actualizar::backup_of(&root, i, dir)) {
                Ok(0) => {},
                Ok(_) => self.info(format!("Mod actualizado. El anterior se guardó en {}.", root.display())),
                Err(e) => self.fail(e),
            }
        }
    }

    /// La carpeta tiene el contenido que va dentro de la app: que no se lo vuelva a ofrecer.
    pub fn note_own_content(&mut self, dir: &Path) {
        if self.update.records.at_least(dir, modpack::CONTENT_VERSION) {
            if let Err(e) = self.update.records.save() {
                self.fail(e);
            }
        }
    }

    /// Los juegos de esa carpeta pasan al exe del mod recién puesto.
    pub fn use_mod(&mut self, dir: &Path) {
        // si es más nuevo que el de la app, como mínimo es de su versión
        let ours = matches!(modpack::installed(dir, self.update.records.mod_hash(dir)), Installed::Current | Installed::Newer);
        if ours && modpack::use_mod(&mut self.config.games, &mut self.selected, dir, modpack::MOD_VERSION, |g| saves::list_backups(g).len()) {
            self.save_config();
        }
        self.refresh_saves();
    }

    /// ¿Está abierto el juego? También si se abrió desde otra ventana del launcher o sin él.
    fn game_is_open(&self) -> bool {
        self.running.is_some()
            || actualizar::is_running(&crate::config::embedded_emulator_path())
            || self.config.games.iter().any(|g| actualizar::is_running(&g.exe))
    }

    pub fn poll_update(&mut self, ctx: &egui::Context) {
        if self.update.is_writing() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.update.check.is_some() || self.update.is_open() || self.update.pending {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some((rx, asked)) = &self.update.check {
            let asked = *asked;
            if let Some(result) = received(rx, || Err("La búsqueda se cortó.".into())) {
                self.update.check = None;
                match result {
                    Ok(release) => {
                        let found = Offer::new(&release, APP_VERSION, &self.update_dirs(), &self.update.records).is_some();
                        self.update.release = Some(release);
                        self.update.pending = found;
                        if asked {
                            self.info(if found { "Hay una actualización." } else { "Ya tienes la última versión." });
                        }
                    },
                    Err(e) if asked => self.fail(e),
                    // al abrir no se dice nada: sin internet todo sigue igual
                    Err(_) => {},
                }
            }
        }
        let free = !self.update.is_open() && self.running.is_none() && self.installing.is_none() && self.upgrades.is_empty() && self.exporting.is_none() && self.confirm.is_none() && !self.news;
        if self.update.pending && free && self.crash_log.is_none() {
            self.update.pending = false;
            let dirs = self.update_dirs();
            for dir in dirs.iter().filter(|d| modpack::has_current(d)) {
                self.note_own_content(dir);
            }
            let offer = self.update.release.as_ref().and_then(|r| Offer::new(r, APP_VERSION, &dirs, &self.update.records));
            if let Some(offer) = offer {
                self.update.step = Step::Offer(offer);
            }
        }
        self.advance_update(ctx);
    }

    /// Pasa al paso siguiente cuando termina el que está en marcha.
    fn advance_update(&mut self, ctx: &egui::Context) {
        let cut = || "La actualización se cortó.".to_string();
        match &self.update.step {
            Step::Downloading(_, rx) => match received(rx, || Err(cut())) {
                None => {},
                Some(Err(e)) => self.update.step = Step::Message(e),
                Some(Ok(ready)) => {
                    let own = ready.conflicts();
                    if own.is_empty() {
                        self.apply_update(ready, false);
                    } else {
                        self.update.step = Step::Ask(ready, own);
                    }
                },
            },
            Step::Content(rx) => match rx.try_recv() {
                Err(TryRecvError::Empty) => {},
                Err(TryRecvError::Disconnected) => self.update.step = Step::Message(cut()),
                Ok((ready, records, applied)) => {
                    self.update.records = records;
                    for dir in &applied.dirs {
                        self.use_mod(dir);
                    }
                    self.tidy = !self.author;
                    let backup = applied.backup.map(|b| format!(" Lo reemplazado está en {}.", b.display())).unwrap_or_default();
                    match applied.error {
                        Some(e) => self.update.step = Step::Message(format!("{e}{backup}")),
                        None => {
                            self.info(format!("Contenido actualizado: {} archivos.{backup}", applied.files));
                            self.update.step = Step::Idle;
                            self.start_launcher(ready);
                        },
                    }
                },
            },
            // al salir bien el hilo ya terminó: si se vuelve a mirar mientras se cierra, parecería que se cortó
            Step::Launcher(rx) if !self.update.leaving => match received(rx, || Err(cut())) {
                None => {},
                Some(Ok(())) => {
                    self.update.leaving = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                },
                Some(Err(e)) => self.update.step = Step::Message(e),
            },
            Step::Preparing(rx) => match received(rx, || Err("La preparación se cortó.".into())) {
                None => {},
                Some(Ok(dir)) => {
                    self.update.records = Records::load();
                    let _ = Command::new("explorer").arg(&dir).spawn();
                    self.info("Carpeta lista. Sube todos sus archivos a una versión nueva de GitHub (Releases).");
                    self.update.step = Step::Idle;
                },
                Some(Err(e)) => self.update.step = Step::Message(e),
            },
            _ => {},
        }
    }

    fn apply_update(&mut self, ready: Ready, keep_own: bool) {
        if self.game_is_open() {
            self.update.step = Step::Message("El juego está abierto. Ciérralo: la actualización se reintentará al volver a abrir el launcher. No se cambió nada.".into());
            return
        }
        if ready.content.is_none() {
            return self.start_launcher(ready)
        }
        let mut records = self.update.records.clone();
        self.update.step = Step::Content(background(move || {
            let applied = actualizar::apply_all(ready.content.as_ref().unwrap(), keep_own, &mut records);
            (ready, records, applied)
        }));
    }

    fn start_launcher(&mut self, mut ready: Ready) {
        let Some((_, path, info)) = ready.launcher.take() else { return };
        self.update.step = Step::Launcher(background(move || {
            let result = actualizar::replace_launcher(&path, &info);
            drop(ready); // borra lo descargado
            result
        }));
    }

    /// Parte de la pestaña Opciones.
    pub fn update_options(&mut self, ui: &mut egui::Ui) {
        ui.strong("Actualizaciones");
        ui.horizontal(|ui| {
            let checking = self.update.check.is_some();
            if ui.add_enabled(!checking, egui::Button::new("Buscar actualizaciones")).clicked() {
                self.update.check = Some((background(actualizar::check), true));
                self.info("Buscando actualizaciones…");
            }
            if ui.button("Ver novedades").clicked() {
                self.news = true;
            }
            ui.label(egui::RichText::new(format!("Tienes la {APP_VERSION}. También se busca al abrir el launcher.")).small().weak());
        });
        if self.author {
            ui.horizontal(|ui| {
                let can = self.game().is_some() && self.running.is_none();
                if ui.add_enabled(can, egui::Button::new("Preparar actualización…")).clicked() {
                    self.update.step = Step::Notes(String::new());
                }
                ui.label(egui::RichText::new("Modo autor: arma la carpeta para subir a GitHub con el juego elegido. No sube nada.").small().weak());
            });
        }
    }

    pub fn ui_update(&mut self, ctx: &egui::Context) {
        #[derive(PartialEq)]
        enum Action {
            None,
            Close,
            Go,
            Keep,
        }
        let mut action = Action::None;
        let title = match &self.update.step {
            Step::Idle => return,
            Step::Offer(_) => "Hay una actualización",
            Step::Ask(..) => "Archivos tuyos",
            Step::Notes(_) | Step::Preparing(_) => "Preparar actualización",
            _ => "Actualización",
        };
        let game = self.game().map(|g| g.name.clone()).unwrap_or_default();
        let window = egui::Window::new(title).id(egui::Id::new("actualizar")).collapsible(false).resizable(false);
        window.anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(480.0).show(ctx, |ui| {
            let mut buttons = |ui: &mut egui::Ui, list: &mut [(&str, Action)]| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for (text, a) in list {
                        if ui.button(*text).clicked() {
                            action = std::mem::replace(a, Action::None);
                        }
                    }
                });
            };
            match &mut self.update.step {
                Step::Idle => {},
                Step::Offer(offer) => {
                    if let Some((version, _)) = &offer.launcher {
                        ui.label(format!("Launcher v{version} (tienes la {APP_VERSION})."));
                    }
                    if let Some((content, dirs)) = &offer.content {
                        ui.label(format!("Contenido del juego n.º {}: mod, Pokémon, objetos y tienda.", content.version));
                        for d in dirs {
                            ui.label(egui::RichText::new(d.display().to_string()).small().weak());
                        }
                    }
                    let only = if offer.launcher_patch.is_some() || offer.content_patches.is_some() { " (solo lo que cambió)" } else { "" };
                    ui.label(format!("Descarga: {}{only}.", mb(offer.size())));
                    if !offer.notes.is_empty() {
                        ui.separator();
                        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| ui.label(&offer.notes));
                        ui.separator();
                    }
                    ui.label(egui::RichText::new("Tus partidas y opciones no se tocan. Lo que se reemplaza en el juego se copia antes.").small().weak());
                    if offer.launcher.is_some() {
                        ui.label(egui::RichText::new("Al terminar, el launcher se cierra y se abre solo el nuevo.").small().weak());
                    }
                    buttons(ui, &mut [("Actualizar", Action::Go), ("Ahora no", Action::Close)]);
                },
                Step::Downloading(progress, _) => {
                    let (done, total) = (progress.done.load(Relaxed), progress.total.load(Relaxed).max(1));
                    let checking = progress.checking.load(Relaxed) || done >= total;
                    ui.label(if checking { "Comprobando…".to_string() } else { format!("Descargando: {} de {}", mb(done), mb(total)) });
                    if progress.full.load(Relaxed) {
                        ui.label(egui::RichText::new("El parche no servía para tus archivos: se descarga completo.").small().weak());
                    }
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).show_percentage());
                    buttons(ui, &mut [("Cancelar", Action::Close)]);
                },
                Step::Ask(_, own) => {
                    ui.label("Estos archivos los pusiste o cambiaste tú, y la actualización trae otros con el mismo nombre:");
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for p in own.iter() {
                            ui.label(egui::RichText::new(p.display().to_string()).small());
                        }
                    });
                    ui.label("Si los reemplazas, se guarda una copia de los tuyos. Si los conservas, el resto se actualiza igual, menos ese Pokémon u objeto.");
                    buttons(ui, &mut [("Reemplazar", Action::Go), ("Conservar los míos", Action::Keep), ("Cancelar", Action::Close)]);
                },
                Step::Content(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Instalando el contenido del juego…");
                    });
                },
                Step::Launcher(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Abriendo el launcher nuevo…");
                    });
                },
                Step::Message(text) => {
                    ui.label(text.as_str());
                    buttons(ui, &mut [("Cerrar", Action::Close)]);
                },
                Step::Notes(notes) => {
                    ui.label(format!("Launcher {APP_VERSION} y contenido de \"{game}\"."));
                    ui.label("Novedades, para que las lea el jugador:");
                    ui.add(egui::TextEdit::multiline(notes).desired_rows(6).desired_width(f32::INFINITY));
                    let ready = !notes.trim().is_empty();
                    ui.add_enabled_ui(ready, |ui| buttons(ui, &mut [("Preparar carpeta", Action::Go)]));
                    buttons(ui, &mut [("Cancelar", Action::Close)]);
                },
                Step::Preparing(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparando la carpeta… Puede tardar un minuto.");
                    });
                },
            }
        });
        // pruebas con el servidor local: contesta solo ("si" o "conservar")
        #[cfg(feature = "prueba_local")]
        if let Ok(answer) = std::env::var("RELOADED_PLAYER_PRUEBA_AUTO") {
            match &self.update.step {
                Step::Offer(_) => action = Action::Go,
                Step::Ask(..) => action = if answer == "conservar" { Action::Keep } else { Action::Go },
                Step::Message(m) => _ = std::fs::write(crate::config::data_dir().join("mensaje.txt"), m),
                _ => {},
            }
        }
        if action == Action::None {
            return
        }
        match std::mem::replace(&mut self.update.step, Step::Idle) {
            Step::Offer(offer) if action == Action::Go => {
                let progress = Arc::new(Progress::default());
                let (shared, records) = (progress.clone(), self.update.records.clone());
                self.update.step = Step::Downloading(progress, background(move || actualizar::prepare(&offer, &records, &shared)));
            },
            Step::Downloading(progress, _) => progress.cancel.store(true, Relaxed),
            Step::Ask(ready, _) if action != Action::Close => self.apply_update(ready, action == Action::Keep),
            Step::Notes(notes) if action == Action::Go => {
                if let Some(dir) = self.game().map(|g| g.dir()) {
                    self.update.step = Step::Preparing(background(move || publicar::prepare(&dir, &notes, APP_VERSION)));
                }
            },
            _ => {},
        }
    }
}
