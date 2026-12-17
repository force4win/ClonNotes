use crate::model::{Id, Note};
use arboard::{Clipboard, Error, ImageData};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use image::ImageEncoder;

thread_local! {
    static PASTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// egui-winit 0.29 consume Ctrl+V incluso si no encuentra texto.
#[cfg(windows)]
pub fn observe_paste(ptr: *const std::ffi::c_void) -> bool {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_V},
        WindowsAndMessaging::{MSG, WM_KEYDOWN},
    };
    // SAFETY: winit proporciona un MSG válido durante la llamada al hook.
    unsafe {
        let msg = &*ptr.cast::<MSG>();
        if msg.message == WM_KEYDOWN
            && msg.wParam == VK_V as usize
            && msg.lParam & (1 << 30) == 0
            && GetKeyState(VK_CONTROL as i32) < 0
        {
            PASTE.set(true);
        }
    }
    false
}

pub fn take_paste() -> bool {
    PASTE.replace(false)
}

pub fn read_clipboard() -> Result<String, Error> {
    encode(Clipboard::new()?.get_image()?)
}

fn encode(img: ImageData<'_>) -> Result<String, Error> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &img.bytes,
            img.width as u32,
            img.height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| Error::ConversionFailure)?;
    Ok(STANDARD.encode(bytes))
}

fn decode(data: &str) -> Result<ImageData<'static>, Error> {
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| Error::ConversionFailure)?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|_| Error::ConversionFailure)?
        .into_rgba8();
    Ok(ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: img.into_raw().into(),
    })
}

// Cada carácter de uso privado representa una imagen de esta nota.
// Los índices se mantienen estables incluso al deshacer un borrado.
fn marker(index: usize) -> char {
    char::from_u32(0xf0000 + index as u32).unwrap()
}
fn index_of(c: char) -> Option<usize> {
    ('\u{f0000}'..='\u{ffffd}')
        .contains(&c)
        .then(|| c as usize - 0xf0000)
}
pub fn line_index(line: &str) -> Option<usize> {
    if line.len() != 4 {
        return None;
    }
    index_of(line.chars().next()?)
}

pub fn migrate(note: &mut Note) {
    if !note.body.chars().any(|c| index_of(c).is_some()) {
        for (index, data) in note.images.iter().enumerate() {
            if data.is_empty() {
                continue;
            }
            if !note.body.is_empty() && !note.body.ends_with('\n') {
                note.body.push('\n');
            }
            note.body.push(marker(index));
            note.body.push('\n');
        }
    }
}

pub fn insert(note: &mut Note, png: String, a: usize, b: usize) -> usize {
    let start = crate::editor::char_to_byte(&note.body, a.min(b));
    let end = crate::editor::char_to_byte(&note.body, a.max(b));
    let mut block = String::new();
    if start > 0 && !note.body[..start].ends_with('\n') {
        block.push('\n');
    }
    block.push(marker(note.images.len()));
    note.images.push(png);
    block.push('\n');
    let next = note.body[..start].chars().count() + block.chars().count();
    note.body.replace_range(start..end, &block);
    next
}

pub fn sync(note: &mut Note) {
    let used: std::collections::HashSet<_> = note.body.chars().filter_map(index_of).collect();
    for (i, data) in note.images.iter_mut().enumerate() {
        if used.contains(&i) {
            if let Some(original) = note.removed_images.remove(&i) {
                *data = original;
            }
        } else if !data.is_empty() {
            note.removed_images.insert(i, std::mem::take(data));
        }
    }
}

// Al borrar un salto o escribir junto a una imagen, mantener su línea propia.
pub fn repair(note: &mut Note, cursor: usize) -> Option<usize> {
    if note.images.is_empty() {
        return None;
    }
    let mut next = cursor;
    let mut result = String::new();
    let mut after = false;
    for (i, c) in note.body.chars().enumerate() {
        let image = index_of(c).is_some_and(|n| n < note.images.len());
        if (after && c != '\n') || (image && !result.is_empty() && !result.ends_with('\n')) {
            result.push('\n');
            if i < cursor || (after && i == cursor) {
                next += 1;
            }
        }
        result.push(c);
        after = image;
    }
    if after {
        result.push('\n');
    }
    if result == note.body {
        return None;
    }
    note.body = result;
    Some(next)
}

