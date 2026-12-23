#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod arranque;
mod bps;
mod ips;
mod estado;
mod proyecto;
mod rom;
mod sprites;
mod tablas;
mod text;
mod ui_theme;
mod vista;

use eframe::egui::{self, Align, Color32, Key, Layout, Modifiers, RichText};
use estado::Part;
use proyecto::{Project, SavedEdit, Session};
use rom::{Category, EntryMode, GroupKind, Problem, TextEntry, CAT_GROUPS};
use serde::{Deserialize, Serialize};
use sprites::{SpriteCache, MAX_GALLERY_SPRITES, NPC_PAL_COUNT};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use ui_theme::*;

/// Archivos de la última vez, para continuar con un clic.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Recent {
    rom: Option<PathBuf>,
    patch: Option<PathBuf>,
    session: Option<PathBuf>,
}

struct Toast {
    msg: String,
    color: Color32,
    until: f64,
}

/// Con qué se calculó la lista visible.
type FilterKey = (Category, String, String, bool, bool, bool, u64);

#[derive(PartialEq, Clone, Copy)]
enum Pending {
    ExportBps,
    ExportIps,
    ExportRom,
}

struct App {
    /// Fotograma del arranque y tapa de la ventana, hasta que se enseña.
    #[cfg(windows)]
    start: Option<(u8, Option<arranque::Cover>)>,
    p: Project,
    recent: Recent,
    has_jp_font: bool,

    category: Category,
    search: String,
    zone: String,
    only_edited: bool,
    only_overflow: bool,
    /// Enseñar una sola de las líneas con el mismo texto.
    group_same: bool,
    /// Con quién se dibuja la vista previa: (línea, nombre elegido).
    actor: (usize, u8),
    /// Ventana en que se enseña un texto que sale en las dos: (línea, ventana).
    win: (usize, u8),
    filtered: Vec<usize>,
    filter_key: Option<FilterKey>,
    scroll_to_active: bool,

    active: Option<TextEntry>,
    editor: String,
    /// Texto con el que se abrió la línea: si no coincide, hay cambios sin guardar.
    editor_saved: String,
    drafts: HashMap<usize, String>,
    page: usize,

    sprite_ids: HashMap<String, (usize, usize)>,
    names: HashMap<String, String>,
    sprites: SpriteCache,
    /// Ventana de estado: etiqueta elegida, números grandes y arrastre (etiqueta, posición inicial).
    /// Líneas de otros guiones que se están viendo dentro de la actual.
    linked: Vec<usize>,
    st_sel: usize,
    st_big: bool,
    st_drag: Option<(usize, i32, f32)>,
    /// Última imagen de la ventana.
    st_tex: Option<egui::TextureHandle>,

    session_dirty: bool,
    show_gallery: bool,
    gallery_page: usize,
    gallery_pal: usize,
    show_check: bool,
    pending: Option<Pending>,
    ask_close: bool,
    closing: bool,

    sym_hex: String,
    sym_char: String,
    toast: Option<Toast>,
    now: f64,
}

