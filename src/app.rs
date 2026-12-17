use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Button, Frame, Key, Layout, Margin, Modifiers, Pos2, Response, RichText,
    Sense, Stroke, Vec2,
};

use crate::editor;
use crate::model::{self, Folder, Id, Note, Store, DEFAULT_FOLDER, TRASH_DAYS};
use crate::storage;
use crate::theme::{self, ThemeMode};

const SAVE_DELAY: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    All,
    Folder(Id),
    Deleted,
}

/// Cambio de formato pedido desde la barra o un atajo.
#[derive(Clone, Copy)]
enum Format {
    Checkbox,
    Bold,
    Italic,
}

enum Action {
    SetTheme(ThemeMode),
    SelectView(View),
    SelectNote(Id),
    NewNote,
    NewFolder(String),
    RenameFolder(Id, String),
    DeleteFolder(Id),
    TogglePin(Id),
    MoveNote(Id, Id),
    DeleteNote(Id),
    RestoreNote(Id),
    PurgeNote(Id),
    EmptyTrash,
}

pub struct NotesApp {
    gallery: crate::images::Gallery,
    store: Store,
    path: PathBuf,
    can_save: bool,
    dirty: bool,
    last_change: Instant,
    status: Option<String>,

    view: View,
    selected: Option<Id>,
    search: String,
    renaming: Option<(Id, String)>,
    new_folder: Option<String>,
    focus_inline: bool,
    focus_search: bool,
    pending_format: Option<Format>,
}

