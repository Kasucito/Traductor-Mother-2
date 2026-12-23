//! Lectura de los textos de MOTHER 2 siguiendo los punteros del juego.
//!
//! 1. Se lee el bloque de texto de principio a fin con la longitud exacta de cada código.
//! 2. Se corta en cada dirección a la que apunta el juego u otro texto: ninguna línea editable
//!    contiene un destino en su interior, así que editarla no puede descolocar un salto.
//! 3. Cada línea se asigna al personaje, objeto o acción que la usa, siguiendo sus saltos.

use crate::tablas as tb;
use crate::text::{decode, plain, token, token_refs, CharMap, Kind, Ref, Tok};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const JP_CRC: u32 = 0x0A44_569C;
/// Textos cortos: menús, nombres, estados.
const MISC: (usize, usize) = (0xC0_0000, 0xC1_0000);
/// Diálogos, combate y ayudas.
const MAIN: (usize, usize) = (0xC1_0000, 0xE0_0000);
pub const FREE_END: usize = MAIN.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryMode {
    /// En su sitio; lo que sobra se salta o se rellena.
    Fixed,
    /// Relleno con ceros.
    FixedZero,
    /// Longitud (u32) delante del texto.
    LenPrefixed,
    /// Pantalla de nombres (ASCII, relleno con ceros).
    AsciiFixedZero,
}

impl EntryMode {
    pub fn key(self) -> &'static str {
        match self {
            EntryMode::Fixed => "fixed",
            EntryMode::FixedZero => "fixed_zero",
            EntryMode::LenPrefixed => "len_prefixed",
            EntryMode::AsciiFixedZero => "ascii_fixed_zero",
        }
    }
    pub fn from_key(s: &str) -> Self {
        match s {
            "len_prefixed" => EntryMode::LenPrefixed,
            "fixed_zero" => EntryMode::FixedZero,
            "ascii_fixed_zero" => EntryMode::AsciiFixedZero,
            _ => EntryMode::Fixed,
        }
    }
    /// Bytes que ocupa en la ROM.
    fn span(self, max_len: usize) -> usize {
        max_len + if self == EntryMode::LenPrefixed { 4 } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    None,
    Npc,
    Enemy,
    Item,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    All,
    Npcs,
    MapObjects,
    Events,
    Doors,
    Phone,
    Shared,
    Orphans,
    Encounters,
    PartyActions,
    EnemyActions,
    BothActions,
    LevelUp,
    Prayers,
    System,
    EnemyNames,
    ItemHelp,
    PsiHelp,
    ItemNames,
    Menus,
    Status,
    PsiNames,
    Naming,
    Foods,
    Things,
}

pub struct CatGroup {
    pub label: &'static str,
    pub cats: &'static [Category],
}

pub const CAT_GROUPS: &[CatGroup] = &[
    CatGroup { label: "Todos los textos", cats: &[Category::All] },
    CatGroup {
        label: "Diálogos e historia",
        cats: &[
            Category::Npcs, Category::MapObjects, Category::Events, Category::Doors,
            Category::Phone, Category::Shared, Category::Orphans,
        ],
    },
    CatGroup {
        label: "Combate",
        cats: &[
            Category::PartyActions, Category::EnemyActions, Category::BothActions,
            Category::Encounters, Category::LevelUp, Category::Prayers,
            Category::System, Category::EnemyNames,
        ],
    },
    CatGroup { label: "Objetos y PSI", cats: &[Category::ItemHelp, Category::ItemNames, Category::PsiHelp, Category::PsiNames] },
    CatGroup { label: "Menús y nombres", cats: &[Category::Menus, Category::Status, Category::Naming, Category::Foods, Category::Things] },
];

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::All => "Todas las líneas",
            Category::Npcs => "Personajes",
            Category::MapObjects => "Carteles y objetos del mapa",
            Category::Events => "Escenas y eventos",
            Category::Doors => "Puertas y zonas",
            Category::Phone => "Teléfono",
            Category::Shared => "Compartidos por varios guiones",
            Category::Orphans => "Sin uso conocido",
            Category::Encounters => "Aparición y derrota de enemigos",
            Category::PartyActions => "Acciones del grupo",
            Category::EnemyActions => "Acciones de enemigos",
            Category::BothActions => "Acciones de los dos bandos",
            Category::LevelUp => "Subida de nivel",
            Category::Prayers => "Rezos contra Giygas",
            Category::System => "Mensajes del sistema",
            Category::EnemyNames => "Nombres de enemigos",
            Category::ItemHelp => "Ayuda de objetos",
            Category::PsiHelp => "Ayuda de PSI",
            Category::ItemNames => "Nombres de objetos",
            Category::Menus => "Menús y opciones",
            Category::Status => "Ventana de estado",
            Category::PsiNames => "Textos y nombres de PSI",
            Category::Naming => "Pantalla de nombres",
            Category::Foods => "Comidas favoritas",
            Category::Things => "Cosas favoritas",
        }
    }
    pub fn group(self) -> usize {
        CAT_GROUPS.iter().position(|g| g.cats.contains(&self)).unwrap_or(0)
    }
    /// Ancho de la ventana de ayuda; los diálogos y el combate usan `window_size`.
    fn window_width(self) -> Option<i32> {
        match self {
            Category::ItemHelp | Category::PsiHelp => Some(168),
            Category::Menus | Category::Status | Category::PsiNames | Category::ItemNames | Category::EnemyNames
            | Category::Naming | Category::Foods | Category::Things => None,
            _ => Some(144),
        }
    }
}

/// Nombres que pueden salir en `[ATACANTE]` y `[OBJETIVO]`, un bit por cada uno.
pub const NESS: u8 = 1;
pub const PAULA: u8 = 2;
pub const JEFF: u8 = 4;
pub const POO: u8 = 8;
pub const PARTY: u8 = 15;
pub const ENEMY: u8 = 16;
pub const PARTY_NAMES: [(u8, &str); 4] = [(NESS, "Ness"), (PAULA, "Paula"), (JEFF, "Jeff"), (POO, "Poo")];

/// Ventanas en las que puede salir un texto, un bit por cada una.
pub const FIELD: u8 = 1;
pub const BATTLE: u8 = 2;

/// Ancho útil y renglones de cada ventana, medidos en capturas del juego.
pub fn window_size(win: u8) -> (i32, usize) {
    if win & BATTLE > 0 { (176, 2) } else { (144, 3) }
}

/// Quién actúa y quién lo recibe en un mensaje de combate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub by: u8,
    pub to: u8,
    /// Enemigos concretos que lo usan. Vacío: cualquiera.
    pub foes: Vec<usize>,
    /// Objetos que lo usan. Vacío: cualquiera.
    pub items: Vec<usize>,
    /// `FIELD`, `BATTLE` o las dos.
    pub win: u8,
}

impl Default for Who {
    fn default() -> Self {
        Who { by: PARTY | ENEMY, to: PARTY | ENEMY, foes: Vec::new(), items: Vec::new(), win: FIELD }
    }
}

impl Who {
    fn join(&mut self, o: &Who) {
        self.by |= o.by;
        self.to |= o.to;
        self.win |= o.win;
        self.foes.extend(o.foes.iter().filter(|f| !self.foes.contains(f)).copied().collect::<Vec<_>>());
        self.items.extend(o.items.iter().filter(|f| !self.items.contains(f)).copied().collect::<Vec<_>>());
    }
    /// El único del grupo que lo puede hacer, si solo hay uno.
    pub fn only(&self) -> Option<&'static str> {
        PARTY_NAMES.iter().find(|n| n.0 == self.by).map(|n| n.1)
    }
}

