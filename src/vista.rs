//! Vista previa con la fuente real de la ROM: mismos dibujos y mismos anchos que en el juego.

use crate::rom::moved;
use crate::text::{char_to_byte, token, token_refs, Kind};
use std::collections::{HashMap, HashSet};

const FONTS: [(usize, usize); 2] = [(0xB86CB4, 0xB8C958), (0xB87CF4, 0xB8CA5C)]; // normal, Saturno
const LAST: u8 = 0xD1;

pub fn glyph_width(rom: &[u8], font: usize, ch: u8) -> i32 {
    if !(0x50..=LAST).contains(&ch) {
        return 0;
    }
    rom.get(FONTS[font].1 + 2 * (ch - 0x50) as usize).map_or(0, |&w| w as i32)
}

/// Alto de un renglón y distancia del borde al texto, medidos en capturas del juego.
pub const LINE_H: i32 = 12;
pub const PAD: i32 = 8;
const TOP: i32 = 8;

pub struct Screen {
    pub w: i32,
    pub h: i32,
    /// 0 transparente, 1 negro, 2 gris, 3 blanco, 4 lo que se sale.
    pub px: Vec<u8>,
}

/// Ventana del juego píxel a píxel, con su marco. `limit`: ancho útil.
pub fn draw_window(rom: &[u8], lines: &[Line], limit: i32, rows: usize) -> Screen {
    let need = lines.iter().map(|l| l.width).max().unwrap_or(0).max(limit);
    let (w, h) = (need + 2 * PAD, rows.max(lines.len()) as i32 * LINE_H + 2 * PAD);
    let mut px = vec![1u8; (w * h) as usize];
    // Esquina del marco: el resto se obtiene por simetría.
    const CORNER: [&[u8; 6]; 6] = [b"000011", b"001122", b"012233", b"012322", b"123221", b"123211"];
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = (x.min(w - 1 - x), y.min(h - 1 - y));
            if cx < 4 || cy < 4 || (cx < 6 && cy < 6) {
                px[(y * w + x) as usize] = CORNER[cy.min(5) as usize][cx.min(5) as usize] - b'0';
            }
        }
    }
    for (row, line) in lines.iter().enumerate() {
        for g in &line.glyphs {
            let c = if g.x + glyph_width(rom, g.font, g.ch) - 1 > limit { 4 } else { 3 };
            for (gy, bits) in glyph_rows(rom, g.font, g.ch).into_iter().enumerate() {
                for gx in (0..16).filter(|b| bits >> b & 1 > 0) {
                    let (x, y) = (PAD + g.x + gx, TOP + row as i32 * LINE_H + gy as i32);
                    if (0..w).contains(&x) && (0..h).contains(&y) {
                        px[(y * w + x) as usize] = c;
                    }
                }
            }
        }
    }
    Screen { w, h, px }
}

pub fn text_width(rom: &[u8], s: &str) -> i32 {
    s.chars().filter_map(char_to_byte).map(|b| glyph_width(rom, 0, b)).sum()
}

/// Filas de 16 píxeles del dibujo; el bit 0 es el píxel de la izquierda.
pub fn glyph_rows(rom: &[u8], font: usize, ch: u8) -> [u16; 16] {
    let mut r = [0; 16];
    if (0x50..=LAST).contains(&ch) {
        let o = FONTS[font].0 + (ch - 0x50) as usize * 32;
        if let Some(g) = rom.get(o..o + 32) {
            for y in 0..8 {
                r[y] = g[y] as u16 | (g[8 + y] as u16) << 8;
                r[8 + y] = g[16 + y] as u16 | (g[24 + y] as u16) << 8;
            }
        }
    }
    r
}

#[derive(Clone, Copy)]
pub struct Glyph {
    pub x: i32,
    pub ch: u8,
    pub font: usize,
}

#[derive(Clone, Default)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    /// Píxeles hasta la última letra, sin contar los espacios del final.
    pub width: i32,
    /// Ya salió en la página anterior: el texto ha subido y aún se ve.
    pub again: bool,
}

