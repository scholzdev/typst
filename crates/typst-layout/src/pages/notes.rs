use typst_library::diag::{SourceResult, warning};
use typst_library::engine::Engine;
use typst_library::foundations::{Content, StyleChain, Styles};
use typst_library::introspection::{Location, Locator};
use typst_library::layout::{
    Abs, Axes, Dir, Frame, FrameParent, Inherit, MarginNoteElem, MarginNoteSide, Point,
    Region, Sides, Size,
};
use typst_library::model::ParElem;
use typst_library::text::TextElem;
use typst_syntax::Span;

use crate::find::find_in_frame;

/// A margin note that is laid out, but not yet positioned on its page.
///
/// The physical side of the note is only known once the page number is known,
/// so the note is positioned in [`place_margin_notes`] during finalization.
#[derive(Clone)]
pub struct MarginNote {
    /// The baseline of the line with the note's anchor, relative to the top of
    /// the page's text area.
    anchor: Abs,
    side: MarginNoteSide,
    dy: Abs,
    gap: Abs,
    /// The space to keep between this note and the next one on the same side.
    spacing: Abs,
    span: Span,
    /// Where the note was stacked on the page it moved away from.
    top: Abs,
    /// What it takes to lay the note out again for a page with other margins.
    body: Content,
    location: Location,
    styles: Styles,
    /// The note laid out for a page whose inside margin is on the left.
    frame: Frame,
    /// The note laid out for a page whose inside margin is on the right, if
    /// the note's margin has a different width there.
    swapped: Option<Frame>,
}

/// Lays out the margin notes whose anchors are in the page's text area.
pub fn layout_margin_notes(
    engine: &mut Engine,
    inner: &Frame,
    styles: StyleChain,
    margin: Sides<Abs>,
    two_sided: bool,
) -> SourceResult<Vec<MarginNote>> {
    let mut notes = vec![];
    for (anchor, elem) in find_in_frame::<MarginNoteElem>(inner) {
        let side = elem.side.get(styles).unwrap_or_else(|| {
            if two_sided {
                MarginNoteSide::Outside
            } else if styles.resolve(TextElem::dir) == Dir::RTL {
                MarginNoteSide::Left
            } else {
                MarginNoteSide::Right
            }
        });
        let gap = elem.gap.resolve(styles);

        // On a page whose inside margin is on the right, the two-sided
        // margins trade places and the inside and outside notes switch sides.
        let width = |swap: bool| {
            let (left, right) = if two_sided && swap {
                (margin.right, margin.left)
            } else {
                (margin.left, margin.right)
            };
            let width = if side.is_left(swap) { left } else { right };
            (width - gap).max(Abs::zero())
        };

        let loc = elem.location().unwrap();
        let mut layout = |width: Abs| -> SourceResult<Frame> {
            let mut frame = crate::layout_frame(
                engine,
                &elem.body,
                Locator::synthesize(loc),
                styles,
                Region::new(Size::new(width, Abs::inf()), Axes::new(true, false)),
            )?;
            frame.set_parent(FrameParent::new(loc, Inherit::No));
            Ok(frame)
        };

        let frame = layout(width(false))?;
        let swapped = match width(true) {
            other if other != width(false) => Some(layout(other)?),
            _ => None,
        };

        notes.push(MarginNote {
            anchor,
            side,
            dy: elem.dy.resolve(styles),
            gap,
            spacing: styles.resolve(ParElem::spacing),
            span: elem.span(),
            top: Abs::zero(),
            body: elem.body.clone(),
            location: loc,
            styles: styles.to_map(),
            frame,
            swapped,
        });
    }

    Ok(notes)
}

/// Margin notes that did not fit on their page and move to the next one.
#[derive(Default)]
pub struct CarriedNotes {
    notes: Vec<MarginNote>,
    /// Where the last finalized page stacked its notes, per side, for notes
    /// that are left over after the last page.
    last: Option<LastPage>,
}

struct LastPage {
    margin: Sides<Abs>,
    swap: bool,
    next: [Abs; 2],
}

