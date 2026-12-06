# Layout und Visualize: Entwürfe zu den offenen Roadmap-Punkten

Stand: 2026-12-04, gegen `upstream/main` @ `695ff9bbe` geprüft. Quelle der Punkte:
<https://typst.app/docs/roadmap/>, Abschnitte „Layout“ und „Visualize“. Alle Datei:Zeile-Angaben
beziehen sich auf `crates/` in diesem Checkout.

API-Namen, die mit *Vorschlag* markiert sind, gibt es weder upstream noch im Fork. Alles andere ist
im Code oder im Issue-Tracker verifiziert.

---

## Querschnitt: Wie Flow-Layout heute funktioniert

Vier der Punkte (Side-Floats, Seitenanpassung im Fluss, verkettete Regionen, Grundlinienraster)
scheitern an denselben drei Annahmen im Flow-Layout. Drop Caps hängt an einer vierten Stelle im
Absatz-Layout. Deshalb steht das Modell hier einmal vorne.

**Pipeline.**

1. Realisierung: Eine `page`-Set-Regel erzeugt einen schwachen Seitenumbruch
   (`typst-realize/src/lib.rs:635-642`, `:694`, `:705`). In Containern ist sie verboten:
   „page configuration is not allowed inside of containers“ (`lib.rs:655`).
2. `typst-layout/src/pages/collect.rs` zerlegt die Kinder an Seitenumbrüchen in *Runs*.
   `pages/run.rs:188-194` legt jeden Run mit `Regions::repeat(area, …)` aus. Alle Seiten eines
   Runs sind also gleich groß.
3. `flow/mod.rs:197` `layout_flow`: `configuration()` legt die Spaltenbreite **einmal** fest
   (`mod.rs:259`). Danach wandelt `collect()` (`mod.rs:212`) die Elemente in `Child`ren um
   (`flow/collect.rs:355`). Absätze werden dabei **sofort umbrochen**. `collect.rs:160-161`:
   „This already performs line layout since it is not dependent on the concrete regions.“
   Ergebnis sind fertige `Child::Line`-Frames mit fester Breite.
4. Pro Region: `compose()` (`flow/compose.rs:150`) → `Composer::page` (`:199`, Relayout-Schleife
   mit `Work`-Checkpoint) → `page_contents` (`:224`, baut Spalten-Subregionen) → `column` (`:341`,
   zweite Relayout-Schleife für spaltenweite Einfügungen) → `distribute()` (`flow/distribute.rs:53`).
   Der Distributor packt greedy. `fits()` (`distribute.rs:334`) prüft **nur die Höhe**.
5. `Regions` (`typst-library/src/layout/regions.rs:42-55`): `size` plus `backlog: &[Abs]`, also
   nur Höhen. Der Doc-Kommentar sagt es direkt: „The width is the same for all regions.“ Eine
   Region hat keine Position, nur eine Größe.
6. Einfügungen (`compose.rs:855` `Insertions`, `push_float` `:869`): Floats und Fußnoten belegen
   nur oben oder unten Platz und verringern die Höhe, nie die Breite.

**Die drei Invarianten, an denen die Punkte hängen:**

| | Invariante | Gebrochen von |
|---|---|---|
| I1 | Zeilen werden vor der Verteilung mit **einer** Breite umbrochen (`inline/mod.rs:178`: `linebreak(engine, &p, region.x - config.hanging_indent)`) | Drop Caps (lokal), Side-Floats, Breitenwechsel im Fluss |
| I2 | Alle Regionen eines Flows haben dieselbe Breite (`regions.rs:50`) | Seitenanpassung mit Randänderung, verkettete Regionen (voll) |
| I3 | Einfügungen verbrauchen nur vertikalen Platz | Side-Floats, Drop Caps im Flow |

**Gemeinsame Vorarbeit (zwei Refactors, aufeinander aufbauend):**

- **R1 „Absatzform“** (nur `typst-layout/src/inline`): `linebreak` (`inline/linebreak.rs:152`)
  bekommt statt `width: Abs` eine Breitenfunktion pro Zeilenindex,
  `Fn(usize) -> (Abs /*Einzug*/, Abs /*Breite*/)`. Das betrifft `linebreak_simple` (`:167`) und
  die Knuth-Plass-Varianten (`:227`, `:246`, `:384`) sowie `finalize.rs:22`, das heute nur
  `hanging_indent` kennt. Danach ist `hanging-indent` nur noch ein Spezialfall. R1 bricht I1
  **lokal**: Die Form ist vor der Verteilung bekannt. Das reicht für Drop Caps.
- **R2 „Lazy Absatz + breite Regionen“** (`flow/`, `regions.rs`): `Child::Line` wird ergänzt
  durch ein `Child::Par`, das die vorbereitete Inline-Struktur hält und ab einem Byte-Offset
  mit neuen Breiten neu umbrechen kann. `Regions.backlog` wird zu `&[Size]`. Der Distributor
  fragt Zeilen bei Bedarf mit der Breite an der aktuellen y-Position ab. Das bricht I1, I2 und
  I3 global. Side-Floats, Breitenwechsel im Fluss und verkettete Regionen mit verschiedenen
  Breiten brauchen R2. Upstream ist dieser Umbau XL. Der geschlossene PR
  [#7720](https://github.com/typst/typst/pull/7720) (+3335 Zeilen, davon +706 in
  `regions.rs` und +623 in `linebreak.rs`) zeigt die Größenordnung.

Balanced Columns brauchen keins von beidem. Sie leben innerhalb der Invarianten (siehe unten).

