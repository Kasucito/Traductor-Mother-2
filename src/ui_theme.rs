//! Tema AMOLED negro puro inspirado en Bento limpio + acento Mother 2 (rojo gorra de Ness + azul PSI)
//! y caja pixel-art estilo Mother 2 GBA con glifos bitmap reales.

use crate::rom::GroupKind;
use egui::{Color32, Context, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2, Visuals};

pub const BG: Color32 = Color32::from_rgb(0, 0, 0);               // Negro AMOLED puro
pub const PANEL: Color32 = Color32::from_rgb(10, 10, 13);         // Superficie elevada suave
pub const PANEL_2: Color32 = Color32::from_rgb(19, 19, 24);       // Tarjeta / botón suave
pub const BORDER: Color32 = Color32::from_rgb(31, 31, 40);        // Borde hairline sutil
pub const ACCENT: Color32 = Color32::from_rgb(230, 57, 70);       // Rojo gorra de Ness (Mother 2)
pub const PSI_BLUE: Color32 = Color32::from_rgb(56, 189, 248);    // Azul PSI / Onett
pub const TEXT: Color32 = Color32::from_rgb(245, 245, 248);
pub const MUTED: Color32 = Color32::from_rgb(140, 142, 154);
pub const OK: Color32 = Color32::from_rgb(52, 211, 153);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const ERR: Color32 = Color32::from_rgb(248, 113, 113);

pub fn apply_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = PANEL;
    visuals.panel_fill = BG;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = PANEL_2;
    visuals.override_text_color = Some(TEXT);

    visuals.widgets.noninteractive.bg_fill = PANEL_2;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.rounding = Rounding::same(12.0);

    visuals.widgets.inactive.bg_fill = PANEL_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.rounding = Rounding::same(12.0);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(28, 28, 36);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(56, 56, 70));
    visuals.widgets.hovered.rounding = Rounding::same(12.0);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = Color32::from_rgb(42, 18, 22);
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, ACCENT);
    visuals.widgets.active.rounding = Rounding::same(12.0);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = Color32::from_rgb(24, 24, 32);
    visuals.widgets.open.bg_stroke = Stroke::new(1.2_f32, ACCENT);
    visuals.widgets.open.rounding = Rounding::same(12.0);
    visuals.widgets.open.expansion = 0.0;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(230, 57, 70, 58);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.menu_rounding = Rounding::same(14.0);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 180),
    };
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.5);
    style.spacing.combo_height = 360.0;
    style.spacing.menu_margin = egui::Margin::same(6.0);
    style.animation_time = 0.16;
    ctx.set_style(style);
}

pub fn tag_colors(kind: GroupKind) -> (Color32, Color32, &'static str) {
    match kind {
        GroupKind::Enemy => (
            Color32::from_rgba_unmultiplied(251, 191, 36, 26),
            Color32::from_rgb(253, 224, 130),
            "ENEMIGO",
        ),
        GroupKind::Item => (
            Color32::from_rgba_unmultiplied(52, 211, 153, 26),
            Color32::from_rgb(134, 239, 172),
            "OBJETO",
        ),
        GroupKind::Npc => (
            Color32::from_rgba_unmultiplied(56, 189, 248, 26),
            Color32::from_rgb(125, 211, 252),
            "NPC",
        ),
        GroupKind::None => (
            Color32::from_rgba_unmultiplied(140, 142, 154, 24),
            MUTED,
            "TEXTO",
        ),
    }
}

/// Logo del programa, el mismo que el icono.
pub fn draw_logo(ui: &mut Ui) {
    let id = egui::Id::new("logo");
    let tex = ui.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let img = egui::ColorImage::from_rgba_unmultiplied([128, 128], include_bytes!("logo_128.rgba"));
        let opt = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let t = ui.ctx().load_texture("logo", img, opt);
        ui.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.add(egui::Image::new(&tex).fit_to_exact_size(Vec2::splat(36.0)));
}

/// Tarjeta Bento redondeada estilo minimalista AMOLED con borde hairline sutil.
pub fn bento_frame(fill: Color32, rounding: f32, margin: f32) -> egui::Frame {
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(rounding))
        .inner_margin(egui::Margin::same(margin))
}

