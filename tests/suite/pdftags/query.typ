--- query-tags-duplicate-heading pdftags ---
#set pdf(standard: "ua-1")
// This will display the heading with the same location a second time
#context query(heading).join()
= Hi

--- query-tags-duplicate-labelled-element pdftags ---
#set pdf(standard: "ua-1")
#figure(alt: "Text saying: hello there")[
  hello there
] <figure>

#context query(<figure>).at(0)

--- query-tags-ambiguous-parent-place-ua pdftags ---
// Several groups with the same location are a valid logical parent: the
// float's frame attaches to the group on its page.
#set pdf(standard: "ua-1")
#place(float: true, top + left)[something] <placed>

#context query(<placed>).join()

--- query-tags-ambiguous-parent-place pdftags ---
#place(float: true, top + left)[something] <placed>

#context query(<placed>).join()

--- query-tags-ambiguous-parent-footnote-ua pdftags ---
#set pdf(standard: "ua-1")
#footnote[something] <note>

#context query(<note>).join()

--- query-tags-ambiguous-parent-footnote pdftags ---
#footnote[something] <note>

#context query(<note>).join()