/// Positions margin notes in the frame of a full page.
///
/// Notes on the same side are stacked from top to bottom. A note that would
/// overlap the previous one moves down. Notes that carried over from the
/// previous page come first, from the top of the page's text area. A note that
/// does not fit anymore moves, as a whole, to the next page.
pub fn place_margin_notes(
    engine: &mut Engine,
    page: &mut Frame,
    notes: Vec<MarginNote>,
    carried: &mut CarriedNotes,
    margin: Sides<Abs>,
    swap: bool,
) -> SourceResult<()> {
    // The notes on the right side and on the left side, with their preferred
    // vertical positions.
    let mut sides: [Vec<(Abs, MarginNote)>; 2] = [vec![], vec![]];
    for note in notes {
        let frame = if swap { note.swapped.as_ref() } else { None };
        let baseline = frame.unwrap_or(&note.frame);
        let baseline =
            if baseline.has_baseline() { baseline.baseline() } else { Abs::zero() };
        let top = margin.top + note.anchor + note.dy - baseline;
        sides[note.side.is_left(swap) as usize].push((top, note));
    }

    let arrived = std::mem::take(&mut carried.notes);
    let next =
        place(engine, page, sides, arrived, margin, swap, [Abs::zero(); 2], false)?;
    carried.notes = next.0;
    carried.last = Some(LastPage { margin, swap, next: next.1 });
    Ok(())
}

/// Places the notes that are left over after the last page below the notes
/// there, even though they do not fit.
pub fn place_leftover_notes(
    engine: &mut Engine,
    page: &mut Frame,
    carried: CarriedNotes,
) -> SourceResult<()> {
    let CarriedNotes { notes, last } = carried;
    if let Some(LastPage { margin, swap, next }) = last {
        place(engine, page, [vec![], vec![]], notes, margin, swap, next, true)?;
    }
    Ok(())
}

/// Places the carried and the page's own notes. Returns the notes that move to
/// the next page and where the notes of each side end. On the last page, notes
/// that do not fit are placed anyway with a warning.
#[allow(clippy::too_many_arguments)]
fn place(
    engine: &mut Engine,
    page: &mut Frame,
    sides: [Vec<(Abs, MarginNote)>; 2],
    arrived: Vec<MarginNote>,
    margin: Sides<Abs>,
    swap: bool,
    start: [Abs; 2],
    last: bool,
) -> SourceResult<(Vec<MarginNote>, [Abs; 2])> {
    let limit = page.height() - margin.bottom;
    let mut moved = vec![];
    let mut ends = start;

    let mut arrived_by_side: [Vec<MarginNote>; 2] = [vec![], vec![]];
    for note in arrived {
        arrived_by_side[note.side.is_left(swap) as usize].push(note);
    }

    for (left, (own, arrived)) in
        [false, true].into_iter().zip(sides.into_iter().zip(arrived_by_side))
    {
        let mut next = start[left as usize];
        // Where the notes that stay end. A note that moves is only stacked
        // for the case that it ends up on the last page.
        let mut end = next;

        // The notes from the previous page start at the top, then the page's
        // own notes sorted by position.
        let mut own = own;
        own.sort_by_key(|&(top, _)| top);
        let queue = arrived
            .into_iter()
            .map(|note| (None, note))
            .chain(own.into_iter().map(|(top, note)| (Some(top), note)));

        for (top, mut note) in queue {
            let width = if left { margin.left } else { margin.right };
            let width = (width - note.gap).max(Abs::zero());
            let frame = match top {
                Some(_) => match (swap, &note.swapped) {
                    (true, Some(swapped)) => swapped.clone(),
                    _ => note.frame.clone(),
                },
                None => fit_frame(engine, &note, width)?,
            };

            let top = top.unwrap_or(if last { note.top } else { margin.top });
            let y = top.max(next);
            next = y + frame.height() + note.spacing;
            if y + frame.height() > limit {
                if !last {
                    note.top = y;
                    moved.push(note);
                    continue;
                }
                engine.sink.warn(warning!(
                    note.span, "margin note does not fit on its page";
                    hint: "try shortening the note or the notes before it";
                ));
            }

            let x = if left {
                margin.left - note.gap - frame.width()
            } else {
                page.width() - margin.right + note.gap
            };
            page.push_frame(Point::new(x, y), frame);
            end = next;
        }
        ends[left as usize] = end;
    }

    Ok((moved, ends))
}

/// The frame of a carried note for a column of the given width. Reuses a frame
/// laid out at that width, so that its introspection tags are not duplicated,
/// and lays the note out again otherwise.
fn fit_frame(engine: &mut Engine, note: &MarginNote, width: Abs) -> SourceResult<Frame> {
    let fits = |frame: &&Frame| frame.width() == width;
    if let Some(frame) = [Some(&note.frame), note.swapped.as_ref()]
        .into_iter()
        .flatten()
        .find(fits)
    {
        return Ok(frame.clone());
    }

    let styles = StyleChain::new(&note.styles);
    let mut frame = crate::layout_frame(
        engine,
        &note.body,
        Locator::synthesize(note.location),
        styles,
        Region::new(Size::new(width, Abs::inf()), Axes::new(true, false)),
    )?;
    frame.set_parent(FrameParent::new(note.location, Inherit::No));
    Ok(frame)
}
