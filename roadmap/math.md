# Roadmap-Bereich: Math (Draft)

Entwürfe für die offenen Math-Punkte der offiziellen Roadmap (https://typst.app/docs/roadmap/).
Die Punkte stehen dort seit 2023 ohne Erklärung. Für jeden Punkt steht hier, aus welchen
konkreten Upstream-Issues er besteht. Stand der Recherche: 2026-12-04, Fork auf `upstream/main`
(`695ff9bbe`, Version 0.15.1), 0 Commits hinter upstream.

## Vorab: Upstream baut die Math-Syntax gerade um

Das bestimmt fast alle Entscheidungen in diesem Bereich.

- Upstream hat mit typst/typst#6442 in 0.14 die Präzedenz von Attachments geändert
  (`$f_i(x)$` sollte `(x)` nicht mehr in den Index ziehen). Laurenz hat das mit typst/typst#7084 kurz
  vor dem Release zurückgenommen, weil `$1/f_a(x)$` dadurch kaputtging. Seine Begründung: Nutzer sollen
  nicht zweimal migrieren müssen. Upstream plant stattdessen „a more holistical reconsideration of all
  edge cases“ der Math-Syntax.
- Diesen Umbau macht @isuffix (Ian Wrzesinski) auf dem Branch **`upstream/math-syntax`**. Der Branch
  hat 10 Commits Vorsprung vor `main` und wurde am 2026-10-27 rebased. Gemergt sind dort typst/typst#7741,
  #7742, #7866 und #8049. Er ändert `typst-syntax/src/parser.rs` (+92/−33), `ast.rs`, `set.rs` und
  `typst-eval/src/math.rs` (+166/−14). Die PRs tragen den Vermerk „exploratory, not necessarily a final
  decision“.
- Was nicht bricht, holt upstream vorab nach `main`: typst/typst#7137 (Parser-Aufräumen),
  typst/typst#8933 (`MathText` aufgeteilt in `MathLetter`, `MathGrapheme` und `MathNumber`, dazu
  `MathOpening`/`MathClosing`).
- Hintergrund: Laurenz' Blogpost „The Math Mode Problem“
  (https://laurmaedje.github.io/posts/math-mode-problem/) und der Forum-Thread
  https://forum.typst.app/t/opinions-needed-likely-upcoming-changes-to-math-mode-precedence/4974.

**Konsequenz für den Fork:** Nach Leitlinie 1 („Superset, kein Bruch“) darf der Fork die Math-Syntax
nicht anders ändern als upstream. Sonst sieht dasselbe Dokument hier anders aus als dort. Bei Syntax
und Präzedenz ist deshalb upstream maßgeblich. Der Fork arbeitet dort, wo upstream nichts plant oder
wo eine Änderung rein additiv ist.

---

## Fix attachment parsing priorities

**Was:** Wie stark `_`, `^`, `'`, `!`, `/` und implizite Funktionsaufrufe binden. Die bekanntesten Fälle
(heute auf 0.15.1 mit `typst eval` geprüft):

```typ
$f_i(x)$      // heute: f_(i(x)), (x) landet im Index. Gewollt: f_i (x)
$1/f_a(x)$    // heute: 1/(f_(a(x))). Der Fall, an dem #6442 gescheitert ist
$f_1'$        // heute: f_(1'), der Strich hängt an der 1. Gewollt: (f_1)'
$1/2(x+y)$ vs. $1/x(x+y)$   // unterschiedliche Gruppierung (#8002)
```

**Upstream-Stand:**
- Kern-Issue der Präzedenz: `f_i(x)`. Ein eigenes offenes Issue dafür gibt es nicht mehr, verfolgt wird
  es über typst/typst#7084 und den Forum-Thread oben.
- typst/typst#7413 (Primes): Laurenz (2025-12-02) hält es für „reasonable“, `'` auf die Präzedenz von `^'`
  zu setzen. Sonderfall `a_b'_c`: dafür käme wohl ein Fehler, der Klammern verlangt. „We'll likely make
  these changes to precedence alongside larger changes to math mode.“
- typst/typst#8002 (Fraktionsgruppierung mit impliziten Aufrufen): Laurenz (2026-03-19): „we're aware
  and currently in the process of carefully considering the options.“
- typst/typst#9037 (`^` an vordefinierten Operatoren wie `lim`/`sum` verhält sich uneinheitlich),
  typst/typst#7132 (Attachment-Abstand bei `{a_n}_(n in NN)`), typst/typst#8882 (Abstand nach `|p|^2 p`,
  Laurenz lässt es offen „until we have made a definitive decision“), typst/typst#7334 (Attachments
  schlucken Abstände um Strings), typst/typst#3704 (Exponent nach mehrzeiligem Ausdruck landet in der
  ersten Zeile).
- Mehrfach-Attachments als Gruppierung: typst/typst#8028 und typst/typst#8980. Laurenz: Attachments
  werden beim Layout bewusst zusammengeführt (`resolve_attach`). mkorje schlägt stattdessen echte
  Multiscripts vor (siehe „Provide more primitives“).
- Abgebrochene PRs: typst/typst#6442 (gemergt, dann revertet), typst/typst#7072 (geschlossen zugunsten
  #7084), typst/typst#7003 „Runtime Math Parsing“ (geschlossen, Branch `upstream/archive/math-runtime-parsing`).
