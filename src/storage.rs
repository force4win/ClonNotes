use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::model::Store;

pub struct Loaded {
    pub store: Store,
    /// Mensaje para el usuario si algo no fue bien al cargar.
    pub warning: Option<String>,
    /// Falso si no se pudo leer el archivo existente: guardar lo sobrescribiría.
    pub can_save: bool,
}

/// %APPDATA%\ClonNotes\data\notes.json en Windows (equivalente en otros sistemas).
/// La variable de entorno `CLONNOTES_DATA` permite usar otro archivo.
pub fn data_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CLONNOTES_DATA") {
        return PathBuf::from(p);
    }
    directories::ProjectDirs::from("", "", "ClonNotes")
        .map(|d| d.data_dir().join("notes.json"))
        .unwrap_or_else(|| PathBuf::from("notes.json"))
}

pub fn load(path: &Path) -> Loaded {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Loaded {
                store: Store::default(),
                warning: None,
                can_save: true,
            }
        }
        Err(e) => {
            return Loaded {
                store: Store::default(),
                warning: Some(format!(
                    "No se pudo leer {}: {e}. El guardado está desactivado para no perder datos.",
                    path.display()
                )),
                can_save: false,
            }
        }
    };

    match serde_json::from_str::<Store>(&text) {
        Ok(store) => Loaded {
            store,
            warning: None,
            can_save: true,
        },
        Err(e) => {
            // Archivo dañado: lo apartamos antes de empezar de cero.
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let backup = path.with_file_name(format!("notes.corrupt-{stamp}.json"));
            match fs::rename(path, &backup) {
                Ok(()) => Loaded {
                    store: Store::default(),
                    warning: Some(format!(
                        "El archivo de notas estaba dañado ({e}). Copia guardada en {}",
                        backup.display()
                    )),
                    can_save: true,
                },
                Err(re) => Loaded {
                    store: Store::default(),
                    warning: Some(format!(
                        "El archivo de notas está dañado ({e}) y no se pudo respaldar ({re}). \
                         El guardado está desactivado."
                    )),
                    can_save: false,
                },
            }
        }
    }
}

/// Escritura atómica: archivo temporal + rename.
pub fn save(path: &Path, store: &Store) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(store).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)
}