/// Botón cápsula limpio con soporte de color principal.
pub fn pill_button(label: &str, fill: Color32, fg: Color32, stroke: Color32) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).size(11.5).strong().color(fg))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(Rounding::same(999.0))
}

#[derive(Clone, Copy)]
pub enum UiIcon {
    Cartridge,
    Save,
    Folder,
    Export,
    Gallery,
    Undo,
    Check,
}

/// Iconos vectoriales nítidos alineados a medio píxel (sin bordes borrosos).
pub fn draw_icon(painter: &egui::Painter, c: Pos2, s: f32, icon: UiIcon, col: Color32) {
    let snap = |v: f32| v.floor() + 0.5;
    let cx = snap(c.x);
    let cy = snap(c.y);
    let h = (s * 0.42).round().max(4.0);
    let st = Stroke::new(1.15_f32, col);
    let pt = |x: f32, y: f32| Pos2::new(snap(x), snap(y));

    match icon {
        UiIcon::Cartridge => {
            let body = Rect::from_min_max(pt(cx - h, cy - h + 1.0), pt(cx + h, cy + h - 1.0));
            painter.rect_stroke(body, Rounding::same(2.0), st);
            let notch = Rect::from_min_max(pt(cx - h + 2.0, cy - h + 3.0), pt(cx + h - 2.0, cy));
            painter.rect_stroke(notch, Rounding::same(0.5), Stroke::new(1.0_f32, col));
        }
        UiIcon::Save => {
            let b = Rect::from_min_max(pt(cx - h, cy - h), pt(cx + h, cy + h));
            painter.rect_stroke(b, Rounding::same(1.5), st);
            let top = Rect::from_min_max(pt(cx - h + 3.0, cy - h), pt(cx + h - 3.0, cy - 1.0));
            painter.rect_stroke(top, Rounding::ZERO, st);
            let bot = Rect::from_min_max(pt(cx - h + 2.0, cy + 2.0), pt(cx + h - 2.0, cy + h));
            painter.rect_stroke(bot, Rounding::ZERO, st);
        }
        UiIcon::Folder => {
            let f = Rect::from_min_max(pt(cx - h, cy - h + 2.0), pt(cx + h, cy + h));
            painter.rect_stroke(f, Rounding::same(1.5), st);
            painter.line_segment([pt(cx - h, cy - h), pt(cx - 1.0, cy - h)], st);
            painter.line_segment([pt(cx - 1.0, cy - h), pt(cx + 1.0, cy - h + 2.0)], st);
        }
        UiIcon::Export => {
            painter.line_segment([pt(cx, cy + h - 3.0), pt(cx, cy - h)], st);
            painter.line_segment([pt(cx - 3.0, cy - h + 3.0), pt(cx, cy - h)], st);
            painter.line_segment([pt(cx + 3.0, cy - h + 3.0), pt(cx, cy - h)], st);
            painter.line_segment([pt(cx - h, cy + h), pt(cx + h, cy + h)], st);
            painter.line_segment([pt(cx - h, cy + h - 3.0), pt(cx - h, cy + h)], st);
            painter.line_segment([pt(cx + h, cy + h - 3.0), pt(cx + h, cy + h)], st);
        }
        UiIcon::Gallery => {
            let fr = Rect::from_min_max(pt(cx - h, cy - h + 1.0), pt(cx + h, cy + h - 1.0));
            painter.rect_stroke(fr, Rounding::same(1.5), st);
            painter.circle_filled(pt(cx - h + 3.0, cy - h + 4.0), 1.1, col);
            painter.line_segment([pt(cx - h + 2.0, cy + h - 2.0), pt(cx - 1.0, cy + 1.0)], st);
            painter.line_segment([pt(cx - 1.0, cy + 1.0), pt(cx + h - 2.0, cy + h - 2.0)], st);
        }
        UiIcon::Undo => {
            painter.line_segment([pt(cx - h, cy - 2.0), pt(cx + h - 1.0, cy - 2.0)], st);
            painter.line_segment([pt(cx - h, cy - 2.0), pt(cx - h + 3.0, cy - 5.0)], st);
            painter.line_segment([pt(cx - h, cy - 2.0), pt(cx - h + 3.0, cy + 1.0)], st);
            painter.line_segment([pt(cx + h - 1.0, cy - 2.0), pt(cx + h - 1.0, cy + 4.0)], st);
            painter.line_segment([pt(cx + h - 1.0, cy + 4.0), pt(cx - 1.0, cy + 4.0)], st);
        }
        UiIcon::Check => {
            let st_c = Stroke::new(1.8_f32, col);
            painter.line_segment([pt(cx - 4.0, cy), pt(cx - 1.0, cy + 3.0)], st_c);
            painter.line_segment([pt(cx - 1.0, cy + 3.0), pt(cx + 5.0, cy - 3.0)], st_c);
        }
    }
}

