use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_wgpu_rgba(self, alpha: f32) -> [f32; 4] {
        [
            srgb_to_linear(self.r as f32 / 255.0),
            srgb_to_linear(self.g as f32 / 255.0),
            srgb_to_linear(self.b as f32 / 255.0),
            alpha.clamp(0.0, 1.0),
        ]
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColorKind {
    #[default]
    Default,
    Indexed16,
    Indexed256,
    Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TerminalColor {
    pub kind: ColorKind,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub index: u8,
}

impl TerminalColor {
    pub const DEFAULT: Self = Self {
        kind: ColorKind::Default,
        r: 0,
        g: 0,
        b: 0,
        index: 0,
    };

    pub const fn from_indexed16(index: u8) -> Self {
        Self {
            kind: ColorKind::Indexed16,
            r: 0,
            g: 0,
            b: 0,
            index: index & 0x0F,
        }
    }

    pub const fn from_indexed256(index: u8) -> Self {
        Self {
            kind: ColorKind::Indexed256,
            r: 0,
            g: 0,
            b: 0,
            index,
        }
    }

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            kind: ColorKind::Rgb,
            r,
            g,
            b,
            index: 0,
        }
    }

    pub fn from_hex(hex: &str) -> Self {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        match s.len() {
            3 => {
                let bytes = s.as_bytes();
                let parse_nib = |b: u8| -> Option<u8> {
                    let ch = char::from(b);
                    ch.to_digit(16).map(|d| (d * 17) as u8)
                };
                if let (Some(r), Some(g), Some(b)) = (
                    parse_nib(bytes[0]),
                    parse_nib(bytes[1]),
                    parse_nib(bytes[2]),
                ) {
                    return Self::from_rgb(r, g, b);
                }
            }
            6 | 8 => {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    u8::from_str_radix(&s[0..2], 16),
                    u8::from_str_radix(&s[2..4], 16),
                    u8::from_str_radix(&s[4..6], 16),
                ) {
                    return Self::from_rgb(r, g, b);
                }
            }
            _ => {}
        }
        Self::DEFAULT
    }

    pub fn resolve(self, palette: &ColorPalette, is_foreground: bool) -> Rgb {
        match self.kind {
            ColorKind::Default => {
                if is_foreground {
                    palette.foreground
                } else {
                    palette.background
                }
            }
            ColorKind::Indexed16 => palette.resolve_ansi16(self.index & 0x0F),
            ColorKind::Indexed256 => resolve_256(self.index, palette),
            ColorKind::Rgb => Rgb::new(self.r, self.g, self.b),
        }
    }
}

fn resolve_256(index: u8, palette: &ColorPalette) -> Rgb {
    if index < 16 {
        return palette.resolve_ansi16(index);
    }
    if index >= 232 {
        let gray = 8u8.saturating_add((index - 232).saturating_mul(10));
        return Rgb::new(gray, gray, gray);
    }
    let n = index - 16;
    let b = n % 6;
    let g = (n / 6) % 6;
    let r = n / 36;
    let cube = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    Rgb::new(cube(r), cube(g), cube(b))
}

#[derive(Debug, Clone)]
pub struct ColorPalette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub ansi16: [Rgb; 16],
}

impl Default for ColorPalette {
    fn default() -> Self {
        Self {
            foreground: Rgb::new(248, 250, 252),
            background: Rgb::new(6, 10, 19),
            cursor: Rgb::new(34, 211, 238),
            selection: Rgb::new(30, 58, 95),
            ansi16: [
                Rgb::new(15, 23, 42),    // 0 Black
                Rgb::new(239, 68, 68),   // 1 Red
                Rgb::new(34, 197, 94),   // 2 Green
                Rgb::new(234, 179, 8),   // 3 Yellow
                Rgb::new(59, 130, 246),  // 4 Blue
                Rgb::new(168, 85, 247),  // 5 Magenta
                Rgb::new(6, 182, 212),   // 6 Cyan
                Rgb::new(226, 232, 240), // 7 White
                Rgb::new(100, 116, 139), // 8 Bright Black
                Rgb::new(248, 113, 113), // 9 Bright Red
                Rgb::new(74, 222, 128),  // 10 Bright Green
                Rgb::new(250, 204, 21),  // 11 Bright Yellow
                Rgb::new(96, 165, 250),  // 12 Bright Blue
                Rgb::new(192, 132, 252), // 13 Bright Magenta
                Rgb::new(34, 211, 238),  // 14 Bright Cyan
                Rgb::new(248, 250, 252), // 15 Bright White
            ],
        }
    }
}

impl ColorPalette {
    pub fn resolve_ansi16(&self, index: u8) -> Rgb {
        self.ansi16
            .get(index as usize)
            .copied()
            .unwrap_or(self.foreground)
    }
}
