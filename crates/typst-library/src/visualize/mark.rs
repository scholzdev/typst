use typst_macros::Cast;

use crate::diag::bail;
use crate::foundations::{Dict, NoneValue, Value, cast, dict};
use crate::layout::{Length, Ratio};
use crate::visualize::Paint;

/// Marks drawn at the start and end of an open stroke.
#[derive(Debug, Default, Clone, PartialEq, Hash)]
pub struct Marks {
    /// The mark at the start of the stroke, pointing backwards.
    pub start: Option<Mark>,
    /// The mark at the end of the stroke, pointing forwards.
    pub end: Option<Mark>,
}

impl Marks {
    /// Whether neither end has a mark.
    pub fn is_empty(&self) -> bool {
        self.start.is_none() && self.end.is_none()
    }
}

cast! {
    Marks,
    self => dict! { "start" => self.start, "end" => self.end }.into_value(),
    _: NoneValue => Self::default(),
    mut dict: Dict => {
        let start = dict.take("start").ok().map(Value::cast).transpose()?.flatten();
        let end = dict.take("end").ok().map(Value::cast).transpose()?.flatten();
        dict.finish(&["start", "end"])?;
        Self { start, end }
    },
}

/// A mark at one end of a stroke, such as an arrow head.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Mark {
    /// The mark's shape.
    pub kind: MarkKind,
    /// The mark's size relative to its default size for the stroke.
    pub scale: Ratio,
    /// The mark's extent along the stroke, overriding the default.
    pub length: Option<Length>,
    /// The mark's extent across the stroke, overriding the default.
    pub width: Option<Length>,
    /// The mark's fill, overriding the stroke's paint.
    pub fill: Option<Paint>,
}

impl From<MarkKind> for Mark {
    fn from(kind: MarkKind) -> Self {
        Self {
            kind,
            scale: Ratio::one(),
            length: None,
            width: None,
            fill: None,
        }
    }
}

cast! {
    Mark,
    self => if self.scale.is_one()
        && self.length.is_none()
        && self.width.is_none()
        && self.fill.is_none()
    {
        self.kind.into_value()
    } else {
        let mut dict = dict! { "kind" => self.kind };
        if !self.scale.is_one() {
            dict.insert("scale".into(), self.scale.into_value());
        }
        if let Some(length) = self.length {
            dict.insert("length".into(), length.into_value());
        }
        if let Some(width) = self.width {
            dict.insert("width".into(), width.into_value());
        }
        if let Some(fill) = self.fill {
            dict.insert("fill".into(), fill.into_value());
        }
        dict.into_value()
    },
    kind: MarkKind => kind.into(),
    mut dict: Dict => {
        let kind = dict.take("kind")?.cast()?;
        let mut take = |key: &str| dict.take(key).ok();
        let scale: Ratio = take("scale")
            .map(Value::cast)
            .transpose()?
            .unwrap_or(Ratio::one());
        let length: Option<Length> = take("length").map(Value::cast).transpose()?;
        let width: Option<Length> = take("width").map(Value::cast).transpose()?;
        let fill: Option<Paint> = take("fill").map(Value::cast).transpose()?;
        dict.finish(&["kind", "scale", "length", "width", "fill"])?;
        if scale.get() <= 0.0 || !scale.get().is_finite() {
            bail!("mark scale must be positive");
        }
        Self { kind, scale, length, width, fill }
    },
}

/// The shape of a mark.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Cast)]
pub enum MarkKind {
    /// An open arrow head drawn with the stroke's thickness.
    Arrow,
    /// A filled arrow head with a notched back.
    Stealth,
    /// A filled triangular arrow head.
    Triangle,
    /// A bar across the stroke, centered on the end point.
    Bar,
    /// A filled circle, centered on the end point.
    Circle,
}