const SPY: usize = 6;
const PRAY: usize = 7;
/// Los nueve rezos contra Giygas.
const FINAL_PRAYERS: std::ops::RangeInclusive<usize> = 291..=299;
const ITEM_DATA: usize = 0xB1D62C;
/// Datos de cada enemigo: 64 bytes que empiezan por sus dos mensajes.
const FOE_ACTIONS: usize = 0x739D44;

/// Quién usa cada acción de combate, sacado de los datos de enemigos, objetos y PSI de la ROM.
fn actors(rom: &[u8]) -> HashMap<usize, Who> {
    let word = |a: usize| u16::from_le_bytes([rom[a], rom[a + 1]]) as usize;
    let mut by: HashMap<usize, Who> = tb::ACCIONES.iter().map(|a| (a.0 as usize, Who { by: 0, to: 0, foes: Vec::new(), items: Vec::new(), win: 0 })).collect();
    for foe in 1..=230 {
        for n in 0..5 {
            if let Some(w) = by.get_mut(&word(FOE_ACTIONS + 64 * foe + 2 * n)) {
                w.by |= ENEMY;
                if !w.foes.contains(&foe) {
                    w.foes.push(foe);
                }
            }
        }
    }
    for i in 1..=252 {
        let a = ITEM_DATA + 20 * i;
        if let Some(w) = by.get_mut(&word(a + 4)) {
            w.by |= rom[a + 3] & PARTY;
            w.items.push(i);
            // Tipo del objeto: la comida y las medicinas valen en los dos sitios; el resto lo dicen
            // los bits 2 (combate) y 3 (fuera).
            let t = rom[a + 2];
            w.win |= match (t & 0xF0, t & 0xC) {
                (0x30, 4) => BATTLE,
                (0x30, 8 | 12) => FIELD,
                _ => FIELD | BATTLE,
            };
        }
    }
    for &(_, loc) in tb::AYUDA_PSI {
        // Fila de la PSI: …, acción, y el nivel en que la aprende cada uno.
        let a = loc as usize - 12;
        let mut m = 0;
        for (n, who) in [NESS, PAULA, POO].into_iter().enumerate() {
            if rom[a + 6 + n] > 0 {
                m |= who;
            }
        }
        // Sin nivel para nadie: PSI Estelar, que Poo aprende en la historia.
        if let Some(w) = by.get_mut(&word(a + 4)) {
            w.by |= if m == 0 { POO } else { m };
            // 1 = fuera, 2 = combate, 3 = los dos.
            w.win |= rom[a + 3] & 3;
        }
    }
    for &(k, loc) in tb::ACCIONES {
        let k = k as usize;
        // Cabecera: a quién va dirigida (1 = a su bando), …, tipo (3 = PSI, 4 = objeto).
        let h = &rom[loc as usize - 4..loc as usize];
        let w = by.get_mut(&k).unwrap();
        w.by |= match k {
            // Órdenes del menú de combate y estados, que no salen en ninguna tabla.
            4 | 252..=255 | 280 => PARTY | ENEMY,
            // El ataque a distancia no es solo de Jeff: cualquiera puede llevar yo-yo o tirachinas.
            5 | 8 | 279 => PARTY,
            SPY => JEFF,
            PRAY => PAULA,
            9 => POO,
            251 => NESS,
            _ if FINAL_PRAYERS.contains(&k) => PAULA,
            _ if w.by != 0 => 0,
            _ if matches!(h[2], 3 | 4) => PARTY,
            _ => ENEMY,
        };
        if w.by & ENEMY > 0 || w.win == 0 {
            w.win |= BATTLE;
        }
        if (1..=3).contains(&k) {
            // «Pero no ocurre nada» y «no sabe usar»: con cualquier objeto.
            w.win = FIELD | BATTLE;
        }
        let (own, other) = (w.by & PARTY > 0, w.by & ENEMY > 0);
        let ally = h[0] == 1;
        let (party, enemy) = if ally { (own, other) } else { (other, own) };
        w.to = (party as u8 * PARTY) | (enemy as u8 * ENEMY);
    }
    by
}

/// Mensajes del sistema que solo pueden hablar de alguien del grupo.
fn system_who(k: usize) -> Who {
    let mut w = Who::default();
    w.win = match k {
        0 | 1 | 4 | 5 | 18 | 19 | 235.. => FIELD,
        8..=15 | 25 | 26 | 28..=91 | 94..=133 | 150..=170 | 191..=234 => BATTLE,
        _ => FIELD | BATTLE,
    };
    match k {
        // Equiparse, regalos, «Miel de Mosca» y avisos de estado.
        20 | 22 | 24 | 191 | 192 | 234 | 264 => w.by = PARTY,
        // Desmayarse, revivir y las subidas que dan las cápsulas.
        132 | 149 | 175 | 181 | 183 | 185 => w.to = PARTY,
        // Poo se transforma en un enemigo.
        102 | 103 => (w.by, w.to) = (POO, ENEMY),
        _ => {}
    }
    w
}

#[derive(Clone, Debug)]
pub struct TextEntry {
    pub label: String,
    pub offset: usize,
    pub max_len: usize,
    pub mode: EntryMode,
    pub kind: GroupKind,
    pub cat: Category,
    /// Guion al que pertenece (primera dirección del guion).
    pub group: usize,
    pub line: usize,
    pub total: usize,
    /// Cuántos guiones distintos usan esta línea.
    pub used_by: usize,
    /// Desde cuántos sitios la insertan otros textos con [LLAMA].
    pub calls: usize,
    pub city: &'static str,
    /// Inicio del guion equivalente en la ROM japonesa.
    pub jp: Option<usize>,
    /// Número en la tabla de menús, si forma parte de la ventana de estado.
    pub status: Option<usize>,
    pub who: Who,
    /// Sitios de la tabla de menús que llevan a este texto: (posición, base del desplazamiento).
    pub table: Vec<(usize, usize)>,
}

impl TextEntry {
    fn new(cat: Category, kind: GroupKind, label: String, offset: usize, max_len: usize, mode: EntryMode) -> Self {
        TextEntry {
            label, offset, max_len, mode, kind, cat, group: offset, line: 1, total: 1, used_by: 1, calls: 0, city: "", jp: None, status: None, who: Who::default(), table: Vec::new(),
        }
    }
    pub fn manual(offset: usize, max_len: usize) -> Self {
        Self::new(Category::Orphans, GroupKind::None, format!("Manual 0x{offset:07X}"), offset, max_len, EntryMode::Fixed)
    }
    /// Ancho que no se puede pasar: el de la ventana más estrecha en que sale el texto.
    pub fn width_limit(&self) -> Option<i32> {
        self.width_in(if self.who.win & FIELD > 0 { FIELD } else { BATTLE })
    }
    /// Ancho útil de la ventana del juego, si se conoce.
    pub fn width_in(&self, win: u8) -> Option<i32> {
        self.cat.window_width().map(|w| if w == 144 { window_size(win).0 } else { w })
    }
    pub fn group_key(&self) -> String {
        format!("guion_{:06X}", self.group)
    }
    /// Los diálogos pueden seguir en otra parte de la ROM, y los menús que el juego busca en una
    /// tabla también: basta con cambiarla. Los nombres de objetos y enemigos no se trasladan,
    /// porque el juego los copia a huecos de tamaño fijo.
    pub fn can_move(&self) -> bool {
        let main = (MAIN.0..MAIN.1).contains(&self.offset);
        self.mode == EntryMode::Fixed && self.max_len >= 6 && (main || !self.table.is_empty())
    }
    /// Hace que la tabla de menús lleve a `at`.
    pub fn point_table(&self, rom: &mut [u8], at: usize) {
        for &(loc, base) in &self.table {
            rom[loc..loc + 4].copy_from_slice(&((at as i64 - base as i64) as i32).to_le_bytes());
        }
    }
    pub fn end(&self) -> usize {
        self.offset + self.mode.span(self.max_len)
    }
}

