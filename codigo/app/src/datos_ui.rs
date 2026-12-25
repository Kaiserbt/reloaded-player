//! Pestaña Datos: buscar una ficha a la izquierda y cambiarla a la derecha. Los cambios se guardan solos.

use crate::config::Game;
use crate::datos::{self, Cell, Column, Data, KINDS, Kind, Row};
use crate::pokedex::plain;
use eframe::egui;
use std::sync::mpsc::{Receiver, channel};

/// Búsqueda abierta para elegir un Pokémon, un objeto o un ataque.
struct Picker {
    row: usize,
    column: usize,
    search: String,
    list: Vec<(i64, String)>,
}

/// Lo que se pidió para hacer la lista, para no repetirla en cada cuadro.
#[derive(PartialEq, Clone, Default)]
struct Filter {
    table: usize,
    search: String,
    only_changed: bool,
    changes: usize,
}

#[derive(Default)]
pub struct Editor {
    /// Juego y mods con que se leyeron los datos.
    key: String,
    data: Option<Data>,
    loading: Option<Receiver<Result<Data, String>>>,
    failed: Option<String>,
    filter: Filter,
    listed: Option<Filter>,
    list: Vec<usize>,
    selected: Option<usize>,
    picker: Option<Picker>,
    /// Hay cambios sin guardar en esta tabla.
    unsaved: Option<usize>,
}

impl Editor {
    /// Guarda lo que falte. Hay que llamarlo antes de jugar.
    pub fn save(&mut self, game: &Game) -> Result<(), String> {
        match (self.unsaved.take(), &self.data) {
            (Some(table), Some(data)) => data.save(game, table),
            _ => Ok(()),
        }
    }

    fn reload(&mut self, game: &Game, key: String) {
        *self = Self { key, filter: std::mem::take(&mut self.filter), ..Default::default() };
        let (send, receive) = channel();
        let game = game.clone();
        std::thread::spawn(move || _ = send.send(datos::load(&game)));
        self.loading = Some(receive);
    }

