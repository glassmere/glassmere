//! Reading a colour from its hex code, which the colour picker in
//! `glassmere-widgets` and the property grid's colour rows both take.

use glassmere_scene::Color;

/// `#rgb`, `#rrggbb` or, with `alpha`, `#rgba` and `#rrggbbaa`, with or without the `#`
/// and in either case. A colour written without its alpha takes `opacity`.
#[must_use]
pub fn parse_hex(text: &str, alpha: bool, opacity: u8) -> Option<Color> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    match digits.len() {
        length @ (3 | 4) if length == 3 || alpha => {
            let short = |at: usize| {
                u8::from_str_radix(&digits[at..=at], 16)
                    .ok()
                    .map(|c| c * 17)
            };
            let opacity = if length == 4 { short(3)? } else { opacity };
            Some(Color(short(0)?, short(1)?, short(2)?, opacity))
        }
        6 => Some(Color(byte(0)?, byte(2)?, byte(4)?, opacity)),
        8 if alpha => Some(Color(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}
