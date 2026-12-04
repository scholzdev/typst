// Test warichu notes.

--- warichu-basic paged ---
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文#warichu[二行に分けた注記]を入れる。

--- warichu-break-across-lines paged ---
// The note continues on the next line with its own pair of note lines.
#set page(width: 120pt)
#set text(font: "Noto Serif CJK JP", lang: "ja")
#set par(justify: true)
本文の途中に#warichu[行をまたいで続く長めの割注で、次の行でも二行に分けて組まれる]本文が続く。

--- warichu-in-box paged ---
// A box keeps the note on one line.
#set page(width: 120pt)
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文の途中に#box(warichu[行をまたがない割注])が続く。

--- warichu-latin paged ---
// Latin notes break between words and drop the spaces at the note lines' ends.
#set page(width: 140pt)
#warichu(open: "(", close: ")")[an inline note in two lines that is fairly long and keeps going]
and the main text goes on.

--- warichu-unsplittable paged ---
// A note that can't be split stays on one centered line.
#warichu(open: "[", close: "]")[Supercalifragilistic] and #warichu[]

--- warichu-brackets paged ---
#set text(font: "Noto Serif CJK JP", lang: "ja")
#set warichu(open: "〔", close: "〕")
本文#warichu[亀甲括弧の割注]本文 \
本文#warichu(open: none, close: none)[括弧のない割注]本文

--- warichu-size paged ---
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文#warichu(size: 0.4em)[小さめの割注]本文 \
本文#warichu(size: 6pt)[固定の大きさの割注]本文

--- warichu-decorations paged ---
// Decorations are cut where the note lines end.
#set page(width: 120pt)
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文の途中に#warichu[#underline[行をまたいで続く長めの割注で、]#highlight[次の行でも二行に分けて組まれる]]本文が続く。

--- warichu-objects paged ---
// Inline objects in the note move as a whole.
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文#warichu[四角#box(fill: aqua, width: 1em, height: 0.5em)を含む割注]本文

--- warichu-introspection paged ---
// Elements in the note are located where they end up.
#set page(height: 80pt)
#set text(font: "Noto Serif CJK JP", lang: "ja")
本文#warichu[脚注#footnote[脚注の本文]と#[ラベル]<note>]本文
#context locate(<note>).position().y

--- warichu-fields eval ---
#test(warichu[注].body, [注])
#test(warichu(open: "〔")[注].open, "〔")
#test(warichu(close: none)[注].close, none)
#test(warichu(size: 0.4em)[注].size, 0.4em)

--- warichu-html html ---
本文#warichu[二行に分けて小さく組む注記]本文
#warichu(size: 0.4em, open: "[", close: none)[a note]
