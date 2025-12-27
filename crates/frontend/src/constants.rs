pub const API_BASE: &str = "http://127.0.0.1:3000/api";

// Colors
pub const BG_PRIMARY: &str = "#1a1a1a";
pub const BG_SECONDARY: &str = "#252525";
pub const BG_HOVER: &str = "#333333";
pub const BG_FOCUS: &str = "#2a3a4a";
pub const TEXT_PRIMARY: &str = "#d4d4d4";
pub const TEXT_SECONDARY: &str = "#808080";
pub const ERROR_COLOR: &str = "#e85d5d";
pub const FOCUS_RING_COLOR: &str = "#5a9bd5";

// Service color palette (distinct, saturated colors)
pub const SERVICE_COLORS: &[&str] = &[
    "#5a9bd5", // blue
    "#7b68ee", // purple
    "#4ec970", // green
    "#f5a623", // orange
    "#e85d8c", // pink
    "#00bcd4", // cyan
    "#9c7c38", // gold
    "#8bc34a", // lime
    "#ff7043", // deep orange
    "#ab47bc", // violet
    "#26a69a", // teal
    "#ef5350", // red
];

pub fn service_color(service_name: &str) -> &'static str {
    let hash = service_name.bytes().fold(0usize, |acc, b| {
        acc.wrapping_add(b as usize).wrapping_mul(31)
    });
    SERVICE_COLORS[hash % SERVICE_COLORS.len()]
}

pub fn lighten_color(hex: &str) -> String {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return hex.to_string();
    }

    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(100);
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(100);
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(100);

    let lighten = |c: u8| -> u8 { c.saturating_add(40).min(255) };

    format!("#{:02x}{:02x}{:02x}", lighten(r), lighten(g), lighten(b))
}