- Auf `math-syntax` gibt es schon `9d75a04ae Improve math-attach-followed-by-func-call` mit neuen
  Erwartungen für `A_2(z)`, `pi_f(y)`, `e^abs(gamma)` usw. (`tests/suite/math/attach.typ`).
  **Upstream arbeitet also gerade aktiv daran.**

**Ist-Zustand im Code:**
- `crates/typst-syntax/src/parser.rs:270` `math_expr_prec`: Pratt-Parser für Math.
  - `:282-290`: Ident direkt gefolgt von `(` wird zu `MathCall`.
  - `:331-341`: impliziter Funktionsaufruf für „continuable“ Knoten.
  - `:345-398`: Infix/Postfix-Schleife mit Attachment-Ketten. Der Primes-Sonderfall steht in `:383-386`.
- `parser.rs:403-420`: `MATH_FUNC_PREC = 2`, `MATH_ROOT_PREC = 2`, `math_op` mit `/`=1,
  `_`/`^`/`'`=2, `!`=3. Primes und `!` binden nur ohne vorangehenden Whitespace (`had_trivia`).
- `crates/typst-syntax/src/lexer.rs:652` `Lexer::math`, Primes ab `:704`.
- `crates/typst-eval/src/math.rs:148` `impl Eval for ast::MathAttach`.
- Layout: `crates/typst-library/src/math/ir/resolve.rs:410` `resolve_attach` (Merging verschachtelter
  Attachments), `crates/typst-layout/src/math/scripts.rs:101` `layout_attachments`, `:345`
  `compute_script_shifts` (Regel für #7132).

**Plan:**
1. Nichts am Parser ändern, solange `math-syntax` nicht in `main` ist.
2. Einen Fork-Test-Ordner anlegen (`tests/suite/math/fork-attach.typ`) mit den Fällen aus #7413, #8002,
   #9037, #7132 und #8882. Erwartungen erstmal so, wie `main` heute rendert. Wenn upstream dann mergt, sieht
   man im Rebase sofort, was sich ändert.
3. Was nicht von der Syntax abhängt, kann der Fork vorziehen und upstream anbieten: #3704 (Layout des
   Exponenten nach mehrzeiligem Ausdruck, `typst-library/src/math/ir/multiline.rs`) und #7132 (Regel in
   `compute_script_shifts`). Beides ändert nur das Rendering, die Syntax bleibt gleich.
4. Sobald upstream mergt: rebasen und die Fork-Tests nachziehen. Sonst nichts.

**Aufwand:** L, wenn der Fork es selbst machen würde. Die Präzedenzregeln hängen voneinander ab
(`/` gegen Juxtaposition, `'` gegen `_`, implizite Aufrufe), und laut #7084 ist genau das schiefgegangen.
Mit „warten“: S (Tests plus Rebase).

**Fork-Risiko:** Sehr hoch. `parser.rs` und `typst-eval/src/math.rs` sind genau die Dateien, die
`math-syntax` umbaut. Jede eigene Änderung dort erzeugt Rebase-Konflikte und verletzt außerdem
Leitlinie 1. **Empfehlung: warten.** #3704 und #7132 sind reine Layout-Fixes und können vorher kommen.

**Offene Fragen**
- Wann landet `math-syntax` in `main`, und mit welchem Release? Das ist nicht öffentlich festgelegt.
- Übernimmt der Fork upstreams neue Präzedenz sofort, wenn sie in `main` ist, auch wenn es noch kein
  Release gibt? (Empfehlung: ja, Leitlinie 2.)

---

## Fix syntactic quirks

**Was:** Kleinere Ecken der Math-Syntax, die überraschen, aber nicht an der Präzedenz hängen:

```typ
$ a = b_ \ c = d $          // `_` schluckt den Zeilenumbruch (#1435), heute: attach(b, b: linebreak())
$ sum_(x in ]0, 1]) x $     // `]` schließt die Script-Klammer (#896)
$ $                         // leere Gleichung mit Leerzeichen ist keine Block-Gleichung (#4791)
$ forall x. x = 1 $         // `.` ist keine Interpunktion (#5700)
$chevron(x, y)$             // Fehler „unexpected argument“ (#8586)
```

**Upstream-Stand** (gruppiert):
- *Auf `math-syntax` schon gelöst:* typst/typst#4791 (über #7741 „Make `$  $` act like a block
  equation“), typst/typst#1435 (über #7742 „disallow linebreaks in operands“), außerdem bessere Fehler
  für unvollständige Operatoren und Delimiter (#7742, Commit `e6d615528`), Warnung bei `$x $`/`$ x$` (#8049),
  Fehler für Funktionsliterale in Math (#7866). typst/typst#9046 (Zeilenumbrüche und Alignment-Punkte in
  Inline-Math verbieten) ist offen und gehört thematisch dazu.
- *Diagnosen:* typst/typst#8913 „Sometimes a comma is just a comma“ (Laurenz: Fehler soll aufs Escapen
  hinweisen), typst/typst#3802 (falsche Meldung „missing argument“), typst/typst#2993.
