//! Formato visual del editor y edición de casillas/listas.
//!
//! Las notas se guardan como texto plano con marcas ligeras:
//! `- [ ] ` casilla, `- [x] ` casilla marcada, `- ` / `• ` viñeta, `# ` encabezado,
//! `**negrita**` y `*cursiva*`.

use eframe::egui::{self, text::LayoutJob, Color32, Stroke, TextFormat};

use crate::markup;
use crate::model::Id;
use crate::theme::{self, Palette};

pub const UNCHECKED: &str = "- [ ] ";
const CHECKBOX_LEN: usize = 6; // bytes y caracteres (todo ASCII)

pub fn editor_id(note: Id) -> egui::Id {
    egui::Id::new(("editor", note))
}

fn is_checked(line: &str) -> bool {
    line.starts_with("- [x] ") || line.starts_with("- [X] ")
}

fn is_checkbox(line: &str) -> bool {
    line.starts_with(UNCHECKED) || is_checked(line)
}

/// Estilo base de un tramo de línea, antes del formato en línea.
#[derive(Clone, Copy)]
struct Base {
    size: f32,
    bold: bool,
    color: Color32,
    strike: bool,
}

impl Base {
    fn new(size: f32, bold: bool, color: Color32) -> Self {
        Self { size, bold, color, strike: false }
    }

    fn format(self, bold: bool, italic: bool, color: Color32) -> TextFormat {
        let font = if self.bold || bold { theme::bold(self.size) } else { theme::regular(self.size) };
        TextFormat {
            font_id: font,
            color,
            italics: italic,
            strikethrough: if self.strike { Stroke::new(1.0_f32, self.color) } else { Stroke::NONE },
            ..Default::default()
        }
    }
}

/// Añade `s` aplicando **negrita** y *cursiva*; las marcas se ven atenuadas.
fn append_inline(job: &mut LayoutJob, s: &str, base: Base, p: &Palette) {
    for sp in markup::parse_inline(s) {
        let fmt = if sp.marker {
            base.format(false, false, p.weak)
        } else {
            base.format(sp.bold, sp.italic, base.color)
        };
        job.append(&s[sp.range], 0.0, fmt);
    }
}

/// Construye el formato del texto: título, encabezados, casillas, viñetas,
/// negrita y cursiva.
pub fn layout_job(text: &str, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal = Base::new(16.0, false, p.text);
    if text.is_empty() {
        job.append("", 0.0, normal.format(false, false, p.text));
        return job;
    }

    let mut title_done = false;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);

        if crate::images::line_index(content).is_some() {
            job.append(content, 0.0, normal.format(false, false, Color32::TRANSPARENT));
            job.append(&line[content.len()..], 0.0, normal.format(false, false, p.text));
            continue;
        }
        if !title_done && !content.trim().is_empty() {
            title_done = true;
            append_inline(&mut job, line, Base::new(26.0, true, p.text), p);
            continue;
        }

        let (prefix, prefix_base, rest_base) = if let Some(level) = heading_level(content) {
            let size = [22.0, 19.0, 17.0][level - 1];
            (level + 1, Base::new(size, true, p.weak), Base::new(size, true, p.text))
        } else if is_checked(content) {
            let mut done = Base::new(16.0, false, p.weak);
            done.strike = true;
            (CHECKBOX_LEN, Base::new(16.0, true, p.accent), done)
        } else if content.starts_with(UNCHECKED) {
            (CHECKBOX_LEN, Base::new(16.0, true, p.accent), normal)
        } else if content.starts_with("- ") || content.starts_with("• ") {
            let len = if content.starts_with("- ") { 2 } else { "• ".len() };
            (len, Base::new(16.0, true, p.accent), normal)
        } else {
            (0, normal, normal)
        };

        if prefix > 0 {
            job.append(&line[..prefix], 0.0, prefix_base.format(false, false, prefix_base.color));
        }
        append_inline(&mut job, &line[prefix..], rest_base, p);
    }
    job
}

fn heading_level(line: &str) -> Option<usize> {
    if line.starts_with("### ") {
        Some(3)
    } else if line.starts_with("## ") {
        Some(2)
    } else if line.starts_with("# ") {
        Some(1)
    } else {
        None
    }
}

pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map_or(text.len(), |(b, _)| b)
}

fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |i| i + 1)
}

/// Ctrl+Shift+L / botón: línea normal → casilla → marcada → normal.
/// Devuelve la nueva posición del cursor (en caracteres).
pub fn toggle_checkbox(text: &mut String, cursor: usize) -> usize {
    let byte = char_to_byte(text, cursor);
    let start = line_start(text, byte);
    let line = &text[start..];
    if line.starts_with(UNCHECKED) {
        text.replace_range(start + 3..start + 4, "x");
        cursor
    } else if is_checked(line) {
        let start_chars = text[..start].chars().count();
        text.replace_range(start..start + CHECKBOX_LEN, "");
        cursor.saturating_sub(CHECKBOX_LEN).max(start_chars)
    } else {
        text.insert_str(start, UNCHECKED);
        cursor + CHECKBOX_LEN
    }
}

/// Clic sobre la marca `- [ ]` de una línea: alterna marcada/sin marcar.
pub fn click_checkbox(text: &mut String, cursor: usize) -> bool {
    let byte = char_to_byte(text, cursor);
    let start = line_start(text, byte);
    if byte - start >= CHECKBOX_LEN || !is_checkbox(&text[start..]) {
        return false;
    }
    let mark = if is_checked(&text[start..]) { " " } else { "x" };
    text.replace_range(start + 3..start + 4, mark);
    true
}