/// Botón cápsula con icono vectorial + etiqueta (barra superior).
pub fn icon_pill_button(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    fill: Color32,
    fg: Color32,
    stroke: Color32,
    enabled: bool,
) -> egui::Response {
    let font = egui::FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), fg);
    let icon_w = 16.0;
    let gap = 6.0;
    let pad_x = 12.0;
    let h = 30.0;
    let total_w = pad_x * 2.0 + icon_w + gap + galley.size().x;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, h), sense);

    let bg = if !enabled {
        fill.linear_multiply(0.45)
    } else if resp.is_pointer_button_down_on() {
        fill.linear_multiply(0.85)
    } else if resp.hovered() {
        Color32::from_rgb(
            fill.r().saturating_add(16),
            fill.g().saturating_add(16),
            fill.b().saturating_add(18),
        )
    } else {
        fill
    };
    let draw_fg = if enabled { fg } else { fg.linear_multiply(0.45) };
    let draw_st = if enabled && resp.hovered() {
        fg.linear_multiply(0.35)
    } else {
        stroke
    };
    ui.painter().rect_filled(rect, Rounding::same(999.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(999.0), Stroke::new(1.0_f32, draw_st));
    let ic_center = Pos2::new(rect.left() + pad_x + icon_w * 0.5, rect.center().y);
    draw_icon(ui.painter(), ic_center, icon_w, icon, draw_fg);
    let txt_pos = Pos2::new(
        rect.left() + pad_x + icon_w + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(txt_pos, galley, draw_fg);
    resp
}

/// Botón compacto solo icono (esquina superior derecha del editor) con tooltip al pasar el ratón.
pub fn icon_only_button(
    ui: &mut Ui,
    icon: UiIcon,
    tooltip: &str,
    fill: Color32,
    fg: Color32,
    stroke: Color32,
) -> egui::Response {
    let size = Vec2::splat(32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if resp.is_pointer_button_down_on() {
        fill.linear_multiply(0.82)
    } else if resp.hovered() {
        Color32::from_rgb(
            fill.r().saturating_add(18),
            fill.g().saturating_add(18),
            fill.b().saturating_add(22),
        )
    } else {
        fill
    };
    let st = if resp.hovered() {
        fg.linear_multiply(0.5)
    } else {
        stroke
    };
    ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
    ui.painter()
        .rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.0_f32, st));
    draw_icon(ui.painter(), rect.center(), 15.0, icon, fg);
    resp.on_hover_text(tooltip)
}

