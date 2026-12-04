use typst_library::diag::SourceResult;
use typst_library::engine::Engine;
use typst_library::foundations::{Packed, StyleChain};
use typst_library::introspection::{FreezeElem, Locator};
use typst_library::layout::{Fragment, Regions};

/// Lays out frozen content as if it stood at its primary occurrence.
///
/// Locations derive only from the locator and the structure of the content,
/// so laying out every copy with a locator synthesized from the primary's
/// location gives equal parts of the copies the primary's locations.
/// Introspection keeps only the first element per location, so the copies
/// count nothing anew.
#[typst_macros::time(span = elem.span())]
pub fn layout_freeze(
    elem: &Packed<FreezeElem>,
    engine: &mut Engine,
    _: Locator,
    styles: StyleChain,
    regions: Regions,
) -> SourceResult<Fragment> {
    let primary = elem.primary(engine, styles);
    crate::layout_fragment(
        engine,
        &elem.body,
        Locator::synthesize(primary),
        styles,
        regions,
    )
}
