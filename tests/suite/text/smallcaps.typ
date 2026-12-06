--- smallcaps paged ---
// Test smallcaps.
#smallcaps[Smallcaps]

--- smallcaps-show-rule paged ---
// There is no dedicated smallcaps font in typst-dev-assets, so we just use some
// other font to test this show rule.
#show smallcaps: set text(font: "PT Sans")
#smallcaps[Smallcaps]

#show smallcaps: set text(fill: red)
#smallcaps[Smallcaps]

--- smallcaps-all paged html ---
#smallcaps(all: false)[Test 012] \
#smallcaps(all: true)[Test 012]

--- smallcaps-synthesis paged ---
// Without `smcp`, small capitals are only synthesized when asked for.
#set text(font: "PT Sans", size: 20pt)
#smallcaps[Smallcaps Test] \
#set text(synthesis: ("small-caps",))
#smallcaps[Smallcaps Test] \
#smallcaps(all: true)[Smallcaps TEST] \
#smallcaps[Straße naïve] \
#text(tracking: 2pt, smallcaps[Spaced out])

--- smallcaps-synthesis-real-feature paged ---
// A font with `smcp` keeps using it.
#set text(font: "Libertinus Serif", size: 20pt, synthesis: ("small-caps",))
#smallcaps[Smallcaps Test] \
#smallcaps(all: true)[Smallcaps TEST]

--- smallcaps-synthesis-fallback paged ---
// Synthesis follows the font that is actually used.
#set text(font: ("PT Sans", "Libertinus Serif"), size: 20pt)
#set text(synthesis: ("small-caps",))
#smallcaps[Hello ελληνικά]
