//! Extractor en tiempo real de sprites 4bpp reales desde Mother 1+2 (Japan).gba.
//!
//! Tablas verificadas (idénticas en ROM japonesa y parche español base):
//! - Tabla de sprites NPC/entidades: 0x0717300 (stride 0x20, tile_ptr en +0x10, f6 dim en +0x18)
//! - Tabla de paletas BGR555 (16 colores): 0x0716B10 (503 paletas)

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;

pub const NPC_SPRITE_STRUCT_BASE: usize = 0x0717300;
pub const NPC_PAL_TABLE: usize = 0x0716B10;
pub const NPC_PAL_COUNT: usize = 503;
pub const MAX_GALLERY_SPRITES: usize = 900;

#[inline]
fn bgr555_to_rgba(v: u16) -> Color32 {
    let r = ((v & 0x1F) as u8) << 3;
    let g = (((v >> 5) & 0x1F) as u8) << 3;
    let b = (((v >> 10) & 0x1F) as u8) << 3;
    Color32::from_rgba_unmultiplied(r, g, b, 255)
}

fn read_u32_le(rom: &[u8], off: usize) -> Option<u32> {
    let slice = rom.get(off..off + 4)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn read_u16_le(rom: &[u8], off: usize) -> Option<u16> {
    let slice = rom.get(off..off + 2)?;
    Some(u16::from_le_bytes(slice.try_into().ok()?))
}

fn read_palette(rom: &[u8], pal_idx: usize) -> Option<[Color32; 16]> {
    let p_idx = pal_idx % NPC_PAL_COUNT;
    let pal_raw = read_u32_le(rom, NPC_PAL_TABLE + p_idx * 4)?;
    if pal_raw < 0x0800_0000 {
        return None;
    }
    let pal_ptr = (pal_raw - 0x0800_0000) as usize;
    if pal_ptr + 32 > rom.len() {
        return None;
    }
    let mut pal = [Color32::TRANSPARENT; 16];
    for j in 1..16 {
        let v = read_u16_le(rom, pal_ptr + j * 2)?;
        pal[j] = bgr555_to_rgba(v);
    }
    Some(pal)
}

fn sprite_luminance(pal: &[Color32; 16], used_mask: u16) -> f32 {
    let mut sum = 0.0f32;
    let mut cnt = 0.0f32;
    for ci in 1..16usize {
        if (used_mask & (1 << ci)) != 0 {
            let c = pal[ci];
            sum += c.r() as f32 + c.g() as f32 + c.b() as f32;
            cnt += 1.0;
        }
    }
    if cnt == 0.0 {
        0.0
    } else {
        sum / cnt
    }
}

pub fn decode_npc_sprite(
    rom: &[u8],
    sprite_idx: usize,
    pal_idx: usize,
    auto_brighten: bool,
) -> Option<ColorImage> {
    let off = NPC_SPRITE_STRUCT_BASE + sprite_idx * 0x20;
    let tile_raw = read_u32_le(rom, off + 0x10)?;
    if tile_raw < 0x0800_0000 {
        return None;
    }
    let tile_ptr = (tile_raw - 0x0800_0000) as usize;
    if !(0x0740_000..0x07C0_000).contains(&tile_ptr) {
        return None;
    }

    // Dimensiones reales desde f6 (+0x18), sin truncar a 4 tiles (soporta hasta 8×8 = 64×64 px)
    let f6 = read_u32_le(rom, off + 0x18).unwrap_or(0x0018_1008);
    let w_px = ((f6 >> 8) & 0xFF) as usize;
    let h_px = ((f6 >> 16) & 0xFF) as usize;
    if w_px == 0 && h_px == 0 {
        return None;
    }
    let tw = (if w_px == 0 { 16 } else { w_px } / 8).clamp(1, 8);
    let th = (if h_px == 0 { 24 } else { h_px } / 8).clamp(1, 8);

    // Validación estricta del stride por fila usando el siguiente sprite de la tabla
    let next_raw = read_u32_le(rom, off + 0x20 + 0x10).unwrap_or(0);
    let row_stride = if next_raw >= tile_raw && next_raw < 0x087C_0000 {
        let total_bytes = (next_raw - tile_raw) as usize;
        if total_bytes % 32 != 0 {
            return None;
        }
        let total_tiles = total_bytes / 32;
        if total_tiles < tw * th {
            return None;
        }
        if total_tiles % th == 0 {
            let stride = total_tiles / th;
            if stride < tw || stride > 64 {
                return None;
            }
            stride
        } else {
            return None;
        }
    } else if next_raw > 0 && next_raw < tile_raw {
        return None;
    } else {
        tw
    };

    // Verificar límites en ROM para todos los tiles necesarios
    let last_tile = (th - 1) * row_stride + (tw - 1);
    if tile_ptr + (last_tile + 1) * 32 > rom.len() {
        return None;
    }

    // Detectar qué índices de color (1..15) usa realmente el sprite; descartar vacíos
    let mut used_mask: u16 = 0;
    for ty in 0..th {
        for tx in 0..tw {
            let toff = tile_ptr + (ty * row_stride + tx) * 32;
            for &b in &rom[toff..toff + 32] {
                let lo = b & 0x0F;
                let hi = b >> 4;
                if lo != 0 {
                    used_mask |= 1 << lo;
                }
                if hi != 0 {
                    used_mask |= 1 << hi;
                }
            }
        }
    }
    if used_mask == 0 {
        return None;
    }

    let mut pal = read_palette(rom, pal_idx)?;
    // En modo Auto, si la paleta asignada deja los colores usados demasiado oscuros (< 190.0),
    // se prueba una lista ampliada de paletas legibles.
    if auto_brighten && sprite_luminance(&pal, used_mask) < 190.0 {
        let candidates = [0usize, 1, 2, 5, 7, 8, 9, 17, 19, 26, 41, 59];
        let mut best_pal = pal;
        let mut best_lum = sprite_luminance(&pal, used_mask);
        for &cid in &candidates {
            if let Some(cpal) = read_palette(rom, cid) {
                let lum = sprite_luminance(&cpal, used_mask);
                if lum > best_lum {
                    best_lum = lum;
                    best_pal = cpal;
                }
            }
        }
        pal = best_pal;
    }

    let out_w = tw * 8;
    let out_h = th * 8;
    let mut img = ColorImage::new([out_w, out_h], Color32::TRANSPARENT);
    for ty in 0..th {
        for tx in 0..tw {
            let toff = tile_ptr + (ty * row_stride + tx) * 32;
            for py in 0..8usize {
                for px in 0..8usize {
                    let b = rom[toff + py * 4 + (px >> 1)];
                    let ci = if (px & 1) == 0 {
                        (b & 0x0F) as usize
                    } else {
                        (b >> 4) as usize
                    };
                    if ci != 0 {
                        img[(tx * 8 + px, ty * 8 + py)] = pal[ci];
                    }
                }
            }
        }
    }
    Some(img)
}

pub struct SpriteCache {
    textures: HashMap<(usize, usize, bool), Option<TextureHandle>>,
}

impl SpriteCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.textures.clear();
    }

    pub fn get(
        &mut self,
        ctx: &Context,
        rom: &[u8],
        sprite_idx: usize,
        pal_idx: usize,
        auto_brighten: bool,
    ) -> Option<&TextureHandle> {
        let key = (sprite_idx, pal_idx % NPC_PAL_COUNT, auto_brighten);
        if !self.textures.contains_key(&key) {
            let handle = decode_npc_sprite(rom, sprite_idx, key.1, auto_brighten).map(|img| {
                ctx.load_texture(
                    format!("rom_spr_{}_{}_{}", key.0, key.1, auto_brighten),
                    img,
                    TextureOptions::NEAREST,
                )
            });
            self.textures.insert(key, handle);
        }
        self.textures.get(&key).and_then(|v| v.as_ref())
    }
}
