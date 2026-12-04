# Roadmap-Entwürfe: Model, Text, Introspection

Entwürfe für die offenen Punkte der offiziellen Roadmap (https://typst.app/docs/roadmap/) in den
Bereichen **Model**, **Text** und **Introspection**. Stand: 2026-12-04, Fork-Basis `162ec560e`
(Merge von `typst:main` vom 2026-12-03). Alle Datei:Zeile-Angaben beziehen sich auf diesen Stand,
Pfade relativ zu `crates/`.

Maintainer-Aussagen sind sinngemäß wiedergegeben, mit Link auf den Kommentar. Neue APIs in den
Plänen sind **Vorschläge** und als solche markiert. Alles andere (Typen, Funktionen, Felder) ist im
Code geprüft.

Leitlinie 1 aus `ROADMAP.md` gilt durchgehend: Was upstream kompiliert, kompiliert hier gleich.
Deshalb ist jede neue Synthese oder Heuristik, die bestehende Ausgaben ändern würde, opt-in.

---

## Fix issues with numbering patterns

**Was:** Numbering-Patterns bekommen eine geklammerte Syntax. Damit lassen sich Zählzeichen
escapen, alle Zahlensysteme per Name ansprechen (auch solche ohne Kurzzeichen) und pro Ebene
eigene Trenner setzen.

```typ
#numbering("Teil {1}", 3)            // "Teil 3", das "T" ist kein Zählzeichen mehr
#numbering("{chinese.trad}", 1234)   // traditionelles Chinesisch, heute nicht erreichbar
#set enum(numbering: "{1}.{a})")     // Ebene 1: "1.", Ebene 2: "a)"  (#905)
```

**Upstream-Stand:**
- typst/typst#1177 (offen): Sonderzeichen in Patterns. laurmaedje hält Backslash-Escapes für
  unschön, weil neue Zählarten sonst immer breaking wären
  ([Kommentar](https://github.com/typst/typst/issues/1177#issuecomment-1554535741)). Am
  2024-11-01 stimmt er dem Vorschlag zu: `{}` für Escape und lange Namen, also `"1"`, `"{1}"` und
  `"{arabic}"` gleichwertig. Sobald `{}` vorkommt, werden freistehende Kurzzeichen nicht mehr
  interpretiert ([Kommentar](https://github.com/typst/typst/issues/1177#issuecomment-2451572160)).
- typst/typst#905 (offen): Trenner pro Ebene (`"1.a)"` soll `1.` und `a)` ergeben).
- typst/typst#6484 (offen): `"一"`/`"壹"` ignorieren `region: "tw"`. MDLC01: Patterns liefern
  Strings und können nicht kontextabhängig sein. Lösung sei ein eigenes Pattern für traditionelles
  Chinesisch ([Kommentar](https://github.com/typst/typst/issues/6484#issuecomment-3001629143)).
- PRs: #5622 (samuelireson, geschlossen 2025-03), laurmaedje wollte es in kleinere PRs
  zerlegt sehen. #5641 (LuxxxLucy, geschlossen 2025-06) zugunsten von #5622. #6122
  „Numbering implementation refactor“ **gemerged**. #6379 „Disambiguate numbering pattern names“
  geschlossen 2025-10, weil sich nichts bewegte. Die Zahlensysteme sind inzwischen nach
  `typst/codex` umgezogen (typst/codex#116).
- **Niemand arbeitet gerade daran.** Die Syntax-Änderung ist aber Konsens.

**Ist-Zustand im Code:**
- `typst-library/src/model/numbering.rs:160` `NumberingPattern { pieces: EcoVec<(EcoString, NamedNumeralSystem)>, suffix, trimmed }`.
- `numbering.rs:294-320` `FromStr`: jedes Zeichen, für das `NamedNumeralSystem::from_shorthand`
  greift, wird Zählzeichen. Es gibt kein Escape.
- `numbering.rs:322-338` `cast!`: Repr über `system.shorthand().expect(...)`. Systeme ohne
  Kurzzeichen lassen sich also gar nicht konstruieren.
- Codex (`rev = "2e43ab9"`, `Cargo.toml:49`) hat bereits `NamedNumeralSystem::from_name`, und
  `LowerTraditionalChinese = "chinese.trad"` / `UpperTraditionalChinese = "Chinese.trad"` haben
  **kein** Kurzzeichen. Damit ist #6484 heute nicht lösbar, mit Namenssyntax aber sofort.
- `numbering.rs:225` `apply_kth`: hängt immer den globalen `suffix` an. Das ist die Ursache von
  #905. Aufgerufen aus `typst-layout/src/lists.rs:126` (Enum ohne `full`).

**Plan:**
1. `FromStr` in zwei Modi aufteilen. Enthält das Pattern ein gültiges `{name}` (Name über
   `from_name` oder `from_shorthand`), läuft der *Klammer-Modus*: nur `{…}` zählt, `{{`/`}}` sind
   Literal-Klammern. Sonst läuft der *Legacy-Modus*, Bytes identisch zu heute.
2. `NumberingPattern` bekommt `mode: PatternMode` (Legacy | Braced). Im Klammer-Modus gehört der
   Text nach einem Zählzeichen bis zum nächsten Zählzeichen zu dieser Ebene. `apply_kth` nutzt dann
   den ebeneneigenen Trenner (#905). Im Legacy-Modus bleibt das Verhalten gleich.
3. `cast!` (Repr): im Klammer-Modus `{name}` ausgeben, das `expect` fällt weg.
4. Doku in `numbering.rs:13-53`, Tests in `tests/suite/model/numbering.typ`: Roundtrip
   `repr`→parse, `{chinese.trad}`, Escape, #905-Fall.
5. Kein Kontext-abhängiges Verhalten (`region`) einbauen. Das deckt sich mit MDLC01.

Betroffen: nur `typst-library` (plus Tests). `codex` bleibt unverändert, die Namen existieren.

**Aufwand:** **M.** Der Parser ist klein, die Semantik ist upstream entschieden. Arbeit steckt in
Kompatibilitätstests und darin, dass `trimmed`, `apply` und `apply_kth` in beiden Modi korrekt
bleiben.

**Fork-Risiko:** Mittel. Upstream wird das irgendwann bauen (Konsens seit 2024). Wenn wir laurmaedjes
Regel exakt umsetzen (`"1"` = `"{1}"` = `"{arabic}"`), ist ein späterer Upstream-Merge
semantisch gleich und nur textuell konfliktreich, betroffen ist eine Datei. Einzige echte
Abweichung von Leitlinie 1: Ein Legacy-Pattern wie `"{1}"` ergibt heute `"{1}"` und künftig `"1"`.
Das ist identisch mit dem, was upstream vorhat.

**Offene Fragen:**
- Ebenen-Trenner (#905) nur im Klammer-Modus oder auch Legacy? (Draft: nur Klammer-Modus, sonst
  Bruch.)
- Fehler oder Literal bei unbekanntem `{foo}`? (Draft: Fehler mit Hinweis auf gültige Namen,
  sobald irgendein gültiges `{…}` im Pattern steht.)
- Namen aus typst/codex#116 übernehmen oder warten? (Draft: übernehmen, was in Codex `2e43ab9`
  steht.)

---

## Better support for custom referenceable things

**Was:** `@label` funktioniert nicht nur für Überschriften, Figuren, Gleichungen und Fußnoten,
sondern auch für Aufzählungspunkte und für Dinge, die Nutzer selbst definieren.

```typ
+ Mehl abwiegen <wiegen>
+ Teig kneten
Siehe Schritt @wiegen.        // "Schritt 1" statt "cannot reference enum.item"
```

**Upstream-Stand:**
- typst/typst#779 (offen, 2023): `enum`-Items referenzierbar machen. Zahlreiche Workarounds im
  Thread, kein PR.
- typst/typst#147 (offen): User-defined Elements, die eigentliche Lösung für „custom referenceable“.
  laurmaedje (2025-10): Er würde dafür keinen PR annehmen, Design nicht final und quer durch den
  Compiler ([Kommentar](https://github.com/typst/typst/issues/147#issuecomment-3380964661)).
  isuffix (2026-10): Arbeit soll nach dem nächsten Release beginnen, Dauer zwei bis drei Versionen
  ([Kommentar](https://github.com/typst/typst/issues/147#issuecomment-5933089135)).
- Verwandt: #8423 „Cannot reference quote“, #9113 (führende Labels an umschließende Elemente
  hängen), #2990 (Supplement als Funktion der Nummer), #6763 (geschlossen). Offene PR #8683
  „reference scoping using the within selector“.
- **Upstream plant die große Lösung selbst** (Custom Elements), hat aber noch nicht angefangen.

**Ist-Zustand im Code:**
- `typst-library/src/model/reference.rs:433` `trait Refable { supplement, counter, numbering }`.
  Implementiert nur für `FigureElem` (`figure.rs:455`), `HeadingElem` (`heading.rs:329`),
  `EquationElem` (`math/equation.rs:234`).
- `reference.rs:281-282`: Fußnoten sind ein Sonderfall vor dem Trait.
- `reference.rs:285-297`: Fehler „cannot reference …“ bzw. Hinweis auf `figure` bei `Figurable`.
- `reference.rs:329-366` `realize_reference`: Die Nummer kommt immer aus
  `counter.display_at(loc, …)`. Ein Refable *muss* also einen globalen `Counter` haben. Genau das
  passt für Enum-Items nicht, denn die zählen lokal (laurmaedje in
  [#325](https://github.com/typst/typst/issues/325#issuecomment-1503272036)).
- `enum.rs:229` `EnumItem` ist nur `Tagged`, nicht `Locatable`. `EnumElem` ist `Locatable`
  (`enum.rs:66`).

**Plan:**

*Phase 1 – Enum-Items (gemeinsam mit „Enum continuation“):*
1. `Refable` umbauen: `counter()` wird zu
   `fn numbers(&self, engine, loc) -> SourceResult<SmallVec<[u64; 4]>>` mit Default über den
   Counter (für Figure, Heading und Equation unverändert). `realize_reference` wendet `numbering`
   auf diese Zahlen an.
2. `EnumItem` wird `Locatable`. Sein `numbers()` berechnet die Nummer per Introspection aus dem
   umgebenden `EnumElem`: `start`, `reversed`, Index und `item.number`, bei `full` mit den Eltern.
   Dieselbe Introspection braucht auch „Enum continuation“.
3. Supplement: neues Feld `enum.supplement` (Vorschlag), Default lokalisiert leer oder
   „Schritt“/„item“, siehe Offene Fragen.

*Phase 2 – Nutzerdefiniertes:* bewusst **nicht** vor upstream #147. Sinnvoller Zwischenschritt:
bessere Diagnose. Bei `cannot reference X` auf `show ref` mit `it.element` hinweisen (geht heute
schon, das Feld wird in `reference.rs:203` synthetisiert). Eine eigene Refable-Registrierung
(z. B. per `metadata`-Konvention) würde mit Custom Elements kollidieren.

Betroffen: `typst-library` (reference.rs, enum.rs, figure/heading/equation für den Trait-Umbau).

**Aufwand:** **M** für Phase 1. Trait-Umbau mit drei Implementierungen, eine neue Introspection,
Tests. Phase 2 ist ohne Upstream **XL** und wird deshalb nicht empfohlen.

**Fork-Risiko:** Phase 1 niedrig bis mittel. Der `Refable`-Umbau berührt Dateien, die upstream
bei Custom Elements sicher anfasst, dann gibt es Konflikte in `reference.rs`. Phase 2 hoch,
upstream baut das (ab nächstem Release). Warten.

**Offene Fragen:**
- Supplement für Enum-Items: leer (nur „1.“) oder Wort? (Draft: leer, Nutzer setzt
  `#set enum(supplement: [Schritt])`.)
- Referenz auf verschachtelte Items: `numbering` volle Kette (`1.a`) oder nur Ebene? (Draft:
  volle Kette mit `trimmed()`, analog Überschriften.)
- Braucht `EnumItem` als `Locatable` messbar mehr Speicher/Zeit bei großen Listen? Benchmark
  nötig (Leitlinie 3).

---

## Enum continuation

**Was:** Eine nummerierte Liste setzt die Zählung der vorherigen fort, auch wenn Text dazwischen
steht.

```typ
+ Erster Schritt
+ Zweiter Schritt

Zwischenbemerkung.

#set enum(resume: true)   // Vorschlag
+ Dritter Schritt          // 3.
```

**Upstream-Stand:**
- typst/typst#325 „Resumable enum numbering“ (offen, 2023, Label `model`). laurmaedje: bessere
  Integration mit Countern sei sinnvoll, aber Counter sind global, Enums lokal
  ([Kommentar](https://github.com/typst/typst/issues/325#issuecomment-1503272036)). Sonst nur
  Workarounds, inzwischen auch Packages (`itemize`).
- Kein PR. #655 (Duplikat) geschlossen.
- Offene PR #7931 (mkorje, aktiv 2026-11) „tight lists/enums part of paragraphs“ berührt die
  Listen-Pipeline.

**Ist-Zustand im Code:**
- `typst-library/src/model/enum.rs:123` `start: Smart<u64>`, `:136` `full`, `:147` `reversed`,
  `:216-219` internes `parents` (`#[fold] #[ghost]`).
- `typst-layout/src/lists.rs:80` `layout_enum`. Startwert `lists.rs:98-101`:
  `start.unwrap_or_else(|| if reversed { children.len() } else { 1 })`.
- `typst-html/src/rules.rs:133-141` HTML-Regel setzt `<ol start>` nur aus `start.custom()`.
- Workaround heute: explizite Nummer im Markup (`3. Dritter`) setzt `item.number`.
- `continue` ist Keyword (`typst-syntax/src/lexer.rs:1112`), also als Named-Argument unmöglich.
  Deshalb `resume`.

**Plan:**
1. Neues Feld `EnumElem::resume: bool` (Vorschlag), Default `false`. Optional später `label`
   für „setze genau diese Liste fort“.
2. Introspection `PrevEnumEnd { loc, depth }` (neu, analog `QueryLabelIntrospection`,
   `introspection/query.rs:257`): letztes `EnumElem` vor `loc` auf gleicher Verschachtelungstiefe.
   Endnummer rein aus den materialisierten Feldern (`start`, `reversed`, `children[*].number`,
   Anzahl). Bei `resume` der Vorgänger-Liste rekursiv.
3. `lists.rs:98`: bei `resume` den Startwert aus 2. nehmen (`end + 1`, bei `reversed` passend).
4. HTML-Regel (`typst-html/src/rules.rs:140`) nutzt denselben aufgelösten Start, sonst
   divergieren PDF und HTML.
5. Dieselbe Introspection liefert die Item-Nummern für „custom referenceable“ Phase 1.

Betroffen: `typst-library` (Feld, Introspection), `typst-layout` (lists.rs), `typst-html`.

**Aufwand:** **S–M.** Kleines Feld, eine Introspection, zwei Aufrufstellen. Unsicher ist nur die
Tiefe (siehe Offene Fragen).

**Fork-Risiko:** Niedrig. Upstream baut es nicht, und die Änderung ist additiv. Konfliktgefahr mit
#7931 in `lists.rs`, deshalb nach dessen Merge umsetzen oder bewusst klein halten.

**Offene Fragen:**
- Wie bestimmt man „gleiche Tiefe“? `parents` ist `#[ghost]`/`#[internal]`. Unklar, ob es per
  `materialize` am gequeryten Element landet. Alternative: `selector(enum).before(here())` plus
  Prüfung, ob der Kandidat Vorfahre ist. **Ungeprüft, zuerst Prototyp.**
- Zählt eine Liste in einer Fußnote/Figur als Vorgänger? (Draft: nein, nur gleicher Container.)
- `resume` mit explizitem `start`: Was gewinnt? (Draft: `start`.)

---

## Font fallback warnings

**Was:** Typst warnt, wenn Text nicht darstellbar ist (Tofu), wenn auf eine Last-Resort-Schrift
ausgewichen wird oder wenn die verlangte Variante (z. B. Bold) fehlt.

```typ
#set text(font: "Libertinus Serif", fallback: false)
数学   // warning: no font could render "数学" (shown as tofu)
```

**Upstream-Stand:**
- Bereits gemerged: Warnung „unknown font family“ beim Setzen (#3854, `text/mod.rs:1600`).
- typst/typst#5137 (offen): Warnung, wenn ein Glyph in keiner Schrift existiert. PR #6989
  (Andrew15-5) **geschlossen** 2025-12. laurmaedje: Eine Form davon werde kommen, brauche aber
  Sorgfalt und sei performance-sensibel
  ([Kommentar](https://github.com/typst/typst/issues/6010#issuecomment-3559018419)).
- typst/typst#6010 (offen): keine Warnung, wenn eine Alternative im Font-Stack existiert. PR #7272
  (gasche) geschlossen 2026-01. laurmaedje: Es brauche Nutzerangaben, wie der Fallback gemeint ist
  ([Kommentar](https://github.com/typst/typst/issues/6010#issuecomment-3558216409)).
- typst/typst#7531 (offen): Warnung bei fehlender Variante.
- Frühere PR #3352 (Warnung bei Fallback-Schrift) geschlossen. laurmaedje: Jedes Emoji würde
  warnen, und statt `fallback: "warn"` brauche es Gruppierung bzw. eine einheitliche
  Warnungssteuerung ([Kommentare](https://github.com/typst/typst/pull/3352)).
- #5040 (offen): unvorhersehbarer CJK-Fallback ohne konfigurierte Schrift.
- **Großer Umbau in Arbeit:** PR #8172 (mkorje) „rustybuzz/ttf-parser → harfrust/read-fonts“, offen,
  aktiv bis 2026-11. laurmaedje nennt den Stand „pretty good“. Ändert `inline/shaping.rs`,
  `text/font/*`, `text/item.rs` und alle drei Exporter.

**Ist-Zustand im Code:**
- `typst-library/src/text/mod.rs:184-203` Feld `fallback` mit Doku, die Warnungen ausdrücklich
  für „in the future“ ankündigt.
- `text/mod.rs:1106-1122` `families()`: Nutzerliste plus feste Fallbacks (Libertinus, Emoji-Fonts).
- `typst-layout/src/inline/shaping.rs:904-955` `get_font_and_covers`: Familienwahl, dann
  `book.select_fallback` (`:935`, `text/font/book.rs:94`), sonst `shape_tofus`. Genau hier sind
  alle drei Ereignisse bekannt (Familie verfehlt, Last-Resort, Tofu).
- `shaping.rs:787` `shape(engine: &Engine, …)`: nur geteilte Referenz, also kein
  `engine.sink.warn` möglich. Der Aufrufer `inline/prepare.rs:69/99` hat `&mut Engine`.
- `text/font/book.rs:75` `select` nimmt stillschweigend die nächstbeste Variante
  (`find_best_variant`, `:139`).
- Sink dedupliziert Warnungen nach Span+Nachricht (`typst-library/src/engine.rs:168`).

**Plan:**
1. `ShapedText` sammelt Ereignisse: `FontEvent { range, kind: Tofu | LastResort(FontInstance) |
   VariantMismatch { wanted, got } }`. Gesetzt in `get_font_and_covers` und `shape_tofus`. Kein
   Engine-Zugriff im Shaping nötig.
2. `prepare.rs:99`: nach `shape_range` die Ereignisse in Warnungen umwandeln, Span über
   `SpanMapper`. Pro Absatz und Art **eine** gruppierte Warnung („3 Zeichen ohne Schrift: 数, 学,
   …“), das ist laurmaedjes Gruppierungsanliegen im Kleinen.
3. Default an: nur **Tofu**. Das ist eindeutig ein Fehlerzustand und ändert keine Ausgabe,
   verträgt sich also mit Leitlinie 1 (nur neue Warnungen).
4. Default aus: **LastResort** und **VariantMismatch**. Einschalten über eine
   Fork-Warnungssteuerung (Vorschlag: CLI `--warn font-fallback`), nicht über `text.fallback`, wie
   laurmaedje es ablehnt.
5. Emoji-Ausnahme: Treffer in den festen Emoji-Fallbacks aus `families()` zählen nicht als
   Last-Resort.
6. Die Doku in `text/mod.rs:188-192` anpassen.

Betroffen: `typst-layout` (shaping, prepare), `typst-library` (Doku), `typst-cli` (Flag, wenn
Schritt 4).

**Aufwand:** **M.** Datenfluss Shaping→Prepare und Gruppierung. Perf-Check nötig, weil das
Ereignis-Sammeln im heißen Pfad liegt (Leitlinie 3: Benchmark vorher/nachher).

**Fork-Risiko:** Hoch in `shaping.rs`, bis #8172 gemerged ist. Danach mittel: Upstream will Tofu-
Warnungen selbst ausliefern. Unsere Variante sollte deshalb nur Daten an `ShapedText` hängen und
die Warnung an einer Stelle erzeugen, dann ist sie leicht zu ersetzen.

**Offene Fragen:**
- Gibt es upstream bald eine allgemeine Warnungssteuerung (Lint-Level)? Dann Schritt 4 daran
  anlehnen statt eigenes Flag.
- Mathe-Shaping (`typst-layout/src/math/fragment/glyph.rs:151`) mit abdecken? (Draft: zweiter
  Schritt.)
- Tofu-Warnung auch bei `fallback: true`, wenn wirklich *keine* Schrift den Glyph hat? (Draft: ja.)

---

## Bold, italic, and smallcaps synthesis

**Was:** Fehlt einer Schrift der Bold-/Italic-Schnitt oder echte Kapitälchen, erzeugt Typst sie
künstlich (Fake Bold per Kontur, Fake Italic per Scherung, Fake Smallcaps per skalierten
Großbuchstaben). Das ist zentral für chinesische Behördenschriften (楷体_GB2312, 仿宋_GB2312).

```typ
#set text(font: "FangSong", synthesis: ("weight", "style"))   // Vorschlag
*加粗* _斜体_
```

**Upstream-Stand:**
- typst/typst#394 (offen, 29 Kommentare): Bold/Italic. laurmaedje: vorstellbar, aber nicht
  trivial ([Kommentar](https://github.com/typst/typst/issues/394#issuecomment-1526051022)).
  Typischer Fake-Bold sei Outline-Expansion (FreeType `FT_Outline_Embolden`), nicht Fill+Stroke
  ([Kommentar](https://github.com/typst/typst/issues/394#issuecomment-1527171815)). Auf
  peng1999s Hinweis, dass Word und xfakebold per Stroke arbeiten, hielt er Stroke für vorerst
  akzeptabel ([Kommentar](https://github.com/typst/typst/issues/394#issuecomment-1855582930)).
  Text-Stroke existiert inzwischen (`text.stroke`), Skew ebenfalls (#4803).
- typst/typst#7009 (offen): Fake Smallcaps. PR #7684 (jassielof) mit `smallcaps(typographic:)`
  **geschlossen** 2026-07. laurmaedje: zu viel Komplexität in der Shaping-Kernschleife, ein
  Wartungsrisiko. Eine `petitecaps`-Funktion will er nicht, eher Integration in `smallcaps`
  ([PR](https://github.com/typst/typst/pull/7684)).
- **Niemand arbeitet daran.** #8172 (harfrust) wird `shaping.rs`, `item.rs` und die Exporter
  umbauen.

**Ist-Zustand im Code:**
- `typst-library/src/text/mod.rs:1125-1140` `variant()`: Gewicht inkl. `delta`, Stil inkl. `emph`.
- `text/font/book.rs:75/139`: Bei fehlendem Schnitt kommt still die nächstbeste Variante. Die
  Info, *dass* synthetisiert werden müsste, ist ableitbar: verlangte `FontVariant` gegen
  `font.info().variant` (`text/font/info.rs:19`), Distanzfunktionen in `text/font/variant.rs:51/138`.
- `typst-layout/src/inline/shaping.rs:327` `ShapedText::build`: gruppiert Glyphen nach
  `(font, y_offset, size)` und erzeugt `TextItem` (`:438-447`) mit `stroke` aus
  `TextElem::stroke`. Hier ließe sich pro Gruppe synthetisieren, ohne die Shaping-Schleife
  anzufassen.
- `typst-library/src/text/item.rs:13` `TextItem { font, size, fill, stroke, … }`. Exporter
  unterstützen Text-Stroke schon (`typst-pdf/src/text.rs:37`, `typst-render/src/text.rs:61-91`).
- `typst-library/src/layout/frame.rs:519` `GroupItem { frame, transform, … }` und
  `layout/transform.rs:304` `Transform::skew` reichen für Scherung.
- Präzedenz für „Feature nutzen, sonst synthetisieren“: `shaping.rs:1171` `determine_shift`
  (sub/super mit `typographic`, Coverage-Prüfung über GSUB).
- Smallcaps: `text/smallcaps.rs:43`, Regel `typst-layout/src/rules.rs:1046`, Feature-Setzung
  `text/mod.rs:1431`.

**Plan:**
1. Neues Feld `text.synthesis` (Vorschlag, angelehnt an CSS `font-synthesis`): `none` |
   Array aus `"weight"`, `"style"`, `"small-caps"`. **Default `none`** wegen Leitlinie 1.
2. **Bold** in `build`: Ist verlangtes Gewicht ≥ 600 und Gewicht der Schrift mindestens 200
   darunter, *und* deckt keine `wght`-Achse es ab (`FontFlags::VARIABLE`, `info.rs:138`), dann
   bekommt das `TextItem` einen zusätzlichen Stroke in Füllfarbe, Breite ≈ `size/35` (Word-Wert
   laut #394). Mit Nutzer-Stroke: siehe Offene Fragen. Advance-Breiten bleiben (wie Word).
3. **Italic** in `build`: verlangt `Italic`/`Oblique`, Schrift `Normal`. Gruppe in eigenen
   `Frame` legen und als `GroupItem` mit `Transform::skew(-12°, 0)` um die Grundlinie einfügen.
   Kein Exporter-Code nötig, Textextraktion bleibt.
4. **Smallcaps** als eigener zweiter Schritt, bewusst *außerhalb* der Kernschleife (Lehre aus
   #7684): GSUB-Coverage für `smcp`/`c2sc` analog `determine_shift` prüfen. Fehlt sie, im
   `shape`-Vorlauf Kleinbuchstaben-Runs mit eigenem `ShapedText`-Segment groß shapen und per
   `ShapedGlyph::size` auf ca. 0,7 skalieren. Cluster-Ranges zeigen weiter auf den Originaltext.
5. Tests: Schrift ohne Bold/Italic in `tests/` (lizenzfreie Single-Weight-Schrift), Referenzbilder.

Betroffen: `typst-library` (Feld), `typst-layout` (shaping build, ggf. Vorlauf). Exporter nicht.

**Aufwand:** **L.** Bold und Italic allein sind **M** (rein in `build`). Smallcaps hebt es auf L,
weil Case-Mapping die Länge ändern kann (`ß`→`SS`) und Cluster-Ranges stimmen müssen.

**Fork-Risiko:** Hoch, solange #8172 offen ist (gleiche Dateien). Upstream baut Synthese nicht
aktiv, und laurmaedje ist bei Komplexität streng. Unsere Variante in `build` ist klein und
lokal, das senkt Konflikte. Empfehlung: nach #8172 umsetzen.

**Offene Fragen:**
- Stroke oder echtes Outline-Emboldening (laurmaedjes Präferenz)? Stroke ist sofort machbar.
  Emboldening bräuchte Glyph-Outlines als Pfade und würde Textextraktion kosten. (Draft: Stroke.)
- Fake Bold plus Nutzer-`stroke`: addieren oder Nutzer gewinnt? (Draft: addieren.)
- Default wirklich `none`? Für CJK-Nutzer wäre `auto` besser, bricht aber Leitlinie 1.
- Gilt Synthese auch in Mathe? (Draft: nein.)

---

## Ruby and Warichu

**Was:** **Ruby** sind kleine Lesehilfen über (bzw. neben) Grundtext, z. B. Furigana.
**Warichu** (割注) ist eine zweizeilige Inline-Anmerkung in halber Größe, in Klammern im Fließtext.

```typ
#ruby[漢字][かんじ]                 // Vorschlag: Gruppen-Ruby
#ruby(("東", "京"), ("とう", "きょう"))  // Vorschlag: Mono-Ruby
本文#warichu[二行に分けた注記]本文     // Vorschlag
```

**Upstream-Stand:**
- typst/typst#1489 (offen, Labels `text`, `cjk`): Ruby. Kein Maintainer-Kommentar im Thread.
- typst/typst#193 (offen, Tracking-Issue „Advanced East-Asian layout“). laurmaedje: zu breit,
  bleibt Tracking-Issue. Ruby gebe es als Package
  ([Kommentar](https://github.com/typst/typst/issues/193#issuecomment-1793768888)).
- #5908 RFC Vertical Writing Mode (offen). Warichu hat kein eigenes Issue.
- Keine PRs. **Niemand arbeitet daran.**

**Ist-Zustand im Code:**
- Kein Ruby/Warichu im Layout. HTML kennt die Tags bereits: `typst-html/src/tag.rs:87`
  (`ruby`), `rt`, sowie `RubyBase`/`RubyText` in `typst-html/src/property.rs:41-42`.
- Andockpunkt Inline-Layout: `typst-library/src/layout/container.rs:167` `InlineElem` mit
  `InlineCallback`, eingesammelt in `typst-layout/src/inline/collect.rs:254`.
- Vertikaler Satz existiert nicht (`shaping.rs:992` `unimplemented!("vertical text layout")`).
  Ruby rechts vom Grundtext ist also vorerst außen vor.

**Plan:**
1. *Ruby Phase 1:* Element `ruby(base, annotation, position: top | bottom, size: 0.5em)`
   (Vorschlag) in `typst-library/src/text/ruby.rs`. Layout-Regel in `typst-layout/src/rules.rs`
   erzeugt ein `InlineElem`: Basis und Annotation getrennt inline layouten, breiteres Element
   bestimmt die Box, das schmalere wird zentriert bzw. per JIS-Verteilung (1:2:1) gespreizt. Die
   Zeilenhöhe wächst um die Annotation.
2. Mono-Ruby: Array-Form, je Basiszeichen ein Paar, zwischen Paaren Umbruch erlaubt (mehrere
   Inline-Items).
3. HTML-Regel in `typst-html/src/rules.rs`: `<ruby>base<rt>ann</rt></ruby>`.
4. *Ruby Phase 2:* Überhang der Annotation in Nachbar-Kana (JIS X 4051), Jukugo-Ruby mit Umbruch
   innerhalb der Basis. Das erfordert Eingriff in `linebreak.rs` und ist deutlich größer.
5. *Warichu:* Element mit Body in halber Größe. Als `InlineElem` per Binärsuche über die Breite so
   layouten, dass zwei gleich lange Zeilen entstehen, dann Klammern davor/dahinter. Phase 1 ohne
   Umbruch über Hauptzeilen hinweg.

Betroffen: `typst-library` (Elemente), `typst-layout` (Regeln, Phase 2 auch linebreak),
`typst-html`.

**Aufwand:** Ruby Phase 1 **M**, Phase 2 **XL**. Warichu Phase 1 **M**, mit Umbruch über
Zeilengrenzen **XL** (Teil-Zeilen müssten zwischen Hauptzeilen wandern).

**Fork-Risiko:** Niedrig. Neue Dateien, upstream baut nichts. Konflikt nur in den
Registrierungsdateien (`rules.rs`, Modul-Listen). Ein späteres Upstream-`ruby` mit anderer Signatur
wäre ein Kompatibilitätsproblem, deshalb Signatur nah an HTML/CSS halten.

**Offene Fragen:**
- Argumentform: zwei Positionsargumente oder `ruby(base, rt: …)`? Und Kompatibilität mit dem
  verbreiteten Package-Aufruf?
- Wie wirkt Ruby auf `par.leading`: Zeile wächst oder Annotation überlappt?
- Warichu ohne vertikalen Satz sinnvoll genug? (Draft: ja, horizontal ist im Japanischen üblich.)

---

## Kashida justification

**Was:** Arabischer Blocksatz durch Streckung von Verbindungen (Tatweel, U+0640) an
typografisch richtigen Stellen statt durch breitere Wortabstände.

```typ
#set text(lang: "ar", font: "Amiri")
#set par(justify: true, justification-limits: (kashida: (max: 1em)))  // Vorschlag
```

**Upstream-Stand:**
- typst/typst#195 „Justification for Arabic“ (offen, `help wanted`). asibahi warnt, dass
  eingefügte Kashidas kontextuelle Alternativen brechen, wenn man nicht neu shapet. Er hat ein
  Crate `kashida` geschrieben ([Kommentar](https://github.com/typst/typst/issues/195)), crates.io
  0.3.3. laurmaedje (2025-06): steht derzeit nicht weit oben auf der Prioritätenliste
  ([Kommentar](https://github.com/typst/typst/issues/195#issuecomment-3016617463)).
- #740 (Duplikat) geschlossen. Zeichenweiser Blocksatz ist gemerged (#6161).
- **Niemand arbeitet daran.**

**Ist-Zustand im Code:**
- `typst-library/src/model/par.rs:446` `JustificationLimits { spacing, tracking }`, Feld
  `par.rs:353`.
- `typst-layout/src/inline/shaping.rs:1525-1537` `is_justifiable`: Leerzeichen und CJK. Arabisch
  nur über Leerzeichen.
- `shaping.rs:231` `base_adjustability`, `:172` `Adjustability`.
- `typst-layout/src/inline/line.rs:558-576` Berechnung `justification_ratio`, `line.rs:59/79/88`
  `justifiables`/`stretchability`/`shrinkability`.
- `shaping.rs:327-420` `build`: Justage nur als zusätzlicher `x_advance`/`x_offset`. Bei
  verbundener Schrift ergibt das eine sichtbare Lücke, deshalb ist das für Kashida unbrauchbar.
- `ShapedGlyph` trägt `script` (für `is_cj_script`). `icu_properties` 2.3 ist bereits
  Abhängigkeit und bietet `JoiningType`/`JoiningGroup` (`props.rs:1311/1370`) für Prioritätsregeln.

**Plan:**
1. Beim Shaping pro Glyph eine `kashida: Option<KashidaPriority>` an `ShapedGlyph` bestimmen
   (Regeln: nach Seen/Sad, vor finalem Alef/Lam, zwischen Beh-artigen …, über `JoiningGroup`).
   Das `kashida`-Crate auf Lizenz prüfen und ggf. als Regelquelle nutzen.
2. Nur Glyphen mit Tatweel-Glyph in derselben Schrift
   (`font.rusty().glyph_index('\u{640}')`) zählen.
3. `line.rs` Stretchability: pro Zeile zuerst nur die höchste vorhandene Kashida-Priorität
   strecken (eine Kashida pro Wort), dann Leerzeichen.
4. `build`: An Kashida-Punkten Tatweel-Glyphen einfügen, `n = floor(w/advance)` plus eine
   überlappend positionierte für den Rest. Range = Cluster des Basis-Glyphs, damit Textextraktion
   nichts doppelt.
5. Optional Phase 2: `jalt`-Alternativen (asibahis Einwand), also Re-Shaping der Zeile mit Feature.
   Erfordert Shaping nach dem Umbruch, das gibt es heute nicht.
6. Konfiguration über neuen Schlüssel `kashida` in `justification-limits` (Vorschlag). Default
   aus (Leitlinie 1).

Betroffen: `typst-layout` (shaping, line), `typst-library` (`JustificationLimits`).

**Aufwand:** **L** für Tatweel-Einfügung ohne `jalt`. Mit `jalt`/Re-Shaping **XL**. Ohne
arabischsprachige Reviewer kaum zu validieren.

**Fork-Risiko:** Mittel bis hoch, weil `shaping.rs` und `line.rs` upstream heiße Dateien sind
(#8172, #7782 Protrusion, #8443 Ligaturen/Tracking). Upstream baut es nicht. Erst nach #8172.

**Offene Fragen:**
- Tatweel-Glyphen in PDF: Textextraktion über Range-Mapping sauber, oder braucht es ActualText?
  (`typst-pdf/src/text.rs` prüfen.)
- Interaktion mit `text.costs` (`text/mod.rs:610`)/Linebreaker: Soll der Umbruch Kashida-Streckbarkeit schon beim Bewerten
  der Zeilen kennen? (Draft: ja, sonst schlechte Umbrüche.)
- Persisch/Urdu (Nastaliq): eigene Regeln oder ausschließen? (Draft: zunächst nur Naskh.)

---

## Support for freezing content

**Was:** Inhalt, der mehrfach erscheint (Folien mit Aufdeckschritten, Wiederholung eines Satzes
mit Fußnote, gemischte Quizvarianten), zeigt überall dieselben Nummern und denselben State wie an
seiner ersten Stelle.

```typ
#let slide = freeze[= Ergebnis \ #figure(..)<fig>]   // Vorschlag
#slide        // Figur 3
#pagebreak()
#slide        // wieder Figur 3, Zähler laufen nicht weiter
```

**Upstream-Stand:**
- typst/typst#1841 „Ability to freeze state“ (offen, Labels `styling`, `introspection`).
  laurmaedje hat einen Blogpost dazu: https://laurmaedje.github.io/posts/frozen-state/.
- Sein Design (2026-04/05): Einfrieren betrifft *alle* Introspektionen, nicht nur State. Alle
  Kopien verhalten sich, als stünden sie an der „primären Stelle“. Styles werden nicht
  eingefroren. Umsetzung: **dieselben IDs (Locations) über den ganzen Teilbaum** vergeben. Das
  passiert heute schon flach, wenn ein gequeriertes Element wieder eingefügt wird. Bei doppelten
  IDs ignoriert die Introspection alle außer der ersten. Links in Kopien zeigen auf die primäre
  Stelle ([Kommentar 1](https://github.com/typst/typst/issues/1841#issuecomment-4354224375),
  [Kommentar 2](https://github.com/typst/typst/issues/1841#issuecomment-4358795556)). Er sagt
  selbst, das Konzept sei ungetestet.
- Keine PR. **Konzept beim Maintainer, Umsetzung nicht begonnen.**

**Ist-Zustand im Code:**
- `typst-realize/src/lib.rs:533-556` `prepare`: vergibt Locations nur, wenn das Element noch keine
  hat (`:553`). Gequerierte Elemente behalten ihre (daher der flache Effekt).
- `typst-library/src/introspection/locator.rs:153` `Locator`, `:212` `resolve`
  (`hash128(&(local, outer))`), `:268` `next_inner` mit Disambiguatoren.
- `locator.rs:177` `Locator::synthesize(location)`: Locator mit `local = location.hash()` ohne
  Outer. Wird genutzt, um Fußnoteneinträge abhängig von der Fußnote zu layouten
  (`typst-layout/src/flow/compose.rs:825`) und in `typst-html/src/rules.rs:1169`.
- `locator.rs:140-151` und `:353` `LinkKind::Measure`: der verwandte „Measurement mode“. Die
  Doku erwähnt ausdrücklich, dass Freezing später nutzerseitige Eindeutigkeit mitbringen wird.
- `introspection/introspector.rs:518` `if self.seen.insert(loc)`: Duplikate werden verworfen,
  das ist die Grundlage für „sekundäre Kopien sind unsichtbar“.
- Counter/State sind Queries (`introspection/counter.rs:920` `sequence_impl`,
  `introspection/state.rs:477`), profitieren also automatisch.

**Plan:**
1. Element `freeze(body, key: auto | str)` (Vorschlag), `Locatable`. `key: auto` = Hash des Bodys.
2. Introspection `FreezePrimary(key)` (neu): Location des ersten `freeze` mit gleichem Key in
   Dokumentreihenfolge.
3. Layout-Regel über `BlockElem::multi_layouter` (`layout/container.rs:430`), inline-Variante über
   `InlineElem`: Body wird **immer** mit `Locator::synthesize(primary_loc)` layoutet, in primärer
   und sekundären Stellen. Weil `resolve` deterministisch aus `local` und Keys hasht, bekommen
   strukturgleiche Teilbäume identische Locations. Abweichende Teile (andere Styles → andere
   Struktur) bekommen neue, also genau laurmaedjes „latch onto equivalent“.
4. Dedup in `introspector.rs:518` erledigt den Rest. Zähler, `query(...before(here()))` und State
   sehen nur die primäre Stelle.
5. Gleiches Rezept optional für wieder eingefügte Query-Ergebnisse (tiefes statt flaches Behalten).
6. Tests: Folien-Beispiel, Heading-/Figure-Counter, State, `here()` in Kopie, Konvergenz.

Betroffen: `typst-library` (Element, Introspection), `typst-layout` (Regel), Prüfung in
`typst-pdf` (Tags/Links) und `typst-html` (doppelte `id`).

**Aufwand:** **L.** Der Kernmechanismus ist klein, weil `Locator::synthesize` und das Dedup
existieren. Der Aufwand liegt in den Rändern: doppelte Locations in Tagged PDF
(`typst-pdf/src/tags`), Link-Zielen, HTML-IDs, Konvergenz und der Frage, wer „primär“ ist, wenn
die primäre Stelle selbst wandert. Das kann auf **XL** wachsen.

**Fork-Risiko:** **Hoch.** laurmaedje hat ein konkretes Design im Kopf, upstream wird das bauen.
Weicht unser API oder unsere Semantik ab, erzeugt Leitlinie 1 später echten Ärger. Empfehlung:
exakt seinem Design folgen, Namen (`freeze`) erst nach Rückfrage im Issue festlegen. Oder warten
und nur prototypen.

**Offene Fragen:**
- Inline und Block mit einem Element oder zwei? (`InlineElem` vs. `BlockElem`.)
- Doppelte Locations im Tagged-PDF-Baum: erlaubt, oder müssen Kopien als Artefakt markiert werden?
- Links in Kopien zur primären Stelle (laut laurmaedje „probably not“ gewünscht): Opt-out nötig?
- `key: auto` per Content-Hash: kollidiert bei zufällig gleichem Inhalt (zwei identische Folien
  ohne Absicht). (Draft: `auto` nur für Inhalt ohne Location-relevante Elemente, sonst Hinweis.)

---

## Empfohlene Reihenfolge (dieser Bereich)

1. **Numbering-Patterns** (M): Semantik upstream entschieden, isoliert, sofort nützlich (#6484
   gleich mit erledigt).
2. **Enum continuation** (S–M), danach direkt **Enum-Items referenzierbar** (M, Phase 1 von
   „custom referenceable“). Beide teilen eine Introspection. Nach #7931 oder klein halten.
3. **Ruby Phase 1** (M): neue Dateien, fast konfliktfrei, große Nutzergruppe (CJK).
4. **Font fallback warnings, nur Tofu** (M) und **Bold/Italic-Synthese** (M): erst nach Merge von
   #8172 in `shaping.rs`, dann zusammen, weil beide `build`/`get_font_and_covers` berühren.
   Smallcaps-Synthese danach.
5. **Freezing** (L): erst Prototyp und Abstimmung im Upstream-Issue #1841, weil upstream das Design
   besitzt.
6. **Kashida** (L) und **Warichu** (M–XL): zuletzt, brauchen Fachreview und berühren heiße
   Layout-Dateien.
7. „Custom referenceable“ Phase 2: nicht bauen, upstream #147 abwarten.