- *Lexing:* typst/typst#8977 (Escape-Sequenzen wie `T\u{0327}` sollen mit dem vorherigen Zeichen einen
  Graphem bilden. In #8933 hat isuffix angedeutet, das mit `MathGrapheme` zu lösen, „still need to discuss
  tradeoffs“), typst/typst#5700 (Punkt als Dezimaltrenner oder als Interpunktion. mkorje/MDLC01 tendieren
  zu: im Zahlen-Zweig Klasse `Normal`, sonst Interpunktion), typst/typst#9094 (Leerzeichen nach `,` vor
  Strings).
- *Delimiter:* typst/typst#896. Laurenz (2025-11-06): „not that simple“, weil in Math jede öffnende
  Klammer zu jeder schließenden passt (`[a, b)`).
- *Aufrufe:* typst/typst#8586 (Delimiter-Symbole wie `chevron` nehmen nur ein Argument),
  typst/typst#2330, typst/typst#5636 (Gleichungen in Funktionsargumenten werden immer inline),
  typst/typst#6098.
- *Abstände durch Klassen:* typst/typst#8165 (postfix `+`), typst/typst#5769, typst/typst#7793 (mkorje:
  entspricht TeX, kein Bug).
- *Upstream abgelehnt, deshalb nicht im Fork:* typst/typst#2634 (Funktionen ohne Klammern aufrufen,
  Laurenz: „Symbols aren't functions“), typst/typst#4717 (beliebige Klammerpaare als Gruppierung,
  Laurenz 2026-10-29: „not really in favor“).

**Ist-Zustand im Code:**
- `crates/typst-syntax/src/parser.rs:226` `equation`, `:246` `math_exprs`, `:427` `math_delimited`,
  `:459` `math_args`.
