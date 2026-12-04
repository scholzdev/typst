--- freeze-counters paged html ---
#set heading(numbering: "1.")
#let results = freeze[
  = Results
  #figure(rect(width: 2cm, height: 8pt), caption: [Data]) <data>
]

= Intro
#results
= Discussion
#results
#figure(rect(width: 1cm, height: 8pt), caption: [More])
See @data.

--- freeze-counters-introspection paged ---
#set heading(numbering: "1.")
#let part = freeze[= Part]
#part
#part
#part
#context test(counter(heading).get(), (1,))
#context test(query(heading).len(), 1)

--- freeze-label-unique paged ---
#let thing = freeze[#metadata("value") <thing>]
#thing
#thing
#context query(<thing>).first().value

--- freeze-state paged ---
#let s = state("s", 0)
#let step = freeze[#s.update(n => n + 1) Value: #context s.get()]
#step
#step
#step
Final: #context s.final()

--- freeze-auto-distinct paged ---
// Content written twice is not frozen together, even if it looks the same.
#set heading(numbering: "1.")
#freeze[= Same]
#freeze[= Same]

--- freeze-key paged ---
#set heading(numbering: "1.")
#let slide(step) = freeze(key: "plan")[
  = Plan
  - Measure
  #if step > 1 [- Compare]
  #if step > 2 [#figure(rect(height: 6pt), caption: [Result])]
]

#for step in range(1, 4) { slide(step) }
#figure(rect(height: 6pt), caption: [After])
#context test(query(heading).len(), 1)
#context test(query(figure).len(), 2)

--- freeze-key-differs paged ---
// Different keys freeze independently.
#set heading(numbering: "1.")
#freeze(key: "a")[= A]
#freeze(key: "b")[= B]
#freeze(key: "a")[= A]

--- freeze-here paged ---
#set page(height: 3cm)
#let info = freeze[Page #context here().page()]
#info
#pagebreak()
#info

--- freeze-footnote paged ---
#set page(height: 4cm)
#let claim = freeze[A claim.#footnote[The source.]]
#claim
#claim
#pagebreak()
#claim

--- freeze-footnote-tags pdftags ---
#set pdf(standard: "ua-1")
#set document(title: "Freeze")
#set page(height: 4cm)
#let claim = freeze[A claim.#footnote[The source.]]
#claim
#pagebreak()
#claim

--- freeze-float paged ---
#set page(height: 4cm)
#let slide = freeze[
  Body
  #place(bottom, float: true)[Floating]
]
#slide
#pagebreak()
#slide

--- freeze-within paged ---
// The second occurrence of a figure must not stretch the first one over all
// content in between.
#let fig = freeze(figure(rect(), caption: [Caption]))
#fig
= Between
#fig
#context test(query(selector(heading).within(figure)).len(), 0)
#context test(query(selector(figure.caption).within(figure)).len(), 1)

--- freeze-nested paged ---
#set heading(numbering: "1.")
#let inner = freeze[= Inner]
#let outer = freeze[
  = Outer
  #inner
]
#outer
#inner
#outer

--- freeze-inline-box paged ---
#set heading(numbering: "1.")
#let note = freeze[Remember#footnote[Once.]]
Some text #box(note) and #box(note) again.

--- freeze-link paged html ---
#let target = freeze[== Target <target>]
#link(<target>)[Go to the target]
#target
#target
