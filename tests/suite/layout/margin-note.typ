// Test margin notes.

--- margin-note-basic paged ---
#set page(width: 160pt, height: 100pt, margin: (left: 10pt, right: 60pt, y: 10pt))
First line.#margin-note[A note.]
#lorem(10)#margin-note[Another note for this line.]

--- margin-note-left paged ---
#set page(width: 160pt, height: 40pt, margin: (left: 60pt, right: 10pt, y: 10pt))
Note on the left.#margin-note(side: left)[Left.]

--- margin-note-stacking paged ---
// Notes that would overlap move down.
#set page(width: 160pt, height: 100pt, margin: (left: 10pt, right: 60pt, y: 10pt))
A#margin-note[First note with several lines.]

B#margin-note[Second.]

C#margin-note[Third.]

--- margin-note-dy-gap paged ---
#set page(width: 160pt, height: 70pt, margin: (left: 10pt, right: 60pt, y: 10pt))
Lower#margin-note(dy: 10pt)[Down.]

Far#margin-note(gap: 20pt)[Far.]

--- margin-note-two-sided paged ---
// With two-sided margins, notes go outside by default and alternate.
#set page(
  width: 160pt,
  height: 50pt,
  margin: (inside: 40pt, outside: 50pt, y: 10pt),
)
One.#margin-note[Out.]#margin-note(side: "inside")[In.]
#pagebreak()
Two.#margin-note[Out.]#margin-note(side: "inside")[In.]

--- margin-note-inside-one-sided paged ---
// Inside and outside follow the binding even with one-sided margins.
#set page(width: 140pt, height: 50pt, margin: (left: 30pt, right: 50pt, y: 10pt))
Odd.#margin-note(side: "outside")[Out.]
#pagebreak()
Even.#margin-note(side: "outside")[Out.]

--- margin-note-rtl paged ---
#set page(width: 140pt, height: 40pt, margin: (left: 50pt, right: 10pt, y: 10pt))
#set text(dir: rtl)
Hello.#margin-note[Note.]

--- margin-note-columns paged ---
#set page(width: 200pt, height: 130pt, columns: 2, margin: (right: 50pt, rest: 10pt))
#lorem(8)#margin-note[In column one.]
#colbreak()
#lorem(4)#margin-note[In column two.]

--- margin-note-paragraph-end paged ---
// A note at the end of a paragraph belongs to its last line.
#set page(width: 140pt, height: 60pt, margin: (left: 10pt, right: 50pt, y: 10pt))
End.#margin-note[End.]

Next.

--- margin-note-in-block paged ---
// Notes in containers are found, too.
#set page(width: 140pt, height: 50pt, margin: (left: 10pt, right: 50pt, y: 10pt))
#block(inset: 8pt, stroke: 0.5pt)[Boxed.#margin-note[Note.]]

--- margin-note-counter paged ---
// Elements in notes can be introspected.
#set page(width: 140pt, height: 60pt, margin: (left: 10pt, right: 50pt, y: 10pt))
#let c = counter("notes")
#let note(body) = margin-note[#c.step()#context c.display(). #body]
One.#note[A.] Two.#note[B.]

--- margin-note-overflow paged ---
#set page(width: 140pt, height: 40pt, margin: (left: 10pt, right: 50pt, y: 10pt))
// Warning: 8-50 margin note does not fit on its page
// Hint: 8-50 try shortening the note or the notes before it
Short.#margin-note[A note that is much too long.]

--- margin-note-overflow-next-page paged ---
// A note that does not fit moves to the top of the next page, before the notes
// of that page.
#set page(width: 140pt, height: 80pt, margin: (left: 10pt, right: 50pt, y: 10pt))
#set text(size: 8pt)
A \ B \ C \
Low.#margin-note[A note that is far too long to fit here at all.]
#pagebreak()
Next.#margin-note[Own note.]

--- margin-note-overflow-two-pages paged ---
// A note that does not fit on the next page moves on. There it is laid out
// again for the page's margin width.
#set page(width: 140pt, height: 80pt, margin: (left: 10pt, right: 50pt, y: 10pt))
#set text(size: 8pt)
A \ B \ C \
Low.#margin-note[A note that is far too long to fit here at all.]
#pagebreak()
#set page(margin: (left: 10pt, right: 24pt, y: 10pt))
Narrow.
#pagebreak()
#set page(margin: (left: 10pt, right: 50pt, y: 10pt))
Wide.

--- margin-note-overflow-last-page paged ---
// A note that fits on no page stays on the last one with a warning.
#set page(width: 140pt, height: 40pt, margin: (left: 10pt, right: 50pt, y: 10pt))
Low.
#pagebreak()
// Warning: 6-64 margin note does not fit on its page
// Hint: 6-64 try shortening the note or the notes before it
End.#margin-note[A note that is much too long to fit anywhere.]

--- margin-note-overflow-label paged ---
// The note keeps its location when it moves.
#set page(width: 140pt, height: 80pt, margin: (left: 10pt, right: 50pt, y: 10pt))
#set text(size: 8pt)
A \ B \ C \
Low.#margin-note[A note that is far too long to fit here at all. #metadata(none) <h>]
#pagebreak()
#context test(locate(<h>).page(), 2)

--- margin-note-side-invalid eval ---
// Error: 20-21 expected alignment, "inside", "outside", or auto, found integer
#margin-note(side: 1)[A]