impl NotesApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let path = storage::data_path();
        let loaded = storage::load(&path);
        let mut store = loaded.store;
        store.normalize();
        theme::set_mode(&cc.egui_ctx, store.theme);

        let mut app = Self {
            gallery: Default::default(),
            store,
            path,
            can_save: loaded.can_save,
            dirty: false,
            last_change: Instant::now(),
            status: loaded.warning,
            view: View::All,
            selected: None,
            search: String::new(),
            renaming: None,
            new_folder: None,
            focus_inline: false,
            focus_search: false,
            pending_format: None,
        };
        app.selected = app.first_visible();
        app
    }

    // ---------- datos ----------

    fn first_visible(&self) -> Option<Id> {
        visible_notes(&self.store, self.view, &self.search)
            .first()
            .copied()
    }

    /// Nota que se selecciona al quitar `id` de la lista actual.
    fn neighbor(&self, id: Id) -> Option<Id> {
        let ids = visible_notes(&self.store, self.view, &self.search);
        let pos = ids.iter().position(|&n| n == id)?;
        ids.get(pos + 1)
            .or_else(|| pos.checked_sub(1).and_then(|p| ids.get(p)))
            .copied()
    }

    /// Al salir de una nota vacía, se descarta.
    fn leave_note(&mut self) {
        if let Some(id) = self.selected {
            if self
                .store
                .note(id)
                .is_some_and(|n| n.deleted.is_none() && n.is_blank())
            {
                self.store.notes.retain(|n| n.id != id);
            }
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
    }

    fn save_now(&mut self) {
        if !self.can_save {
            return;
        }
        match storage::save(&self.path, &self.store) {
            Ok(()) => self.dirty = false,
            Err(e) => {
                self.status = Some(format!("No se pudo guardar: {e}"));
                self.last_change = Instant::now(); // reintentar más tarde
            }
        }
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if !self.dirty || !self.can_save {
            return;
        }
        let elapsed = self.last_change.elapsed();
        if elapsed >= SAVE_DELAY {
            self.save_now();
        } else {
            ctx.request_repaint_after(SAVE_DELAY - elapsed);
        }
    }

    fn apply(&mut self, ctx: &egui::Context, action: Action) {
        let now = Local::now();
        match action {
            Action::SetTheme(mode) => {
                self.store.theme = mode;
                theme::set_mode(ctx, mode);
            }
            Action::SelectView(v) => {
                if self.view != v {
                    self.leave_note();
                    self.view = v;
                    self.search.clear();
                    self.selected = self.first_visible();
                }
            }
            Action::SelectNote(id) => {
                if self.selected != Some(id) {
                    self.leave_note();
                    self.selected = Some(id);
                }
            }
            Action::NewNote => {
                self.leave_note();
                let folder = match self.view {
                    View::Folder(f) => f,
                    _ => DEFAULT_FOLDER,
                };
                if self.view == View::Deleted {
                    self.view = View::All;
                }
                self.search.clear();
                let id = self.store.new_id();
                self.store.notes.push(Note {
                    id,
                    folder,
                    body: String::new(),
                    images: Vec::new(),
                    image_offsets: Default::default(),
                    removed_images: Default::default(),
                    pinned: false,
                    created: now,
                    modified: now,
                    deleted: None,
                });
                self.selected = Some(id);
                ctx.memory_mut(|m| m.request_focus(editor::editor_id(id)));
            }
            Action::NewFolder(name) => {
                self.leave_note();
                let id = self.store.new_id();
                self.store.folders.push(Folder { id, name });
                self.view = View::Folder(id);
                self.search.clear();
                self.selected = None;
            }
            Action::RenameFolder(id, name) => {
                if let Some(f) = self.store.folders.iter_mut().find(|f| f.id == id) {
                    f.name = name;
                }
            }
            Action::DeleteFolder(id) => {
                if id == DEFAULT_FOLDER {
                    return;
                }
                for n in &mut self.store.notes {
                    if n.folder == id && n.deleted.is_none() {
                        n.deleted = Some(now);
                        n.pinned = false;
                    }
                }
                self.store.folders.retain(|f| f.id != id);
                if self.view == View::Folder(id) {
                    self.view = View::All;
                    self.selected = self.first_visible();
                }
            }
            Action::TogglePin(id) => {
                if let Some(n) = self.store.note_mut(id) {
                    n.pinned = !n.pinned;
                }
            }
            Action::MoveNote(id, folder) => {
                let leaves_view = matches!(self.view, View::Folder(f) if f != folder);
                let next = self.neighbor(id);
                if let Some(n) = self.store.note_mut(id) {
                    n.folder = folder;
                }
                if leaves_view && self.selected == Some(id) {
                    self.selected = next;
                }
            }
            Action::DeleteNote(id) => {
                let next = self.neighbor(id);
                if let Some(n) = self.store.note_mut(id) {
                    if n.is_blank() {
                        self.store.notes.retain(|n| n.id != id);
                    } else {
                        n.deleted = Some(now);
                        n.pinned = false;
                    }
                }
                if self.selected == Some(id) {
                    self.selected = next;
                }
            }
            Action::RestoreNote(id) => {
                let next = self.neighbor(id);
                let folder_ok = self
                    .store
                    .note(id)
                    .is_some_and(|n| self.store.folder_exists(n.folder));
                if let Some(n) = self.store.note_mut(id) {
                    n.deleted = None;
                    if !folder_ok {
                        n.folder = DEFAULT_FOLDER;
                    }
                }
                if self.selected == Some(id) && self.view == View::Deleted {
                    self.selected = next;
                }
            }
            Action::PurgeNote(id) => {
                let next = self.neighbor(id);
                self.store.notes.retain(|n| n.id != id);
                if self.selected == Some(id) {
                    self.selected = next;
                }
            }
            Action::EmptyTrash => {
                self.store.notes.retain(|n| n.deleted.is_none());
                if self.view == View::Deleted {
                    self.selected = None;
                }
            }
        }
        self.mark_dirty();
    }

    // ---------- interfaz ----------

    fn shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let dark = ctx.style().visuals.dark_mode;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::L) {
                self.pending_format = Some(Format::Checkbox);
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::D) {
                let mode = if dark { ThemeMode::Light } else { ThemeMode::Dark };
                actions.push(Action::SetTheme(mode));
            }
            if i.consume_key(Modifiers::COMMAND, Key::B) {
                self.pending_format = Some(Format::Bold);
            }
            if i.consume_key(Modifiers::COMMAND, Key::I) {
                self.pending_format = Some(Format::Italic);
            }
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                actions.push(Action::NewNote);
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                self.focus_search = true;
            }
        });
    }

    fn folders_panel(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let p = theme::of_ctx(ctx);
        let frame = Frame::none()
            .fill(p.sidebar_bg)
            .inner_margin(Margin::symmetric(10.0, 12.0));
        egui::SidePanel::left("folders")
            .resizable(true)
            .default_width(235.0)
            .width_range(160.0..=340.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("ClonNotes")
                        .font(theme::bold(18.0))
                        .color(p.text),
                );
                ui.add_space(8.0);

                egui::TopBottomPanel::bottom("folders_bottom")
                    .frame(Frame::none().inner_margin(Margin::symmetric(0.0, 6.0)))
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        if let Some(name) = &mut self.new_folder {
                            let result =
                                inline_edit(ui, name, "Nombre de la carpeta", &mut self.focus_inline);
                            match result {
                                Some(true) => {
                                    let n = name.trim().to_string();
                                    if !n.is_empty() {
                                        actions.push(Action::NewFolder(n));
                                    }
                                    self.new_folder = None;
                                }
                                Some(false) => self.new_folder = None,
                                None => {}
                            }
                        } else {
                            ui.horizontal(|ui| {
                                if ui.button("+  Nueva carpeta").clicked() {
                                    self.new_folder = Some(String::new());
                                    self.focus_inline = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let current = self.store.theme;
                                    ui.menu_button("🌙", |ui| {
                                        for mode in ThemeMode::ALL {
                                            if ui.radio(current == mode, mode.label()).clicked() {
                                                actions.push(Action::SetTheme(mode));
                                                ui.close_menu();
                                            }
                                        }
                                    })
                                    .response
                                    .on_hover_text("Tema (Ctrl+Shift+D alterna claro/oscuro)");
                                });
                            });
                        }
                    });

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        section_label(ui, "CARPETAS");
                        let active = self.store.notes.iter().filter(|n| n.deleted.is_none());
                        if sidebar_row(ui, "📁  Todas las notas", active.count(), self.view == View::All)
                            .clicked()
                        {
                            actions.push(Action::SelectView(View::All));
                        }

                        let mut start_rename = None;
                        for f in &self.store.folders {
                            if let Some((rid, name)) = &mut self.renaming {
                                if *rid == f.id {
                                    let id = *rid;
                                    match inline_edit(ui, name, "Nombre", &mut self.focus_inline) {
                                        Some(true) => {
                                            let n = name.trim().to_string();
                                            if !n.is_empty() {
                                                actions.push(Action::RenameFolder(id, n));
                                            }
                                            self.renaming = None;
                                        }
                                        Some(false) => self.renaming = None,
                                        None => {}
                                    }
                                    continue;
                                }
                            }

                            let count = self
                                .store
                                .notes
                                .iter()
                                .filter(|n| n.deleted.is_none() && n.folder == f.id)
                                .count();
                            let label = format!("📁  {}", f.name);
                            let resp =
                                sidebar_row(ui, &label, count, self.view == View::Folder(f.id));
                            if resp.clicked() {
                                actions.push(Action::SelectView(View::Folder(f.id)));
                            }
                            if resp.double_clicked() {
                                start_rename = Some((f.id, f.name.clone()));
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Renombrar").clicked() {
                                    start_rename = Some((f.id, f.name.clone()));
                                    ui.close_menu();
                                }
                                let del = ui
                                    .add_enabled(f.id != DEFAULT_FOLDER, Button::new("Eliminar carpeta"))
                                    .on_hover_text("Sus notas pasan a Eliminadas recientemente");
                                if del.clicked() {
                                    actions.push(Action::DeleteFolder(f.id));
                                    ui.close_menu();
                                }
                            });
                        }
                        if start_rename.is_some() {
                            self.renaming = start_rename;
                            self.focus_inline = true;
                        }

                        ui.add_space(10.0);
                        let trash = self.store.notes.iter().filter(|n| n.deleted.is_some());
                        if sidebar_row(
                            ui,
                            "🗑  Eliminadas recientemente",
                            trash.count(),
                            self.view == View::Deleted,
                        )
                        .clicked()
                        {
                            actions.push(Action::SelectView(View::Deleted));
                        }
                    });
            });
    }

    fn list_panel(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let p = theme::of_ctx(ctx);
        let frame = Frame::none()
            .fill(p.list_bg)
            .inner_margin(Margin::symmetric(10.0, 12.0));
        let title = match self.view {
            View::All => "Todas las notas".to_string(),
            View::Deleted => "Eliminadas recientemente".to_string(),
            View::Folder(id) => self
                .store
                .folders
                .iter()
                .find(|f| f.id == id)
                .map_or_else(String::new, |f| f.name.clone()),
        };

        egui::SidePanel::left("list")
            .resizable(true)
            .default_width(300.0)
            .width_range(230.0..=480.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).font(theme::bold(18.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.view == View::Deleted {
                            let any = self.store.notes.iter().any(|n| n.deleted.is_some());
                            if ui.add_enabled(any, Button::new("Vaciar")).clicked() {
                                actions.push(Action::EmptyTrash);
                            }
                        } else if ui
                            .button(RichText::new("✏").size(16.0))
                            .on_hover_text("Nueva nota (Ctrl+N)")
                            .clicked()
                        {
                            actions.push(Action::NewNote);
                        }
                    });
                });
                ui.add_space(4.0);

                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("🔍  Buscar  (Ctrl+F)")
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.focus_search) {
                    search.request_focus();
                }
                if self.view == View::Deleted {
                    ui.label(
                        RichText::new(format!(
                            "Las notas se borran definitivamente tras {TRASH_DAYS} días."
                        ))
                        .size(12.0)
                        .color(p.weak),
                    );
                }
                ui.add_space(6.0);

                if let Some(msg) = &self.status {
                    let mut close = false;
                    egui::TopBottomPanel::bottom("list_status")
                        .frame(Frame::none().inner_margin(Margin::symmetric(0.0, 6.0)))
                        .show_inside(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(msg).size(12.0).color(p.error));
                                close = ui.small_button("✖").clicked();
                            });
                        });
                    if close {
                        self.status = None;
                    }
                }

                let ids = visible_notes(&self.store, self.view, &self.search);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if ids.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                let msg = if self.search.trim().is_empty() {
                                    "No hay notas"
                                } else {
                                    "Sin resultados"
                                };
                                ui.label(RichText::new(msg).color(p.weak));
                            });
                            return;
                        }

                        let sections = self.view != View::Deleted
                            && ids
                                .iter()
                                .any(|&id| self.store.note(id).is_some_and(|n| n.pinned));
                        let mut last_pinned = None;
                        for &id in &ids {
                            let Some(note) = self.store.note(id) else { continue };
                            if sections && last_pinned != Some(note.pinned) {
                                section_label(ui, if note.pinned { "FIJADAS" } else { "NOTAS" });
                                last_pinned = Some(note.pinned);
                            }
                            let resp = note_row(ui, note, self.selected == Some(id));
                            if resp.clicked() {
                                actions.push(Action::SelectNote(id));
                            }
                            resp.context_menu(|ui| note_menu(ui, note, &self.store.folders, actions));
                        }
                    });
            });
    }

    fn editor_panel(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let p = theme::of_ctx(ctx);
        let frame = Frame::none()
            .fill(p.editor_bg)
            .inner_margin(Margin::symmetric(32.0, 12.0));
        let mut pending = self.pending_format.take();
        let shortcut = crate::images::take_paste();
        let mut paste = false;
        let mut pasted = false;
        let mut edited = false;
        let selected = self.selected;
        let store = &mut self.store;

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let Some(note) = selected.and_then(|id| store.notes.iter_mut().find(|n| n.id == id))
            else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Selecciona una nota o crea una nueva con Ctrl+N")
                            .color(p.weak),
                    );
                });
                return;
            };
            let deleted = note.deleted.is_some();
            let editor_id = editor::editor_id(note.id);

            // Barra de herramientas (de derecha a izquierda).
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if deleted {
                        if ui.button("Eliminar definitivamente").clicked() {
                            actions.push(Action::PurgeNote(note.id));
                        }
                        if ui.button("↺  Recuperar").clicked() {
                            actions.push(Action::RestoreNote(note.id));
                        }
                    } else {
                        if ui.button("🗑  Eliminar").clicked() {
                            actions.push(Action::DeleteNote(note.id));
                        }
                        let pin = if note.pinned { "📌  Desfijar" } else { "📌  Fijar" };
                        if ui.button(pin).clicked() {
                            actions.push(Action::TogglePin(note.id));
                        }
                        paste = ui.button("Pegar imagen").on_hover_text("Pegar del portapapeles (Ctrl+V en Windows)").clicked();
                        if ui
                            .button("✔  Casilla")
                            .on_hover_text("Convierte la línea en casilla (Ctrl+Shift+L)")
                            .clicked()
                        {
                            pending = Some(Format::Checkbox);
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new("I").italics().size(16.0))
                            .on_hover_text("Cursiva (Ctrl+I)")
                            .clicked()
                        {
                            pending = Some(Format::Italic);
                        }
                        if ui
                            .button(RichText::new("B").font(theme::bold(16.0)))
                            .on_hover_text("Negrita (Ctrl+B)")
                            .clicked()
                        {
                            pending = Some(Format::Bold);
                        }
                    }
                });
            });

            if !deleted && (paste || (shortcut && ui.memory(|m| m.has_focus(editor_id)))) {
                match crate::images::read_clipboard() {
                    Ok(png) => {
                        let mut state = egui::TextEdit::load_state(ctx, editor_id).unwrap_or_default();
                        let end = note.body.chars().count();
                        let (a,b) = state.cursor.char_range().map_or((end,end), |r| (r.primary.index,r.secondary.index));
                        let next = crate::images::insert(note, png, a, b);
                        set_cursor(&mut state, next);
                        state.store(ctx,editor_id);
                        pasted = true;
                        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
                        ui.memory_mut(|m| m.request_focus(editor_id));
                        edited = true;
                    }
                    Err(arboard::Error::ContentNotAvailable) if !paste => {}
                    Err(e) => self.status = Some(format!("No se pudo pegar la imagen. {e}")),
                }
            }

            if let Some(format) = pending.filter(|_| !deleted) {
                let mut state = egui::TextEdit::load_state(ui.ctx(), editor_id).unwrap_or_default();
                let end = note.body.chars().count();
                let (cursor, anchor) = state
                    .cursor
                    .char_range()
                    .map_or((end, end), |r| (r.primary.index, r.secondary.index));
                match format {
                    Format::Checkbox => {
                        let new_cursor = editor::toggle_checkbox(&mut note.body, cursor);
                        set_cursor(&mut state, new_cursor);
                    }
                    Format::Bold | Format::Italic => {
                        let marker = if matches!(format, Format::Bold) { "**" } else { "*" };
                        let (a, b) = editor::toggle_wrap(&mut note.body, (anchor, cursor), marker);
                        set_selection(&mut state, a, b);
                    }
                }
                egui::TextEdit::store_state(ui.ctx(), editor_id, state);
                ui.memory_mut(|m| m.request_focus(editor_id));
                note.modified = Local::now();
                edited = true;
            }

            ui.add_space(2.0);
            ui.vertical_centered(|ui| {
                let date = if let Some(d) = note.deleted {
                    format!("Eliminada el {} · recupérala para editarla", model::long_date(d))
                } else {
                    model::long_date(note.modified)
                };
                ui.label(RichText::new(date).size(12.0).color(p.weak));
            });
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.gallery.prepare(ui, note);
                    let mut layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
                        let mut job = editor::layout_job(text, theme::of(ui));
                        self.gallery.reserve(&mut job, wrap_width);
                        job.wrap.max_width = wrap_width;
                        ui.fonts(|f| f.layout_job(job))
                    };
                    let mut output = egui::TextEdit::multiline(&mut note.body)
                        .id(editor_id)
                        .frame(false)
                        .interactive(!deleted)
                        .desired_width(f32::INFINITY)
                        .min_size(ui.available_size())
                        .lock_focus(true)
                        .layouter(&mut layouter)
                        .show(ui);

                    let cursor = output.cursor_range.map(|c| c.primary.ccursor.index);
                    if pasted {
                        if let Some(range) = output.cursor_range {
                            let rect = output.galley.pos_from_cursor(&range.primary);
                            ui.scroll_to_rect(rect.translate(output.galley_pos.to_vec2()), None);
                        }
                    }
                    let moved = self.gallery.show(ui, note, &output, &mut self.status);
                    let corrected = if edited || output.response.changed() {
                        crate::images::repair(note, cursor.unwrap_or_default())
                    } else { None };
                    if let Some(next) = moved.or(corrected) {
                        set_cursor(&mut output.state, next);
                        output.state.clone().store(ctx, editor_id);
                        output.response.request_focus();
                        ctx.request_repaint();
                        edited = true;
                    }
                    if edited || output.response.changed() {
                        crate::images::sync(note);
                        note.modified = Local::now();
                    }
                    if output.response.changed() {
                        edited = true;
                        if corrected.is_none() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            if let Some(nc) =
                                cursor.and_then(|c| editor::continue_list(&mut note.body, c))
                            {
                                set_cursor(&mut output.state, nc);
                                output.state.store(ui.ctx(), editor_id);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    if output.response.clicked() && !deleted {
                        if let Some(c) = cursor {
                            if editor::click_checkbox(&mut note.body, c) {
                                note.modified = Local::now();
                                edited = true;
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                });
        });

        if edited {
            self.mark_dirty();
        }
    }
}