/// Tras pulsar Enter: continúa la lista de la línea anterior, o la termina si
/// el elemento anterior quedó vacío. Devuelve el nuevo cursor si cambió algo.
pub fn continue_list(text: &mut String, cursor: usize) -> Option<usize> {
    let byte = char_to_byte(text, cursor);
    if byte == 0 || text.as_bytes()[byte - 1] != b'\n' {
        return None;
    }
    let prev_end = byte - 1;
    let prev_start = line_start(text, prev_end);
    let prev = text[prev_start..prev_end].trim_end_matches('\r');

    let (prefix, prefix_len) = if is_checkbox(prev) {
        (UNCHECKED, CHECKBOX_LEN)
    } else if prev.starts_with("- ") {
        ("- ", 2)
    } else if prev.starts_with("• ") {
        ("• ", "• ".len())
    } else {
        return None;
    };

    if prev[prefix_len..].trim().is_empty() {
        // Elemento vacío: quitarlo y salir de la lista.
        text.replace_range(prev_start..byte, "");
        Some(text[..prev_start].chars().count())
    } else {
        text.insert_str(byte, prefix);
        Some(cursor + prefix.chars().count())
    }
}

/// Ctrl+B / Ctrl+I: envuelve la selección con `marker` (`**` o `*`), o quita
/// el formato si ya lo tenía. Sin selección deja el cursor entre las marcas.
/// Recibe y devuelve la selección (inicio, fin) en caracteres.
pub fn toggle_wrap(text: &mut String, sel: (usize, usize), marker: &str) -> (usize, usize) {
    let lo = char_to_byte(text, sel.0.min(sel.1));
    let hi = char_to_byte(text, sel.0.max(sel.1));
    // Los espacios en los bordes quedan fuera: `**hola **` no sería negrita.
    let inner = &text[lo..hi];
    let sb = lo + (inner.len() - inner.trim_start().len());
    let eb = (hi - (inner.len() - inner.trim_end().len())).max(sb);

    let m = marker.len();
    let bytes = text.as_bytes();
    let before = bytes[..sb].iter().rev().take_while(|&&c| c == b'*').count();
    let after = bytes[eb..].iter().take_while(|&&c| c == b'*').count();
    // `*` cuenta como cursiva solo si la racha es impar (`*x*` o `***x***`).
    let wrapped = if m == 2 {
        before >= 2 && after >= 2
    } else {
        before % 2 == 1 && after % 2 == 1
    };

    let (ns, ne) = if wrapped {
        text.replace_range(eb..eb + m, "");
        text.replace_range(sb - m..sb, "");
        (sb - m, eb - m)
    } else {
        text.insert_str(eb, marker);
        text.insert_str(sb, marker);
        (sb + m, eb + m)
    };
    (text[..ns].chars().count(), text[..ne].chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_cycles() {
        let mut t = String::from("hola\ncomprar pan");
        let c = toggle_checkbox(&mut t, 8);
        assert_eq!(t, "hola\n- [ ] comprar pan");
        assert_eq!(c, 14);
        toggle_checkbox(&mut t, c);
        assert_eq!(t, "hola\n- [x] comprar pan");
        let c = toggle_checkbox(&mut t, c);
        assert_eq!(t, "hola\ncomprar pan");
        assert_eq!(c, 8);
    }

    #[test]
    fn click_toggles_only_on_mark() {
        let mut t = String::from("- [ ] uno");
        assert!(click_checkbox(&mut t, 2));
        assert_eq!(t, "- [x] uno");
        assert!(!click_checkbox(&mut t, 8));
        assert!(click_checkbox(&mut t, 0));
        assert_eq!(t, "- [ ] uno");
    }

    #[test]
    fn enter_continues_and_ends_list() {
        let mut t = String::from("- [x] uno\n");
        let c = continue_list(&mut t, 10).unwrap();
        assert_eq!(t, "- [x] uno\n- [ ] ");
        assert_eq!(c, 16);
        t.push('\n');
        let c = continue_list(&mut t, 17).unwrap();
        assert_eq!(t, "- [x] uno\n");
        assert_eq!(c, 10);
    }

    #[test]
    fn unicode_bullets() {
        let mut t = String::from("ñandú\n• café\n");
        let c = continue_list(&mut t, 13).unwrap();
        assert_eq!(t, "ñandú\n• café\n• ");
        assert_eq!(c, 15);
    }

    #[test]
    fn layout_covers_all_text() {
        let text = "Título\n# Enc\n- [ ] a\n- [x] b\n• c\nfin";
        let job = layout_job(text, &theme::LIGHT);
        assert_eq!(job.text, text);
        let text = "**Título** con *estilo*\n- [x] **hecho** ñ\n# *enc*";
        assert_eq!(layout_job(text, &theme::DARK).text, text);
    }

    #[test]
    fn wrap_and_unwrap() {
        let mut t = String::from("hola mundo");
        let sel = toggle_wrap(&mut t, (5, 10), "**");
        assert_eq!(t, "hola **mundo**");
        assert_eq!(sel, (7, 12));
        let sel = toggle_wrap(&mut t, sel, "*");
        assert_eq!(t, "hola ***mundo***");
        let sel = toggle_wrap(&mut t, sel, "**");
        assert_eq!(t, "hola *mundo*");
        toggle_wrap(&mut t, sel, "*");
        assert_eq!(t, "hola mundo");
    }

    #[test]
    fn wrap_trims_and_empty_selection() {
        let mut t = String::from("café rico ");
        let sel = toggle_wrap(&mut t, (10, 5), "*");
        assert_eq!(t, "café *rico* ");
        assert_eq!(sel, (6, 10));
        let mut t = String::from("ab");
        let sel = toggle_wrap(&mut t, (1, 1), "**");
        assert_eq!(t, "a****b");
        assert_eq!(sel, (3, 3));
        toggle_wrap(&mut t, sel, "**");
        assert_eq!(t, "ab");
    }
}