/// Selector desplegable Bento con separación vertical de 6 px y borde resaltado en rojo Mother 2.
pub fn bento_dropdown(
    ctx: &Context,
    ui: &mut Ui,
    id_salt: &str,
    selected_label: &str,
    width: f32,
    max_height: f32,
    items: &[(String, bool)],
) -> Option<usize> {
    let btn_id = ui.make_persistent_id(id_salt);
    let open_id = btn_id.with("open");
    let mut is_open = ctx.data_mut(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    let h = 32.0;
    let (btn_rect, btn_resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
    if btn_resp.clicked() {
        is_open = !is_open;
    }

    let hovered = btn_resp.hovered();
    let fill = if is_open {
        Color32::from_rgb(24, 24, 32)
    } else if hovered {
        Color32::from_rgb(28, 28, 36)
    } else {
        PANEL_2
    };
    let stroke = if is_open {
        Stroke::new(1.25_f32, ACCENT)
    } else if hovered {
        Stroke::new(1.0_f32, Color32::from_rgb(64, 64, 80))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    ui.painter().rect_filled(btn_rect, Rounding::same(12.0), fill);
    ui.painter().rect_stroke(btn_rect, Rounding::same(12.0), stroke);

    // Texto truncado limpio
    let text_area = Rect::from_min_max(
        Pos2::new(btn_rect.left() + 12.0, btn_rect.top()),
        Pos2::new(btn_rect.right() - 28.0, btn_rect.bottom()),
    );
    let galley = ui.painter().layout(
        selected_label.to_string(),
        egui::FontId::proportional(11.5),
        TEXT,
        text_area.width().max(20.0),
    );
    ui.painter().with_clip_rect(text_area).galley(
        Pos2::new(text_area.left(), btn_rect.center().y - galley.size().y * 0.5),
        galley,
        TEXT,
    );

    // Flecha vectorial limpia
    let ax = btn_rect.right() - 15.0;
    let ay = btn_rect.center().y;
    let ast = Stroke::new(1.4_f32, if is_open { ACCENT } else { MUTED });
    if is_open {
        ui.painter().line_segment([Pos2::new(ax - 3.5, ay + 1.5), Pos2::new(ax, ay - 2.0)], ast);
        ui.painter().line_segment([Pos2::new(ax, ay - 2.0), Pos2::new(ax + 3.5, ay + 1.5)], ast);
    } else {
        ui.painter().line_segment([Pos2::new(ax - 3.5, ay - 1.5), Pos2::new(ax, ay + 2.0)], ast);
        ui.painter().line_segment([Pos2::new(ax, ay + 2.0), Pos2::new(ax + 3.5, ay - 1.5)], ast);
    }

    let mut picked: Option<usize> = None;
    if is_open {
        let popup_pos = Pos2::new(btn_rect.left(), btn_rect.bottom() + 6.0);
        let area_resp = egui::Area::new(btn_id.with("popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.25_f32, ACCENT))
                    .rounding(Rounding::same(14.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 8.0),
                        blur: 20.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 200),
                    })
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        let inner_w = (width - 14.0).max(160.0);
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt(btn_id.with("scroll"))
                            .max_height(max_height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                for (idx, (lbl, is_sel)) in items.iter().enumerate() {
                                    let (rr, rresp) = ui.allocate_exact_size(
                                        Vec2::new(inner_w, 28.0),
                                        Sense::click(),
                                    );
                                    let rfill = if *is_sel {
                                        Color32::from_rgba_unmultiplied(230, 57, 70, 52)
                                    } else if rresp.hovered() {
                                        PANEL_2
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let rstroke = if *is_sel {
                                        Stroke::new(1.0_f32, ACCENT)
                                    } else {
                                        Stroke::NONE
                                    };
                                    ui.painter().rect_filled(rr, Rounding::same(9.0), rfill);
                                    ui.painter().rect_stroke(rr, Rounding::same(9.0), rstroke);
                                    let t_clip = Rect::from_min_max(
                                        Pos2::new(rr.left() + 10.0, rr.top()),
                                        Pos2::new(rr.right() - 8.0, rr.bottom()),
                                    );
                                    let lg = ui.painter().layout(
                                        lbl.clone(),
                                        egui::FontId::proportional(11.5),
                                        if *is_sel { Color32::WHITE } else { TEXT },
                                        t_clip.width().max(20.0),
                                    );
                                    ui.painter().with_clip_rect(t_clip).galley(
                                        Pos2::new(t_clip.left(), rr.center().y - lg.size().y * 0.5),
                                        lg,
                                        if *is_sel { Color32::WHITE } else { TEXT },
                                    );
                                    let rresp = rresp.on_hover_text(lbl);
                                    if rresp.clicked() {
                                        picked = Some(idx);
                                        is_open = false;
                                    }
                                }
                            });
                    });
            });

        // Cerrar al hacer clic fuera o presionar Escape
        let clicked_outside = ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                return true;
            }
            if i.pointer.any_pressed() {
                if let Some(pos) = i.pointer.interact_pos() {
                    return !btn_rect.contains(pos) && !area_resp.response.rect.contains(pos);
                }
            }
            false
        });
        if clicked_outside {
            is_open = false;
        }
    }

    ctx.data_mut(|d| d.insert_temp(open_id, is_open));
    picked
}