    /// Devuelve un error para la barra de abajo, si lo hay.
    pub fn ui(&mut self, ui: &mut egui::Ui, game: &Game, can_edit: bool) -> Option<String> {
        let mut error = None;
        let key = format!("{} {}", game.backup_id(), crate::mods::any_enabled(&game.dir()));
        if key != self.key {
            self.reload(game, key);
        }
        if let Some(result) = self.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.loading = None;
            match result {
                Ok(data) => self.data = Some(data),
                Err(e) => self.failed = Some(e),
            }
        }
        if self.loading.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }

        ui.horizontal(|ui| {
            for (i, kind) in KINDS.iter().enumerate() {
                let n = self.data.as_ref().map_or(0, |d| d.tables[i].changes.len());
                let text = if n > 0 { format!("{} ({n})", kind.title()) } else { kind.title().to_string() };
                if ui.selectable_label(self.filter.table == i, text).clicked() && self.filter.table != i {
                    error = self.save(game).err().or(error.take());
                    self.filter.table = i;
                    self.selected = None;
                    self.picker = None;
                }
            }
        });
        ui.label(
            egui::RichText::new("Los cambios se guardan solos y valen desde la próxima vez que abras el juego. El exe y tus partidas no se tocan.")
                .small()
                .weak(),
        );
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter.search).hint_text("Buscar: lugar, entrenador, Pokémon…").desired_width(230.0));
            ui.checkbox(&mut self.filter.only_changed, "Solo lo cambiado");
            if ui.button("📂 Abrir carpeta").on_hover_text("Los cambios son archivos de texto: también se pueden editar a mano.").clicked() {
                error = self.save(game).err().or(error.take());
                let dir = datos::folder(game);
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
            if ui.button("🔄 Leer otra vez").on_hover_text("Después de editar los archivos a mano.").clicked() {
                error = self.save(game).err().or(error.take());
                self.key.clear();
            }
        });
        ui.separator();
        if let Some(e) = &self.failed {
            ui.colored_label(egui::Color32::LIGHT_RED, e);
        }
        let Some(data) = &mut self.data else {
            if self.loading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Leyendo el juego…");
                });
            }
            return error
        };
        for w in data.warnings.iter().take(5) {
            ui.colored_label(egui::Color32::YELLOW, w);
        }

        self.filter.changes = data.tables[self.filter.table].changes.len();
        if self.listed.as_ref() != Some(&self.filter) {
            self.list = matching(data, &self.filter);
            self.listed = Some(self.filter.clone());
        }
        let table = self.filter.table;
        egui::SidePanel::left("datos_lista").resizable(true).default_width(270.0).min_width(150.0).show_inside(ui, |ui| {
            if self.list.is_empty() {
                ui.label("Nada con ese nombre.");
            }
            let height = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
            egui::ScrollArea::vertical().id_salt(("datos_lista", table)).auto_shrink(false).show_rows(ui, height, self.list.len(), |ui, range| {
                for &i in &self.list[range] {
                    let entry = &data.tables[table].entries[i];
                    let mut text = egui::RichText::new(&entry.title);
                    if data.tables[table].changes.contains_key(&entry.key) {
                        text = text.color(egui::Color32::YELLOW);
                    }
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                        let label = egui::Button::new(text).truncate().frame(self.selected == Some(i)).selected(self.selected == Some(i));
                        if ui.add(label).on_hover_text(&entry.title).clicked() {
                            self.selected = Some(i);
                            self.picker = None;
                        }
                    });
                }
            });
        });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            let Some(index) = self.selected else {
                ui.label("Elige algo de la lista.");
                return
            };
            egui::ScrollArea::both().id_salt(("datos_ficha", table, index)).auto_shrink(false).show(ui, |ui| {
                if !can_edit {
                    ui.colored_label(egui::Color32::YELLOW, "Cierra el juego para cambiar los datos.");
                }
                let before = data.tables[table].rows(&data.tables[table].entries[index]).to_vec();
                let mut rows = before.clone();
                ui.add_enabled_ui(can_edit, |ui| entry_ui(ui, data, table, index, &mut rows, &mut self.picker));
                if rows != before {
                    data.tables[table].set(index, rows);
                    self.unsaved = Some(table);
                }
            });
        });
        if let Some((rows, picker)) = self.selected.zip(self.picker.as_mut()).map(|(i, p)| {
            let t = &data.tables[table];
            (t.rows(&t.entries[i]).to_vec(), p)
        }) {
            let mut rows = rows;
            if pick(ui.ctx(), data.tables[table].kind, &mut rows, picker) {
                if let Some(i) = self.selected {
                    data.tables[table].set(i, rows);
                    self.unsaved = Some(table);
                }
                self.picker = None;
            }
        }
        // no se escribe en el disco mientras se arrastra un número
        if self.unsaved.is_some() && !ui.input(|i| i.pointer.any_down()) {
            error = self.save(game).err().or(error);
        }
        error
    }
}