fn change_line(body: &mut String, line: usize, delta: i32) -> usize {
    let mut lines: Vec<_> = body.split('\n').collect();
    let target = line
        .saturating_add_signed(delta as isize)
        .min(lines.len() - 1);
    if delta == 0 {
        lines.remove(line);
    } else {
        lines.swap(line, target);
    }
    let next = lines
        .iter()
        .take(target + usize::from(delta != 0))
        .map(|l| l.chars().count() + 1)
        .sum();
    *body = lines.join("\n");
    if body.lines().last().and_then(line_index).is_some() && !body.ends_with('\n') {
        body.push('\n');
    }
    next
}

// Las posiciones de egui cuentan caracteres, no bytes. El destino se calcula
// antes de retirar la imagen, incluso cuando se suelta en una fila ajustada.
fn relocate(body: &mut String, source: usize, target: usize) -> usize {
    let start = crate::editor::char_to_byte(body, source);
    let end = crate::editor::char_to_byte(body, source + 2);
    let at = crate::editor::char_to_byte(body, target);
    let block = body[start..end].to_owned();
    if !block.ends_with('\n') || line_index(block.trim_end()).is_none() {
        return source;
    }
    if (start..=end).contains(&at) {
        return source + 2;
    }
    body.replace_range(start..end, "");
    let at = if at > end { at - block.len() } else { at };
    let mut insertion = String::new();
    if at > 0 && !body[..at].ends_with('\n') {
        insertion.push('\n');
    }
    insertion.push_str(&block);
    let next = body[..at].chars().count() + insertion.chars().count();
    body.insert_str(at, &insertion);
    next
}

fn drop_position(out: &egui::text_edit::TextEditOutput, y: f32) -> (usize, f32) {
    let mut index = 0;
    let mut guide = out.galley_pos.y;
    for row in &out.galley.rows {
        if y < out.galley_pos.y + row.rect.center().y {
            return (index, out.galley_pos.y + row.rect.top());
        }
        index += row.glyphs.len() + usize::from(row.ends_with_newline);
        guide = out.galley_pos.y + row.rect.bottom();
    }
    (index, guide)
}

#[derive(Default)]
pub struct Gallery {
    note: Option<Id>,
    textures: Vec<Option<egui::TextureHandle>>,
}

impl Gallery {
    pub fn prepare(&mut self, ui: &egui::Ui, note: &Note) {
        if self.note != Some(note.id) {
            self.note = Some(note.id);
            self.textures.clear();
        }
        for (index, png) in note.images.iter().enumerate() {
            if index == self.textures.len() {
                self.textures.push(None);
            }
            if png.is_empty() {
                self.textures[index] = None;
            } else if self.textures[index].is_none() {
                self.textures[index] = decode(png).ok().map(|img| {
                    let mut preview = image::RgbaImage::from_raw(
                        img.width as u32,
                        img.height as u32,
                        img.bytes.into_owned(),
                    )
                    .unwrap();
                    let limit = ui.input(|i| i.max_texture_side).min(1600) as u32;
                    if preview.width().max(preview.height()) > limit {
                        preview = image::DynamicImage::ImageRgba8(preview)
                            .thumbnail(limit, limit)
                            .into_rgba8();
                    }
                    let color = egui::ColorImage::from_rgba_unmultiplied(
                        [preview.width() as usize, preview.height() as usize],
                        &preview,
                    );
                    ui.ctx().load_texture("Imagen", color, Default::default())
                });
            }
        }
    }

    fn size(&self, i: usize, width: f32) -> egui::Vec2 {
        let raw = self
            .textures
            .get(i)
            .and_then(Option::as_ref)
            .map_or(egui::vec2(140., 30.), |t| t.size_vec2());
        raw * ((width * 0.9).max(1.) / raw.x).min(480. / raw.y).min(1.)
    }

    pub fn reserve(&self, job: &mut egui::text::LayoutJob, width: f32) {
        for section in &mut job.sections {
            if let Some(i) = line_index(&job.text[section.byte_range.clone()]) {
                section.format.line_height = Some(self.size(i, width).y + 40.);
            }
        }
    }

