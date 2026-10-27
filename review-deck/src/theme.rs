//! The Tokyo Night palette (night variant), as exact RGB values.

use ratatui::style::Color;

pub const FG: Color = Color::Rgb(0xc0, 0xca, 0xf5);
pub const FG_DARK: Color = Color::Rgb(0xa9, 0xb1, 0xd6);
pub const COMMENT: Color = Color::Rgb(0x56, 0x5f, 0x89);
/// Rules, gutters, and other quiet structure.
pub const LINE: Color = Color::Rgb(0x3b, 0x42, 0x61);
/// The selected row and key caps.
pub const HIGHLIGHT: Color = Color::Rgb(0x29, 0x2e, 0x42);
/// Text on a colored badge.
pub const ON_BADGE: Color = Color::Rgb(0x15, 0x16, 0x1e);

pub const BLUE: Color = Color::Rgb(0x7a, 0xa2, 0xf7);
pub const CYAN: Color = Color::Rgb(0x7d, 0xcf, 0xff);
pub const GREEN: Color = Color::Rgb(0x9e, 0xce, 0x6a);
pub const YELLOW: Color = Color::Rgb(0xe0, 0xaf, 0x68);
pub const ORANGE: Color = Color::Rgb(0xff, 0x9e, 0x64);
pub const RED: Color = Color::Rgb(0xf7, 0x76, 0x8e);
pub const MAGENTA: Color = Color::Rgb(0xbb, 0x9a, 0xf7);