**Fork-Risiko allgemein:** `flow/` ist upstream sehr aktiv: 6 Commits seit August 2026, darunter
#8761 („Improve type safety in flow layout“), #8957, #8108 und #9100. Offene PRs wie
[#8602](https://github.com/typst/typst/pull/8602) und
[#8943](https://github.com/typst/typst/pull/8943) berühren dasselbe Gebiet. R2 im Fork heißt:
dauerhafte Rebase-Konflikte in `compose.rs` und `distribute.rs`.

---

## Balanced Columns

**Was:** Spalten gleich hoch füllen, statt die linke zuerst vollzumachen.
```typ
#columns(2, balanced: true)[#lorem(120)]
#set page(columns: 2)
#set columns(balanced: true)
```

**Upstream-Stand:** **Erledigt, aber noch nicht released.**
[#8207](https://github.com/typst/typst/pull/8207) „Implement column balancing“ wurde am
2026-07-17 gemergt (Tracking-Issue [#466](https://github.com/typst/typst/issues/466), 69 👍).
Commit `89495172a` ist in keinem Tag enthalten. Das neueste Tag ist `v0.15.1`, `v0.15.0` stammt vom
2026-06-15. Die Roadmap-Seite führt den Punkt deshalb noch als offen. Laut laurmaedje im PR:
„Thank you, awesome work“. Im PR benannte Restpunkte: keine Glue-Dehnung für exakt bündige
Unterkanten, `set page(columns: n)` mitten auf der Seite balanciert, bricht aber trotzdem um,
verschachtelte Spalten werden nicht balanciert, und breakable Blocks profitieren noch nicht. Für
den letzten Punkt gibt es das offene Issue [#8652](https://github.com/typst/typst/issues/8652)
„Column balancing improvement“.

**Ist-Zustand im Code:** `typst-library/src/layout/columns.rs:86` (`balanced`),
`flow/mod.rs:377` (`ColumnOptions.balanced`), `flow/compose.rs:323-329` (Relayout mit
`column_balancing_height`, sobald `work.done()`), `distribute.rs:334` (`fits` mit `target`),
`pages/run.rs:197` (Seitenspalten erben `ColumnsElem::balanced`).

**Plan:** Nichts bauen, per Rebase übernehmen. Optional ein Fork-Patch für „`set page(columns: n)`
mitten auf der Seite ohne Umbruch“. Das gehört aber zur Seitenanpassung im Fluss (unten). Der
Workaround ist ein `columns(n, balanced: true)`-Container.

**Aufwand:** S. Es bleibt nur das Testen nach dem Rebase.

**Fork-Risiko:** Keins, solange der Fork hier keinen eigenen Code hat.

**Offene Fragen**
- Wollen wir #8652 abwarten oder vorziehen? Empfehlung: abwarten.

---

## Side-Floats und andere „Kollisions“-Layouts

**Was:** Bilder und Kästen seitlich platzieren, und der Text fließt drumherum (`wrapfig`,
`\parshape`).
```typ
#place(right + top, float: true, wrap: true, clearance: 8pt)[ // wrap: Vorschlag
  #image("katze.jpg", width: 4cm)
]
#lorem(200)
```

**Upstream-Stand:** Tracking-Issue [#5181](https://github.com/typst/typst/issues/5181) „Wrap text
around image with an irregular paragraph shape“ (99 👍, offen). laurmaedje (2024-10-23):
„Wrapping text around shapes is definitely planned.“ Am 2026-01-23 schrieb er dazu, das Thema sei
„not suitable for contribution by a new contributor … could only be tackled by a team member“.
Vorher abgespalten von [#553](https://github.com/typst/typst/issues/553). Der Fremd-PR
[#7720](https://github.com/typst/typst/pull/7720) (`place(wrap: true)`, Knuth-Plass mit Breite pro
Zeile, `ParExclusions`, iterative Verfeinerung) wurde 2026-01 ohne inhaltliche Prüfung
geschlossen. Niemand arbeitet sichtbar daran.

**Ist-Zustand im Code:** Floats kennen nur oben und unten: `compose.rs:465` `float()` und
`Insertions::push_float` `:869`. `align_x` wird nur für die Platzierung genutzt
(`collect.rs:296`). Absätze sind schon umbrochen, bevor ein Float bekannt ist (`collect.rs:160`,
I1). `fits()` prüft nur die Höhe (`distribute.rs:334`).

**Plan:**
1. R1 (Absatzform, siehe Querschnitt).
2. R2: `Child::Par` plus Breitenprofil pro Region. Der Distributor führt eine Liste von
   Ausschlusszonen (Rechtecke in Regionskoordinaten). Für jede neue Zeile fragt er die freie
   Breite bei `used.y` ab.
3. `PlaceElem` (`typst-library/src/layout/place.rs`) bekommt `wrap: bool` (*Vorschlag*, Name
   von #7720 übernommen). `wrap` verlangt `float: true` und horizontales `left`/`right`.
4. Platzierung von `wrap`-Floats: Im Composer wird eine Ausschlusszone registriert und die
   Spalte über die vorhandene `RelayoutStop::Relayout(PlacementScope::Column)`-Mechanik
   (`compose.rs:374`) neu ausgelegt. Keine eigene Schleife.
5. Zirkularität: Zeilenhöhe ↔ Zonenhöhe. v1 nimmt an, dass die Zone ab der Zeile gilt, in der der
   Float verankert ist. Die Zeilenzahl wird aus den tatsächlichen Zeilenhöhen iteriert, maximal
   zwei Durchläufe (das konvergierte in #7720 in 1-2 Iterationen).
6. v1: nur Rechtecke, nur `scope: "column"`, keine Floats über Absatzgrenzen in Listen und
   Tabellen. Unregelmäßige Formen (Konturen aus Bildern) kommen später.

Betroffene Crates: `typst-layout` (inline, flow), `typst-library` (place, regions).

**Aufwand:** XL. R2 ist der Kern, dazu Knuth-Plass mit variabler Breite und die
Konvergenz-Logik.

**Fork-Risiko:** Hoch. Der Kern von `flow/` und `inline/linebreak.rs` ändert sich. Upstream will
es selbst bauen („team member“). Kommt es dort später mit anderer API, droht ein Bruch der
Leitlinie „Superset“.

**Offene Fragen**
- Lieber auf upstream warten? Empfehlung: erst R1 und Drop Caps machen, R2 nur, wenn der Fork
  bereit ist, `flow/` dauerhaft zu divergieren.
- Text auf beiden Seiten eines mittig platzierten Floats: nein in v1.
- Pakete wie `wrap-it` und `meander` (beide im Universe-Index) emulieren Umfließen. Wie gut,
  wurde nicht geprüft.

---

## Drop Caps

**Was:** Ein großer Initialbuchstabe über n Zeilen. Die ersten n Zeilen werden eingerückt.
```typ
#drop-cap(lines: 3)[E]s war einmal ein Absatz, der lang genug ist … // drop-cap: Vorschlag
```

**Upstream-Stand:** [#357](https://github.com/typst/typst/issues/357) „Drop Capitals“ (offen,
wiedereröffnet). laurmaedje (2023): „Placing thing with colliders that other things flow around
are unfortunately not yet implemented.“ MDLC01 (2026-04-19): Das Issue bleibt offen, bis es
eine Lösung gibt oder das Team es als „out of scope“ erklärt.
[#4046](https://github.com/typst/typst/issues/4046) wurde als Duplikat geschlossen. Es gibt keinen
PR. Das Paket `droplet` existiert im Universe.

**Ist-Zustand im Code:** `inline/mod.rs:178` umbricht mit einer Breite. `hanging_indent` ist die
einzige zeilenabhängige Form (`inline/collect.rs:183-184` fügt ein negatives `Item::Indent` ein,
`inline/finalize.rs:22` rückt ein). `first_line_indent` gilt nur für Zeile 1
(`collect.rs:178-179`). Mehr Absatzform gibt es nicht.

**Plan:**
1. R1 (Breitenfunktion in `linebreak`).
2. Neues Inline-Element `drop-cap` (*Vorschlag*) in `typst-library/src/text/` mit `lines: int`
   (Standard 3), `gap: Length` und `body`. Es ist nur als erstes Inline-Kind eines Absatzes
   erlaubt, sonst kommt eine Warnung und es wird normal gesetzt.
3. In `inline/collect.rs` am Absatzanfang erkennen. Das Initial wird separat ausgelegt
   (`layout_box`-artig, `inline/box.rs:16`) und so skaliert, dass seine Cap-Höhe von der
   Oberkante der Zeile 1 bis zur Grundlinie der Zeile n reicht. Dafür werden `text.top-edge` und
   die Metriken genutzt.
4. Absatzform: Zeilen `0..n` haben Breite `w - cap_width - gap`, Einzug `cap_width + gap`, danach
   gilt die volle Breite.
5. In `inline/finalize.rs` das Initial als Frame in die erste Zeile einhängen und um
   `(n-1)·Zeilenabstand` nach unten über die Folgezeilen hängen lassen, ohne die Zeilenhöhe
   von Zeile 1 zu vergrößern.
6. Absatz mit weniger als n Zeilen: Initial ragt heraus, Folgeabsatz kollidiert. v1: Warnung,
   kein Umfließen über Absatzgrenzen. Das wäre ein Fall für R2.
   **Erledigt:** R2 ist im Fork umgesetzt (0bd79411e): Der Flow hält den Inhalt unter einem Initial
   frei, die Warnung entfällt.

Betroffene Crates: `typst-layout/src/inline`, `typst-library/src/text`.

**Aufwand:** M. R1 ist der größere Teil. Das Element selbst ist klein.

**Fork-Risiko:** Mittel. `linebreak.rs` ist upstream aktiv (siehe #8941 Hyphenation-Hook, #7782
Protrusion). Die Signatur-Änderung an `linebreak` wird bei jedem Rebase anfassen. Upstream baut es
nicht.

**Offene Fragen**
- Element oder Absatz-Eigenschaft (`par(drop-cap: …)`)? Das Element ist show-rule-freundlicher.
- RTL und vertikale Schrift: v1 nur LTR/RTL horizontal.

---

## End Notes, vielleicht Randnotizen

**Was:** Endnoten sammeln sich und erscheinen gesammelt an einer frei wählbaren Stelle.
Randnotizen erscheinen auf Höhe ihres Ankers im Seitenrand.
```typ
Ein Satz.#endnote[Die Erklärung.]             // Vorschlag
#endnotes()                                   // Vorschlag: Liste hier ausgeben
Ein Satz.#margin-note[Am Rand.]               // Vorschlag
```

**Upstream-Stand:**
- Endnoten: Sammel-Issue [#1337](https://github.com/typst/typst/issues/1337) „More Note
  Functions“ (offen, 27 👍). [#7678](https://github.com/typst/typst/issues/7678) wurde als
  Duplikat geschlossen. laurmaedje (2023): „cross-references integrate badly with non-built-in
  elements, but that will definitely change“. Im Code steht beim HTML-Fußnotencontainer
  (`typst-library/src/model/footnote.rs:347-349`): „In the future, we can expose this to allow
  customizing where the footnotes appear. It could also be exposed for paged export.“ Es gibt
  einen Forum-Workaround (verlinkt in #7678).
- Randnotizen: [#3027](https://github.com/typst/typst/issues/3027) wurde als Duplikat von #1337
  geschlossen. Zwei Fremd-PRs wurden geschlossen: [#8460](https://github.com/typst/typst/pull/8460)
  „Add side footnote placement“ (`page.side-width`, `footnote.placement: "side"`, `block.wide`)
  und [#8746](https://github.com/typst/typst/pull/8746) (baut darauf auf, mit Überlauf auf die
  Folgeseite). laurmaedje (2026-08-26): „I am neither confident that this feature should be in
  the core system at all nor that this API design is what's best for Typst“. Am 2026-08-27
  ergänzte er: „a ‚currently not sure‘ and not a ‚surely don't want this‘“. Pakete: `marginalia`,
  `marge`, `drafting`.

**Ist-Zustand im Code:** Fußnoten sind tief im Flow verankert: `compose.rs:557` `footnotes()`,
`:627` `footnote()` und Migrationslogik. Das Fußnotenelement steht in `model/footnote.rs:63`
(`Locatable, Tagged, Count`). Fußnoten-Positionen werden per `find_in_frame` (`compose.rs:1169`)
aus Frames gelesen. Die Seitenränder liegen außerhalb des Flows: `pages/run.rs:188`
`area = size - margin`. Header und Footer werden pro Seite in `run.rs:226-246` ausgelegt.

**Plan:**
- *Endnoten (ohne Layout-Engine):* Neue Datei `typst-library/src/model/endnote.rs` mit
  `EndnoteElem` (*Vorschlag*). Das Muster ist `FootnoteElem`: `numbering`, `Count`, `Locatable`,
  Marker als hochgestellter Link. Dazu `EndnotesElem` (*Vorschlag*), das per Introspektion alle
  `endnote`-Elemente sammelt und als Liste ausgibt. Mit `target`-Selektor lassen sich Endnoten pro
  Kapitel ausgeben, analog zu mehreren Literaturverzeichnissen
  ([#8307](https://github.com/typst/typst/pull/8307), gemergt). Einträge werden über eine
  `endnote.entry`-Show-Regel gestaltet. HTML-Export: auf denselben DOM wie Fußnoten
  ([#6986](https://github.com/typst/typst/pull/6986)) abbilden.
- *Randnotizen v1 (ohne Flow-Änderung):* Inline-Element `margin-note` (*Vorschlag*) mit
  `side: auto | left | right | inside | outside` und `dy`. Im Flow ist es nur ein unsichtbarer
  Marker. In `pages/run.rs` werden nach `layout_flow` pro Seite die Marker samt y-Position
  gesucht. Dafür wird `find_in_frame` aus `compose.rs:1169` in ein gemeinsames Modul gezogen. Die
  Notizen werden mit Randbreite `margin.left/right` (`run.rs:121-123`) ausgelegt und von oben
  nach unten kollisionsfrei gestapelt (nach unten schieben). `pages/finalize.rs:12` platziert sie.
  Keine Fortsetzung auf der Folgeseite in v1. Das war der aufwendige Teil von #8746.

**Aufwand:** Endnoten S-M (neue Datei, Introspektion, Doku, Tests). Randnotizen v1 M, mit
Seitenüberlauf L.

**Fork-Risiko:** Endnoten niedrig, weil eigene Datei. Randnotizen mittel: `pages/run.rs` ist klein
und wenig umkämpft (die letzte größere Änderung war die Balancing-Anbindung). Upstream baut beides
nicht. Wenn upstream später `FootnoteContainer` für Paged öffnet, können Endnoten darauf umziehen.

**Offene Fragen**
- `endnote` als eigenes Element oder `footnote(placement: "end")`? Ein eigenes Element ist
  konfliktärmer.
- Randnotizen, die nicht in den Rand passen: abschneiden, warnen oder überlaufen lassen?
  v1: warnen.

---

## Seitenanpassung aus dem Fluss heraus

**Was:** Seiteneigenschaften ändern, ohne den Textfluss zu unterbrechen. Typische Fälle:
„diese Seite ohne Kopfzeile, mit größerem oberen Rand“ (`\thispagestyle`), „ab der nächsten Seite
andere Ränder“ oder „mitten auf der Seite einspaltig weiter“.
```typ
= Kapitel 3
#page.this(header: none, margin: (top: 6cm))   // Vorschlag
#page.next(margin: (inside: 3cm))              // Vorschlag
```

**Upstream-Stand:** Kein Sammel-Issue. Relevant sind:
- [#1613](https://github.com/typst/typst/issues/1613) „Changing the page layout for single pages“
  (19 👍)
- [#1483](https://github.com/typst/typst/issues/1483) „Support for dynamic page margins“. Dort
  schreibt laurmaedje: „you can change any page setting at any point, but it will force a
  pagebreak … I plan to support that too at some point, but it's difficult to implement“. Für
  Breitenwechsel nennt er „a fundamental limitation in paragraph layout“.
- [#1278](https://github.com/typst/typst/issues/1278) (Pagebreaks in Containern)
- [#934](https://github.com/typst/typst/issues/934) (Spaltenzahl ohne Umbruch, auf #466
  umgelenkt)

Niemand arbeitet daran.

**Ist-Zustand im Code:** `set page` erzeugt immer einen schwachen Umbruch und „befreit“ die Styles
nach außen (`typst-realize/src/lib.rs:635-644`, `:690-705`). Jeder Run wird mit einer einzigen
Seitengröße ausgelegt (`pages/run.rs:188-194`, `Regions::repeat`). Kopf- und Fußzeilen werden zwar
pro Frame ausgelegt (`run.rs:226-246`), aber alle mit denselben Styles.

**Plan:** zwei Stufen.
1. *Stufe A, nur Höhen und Marginalien (ohne R2):* Neues Element (*Vorschlag* `page.this`,
   `page.next`) als Flow-Kind, **kein** Style. Es löst also in `lib.rs:635` keinen Umbruch aus.
   Zulässig sind nur Felder, die die Breite des Textbereichs nicht ändern: `header`, `footer`,
   `numbering`, `fill`, `background`, `foreground`, `margin.top`/`margin.bottom` (beeinflusst nur
   die Höhe).
   - In `run.rs` wird per Introspektion aus der vorigen Iteration die Seite des Markers bestimmt.
     `Regions` wird dann mit passendem `backlog` aus Höhen statt `Regions::repeat` gebaut. Das geht
     mit dem heutigen Modell, weil der Backlog ohnehin nur Höhen enthält. Konvergenz läuft wie bei
     Zählern über die normale Introspektions-Iteration.
   - Die Kopf- und Fußzeilenschleife (`run.rs:226`) wendet pro Seite die Overrides an.
2. *Stufe B, Breiten (Ränder links und rechts, Spaltenzahl):* Braucht R2, weil schon umbrochene
   Zeilen auf der Folgeseite eine andere Breite hätten. Mit R2 werden `Regions.backlog: &[Size]`
   und Restabsätze bei Breitenwechsel neu umbrochen.

Betroffene Crates: `typst-library` (page), `typst-realize` (nur Abgrenzung), `typst-layout/pages`,
für Stufe B zusätzlich `flow`.

**Aufwand:** Stufe A M. Stufe B XL, weil R2 dazukommt.

**Fork-Risiko:** Stufe A niedrig bis mittel (`pages/run.rs`). Stufe B hoch wie R2. Upstream baut
es nicht, laurmaedje bezeichnet es aber als geplant.

**Offene Fragen**
- API: eigenes Element oder neues Feld an `set page` (etwa `break: false`)? Das Feld wäre
  verwirrend, weil heute jede `page`-Set-Regel umbricht. Empfehlung: eigenes Element.
- Was passiert in Containern? Wie heute: Fehler.

---

## Verkettete Layout-Regionen

**Was:** Ein Text fließt durch mehrere frei platzierte Kästen, auch über Seiten hinweg
(InDesign-„Textverkettung“, Zeitungslayout).
```typ
#chain("story", body: [#lorem(400)])              // Vorschlag
#place(top + left, chain.slot("story", width: 6cm, height: 9cm))   // Vorschlag
#place(bottom + right, chain.slot("story", width: 6cm, height: 5cm))
```

**Upstream-Stand:** Ein eigenes Issue wurde nicht gefunden. Gesucht wurde nach „chained regions“,
„linked text frames“, „text flow between boxes“ und „flow into frames“. Verwandt sind
[#6060](https://github.com/typst/typst/issues/6060) („Ability to break a block manually“) und der
Wunsch nach unterschiedlichen Spaltenbreiten (PR [#8587](https://github.com/typst/typst/pull/8587)
„custom column widths“, geschlossen). Niemand arbeitet daran.

**Ist-Zustand im Code:** Ein Flow kann heute schon in eine Folge von Regionen mit **verschiedenen
Höhen, aber gleicher Breite** ausgelegt werden: `Regions.backlog` (`regions.rs:50-54`),
`layout_fragment` (`flow/mod.rs:57`). Regionen haben keine Position. Die Platzierung macht immer
der Elterncontainer.

**Plan:**
1. *v1, gleiche Breite (ohne R2):* Neues Modul `typst-library/src/layout/chain.rs` mit
   `ChainElem` (Inhalt, Name) und `ChainSlotElem` (Name, `width`, `height`). Beides ist
   *Vorschlag*. Ein Slot fragt per Introspektion alle Slots seiner Kette in Dokumentreihenfolge
   ab, baut `Regions { size: (w, h₀), backlog: [h₁, …] }` und ruft `layout_fragment` auf dem
   Ketteninhalt auf (`FlowMode::Block`, also keine Fußnoten). Dann gibt er Frame *i* zurück.
   `layout_fragment` ist per comemo memoisiert, alle Slots teilen also ein Ergebnis. Jedes Element
   landet in genau einem Slot. Introspektion und Locations bleiben eindeutig, weil jeder Frame
   genau einmal platziert wird. Verschiedene Breiten ergeben einen Fehler mit Hinweis.
2. *v2, beliebige Breiten:* Nach R2 ist `backlog: &[Size]` trivial. Spalten werden dann zum
   Spezialfall einer Kette.

Betroffene Crates: v1 `typst-library` (neues Element), `typst-layout` (neues kleines Modul). v2
`flow`.

**Aufwand:** v1 M (Introspektions-Konvergenz, Fehlermeldungen, Tests). v2 kommt mit R2 dazu, die
Kette selbst ist dann S.

**Fork-Risiko:** v1 niedrig, weil nur neue Dateien und keine Eingriffe in `flow/`. Upstream baut es
nicht.

**Offene Fragen**
- Überlauf (Inhalt passt nicht in alle Slots): Warnung plus abgeschnitten, oder automatisch
  ein letzter Slot?
- Name: `chain` kollidiert mit nichts im Standardscope. Die Suche nach `"chain"` in
  `typst-library` wurde nicht systematisch geprüft und sollte vor der Implementierung laufen.

---

## Bessere Unterstützung für Canvas-artige Layouts

**Was:** Freie Positionierung wie auf einer Zeichenfläche: Ebenen übereinanderlegen, die trotzdem
den Container vergrößern, absolut zur Seite platzieren, Z-Reihenfolge steuern.
```typ
#overlay(                        // Vorschlag (Name von laurmaedje in #682)
  image("karte.png"),
  place(top + left, dx: 2cm, dy: 3cm)[Hier],
)
#place(scope: "page", top + left, dx: 2cm, dy: 4.5cm)[Anschrift]  // "page": Vorschlag
```

**Upstream-Stand:**
- [#682](https://github.com/typst/typst/issues/682) „Z-stack container“ (offen, 17 👍).
  laurmaedje: „What do you think about `overlay` instead?“, „probably pretty simple“. Allgemein zu
  GUI-artigen Werkzeugen: „on our radar, but probably quite far down the road“.
- [#5233](https://github.com/typst/typst/issues/5233) „‚Real‘ absolute option for `place`“.
  laurmaedje: „it's conceivable that we could add `scope: "page"`“. 2025 sah er offene Fragen:
  Container, `float: false`. Für den Brief-Fall schlug er eher Positionen relativ zu Containern
  per Introspektion vor.
- [#2603](https://github.com/typst/typst/issues/2603) „z-order argument in `place`“ (offen).

Kein PR in Arbeit. Das Paket `cetz` deckt Zeichnungen ab.

**Ist-Zustand im Code:** `PlacementScope` hat nur `Column` und `Parent`
(`typst-library/src/layout/place.rs:184-190`). Nicht-floatende Parent-Platzierung ist verboten
(`flow/collect.rs:316-321`). Die Z-Reihenfolge ergibt sich aus der Push-Reihenfolge der
Frame-Items. `stack` (`typst-library/src/layout/stack.rs:26`, Layout in
`typst-layout/src/stack.rs:14`) ist die Vorlage für einen Container, der Kinder in einer Region
auslegt.

**Plan:**
1. `overlay` (*Vorschlag*): neues Element neben `stack`. Alle Kinder werden in dieselbe Region
   ausgelegt. Größe ist das Maximum, Ausrichtung pro Kind über `align`. Die Reihenfolge der Kinder
   ist die Z-Reihenfolge. Damit ist auch #2603 im Container-Fall erledigt.
2. `place(scope: "page")` (*Vorschlag*) nur mit `float: false` und nur im Root-Flow (`FlowMode::Root`,
   `flow/mod.rs:177`). In Containern kommt ein Fehler, wie laurmaedje es skizziert. Umsetzung als
   Seiten-Einfügung, die keinen Platz verbraucht. Sie wird nach `layout_flow` in `pages/run.rs`
   relativ zur Seite (inklusive Rand) gesetzt. Die Position wird aus dem Marker im Frame gelesen,
   wie bei Randnotizen. Gleiche Infrastruktur, deshalb zusammen bauen.
3. Z-Reihenfolge für `place` außerhalb von `overlay`: zurückstellen. Ein globales `z` widerspricht
   dem Frame-Modell, bei dem jedes Frame seine Items besitzt.

**Aufwand:** M. `overlay` ist S, `scope: "page"` M, weil es die Randnotiz-Infrastruktur teilt.

**Fork-Risiko:** Niedrig. Es entstehen neue Elemente und ein neuer Enum-Wert in `place.rs`, der bei
upstream-Änderungen an `place` konfliktet. Upstream baut es nicht.

**Offene Fragen**
- Soll `overlay` breakable sein? Nein in v1.
- Wird `scope: "page"` später upstream unter anderem Namen kommen? Dann migrieren.

---

## Rasterbasierter Satz (Grundlinienraster)

**Was:** Alle Textgrundlinien liegen auf einem festen Raster. Das gibt Registerhaltigkeit über
Spalten und Vorder- und Rückseite.
```typ
#set page(baseline-grid: 14pt)   // Vorschlag
#set par(leading: 14pt - 1em)
```

**Upstream-Stand:** [#1306](https://github.com/typst/typst/issues/1306) „Grid typesetting
support“ (offen, 38 👍). laurmaedje (2023): „I want to support this, but don't have concrete
plans yet.“ Verwandt: [#5225](https://github.com/typst/typst/issues/5225) (Baseline in
Grid/Tabelle), [#4224](https://github.com/typst/typst/issues/4224) (`line-height` statt
`leading`), [#3442](https://github.com/typst/typst/issues/3442) (Glue-Dehnung). Grundlage ist
[#8150](https://github.com/typst/typst/pull/8150) (gemergt 2026-05-04): Boxen und Blöcke reichen
jetzt die Grundlinie ihres Inhalts nach außen. Kein PR in Arbeit.

**Ist-Zustand im Code:** Der Distributor stapelt Frames ohne Rücksicht auf absolute Positionen:
`Distributor::frame` (`distribute.rs:472-531`, `use_height` bei `:526`). Zeilen tragen eine
Grundlinie im Frame. Verschachtelte Blöcke werden ausgelegt, ohne ihre absolute y-Position zu
kennen. Das ist das grundsätzliche Hindernis.

**Plan:**
1. Raster nur im Root-Flow (`FlowMode::Root`). Die Rasterphase pro Region wird vom Composer an
   `distribute()` übergeben: Offset der Region relativ zur Seitenoberkante, inklusive Höhe der
   oberen Einfügungen. Dafür bekommt `distribute` (`distribute.rs:53`) einen weiteren Parameter
   neben `balancing_target`.
2. In `Distributor::line` (`:344`) und `frame` wird die Grundlinie des Frames auf das nächste
   Rastervielfache gerundet. Die Differenz wird als harter Abstand eingefügt.
3. Blöcke (`single`, `multi`): Die erste Grundlinie wird über #8150 gesnappt und die Blockhöhe auf
   ein Rastervielfaches aufgerundet. Innen bleibt alles frei, kein rekursives Raster in v1.
4. Überschriften mit anderer Größe: Sie belegen ganze Rasterzeilen, also aufrunden.
5. Floats und Fußnoten: Fußnoten bekommen ein eigenes Raster ab der Unterkante (später). Floats
   werden nur in der Höhe aufgerundet.
6. Mit Balanced Columns: Das Balancing-Ziel wird auf das Raster gerundet.

**Aufwand:** L. Der Code ist überschaubar, aber Interaktionen mit Sticky, Widow/Orphan, Floats und
Balancing machen viele Tests nötig.

**Fork-Risiko:** Hoch, weil `distribute.rs` der umkämpfteste Teil ist. Upstream baut es nicht.

**Offene Fragen**
- Raster an `page` oder an `par`/`columns`? Es ist ein Seitenkonzept, deshalb `page` (*Vorschlag*).
- Inline-Math mit Überhöhe: Wird die Zeile verschoben (bricht das Raster) oder darf sie
  überlappen?

---

## Vielleicht: Einheitliche Layout-Primitive für normalen Inhalt und Math

**Was:** `stack`, `grid`, `align`, `box` und Co. verhalten sich in Formeln wie Math-Bausteine.
Sie nehmen an Ausrichtungspunkten, Dehnung, Grundlinie und Italic-Korrektur teil, statt als
undurchsichtige Frames eingebettet zu werden.

**Upstream-Stand:** Kein Tracking-Issue gefunden. laurmaedje 2023 in #682: „The interaction of
math and normal layouts is totally broken right now, but I plan to improve it.“ Seitdem gab es
Schritte: die Math-IR (`typst-library/src/math/ir/item.rs:383` `MathKind`, Commits wie
`7fac5aa53`, 2026-05) und die Baselines aus #8150. Offen ist PR
[#7931](https://github.com/typst/typst/pull/7931) „Allow equation and tight lists/enums to be part
of paragraphs“ (Grenze Flow/Inline/Math). Die Roadmap sagt selbst „Maybe“.

**Ist-Zustand im Code:** Nicht-Math-Inhalt in Formeln läuft über `layout_external`
(`typst-layout/src/math/mod.rs:586`) und wird per `crate::layout_frame` zu einem
`FrameFragment`. Boxen laufen über `layout_box` (`:568`). `MathFragment` kennt nur `Glyph`,
`Frame`, `Space` und `Tag` (`math/fragment/mod.rs:23`). Ein eingebettetes `grid` ist für Math ein
Rechteck mit Grundlinie.

**Plan (nur Skizze, Empfehlung: nicht im Fork):**
1. Gemeinsames Fragment-Protokoll: Layout-Funktionen liefern optional Ausrichtungspunkte und
   Dehnbarkeit mit.
2. `MathKind` um generische Container-Varianten erweitern, statt `External`.
3. Math-`table` (`math/table.rs`) und `grid` vereinheitlichen.

**Aufwand:** XL. Upstream hat dafür keine Richtung festgelegt.

**Fork-Risiko:** Sehr hoch. Die Math-IR wird upstream gerade umgebaut (mehrere Commits 2026).
Ein Fork-Umbau wäre bei jedem Rebase kaputt.

**Offene Fragen**
- Gibt es konkrete Fälle, die Nutzer heute blockieren? Wenn ja, einzeln lösen (etwa Baseline,
  #8150) statt zu vereinheitlichen.

---

## Pfeile

**Was:** Pfeilspitzen an Linien und Kurven ohne Handrechnung.
```typ
#line(end: (4cm, 0pt), marks: (end: "stealth"))           // marks: Vorschlag
#curve(curve.move((0pt, 0pt)), curve.cubic(none, (2cm, 1cm), (4cm, 0pt)),
       marks: (start: "bar", end: "arrow"))
```

**Upstream-Stand:** [#1532](https://github.com/typst/typst/issues/1532) „Add arrow caps for stroke“
(offen, 5 👍, keine Maintainer-Antwort). Kein PR. Die Pakete `cetz` und `fletcher` liefern Marks.

**Ist-Zustand im Code:** `LineCap` kennt nur `Butt`, `Round`, `Square`
(`typst-library/src/visualize/stroke.rs:508-515`). Exporter setzen Caps nativ um (Treffer für
`LineCap::` in `typst-pdf/src/util.rs`, `typst-svg/src/shape.rs`, `typst-render/src/shape.rs`).
Linien werden in `typst-layout/src/shapes.rs:21` (`layout_line`) und Kurven in `:57`
(`layout_curve`) zu `Geometry` (`visualize/shape.rs:366`) verarbeitet. Kurvensegmente stehen in
`CurveItem` (`visualize/curve.rs:388`: `Move`, `Line`, `Cubic`, `Close`).

**Plan:**
1. **Nicht** als `LineCap`. PDF, SVG und tiny-skia haben keine Pfeil-Caps, jeder Exporter müsste
   Geometrie erfinden. Stattdessen entsteht die Geometrie im Layout, und die Exporter bleiben
   unverändert.
2. Feld `marks` (*Vorschlag*) an `line` und `curve`. Wert: Dict `(start:, end:)` mit
   String-Presets (`"arrow"`, `"stealth"`, `"bar"`, `"circle"`) oder später einem eigenen Typ
   `mark` mit `length`, `width`, `fill`.
3. In `layout_line` und `layout_curve`: Tangente am Endpunkt bestimmen (bei `Cubic` aus dem
   letzten Kontrollpunkt, bei entarteten Kontrollpunkten vom vorletzten Punkt). Den Pfad um den
   Mark-Inset kürzen, damit die Linie nicht durch die Spitze sticht. Die Spitze wird als
   zusätzliches `Shape` (gefüllte `Curve`) mit der Farbe des Strichs gepusht. Die Größe skaliert
   mit `stroke.thickness`.
4. Frame-Größe: Spitzen ragen über die Bounding-Box hinaus, also die `size` in `layout_line`
   (`shapes.rs:43`) erweitern.
5. `polygon` (immer geschlossen) bekommt keine Marks.

Betroffene Crates: `typst-library/src/visualize` (Felder, Typ), `typst-layout/src/shapes.rs`.

**Aufwand:** M. Die Geometrie ist einfach. Doku, Presets und Tests mit Gradienten und Strichelung
machen den Rest aus.

**Fork-Risiko:** Niedrig. Upstream baut es nicht, `shapes.rs` ändert sich selten. Wenn upstream
später Marks einführt, droht eine API-Kollision mit `marks`. Dann migrieren.

**Offene Fragen**
- Entschieden: Marks bleiben ein Dict an `line` und `curve`, ein eigener Typ entfällt.
- Name `marks` (wie fletcher) oder `tip`/`toe`? Ein globales `arrow`-Element vermeiden, weil
  `arrow` in Math ein Symbol bzw. Akzent ist (`typst-library/src/math/accent.rs:29`).
- Sollen Marks dem Dash-Muster folgen? Nein, Spitzen werden immer voll gezeichnet.

---

## Farbmanagement

**Was:** ICC-basiertes Farbmanagement: ein Ausgabeprofil für den Druck (Output Intent), RGB→CMYK
über ein echtes Profil statt naiv, Softproof in der Vorschau, später PDF/X.
```typ
#set pdf(output-profile: read("ISOcoated_v2_300.icc", encoding: none))  // Vorschlag
#rect(fill: rgb("#c0392b"))   // wird beim Export über das Profil nach CMYK gewandelt
```

**Upstream-Stand:**
- [#3143](https://github.com/typst/typst/issues/3143) „Profile-based Color Management for Preview
  and PDF export“ (offen, 10 👍). LaurenzV: das Profil lieber im Dokument festlegen statt per CLI,
  „reproducible across different platforms“. reknih (2024) hat sich um qcms bemüht. Inzwischen
  nutzt Typst `moxcms` (`Cargo.toml:85`).
- [#6012](https://github.com/typst/typst/issues/6012) „Support for PDF/X“ (offen). LaurenzV: „quite
  a bit of work … The CMYK stuff might be a bit hard to get correct.“
- Erledigt und in 0.15.0 enthalten: Spot Colors ([#7629](https://github.com/typst/typst/pull/7629))
  und Bleed ([#6357](https://github.com/typst/typst/pull/6357)).

Niemand arbeitet sichtbar an Output Intents.

**Ist-Zustand im Code:**
- CMYK→RGB läuft über ein Mini-Profil: `typst-library/src/visualize/color.rs:30-37`
  (`CMYK_TO_XYZ`, moxcms). RGB→CMYK ist naiv, `color.rs:2577`: „This still uses naive
  conversion, because the profile doesn't support converting _to_ CMYK.“
- PDF: `typst-pdf/src/convert.rs:59-64` setzt `no_device_cs: true` und `cmyk_profile: None`. In
  krilla führt das für CMYK zu `DeviceCMYK` und unter PDF/A zum Validierungsfehler
  `MissingCMYKProfile` (krilla `graphics/color.rs:159-163`).
- krilla schreibt Output Intents nur für PDF/A und nur mit sRGB (krilla
  `serialize.rs:776-800`). Der Code-Kommentar dort: „when support for CMYK or custom RBG output
  intents is added, revisit …“.
- krillas `Validator` kennt nur `A` und `Ua` (`configure/validate.rs:446-451`), kein PDF/X.
- Raster-Bilder reichen ihr eigenes ICC durch (`typst-pdf/src/image.rs:164-205`).
- `PdfFormat` steht in `typst-pdf/src/format.rs:102`.

**Plan:**
1. *Phase 1, CMYK-Profil:* Feld `output-profile` (*Vorschlag*, `bytes`) an `PdfFormat`. Es wird
   als `SerializeSettings.cmyk_profile` durchgereicht. Damit wird CMYK zu ICCBased statt
   `DeviceCMYK`, und PDF/A mit CMYK validiert. Das geht ohne krilla-Änderung.
2. *Phase 2, Output Intent:* krilla-Patch, damit ein Output Intent mit CMYK-Profil auch ohne PDF/A
   geschrieben wird. Upstream-PR an krilla bevorzugen, Fork von krilla nur im Notfall.
3. *Phase 3, RGB→CMYK über Profil:* `Cmyk::from_rgba` (`color.rs:2579`) nutzt das Ausgabeprofil.
   moxcms unterstützt CMYK als Ziel bei LUT-Profilen (moxcms `lut_transforms.rs:552`). Es ist noch
   zu verifizieren, ob das mit typischen Druckprofilen (B2A-Tags) klappt. Wichtig: Die Wandlung
   gehört in den Export, nicht in `Color::to_space`, sonst ändern sich die Ergebnisse von
   `color.cmyk()` im Skript. Das bricht die Leitlinie „Superset“ nicht, weil es nur mit gesetztem
   Profil greift.
4. *Phase 4, Softproof:* `typst-render` und `typst-svg` simulieren das Ausgabeprofil
   (RGB→CMYK→RGB). Das kommt hinter ein CLI-Flag, weil die Vorschau sonst vom Druckziel abhängt.
5. *Phase 5, PDF/X:* braucht einen neuen krilla-Validator (Transparenz, Output Intent Pflicht,
   TrimBox und BleedBox; Bleed ist schon da). Eigenes Projekt.

Betroffene Crates: `typst-pdf`, `typst-library/src/visualize/color.rs`, `typst-render`, `typst-svg`
und krilla (extern, Git-Dependency `Cargo.toml:78`).

**Aufwand:** L. Phase 1 ist S, Phase 2-3 M, Phase 4 M. PDF/X als Phase 5 ist XL und gehört eher
zum Export-Bereich.

**Fork-Risiko:** Phase 1 niedrig (`format.rs`, `convert.rs`). Phase 2 und 5 erfordern eine
krilla-Divergenz. Das ist das größte Risiko, weil krilla per festem `rev` eingebunden ist und
upstream es häufig bumpt. Upstream baut es nicht aktiv.

**Offene Fragen**
- Profile als `bytes` im Dokument (reproduzierbar, LaurenzV) oder über CLI? Empfehlung: im
  Dokument, die CLI darf überschreiben.
- Rendering Intent (perceptual oder relative colorimetric): festes Default oder konfigurierbar?
- Gradienten und Tilings in CMYK: Interpolation im Profilraum oder in Oklab wie heute?

---

## Empfohlene Reihenfolge in diesem Bereich

1. **Balanced Columns:** nur per Rebase übernehmen (S).
2. **Pfeile** (M): isoliert, wenig Konfliktfläche, sichtbarer Nutzen.
3. **Endnoten** (S-M): neue Datei, keine Engine-Änderung.
4. **Farbmanagement Phase 1** (S): `cmyk_profile` durchreichen, kein krilla-Fork.
5. **Canvas: `overlay`** (S), danach **`place(scope: "page")` plus Randnotizen v1** (M, gleiche
   Infrastruktur in `pages/run.rs`).
6. **Verkettete Regionen v1** mit gleicher Breite (M): neue Module, kein `flow/`-Eingriff.
7. **Seitenanpassung Stufe A** (M): nur Höhen und Marginalien.
8. **R1 Absatzform plus Drop Caps** (M): erster Eingriff in `inline/linebreak.rs`.
9. **Grundlinienraster** (L): erster tiefer Eingriff in `distribute.rs`.
10. **Farbmanagement Phase 2-4** (M-L): wenn krilla mitspielt.
11. **R2** und danach **Side-Floats**, **Seitenanpassung Stufe B** und **verkettete Regionen v2**
    (XL): nur, wenn der Fork bereit ist, `flow/` dauerhaft zu divergieren. Vorher prüfen, ob
    upstream es angefangen hat (laurmaedje: „team member“).
12. **Einheitliche Math-Primitive:** nicht im Fork.