- `crates/typst-syntax/src/lexer.rs:652` `Lexer::math` (Shorthands, `,`, `;`, Delimiter).
- `crates/typst-eval/src/call.rs:93` `eval_math_call` (Argumentbehandlung für #8586 und #3802).
- `crates/typst-library/src/math/ir/resolve.rs:276` `resolve_text` und `:1197` `resolve_class`
  (Klassenzuordnung für #5700).

**Plan:**
1. Nichts selbst machen, was in `math-syntax` schon gelöst ist (#4791, #1435, Operator-Fehler). Kommt
   mit dem Rebase.
2. Reine Diagnose-Fixes vorziehen (#8913, #3802). Die ändern kein gültiges Dokument, nur Fehlermeldungen,
   sind also mit Leitlinie 1 vereinbar. Sie stehen in `eval_math_call`, nicht im Parser, deshalb kaum
   Konflikte. Gleich als upstream-PR anbieten.
3. #5700 (Punkt): reines Layout/Klassen-Thema in `typst-library/src/math/ir`. Umsetzung nach mkorjes
   Vorschlag: Punkt innerhalb einer `MathNumber` → `Normal`, sonst `Punctuation`. Das ändert die Ausgabe
   bestehender Dokumente (`forall x.` bekommt Abstand). Vorher upstream fragen, ob sie es so wollen.
4. #8586 (Delimiter-Aufrufe mit mehreren Argumenten): Symbol-Aufruf mit mehreren Positionsargumenten
   per `,` joinen, wie `lr` es macht. Additiv, denn heute ist es ein Fehler.
5. #8977 und #896 warten auf `math-syntax`, weil beide das Lexing bzw. die Delimiter-Zuordnung betreffen.

**Aufwand:** M. Viele kleine, unabhängige Fixes (jeweils S). In der Summe aber mehrere Crates
(`typst-syntax`, `typst-eval`, `typst-library`), und jeder Fix braucht eigene Tests.

**Fork-Risiko:** Hoch für alles in `parser.rs`/`lexer.rs` (`math-syntax`), niedrig für Diagnosen in
`call.rs` und Klassenlogik in `ir/`. **Empfehlung:** Diagnosen und #8586 jetzt machen, den Rest
mit `math-syntax` abwarten.

**Offene Fragen**
- Kommt #9046 (Inline-Math ohne Zeilenumbrüche) in `math-syntax`? Es wäre ein Bruch, den der Fork nicht
  allein machen darf.
- #5700: Hängt man das am Whitespace auf (`x.y` gegen `x. y`)? MDLC01 erwähnt, dass manche Nutzer
  Whitespace-Sensitivität ablehnen.

---

## Fix font handling

**Was:** Welche Schrift wofür in Math benutzt wird. Heute setzt jede Gleichung `New Computer Modern Math`
mit Gewicht 450, auch für Strings, Content-Blöcke und Gleichungsnummern:

```typ
#set text(font: "Libertinus Serif")
$ "Gewinn" = sum_i x_i $   // "Gewinn" kommt aus NCM Math, nicht aus Libertinus (#366)
*Fett: $x + y$*            // strong macht auch die Math fett (#5385)
```

**Upstream-Stand:**
- typst/typst#366 „Text in math mode should use text font“ (83 👍, meistgewünschtes Math-Issue) und
  typst/typst#1125 „Clearer syntax for displaying text/vars in math“ (55 👍).
  **Aktiver Draft-PR typst/typst#7855** von mkorje: neues Element `math.var`, in das einzelne Buchstaben
  automatisch gewickelt werden. Strings und `#[...]` nutzen dann die Textschrift, Gleichungsnummern auch.
  Der PR schließt #366, #1125, #6737, #5081, #5818 und reduziert #4303. Er ist Draft, zuletzt aktualisiert
  am 2026-09-18, mit offenem To-do „Discuss remaining failing tests / Update docs“. Die Diskussion im PR
  ist uneinig, ob `math.op` die Text- oder die Math-Schrift bekommen soll. Eine ältere Variante,
  typst/typst#7577 (`math.num`), ist geschlossen.
- Hauptschrift bei Fallback-Listen: typst/typst#6737. mkorje erklärt, dass die erste Schrift *ohne*
  `covers` die MATH-Konstanten liefert. Laurenz (2025-08-13) findet sowohl „erste Schrift ohne covers“ als
  auch „erste MATH-Schrift“ „slightly random“. Unentschieden.
- Gewicht: typst/typst#5385. Laurenz schlägt vor, das Gewicht 450 der Gleichung als Delta statt absolut
  zu setzen. mkorje nennt ein Gegenbeispiel. Laurenz: „Both are kinda bad then.“ **Entschieden im Fork:**
  `auto` bleibt Textgewicht + 50, eine Zahl bleibt absolut. Es ist nichts zu bauen. Verwandt:
  typst/typst#1155 (Laurenz/mkorje: bei fettem Umfeld ist fette Math eher gewollt).
- typst/typst#8732: CJK-Fallback in Math und Raw zuerst auf die Textschrift (kein Math-Label, aber
  dasselbe Thema).
- typst/typst#8137: Math-Alphanumerik aus Bold/Italic-Schnitten nachbilden. MDLC01 und Enivex sind
  dagegen, weil es Nicht-Math-Schriften fördert.
- typst/typst#7243: zu eifriges dotless i/j seit 0.14 (Regression aus typst/typst#6336, laut mkorje).
- typst/typst#8979: variable Math-Fonts. Blockiert auf die Migration zu `harfrust`/`read-fonts`,
  typst/typst#8172 (Draft, mkorje).
- typst/typst#6201: MATH-Metriken überschreiben. Laurenz: „slippery slope“, eher nein.
- Schon gemergt: typst/typst#6365 „Support multiple fonts in math“ (0.14).

**Ist-Zustand im Code:**
- `crates/typst-library/src/math/equation.rs:203-220` `ShowSet for Packed<EquationElem>`: setzt
  `TextElem::weight = 450` (`:214`) und `TextElem::font = "New Computer Modern Math"` (`:215-218`) für
  die ganze Gleichung, inklusive Nummer.
- `crates/typst-layout/src/math/mod.rs:618` `get_font`: wählt die Basisschrift für die MATH-Konstanten,
  nämlich die erste Familie mit `covers().is_none()` (`:631`). `:640` `warn_non_math_font`.
- `crates/typst-layout/src/math/mod.rs:216-217`: Die Gleichungsnummer wird mit den Styles der Gleichung
  gelayoutet, also in der Math-Schrift.
- `crates/typst-layout/src/math/text.rs:17` `layout_text`, `:69` `layout_glyph`, `:128` `has_dtls_feat`
  (#7243). `crates/typst-layout/src/math/shaping.rs:20` `shape`.

**Plan:**
1. #366/#1125 **nicht** selbst bauen. #7855 ist ein großer Design-Schritt (neues Element, neue
   Default-Schriften) mit offener Diskussion. Würde der Fork das allein machen, rendert er Dokumente anders
   als upstream (Leitlinie 1). Wenn #7855 gemergt ist, kommt es per Rebase.
2. Was der Fork unabhängig vorziehen kann (jeweils `typst-layout`, wenig Konflikt):
   - #7243: Default für `dotless` nur bei Akzenten aktivieren, die die Glyphe tatsächlich überdecken.
     Bugfix mit Regressionstest. S.
   - Gleichungsnummer in der Textschrift (ein Teil von #7855): beim Layout der Nummer den Font-Style der
     Gleichung zurücksetzen. Das ist allerdings eine sichtbare Änderung und Teil von #7855, deshalb
     **nur, wenn #7855 länger liegen bleibt**.
3. #6737 (Wahl der Hauptschrift): erst entscheiden, wenn upstream sich festlegt. Bis dahin nur die
   Warnung verbessern: sie soll sagen, *welche* Schrift die Konstanten liefert und warum.
4. #8979 hängt an #8172. Nichts tun.

**Aufwand:** L für das Gesamtpaket (#7855 berührt Eval-Defaults, Layout, Doku, sehr viele
Referenzbilder). Die Teilfixes in Schritt 2 und 3 sind S.

**Fork-Risiko:** Hoch, wenn der Fork #366 selbst löst: Upstream baut es in #7855 gerade (Draft), und es
würde jedes Referenzbild mit Text in Math ändern. **Empfehlung: warten.** #7243 kann sofort kommen.

**Offene Fragen**
- Falls #7855 2027 noch Draft ist: will der Fork eine Opt-in-Variante (z. B. als Set-Regel), die
  standardmäßig aus ist und Leitlinie 1 deshalb nicht verletzt? Dafür müsste man klären, ob sich die
  Semantik von `math.var` sauber opt-in machen lässt.
- ~~#5385: absolut oder Delta?~~ Entschieden: `auto` = Textgewicht + 50, Zahl = absolut. Nichts zu bauen.

---

## Provide more primitives

**Was:** Bausteine, aus denen man Mathe-Notation selbst zusammensetzt, statt auf eingebaute Funktionen
angewiesen zu sein. Die ursprüngliche Roadmap von 2023 (`docs/roadmap.md`, Commit `615b1eacc`) nennt
daneben „Unified layout primitives across normal content and math“. Konkret fehlt heute zum Beispiel:

```typ
$ atop(n, k) $                       // Bruch ohne Strich (#7686), gibt es nicht
$ attach(T, tr: (a, b), br: (c,)) $  // Tensor-Indizes, gestaffelt (#8980), gibt es nicht
$ frac(a, b, stroke: red) $          // Strich stylen (#6646), gibt es nicht
```

**Upstream-Stand** (nach Primitive gruppiert):
- *Gestapelte Elemente ohne Strich:* typst/typst#7686. **Aktiver PR typst/typst#8788** (RubenVerg,
  zuletzt 2026-12-01, aktuell mit Merge-Konflikt). Er führt laut Diff ein neues `AtopElem` mit
  `delim`-Feld ein. isuffix hat selbst Commits nachgeschoben und empfiehlt, `frac` und `binom` später auf
  dieses Element umzustellen sowie `stroke` öffentlich zu machen (heute privat als `line` in
  `FractionItem`). Doppelter Bruchstrich (typst/typst#7905) wurde als Duplikat von typst/typst#2835
  geschlossen.
- *Linien stylen:* typst/typst#6646 (Bruchstrich, `underline`, `overline`). In #8788 als „später
  `Smart<Option<Stroke>>`“ vorgesehen.
- *Multiscripts / Tensor-Notation:* typst/typst#8980 (mkorje: „ability to layout arbitrary levels of
  scripts“, analog `mmultiscripts` in MathML), ersetzt das Gruppierungs-Issue typst/typst#8028. Kein PR.
- *Gruppierung mehrzeiliger Gleichungen:* typst/typst#8983 `math.group` (mkorje). MDLC01 merkt an, dass
  der Name in typst/typst#1767 schon anders verwendet wurde. Kein PR.
- *Attachment-Positionen:* typst/typst#7954 (feinere Positionen als „rechts unten“/„darunter“),
  typst/typst#3242 (Underbrace-Annotation darf unter Nachbarn ragen, 33 👍).
- *Größen:* typst/typst#1753 (`\mathchoice`-Äquivalent; Laurenz 2023: Größen sollen normale Set-Rule-Styles
  werden), typst/typst#6390 (`display()` & Co. gegen Show-Regeln).
- *Eigene große Operatoren:* typst/typst#6270 (mkorje erklärt, dass Stretching über Glyph-Varianten
  läuft. `math.stretch` existiert, deckt den Fall aber nicht vollständig ab).
- *Akzente:* typst/typst#422 (beliebige Zeichen bzw. beliebiger Content als Akzent; heute nimmt
  `AccentElem.accent` nur den Typ `Accent`).