/// Ventana de texto de MOTHER 2 tal como la dibuja el juego, a escala entera.
pub fn draw_game_window(ui: &mut Ui, rom: &[u8], lines: &[crate::vista::Line], window: i32, rows: usize, blink_on: bool) {
    let s = crate::vista::draw_window(rom, lines, window, rows);
    let (vw, vh) = (s.w, s.h);
    let avail = ui.available_width();
    let k = [3.0_f32, 2.0, 1.0].into_iter().find(|k| vw as f32 * k <= avail).unwrap_or(1.0);
    let (outer, _) = ui.allocate_exact_size(Vec2::new(avail, vh as f32 * k), Sense::hover());
    let o = Pos2::new((outer.left() + (avail - vw as f32 * k) * 0.5).round(), outer.top().round());
    let p = ui.painter_at(outer);
    let px = |x: i32, y: i32, w: i32, h: i32, c: Color32| {
        let a = Pos2::new(o.x + x as f32 * k, o.y + y as f32 * k);
        p.rect_filled(Rect::from_min_size(a, Vec2::new(w as f32 * k, h as f32 * k)), Rounding::ZERO, c);
    };
    let color = |c: u8| match c {
        1 => Color32::from_rgb(0, 0, 0),
        2 => Color32::from_rgb(140, 148, 148),
        3 => Color32::from_rgb(247, 255, 247),
        _ => Color32::from_rgb(240, 98, 98),
    };
    // Tramos seguidos del mismo color, para no pintar píxel a píxel.
    for y in 0..vh {
        let row = &s.px[(y * vw) as usize..((y + 1) * vw) as usize];
        let mut x = 0;
        while x < row.len() {
            let n = row[x..].iter().take_while(|c| **c == row[x]).count();
            if row[x] > 0 {
                px(x as i32, y, n as i32, 1, color(row[x]));
            }
            x += n;
        }
    }
    if lines.iter().any(|l| l.width > window) {
        px(crate::vista::PAD + window, 5, 1, vh - 10, Color32::from_rgba_unmultiplied(229, 83, 83, 170));
    }
    if blink_on {
        for (y, w) in [(0, 5), (1, 3), (2, 1)] {
            px(vw - 13 + y, vh - 8 + y, w, 1, color(3));
        }
    }
}

/// egui no trae letras japonesas; se añade una fuente de Windows detrás de las normales.
pub fn add_japanese_font(ctx: &Context) -> bool {
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let found = ["YuGothM.ttc", "msgothic.ttc", "meiryo.ttc", "YuGothR.ttc"]
        .iter()
        .map(|f| format!("{win}\\Fonts\\{f}"))
        .chain(["/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf".to_string(), "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".to_string()])
        .find_map(|f| std::fs::read(f).ok());
    let Some(data) = found else { return false };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("jp".into(), egui::FontData::from_owned(data));
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().push("jp".into());
    }
    ctx.set_fonts(fonts);
    true
}

/// Aviso centrado abajo. El texto se mide antes de colocarlo, así que ocupa lo que necesita:
/// una línea si es corto y como mucho 560 px de ancho si es largo.
pub fn draw_toast(ctx: &Context, msg: &str, color: Color32) {
    let screen = ctx.screen_rect();
    let pad = Vec2::new(16.0, 11.0);
    let max_w = (screen.width() - 48.0).min(560.0) - pad.x * 2.0;
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("aviso")));
    let mut job = egui::text::LayoutJob::simple(msg.to_string(), egui::FontId::proportional(13.0), TEXT, max_w);
    job.halign = egui::Align::Center;
    let g = p.layout_job(job);
    let size = g.size() + pad * 2.0;
    let rect = Rect::from_min_size(
        Pos2::new((screen.center().x - size.x * 0.5).round(), (screen.bottom() - 20.0 - size.y).round()),
        size,
    );
    p.rect_filled(rect, Rounding::same(10.0), PANEL_2);
    p.rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.0_f32, color));
    // Con el texto centrado, la posición del bloque es su eje.
    p.galley(Pos2::new(rect.center().x, rect.top() + pad.y), g, TEXT);
}