/// Fichas que contienen todas las palabras buscadas, en su título o en los nombres de sus Pokémon.
fn matching(data: &Data, filter: &Filter) -> Vec<usize> {
    let table = &data.tables[filter.table];
    let words: Vec<String> = filter.search.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    let species: Vec<usize> = table.kind.columns().iter().enumerate().filter(|(_, c)| c.1 == Column::Species).map(|(i, _)| i).collect();
    (0..table.entries.len())
        .filter(|&i| {
            let entry = &table.entries[i];
            if filter.only_changed && !table.changes.contains_key(&entry.key) {
                return false
            }
            if words.is_empty() {
                return true
            }
            let mut text = plain(&entry.title);
            for row in table.rows(entry) {
                for &c in &species {
                    if let Some(name) = if let Cell::Num(n) = row[c] { data.names.name(Column::Species, n) } else { None } {
                        text.push(' ');
                        text.push_str(&plain(name));
                    }
                }
            }
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect()
}

fn entry_ui(ui: &mut egui::Ui, data: &Data, table: usize, index: usize, rows: &mut Vec<Row>, picker: &mut Option<Picker>) {
    let t = &data.tables[table];
    let (entry, kind) = (&t.entries[index], t.kind);
    let columns = kind.columns();
    ui.horizontal_wrapped(|ui| {
        ui.strong(&entry.title);
        if t.changes.contains_key(&entry.key) && ui.small_button("Volver al original").clicked() {
            *rows = entry.rows.clone();
        }
    });
    ui.label(egui::RichText::new(kind.help()).small().weak());
    ui.add_space(4.0);
    let mut remove = None;
    egui::Grid::new(("ficha", table, index)).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        for (title, _) in columns {
            ui.label(egui::RichText::new(*title).small().strong());
        }
        ui.end_row();
        for (r, row) in rows.iter_mut().enumerate() {
            let changed = entry.rows.get(r) != Some(&*row);
            for (c, (_, column)) in columns.iter().enumerate() {
                cell_ui(ui, data, kind, row, r, c, *column, picker);
            }
            if kind == Kind::Learnsets || r >= entry.rows.len() {
                if ui.small_button("✖").on_hover_text("Quitar").clicked() {
                    remove = Some(r);
                }
            } else if changed && ui.small_button("↺").on_hover_text("Volver al original").clicked() {
                *row = entry.rows[r].clone();
            }
            ui.end_row();
        }
    });
    if let Some(r) = remove {
        rows.remove(r);
        *picker = None;
    }
    let number = |c: Cell| if let Cell::Num(n) = c { n } else { 0 };
    if kind == Kind::Wild {
        let total: i64 = rows.iter().map(|r| number(r[0])).sum();
        if !rows.iter().any(|r| r[0] == Cell::Fixed) {
            ui.label(format!("Total: {} %", datos::percent_text(total)));
        }
    }
    // sin porcentajes que cambiar no cabe otra fila
    if kind.can_grow() && !rows.iter().any(|r| r[0] == Cell::Fixed) && ui.button("➕ Añadir").clicked() {
        rows.push(match kind {
            Kind::Wild => {
                let like = |c: usize| rows.iter().map(|r| r[c]).find(|c| *c != Cell::Fixed).unwrap_or(Cell::Num(5));
                vec![Cell::Num(50), Cell::Num(25), Cell::Num(25), like(3), like(4)]
            },
            _ => vec![Cell::Num((rows.iter().map(|r| number(r[0])).filter(|n| *n < 100).max().unwrap_or(0) + 1).min(100)), Cell::Num(10)],
        });
    }
    if kind == Kind::Learnsets {
        let mut levels: Vec<i64> = rows.iter().map(|r| number(r[0])).collect();
        levels.sort();
        if let Some(w) = levels.windows(2).find(|w| w[0] == w[1]) {
            ui.colored_label(egui::Color32::LIGHT_RED, format!("Hay dos ataques en el nivel {}: solo valdrá uno.", w[0]));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cell_ui(ui: &mut egui::Ui, data: &Data, kind: Kind, row: &mut Row, r: usize, c: usize, column: Column, picker: &mut Option<Picker>) {
    let value = row[c];
    if value == Cell::Fixed {
        ui.weak("especial").on_hover_text("Lo decide el juego: depende de la historia o de otra cosa.");
        return
    }
    let empty_team = kind == Kind::Trainers && row[0] == Cell::Empty;
    match (column, value) {
        (Column::Percent, Cell::Num(n)) => {
            let mut p = n as f64 / 10.0;
            if ui.add(egui::DragValue::new(&mut p).range(0.0..=100.0).speed(0.2).max_decimals(1).suffix(" %")).changed() {
                row[c] = Cell::Num((p * 10.0).round() as i64);
            }
        },
        (Column::Number(..), _) if empty_team => _ = ui.weak("-"),
        (Column::Number(min, max), Cell::Num(mut n)) => {
            ui.horizontal(|ui| {
                // el juego trae algún valor fuera de lo normal: se deja
                let range = min.min(n)..=max.max(n);
                if ui.add(egui::DragValue::new(&mut n).range(range).speed(0.2)).changed() {
                    row[c] = Cell::Num(n);
                    // el mínimo nunca pasa del máximo
                    if kind == Kind::Wild && c == 3 && row[4] < row[3] {
                        row[4] = row[3];
                    } else if kind == Kind::Wild && c == 4 && row[4] < row[3] {
                        row[3] = row[4];
                    }
                }
                if kind == Kind::Trainers && c == 2 && ui.small_button("✖").on_hover_text("Nivel fijo").clicked() {
                    row[c] = Cell::Empty;
                }
            });
        },
        (Column::Number(..), _) => {
            if ui.small_button("no").on_hover_text("Nivel fijo. Púlsalo para que suba con tu equipo.").clicked() {
                row[c] = Cell::Num(0);
            }
        },
        (Column::Type | Column::Class, Cell::Num(n)) => {
            let name = |n: i64| data.names.name(column, n).unwrap_or("-").to_string();
            let mut new = n;
            egui::ComboBox::from_id_salt(("celda", r, c)).width(90.0).selected_text(name(n)).show_ui(ui, |ui| {
                for (id, _) in data.names.list(column) {
                    ui.selectable_value(&mut new, id, name(id));
                }
            });
            if new != n {
                row[c] = Cell::Num(new);
            }
        },
        _ if empty_team && c > 0 => _ = ui.weak("-"),
        _ => {
            let text = match value {
                // las formas comparten nombre: 263 y 2119 son Zigzagoon
                Cell::Num(n) => match data.names.name(column, n) {
                    Some(name) if data.names.find(column, name) == Some(n) => name.to_string(),
                    Some(name) => format!("{name} ({n})"),
                    None => n.to_string(),
                },
                _ if column == Column::Move => "auto".into(),
                _ => "-".into(),
            };
            let button = ui.button(text);
            let button = if let Cell::Num(n) = value { button.on_hover_text(format!("N.º {n}")) } else { button };
            if button.clicked() {
                *picker = Some(Picker { row: r, column: c, search: String::new(), list: data.names.list(column) });
            }
        },
    }
}

/// Ventana para elegir de una lista larga. True cuando ya se eligió o se cerró.
fn pick(ctx: &egui::Context, kind: Kind, rows: &mut [Row], picker: &mut Picker) -> bool {
    let (mut open, mut chosen) = (true, None);
    let column = kind.columns()[picker.column];
    egui::Window::new(column.0).id(egui::Id::new("datos_elegir")).open(&mut open).collapsible(false).default_size([260.0, 320.0]).default_pos(ctx.screen_rect().center() - egui::vec2(0.0, 170.0)).show(ctx, |ui| {
        ui.add(egui::TextEdit::singleline(&mut picker.search).hint_text("Nombre o número").desired_width(f32::INFINITY)).request_focus();
        if kind == Kind::Trainers && ui.button(if column.1 == Column::Move { "Ninguno (si no hay ninguno, los elige el juego)" } else { "Ninguno" }).clicked() {
            chosen = Some(Cell::Empty);
        }
        let search = plain(&picker.search);
        let found: Vec<&(i64, String)> = picker.list.iter().filter(|(id, name)| *id > 0 && plain(name).contains(&search)).collect();
        let height = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(260.0).show_rows(ui, height, found.len(), |ui, range| {
            for (id, name) in &found[range] {
                if ui.selectable_label(false, name).clicked() {
                    chosen = Some(Cell::Num(*id));
                }
            }
        });
        if !found.is_empty() && !search.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            chosen = Some(Cell::Num(found[0].0));
        }
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    let Some(chosen) = chosen else { return !open };
    let Some(row) = rows.get(picker.row).cloned() else { return true };
    let c = picker.column;
    let mut new = row.clone();
    new[c] = chosen;
    if kind == Kind::Wild && c == 1 && row[1] == row[2] {
        // el mismo de día y de noche
        new[2] = chosen;
    }
    if kind == Kind::Trainers && c == 0 {
        if chosen == Cell::Empty {
            new = vec![Cell::Empty; row.len()];
        } else if row[0] == Cell::Empty {
            // uno nuevo empieza con el nivel de otro del equipo
            let like = rows.iter().find(|r| r[0] != Cell::Empty && r[1] != Cell::Fixed);
            new[1] = like.map_or(Cell::Num(5), |r| r[1]);
            new[2] = like.map_or(Cell::Empty, |r| r[2]);
        }
    }
    rows[picker.row] = new;
    true
}