- *Abstände:* typst/typst#6431 (negative Abstände). **Aktiver PR typst/typst#6358** (mkorje, relative und
  fraktionale Abstände; Laurenz ist 2026-11-05 einverstanden, fraktionale Abstände in Display-Math
  erstmal wegzulassen). **Draft typst/typst#5183** `column-gap` für `math.equation` (mkorje, seit 2025-11
  ruhig).
- *Vordefinierte Operatoren* (klein): typst/typst#7424 (`argmin`, `argmax`, `sgn`), typst/typst#8601
  (`span`).
- *Matrix:* **PR typst/typst#8892** `transpose` für `math.mat` (offen).

**Ist-Zustand im Code:**
- Elementliste: `crates/typst-library/src/math/mod.rs:48-94` (`define_elem`/`define_func`). Es gibt
  `attach`, `stretch`, `scripts`, `limits`, `accent`, `frac`, `binom`, `lr`, `mid`, `class`, `op`,
  `primes`, `display`/`inline`/`script`/`sscript`. Ein `atop`, `group` oder Multiscripts gibt es nicht.
- `crates/typst-library/src/math/attach.rs:20` `AttachElem` (genau eine Content-Option pro Position:
  `t`, `b`, `tl`, `bl`, `tr`, `br`), `:115` `StretchElem`.
- `crates/typst-library/src/math/frac.rs:25` `FracElem`, `:96` `style`, `:134` `BinomElem`.
- `crates/typst-library/src/math/ir/resolve.rs:728` `resolve_vertical_frac_like` (gemeinsamer Pfad für
  `frac` und `binom`), `:410` `resolve_attach`.
- `crates/typst-layout/src/math/fraction.rs:14` `layout_fraction`, `crates/typst-layout/src/math/scripts.rs:101`
  `layout_attachments`.

**Plan:** Jedes Primitive ist ein eigenes kleines Projekt. Sie sind additiv (neue Elemente oder Felder)
und brechen keine Dokumente, passen also gut zum Fork. Reihenfolge nach Nutzen und Konfliktrisiko:
1. **Nicht** selbst bauen: `atop` (#8788 läuft), relative Abstände (#6358 läuft), `transpose` (#8892
   läuft). Kommt per Rebase.
2. Vordefinierte Operatoren #7424/#8601: in `typst-library/src/math/op.rs` ergänzen. Trivial, gleich
   upstream anbieten.
