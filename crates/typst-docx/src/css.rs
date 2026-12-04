//! Reads the inline CSS that HTML export writes into `style` attributes.

use typst_html::{HtmlElement, attr};

use crate::model::{Align, Props};

/// The declarations of an element's `style` attribute.
pub struct Declarations<'a>(Vec<(&'a str, &'a str)>);

impl<'a> Declarations<'a> {
    /// Parses the `style` attribute of an element.
    pub fn of(elem: &'a HtmlElement) -> Self {
        Self::parse(elem.attrs.get(attr::style).map(|s| s.as_str()).unwrap_or(""))
    }

    /// Parses a list of declarations.
    pub fn parse(style: &'a str) -> Self {
        Self(
            style
                .split(';')
                .filter_map(|decl| decl.split_once(':'))
                .map(|(key, value)| (key.trim(), value.trim()))
                .collect(),
        )
    }

    /// The value of the last declaration of a property.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.0.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
}

/// The paragraph alignment that the declarations ask for.
pub fn align(style: &Declarations) -> Option<Align> {
    let value = style.get("text-align").or_else(|| style.get("justify-items"))?;
    Some(match value {
        "center" => Align::Center,
        "right" | "end" => Align::End,
        "left" | "start" => Align::Start,
        "justify" => Align::Justify,
        _ => return None,
    })
}

/// Adds the character formatting that the declarations ask for.
pub fn props(props: &Props, style: &Declarations) -> Props {
    let mut props = props.clone();
    if let Some(weight) = style.get("font-weight") {
        props.bold = matches!(weight, "bold" | "bolder")
            || weight.parse::<u32>().is_ok_and(|w| w >= 600);
    }
    if let Some(font_style) = style.get("font-style") {
        props.italic = matches!(font_style, "italic" | "oblique");
    }
    if let Some(decoration) = style.get("text-decoration") {
        props.underline |= decoration.contains("underline");
        props.strike |= decoration.contains("line-through");
    }
    if style.get("font-variant-caps") == Some("small-caps") {
        props.small_caps = true;
    }
    if let Some(color) = style.get("color").and_then(parse_color) {
        props.color = Some(color);
    }
    props
}

/// Parses a `#rrggbb` or `#rgb` color.
fn parse_color(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    let digit = |i: usize, len: usize| u8::from_str_radix(hex.get(i..i + len)?, 16).ok();
    match hex.len() {
        6 | 8 => Some([digit(0, 2)?, digit(2, 2)?, digit(4, 2)?]),
        3 | 4 => Some([digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17]),
        _ => None,
    }
}

/// Converts a CSS length into points, given the length that percentages
/// refer to.
pub fn length(value: &str, percent_base: f64) -> Option<f64> {
    let value = value.trim();
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: f64 = number.parse().ok()?;
    let points = match unit.trim() {
        "pt" => number,
        "px" => number * 0.75,
        "in" => number * 72.0,
        "cm" => number * 72.0 / 2.54,
        "mm" => number * 72.0 / 25.4,
        "em" | "rem" => number * 11.0,
        "%" => number / 100.0 * percent_base,
        "" if number == 0.0 => 0.0,
        _ => return None,
    };
    points.is_finite().then_some(points)
}