fn data_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.join("traductor_datos");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn file_name(p: &Option<PathBuf>) -> String {
    p.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Cada etiqueta que termina una línea del juego empieza línea nueva en el editor.
fn visual_lines(s: &str) -> String {
    let mut out = s.replace(['\r', '\n'], "").replace("[LF]", "[LF]\n").replace("[END]", "[END]\n");
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

/// Una caja por página del juego: hasta [END] o tres líneas. Unirlas da el texto exacto.
/// Mira las etiquetas, no los saltos del editor, para separar también lo recién escrito.
fn split_pages(s: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut lines = 0;
    let mut rest = s;
    while !rest.is_empty() {
        let next = ["[LF]", "[END]"].iter().filter_map(|t| rest.find(t).map(|p| (p, p + t.len()))).min();
        let Some((_, mut cut)) = next else { break };
        let end = rest[..cut].ends_with("[END]");
        if rest[cut..].starts_with('\n') {
            cut += 1;
        }
        v.last_mut().unwrap().push_str(&rest[..cut]);
        rest = &rest[cut..];
        lines += 1;
        if end || lines == 3 {
            v.push(String::new());
            lines = 0;
        }
    }
    v.last_mut().unwrap().push_str(rest);
    // Lo que queda sin texto (p. ej. un [END0] solo) va con la página anterior.
    if v.len() > 1 && text::plain(v.last().unwrap()).is_empty() {
        let t = v.pop().unwrap();
        v.last_mut().unwrap().push_str(&t);
    }
    v
}

fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>().trim_end().to_string() + "…"
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(windows)]
        let start = Some((0, arranque::Cover::new(cc)));
        apply_theme(&cc.egui_ctx);
        let has_jp_font = add_japanese_font(&cc.egui_ctx);
        let recent = data_dir()
            .and_then(|d| std::fs::read(d.join("ultimo.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut app = App {
            #[cfg(windows)]
            start,
            p: Project::default(),
            recent,
            has_jp_font,
            category: Category::Npcs,
            search: String::new(),
            zone: String::new(),
            only_edited: false,
            only_overflow: false,
            group_same: false,
            actor: (0, 0),
            win: (0, 0),
            filtered: Vec::new(),
            filter_key: None,
            scroll_to_active: false,
            active: None,
            editor: String::new(),
            editor_saved: String::new(),
            drafts: HashMap::new(),
            page: 0,
            sprite_ids: HashMap::new(),
            names: HashMap::new(),
            sprites: SpriteCache::new(),
            linked: Vec::new(),
            st_sel: 0,
            st_big: false,
            st_drag: None,
            st_tex: None,
            session_dirty: false,
            show_gallery: false,
            gallery_page: 0,
            gallery_pal: 0,
            show_check: false,
            pending: None,
            ask_close: false,
            closing: false,
            sym_hex: String::new(),
            sym_char: String::new(),
            toast: None,
            now: 0.0,
        };
        // También abre archivos arrastrados sobre el .exe: ROM, parche y sesión.
        let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
        app.open_many(&args);
        app
    }

    fn say(&mut self, msg: impl Into<String>, color: Color32) {
        self.toast = Some(Toast { msg: msg.into(), color, until: self.now + 5.0 });
    }

    // ------------------------------------------------------------ Archivos

    fn save_recent(&self) {
        if let (Some(d), Ok(b)) = (data_dir(), serde_json::to_vec_pretty(&self.recent)) {
            let _ = std::fs::write(d.join("ultimo.json"), b);
        }
    }

    /// Abre varios archivos en el orden en que hacen falta: ROM, parche, sesión.
    fn open_many(&mut self, files: &[PathBuf]) {
        let rank = |p: &PathBuf| match ext(p).as_str() {
            "gba" | "bin" => 0,
            "bps" | "ips" => 1,
            _ => 2,
        };
        let mut v = files.to_vec();
        v.sort_by_key(rank);
        for f in v {
            self.open(&f);
        }
    }

    fn open(&mut self, path: &Path) -> bool {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.say(format!("No se pudo leer {}: {e}", path.display()), ERR);
                return false;
            }
        };
        let kind = ext(path);
        let res = match kind.as_str() {
            "bps" | "ips" => self.p.load_patch(&bytes),
            "json" => self.load_session(&bytes),
            _ => self.p.load_rom(bytes),
        };
        match res {
            Ok(m) => {
                let slot = match kind.as_str() {
                    "bps" | "ips" => &mut self.recent.patch,
                    "json" => &mut self.recent.session,
                    _ => &mut self.recent.rom,
                };
                *slot = Some(path.to_path_buf());
                self.save_recent();
                self.sprites.clear();
                self.after_load();
                self.say(m, OK);
                true
            }
            Err(e) => {
                self.say(e, ERR);
                false
            }
        }
    }

    fn after_load(&mut self) {
        if self.p.scan.entries.is_empty() {
            return;
        }
        let off = self.active.as_ref().map(|e| e.offset);
        let e = off.and_then(|o| self.p.scan.get(o)).or(self.p.scan.entries.first()).cloned();
        self.drafts.clear();
        self.active = None;
        if let Some(e) = e {
            self.select(e);
        }
    }

    fn session(&self) -> Session {
        Session {
            edits: self.p.edits.values().cloned().collect(),
            custom_map: self.p.custom_map.iter().map(|(&k, &v)| (k, v)).collect(),
            group_sprite_ids: self.sprite_ids.iter().map(|(k, &v)| (k.clone(), v)).collect(),
            group_names: self.names.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect(),
            base_crc: self.p.base_crc,
        }
    }

    fn load_session(&mut self, b: &[u8]) -> Result<String, String> {
        let s: Session = serde_json::from_slice(b).map_err(|e| format!("La sesión no es válida: {e}"))?;
        if self.p.work.is_none() {
            return Err("Abre la ROM y el parche antes que la sesión.".into());
        }
        self.p.custom_map.extend(s.custom_map);
        self.sprite_ids.extend(s.group_sprite_ids);
        self.names.extend(s.group_names);
        let edits: Vec<SavedEdit> = s.edits;
        let skipped = self.p.replay(&edits, s.base_crc);
        self.session_dirty = false;
        Ok(match skipped {
            0 => format!("Sesión abierta: {} cambios.", self.p.edits.len()),
            n => format!("Sesión hecha sobre otro parche: {n} cambios no encajan en este y no se han aplicado."),
        })
    }

    fn save_session(&mut self) -> bool {
        let mut d = rfd::FileDialog::new().set_file_name("mother12_ediciones.json").add_filter("Sesión", &["json"]);
        if let Some(p) = &self.recent.session {
            d = d.set_file_name(file_name(&Some(p.clone())));
            if let Some(dir) = p.parent() {
                d = d.set_directory(dir);
            }
        }
        let Some(path) = d.save_file() else { return false };
        match self.write_session(&path) {
            Ok(()) => {
                self.recent.session = Some(path);
                self.save_recent();
                self.session_dirty = false;
                self.say("Sesión guardada.", OK);
                true
            }
            Err(e) => {
                self.say(format!("No se pudo guardar la sesión: {e}"), ERR);
                false
            }
        }
    }

    fn write_session(&self, path: &Path) -> Result<(), String> {
        let b = serde_json::to_vec_pretty(&self.session()).map_err(|e| e.to_string())?;
        // Se escribe aparte y se renombra: un corte a medias no estropea la sesión anterior.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| e.to_string())
    }

    fn touched(&mut self) {
        self.session_dirty = true;
        if let Some(d) = data_dir() {
            let _ = self.write_session(&d.join("autoguardado.json"));
        }
    }

    fn export(&mut self, what: Pending) {
        let (name, filter, e) = match what {
            Pending::ExportBps => ("Mother 1+2 (ES) - Edit.bps", "Parche BPS", "bps"),
            Pending::ExportIps => ("Mother 1+2 (ES) - Edit.ips", "Parche IPS", "ips"),
            Pending::ExportRom => ("Mother 1+2 (ES) - Edit.gba", "ROM de GBA", "gba"),
        };
        let data = match what {
            Pending::ExportBps => self.p.build_bps(),
            Pending::ExportIps => self.p.build_ips(),
            Pending::ExportRom => self.p.work.clone().ok_or("Abre primero la ROM y el parche.".into()),
        };
        let data = match data {
            Ok(d) => d,
            Err(m) => return self.say(m, ERR),
        };
        let mut d = rfd::FileDialog::new().set_file_name(name).add_filter(filter, &[e]);
        if let Some(dir) = self.recent.patch.as_ref().or(self.recent.rom.as_ref()).and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        if what == Pending::ExportRom && self.recent.rom.as_deref() == Some(path.as_path()) {
            return self.say("Ese archivo es la ROM original; elige otro nombre.", ERR);
        }
        match std::fs::write(&path, &data) {
            Ok(()) if self.drafts.is_empty() => self.say(format!("Exportado y comprobado: {}", path.display()), OK),
            Ok(()) => self.say(format!("Exportado, pero sin {} con texto escrito que no has guardado con «Guardar línea».", match self.drafts.len() { 1 => "una línea".to_string(), n => format!("{n} líneas") }), WARN),
            Err(e) => self.say(format!("No se pudo guardar: {e}"), ERR),
        }
    }

    fn ask_export(&mut self, what: Pending) {
        if self.dirty() && !self.save_line() {
            return;
        }
        if self.p.problems.is_empty() {
            self.export(what);
        } else {
            self.pending = Some(what);
            self.show_check = true;
        }
    }

    // ------------------------------------------------------------ Líneas

    fn dirty(&self) -> bool {
        self.active.is_some() && self.editor != self.editor_saved
    }

    fn load_editor(&mut self, e: &TextEntry) {
        let s = self.p.decode(e, &self.p.current(e));
        self.editor_saved = if e.mode == EntryMode::AsciiFixedZero { s } else { visual_lines(&s) };
        self.editor = self.editor_saved.clone();
    }

    fn select(&mut self, e: TextEntry) {
        if let Some(a) = &self.active {
            if self.dirty() {
                self.drafts.insert(a.offset, self.editor.clone());
            } else {
                self.drafts.remove(&a.offset);
            }
        }
        self.load_editor(&e);
        if let Some(d) = self.drafts.get(&e.offset) {
            self.editor = d.clone();
        }
        self.page = 0;
        self.scroll_to_active = true;
        self.active = Some(e);
    }

    fn save_line(&mut self) -> bool {
        let Some(e) = self.active.clone() else { return false };
        // Primero, los textos insertados que se hayan cambiado desde aquí.
        for off in self.linked.clone() {
            let (Some(x), Some(t)) = (self.p.scan.get(off).cloned(), self.drafts.get(&off).cloned()) else { continue };
            if off == e.offset {
                continue;
            }
            if let Err(m) = self.p.save_line(&x, &t) {
                self.say(format!("Texto insertado «{}»: {m}", shorten(&x.label, 40)), ERR);
                return false;
            }
            self.drafts.remove(&off);
            self.touched();
        }
        let text = self.editor.clone();
        let v = self.p.version;
        match self.p.save_line(&e, &text) {
            Ok(()) => {
                self.drafts.remove(&e.offset);
                self.load_editor(&e);
                if self.p.version != v {
                    self.touched();
                }
                let far = self.p.work.as_deref().is_some_and(|w| rom::is_moved(w, &e));
                self.say(if far { "Línea guardada en la zona libre." } else { "Línea guardada." }, OK);
                true
            }
            Err(m) => {
                self.say(m, ERR);
                false
            }
        }
    }

    /// Guarda la línea abierta y escribe lo mismo en las que eran iguales.
    fn save_same(&mut self) {
        let Some(e) = self.active.clone() else { return };
        // Las que tengan un borrador propio se respetan.
        let others: Vec<TextEntry> = self.p.twins(&e).into_iter().filter(|x| !self.drafts.contains_key(&x.offset)).collect();
        let text = self.editor.clone();
        match self.p.save_same(&e, &others, &text) {
            Ok(skipped) => {
                self.drafts.remove(&e.offset);
                self.load_editor(&e);
                self.touched();
                let n = others.len() + 1 - skipped;
                if skipped == 0 {
                    self.say(format!("Guardado en {n} líneas."), OK);
                } else {
                    self.say(format!("Guardado en {n} líneas. En {skipped} no cabe y no se han cambiado."), WARN);
                }
            }
            Err(m) => self.say(m, ERR),
        }
    }

    fn revert(&mut self) {
        let Some(e) = self.active.clone() else { return };
        self.p.revert(&e);
        self.drafts.remove(&e.offset);
        self.load_editor(&e);
        self.touched();
        self.say("La línea vuelve al texto del parche.", TEXT);
    }

    fn step(&mut self, d: isize) {
        let cur = self.active.as_ref().and_then(|a| self.filtered.iter().position(|&i| self.p.scan.entries[i].offset == a.offset));
        let next = match cur {
            Some(c) => c.checked_add_signed(d).filter(|&n| n < self.filtered.len()),
            None => (!self.filtered.is_empty()).then_some(0),
        };
        if let Some(n) = next {
            let e = self.p.scan.entries[self.filtered[n]].clone();
            self.select(e);
        }
    }

    fn goto(&mut self, off: usize) {
        let e = self.p.scan.containing(off).cloned();
        match e {
            Some(e) => {
                if self.category != Category::All && self.category != e.cat {
                    self.category = e.cat;
                }
                self.search.clear();
                self.zone.clear();
                (self.only_edited, self.only_overflow) = (false, false);
                self.select(e);
            }
            None => self.say(format!("En 0x{off:07X} no hay texto editable."), WARN),
        }
    }

    fn update_filter(&mut self) {
        let key: FilterKey = (self.category, self.search.clone(), self.zone.clone(), self.only_edited, self.only_overflow, self.group_same, self.p.version);
        if self.filter_key.as_ref() == Some(&key) {
            return;
        }
        let q = self.search.trim().to_lowercase();
        // «0x0C670B2» o «08C670B2»: la línea que contiene esa dirección, sea de la categoría que sea.
        let addr = (q.starts_with("0x") || (q.len() >= 6 && q.bytes().all(|b| b.is_ascii_hexdigit()) && q.bytes().any(|b| b.is_ascii_digit())))
            .then(|| text::parse_offset(&q)).flatten();
        let names = &self.names;
        let p = &self.p;
        self.filtered = (0..p.scan.entries.len()).filter(|&i| {
            let e = &p.scan.entries[i];
            if let Some(a) = addr {
                return (e.offset..e.end()).contains(&a);
            }
            (self.category == Category::All || e.cat == self.category)
                && (self.zone.is_empty() || e.city == self.zone)
                && (!self.only_edited || p.edits.contains_key(&e.offset))
                && (!self.only_overflow || p.rows[i].overflow > 0)
                && (q.is_empty() || p.rows[i].low.contains(&q) || names.get(&e.group_key()).is_some_and(|n| n.to_lowercase().contains(&q)))
        }).collect();
        if self.group_same && addr.is_none() {
            // La primera que aparezca con estos filtros, no la primera del juego.
            let mut seen = std::collections::HashSet::new();
            self.filtered.retain(|&i| seen.insert(self.p.rows[i].raw.as_str()));
        }
        self.filter_key = Some(key);
    }

    fn sprite_for(&self, e: &TextEntry) -> Option<(usize, usize)> {
        self.sprite_ids.get(&e.group_key()).copied()
    }

    fn sprite_box(&mut self, ui: &mut egui::Ui, e: &TextEntry, size: f32) {
        let pair = self.sprite_for(e);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        ui.painter().rect_filled(rect, egui::Rounding::same(10.0), Color32::from_rgb(8, 8, 11));
        ui.painter().rect_stroke(rect, egui::Rounding::same(10.0), egui::Stroke::new(1.0_f32, BORDER));
        let rom = self.p.orig.as_deref().or(self.p.work.as_deref());
        if let (Some(rom), Some((id, pal))) = (rom, pair) {
            if let Some(t) = self.sprites.get(ui.ctx(), rom, id, pal, false) {
                let [w, h] = t.size();
                let k = (size - 6.0) / w.max(h) as f32;
                let r = egui::Rect::from_center_size(rect.center(), egui::vec2(w as f32 * k, h as f32 * k));
                ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                return;
            }
        }
        let glyph = match e.kind {
            GroupKind::Enemy => "×",
            GroupKind::Item => "+",
            GroupKind::Npc => "●",
            GroupKind::None => "·",
        };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(size * 0.4), tag_colors(e.kind).1);
    }

    // ------------------------------------------------------------ Interfaz

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if hit(Modifiers::COMMAND, Key::S) {
            self.save_line();
        }
        if hit(Modifiers::COMMAND, Key::Enter) && self.save_line() {
            self.step(1);
        }
        let free = !ctx.wants_keyboard_input();
        if hit(Modifiers::ALT, Key::ArrowDown) || (free && hit(Modifiers::NONE, Key::ArrowDown)) {
            self.step(1);
        }
        if hit(Modifiers::ALT, Key::ArrowUp) || (free && hit(Modifiers::NONE, Key::ArrowUp)) {
            self.step(-1);
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show_separator_line(false)
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(16.0, 10.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    draw_logo(ui);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(RichText::new("Traductor de MOTHER 2").size(15.5).strong());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let dot = |ui: &mut egui::Ui, ok: bool, on: String, off: &str| {
                                let c = if ok { OK } else { WARN };
                                ui.label(RichText::new(if ok { on } else { off.into() }).size(11.0).color(if ok { MUTED } else { c }));
                            };
                            dot(ui, self.p.orig.is_some(), "ROM japonesa abierta".into(), "Falta la ROM japonesa");
                            let patch = if self.recent.patch.is_some() { file_name(&self.recent.patch) } else { "ROM traducida".into() };
                            dot(ui, self.p.work.is_some(), shorten(&patch, 40), "Falta el parche");
                            if self.p.work.is_some() {
                                let n = self.p.edits.len();
                                let s = format!("{n} {}{}", if n == 1 { "cambio" } else { "cambios" }, if self.session_dirty { " sin guardar en sesión" } else { "" });
                                ui.label(RichText::new(s).size(11.0).color(if self.session_dirty { WARN } else { MUTED }));
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ready = self.p.work.is_some();
                        if icon_pill_button(ui, UiIcon::Export, "Exportar .bps", OK, Color32::from_rgb(4, 24, 16), OK, ready).clicked() && ready {
                            self.ask_export(Pending::ExportBps);
                        }
                        if icon_pill_button(ui, UiIcon::Export, "Exportar .ips", PANEL_2, TEXT, BORDER, ready)
                            .on_hover_text("El mismo parche en formato .ips. No comprueba la ROM al aplicarlo: usa .bps siempre que puedas.").clicked() && ready
                        {
                            self.ask_export(Pending::ExportIps);
                        }
                        if icon_pill_button(ui, UiIcon::Cartridge, "Exportar .gba", PANEL_2, TEXT, BORDER, ready)
                            .on_hover_text("ROM lista para probar en el emulador").clicked() && ready
                        {
                            self.ask_export(Pending::ExportRom);
                        }
                        if icon_pill_button(ui, UiIcon::Save, "Guardar sesión", PANEL_2, TEXT, BORDER, ready).clicked() && ready
                            && (!self.dirty() || self.save_line())
                        {
                            self.save_session();
                        }
                        if icon_pill_button(ui, UiIcon::Folder, "Abrir…", PANEL_2, TEXT, BORDER, true)
                            .on_hover_text("ROM (.gba), parche (.bps o .ips) o sesión (.json). Puedes elegir varios a la vez o arrastrarlos a la ventana.").clicked()
                        {
                            if let Some(v) = rfd::FileDialog::new().add_filter("ROM, parche o sesión", &["gba", "bin", "bps", "ips", "json"]).pick_files() {
                                self.open_many(&v);
                            }
                        }
                    });
                });
            });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("side").resizable(true).default_width(370.0).width_range(300.0..=560.0).show_separator_line(false)
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin { left: 14.0, right: 6.0, top: 2.0, bottom: 12.0 }))
            .show(ctx, |ui| {
                bento_frame(PANEL, 18.0, 10.0).show(ui, |ui| {
                    let w = ui.available_width();
                    let mut count: HashMap<Category, usize> = HashMap::new();
                    for e in &self.p.scan.entries {
                        *count.entry(e.cat).or_default() += 1;
                    }
                    count.insert(Category::All, self.p.scan.entries.len());
                    let g = self.category.group();
                    let items: Vec<(String, bool)> = CAT_GROUPS.iter().enumerate().map(|(i, x)| (x.label.to_string(), i == g)).collect();
                    let before = self.category;
                    if let Some(i) = bento_dropdown(ctx, ui, "grupo", CAT_GROUPS[g].label, w, 260.0, &items) {
                        if i != g {
                            self.category = CAT_GROUPS[i].cats[0];
                        }
                    }
                    let cats = CAT_GROUPS[self.category.group()].cats;
                    if cats.len() > 1 {
                        let lbl = |c: Category| format!("{} ({})", c.label(), count.get(&c).unwrap_or(&0));
                        let items: Vec<(String, bool)> = cats.iter().map(|&c| (lbl(c), c == self.category)).collect();
                        if let Some(i) = bento_dropdown(ctx, ui, "cat", &lbl(self.category), w, 320.0, &items) {
                            self.category = cats[i];
                        }
                    }
                    if self.category != before {
                        self.zone.clear();
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Buscar texto o dirección (0x0C670B2)")
                        .desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10.0, 7.0)));

                    let zones: BTreeSet<&'static str> = self.p.scan.entries.iter()
                        .filter(|e| (self.category == Category::All || e.cat == self.category) && !e.city.is_empty()).map(|e| e.city).collect();
                    if !zones.is_empty() {
                        let mut items = vec![("Cualquier zona".to_string(), self.zone.is_empty())];
                        items.extend(zones.iter().map(|z| (format!("Menciona {z}"), self.zone == *z)));
                        let cur = if self.zone.is_empty() { "Cualquier zona".into() } else { format!("Menciona {}", self.zone) };
                        if let Some(i) = bento_dropdown(ctx, ui, "zona", &cur, w, 300.0, &items) {
                            self.zone = i.checked_sub(1).and_then(|i| zones.iter().nth(i)).map(|z| z.to_string()).unwrap_or_default();
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.only_edited, "Editadas");
                        let n = self.p.rows.iter().zip(&self.p.scan.entries).filter(|(r, e)| r.overflow > 0 && (self.category == Category::All || e.cat == self.category)).count();
                        ui.checkbox(&mut self.only_overflow, format!("Se salen ({n})"))
                            .on_hover_text("Líneas más anchas que la ventana del juego, medidas con la fuente de la ROM");
                    });
                    ui.checkbox(&mut self.group_same, "Agrupar las que son iguales")
                        .on_hover_text("Muestra una sola de cada texto repetido. ×9 significa que hay 9 líneas iguales.");
                    if self.p.work.is_some() {
                        let n = self.p.problems.len();
                        let (s, c) = if n == 0 { ("Direcciones y códigos: todo bien".to_string(), OK) } else { (format!("{n} fallos en direcciones o códigos: revisar"), ERR) };
                        if ui.add(pill_button(&s, PANEL_2, c, if n == 0 { BORDER } else { ERR })).clicked() {
                            self.show_check = true;
                        }
                    }
                    if self.p.free_lines > 0 {
                        ui.label(RichText::new(format!("Zona libre: {} {}, quedan {} KB", self.p.free_lines, if self.p.free_lines == 1 { "línea" } else { "líneas" }, self.p.free_left() / 1024)).size(11.0).color(MUTED));
                    }
                    self.update_filter();
                    ui.add_space(2.0);
                    ui.label(RichText::new(format!("{} líneas", self.filtered.len())).size(11.0).color(MUTED));
                    if self.filtered.is_empty() && self.p.work.is_some() && !self.search.trim().is_empty()
                        && (self.category != Category::All || !self.zone.is_empty() || self.only_edited || self.only_overflow)
                        && ui.add(pill_button("Buscar en todos los textos", PANEL_2, PSI_BLUE, BORDER)).clicked()
                    {
                        self.category = Category::All;
                        self.zone.clear();
                        (self.only_edited, self.only_overflow) = (false, false);
                    }
                    self.list(ui);
                });
            });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        const H: f32 = 54.0;
        let mut clicked = None;
        let active = self.active.as_ref().map(|e| e.offset);
        let gap = 4.0;
        ui.spacing_mut().item_spacing.y = gap;
        let mut area = egui::ScrollArea::vertical().id_salt("lista").auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll_to_active) {
            if let Some(k) = self.filtered.iter().position(|&i| Some(self.p.scan.entries[i].offset) == active) {
                let y = k as f32 * (H + gap);
                let view = ui.available_height();
                let id = ui.make_persistent_id("lista");
                let cur = egui::scroll_area::State::load(ui.ctx(), id).map_or(0.0, |s| s.offset.y);
                if y < cur || y + H > cur + view {
                    area = area.vertical_scroll_offset((y - view * 0.35).max(0.0));
                }
            }
        }
        area.show_rows(ui, H, self.filtered.len(), |ui, range| {
            for k in range {
                let i = self.filtered[k];
                let (e, r) = (&self.p.scan.entries[i], &self.p.rows[i]);
                let sel = active == Some(e.offset);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), H), egui::Sense::click());
                let fill = if sel { Color32::from_rgb(52, 20, 25) } else if resp.hovered() { Color32::from_rgb(28, 28, 36) } else { PANEL_2 };
                // Las líneas de un mismo guion van juntas y sangradas.
                let indent = if e.line > 1 { 12.0 } else { 0.0 };
                let card = egui::Rect::from_min_max(rect.min + egui::vec2(indent, 0.0), rect.max);
                let p = ui.painter_at(rect);
                p.rect_filled(card, egui::Rounding::same(9.0), fill);
                if sel {
                    p.rect_stroke(card.shrink(0.5), egui::Rounding::same(9.0), egui::Stroke::new(1.0_f32, ACCENT));
                }
                if indent > 0.0 {
                    p.vline(rect.left() + 5.0, rect.y_range(), egui::Stroke::new(1.0_f32, BORDER));
                }
                let mut x = card.right() - 10.0;
                let mut mark = |s: &str, c: Color32| {
                    let r = p.text(egui::pos2(x, card.top() + 8.0), egui::Align2::RIGHT_TOP, s, egui::FontId::proportional(10.5), c);
                    x = r.left() - 8.0;
                };
                if self.drafts.contains_key(&e.offset) || (sel && self.editor != self.editor_saved) {
                    mark("sin guardar", ERR);
                } else if self.p.edits.contains_key(&e.offset) {
                    mark("editada", WARN);
                }
                if r.overflow > 0 {
                    mark("se sale", ERR);
                }
                if r.same > 1 {
                    mark(&format!("×{}", r.same), MUTED);
                }
                let name = self.names.get(&e.group_key()).filter(|n| !n.trim().is_empty()).unwrap_or(&e.label);
                let head = if e.total > 1 { format!("{name}  {}/{}", e.line, e.total) } else { name.clone() };
                let line = |s: String, size: f32, c: Color32, w: f32| {
                    let mut j = egui::text::LayoutJob::simple_singleline(s, egui::FontId::proportional(size), c);
                    j.wrap = egui::text::TextWrapping::truncate_at_width(w);
                    p.layout_job(j)
                };
                p.galley(egui::pos2(card.left() + 10.0, card.top() + 7.0), line(head, 11.0, MUTED, x - card.left() - 14.0), MUTED);
                p.galley(egui::pos2(card.left() + 10.0, card.top() + 27.0), line(r.plain.clone(), 13.0, TEXT, card.width() - 20.0), TEXT);
                if resp.clicked() {
                    clicked = Some(e.clone());
                }
                resp.on_hover_text_at_pointer(shorten(&r.plain, 400));
            }
        });
        if let Some(e) = clicked {
            self.select(e);
            self.scroll_to_active = false;
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        bento_frame(PANEL, 18.0, 22.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Abre la ROM y tu parche para empezar").size(18.0).strong());
            ui.add_space(6.0);
            let step = |ui: &mut egui::Ui, done: bool, s: &str| {
                ui.label(RichText::new(format!("{}  {s}", if done { "✔" } else { "•" })).size(13.5).color(if done { OK } else { TEXT }));
            };
            step(ui, self.p.orig.is_some(), "Mother 1+2 (Japan).gba, sin modificar");
            step(ui, self.p.work.is_some(), "Tu parche en español (.bps o .ips)");
            step(ui, false, "Tu sesión guardada (.json), si tienes una");
            ui.add_space(6.0);
            ui.label(RichText::new("Puedes elegir los tres a la vez con «Abrir…» o arrastrarlos a esta ventana.").color(MUTED));
            let r = self.recent.clone();
            let exists = |p: &Option<PathBuf>| p.as_ref().is_some_and(|p| p.exists());
            if exists(&r.rom) {
                ui.add_space(12.0);
                let mut files: Vec<PathBuf> = [&r.rom, &r.patch].into_iter().filter(|p| exists(p)).flatten().cloned().collect();
                ui.horizontal(|ui| {
                    if ui.add(pill_button("Continuar donde lo dejé", ACCENT, Color32::WHITE, ACCENT)).clicked() {
                        let auto = data_dir().map(|d| d.join("autoguardado.json")).filter(|p| p.exists());
                        let keep = self.recent.session.clone();
                        // El autoguardado siempre es igual o más nuevo que la última sesión.
                        files.extend(auto.or(keep.clone().filter(|p| p.exists())));
                        self.open_many(&files);
                        self.recent.session = keep;
                        self.save_recent();
                        self.session_dirty = !self.p.edits.is_empty();
                    }
                    ui.label(RichText::new([file_name(&r.rom), file_name(&r.patch)].join("  ·  ")).size(11.0).color(MUTED));
                });
            }
        });
    }

    fn editor_panel(&mut self, ui: &mut egui::Ui, blink: bool) {
        let Some(e) = self.active.clone() else { return self.welcome(ui) };
        let enc = self.p.encode(&e, &self.editor);
        let drafts: vista::Drafts = self.drafts.iter().filter(|(o, _)| **o != e.offset)
            .filter_map(|(o, t)| self.p.scan.get(*o).map(|x| (*o, (self.p.encode(x, t).bytes, x.end())))).collect();
        // Quién puede salir en el mensaje y con quién se enseña.
        let by = self.editor.contains("[ATACANTE]");
        let can = if by { e.who.by } else if self.editor.contains("[OBJETIVO]") { e.who.to } else { 0 };
        let mut shown = e.clone();
        if self.actor.0 == e.offset && self.actor.1 & can > 0 {
            *(if by { &mut shown.who.by } else { &mut shown.who.to }) = self.actor.1;
        }
        let both = e.who.win == rom::FIELD | rom::BATTLE && e.width_limit() == Some(rom::window_size(rom::FIELD).0);
        if both {
            shown.who.win = if self.win.0 == e.offset { self.win.1 } else { rom::BATTLE };
        }
        let rows = rom::window_size(shown.who.win).1;
        let lay = self.p.layout_with(&shown, &enc.bytes, &drafts);
        let inserted = self.p.inserted(&lay);
        self.linked = inserted.iter().map(|x| x.0).collect();
        self.linked.sort_unstable();
        self.linked.dedup();
        let window = e.width_in(shown.who.win);
        let n_pages = lay.pages.len();
        self.page = self.page.min(n_pages - 1);

        bento_frame(PANEL, 18.0, 14.0).show(ui, |ui| {
            // Cabecera
            ui.horizontal(|ui| {
                self.sprite_box(ui, &e, 46.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&e.label).size(15.5).strong());
                        if e.total > 1 {
                            ui.label(RichText::new(format!("línea {} de {}", e.line, e.total)).color(MUTED));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("0x{:07X}  ·  {}", e.offset, e.cat.label())).size(11.0).color(MUTED));
                        if e.used_by > 1 {
                            ui.label(RichText::new(format!("Aparece en {} guiones: el cambio se verá en todos", e.used_by)).size(11.0).color(WARN));
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Nombre propio").size(11.0).color(MUTED));
                        let n = self.names.entry(e.group_key()).or_default();
                        if ui.add(egui::TextEdit::singleline(n).hint_text("Ej. Tendero de Onett").desired_width(200.0)).changed() {
                            self.session_dirty = true;
                            self.filter_key = None;
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if icon_pill_button(ui, UiIcon::Check, "Guardar línea", ACCENT, Color32::WHITE, ACCENT, true)
                        .on_hover_text("Ctrl+S. Con Ctrl+Intro guarda y pasa a la siguiente.").clicked()
                    {
                        self.save_line();
                    }
                    if icon_only_button(ui, UiIcon::Undo, "Volver al texto del parche", PANEL_2, TEXT, BORDER).clicked() {
                        self.revert();
                    }
                    if icon_only_button(ui, UiIcon::Gallery, "Elegir sprite para este guion", PANEL_2, PSI_BLUE, BORDER).clicked() {
                        self.show_gallery = true;
                    }
                });
            });
            ui.add_space(8.0);

            let same = self.p.scan.by_offset.get(&e.offset).map_or(1, |&i| self.p.rows[i].same);
            if same > 1 && e.status.is_none() {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(RichText::new(format!("Hay {same} líneas con este mismo texto.")).size(11.5).color(MUTED));
                    if ui.add(pill_button(&format!("Guardar en las {same}"), PANEL_2, PSI_BLUE, BORDER))
                        .on_hover_text("Guarda lo que has escrito aquí en todas a la vez. «Guardar línea» cambia solo esta.").clicked()
                    {
                        self.save_same();
                    }
                });
                ui.add_space(4.0);
            }

            if can.count_ones() > 1 {
                let now = self.p.actor_name(&shown, if by { shown.who.by } else { shown.who.to });
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(RichText::new("Ver con").size(11.5).color(MUTED));
                    for bit in (0..5).map(|n| 1u8 << n).filter(|b| can & b > 0) {
                        let name = self.p.actor_name(&e, bit);
                        let on = name == now;
                        if ui.add(pill_button(&name, if on { ACCENT } else { PANEL_2 }, if on { Color32::WHITE } else { TEXT }, if on { ACCENT } else { BORDER })).clicked() {
                            self.actor = (e.offset, bit);
                        }
                    }
                });
                ui.add_space(4.0);
            }

            if both {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(RichText::new("Ventana").size(11.5).color(MUTED));
                    for (win, name) in [(rom::BATTLE, "Combate"), (rom::FIELD, "Diálogo")] {
                        let on = shown.who.win == win;
                        if ui.add(pill_button(name, if on { ACCENT } else { PANEL_2 }, if on { Color32::WHITE } else { TEXT }, if on { ACCENT } else { BORDER })).clicked() {
                            self.win = (e.offset, win);
                        }
                    }
                    ui.label(RichText::new("Sale en las dos: tiene que caber en la de diálogo, que es más estrecha.").size(11.5).color(MUTED));
                });
                ui.add_space(4.0);
            }

            // Vista previa con la fuente de la ROM
            if e.status.is_some() {
                self.status_panel(ui, &e);
            } else if let Some(work) = self.p.work.as_deref() {
                let w = window.unwrap_or_else(|| lay.widest().max(144));
                draw_game_window(ui, work, &lay.pages[self.page], w, rows, blink && e.mode != EntryMode::AsciiFixedZero && window.is_some());
            }
            ui.horizontal(|ui| {
                if ui.add(pill_button("Línea anterior", PANEL_2, TEXT, BORDER)).on_hover_text("Alt+Arriba").clicked() {
                    self.step(-1);
                }
                if ui.add(pill_button("Línea siguiente", PANEL_2, TEXT, BORDER)).on_hover_text("Alt+Abajo").clicked() {
                    self.step(1);
                }
                if n_pages > 1 && e.status.is_none() {
                    ui.separator();
                    if ui.add_enabled(self.page > 0, pill_button("<", PANEL_2, TEXT, BORDER)).clicked() {
                        self.page -= 1;
                    }
                    ui.label(RichText::new(format!("Página {} de {n_pages}", self.page + 1)).color(MUTED));
                    if ui.add_enabled(self.page + 1 < n_pages, pill_button(">", PANEL_2, TEXT, BORDER)).clicked() {
                        self.page += 1;
                    }
                }
                if let Some(w) = window {
                    let worst = lay.pages[self.page].iter().map(|l| l.width).max().unwrap_or(0);
                    ui.label(RichText::new(format!("{worst} de {w} píxeles")).size(11.5).color(if worst > w { ERR } else { MUTED }));
                    // Páginas con alguna línea más ancha que la ventana, aunque no sea la que se ve.
                    for (i, _) in lay.pages.iter().enumerate().filter(|(_, p)| p.iter().any(|l| l.width > w)) {
                        let s = if n_pages > 1 { format!("se sale en la página {}", i + 1) } else { "se sale de la ventana".into() };
                        if ui.add(egui::Label::new(RichText::new(s).size(11.5).color(ERR)).sense(egui::Sense::click())).clicked() {
                            self.page = i;
                        }
                    }
                    if let Some(min) = e.width_limit().filter(|m| *m < w && lay.widest() > *m) {
                        let s = format!("en la de diálogo se sale ({} de {min})", lay.widest());
                        if ui.add(egui::Label::new(RichText::new(s).size(11.5).color(ERR)).sense(egui::Sense::click())).clicked() {
                            self.win = (e.offset, rom::FIELD);
                        }
                    }
                    if lay.long {
                        ui.label(RichText::new(format!("Más de {rows} renglones seguidos")).size(11.5).color(if rows == 2 { MUTED } else { WARN }))
                            .on_hover_text("El texto sube sin esperar al botón. Un [END] haría esperar.");
                    }
                }
            });
            ui.add_space(4.0);

            self.symbols(ui, &e);
            ui.add_space(4.0);
            self.page_boxes(ui, &e, &lay, &inserted);
            if self.active.as_ref().map(|a| a.offset) != Some(e.offset) {
                return;
            }

            // Bytes
            let used = enc.bytes.len();
            let far = used > e.max_len && e.can_move();
            let c = if !enc.unknown.is_empty() || (used > e.max_len && !far) { ERR } else if far { PSI_BLUE } else { OK };
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new((used as f32 / e.max_len.max(1) as f32).min(1.0)).fill(c).desired_width(220.0).desired_height(8.0));
                if far {
                    ui.label(RichText::new(format!("{used} bytes, {} más que el hueco: {} la zona libre", used - e.max_len, if self.dirty() { "irá a" } else { "está en" })).size(11.5).color(c))
                        .on_hover_text("El hueco original queda con un salto al texto nuevo. No hace falta recortar.");
                } else {
                    let s = if used > e.max_len { format!("{used} de {} bytes: sobran {}", e.max_len, used - e.max_len) } else { format!("{used} de {} bytes: quedan {}", e.max_len, e.max_len - used) };
                    ui.label(RichText::new(s).size(11.5).color(if c == ERR { ERR } else { MUTED }));
                }
                if !enc.unknown.is_empty() {
                    ui.label(RichText::new(format!("No existe: {}", enc.unknown.join(" "))).size(11.5).color(ERR));
                }
            });
            ui.add_space(8.0);
            self.compare(ui, &e, &enc.bytes);
        });
    }

    /// Texto en edición de una línea: la abierta, un borrador o lo guardado.
    fn text_of(&self, e: &TextEntry) -> String {
        if self.active.as_ref().is_some_and(|a| a.offset == e.offset) {
            return self.editor.clone();
        }
        self.drafts.get(&e.offset).cloned().unwrap_or_else(|| self.saved_text(e))
    }

    fn saved_text(&self, e: &TextEntry) -> String {
        let s = self.p.decode(e, &self.p.current(e));
        if e.mode == EntryMode::AsciiFixedZero { s } else { visual_lines(&s) }
    }

    fn set_text_of(&mut self, e: &TextEntry, s: String) {
        if self.active.as_ref().is_some_and(|a| a.offset == e.offset) {
            self.editor = s;
        } else if s == self.saved_text(e) {
            self.drafts.remove(&e.offset);
        } else {
            self.drafts.insert(e.offset, s);
        }
    }

    /// Los diálogos se editan por páginas; la ventana de estado, entera.
    fn boxes(&self, e: &TextEntry) -> Vec<String> {
        let t = self.text_of(e);
        if e.status.is_some() { vec![t] } else { split_pages(&t) }
    }

    /// Ventana de estado a tamaño real: se pulsa una etiqueta para editarla y se arrastra para moverla.
    fn status_panel(&mut self, ui: &mut egui::Ui, e: &TextEntry) {
        let Some(work) = self.p.work.as_deref() else { return };
        let main = e.status == Some(estado::LABELS);
        let mut segs = if main { estado::parse(&self.editor) } else { None };
        let items = self.p.status_scene(e, Some(&self.editor), self.st_big);
        let selected = match e.status {
            Some(estado::LABELS) => segs.as_ref().map(|v| Part::Label(self.st_sel.min(v.len().saturating_sub(1)))),
            Some(estado::HINT) => Some(Part::Hint),
            _ => Some(Part::Ailment),
        };

        // Imagen
        let im = estado::render(work, &items, selected);
        let color = |c: u8| match c {
            estado::TEXT => Color32::from_rgb(247, 250, 252),
            estado::BAD => Color32::from_rgb(240, 98, 98),
            estado::SELECTED => Color32::from_rgb(125, 211, 252),
            estado::GREY => Color32::from_rgb(140, 148, 148),
            estado::WHITE => Color32::from_rgb(247, 255, 247),
            _ => Color32::BLACK,
        };
        let img = egui::ColorImage { size: [estado::W, estado::H], pixels: im.into_iter().map(color).collect() };
        match &mut self.st_tex {
            Some(t) => t.set(img, egui::TextureOptions::NEAREST),
            None => self.st_tex = Some(ui.ctx().load_texture("estado", img, egui::TextureOptions::NEAREST)),
        }
        let avail = ui.available_width();
        let k = (avail / estado::W as f32).floor().clamp(1.0, 4.0);
        let size = egui::vec2(estado::W as f32 * k, estado::H as f32 * k);
        let (outer, _) = ui.allocate_exact_size(egui::vec2(avail, size.y), egui::Sense::hover());
        let o = egui::pos2((outer.center().x - size.x * 0.5).round(), outer.top().round());
        let rect = egui::Rect::from_min_size(o, size);
        if let Some(t) = &self.st_tex {
            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }

        // Ratón
        let mut goto = None;
        for (n, it) in items.iter().enumerate() {
            if it.part == Part::Number || it.width == 0 {
                continue;
            }
            let (x, y, w, h) = estado::bounds(it);
            let r = egui::Rect::from_min_size(o + egui::vec2(x as f32, y as f32) * k, egui::vec2(w as f32, h as f32) * k);
            let resp = ui.interact(r, egui::Id::new(("estado", n)), egui::Sense::click_and_drag());
            if resp.hovered() {
                ui.painter().rect_stroke(r, egui::Rounding::same(3.0), egui::Stroke::new(1.0_f32, PSI_BLUE));
            }
            match it.part {
                Part::Label(i) if main => {
                    if resp.clicked() || resp.drag_started() {
                        self.st_sel = i;
                    }
                    if let (Some(v), Some(p)) = (segs.as_mut(), resp.interact_pointer_pos()) {
                        if resp.drag_started() {
                            self.st_drag = v[i].x.map(|x| (i, x, p.x));
                        }
                        if let Some((j, x0, p0)) = self.st_drag.filter(|_| resp.dragged()) {
                            if j == i {
                                v[i].x = Some((x0 + ((p.x - p0) / k).round() as i32).clamp(0, 255));
                            }
                        }
                    }
                    if resp.drag_stopped() {
                        self.st_drag = None;
                    }
                    resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                }
                Part::Label(i) => {
                    if resp.on_hover_text("Editar las etiquetas").clicked() {
                        goto = Some((estado::LABELS, i));
                    }
                }
                Part::Hint if e.status != Some(estado::HINT) => {
                    if resp.on_hover_text("Editar este aviso").clicked() {
                        goto = Some((estado::HINT, 0));
                    }
                }
                _ => {}
            }
        }

        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.st_big, "Probar con números grandes");
            for it in items.iter().filter(|i| i.bad.is_some()) {
                let t = text::plain(&text::decode(&it.bytes, 0, &self.p.custom_map));
                ui.label(RichText::new(format!("«{t}» {}", it.bad.unwrap_or_default())).size(11.5).color(ERR));
            }
        });

        // Campos de las etiquetas
        match (&mut segs, main) {
            (Some(v), true) if !v.is_empty() => {
                ui.label(RichText::new("Pulsa una etiqueta en la ventana para editarla o arrástrala para moverla.").size(11.5).color(MUTED));
                self.st_sel = self.st_sel.min(v.len() - 1);
                let i = self.st_sel;
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, pill_button("<", PANEL_2, TEXT, BORDER)).clicked() {
                        self.st_sel -= 1;
                    }
                    ui.label(RichText::new(format!("Etiqueta {} de {}", i + 1, v.len())).color(MUTED));
                    if ui.add_enabled(i + 1 < v.len(), pill_button(">", PANEL_2, TEXT, BORDER)).clicked() {
                        self.st_sel += 1;
                    }
                    let right = estado::right_aligned(work, v, i, &self.p.custom_map);
                    let mut t = v[i].text.clone();
                    let r = ui.add(egui::TextEdit::singleline(&mut t).id(egui::Id::new("estado_texto")).desired_width(230.0));
                    if r.changed() {
                        estado::set_text(work, v, i, t, &self.p.custom_map);
                    }
                    if let Some(x) = v[i].x.as_mut() {
                        ui.label(RichText::new("Columna").color(MUTED));
                        ui.add(egui::DragValue::new(x).range(0..=255).speed(0.3));
                    }
                    if right {
                        ui.label(RichText::new("alineada a la derecha").size(11.0).color(MUTED));
                    }
                });
                let new = estado::build(v);
                if new.replace('\n', "") != self.editor.replace('\n', "") {
                    self.editor = new;
                }
            }
            (None, true) => {
                ui.label(RichText::new("El texto lleva algo que la ventana no puede mostrar. Corrígelo en la caja de abajo.").size(11.5).color(WARN));
            }
            _ => {}
        }
        if let Some((k, i)) = goto {
            if let Some(x) = self.p.status_entry(k).cloned() {
                self.st_sel = i;
                self.category = Category::Status;
                self.select(x);
            }
        }
    }

    fn box_id(e: &TextEntry, i: usize) -> egui::Id {
        egui::Id::new(("caja", e.offset, i))
    }

    fn symbols(&mut self, ui: &mut egui::Ui, e: &TextEntry) {
        let mut ins: Option<&str> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            let btn = |ui: &mut egui::Ui, s: &str, w: f32, c: Color32| {
                ui.add(egui::Button::new(RichText::new(s).size(12.0).color(c)).fill(PANEL_2).stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .rounding(egui::Rounding::same(8.0)).min_size(egui::vec2(w, 26.0)))
            };
            ui.spacing_mut().button_padding = egui::vec2(6.0, 4.0);
            for s in text::QUICK_CHARS {
                if btn(ui, s, 26.0, TEXT).clicked() {
                    ins = Some(s);
                }
            }
            if e.mode != EntryMode::AsciiFixedZero && e.status.is_none() {
                for (s, tip) in text::QUICK_TAGS {
                    if btn(ui, s, 26.0, PSI_BLUE).on_hover_text(*tip).clicked() {
                        ins = Some(s);
                    }
                }
            }
        });
        let Some(sym) = ins else { return };
        // En la ventana de estado, la letra va a la etiqueta elegida, donde esté el cursor.
        if e.status == Some(estado::LABELS) {
            if let (Some(mut v), Some(work)) = (estado::parse(&self.editor), self.p.work.as_deref()) {
                if let Some(old) = v.get(self.st_sel).map(|s| s.text.clone()) {
                    let id = egui::Id::new("estado_texto");
                    let n = old.chars().count();
                    let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                    let at = st.cursor.char_range().map_or(n, |r| r.primary.index.min(n));
                    let t: String = old.chars().take(at).chain(sym.chars()).chain(old.chars().skip(at)).collect();
                    estado::set_text(work, &mut v, self.st_sel, t, &self.p.custom_map);
                    self.editor = estado::build(&v);
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + 1))));
                    st.store(ui.ctx(), id);
                    ui.ctx().memory_mut(|m| m.request_focus(id));
                }
                return;
            }
        }
        // La caja con el cursor puede ser la de un texto insertado.
        let (off, k) = ui.ctx().data(|d| d.get_temp::<(usize, usize)>(egui::Id::new("caja_activa"))).unwrap_or((e.offset, 0));
        let e = &self.p.scan.get(off).filter(|_| self.linked.contains(&off)).unwrap_or(e).clone();
        let mut pages = self.boxes(e);
        let k = if e.offset == off { k.min(pages.len() - 1) } else { 0 };
        let id = Self::box_id(e, k);
        let chunk = &mut pages[k];
        let n = chunk.chars().count();
        let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let (a, z) = st.cursor.char_range().map_or((n, n), |r| {
            let (x, y) = (r.primary.index.min(n), r.secondary.index.min(n));
            (x.min(y), x.max(y))
        });
        let at = |c: usize| chunk.char_indices().nth(c).map_or(chunk.len(), |x| x.0);
        let (ba, bz) = (at(a), at(z));
        chunk.replace_range(ba..bz, sym);
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(a + sym.chars().count()))));
        st.store(ui.ctx(), id);
        ui.ctx().memory_mut(|m| m.request_focus(id));
        self.set_text_of(e, pages.concat());
    }

    /// Una caja por página de la vista previa, incluidas las que traen los textos insertados.
    fn page_boxes(&mut self, ui: &mut egui::Ui, e: &TextEntry, lay: &vista::Layout, ins: &[(usize, usize, usize, usize)]) {
        let own = self.boxes(e);
        let many = lay.pages.len() > 1;
        let mut shown: Vec<usize> = Vec::new();
        let mut from = 0;
        for (i, chunk) in own.iter().enumerate() {
            // La última caja recoge todo lo que quede.
            let to = if i + 1 == own.len() { usize::MAX } else { from + self.p.encode(e, chunk).bytes.len() };
            let page = lay.marks.iter().find(|m| matches!(m.src, vista::Src::Own(n) if (from..to).contains(&n))).map(|m| m.page);
            // Textos que se insertan desde este trozo: antes o después, según la página en que salen.
            let mut subs: Vec<(usize, TextEntry)> = Vec::new();
            for x in ins.iter().filter(|x| (from..to).contains(&x.2)) {
                if !shown.contains(&x.0) && x.0 != e.offset {
                    shown.push(x.0);
                    subs.extend(self.p.scan.get(x.0).map(|s| (x.3, s.clone())));
                }
            }
            let first = |p: &usize| page.is_some_and(|q| *p < q);
            for (_, s) in subs.iter().filter(|s| first(&s.0)) {
                self.inserted_boxes(ui, s, ins, many);
            }
            self.text_box(ui, e, i, page, many);
            for (_, s) in subs.iter().filter(|s| !first(&s.0)) {
                self.inserted_boxes(ui, s, ins, many);
            }
            from = to;
        }
    }

    fn inserted_boxes(&mut self, ui: &mut egui::Ui, e: &TextEntry, ins: &[(usize, usize, usize, usize)], many: bool) {
        let boxes = self.boxes(e);
        let used = self.p.encode(e, &self.text_of(e)).bytes.len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new("Texto insertado").size(11.5).color(PSI_BLUE))
                .on_hover_text("Es otra línea del juego que esta incluye con [LLAMA]. Se guarda junto con esta.");
            let n = e.calls.max(e.used_by);
            if n > 1 {
                ui.label(RichText::new(format!("se usa en {n} sitios: el cambio se verá en todos")).size(11.5).color(WARN));
            }
            let (s, c) = if used <= e.max_len {
                (format!("{used} de {} bytes", e.max_len), MUTED)
            } else if e.can_move() {
                (format!("{used} bytes: a la zona libre"), PSI_BLUE)
            } else {
                (format!("sobran {} bytes", used - e.max_len), ERR)
            };
            ui.label(RichText::new(s).size(11.5).color(c));
            if self.drafts.contains_key(&e.offset) {
                ui.label(RichText::new("sin guardar").size(11.5).color(ERR));
            }
            if ui.small_button("Abrir").on_hover_text("Ir a esa línea").clicked() {
                self.goto(e.offset);
            }
        });
        let mut from = 0;
        for (i, chunk) in boxes.iter().enumerate() {
            let to = if i + 1 == boxes.len() { usize::MAX } else { from + self.p.encode(e, chunk).bytes.len() };
            let page = ins.iter().find(|x| x.0 == e.offset && (from..to).contains(&x.1)).map(|x| x.3);
            self.text_box(ui, e, i, page, many);
            from = to;
        }
    }

    /// Caja de edición del trozo `i` de una línea. `page`: página de la vista previa en la que sale.
    fn text_box(&mut self, ui: &mut egui::Ui, e: &TextEntry, i: usize, page: Option<usize>, many: bool) {
        let mut all = self.boxes(e);
        let Some(chunk) = all.get_mut(i) else { return };
        // El salto que separa esta caja de la siguiente no se enseña: dejaría un renglón vacío.
        let cut = chunk.ends_with('\n');
        if cut {
            chunk.pop();
        }
        let main = self.active.as_ref().is_some_and(|a| a.offset == e.offset);
        let on = many && page == Some(self.page);
        let mut changed = false;
        egui::Frame::none().fill(if main { Color32::from_rgb(7, 7, 10) } else { Color32::from_rgb(6, 14, 20) }).rounding(egui::Rounding::same(10.0))
            .stroke(egui::Stroke::new(1.0_f32, if on { ACCENT } else { BORDER }))
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    if many {
                        let n = page.map_or("·".to_string(), |p| format!("{}", p + 1));
                        let r = ui.add_sized([22.0, 18.0], egui::Label::new(RichText::new(n).size(12.0).color(if on { ACCENT } else { MUTED })).sense(egui::Sense::click()));
                        if let (true, Some(p)) = (r.on_hover_text(if page.is_some() { "Ver esta página" } else { "Sin texto visible" }).clicked(), page) {
                            self.page = p;
                        }
                    }
                    let rows = chunk.lines().count().clamp(1, 8);
                    let out = egui::TextEdit::multiline(chunk).id(Self::box_id(e, i)).frame(false)
                        .desired_rows(rows).desired_width(f32::INFINITY)
                        .font(egui::FontId::monospace(13.5)).show(ui);
                    changed = out.response.changed();
                    if out.response.has_focus() {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("caja_activa"), (e.offset, i)));
                        if let Some(p) = page {
                            self.page = p;
                        }
                    }
                });
            });
        if cut {
            chunk.push('\n');
        }
        if changed {
            self.set_text_of(e, all.concat());
        }
    }

    fn compare(&mut self, ui: &mut egui::Ui, e: &TextEntry, bytes: &[u8]) {
        let col = |ui: &mut egui::Ui, title: &str, s: &str, c: Color32| {
            ui.label(RichText::new(title).size(11.5).color(MUTED));
            egui::Frame::none().fill(BG).stroke(egui::Stroke::new(1.0_f32, BORDER)).rounding(egui::Rounding::same(10.0))
                .inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(s).size(12.5).color(c)).selectable(true));
                });
        };
        ui.columns(2, |c| {
            let base = visual_lines(&self.p.decode(e, &self.p.original(e)));
            col(&mut c[0], "Texto del parche abierto", &base, TEXT);
            let jp = match (self.p.orig.as_deref(), e.jp) {
                (None, _) => "Abre la ROM japonesa para ver el original.".to_string(),
                (_, None) => "Sin equivalente localizado en la ROM japonesa.".into(),
                _ if !self.has_jp_font => "Windows no tiene una fuente japonesa instalada (MS Gothic, Yu Gothic o Meiryo).".into(),
                (Some(o), Some(a)) => text::decode_japanese(o, a),
            };
            let title = if e.total > 1 { "Guion japonés original (puede abarcar varias líneas)" } else { "Texto japonés original" };
            col(&mut c[1], title, if jp.is_empty() { "(sin texto)" } else { &jp }, Color32::from_rgb(236, 190, 180));
        });
        ui.add_space(4.0);
        ui.collapsing("Bytes", |ui| {
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
            ui.add(egui::Label::new(RichText::new(hex.join(" ")).monospace().size(11.0)).selectable(true));
        });
        ui.collapsing("Letras añadidas a mano", |ui| {
            ui.label(RichText::new("Solo si cambias la fuente del parche: qué letra dibuja cada byte.").size(11.0).color(MUTED));
            ui.horizontal(|ui| {
                ui.label("Byte");
                ui.add(egui::TextEdit::singleline(&mut self.sym_hex).hint_text("D0").desired_width(48.0));
                ui.label("Letra");
                ui.add(egui::TextEdit::singleline(&mut self.sym_char).desired_width(48.0));
                if ui.button("Añadir").clicked() {
                    match (u8::from_str_radix(self.sym_hex.trim(), 16), self.sym_char.chars().next()) {
                        (Ok(b), Some(c)) if b >= 0x50 && b != 0xFF && c != '[' && c != ']' => {
                            self.p.set_char(b, Some(c));
                            self.session_dirty = true;
                            self.sym_hex.clear();
                            self.sym_char.clear();
                        }
                        _ => self.say("Escribe un byte entre 50 y FE y una letra que no sea un corchete.", WARN),
                    }
                }
            });
            for (b, c) in self.p.custom_map.clone() {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{b:02X}  {c}"));
                    if ui.small_button("Quitar").clicked() {
                        self.p.set_char(b, None);
                        self.session_dirty = true;
                    }
                });
            }
        });
    }

    fn check_window(&mut self, ctx: &egui::Context) {
        if !self.show_check {
            return;
        }
        let mut open = true;
        let mut fix: Option<(usize, usize)> = None;
        let mut all = false;
        let mut go = None;
        let mut export = None;
        egui::Window::new("Direcciones y códigos").open(&mut open).default_size([760.0, 520.0]).collapsible(false).show(ctx, |ui| {
            if self.p.problems.is_empty() {
                ui.label(RichText::new("Todas las direcciones llevan al principio de un texto y no hay códigos rotos.").color(OK));
            } else {
                ui.label("Estos puntos hacen que el juego empiece a leer en mitad de otro texto o se tropiece con un byte suelto. Suelen venir de cambiar la longitud de una línea a la que otra apuntaba por dentro.");
                ui.label(RichText::new("La primera opción es la más probable. Compruébala antes de aplicarla.").color(MUTED));
                ui.horizontal(|ui| {
                    all = ui.add(pill_button("Aplicar la primera opción en todos", PANEL_2, OK, OK)).clicked();
                    if let Some(w) = self.pending {
                        if ui.add(pill_button("Exportar así de todas formas", PANEL_2, WARN, BORDER)).clicked() {
                            export = Some(w);
                        }
                    }
                });
            }
            if self.p.problems.is_empty() {
                if let Some(w) = self.pending {
                    if ui.add(pill_button("Exportar", OK, Color32::from_rgb(4, 24, 16), OK)).clicked() {
                        export = Some(w);
                    }
                }
            }
            ui.separator();
            let Some(work) = self.p.work.as_deref() else { return };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, p) in self.p.problems.iter().enumerate() {
                    egui::Frame::none().fill(PANEL_2).rounding(egui::Rounding::same(10.0)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match p {
                            Problem::Jump { from, src, dest, refs, options } => {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(match refs.len() {
                                        1 => format!("{from} apunta a mitad de un texto o código (0x{dest:07X})"),
                                        n => format!("{from} y {} más apuntan a mitad de un texto o código (0x{dest:07X})", n - 1),
                                    }).strong());
                                    if ui.small_button("Ver").clicked() {
                                        go = Some(if self.p.scan.containing(*dest).is_some() { *dest } else { *src });
                                    }
                                });
                                for (k, &o) in options.iter().enumerate() {
                                    let z = (o + 60).min(work.len());
                                    let s = text::decode(&work[o..z], o, &self.p.custom_map);
                                    let s = s.split("[END0]").next().unwrap_or_default().to_string();
                                    let s = if s.is_empty() { "(fin de texto)".into() } else { shorten(&s, 90) };
                                    if ui.add(egui::Button::new(RichText::new(format!("0x{o:07X}  {s}")).size(12.0).color(if k == 0 { OK } else { TEXT }))).clicked() {
                                        fix = Some((i, k));
                                    }
                                }
                                if options.is_empty() {
                                    ui.label(RichText::new("Fuera del bloque de texto: hay que corregirlo a mano.").color(WARN));
                                }
                            }
                            Problem::Broken { at, text, spare } => {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("Byte {} suelto en 0x{at:07X}", if *spare { "FF" } else { "de código" })).strong());
                                    if ui.small_button("Ver").clicked() {
                                        go = Some((at.saturating_sub(12)..at + 12).rev().find(|&a| self.p.scan.containing(a).is_some()).unwrap_or(*at));
                                    }
                                });
                                ui.label(RichText::new(shorten(text, 160)).size(12.0).color(MUTED));
                                if *spare && ui.button("Cambiarlo por un espacio").clicked() {
                                    fix = Some((i, 0));
                                }
                            }
                        }
                    });
                }
            });
        });
        if all {
            self.p.fix_all();
            self.after_fix();
        } else if let Some((i, k)) = fix {
            let p = self.p.problems[i].clone();
            self.p.fix(&p, k);
            self.after_fix();
        }
        if let Some(a) = go {
            open = false;
            self.goto(a);
        }
        if let Some(w) = export {
            open = false;
            self.export(w);
        }
        if !open {
            self.pending = None;
        }
        self.show_check = open;
    }

    fn after_fix(&mut self) {
        self.touched();
        if let Some(e) = self.active.clone() {
            if !self.dirty() {
                self.load_editor(&e);
            }
        }
        self.say(format!("Corregido. Quedan {}.", self.p.problems.len()), OK);
    }

    fn gallery(&mut self, ctx: &egui::Context) {
        if !self.show_gallery {
            return;
        }
        let mut open = true;
        let mut pick = None;
        let mut clear = false;
        egui::Window::new("Elegir sprite").open(&mut open).default_size([680.0, 480.0]).collapsible(false).show(ctx, |ui| {
            const PER: usize = 60;
            let total = MAX_GALLERY_SPRITES.div_ceil(PER);
            ui.horizontal(|ui| {
                if ui.add_enabled(self.gallery_page > 0, egui::Button::new("<")).clicked() {
                    self.gallery_page -= 1;
                }
                ui.label(format!("Página {} de {total}", self.gallery_page + 1));
                if ui.add_enabled(self.gallery_page + 1 < total, egui::Button::new(">")).clicked() {
                    self.gallery_page += 1;
                }
                ui.separator();
                ui.label("Paleta");
                if ui.button("-").clicked() {
                    self.gallery_pal = (self.gallery_pal + NPC_PAL_COUNT - 1) % NPC_PAL_COUNT;
                }
                ui.label(if self.gallery_pal == 0 { "automática".into() } else { format!("+{}", self.gallery_pal) });
                if ui.button("+").clicked() {
                    self.gallery_pal = (self.gallery_pal + 1) % NPC_PAL_COUNT;
                }
                ui.separator();
                clear = ui.button("Quitar sprite").clicked();
            });
            ui.separator();
            let Some(rom) = self.p.orig.as_deref().or(self.p.work.as_deref()) else {
                ui.label("Abre primero la ROM.");
                return;
            };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for id in self.gallery_page * PER..((self.gallery_page + 1) * PER).min(MAX_GALLERY_SPRITES) {
                        let pal = (id + self.gallery_pal) % NPC_PAL_COUNT;
                        if let Some(t) = self.sprites.get(ctx, rom, id, pal, self.gallery_pal == 0) {
                            let [w, h] = t.size();
                            let k = 48.0 / w.max(h) as f32;
                            let img = egui::Image::new((t.id(), egui::vec2(w as f32 * k, h as f32 * k)));
                            if ui.add_sized([60.0, 60.0], egui::ImageButton::new(img)).on_hover_text(format!("Sprite {id}")).clicked() {
                                pick = Some((id, pal));
                            }
                        }
                    }
                });
            });
        });
        if let Some(e) = &self.active {
            let k = e.group_key();
            if let Some(p) = pick {
                self.sprite_ids.insert(k, p);
                self.session_dirty = true;
                open = false;
            } else if clear {
                self.sprite_ids.remove(&k);
                self.session_dirty = true;
                open = false;
            }
        }
        self.show_gallery = open;
    }

    fn close_guard(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing && (self.session_dirty || self.dirty() || !self.drafts.is_empty()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask_close = true;
        }
        if !self.ask_close {
            return;
        }
        egui::Window::new("Hay cambios sin guardar").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            let d = self.drafts.len() + (self.dirty() && !self.active.as_ref().is_some_and(|a| self.drafts.contains_key(&a.offset))) as usize;
            if d > 0 {
                ui.label(RichText::new(format!("{d} {} con texto escrito que no se ha guardado con «Guardar línea».", if d == 1 { "línea" } else { "líneas" })).color(WARN));
            }
            ui.label("¿Guardar la sesión antes de salir?");
            ui.horizontal(|ui| {
                if ui.add(pill_button("Guardar sesión y salir", ACCENT, Color32::WHITE, ACCENT)).clicked() && self.save_session() {
                    self.closing = true;
                }
                if ui.add(pill_button("Salir sin guardar", PANEL_2, TEXT, BORDER)).clicked() {
                    self.closing = true;
                }
                if ui.add(pill_button("Seguir editando", PANEL_2, TEXT, BORDER)).clicked() {
                    self.ask_close = false;
                }
            });
        });
        if self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if let Some((n, _)) = &mut self.start {
            // El primer fotograma pide maximizar; dos después ya está dibujada a ese tamaño.
            if *n == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            *n += 1;
            if *n > 4 {
                self.start = None; // Al soltar la tapa, la ventana aparece.
            }
            ctx.request_repaint();
        }
        self.now = ctx.input(|i| i.time);
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let blink = (self.now * 2.0) as u64 % 2 == 0;

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.open_many(&dropped);
        }
        self.shortcuts(ctx);
        self.top_bar(ctx);
        self.sidebar(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin { left: 6.0, right: 14.0, top: 2.0, bottom: 12.0 }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("editor").auto_shrink([false, false]).show(ui, |ui| self.editor_panel(ui, blink));
            });
        self.check_window(ctx);
        self.gallery(ctx);
        self.close_guard(ctx);

        if let Some(t) = &self.toast {
            if self.now > t.until {
                self.toast = None;
            } else {
                draw_toast(ctx, &t.msg, t.color);
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let icon = egui::IconData { rgba: include_bytes!("icon_64.rgba").to_vec(), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_maximized(!cfg!(windows)) // En Windows se encarga `arranque`.
            .with_min_inner_size([980.0, 620.0])
            .with_title("Traductor de MOTHER 2")
            .with_icon(std::sync::Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native("Traductor de MOTHER 2", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_paginas_reconstruyen_el_texto() {
        for s in ["", "*Hola[LF]  tú.[END]*Uno[LF]dos[LF]tres[LF]cuatro[END][END0]", "a[END0]", "[Ness]"] {
            let v = visual_lines(s);
            assert_eq!(split_pages(&v).concat(), v);
            assert_eq!(v.replace('\n', ""), s);
        }
        assert_eq!(split_pages(&visual_lines("*Hola.[END]*Adiós.[END][END0]")).len(), 2);
        // Escrito a mano, sin saltos de línea en el editor.
        assert_eq!(split_pages("*«Hotel Onett»[END]*Habitación.[LF]  35 dólares.[END0]"), ["*«Hotel Onett»[END]", "*Habitación.[LF]  35 dólares.[END0]"]);
    }
}