3. Multiscripts (#8980): `AttachElem` so erweitern, dass `tr`/`br` (und links) mehrere gestaffelte Einträge
   annehmen. Ein Array von Content fällt weg, weil es mit bestehenden Content-Argumenten kollidiert.
   Vorschlag stattdessen: ein eigenes Element. Betroffen: `attach.rs`, `ir/resolve.rs` (`resolve_attach`
   darf diese nicht mergen), `typst-layout/src/math/scripts.rs`, MathML-Export (`mmultiscripts`).
   Vorher upstream mit mkorje abstimmen, wie es heißen soll.
4. `math.group` (#8983): wickelt eine mehrzeilige Gleichung ein, damit sie innerhalb einer anderen mit
   korrekter Grundlinie gesetzt wird. Betroffen: `ir/multiline.rs`, `ir/resolve.rs`.
5. `stroke` für Bruchstrich/Linien (#6646): erst nach #8788, weil isuffix den Umbau (`frac` → `atop` +
   `stroke`) dort skizziert.
6. Underbrace-Annotation (#3242) und feinere Attachment-Positionen (#7954): eher Layout-Optionen als
   Primitives. Hinten anstellen.

**Aufwand:** L für den ganzen Punkt, aber jedes Teil ist S bis M (Operatoren S, `group` M, Multiscripts
M bis L wegen MathML und Merging-Logik).

**Fork-Risiko:** Merge-Konflikte gering (neue Elemente, neue Dateien). Das echte Risiko ist ein
**API-Konflikt**: Wenn upstream später dasselbe Primitive unter anderem Namen oder mit anderer Signatur
einführt, hat der Fork zwei Varianten oder muss brechen. Deshalb jedes neue Element vorher im Issue
abstimmen und am besten direkt upstream einreichen. Bei `atop`, Abständen und `transpose` **warten**,
dort laufen PRs.

**Offene Fragen**
- Multiscripts: eigenes Element oder Erweiterung von `attach`? Davon hängt ab, wie stark der Fork von
  upstreams `AttachElem` abweicht.
- Soll der Fork #1753 (Größen als Set-Rule-Styles) angehen? Das wäre ein Umbau der Größenlogik und
  gehört eher zu „Big fractions“.

---

## Improve equation numbering

**Was:** Heute bekommt jede Block-Gleichung genau eine Nummer, auch wenn sie mehrere Zeilen hat. Gewünscht
ist eine Nummer pro Zeile, Nummern nur für referenzierte Gleichungen, eigene Tags und Unterzähler:

```typ
#set math.equation(numbering: "(1)")
$ a &= b \      // (1)
  c &= d $      // (2) – heute: eine Nummer für beide Zeilen
$ E = m c^2 $ <einstein>   // Nummer nur, weil es referenziert wird (#3031)
```

**Upstream-Stand:**
- typst/typst#380 „Fine grained equation numbering control“ (103 👍, zweithöchstes Math-Issue).
  Laurenz hat einen Entwurf in typst/typst#1849 (Kommentar 1690058415): neues Argument `numbering-mode`
  mit `"by-equation"`, `"by-line"`, `"by-label"`. Labels können an Zeilen stehen, das erzeugt einen
  impliziten Zeilenumbruch. Sub-Nummern über das Muster (`"(1.a)"`). In typst/typst#3031 schreibt er am 2025-08-26, die
  Aspekte müssten „holistically“ betrachtet werden.
- Gescheiterte PRs: typst/typst#1849 (WIP, geschlossen 2023, „design work to do“), typst/typst#3969
  `number-mode` (geschlossen nach Discord-Diskussion), typst/typst#8086 (abgelehnt, weil KI-generiert).
  **Kein aktiver PR.**
- Duplikate und Teilaspekte: typst/typst#3031 (gelabelte Gleichungen automatisch nummerieren),
  typst/typst#6659 (eigener Text statt Nummer, wie `\tag`), typst/typst#6078 (`caption`),
  typst/typst#8803 (Figure-Kind einer Gleichung).
- Layout-Bugs: typst/typst#7221 (Nummer kollidiert mit langer Gleichung), typst/typst#4630 (falsche
  Position bei `page(width: auto)`), typst/typst#5128 (Zeilennummern pro Gleichungszeile).
- HTML: typst/typst#8117 (Nummern im MathML-Export).
- Angrenzend: **PR typst/typst#7931** (mkorje, Block-Gleichungen als Teil von Absätzen; Laurenz
  2026-11-06 „overall happy“). Der PR berührt Block-Layout, nicht die Nummerierung.

**Ist-Zustand im Code:**
- `crates/typst-library/src/math/equation.rs:76` `numbering`, `:93` `number_align`, `:111`
  `supplement`. `:222-227` `Count for Packed<EquationElem>`: ein `CounterUpdate::Step` pro Gleichung.
  `:247` `Numbering`-Getter für `Refable`.
- `crates/typst-layout/src/math/mod.rs:106` `layout_equation_block`: `:204-217` zählt einmal und layoutet
  die Nummer in den Styles der Gleichung. `:228-246` hängt dieselbe Nummer an jede Seiten-Region.
  `:251` `add_equation_number` richtet sie an der ersten oder letzten Zeile aus (`:300-310`).
  `:318` `resize_equation`.
- Mehrzeilige Struktur: `crates/typst-library/src/math/ir/multiline.rs` (`AlignedRow`, `split_at_align`).
- Labels in Math gibt es syntaktisch nicht. `<` ist im Math-Lexer ein Symbol bzw. Shorthand
  (`lexer.rs:664-674`). `$ a = b #<foo> $` rendert heute den Label-Wert als Raw-Text `<foo>` (geprüft
  mit `typst eval`).

**Plan:**
1. Bugfixes zuerst, unabhängig vom Design: #4630 (Positionierung bei unbegrenzter Breite) und #7221
   (Kollision: Nummer in die nächste Zeile setzen, wenn kein Platz ist, wie `amsmath`). Beide nur in
   `add_equation_number`/`resize_equation`. M.
2. Design festlegen. Laurenz' Entwurf aus #1849 übernehmen, weil er am ehesten upstreams spätere Lösung
   trifft: `numbering-mode: "by-equation" | "by-line" | "by-label"` auf `math.equation`, Default
   `"by-equation"`, also kein Bruch.
3. Zeilen-Labels: In Math ein eingebettetes Label `#<name>` am Zeilenende als Zeilen-Label
   interpretieren (heute rendert es nutzlos als Raw-Text, daher praktisch kein Bruch). Neue Syntax braucht
   es dafür nicht, `typst-syntax` bleibt unberührt. Umsetzung: in `typst-eval/src/math.rs` bzw. beim
   Auflösen in `ir/resolve.rs` ein Label vor `linebreak()` als Markierung an die Zeile hängen.
4. Zählen: Bei `"by-line"`/`"by-label"` ein `CounterUpdate::Step` pro nummerierter Zeile. Dafür muss
   `Count` die Zeilenzahl kennen, die erst nach dem Auflösen feststeht. Wahrscheinlich braucht es ein
   eigenes Unterelement pro Zeile (lokalisierbar, `Refable`), damit `@label` auf die Zeile zeigt.
5. Layout: In `layout_equation_block` pro Zeile eine Nummer setzen. `MathRunFrameBuilder` hat die Frames
   pro Zeile schon. `add_equation_number` auf „Nummer an Zeile i“ verallgemeinern.
6. #6659 (`\tag`): als Feld am Zeilen-Element (Text statt Zähler), sobald 4. steht.
7. MathML (#8117) erst danach.

Betroffene Crates: `typst-library` (equation.rs, ir/), `typst-layout` (math/mod.rs), `typst-eval`
(math.rs für Zeilen-Labels), `typst-html` für #8117.

**Aufwand:** L. Das Design ist offen, Zählen und Introspektion pro Zeile sind neu (Lokalisierung,
Referenzen, Outline), und es gibt viele Layout-Sonderfälle (Seitenumbruch, `number-align`,
`by-label`). Die Bugfixes in Schritt 1 allein sind M.

**Fork-Risiko:** Mittel. Upstream baut es gerade nicht (kein aktiver PR), der Fork würde also nicht
doppelt arbeiten. Konflikte drohen in `typst-layout/src/math/mod.rs` und `equation.rs`, die #7855
(Schrift der Nummer) und #7931 (inlinable Blocks) ebenfalls anfassen. Wenn upstream später ein anderes
Design wählt, gibt es zwei APIs. Deshalb die Namen aus Laurenz' Entwurf übernehmen und das Design vor dem
Bauen im Issue #380 vorstellen.

**Offene Fragen**
- `#<label>` in Math als Zeilen-Label: Akzeptiert upstream das, oder will es eigene Syntax (`<label>`
  direkt in Math, was mit `<` als Symbol bricht)?
- Wie verhält sich eine Zeilen-Nummer bei `"by-line"`, wenn die Gleichung über eine Seite bricht? Heute
  bekommt jede Region dieselbe Nummer (`mod.rs:228-246`).
- Sub-Nummerierung `(1a)`, `(1b)`: über das Numbering-Muster oder über ein eigenes Feld?

---

## Big fractions

**Was:** Der Punkt steht seit der ersten Roadmap-Version (Commit `615b1eacc`, 2023-07) ohne Erklärung
auf der Liste. Am besten passt er zu typst/typst#1117 „How to make fraction's content bigger?“ (Mai 2023)
und typst/typst#3800 („fraction is too small in inline math mode“, LaTeX `\dfrac`). Zähler und Nenner
schrumpfen bei jeder Ebene eine Stufe (Display → Text → Script → ScriptScript). Für Kettenbrüche
(`\cfrac`) oder große Brüche im Fließtext gibt es keinen Weg außer `display()` auf jeder Ebene:

```typ
$ 1/(1 + 1/(1 + 1/(1 + x))) $          // innere Ebenen winzig (gerendert und geprüft)
$x = display((sum_i x_i/y_i)/(sum_i 1/y_i))$   // hilft nur der äußeren Ebene
```

Geprüft auf 0.15.1: Zeilenumbrüche im Zähler (`(a \ b)/c`) funktionieren schon, „big“ heißt hier also
nicht „mehrzeilig“.

**Upstream-Stand:**
- Kein offenes Issue mit dem Titel. #1117 und #3800 sind geschlossen, ohne Maintainer-Kommentar. In
  #1117 verweist der Autor auf einen `box`-Workaround aus einer Discussion.
- Verwandt: typst/typst#6390 (Größenfunktionen gegen Show-Regeln, MDLC01: die innerste gewinnt),
  typst/typst#1753 (Laurenz: Größen sollen normale Set-Rule-Styles werden), typst/typst#6114 (`binom`
  zu niedrig im Vergleich zu TeX).
- Schon da: `frac(style: "vertical" | "skewed" | "horizontal")` (typst/typst#6672, seit 0.14) und
  typst/typst#7685 (korrekte Font-Konstanten für Brüche ohne Strich).
- **Kein aktiver PR.**

**Ist-Zustand im Code:**
- `crates/typst-library/src/math/style.rs:347` `style_for_numerator` und `:365`
  `style_for_denominator`: feste Abstufung Display→Text→Script→ScriptScript, Nenner zusätzlich cramped.
- `crates/typst-library/src/math/ir/resolve.rs:728` `resolve_vertical_frac_like`: wendet die Styles
  bedingungslos an (`:736-737`, mit `styles` des Bruchs).
- `crates/typst-library/src/math/frac.rs:96` `style`, `:115` `FracStyle`.
- `crates/typst-library/src/math/style.rs:177` `display` (setzt nur die Größe des Arguments).
- `crates/typst-layout/src/math/fraction.rs:14` `layout_fraction` (Abstände aus den MATH-Konstanten,
  abhängig von der Größe).

**Plan:**
1. Neues, einstellbares Feld auf `FracElem` (Vorschlag, existiert nicht): `shrink: bool`, Default `true`.
   Mit `false` behalten Zähler und Nenner die Größe des Bruchs (Nenner weiterhin cramped). Das entspricht
   `\cfrac`. Mit `#set math.frac(shrink: false)` geht das dokumentweit. `display(a/b)` plus `shrink: false`
   ergibt `\dfrac`-Verhalten für jede Ebene.
2. Umsetzung in `resolve_vertical_frac_like`: bei `shrink == false` statt `style_for_numerator` nur
   `style_cramped()` für den Nenner. `binom` behält das alte Verhalten. Gilt nur für `FracStyle::Vertical`,
   `skewed`/`horizontal` ignorieren das Feld.
3. Tests: `tests/suite/math/frac.typ` mit Kettenbruch, Inline-Bruch mit `display`, Set-Regel, `binom`
   unverändert.
4. MathML: `mfrac` mit `displaystyle="true"` auf Zähler/Nenner (`typst-html`). Prüfen, ob die bestehende
   MathML-Ausgabe Größen schon so abbildet.
5. Mit upstream abstimmen, bevor es gemergt wird. Der Name darf nicht mit #8788 (`atop`) kollidieren,
   das den Bruch-Code ebenfalls umbaut.

**Aufwand:** S bis M. Die Logik ist eine Verzweigung an einer Stelle, das Layout leitet alle Abstände
schon aus der Größe ab. Der Rest sind Tests, Doku und MathML.

**Fork-Risiko:** Gering bis mittel. Additiv, ändert kein bestehendes Dokument. Konfliktpunkt ist
`ir/resolve.rs` rund um `resolve_vertical_frac_like`, das #8788 gerade umbaut (`AtopElem` teilt sich den
Pfad). Deshalb erst nach #8788 implementieren oder auf dessen Branch aufsetzen. Upstream baut „Big
fractions“ selbst nicht.

**Offene Fragen**
- Meint upstream mit „Big fractions“ wirklich das? Eine Rückfrage auf Discord oder als Kommentar am
  Roadmap-Punkt wäre billig. Alternativ könnten Brüche gemeint sein, die über Zeilenumbrüche laufen
  (`\splitfrac`).
- Feld (`shrink`) oder allgemeiner Mechanismus aus #1753 (Größen als Styles, z. B. ein Größen-Offset pro
  Ebene)? Der allgemeine Weg ist sauberer, aber deutlich größer (L) und vermutlich upstreams Absicht.

