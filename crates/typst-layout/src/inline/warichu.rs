use std::fmt::{self, Debug, Formatter};
use std::ops::Range;
use std::sync::Arc;

use ecow::EcoString;
use typst_library::diag::SourceResult;
use typst_library::engine::Engine;
use typst_library::foundations::{Packed, StyleChain, Styles};
use typst_library::introspection::{Locator, Tag};
use typst_library::layout::{
    Abs, Axes, Frame, FrameItem, GroupItem, Point, Region, Size, Transform,
};
use typst_library::text::{
    BottomEdge, BottomEdgeMetric, TextEdgeBounds, TextElem, TextItem, TopEdge,
    TopEdgeMetric, WarichuElem,
};
use typst_library::visualize::Curve;

use super::linebreak::break_opportunities;

/// Lays out the body of a warichu note as a single line of small text.
pub fn layout_note(
    elem: &Packed<WarichuElem>,
    engine: &mut Engine,
    locator: Locator,
    styles: StyleChain,
) -> SourceResult<Frame> {
    let style = note_style(elem, styles);
    let region = Region::new(Size::splat(Abs::inf()), Axes::splat(false));
    crate::layout_frame(engine, &elem.body, locator, styles.chain(&style), region)
}

/// The style of the note's text: small and measured to the em box, so that
/// two lines stack to the height of the main text's em box.
fn note_style(elem: &Packed<WarichuElem>, styles: StyleChain) -> Styles {
    let mut style = Styles::new();
    style.set(TextElem::size, elem.size.get(styles));
    style.set(TextElem::top_edge, TopEdge::Metric(TopEdgeMetric::Ascender));
    style.set(TextElem::bottom_edge, BottomEdge::Metric(BottomEdgeMetric::Descender));
    style
}

/// A warichu note, prepared to be set in two lines over any run of its units.
///
/// The note is split into units at the places where its text allows a line
/// break. Each unit becomes one item of the paragraph, so that the paragraph
/// can break between them. The units that end up on the same line are then
/// set together as one two-line block.
pub struct WarichuLayout {
    /// The parts of the note's single line, in logical order.
    leaves: Vec<Leaf>,
    /// Where each unit starts, followed by the end of the note.
    starts: Vec<Abs>,
    /// Where the visible content of each unit ends, i.e. without trailing
    /// spaces.
    ends: Vec<Abs>,
    /// The baselines of the upper and lower note line and of a note line
    /// that is alone in its block, relative to the main baseline.
    baselines: Baselines,
    /// How far a block extends above and below the main baseline for the
    /// purposes of line height, as text at the main size would.
    ascent: Abs,
    descent: Abs,
    /// The height of the note's single line.
    height: Abs,
}

struct Baselines {
    upper: Abs,
    lower: Abs,
    alone: Abs,
}

/// A part of the note's single line, positioned relative to the start of its
/// baseline.
enum Leaf {
    /// Text, which is split between note lines at its clusters.
    Text { pos: Point, item: TextItem, clusters: Vec<Cluster> },
    /// A decoration or link area, which is cut where the note lines end.
    Span { pos: Point, item: FrameItem, width: Abs },
    /// Anything else, which goes into one unit.
    Other { pos: Point, item: FrameItem, unit: usize },
}

/// Glyphs of a text item that belong together.
struct Cluster {
    glyphs: Range<usize>,
    x: Abs,
    width: Abs,
    space: bool,
}

/// A place in the note's text that can start a unit.
struct Mark {
    byte: usize,
    x: Abs,
    end: Abs,
    space: bool,
}

/// A line of a block: the units on it and its baseline.
type Row = (Range<usize>, Abs);

