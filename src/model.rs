use std::collections::HashSet;

use chrono::{DateTime, Datelike, Local};
use serde::{Deserialize, Serialize};

use crate::markup;
use crate::theme::ThemeMode;

pub type Id = u64;

/// Carpeta "Notas": siempre existe y no se puede borrar.
pub const DEFAULT_FOLDER: Id = 1;

/// Días que una nota permanece en "Eliminadas recientemente".
pub const TRASH_DAYS: i64 = 30;

#[derive(Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub folder: Id,
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub image_offsets: std::collections::HashMap<usize, f32>,
    // Conserva los datos para Ctrl+Z sin guardar imágenes quitadas en disco.
    #[serde(skip)]
    pub removed_images: std::collections::HashMap<usize, String>,
    #[serde(default)]
    pub pinned: bool,
    pub created: DateTime<Local>,
    pub modified: DateTime<Local>,
    #[serde(default)]
    pub deleted: Option<DateTime<Local>>,
}

impl Note {
    pub fn is_blank(&self) -> bool {
        self.body.trim().is_empty() && self.images.iter().all(String::is_empty)
    }

    /// Líneas con texto, sin marcas de formato.
    fn text_lines(&self) -> impl Iterator<Item = String> + '_ {
        self.body
            .lines()
            .filter(|l| crate::images::line_index(l).is_none())
            .map(|l| markup::plain(clean_line(l)).trim().to_string())
            .filter(|l| !l.is_empty())
    }

    /// La primera línea con texto es el título.
    pub fn title(&self) -> String {
        self.text_lines()
            .next()
            .unwrap_or_else(|| if self.images.iter().all(String::is_empty) { "Nota nueva" } else { "Imagen" }.into())
    }

    /// La segunda línea con texto sirve de vista previa.
    pub fn preview(&self) -> String {
        self.text_lines()
            .nth(1)
            .unwrap_or_else(|| match self.images.iter().filter(|s| !s.is_empty()).count() {
                0 => "Sin texto adicional".into(),
                1 => "1 imagen".into(),
                n => format!("{n} imágenes"),
            })
    }
}

/// Quita marcas de formato (encabezados, casillas, viñetas) para mostrar texto limpio.
fn clean_line(line: &str) -> &str {
    let mut l = line.trim();
    for prefix in ["- [ ] ", "- [x] ", "- [X] ", "### ", "## ", "# ", "- ", "• "] {
        if let Some(rest) = l.strip_prefix(prefix) {
            l = rest.trim_start();
            break;
        }
    }
    l
}

#[derive(Serialize, Deserialize)]
pub struct Store {
    pub next_id: Id,
    pub folders: Vec<Folder>,
    pub notes: Vec<Note>,
    #[serde(default)]
    pub theme: ThemeMode,
}

impl Default for Store {
    fn default() -> Self {
        let now = Local::now();
        Self {
            next_id: 3,
            folders: vec![Folder {
                id: DEFAULT_FOLDER,
                name: "Notas".into(),
            }],
            notes: vec![Note {
                id: 2,
                folder: DEFAULT_FOLDER,
                body: WELCOME.into(),
                images: Vec::new(),
                image_offsets: Default::default(),
                    removed_images: Default::default(),
                pinned: true,
                created: now,
                modified: now,
                deleted: None,
            }],
            theme: ThemeMode::System,
        }
    }
}

const WELCOME: &str = "Bienvenido a ClonNotes
La primera línea de cada nota es su título.

- [ ] Haz clic en una casilla para marcarla
- [x] Ctrl+Shift+L convierte la línea en casilla
- Las listas continúan solas al pulsar Enter

Usa **negrita** (Ctrl+B) y *cursiva* (Ctrl+I), o ***ambas***.

# Encabezados
Empieza una línea con \"# \" para crear un encabezado.

Atajos: Ctrl+N nueva nota · Ctrl+F buscar · Ctrl+Shift+D modo oscuro
Clic derecho en notas y carpetas para más opciones.";

impl Store {
    pub fn new_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn note(&self, id: Id) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn note_mut(&mut self, id: Id) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    pub fn folder_exists(&self, id: Id) -> bool {
        self.folders.iter().any(|f| f.id == id)
    }

    /// Repara datos inconsistentes y purga la papelera antigua.
    pub fn normalize(&mut self) {
        if !self.folder_exists(DEFAULT_FOLDER) {
            self.folders.insert(
                0,
                Folder {
                    id: DEFAULT_FOLDER,
                    name: "Notas".into(),
                },
            );
        }
        let folder_ids: HashSet<Id> = self.folders.iter().map(|f| f.id).collect();
        for n in &mut self.notes {
            crate::images::migrate(n);
            if !folder_ids.contains(&n.folder) {
                n.folder = DEFAULT_FOLDER;
            }
        }
        let now = Local::now();
        self.notes
            .retain(|n| n.deleted.map_or(true, |d| (now - d).num_days() < TRASH_DAYS));
        let max = self
            .notes
            .iter()
            .map(|n| n.id)
            .chain(folder_ids)
            .max()
            .unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }
}

const MONTHS: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
    "octubre", "noviembre", "diciembre",
];
const WEEKDAYS: [&str; 7] = [
    "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo",
];

/// "16 de diciembre de 2026, 10:32"
pub fn long_date(dt: DateTime<Local>) -> String {
    format!(
        "{} de {} de {}, {}",
        dt.day(),
        MONTHS[dt.month0() as usize],
        dt.year(),
        dt.format("%H:%M")
    )
}

/// Fecha compacta para la lista: hora si es hoy, "Ayer", día de la semana o dd/mm/aa.
pub fn short_date(dt: DateTime<Local>) -> String {
    let days = (Local::now().date_naive() - dt.date_naive()).num_days();
    match days {
        0 => dt.format("%H:%M").to_string(),
        1 => "Ayer".into(),
        2..=6 => WEEKDAYS[dt.weekday().num_days_from_monday() as usize].into(),
        _ => dt.format("%d/%m/%y").to_string(),
    }
}