/// De dónde sale una letra de la vista previa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    /// Byte n de la línea que se está editando.
    Own(usize),
    /// Dirección de la ROM, en un texto insertado con [LLAMA].
    Rom(usize),
    /// Byte n de la línea que empieza en esa dirección (trasladada o con un borrador).
    Slot(usize, usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub page: usize,
    /// Byte de la línea editada en el que está la letra o la llamada que la trae.
    pub own: usize,
    pub src: Src,
}

/// Borradores de otras líneas: inicio → (bytes, fin del hueco).
pub type Drafts = HashMap<usize, (Vec<u8>, usize)>;

#[derive(Default)]
pub struct Layout {
    /// Origen de cada letra visible, en orden.
    pub marks: Vec<Mark>,
    pub pages: Vec<Vec<Line>>,
    /// Páginas con más de 3 líneas antes de esperar al botón.
    pub long: bool,
}

impl Layout {
    pub fn overflows(&self, window: i32) -> usize {
        self.pages.iter().flatten().filter(|l| !l.again && l.width > window).count()
    }
    pub fn widest(&self) -> i32 {
        self.pages.iter().flatten().map(|l| l.width).max().unwrap_or(0)
    }
}

/// Nombres de muestra para lo que el juego decide al jugar.
pub struct Samples<'a> {
    pub item: &'a dyn Fn(usize) -> Option<String>,
    /// Quien actúa, quien lo recibe y el objeto que se usa.
    pub by: String,
    pub to: String,
    pub thing: String,
    /// Renglones que caben en la ventana.
    pub rows: usize,
    pub drafts: &'a Drafts,
}

struct St<'a> {
    rom: &'a [u8],
    s: &'a Samples<'a>,
    out: Layout,
    page: Vec<Line>,
    line: Line,
    x: i32,
    font: usize,
    used: bool,
    /// La página abierta continúa a la anterior sin esperar al botón.
    scrolled: bool,
    own: usize,
    src: Src,
    /// Saltos ya seguidos: un guion que vuelve atrás no se repite.
    jumps: HashSet<usize>,
}