    pub fn show(
        &self,
        ui: &mut egui::Ui,
        note: &mut Note,
        out: &egui::text_edit::TextEditOutput,
        status: &mut Option<String>,
    ) -> Option<usize> {
        if note.images.is_empty() {
            return None;
        }
        let mut line = 0;
        let mut action = None;
        let mut drop = None;
        let mut offset = 0;
        let width = out.galley.job.wrap.max_width;
        for row in &out.galley.rows {
            let source = offset;
            offset += row.glyphs.len() + usize::from(row.ends_with_newline);
            let current = line;
            line += usize::from(row.ends_with_newline);
            let Some(i) = row.glyphs.first().and_then(|g| index_of(g.chr)) else {
                continue;
            };
            if row.glyphs.len() != 1 || i >= note.images.len() {
                continue;
            }
            let pos = out.galley_pos + row.rect.min.to_vec2();
            let size = self.size(i, width);
            let travel = (width - size.x).max(0.);
            let x = note
                .image_offsets
                .get(&i)
                .copied()
                .unwrap_or_default()
                .clamp(0., 1.)
                * travel;
            let rect = egui::Rect::from_min_size(pos + egui::vec2(x, 0.), size);
            if note.deleted.is_none() {
                let drag = ui
                    .interact(
                        rect,
                        ui.id().with(("image_drag", note.id, current)),
                        egui::Sense::drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text("Arrastra para mover la imagen");
                if drag.dragged() || drag.drag_stopped() {
                    if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
                        let clip = ui.clip_rect();
                        let origin = ui
                            .input(|input| input.pointer.press_origin())
                            .or_else(|| ui.data(|d| d.get_temp::<egui::Pos2>(drag.id)))
                            .unwrap_or(pointer);
                        ui.data_mut(|d| d.insert_temp(drag.id, origin));
                        let left = (x + pointer.x - origin.x).clamp(0., travel);
                        if clip.contains(pointer) {
                            let (target, y) = drop_position(out, pointer.y);
                            if drag.drag_stopped() {
                                drop = Some((i, source, target, left / travel.max(1.)));
                            } else {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                let painter = ui
                                    .ctx()
                                    .layer_painter(egui::LayerId::new(
                                        egui::Order::Tooltip,
                                        drag.id,
                                    ))
                                    .with_clip_rect(clip);
                                let color = ui.visuals().selection.stroke.color;
                                let a = egui::pos2(pos.x + left, y);
                                painter.line_segment(
                                    [a, a + egui::vec2(size.x, 0.)],
                                    egui::Stroke::new(3_f32, color),
                                );
                                if let Some(tex) = &self.textures[i] {
                                    let preview = egui::Rect::from_min_size(
                                        pointer + egui::vec2(10., 10.),
                                        size * (130. / size.max_elem()).min(1.),
                                    );
                                    painter.image(
                                        tex.id(),
                                        preview,
                                        egui::Rect::from_min_max(
                                            egui::Pos2::ZERO,
                                            egui::pos2(1., 1.),
                                        ),
                                        egui::Color32::from_white_alpha(190),
                                    );
                                }
                                if pointer.y < clip.top() + 30. || pointer.y > clip.bottom() - 30. {
                                    ui.scroll_with_delta(egui::vec2(
                                        0.,
                                        if pointer.y < clip.center().y {
                                            10.
                                        } else {
                                            -10.
                                        },
                                    ));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    }
                }
            }
            if let Some(tex) = &self.textures[i] {
                egui::Image::new(tex).paint_at(ui, rect);
            } else {
                ui.painter().text(
                    pos,
                    egui::Align2::LEFT_TOP,
                    "Imagen no disponible",
                    egui::FontId::default(),
                    ui.visuals().text_color(),
                );
            }
            let bar = egui::Rect::from_min_size(
                pos + egui::vec2(0., size.y + 4.),
                egui::vec2(width, 28.),
            );
            ui.push_id((note.id, current), |ui| {
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar), |ui| {
                    ui.horizontal(|ui| {
                        if note.deleted.is_none() {
                            if ui
                                .add_enabled(current > 0, egui::Button::new("Subir"))
                                .clicked()
                            {
                                action = Some((current, -1));
                            }
                            if ui
                                .add_enabled(row.ends_with_newline, egui::Button::new("Bajar"))
                                .clicked()
                            {
                                action = Some((current, 1));
                            }
                        }
                        if ui.button("Copiar").clicked() {
                            if let Err(e) = decode(&note.images[i])
                                .and_then(|img| Clipboard::new()?.set_image(img))
                            {
                                *status = Some(format!("No se pudo copiar la imagen. {e}"));
                            }
                        }
                        if note.deleted.is_none() && ui.button("Quitar").clicked() {
                            action = Some((current, 0));
                        }
                    })
                })
            });
        }
        if let Some((i, source, target, fraction)) = drop {
            note.image_offsets.insert(i, fraction);
            return Some(relocate(&mut note.body, source, target));
        }
        action.map(|(line, delta)| change_line(&mut note.body, line, delta))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Store;

    #[test]
    fn drag_image_between_rows_and_save_offset() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut note = Store::default().notes.remove(0);
        note.body = format!("Antes\n{}\nDespu\u{e9}s", marker(0));
        note.images = vec!["test".into()];
        let gallery = Gallery {
            note: Some(note.id),
            textures: vec![None],
        };
        let mut origin = egui::Pos2::ZERO;
        let mut frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let out = egui::TextEdit::multiline(&mut note.body)
                            .desired_width(500.)
                            .layouter(&mut |ui, text, width| {
                                let mut job = crate::editor::layout_job(text, crate::theme::of(ui));
                                job.wrap.max_width = width;
                                gallery.reserve(&mut job, width);
                                ui.fonts(|f| f.layout_job(job))
                            })
                            .show(ui);
                        origin = out.galley_pos;
                        gallery.show(ui, &mut note, &out, &mut None);
                    });
                },
            );
            origin
        };
        let pos = frame(vec![]);
        let start = pos + egui::vec2(15., 40.);
        let end = pos + egui::vec2(125., 2.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
        frame(vec![egui::Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        let saved: Note = serde_json::from_str(&serde_json::to_string(&note).unwrap()).unwrap();
        assert_eq!(saved.body, format!("{}\nAntes\nDespu\u{e9}s", marker(0)));
        assert!(saved.image_offsets[&0] > 0.);
    }

    #[test]
    fn drag_down_to_wrapped_text() {
        let mut body = format!("{}\nA\u{f1}o largo", marker(0));
        assert_eq!(relocate(&mut body, 0, 6), 7);
        assert_eq!(body, format!("A\u{f1}o \n{}\nlargo", marker(0)));
    }

    #[test]
    fn insert_move_delete_and_restore() {
        let mut note = Store::default().notes.remove(0);
        note.body = "A\u{f1}o final".into();
        let next = insert(&mut note, "png".into(), 4, 3);
        let m = marker(0);
        assert_eq!(note.body, format!("A\u{f1}o\n{m}\nfinal"));
        assert_eq!(next, 6);
        note.body
            .insert(crate::editor::char_to_byte(&note.body, next), '!');
        change_line(&mut note.body, 1, -1);
        assert_eq!(note.body, format!("{m}\nA\u{f1}o\n!final"));
        assert_eq!(note.title(), "A\u{f1}o");
        change_line(&mut note.body, 0, 1);
        let before = note.body.clone();
        change_line(&mut note.body, 1, 0);
        sync(&mut note);
        assert_eq!(note.body, "A\u{f1}o\n!final");
        assert!(!serde_json::to_string(&note).unwrap().contains("png"));
        note.body = before;
        sync(&mut note);
        assert_eq!(note.images[0], "png");
    }

    #[test]
    fn legacy_images_get_distinct_rows() {
        let mut note = Store::default().notes.remove(0);
        note.body = "Antes".into();
        note.images = vec!["a".into(), "b".into()];
        migrate(&mut note);
        migrate(&mut note);
        assert_eq!(note.body, format!("Antes\n{}\n{}\n", marker(0), marker(1)));
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            let mut job = crate::editor::layout_job(&note.body, &crate::theme::LIGHT);
            Gallery::default().reserve(&mut job, 300.);
            let galley = ctx.fonts(|f| f.layout_job(job));
            assert_eq!(galley.rows.len(), 4);
            assert_eq!(galley.rows[1].glyphs[0].chr, marker(0));
            assert!(galley.rows[1].rect.height() >= 70.);
            assert!(galley.rows[3].rect.height() < 40.);
        });
    }

    #[test]
    fn image_only_note_round_trip() {
        let old = serde_json::to_string(&Store::default()).unwrap();
        assert!(!old.contains("\"images\""));
        let mut store: Store = serde_json::from_str(&old).unwrap();
        let note = &mut store.notes[0];
        note.body.clear();
        assert!(note.is_blank());
        let pixels = [20, 80, 130, 128, 10, 0, 255, 255];
        note.images.push(
            encode(ImageData {
                width: 2,
                height: 1,
                bytes: pixels.as_slice().into(),
            })
            .unwrap(),
        );
        let restored: Store =
            serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        let note = &restored.notes[0];
        assert!(!note.is_blank());
        assert_eq!(note.title(), "Imagen");
        let img = decode(&note.images[0]).unwrap();
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(img.bytes.as_ref(), pixels);
        assert!(decode("invalid").is_err());
    }
}