impl WarichuLayout {
    /// Prepares a note laid out with [`layout_note`] for being split into
    /// units.
    pub fn new(note: Frame, elem: &Packed<WarichuElem>, styles: StyleChain) -> Self {
        let mut leaves = vec![];
        flatten(&note, Point::with_y(-note.baseline()), &mut leaves);

        // The note's text, with its clusters and objects.
        let mut text = String::new();
        let mut marks = vec![];
        for leaf in &leaves {
            match leaf {
                Leaf::Text { item, clusters, .. } => {
                    for cluster in clusters {
                        let byte = item.glyphs[cluster.glyphs.start].range();
                        marks.push(Mark {
                            byte: text.len() + byte.start,
                            x: cluster.x,
                            end: cluster.x + cluster.width,
                            space: cluster.space,
                        });
                    }
                    text.push_str(&item.text);
                }
                Leaf::Other { pos, item, .. } => {
                    if let Some(width) = object_width(item) {
                        let end = pos.x + width;
                        marks.push(Mark {
                            byte: text.len(),
                            x: pos.x,
                            end,
                            space: false,
                        });
                        text.push('\u{FFFC}');
                    }
                }
                Leaf::Span { .. } => {}
            }
        }

        let mut starts = vec![Abs::zero()];
        for offset in break_opportunities(&text, styles.get(TextElem::lang)) {
            if let Some(mark) = marks.iter().find(|mark| mark.byte >= offset)
                && mark.x > *starts.last().unwrap()
            {
                starts.push(mark.x);
            }
        }
        starts.push(note.width().max(*starts.last().unwrap()));

        let mut ends: Vec<Abs> = starts[..starts.len() - 1].to_vec();
        for mark in marks.iter().filter(|mark| !mark.space) {
            ends[unit_at(&starts, mark.x)].set_max(mark.end);
        }
        assign_units(&mut leaves, &starts, note.baseline());

        // Center the note lines on the em box the main text would have in
        // the same fonts.
        let main_size = styles.resolve(TextElem::size);
        let note_size = styles.chain(&note_style(elem, styles)).resolve(TextElem::size);
        let ratio = if note_size > Abs::zero() { main_size / note_size } else { 1.0 };
        let (above, below) = (note.baseline(), note.height() - note.baseline());
        let middle = (below - above) * ratio / 2.0;
        let baselines = Baselines {
            upper: middle - below,
            lower: middle + above,
            alone: middle + (above - below) / 2.0,
        };

        let font = leaves.iter().find_map(|leaf| match leaf {
            Leaf::Text { item, .. } => Some(&item.font),
            _ => None,
        });
        let (ascent, descent) = match font {
            Some(font) => font.edges(
                styles.get(TextElem::top_edge),
                styles.get(TextElem::bottom_edge),
                main_size,
                TextEdgeBounds::Zero,
            ),
            None => (above * ratio, below * ratio),
        };

        Self {
            leaves,
            starts,
            ends,
            baselines,
            ascent,
            descent,
            height: note.height(),
        }
    }

    /// The number of units the note is split into.
    pub fn units(&self) -> usize {
        self.ends.len()
    }

    /// The width a unit adds to a block: half of its width, as it shares the
    /// width with the other line.
    pub fn unit_width(&self, unit: usize) -> Abs {
        (self.starts[unit + 1] - self.starts[unit]) / 2.0
    }

    /// The width of a note line made of the given units.
    fn line_width(&self, units: Range<usize>) -> Abs {
        if units.is_empty() {
            return Abs::zero();
        }
        self.ends[units.end - 1] - self.starts[units.start]
    }

    /// Sets the given units in two lines of (almost) equal length. If they
    /// can't be equal, the upper line is the longer one. Units that can't be
    /// split at all form a single, vertically centered line.
    pub fn build(&self, units: Range<usize>) -> Frame {
        let (first, last) = (units.start, units.end);
        let width_at =
            |split| self.line_width(first..split).max(self.line_width(split..last));
        let split = (first + 1..=last)
            .min_by(|&a, &b| width_at(a).cmp(&width_at(b)).then(b.cmp(&a)))
            .unwrap_or(last);
        let rows: &[Row] = if split == last {
            &[(first..last, self.baselines.alone)]
        } else {
            &[(first..split, self.baselines.upper), (split..last, self.baselines.lower)]
        };

        let mut frame =
            Frame::soft(Size::new(width_at(split), self.ascent + self.descent));
        frame.set_baseline(self.ascent);

        // Where the content starting in a unit goes, if the unit is part of
        // the block.
        let place = |unit: usize| {
            let row = rows.iter().position(|(units, _)| units.contains(&unit))?;
            Some((row, self.offset(&rows[row])))
        };

        for leaf in &self.leaves {
            match leaf {
                Leaf::Other { pos, item, unit } => {
                    if let Some((_, offset)) = place(*unit) {
                        frame.push(*pos + offset, item.clone());
                    }
                }
                Leaf::Span { pos, item, width } => {
                    for row in rows {
                        self.push_span(&mut frame, row, *pos, item, *width);
                    }
                }
                Leaf::Text { pos, item, clusters } => {
                    // Runs of consecutive clusters on the same note line.
                    let mut runs: Vec<(usize, Range<usize>, Point)> = vec![];
                    for cluster in clusters {
                        let unit = unit_at(&self.starts, cluster.x);
                        let Some((row, offset)) = place(unit) else { continue };
                        let trailing = cluster.space
                            && unit + 1 == rows[row].0.end
                            && cluster.x >= self.ends[unit];
                        if trailing {
                            continue;
                        }
                        match runs.last_mut() {
                            Some((r, glyphs, _))
                                if *r == row && glyphs.end == cluster.glyphs.start =>
                            {
                                glyphs.end = cluster.glyphs.end;
                            }
                            _ => runs.push((
                                row,
                                cluster.glyphs.clone(),
                                Point::new(cluster.x, pos.y) + offset,
                            )),
                        }
                    }
                    for (_, glyphs, pos) in runs {
                        frame.push(pos, FrameItem::Text(sub_item(item, glyphs)));
                    }
                }
            }
        }

        frame
    }