impl eframe::App for NotesApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut actions = Vec::new();
        self.shortcuts(ctx, &mut actions);
        self.folders_panel(ctx, &mut actions);
        self.list_panel(ctx, &mut actions);
        self.editor_panel(ctx, &mut actions);
        for action in actions {
            self.apply(ctx, action);
        }
        self.autosave(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.leave_note();
        self.save_now();
    }
}

// ---------- utilidades ----------

/// Notas de la vista actual filtradas por búsqueda: fijadas primero, luego por fecha.
fn visible_notes(store: &Store, view: View, search: &str) -> Vec<Id> {
    let q = search.trim().to_lowercase();
    let mut notes: Vec<&Note> = store
        .notes
        .iter()
        .filter(|n| match view {
            View::All => n.deleted.is_none(),
            View::Folder(f) => n.deleted.is_none() && n.folder == f,
            View::Deleted => n.deleted.is_some(),
        })
        .filter(|n| q.is_empty() || n.body.to_lowercase().contains(&q))
        .collect();
    let pins = view != View::Deleted;
    notes.sort_by(|a, b| {
        (pins && b.pinned)
            .cmp(&(pins && a.pinned))
            .then(b.modified.cmp(&a.modified))
    });
    notes.into_iter().map(|n| n.id).collect()
}

