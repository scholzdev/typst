use comemo::Tracked;
use typst_syntax::Span;

use crate::diag::{SourceDiagnostic, warning};
use crate::engine::Engine;
use crate::foundations::{
    Content, NativeElement, Packed, Selector, Smart, Str, StyleChain, elem,
};
use crate::introspection::{History, Introspect, Introspector, Location};

/// Repeats content without counting it again.
///
/// Content that appears several times normally counts anew each time:
/// headings and figures get new numbers, counters and state advance, and a
/// label that occurs twice can no longer be referenced. Frozen content instead
/// behaves everywhere as if it stood at its _primary_ occurrence, the first
/// one in the document. Each copy shows the numbers and state of the primary,
/// contributes nothing new to counters, state, or queries, and references and
/// links to its elements lead to the primary.
///
/// This is useful for slides that are shown again with more of them revealed,
/// for a figure repeated in a summary, or for a sentence with a footnote that
/// is quoted twice.
///
/// ```example
/// #set heading(numbering: "1.")
/// #let results = freeze[
///   = Results
///   #figure(
///     rect(width: 2cm, height: 8pt),
///     caption: [Measurements],
///   ) <measured>
/// ]
///
/// #results
/// = Discussion
/// Once more, for comparison:
/// #results
/// See @measured.
/// ```
///
/// Only introspection is frozen. Styles are not: each copy is styled where it
/// appears. Everything in the content that asks for its own position sees the
/// primary occurrence. For example, `{here().page()}` in a copy yields the page
/// of the primary.
///
/// A footnote in frozen content keeps the number of the primary. Its entry
/// appears once on each page that shows a copy of the footnote.
///
/// Frozen content is block-level. To freeze content within a paragraph, wrap
/// it in a @box, which then keeps it on one line.
///
/// ```example
/// #let claim = freeze[
///   Coffee helps#footnote[Measured once.]
/// ]
///
/// #box(claim), they say. Really:
/// #box(claim).
/// ```
#[elem(since = "unreleased", keywords = ["repeat", "slides", "copy"], Locatable)]
pub struct FreezeElem {
    /// Which occurrences are copies of each other.
    ///
    /// With `{auto}`, copies of the same content are frozen together: content
    /// written in the same place in the source and built from the same
    /// values, such as a variable that is placed several times. Content that
    /// merely looks the same, but is written twice, is not frozen together.
    ///
    /// With a string, all occurrences with that key are copies of the first
    /// one, even if their content differs. Parts of the content that are the
    /// same in a copy behave like in the primary, while parts that differ
    /// count as new. This suits slides that reveal more content step by step.
    ///
    /// ```example
    /// #set heading(numbering: "1.")
    /// #let slide(step) = freeze(key: "plan")[
    ///   = Plan
    ///   - Measure
    ///   #if step > 1 [- Compare]
    /// ]
    ///
    /// #slide(1)
    /// #slide(2)
    /// ```
    pub key: Smart<Str>,

    /// The content to freeze.
    #[required]
    pub body: Content,
}

impl Packed<FreezeElem> {
    /// The location that this occurrence's content is laid out at: that of
    /// the primary occurrence with the same key, or this occurrence's own
    /// location while no primary is known yet.
    pub fn primary(&self, engine: &mut Engine, styles: StyleChain) -> Location {
        let own = self.location().unwrap();
        let key = self.resolved_key(styles);
        engine
            .introspect(FreezePrimaryIntrospection(key, self.span()))
            .unwrap_or(own)
    }

    /// The key that identifies copies of each other.
    fn resolved_key(&self, styles: StyleChain) -> u128 {
        match self.key.get_ref(styles) {
            Smart::Custom(key) => typst_utils::hash128(&("key", key)),
            Smart::Auto => typst_utils::hash128(&("body", &self.body)),
        }
    }
}

/// Finds the first occurrence of frozen content with the given key.
#[derive(Debug, Clone, PartialEq, Hash)]
struct FreezePrimaryIntrospection(u128, Span);

impl Introspect for FreezePrimaryIntrospection {
    type Output = Option<Location>;

    fn introspect(
        &self,
        _: &mut Engine,
        introspector: Tracked<dyn Introspector + '_>,
    ) -> Self::Output {
        // Located elements are materialized, so their fields can be read
        // without the styles they were realized with.
        let styles = StyleChain::default();
        introspector
            .query(&Selector::Elem(FreezeElem::ELEM, None))
            .iter()
            .filter_map(|elem| elem.to_packed::<FreezeElem>())
            .find(|elem| elem.resolved_key(styles) == self.0)
            .and_then(|elem| elem.location())
    }

    fn diagnose(&self, _: &History<Self::Output>) -> SourceDiagnostic {
        warning!(
            self.1, "frozen content did not stabilize";
            hint: "the first occurrence of this frozen content kept changing";
        )
    }
}