impl St<'_> {
    fn put(&mut self, ch: u8) {
        let w = glyph_width(self.rom, self.font, ch);
        self.line.glyphs.push(Glyph { x: self.x, ch, font: self.font });
        self.x += w;
        if ch != 0x50 {
            self.out.marks.push(Mark { page: self.out.pages.len() + (self.page.len() == self.s.rows) as usize, own: self.own, src: self.src });
            self.line.width = self.line.width.max(self.x - 1);
        }
        self.used = true;
    }
    fn put_str(&mut self, s: &str) {
        for b in s.chars().filter_map(char_to_byte) {
            self.put(b);
        }
    }
    fn newline(&mut self) {
        if self.page.len() == self.s.rows {
            self.out.long = true;
            self.scrolled = true;
            self.out.pages.push(std::mem::take(&mut self.page));
        }
        self.page.push(std::mem::take(&mut self.line));
        self.x = 0;
        self.used = false;
    }
    fn end_page(&mut self) {
        if self.used {
            self.newline();
        }
        if !self.page.is_empty() {
            let mut page = std::mem::take(&mut self.page);
            if self.scrolled {
                // Al subir el texto, los últimos renglones de antes siguen a la vista.
                let prev = self.out.pages.last().map_or(&[][..], |p| &p[..]);
                let from = prev.len().saturating_sub(self.s.rows.saturating_sub(page.len()));
                let mut all: Vec<Line> = prev[from..].iter().map(|l| Line { again: true, ..l.clone() }).collect();
                all.append(&mut page);
                page = all;
            }
            self.out.pages.push(page);
        }
        self.scrolled = false;
        self.line = Line::default();
        (self.x, self.used) = (0, false);
    }

    /// Dibuja `d` desde `start`. `place` dice de dónde es cada byte. Devuelve si se llegó a un fin.
    fn run(&mut self, d: &[u8], start: usize, base: usize, depth: usize, place: &dyn Fn(usize) -> Src) -> bool {
        let mut i = start;
        while i < d.len() && self.out.pages.len() < 60 {
            self.src = place(i);
            if let Src::Own(n) = self.src {
                self.own = n;
            }
            if let Src::Rom(a) = self.src {
                // Otra línea con cambios sin guardar: se dibuja lo escrito.
                let s = self.s;
                if let Some((b, end)) = s.drafts.get(&a) {
                    if self.run(b, 0, a, depth, &|n| Src::Slot(a, n)) {
                        return true;
                    }
                    i = *end;
                    continue;
                }
                if let Some(m) = moved(d, i) {
                    if self.run(&d[..m.at + m.len], m.at, 0, depth, &|n| Src::Slot(a, n - m.at)) {
                        return true;
                    }
                    i = m.end;
                    continue;
                }
            }
            let t = token(d, i);
            match t.kind {
                Kind::Char => self.put(d[i]),
                Kind::Bad => {}
                Kind::Code(c) => match c {
                    0x00 => return true,
                    0x01 => self.newline(),
                    // [68], [C6] y [C7] vacían o cierran la ventana: lo siguiente sale en otra.
                    0x02 | 0x68 | 0xC6 | 0xC7 => self.end_page(),
                    0x0C | 0x0D | 0x2E => self.put_str("Ness"),
                    0x0E => self.put_str("Paula"),
                    0x0F => self.put_str("Jeff"),
                    0x10 => self.put_str("Poo"),
                    0x11 => self.put_str("Filete"),
                    0x12 => self.put_str("Rockin"),
                    0x15 => self.put_str("King"),
                    0x2D => self.put_str("PSI Fuego α"),
                    0x63 | 0xAC => self.put_str("123"),
                    0x9F => self.put_str(&self.s.by),
                    0xAD => self.put_str(&self.s.to),
                    0x5F => self.x = d[i + 2] as i32,
                    0x60 => self.x += d[i + 2] as i32,
                    0x7B => self.font = 1,
                    0x7C => self.font = 0,
                    0x90 | 0xB8 => {
                        // El código 1A que sigue dice qué se escribe.
                        if let Some(&[0x1A, 0xFF, k, _]) = d.get(i + 3..i + 7).and_then(|x| <&[u8; 4]>::try_from(x).ok()) {
                            let id = d[i + 2] as usize;
                            let s = match k {
                                2 if id > 0 => (self.s.item)(id - 1),
                                2 => Some(self.s.thing.clone()),
                                1 => Some(["Ness", "Ness", "Paula", "Jeff", "Poo"].get(id).unwrap_or(&"Ness").to_string()),
                                4 => Some("123".into()),
                                _ => None,
                            };
                            self.put_str(&s.unwrap_or_default());
                            i += 7;
                            continue;
                        }
                    }
                    0x80 | 0x86 | 0x95 => {
                        let dest = token_refs(d, i, t, base).first().map(|r| r.dest).filter(|&a| a < self.rom.len());
                        let rom = self.rom;
                        if c == 0x86 {
                            if let (Some(a), true) = (dest, depth < 8) {
                                self.run(rom, a, 0, depth + 1, &Src::Rom);
                            }
                        } else {
                            // Un salto no vuelve: lo que hay detrás no se lee.
                            return match dest {
                                Some(a) if depth < 40 && self.jumps.insert(a) => self.run(rom, a, 0, depth + 1, &Src::Rom),
                                _ => true,
                            };
                        }
                    }
                    _ => {}
                },
            }
            i += t.len;
        }
        false
    }
}

/// Reparte `bytes` en páginas del alto de la ventana. `ascii`: pantalla de nombres.
pub fn layout(rom: &[u8], bytes: &[u8], base: usize, ascii: bool, s: &Samples) -> Layout {
    let mut st = St { rom, s, out: Layout::default(), page: Vec::new(), line: Line::default(), x: 0, font: 0, used: false, scrolled: false, own: 0, src: Src::Own(0), jumps: HashSet::new() };
    if ascii {
        for (n, &b) in bytes.iter().enumerate() {
            (st.own, st.src) = (n, Src::Own(n));
            st.put(b.wrapping_add(0x30));
        }
    } else {
        // Un salto final hacia otro guion no forma parte de esta línea.
        st.run(bytes, 0, base, 0, &Src::Own);
    }
    st.end_page();
    if st.out.pages.is_empty() {
        st.out.pages.push(vec![Line::default()]);
    }
    st.out
}