fn set_cursor(state: &mut egui::text_edit::TextEditState, idx: usize) {
    set_selection(state, idx, idx);
}

fn set_selection(state: &mut egui::text_edit::TextEditState, from: usize, to: usize) {
    use egui::text::{CCursor, CCursorRange};
    state
        .cursor
        .set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
}

/// Campo de texto en línea. Some(true) = confirmar, Some(false) = cancelar.
fn inline_edit(ui: &mut egui::Ui, text: &mut String, hint: &str, focus: &mut bool) -> Option<bool> {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    if std::mem::take(focus) {
        r.request_focus();
    }
    if r.lost_focus() {
        Some(!ui.input(|i| i.key_pressed(Key::Escape)))
    } else {
        None
    }
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    let p = theme::of(ui);
    ui.add_space(6.0);
    ui.label(RichText::new(text).font(theme::bold(11.0)).color(p.weak));
}

fn row_background(ui: &egui::Ui, rect: egui::Rect, resp: &Response, selected: bool, radius: f32) {
    let p = theme::of(ui);
    if selected {
        ui.painter().rect_filled(rect, radius, p.select_bg);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, radius, p.hover_bg);
    }
}

fn sidebar_row(ui: &mut egui::Ui, label: &str, count: usize, selected: bool) -> Response {
    let p = theme::of(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    row_background(ui, rect, &resp, selected, 6.0);
    let painter = ui.painter_at(rect);
    let count_rect = painter.text(
        rect.right_center() - Vec2::new(10.0, 0.0),
        Align2::RIGHT_CENTER,
        count.to_string(),
        theme::regular(13.0),
        p.weak,
    );
    // Recortar el nombre para que no pise el contador.
    let label_clip = rect.with_max_x(count_rect.left() - 6.0);
    ui.painter_at(label_clip).text(
        rect.left_center() + Vec2::new(10.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        theme::regular(14.0),
        p.text,
    );
    resp
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max).collect();
        t.push('…');
        t
    }
}