    /// How content of the note's single line moves when set on a row.
    fn offset(&self, (units, baseline): &Row) -> Point {
        Point::new(-self.starts[units.start], self.ascent + *baseline)
    }

    /// Adds the part of a decoration or link area that falls on a row.
    ///
    /// At the start and end of the note, the item keeps its full extent, so
    /// that, e.g., an underline's extension stays intact.
    fn push_span(
        &self,
        frame: &mut Frame,
        row: &Row,
        pos: Point,
        item: &FrameItem,
        width: Abs,
    ) {
        let units = &row.0;
        let lo = if units.start == 0 { -Abs::inf() } else { self.starts[units.start] };
        let hi =
            if units.end == self.units() { Abs::inf() } else { self.ends[units.end - 1] };
        let (from, to) = (pos.x.max(lo), (pos.x + width).min(hi));
        if from >= to {
            return;
        }

        let offset = self.offset(row);
        if from == pos.x && to == pos.x + width {
            frame.push(pos + offset, item.clone());
            return;
        }

        match item {
            FrameItem::Link(link, size) => {
                let size = Size::new(to - from, size.y);
                let pos = Point::new(from, pos.y) + offset;
                frame.push(pos, FrameItem::Link(link.clone(), size));
            }
            _ => {
                // Clip to the row's horizontal range, leaving room above
                // and below for strokes.
                let top = pos.y - self.height;
                let mut group = Frame::soft(Size::zero());
                group.push(pos - Point::new(from, top), item.clone());
                let size = Size::new(to - from, 2.0 * self.height + frame_height(item));
                group.clip(Curve::rect(size));
                frame.push_frame(Point::new(from, top) + offset, group);
            }
        }
    }
}

impl Debug for WarichuLayout {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        f.debug_struct("WarichuLayout").field("starts", &self.starts).finish()
    }
}

/// One unit of a warichu note, as an item of the paragraph.
#[derive(Debug, Clone)]
pub struct WarichuPiece {
    pub layout: Arc<WarichuLayout>,
    pub unit: usize,
}

impl WarichuPiece {
    /// The width the unit adds to the line.
    pub fn width(&self) -> Abs {
        self.layout.unit_width(self.unit)
    }
}

/// Collects the leaves of a frame with absolute positions. Groups that only
/// structure the frame are dissolved, other groups stay whole.
fn flatten(frame: &Frame, offset: Point, leaves: &mut Vec<Leaf>) {
    for (pos, item) in frame.items() {
        let pos = *pos + offset;
        match item {
            FrameItem::Group(group) if is_structural(group) => {
                flatten(&group.frame, pos, leaves);
            }
            FrameItem::Text(text) => {
                let mut clusters = vec![];
                let mut x = pos.x;
                let mut start = 0;
                for chunk in text.glyphs.chunk_by(|a, b| a.range == b.range) {
                    let glyphs = start..start + chunk.len();
                    let space =
                        text.text[chunk[0].range()].chars().all(char::is_whitespace);
                    let width =
                        chunk.iter().map(|g| g.x_advance.at(text.size)).sum::<Abs>();
                    clusters.push(Cluster { glyphs, x, width, space });
                    x += width;
                    start += chunk.len();
                }
                leaves.push(Leaf::Text { pos, item: text.clone(), clusters });
            }
            FrameItem::Shape(shape, _) => {
                let bbox = shape.bbox(true);
                let width = bbox.max.x;
                leaves.push(Leaf::Span { pos, item: item.clone(), width });
            }
            FrameItem::Link(_, size) => {
                leaves.push(Leaf::Span { pos, item: item.clone(), width: size.x });
            }
            _ => leaves.push(Leaf::Other { pos, item: item.clone(), unit: 0 }),
        }
    }
}