---

## Empfohlene Reihenfolge für den Bereich

1. **Big fractions** (S–M): klein, additiv, kein laufender Upstream-PR. Erst nach #8788 oder darauf
   aufsetzend, weil beide `resolve_vertical_frac_like` anfassen.
2. **Equation numbering, Teil 1** (M): Bugfixes #4630/#7221, sofort upstream anbieten. Danach das Design
   für `numbering-mode` im Issue #380 vorstellen und **Teil 2** (L) bauen. Hier hat der Fork am meisten
   eigenen Spielraum, weil upstream nichts baut und das Interesse groß ist (103 👍).
3. **More primitives, kleine Teile** (S je Stück): `argmin`/`argmax`/`sgn`/`span`, dann `math.group` und
   Multiscripts nach Abstimmung mit upstream.
4. **Font handling, nur Teilfixes** (S): #7243 dotless, bessere Warnung zu #6737.
5. **Syntactic quirks, nur Diagnosen und #8586** (S–M).
6. **Warten und rebasen:** Attachment-Präzedenz und Syntax (`upstream/math-syntax`), Text-Font in Math
   (#7855), `atop` (#8788), Abstände (#6358). Bis `math-syntax` in `main` ist, fasst der Fork
   `typst-syntax/src/parser.rs` und `lexer.rs` im Math-Teil nicht an.