fn note_row(ui: &mut egui::Ui, note: &Note, selected: bool) -> Response {
    let p = theme::of(ui);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::click());
    row_background(ui, rect, &resp, selected, 8.0);
    let painter = ui.painter_at(rect.shrink2(Vec2::new(12.0, 0.0)));
    let x = rect.left() + 12.0;

    painter.text(
        Pos2::new(x, rect.top() + 10.0),
        Align2::LEFT_TOP,
        truncate(&note.title(), 60),
        theme::bold(14.0),
        p.text,
    );
    let date_rect = painter.text(
        Pos2::new(x, rect.top() + 33.0),
        Align2::LEFT_TOP,
        model::short_date(note.modified),
        theme::bold(12.5),
        p.text_secondary,
    );
    painter.text(
        Pos2::new(date_rect.right() + 8.0, rect.top() + 33.0),
        Align2::LEFT_TOP,
        truncate(&note.preview(), 80),
        theme::regular(12.5),
        p.weak,
    );
    if !selected {
        ui.painter().hline(
            (rect.left() + 12.0)..=(rect.right() - 12.0),
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, p.border),
        );
    }
    resp
}

fn note_menu(ui: &mut egui::Ui, note: &Note, folders: &[Folder], actions: &mut Vec<Action>) {
    if note.deleted.is_some() {
        if ui.button("Recuperar").clicked() {
            actions.push(Action::RestoreNote(note.id));
            ui.close_menu();
        }
        if ui.button("Eliminar definitivamente").clicked() {
            actions.push(Action::PurgeNote(note.id));
            ui.close_menu();
        }
        return;
    }
    let pin = if note.pinned { "Quitar fijación" } else { "Fijar nota" };
    if ui.button(pin).clicked() {
        actions.push(Action::TogglePin(note.id));
        ui.close_menu();
    }
    ui.menu_button("Mover a", |ui| {
        for f in folders {
            if ui
                .add_enabled(f.id != note.folder, Button::new(&f.name))
                .clicked()
            {
                actions.push(Action::MoveNote(note.id, f.id));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    if ui.button("Eliminar").clicked() {
        actions.push(Action::DeleteNote(note.id));
        ui.close_menu();
    }
}