// ---------------------------------------------------------------- Leer y escribir una línea

fn ends_with_end0(b: &[u8]) -> bool {
    let (mut i, mut last) = (0, false);
    while i < b.len() {
        let t = token(b, i);
        last = t.kind == Kind::Code(0);
        i += t.len;
    }
    last
}

/// Relleno al final de una línea: espacios tras [END0], o un salto hasta el final del hueco.
/// Devuelve dónde acaba el texto de verdad.
fn content_len(b: &[u8], base: usize) -> usize {
    let mut i = 0;
    while i < b.len() {
        let t = token(b, i);
        match t.kind {
            Kind::Code(0) if b[i + 2..].iter().all(|&x| x == 0x50) => return i + 2,
            Kind::Code(0x80) => {
                let r = token_refs(b, i, t, base);
                if r[0].dest == base + b.len() && b[i + 6..].iter().all(|&x| x == 0x50) {
                    return i;
                }
            }
            _ => {}
        }
        i += t.len;
    }
    b.len()
}

/// Texto trasladado a la zona libre.
#[derive(Clone, Copy, Debug)]
pub struct Moved {
    /// Dónde está ahora y cuánto ocupa.
    pub at: usize,
    pub len: usize,
    /// Fin del hueco original.
    pub end: usize,
}

/// Marca delante de cada texto trasladado. El juego nunca llega a leerla.
/// Es larga para no confundirla con argumentos de órdenes del juego.
const MARK: [u8; 6] = [0xFF, 0xFF, 0x4D, 0x32, 0x54, 0x52];
/// Lo que ocupa trasladar un texto, además del propio texto.
pub const MOVE_COST: usize = MARK.len() + 6;

/// ¿Empieza en `i` el hueco de un texto trasladado?
///
/// Hueco: `[80 FF → texto]` y espacios. Zona libre: marca, texto y `[80 FF → fin del hueco]`.
pub fn moved(d: &[u8], i: usize) -> Option<Moved> {
    if d.get(i..i + 6)?[..2] != [0x80, 0xFF] {
        return None;
    }
    let at = token_refs(d, i, token(d, i), 0)[0].dest;
    if !(i + 6 + MARK.len()..MAIN.1).contains(&at) || d.get(at - MARK.len()..at)? != MARK {
        return None;
    }
    let mut p = at;
    while p < d.len() && p < at + 16_000 {
        let t = token(d, p);
        match t.kind {
            Kind::Bad => return None,
            Kind::Code(0x80) => {
                let end = token_refs(d, p, t, 0)[0].dest;
                if end >= i + 6 && end < at && d[i + 6..end].iter().all(|&b| b == 0x50) {
                    return Some(Moved { at, len: p - at, end });
                }
            }
            _ => {}
        }
        p += t.len;
    }
    None
}

/// Ajusta las direcciones relativas de un texto que cambia de sitio.
fn rebase(b: &mut [u8], from: usize, to: usize) {
    let mut i = 0;
    while i < b.len() {
        let t = token(b, i);
        for r in token_refs(b, i, t, from) {
            if !r.abs {
                crate::text::write_ref(b, to, Ref { loc: r.loc - from + to, ..r }, r.dest);
            }
        }
        i += t.len;
    }
}

pub fn is_moved(rom: &[u8], e: &TextEntry) -> bool {
    e.can_move() && moved(rom, e.offset).is_some_and(|m| m.end == e.end())
}

/// Escribe todos los textos trasladados, uno tras otro, desde `start`.
/// Rehacer la zona entera cada vez evita huecos y restos de versiones anteriores.
pub fn write_moved(rom: &mut [u8], start: usize, texts: &[(TextEntry, Vec<u8>)]) -> Result<(), String> {
    let need: usize = texts.iter().map(|t| t.1.len() + MOVE_COST).sum::<usize>() + 3;
    if start + need > MAIN.1 {
        return Err("No queda sitio en la zona libre de la ROM.".into());
    }
    rom[start..MAIN.1].fill(0xFF);
    let jump = |rom: &mut [u8], at: usize, dest: usize| {
        rom[at..at + 2].copy_from_slice(&[0x80, 0xFF]);
        crate::text::write_ref(rom, 0, Ref { loc: at + 2, dest, abs: false }, dest);
    };
    let mut p = start;
    for (e, b) in texts {
        rom[p..p + MARK.len()].copy_from_slice(&MARK);
        p += MARK.len();
        let mut b = b.clone();
        rebase(&mut b, e.offset, p);
        rom[e.offset..e.end()].fill(0x50);
        // En los menús este salto solo sirve para reconocer el texto; el juego usa la tabla.
        jump(rom, e.offset, p);
        e.point_table(rom, p);
        rom[p..p + b.len()].copy_from_slice(&b);
        p += b.len();
        jump(rom, p, e.end());
        p += 6;
    }
    if !texts.is_empty() {
        // Cierre: deja claro dónde acaba el bloque de texto.
        rom[p..p + 3].copy_from_slice(&[0x70, 0x00, 0xFF]);
    }
    Ok(())
}

/// Principio de la zona libre, contando desde ahí los textos ya trasladados.
pub fn free_start(rom: &[u8], entries: &[TextEntry]) -> usize {
    entries.iter().filter(|e| e.can_move())
        .filter_map(|e| moved(rom, e.offset)).map(|m| m.at - MARK.len()).min()
        .unwrap_or_else(|| main_end(rom))
}

pub fn free_total(start: usize) -> usize {
    MAIN.1.saturating_sub(start + 3)
}

/// Bytes de una línea, sin el relleno, como si estuviera en su sitio.
pub fn read_entry(rom: &[u8], e: &TextEntry) -> Vec<u8> {
    let Some(s) = rom.get(e.offset..e.end()) else { return Vec::new() };
    match e.mode {
        EntryMode::LenPrefixed => {
            let n = u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize;
            s[4..4 + n.min(e.max_len)].to_vec()
        }
        EntryMode::FixedZero | EntryMode::AsciiFixedZero => {
            let n = s.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
            s[..n].to_vec()
        }
        EntryMode::Fixed => match moved(rom, e.offset) {
            Some(m) if m.end == e.end() => {
                let mut b = rom[m.at..m.at + m.len].to_vec();
                rebase(&mut b, m.at, e.offset);
                b
            }
            _ => s[..content_len(s, e.offset)].to_vec(),
        },
    }
}

/// Bytes exactos que quedarán en la ROM, con el relleno.
///
/// Si la línea no acaba en [END0], rellenar con espacios haría que el juego los dibujase (y
/// saltase de línea al pasarse de ancho). A partir de 6 bytes se escribe un salto al final.
pub fn padded(e: &TextEntry, b: &[u8]) -> Vec<u8> {
    let b = &b[..b.len().min(e.max_len)];
    match e.mode {
        EntryMode::LenPrefixed => {
            let mut v = (b.len() as u32).to_le_bytes().to_vec();
            v.extend_from_slice(b);
            v.resize(4 + e.max_len, 0);
            v
        }
        EntryMode::FixedZero | EntryMode::AsciiFixedZero => {
            let mut v = b.to_vec();
            v.resize(e.max_len, 0);
            v
        }
        EntryMode::Fixed => {
            let mut v = b.to_vec();
            let free = e.max_len - b.len();
            if free >= 6 && !ends_with_end0(b) {
                v.extend([0x80, 0xFF]);
                v.extend(((free - 2) as u32).to_le_bytes());
            }
            v.resize(e.max_len, 0x50);
            v
        }
    }
}

pub fn write_entry(rom: &mut [u8], e: &TextEntry, b: &[u8]) {
    if e.end() <= rom.len() {
        let v = padded(e, b);
        rom[e.offset..e.offset + v.len()].copy_from_slice(&v);
    }
}