/// Whether a group can be dissolved into its parent without changing how it
/// looks or what it means.
fn is_structural(group: &GroupItem) -> bool {
    group.frame.kind().is_soft()
        && group.transform == Transform::identity()
        && group.clip.is_none()
        && group.label.is_none()
        && group.parent.is_none()
}

/// The unit a horizontal position falls into.
fn unit_at(starts: &[Abs], x: Abs) -> usize {
    starts[1..starts.len() - 1].partition_point(|&start| start <= x)
}

/// Decides which unit each leaf that isn't text goes into.
///
/// Tags go with the content they open or close. Their own position can't
/// tell: tags at the end of the note, for example, come after its line. They
/// are moved to where their content starts or ends, on the line's top edge.
fn assign_units(leaves: &mut [Leaf], starts: &[Abs], above: Abs) {
    // Where each leaf's content starts and ends, and in which units.
    let extents: Vec<Option<[(Abs, usize); 2]>> = leaves
        .iter()
        .map(|leaf| match leaf {
            Leaf::Text { clusters, .. } => {
                let (first, last) = (clusters.first()?, clusters.last()?);
                Some([
                    (first.x, unit_at(starts, first.x)),
                    (last.x + last.width, unit_at(starts, last.x)),
                ])
            }
            Leaf::Other { pos, item, .. } => {
                let width = object_width(item)?;
                let unit = unit_at(starts, pos.x);
                Some([(pos.x, unit), (pos.x + width, unit)])
            }
            Leaf::Span { .. } => None,
        })
        .collect();

    let last = starts.len() - 2;
    for (i, leaf) in leaves.iter_mut().enumerate() {
        let Leaf::Other { pos, item, unit } = leaf else { continue };
        let (x, u) = match item {
            FrameItem::Tag(Tag::Start(..)) => extents[i..]
                .iter()
                .find_map(|extent| extent.map(|[start, _]| start))
                .unwrap_or((starts[last + 1], last)),
            FrameItem::Tag(Tag::End(..)) => extents[..i]
                .iter()
                .rev()
                .find_map(|extent| extent.map(|[_, end]| end))
                .unwrap_or((Abs::zero(), 0)),
            _ => {
                *unit = unit_at(starts, pos.x);
                continue;
            }
        };
        *pos = Point::new(x, -above);
        *unit = u;
    }
}

/// The width of an item that stands for an object in the text, between which
/// and the surrounding text the line may break.
fn object_width(item: &FrameItem) -> Option<Abs> {
    match item {
        FrameItem::Group(group) => Some(group.frame.width()),
        FrameItem::Image(_, size, _) => Some(size.x),
        _ => None,
    }
}

/// How far a decoration or link area extends downwards from its position.
fn frame_height(item: &FrameItem) -> Abs {
    match item {
        FrameItem::Shape(shape, _) => shape.bbox(true).max.y,
        FrameItem::Link(_, size) => size.y,
        _ => Abs::zero(),
    }
}

/// The part of a text item made of the given glyphs.
fn sub_item(item: &TextItem, glyphs: Range<usize>) -> TextItem {
    let glyphs = &item.glyphs[glyphs];
    let lo = glyphs.iter().map(|g| g.range.start).min().unwrap_or(0);
    let hi = glyphs.iter().map(|g| g.range.end).max().unwrap_or(0);
    let text: EcoString = item.text[usize::from(lo)..usize::from(hi)].into();
    let glyphs = glyphs
        .iter()
        .map(|g| {
            let mut g = g.clone();
            g.range = g.range.start - lo..g.range.end - lo;
            g
        })
        .collect();
    TextItem { text, glyphs, ..item.clone() }
}