/// Quita los espacios tras [END0]. Si ahí hay texto de verdad, falla: el juego no lo mostraría.
pub fn cut_after_end(b: &mut Vec<u8>) -> bool {
    let mut i = 0;
    while i < b.len() {
        let t = token(b, i);
        i += t.len;
        if t.kind == Kind::Code(0) {
            let ok = b[i..].iter().all(|&x| x == 0x50);
            b.truncate(i);
            return ok;
        }
    }
    true
}

/// Si el texto original cerraba con [END0] y el nuevo no, lo añade.
pub fn keep_ending(old: &[u8], new: &mut Vec<u8>) {
    if ends_with_end0(old) && !ends_with_end0(new) {
        new.extend([0x00, 0xFF]);
    }
}

// ---------------------------------------------------------------- Punteros

fn u32le(rom: &[u8], o: usize) -> u32 {
    rom.get(o..o + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

#[derive(Clone, Copy)]
struct Root {
    cat: Category,
    idx: usize,
    loc: usize,
    /// 0 = principal, 1 = secundario.
    part: usize,
}

fn roots() -> Vec<Root> {
    let mut v = Vec::with_capacity(3300);
    let mut add = |cat, part, t: &[(u16, u32)]| {
        v.extend(t.iter().map(|&(i, l)| Root { cat, idx: i as usize, loc: l as usize, part }))
    };
    add(Category::Npcs, 0, tb::PERSONAJES);
    add(Category::Npcs, 1, tb::PERSONAJES_2);
    add(Category::ItemHelp, 0, tb::AYUDA_ITEMS);
    add(Category::PsiHelp, 0, tb::AYUDA_PSI);
    add(Category::BothActions, 0, tb::ACCIONES);
    add(Category::Encounters, 0, tb::ENCUENTROS);
    add(Category::Encounters, 1, tb::DERROTAS);
    add(Category::Prayers, 0, tb::REZOS);
    add(Category::Phone, 0, tb::TELEFONO);
    add(Category::MapObjects, 0, tb::OBJETOS_MAPA);
    add(Category::Events, 0, tb::EVENTOS);
    add(Category::Doors, 0, tb::PUERTAS);
    add(Category::System, 0, tb::SISTEMA);
    v
}

fn root_dest(rom: &[u8], r: &Root) -> usize {
    (u32le(rom, r.loc) & 0x01FF_FFFF) as usize
}

/// ¿Lleva la ROM una traducción con el formato del parche (texto en 0xC10000)?
pub fn has_patch(rom: &[u8]) -> bool {
    rom.len() >= MAIN.1
        && roots().iter().filter(|r| (MAIN.0..MAIN.1).contains(&root_dest(rom, r))).count() > 3000
}

fn main_end(rom: &[u8]) -> usize {
    let mut e = MAIN.1;
    while e > MAIN.0 && matches!(rom[e - 1], 0 | 0xFF) {
        e -= 1;
    }
    (e + 2).min(MAIN.1) // El último [00 FF] también se había recortado.
}

// ---------------------------------------------------------------- Lectura lineal

struct Bank {
    base: usize,
    end: usize,
    toks: Vec<(usize, Tok)>,
    /// ¿Empieza aquí una letra o un código?
    start: Vec<bool>,
    refs: Vec<(usize, Ref)>,
}

impl Bank {
    fn is_start(&self, a: usize) -> bool {
        a >= self.base && self.start.get(a - self.base).copied().unwrap_or(false)
    }
    fn at(&self, a: usize) -> usize {
        self.toks.partition_point(|t| t.0 < a)
    }
    /// Letra o código que contiene la dirección.
    fn containing(&self, a: usize) -> Option<(usize, Tok)> {
        let k = self.toks.partition_point(|t| t.0 <= a);
        k.checked_sub(1).map(|k| self.toks[k])
    }
}

fn parse_bank(rom: &[u8], targets: &HashSet<usize>) -> Bank {
    let (base, end) = (MAIN.0, main_end(rom));
    let d = &rom[..end];
    let mut b = Bank { base, end, toks: Vec::with_capacity(end - base), start: vec![false; end - base + 1], refs: Vec::new() };
    let mut i = base;
    while i < end {
        let mut t = token(d, i);
        // Un destino dentro de un «código», justo tras un fin de texto, indica que no era un
        // código sino una letra seguida de un FF suelto (p. ej. «?» + FF).
        if t.len > 2 && (i + 1..i + t.len).any(|a| targets.contains(&a) && a >= i + 3 && d[a - 2] == 0 && d[a - 1] == 0xFF && token(d, a).kind != Kind::Bad)
            && d[i] >= 0x60
            && !matches!(t.kind, Kind::Code(0x80..=0x82 | 0x86 | 0x95 | 0xBD))
        {
            t = Tok { len: 1, kind: Kind::Char };
        }
        b.start[i - base] = true;
        b.toks.push((i, t));
        for r in token_refs(d, i, t, 0) {
            b.refs.push((i, r));
        }
        i += t.len;
    }
    b.start[end - base] = true;
    b
}

fn load_bank(rom: &[u8], rs: &[Root]) -> (Bank, HashSet<usize>) {
    let mut targets: HashSet<usize> = rs.iter().map(|r| root_dest(rom, r)).collect();
    let first = parse_bank(rom, &targets);
    targets.extend(first.refs.iter().map(|r| r.1.dest));
    let b = parse_bank(rom, &targets);
    targets.extend(b.refs.iter().map(|r| r.1.dest));
    (b, targets)
}

// ---------------------------------------------------------------- Integridad

#[derive(Clone, Debug)]
pub enum Problem {
    /// Una dirección cae en medio de otra letra o código.
    /// `refs` son todos los sitios que llevan a ese mismo punto.
    Jump { from: String, src: usize, dest: usize, refs: Vec<Ref>, options: Vec<usize> },
    /// Byte FF suelto o código inexistente.
    Broken { at: usize, text: String, spare: bool },
}

/// Busca direcciones descolocadas y códigos rotos en toda la traducción.
pub fn check(rom: &[u8], cm: &CharMap) -> Vec<Problem> {
    if !has_patch(rom) {
        return Vec::new();
    }
    let rs = roots();
    let (b, _) = load_bank(rom, &rs);
    let mut out = Vec::new();

    let mut prev_bad = 0;
    for &(i, t) in &b.toks {
        if t.kind == Kind::Bad {
            if i != prev_bad + 1 {
                let a = i.saturating_sub(24).max(b.base);
                let k = b.at(a);
                let a = b.toks[k].0;
                let z = b.toks[(b.at(i) + 20).min(b.toks.len() - 1)].0;
                out.push(Problem::Broken { at: i, text: decode(&rom[a..z], a, cm), spare: rom[i] == 0xFF });
            }
            prev_bad = i;
        }
    }

    let bad = |d: usize| -> bool {
        !b.is_start(d) || d >= b.end || b.toks.get(b.at(d)).is_some_and(|t| t.1.kind == Kind::Bad)
    };
    // Cae en una letra válida, pero a mitad de frase: el texto se movió y el puntero no.
    let mid = |d: usize, root: bool| -> bool {
        let mut k = b.at(d);
        let letter = |k: usize| b.toks[k].1.kind == Kind::Char && crate::text::byte_to_char(rom[b.toks[k].0]).is_some_and(char::is_alphabetic);
        if k == 0 || k >= b.toks.len() {
            return false;
        }
        if letter(k) && letter(k - 1) {
            return true;
        }
        if !root {
            return false;
        }
        // Los punteros a ayudas y enemigos van siempre al principio de un texto.
        while k > 0 && rom[b.toks[k - 1].0] == 0x50 && b.toks[k - 1].1.kind == Kind::Char {
            k -= 1;
        }
        k > 0 && !matches!(b.toks[k - 1].1.kind, Kind::Code(0 | 0x80) | Kind::Bad)
    };
    let options = |d: usize, block_first: bool| -> Vec<usize> {
        if d < b.base || d >= b.end {
            return Vec::new();
        }
        let Some((s, t)) = b.containing(d) else { return Vec::new() };
        // Principio del texto que contiene el destino.
        let mut k = b.at(s);
        while k > 0 && !matches!(b.toks[k - 1].1.kind, Kind::Code(0 | 0x80)) {
            k -= 1;
        }
        while (matches!(b.toks[k].1.kind, Kind::Bad) || rom[b.toks[k].0] == 0x50 && rom.get(b.toks[k].0 + 1) == Some(&0x50)) && k + 1 < b.toks.len() {
            k += 1;
        }
        let block = b.toks[k].0;
        let next = s + t.len;
        let mut v = if matches!(t.kind, Kind::Bad | Kind::Code(0 | 0x80)) { vec![next, s, block] } else { vec![s, next, block] };
        // Un destino que ya no muestra ni hace nada: seguramente buscaba el texto siguiente.
        let useful = |a: usize| {
            b.toks[b.at(a)..].iter().take_while(|t| !matches!(t.1.kind, Kind::Code(0)))
                .any(|t| match t.1.kind { Kind::Char => rom[t.0] > 0x50, Kind::Code(c) => !matches!(c, 1 | 2 | 0x1D | 0x22), _ => false })
        };
        if !useful(v[0]) {
            let mut q = b.at(v[0]);
            while q + 1 < b.toks.len() && (matches!(b.toks[q].1.kind, Kind::Bad | Kind::Code(0 | 1 | 2 | 0x1D | 0x22)) || rom[b.toks[q].0] == 0x50) {
                q += 1;
            }
            v.insert(0, b.toks[q].0);
        }
        if block_first {
            v.insert(0, block);
        }
        v.retain(|&a| !bad(a));
        let mut seen = HashSet::new();
        v.retain(|a| seen.insert(*a));
        v
    };
    let item_dest: HashSet<usize> = rs.iter().filter(|r| r.cat == Category::ItemHelp).map(|r| root_dest(rom, r)).collect();

    for r in &rs {
        let d = root_dest(rom, r);
        let m = !bad(d) && mid(d, matches!(r.cat, Category::ItemHelp | Category::PsiHelp | Category::Encounters));
        if bad(d) || m {
            out.push(Problem::Jump {
                from: format!("{} n.º {}", r.cat.label(), r.idx),
                src: r.loc,
                dest: d,
                refs: vec![Ref { loc: r.loc, dest: d, abs: true }],
                options: options(d, m || r.cat == Category::ItemHelp),
            });
        }
    }
    for &(src, r) in &b.refs {
        let m = !bad(r.dest) && r.dest.abs_diff(src) > 200 && mid(r.dest, false); // Cerca: ramas de una misma frase.
        // Los menús trasladados vuelven a su zona, fuera de este bloque.
        if (bad(r.dest) || m) && !(MISC.0..MISC.1).contains(&r.dest) {
            out.push(Problem::Jump {
                from: format!("Código en 0x{src:07X}"),
                src,
                dest: r.dest,
                refs: vec![r],
                options: options(r.dest, m || item_dest.contains(&r.dest)),
            });
        }
    }
    // Un solo aviso por destino, aunque lleguen a él decenas de punteros.
    let mut first: HashMap<usize, usize> = HashMap::new();
    let mut merged: Vec<Problem> = Vec::new();
    for p in out {
        if let Problem::Jump { dest, refs, .. } = &p {
            if let Some(&k) = first.get(dest) {
                if let Problem::Jump { refs: all, .. } = &mut merged[k] {
                    all.extend(refs);
                }
                continue;
            }
            first.insert(*dest, merged.len());
        }
        merged.push(p);
    }
    merged
}

// ---------------------------------------------------------------- Extracción

/// Lo que se dibuja o acompaña a la frase y puede quedarse dentro de una línea.
fn is_inline(c: u8) -> bool {
    matches!(c, 0x01 | 0x02 | 0x0C..=0x12 | 0x15 | 0x1A..=0x1B | 0x1D..=0x1F | 0x22..=0x2B | 0x2D | 0x2E | 0x57 | 0x5E..=0x60 | 0x63 | 0x86 | 0x90 | 0x9F | 0xAC | 0xAD)
}

/// Trozos editables: (inicio, fin). `cuts` son las direcciones a las que apunta algo.
fn segments(d: &[u8], b: &Bank, cuts: &HashSet<usize>, free: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let n = b.toks.len();
    let mut k = 0;
    while k < n {
        // Avanza hasta algo que se dibuje.
        let (s, t) = b.toks[k];
        if s >= free {
            break;
        }
        if let Some(m) = moved(d, s) {
            out.push((s, m.end));
            k = b.at(m.end);
            continue;
        }
        let starts = match t.kind {
            Kind::Char => true,
            Kind::Code(c) => is_inline(c) && !matches!(c, 0x01 | 0x02 | 0x1B | 0x1D..=0x1F | 0x22),
            Kind::Bad => false,
        };
        if !starts {
            k += 1;
            continue;
        }
        let mut end = s; // Fin de lo que ya forma parte de la línea.
        let mut visible = false;
        let mut logic = 0; // Códigos sin texto pendientes de saber si la frase sigue.
        let mut paused = false;
        while k < n {
            let (i, t) = b.toks[k];
            if i > s && cuts.contains(&i) {
                break;
            }
            match t.kind {
                Kind::Bad => break,
                Kind::Char => {
                    visible |= d[i] > 0x50 && d[i] != 0x70;
                    end = i + 1;
                    logic = 0;
                    paused &= d[i] == 0x50; // Un espacio suelto no continúa la frase.
                }
                Kind::Code(0) => {
                    if logic == 0 {
                        end = i + 2;
                        k += 1;
                        // Los espacios muertos que siguen al fin son sitio libre.
                        while k < n && d[b.toks[k].0] == 0x50 && b.toks[k].1.kind == Kind::Char && !cuts.contains(&b.toks[k].0) {
                            end = b.toks[k].0 + 1;
                            k += 1;
                        }
                    }
                    break;
                }
                Kind::Code(0x80) => {
                    // Relleno propio: salto por encima de espacios.
                    let dest = token_refs(d, i, t, 0)[0].dest;
                    if logic == 0 && dest >= i + 6 && dest <= b.end && d[i + 6..dest].iter().all(|&x| x == 0x50)
                        && !(i + 1..dest).any(|a| cuts.contains(&a)) && b.is_start(dest)
                    {
                        end = dest;
                        k = b.at(dest);
                    }
                    break;
                }
                Kind::Code(c) if is_inline(c) => {
                    visible |= !matches!(c, 0x01 | 0x02 | 0x1B | 0x1D | 0x22 | 0x57 | 0x5E..=0x60 | 0x90 | 0x86);
                    end = i + t.len;
                    logic = 0;
                    if matches!(c, 0x02 | 0x1D | 0x22) {
                        paused = true;
                    }
                }
                Kind::Code(c) => {
                    // Sonidos y órdenes en mitad de una frase no la parten; un salto, sí.
                    logic += 1;
                    if paused || logic > 2 || c == 0x03 || crate::text::code_ref(c).is_some() {
                        break;
                    }
                }
            }
            k += 1;
        }
        if visible && end > s {
            out.push((s, end));
        }
        k = k.max(b.at(end)).max(b.at(s) + 1);
    }
    out
}

struct Owner {
    root: usize,
    order: usize,
    count: usize,
    /// Todos los punteros que pasan por aquí.
    roots: Vec<usize>,
}

/// Recorre los guiones desde cada puntero y anota de quién es cada tramo.
fn ownership(b: &Bank, rs: &[Root], dests: &[usize], cuts: &HashSet<usize>) -> HashMap<usize, Owner> {
    // Tramos: de un corte (o fin) al siguiente. Cada uno sabe a dónde puede ir después.
    let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut cur = b.base;
    let mut go = Vec::new();
    let mut ri = 0;
    let mut after_end = true;
    for &(i, t) in &b.toks {
        if after_end || cuts.contains(&i) {
            if !after_end {
                go.push(i);
                next.insert(cur, std::mem::take(&mut go));
            }
            cur = i;
            go.clear();
        }
        after_end = false;
        while ri < b.refs.len() && b.refs[ri].0 == i {
            go.push(b.refs[ri].1.dest);
            ri += 1;
        }
        if matches!(t.kind, Kind::Code(0 | 0x80)) {
            next.insert(cur, std::mem::take(&mut go));
            after_end = true;
        }
    }
    let mut own: HashMap<usize, Owner> = HashMap::new();
    let mut order = 0;
    let mut done = HashSet::new();
    for ri in 0..rs.len() {
        if !done.insert(dests[ri]) {
            continue;
        }
        let mut seen = HashSet::new();
        let mut stack = vec![dests[ri]];
        while let Some(p) = stack.pop() {
            let Some(nx) = next.get(&p) else { continue };
            if !seen.insert(p) || seen.len() > 400 {
                continue;
            }
            order += 1;
            own.entry(p).and_modify(|o| {
                o.count += 1;
                o.roots.push(ri);
            }).or_insert(Owner { root: ri, order, count: 1, roots: vec![ri] });
            // Primero lo que sigue de corrido, luego los saltos en su orden.
            stack.extend(nx.iter().rev());
        }
    }
    own
}

/// Empareja cada tramo español con el japonés recorriendo los dos guiones a la vez.
fn pair_japanese(es: &[u8], jp: &[u8], rs: &[Root]) -> HashMap<usize, usize> {
    let mut map = HashMap::new();
    let mut stack: Vec<(usize, usize)> = rs.iter().map(|r| (root_dest(es, r), root_dest(jp, r))).collect();
    let walk = |d: &[u8], a: usize| -> Vec<(u8, usize)> {
        let (mut i, mut v) = (a, Vec::new());
        let mut back = None; // Fin del hueco, mientras se recorre un texto trasladado.
        let mut steps = 0;
        while i < d.len() && steps < 6000 {
            steps += 1;
            if let Some(m) = moved(d, i) {
                back = Some((m.at + m.len, m.end));
                i = m.at;
            }
            if let Some((_, end)) = back.filter(|b| b.0 == i) {
                back = None;
                i = end;
                continue;
            }
            let t = token(d, i);
            if let Kind::Code(c) = t.kind {
                v.extend(token_refs(d, i, t, 0).iter().map(|r| (c, r.dest)));
                if matches!(c, 0 | 0x80) {
                    break;
                }
            }
            i += t.len;
        }
        v
    };
    while let Some((a, j)) = stack.pop() {
        if a >= es.len() || j >= jp.len() || map.contains_key(&a) {
            continue;
        }
        map.insert(a, j);
        let (x, y) = (walk(es, a), walk(jp, j));
        // El parche añade llamadas propias; se comparan solo los códigos que coinciden en orden.
        let codes = |v: &[(u8, usize)]| v.iter().map(|r| r.0).collect::<Vec<_>>();
        if codes(&x) == codes(&y) {
            stack.extend(x.iter().zip(&y).map(|(p, q)| (p.1, q.1)));
        }
    }
    map
}

const ZONAS: &[(&str, &str)] = &[
    ("onett", "Onett"), ("twoson", "Twoson"), ("happy happy", "Happy Happy"), ("threed", "Threed"),
    ("winters", "Winters"), ("fourside", "Fourside"), ("moonside", "Moonside"), ("monotoli", "Fourside"),
    ("dunas", "Dusty Dunes"), ("summers", "Summers"), ("scaraba", "Scaraba"), ("dalaam", "Dalaam"),
    ("saturn", "Valle Saturno"), ("saturno", "Valle Saturno"), ("tenda", "Tenda"), ("tendas", "Tenda"),
    ("magicant", "Magicant"), ("giygas", "Giygas"),
];

fn find_zone(txt: &str) -> &'static str {
    let low = txt.to_lowercase();
    for &(kw, zone) in ZONAS {
        let mut from = 0;
        while let Some(p) = low[from..].find(kw) {
            let (a, z) = (from + p, from + p + kw.len());
            let edge = |c: Option<char>| c.map_or(true, |c| !c.is_alphanumeric());
            if edge(low[..a].chars().next_back()) && edge(low[z..].chars().next()) {
                return zone;
            }
            from = z;
        }
    }
    ""
}

/// Tablas de textos de menú: (posición, base, número de textos).
const MENU_TABLES: [(usize, usize, usize); 3] = [(0xB17EE4, 0xB17424, 157), (0xB194BC, 0xB18344, 252), (0xB19A64, 0xB198B4, 25)];

/// Cadenas de menú a las que el código del parche apunta directamente (sin tabla).
const MENU_FIJOS: &[usize] = &[
    0xC0422F, 0xC0423B, 0xC04250, 0xC04264, 0xC04278, 0xC0428C, 0xC042A0, 0xC042B4, 0xC042C8, 0xC042DC,
    0xC042F0, 0xC04304, 0xC04318, 0xC0432C, 0xC04340, 0xC04354, 0xC04368, 0xC0437C, 0xC04390, 0xC043A4,
    0xC043B8, 0xC043CC, 0xC043E0, 0xC043F4, 0xC04408, 0xC0441C, 0xC04430, 0xC04444, 0xC04458, 0xC0446C,
    0xC0447C, 0xC0448C, 0xC0449C, 0xC044AC, 0xC044BC, 0xC044CC, 0xC044DC, 0xC044EC, 0xC044FC, 0xC0450C,
    0xC0451B, 0xC04522, 0xC04535, 0xC04546, 0xC04549, 0xC04568, 0xC0456F, 0xC04577, 0xC0457F, 0xC04585,
    0xC0458E, 0xC04595, 0xC0459D, 0xC045A5, 0xC045AB, 0xC045B3, 0xC045BC, 0xC045C5, 0xC045CC, 0xC045D4,
    0xC045DC, 0xC045E4, 0xC045E8, 0xC045F6, 0xC04604, 0xC04612, 0xC0461C, 0xC0462C, 0xC0463C, 0xC0464C,
    0xC0465C, 0xC0466C, 0xC0467C, 0xC0468C, 0xC0469C, 0xC046AC, 0xC046BC, 0xC046CC, 0xC046DC, 0xC046EC,
    0xC046FC,
];

/// Textos cortos (0xC00000): cada cadena acaba en [END0] y puede llevar ceros de relleno.
fn scan_misc(rom: &[u8], cm: &CharMap) -> Vec<TextEntry> {
    let end = MISC.1.min(rom.len());
    let mut lim = end;
    while lim > MISC.0 && matches!(rom[lim - 1], 0 | 0xFF) {
        lim -= 1;
    }
    // Las cadenas del juego se encuentran por sus tablas de desplazamientos.
    let table = |loc: usize, base: usize, n: usize| -> HashMap<usize, usize> {
        (0..n).map(|k| ((base as i64 + u32le(rom, loc + 4 + 4 * k) as i32 as i64) as usize, k)).collect()
    };
    let items = table(0xB1AF94, 0xB1A694, 253);
    let enemies = table(0xB1A2F0, 0xB19AD0, 231);
    let (items, enemies) = (fix_table(items, rom), fix_table(enemies, rom));
    let psi: HashMap<usize, usize> = fix_table(table(0xB194BC, 0xB18344, 252), rom);

    let menus = fix_table(table(0xB17EE4, 0xB17424, 157), rom);
    let opts = fix_table(table(0xB19A64, 0xB198B4, 25), rom);
    let known = |a: usize| MENU_FIJOS.contains(&a) || [&items, &enemies, &psi, &menus, &opts].iter().any(|t| t.contains_key(&a));

    let mut out = Vec::new();
    let mut i = MISC.0;
    let mut n_menu = 0;
    while i < lim + 1 && i < end {
        // Fin de la cadena.
        let (mut j, mut vis) = (i, false);
        let far = moved(rom, i);
        if let Some(m) = far {
            (j, vis) = (m.end, true);
        }
        while far.is_none() {
            if j >= end {
                return out;
            }
            let t = token(&rom[..end], j);
            vis |= t.kind == Kind::Char && rom[j] > 0x50;
            j += t.len;
            if t.kind == Kind::Code(0) {
                break;
            }
        }
        // Ceros de relleno (el último puede ser el de un [00 FF] vacío).
        let mut z = j;
        while z + 1 < end && rom[z] == 0 && rom[z + 1] != 0xFF {
            z += 1;
        }
        let zeros = far.is_none() && z > j;
        // Espacios sobrantes de una edición anterior, hasta la siguiente cadena del juego.
        let sp = z + rom[z..end].iter().take_while(|&&b| b == 0x50).count();
        if let Some(s) = (z..=sp).find(|&a| known(a)) {
            z = s;
        }
        if far.is_some() {
            z = j;
        }
        let at = far.map_or(i, |m| m.at); // Donde está el texto y a donde lleva la tabla.
        let txt = plain(&match far {
            Some(m) => decode(&rom[m.at..m.at + m.len], m.at, cm),
            None => decode(&rom[i..j], i, cm),
        });
        let dummy = (txt.starts_with("misc") || txt == "dummy" || txt == "null") && !items.contains_key(&i);
        if vis && !dummy {
            let mut status = None;
            let (cat, kind, label) = if let Some(k) = items.get(&i) {
                (Category::ItemNames, GroupKind::Item, format!("Objeto n.º {k}"))
            } else if let Some(k) = enemies.get(&i) {
                (Category::EnemyNames, GroupKind::Enemy, format!("Enemigo n.º {k}"))
            } else if let Some(k) = psi.get(&at) {
                (Category::PsiNames, GroupKind::None, format!("Texto de PSI n.º {k}"))
            } else if let Some(&k) = menus.get(&at).filter(|&&k| crate::estado::is_status(k)) {
                status = Some(k);
                let l = match k {
                    crate::estado::LABELS => "Estado: etiquetas".into(),
                    crate::estado::HINT => "Estado: aviso de PSI".into(),
                    k => format!("Estado: problema {}", k - 127),
                };
                (Category::Status, GroupKind::None, l)
            } else {
                n_menu += 1;
                (Category::Menus, GroupKind::None, format!("Menú n.º {n_menu}"))
            };
            let mode = if zeros { EntryMode::FixedZero } else { EntryMode::Fixed };
            let mut e = TextEntry::new(cat, kind, label, i, z - i, mode);
            e.status = status;
            for (loc, base, n) in MENU_TABLES {
                e.table.extend((0..n).map(|k| loc + 4 + 4 * k).filter(|&l| (base as i64 + u32le(rom, l) as i32 as i64) as usize == at).map(|l| (l, base)));
            }
            out.push(e);
        }
        i = z;
    }
    out
}

fn fix_table(t: HashMap<usize, usize>, rom: &[u8]) -> HashMap<usize, usize> {
    t.into_iter()
        .filter(|(a, _)| (MISC.0..MAIN.1).contains(a) && *a < rom.len() && (*a == MISC.0 || matches!(rom[a - 1], 0 | 0x50 | 0xFF) || rom[a - MARK.len()..*a] == MARK))
        .collect()
}

fn fixed_entries() -> Vec<TextEntry> {
    let mut v = Vec::new();
    for &(label, off, len) in &[
        ("Ness", 0x37E5DC, 19), ("Paula", 0x37E5F0, 15), ("Jeff", 0x37E600, 19), ("Poo", 0x37E614, 23),
        ("Mascota", 0x37E62C, 15), ("Pregunta: comida favorita", 0x37E63C, 23), ("Pregunta: cosa favorita", 0x37E654, 27),
    ] {
        v.push(TextEntry::new(Category::Naming, GroupKind::Npc, label.into(), off, len, EntryMode::AsciiFixedZero));
    }
    for (cat, base, name) in [(Category::Foods, 0x2B9D94, "Comida favorita"), (Category::Things, 0x2B9FA8, "Cosa favorita")] {
        for k in 0..7 {
            v.push(TextEntry::new(cat, GroupKind::None, format!("{name} n.º {}", k + 1), base + k * 0x4C, 8, EntryMode::LenPrefixed));
        }
    }
    v
}

#[derive(Default)]
pub struct Scan {
    pub entries: Vec<TextEntry>,
    pub by_offset: HashMap<usize, usize>,
}

impl Scan {
    pub fn get(&self, off: usize) -> Option<&TextEntry> {
        self.by_offset.get(&off).map(|&i| &self.entries[i])
    }
    /// Línea que contiene la dirección.
    pub fn containing(&self, off: usize) -> Option<&TextEntry> {
        self.entries.iter().find(|e| (e.offset..e.end()).contains(&off))
    }
}

/// «Jeff: Cohete de botella», «Cuervo Rencoroso y 5 más»…
fn describe(w: &Who, items: &HashMap<String, String>, enemies: &HashMap<String, String>) -> Option<String> {
    let party: Vec<&str> = PARTY_NAMES.iter().filter(|n| w.by & n.0 > 0).map(|n| n.1).collect();
    let mut v = Vec::new();
    match party[..] {
        [] => {}
        [a] => v.push(a.to_string()),
        [a, b] => v.push(format!("{a} o {b}")),
        _ => v.push("Grupo".into()),
    }
    if w.by & ENEMY > 0 {
        let known: Vec<&String> = w.foes.iter().filter_map(|f| enemies.get(&format!("Enemigo n.º {f}"))).filter(|n| !n.is_empty()).collect();
        let mut names: Vec<&String> = Vec::new();
        for n in known {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        v.push(match names.len() {
            0 if v.is_empty() => return None,
            _ if !v.is_empty() => "enemigos".into(),
            1 => names[0].clone(),
            n => format!("{} y {} más", names[0], n - 1),
        });
    }
    let mut s = v.join(" y ");
    if let [i] = w.items[..] {
        if let Some(n) = items.get(&format!("Objeto n.º {i}")).filter(|n| !n.is_empty()) {
            s += &format!(": {n}");
        }
    }
    Some(s)
}

/// Notas en inglés que los autores de la traducción dejaron entre los textos. El juego no las usa.
fn is_note(s: &str) -> bool {
    s.starts_with("BEFORE CHANGING, CONSIDER") || s.starts_with("Items that need new linebreaks")
}

pub fn scan_all(rom: &[u8], jp: Option<&[u8]>, cm: &CharMap) -> Result<Scan, String> {
    if !has_patch(rom) {
        return Err("Esta ROM no lleva la traducción: aplica el parche .bps antes de leer los textos.".into());
    }
    let rs = roots();
    let dests: Vec<usize> = rs.iter().map(|r| root_dest(rom, r)).collect();
    let (bank, cuts) = load_bank(rom, &rs);
    let own = ownership(&bank, &rs, &dests, &cuts);
    let jpmap = jp.filter(|j| j.len() == rom.len()).map(|j| pair_japanese(rom, j, &rs)).unwrap_or_default();

    let mut entries = scan_misc(rom, cm);
    let names = |cat: Category| -> HashMap<String, String> {
        entries.iter().filter(|e| e.cat == cat)
            .map(|e| (e.label.clone(), plain(&decode(&read_entry(rom, e), e.offset, cm)))).collect()
    };
    let (items, enemies) = (names(Category::ItemNames), names(Category::EnemyNames));

    // Tramo al que pertenece cada línea: el corte o fin de texto anterior más cercano.
    let free = bank.toks.iter().filter_map(|t| moved(&rom[..bank.end], t.0)).map(|m| m.at - MARK.len()).min().unwrap_or(bank.end)
        .min(free_start(rom, &entries));
    let segs = segments(&rom[..bank.end], &bank, &cuts, free);
    let mut heads: Vec<usize> = own.keys().copied().collect();
    heads.sort_unstable();
    let mut jp_heads: Vec<usize> = jpmap.keys().copied().collect();
    jp_heads.sort_unstable();
    let ends: Vec<usize> = bank.toks.iter().filter(|t| matches!(t.1.kind, Kind::Code(0 | 0x80)) && moved(&rom[..bank.end], t.0).map_or(true, |m| ends_with_end0(&rom[m.at..m.at + m.len]))).map(|t| t.0 + t.1.len).collect();
    let before = |v: &[usize], a: usize| -> Option<usize> {
        let h = *v.get(v.partition_point(|&x| x <= a).checked_sub(1)?)?;
        let last_end = ends.partition_point(|&x| x <= a).checked_sub(1).map_or(bank.base, |k| ends[k]);
        (h >= last_end).then_some(h)
    };

    let mut calls: HashMap<usize, usize> = HashMap::new();
    for (src, r) in &bank.refs {
        if rom[*src] == 0x86 {
            *calls.entry(r.dest).or_default() += 1;
        }
    }

    let acts = actors(rom);
    // Une a todos los que pueden decir una línea. Un puntero repetido cuenta por todos los suyos.
    let mut by_dest: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &d) in dests.iter().enumerate() {
        by_dest.entry(d).or_default().push(i);
    }
    let who_of = |o: &Owner| -> Who {
        let mut out: Option<Who> = None;
        for q in o.roots.iter().flat_map(|&i| &by_dest[&dests[i]]).map(|&i| &rs[i]) {
            let w = match q.cat {
                Category::BothActions => acts[&q.idx].clone(),
                Category::Encounters => Who { by: ENEMY, to: ENEMY, foes: vec![q.idx], items: Vec::new(), win: BATTLE },
                Category::System => system_who(q.idx),
                _ => Who::default(),
            };
            match &mut out {
                None => out = Some(w),
                Some(o) => o.join(&w),
            }
        }
        out.unwrap_or_default()
    };
    let mut main: Vec<(usize, TextEntry)> = Vec::with_capacity(segs.len());
    for (a, z) in segs {
        let head = before(&heads, a);
        let o = head.and_then(|h| own.get(&h));
        let mut e = match o {
            None => TextEntry::new(Category::Orphans, GroupKind::None, format!("Sin uso 0x{a:06X}"), a, z - a, EntryMode::Fixed),
            Some(o) => {
                let r = &rs[o.root];
                let who = who_of(o);
                let (cat, kind, label) = match r.cat {
                    _ if (0xC4B537..0xC4B760).contains(&a) => (Category::LevelUp, GroupKind::None, "Subida de nivel".into()),
                    _ if o.count > 3 => (Category::Shared, GroupKind::None, format!("Compartido por {} guiones", o.count)),
                    Category::Npcs => (r.cat, GroupKind::Npc, format!("Personaje n.º {}{}", r.idx, if r.part == 1 { " (al usar algo)" } else { "" })),
                    Category::ItemHelp => {
                        let k = format!("Objeto n.º {}", r.idx);
                        let l = items.get(&k).filter(|s| !s.is_empty()).map_or(k.clone(), |n| format!("{n} (n.º {})", r.idx));
                        (r.cat, GroupKind::Item, l)
                    }
                    Category::Encounters => {
                        let k = format!("Enemigo n.º {}", r.idx);
                        let same = rs.iter().zip(&dests).filter(|(q, d)| q.cat == r.cat && q.part == r.part && **d == dests[o.root]).count();
                        let n = enemies.get(&k).filter(|s| !s.is_empty()).cloned().unwrap_or(k);
                        let more = if same > 1 { format!(" y {} más", same - 1) } else { String::new() };
                        (r.cat, GroupKind::Enemy, format!("{n}{more}: {}", if r.part == 1 { "derrota" } else { "aparición" }))
                    }
                    Category::BothActions if r.idx == PRAY => (Category::PartyActions, GroupKind::Npc, "Paula reza".into()),
                    Category::BothActions if FINAL_PRAYERS.contains(&r.idx) => {
                        (Category::Prayers, GroupKind::Npc, format!("Rezo de Paula contra Giygas n.º {}", r.idx - FINAL_PRAYERS.start() + 1))
                    }
                    Category::BothActions => {
                        let (cat, kind) = match (who.by & PARTY > 0, who.by & ENEMY > 0) {
                            (true, false) => (Category::PartyActions, GroupKind::Npc),
                            (false, _) => (Category::EnemyActions, GroupKind::Enemy),
                            _ => (Category::BothActions, GroupKind::None),
                        };
                        let mut l = format!("Acción n.º {}", r.idx);
                        if let Some(d) = describe(&who, &items, &enemies) {
                            l += &format!(" · {d}");
                        }
                        (cat, kind, l)
                    }
                    Category::PsiHelp => (r.cat, GroupKind::Item, format!("Ayuda de PSI n.º {}", r.idx)),
                    c => (c, GroupKind::None, format!("{} n.º {}", c.label(), r.idx)),
                };
                let mut e = TextEntry::new(cat, kind, label, a, z - a, EntryMode::Fixed);
                e.group = if cat == Category::Shared { head.unwrap() } else if cat == Category::LevelUp { 0xC4B537 } else { dests[o.root] };
                e.used_by = o.count;
                e.who = who;
                e
            }
        };
        e.calls = head.and_then(|h| calls.get(&h)).copied().unwrap_or(0);
        e.jp = before(&jp_heads, a).and_then(|h| jpmap.get(&h).copied());
        if e.cat == Category::LevelUp {
            (e.who.by, e.who.to, e.who.win) = (PARTY, PARTY, BATTLE);
        }
        if e.cat == Category::Orphans && is_note(&decode(&read_entry(rom, &e), 0, cm)) {
            continue;
        }
        let ord = if e.cat == Category::Shared || e.cat == Category::LevelUp { a } else { o.map_or(usize::MAX, |o| o.order) };
        main.push((ord, e));
    }
    main.sort_by_key(|(o, e)| (*o, e.offset));

    // Numeración y zona de cada guion.
    let mut per: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (k, (_, e)) in main.iter().enumerate() {
        per.entry(e.group).or_default().push(k);
    }
    for v in per.values() {
        let zone = v.iter().map(|&k| find_zone(&decode(&read_entry(rom, &main[k].1), 0, cm))).find(|z| !z.is_empty()).unwrap_or("");
        for (n, &k) in v.iter().enumerate() {
            let e = &mut main[k].1;
            (e.line, e.total) = (n + 1, v.len());
            if matches!(e.cat, Category::Npcs | Category::MapObjects | Category::Events | Category::Doors | Category::Phone) {
                e.city = zone;
            }
        }
    }
    entries.splice(0..0, main.into_iter().map(|x| x.1));
    entries.extend(fixed_entries().into_iter().filter(|e| e.end() <= rom.len()));
    let by_offset = entries.iter().enumerate().map(|(i, e)| (e.offset, i)).collect();
    Ok(Scan { entries, by_offset })
}
