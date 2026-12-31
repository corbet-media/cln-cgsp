# Typical mistakes with print documents

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. Wrong trim box, missing bleed, or clipped margins
- **what goes wrong**: Full-bleed figures or edge rules stop at the trim box instead of extending by `bleed`, or body prose/furniture crowds past `margin-top`/`margin-bottom`/`margin-inner`/`margin-outer` or ignores `binding-offset` (`cdsp/guide.md`).
- **how to spot it**: Compare `/MediaBox` and `/BleedBox` against `/TrimBox` on every page, and inspect inner gutter vs outer edge margins on facing verso/recto spreads.
- **what to do**: Extend full-bleed shapes beyond `/TrimBox` by `bleed` mm, keep all body prose inside the printable area, and mirror `margin-inner + binding-offset` across verso and recto pages when `sides = "facing"`.

## 2. Broken measure and column crush
- **what goes wrong**: Multi-column layouts squeeze lines below `measure[0]` characters or single-column wide pages stretch past `measure[1]` (> 75–90 chars), making lines hard to track (`cdsp/guide.md`; after `lexicommons` by Imaginative Prompting, AGPL-3.0, https://github.com/Imaginative-Prompting/lexicommons).
- **how to spot it**: Count characters (including spaces) across full body lines on representative pages and inspect `column-gap` and `margin-column` separation.
- **what to do**: Tune `columns`, `column-gap`, `margin-column-width`, or `type-base` so median line length sits inside `[measure[0], measure[1]]`.

## 3. Section-start parity errors and missing blank versos
- **what goes wrong**: Chapters configured for `section-start = "recto"` land on even pages, or intentional `blank` versos carry running headers, footers, or page numbers (`cdsp/form.toml`).
- **how to spot it**: Page through every opener and check page number parity (odd = recto, even = verso) and verify intentional blank pages have zero running furniture.
- **what to do**: Insert an unnumbered, furniture-free `blank` page before a `recto` opener whenever the preceding section ends on an odd page, and apply `opener-sinkage` on opener titles.

## 4. Clashing paragraph signals and baseline drift
- **what goes wrong**: Paragraphs combine `indent` and `space` unintentionally, drop or keep indents inconsistently after headings, or multi-column baselines drift out of horizontal alignment (`cdsp/guide.md`).
- **how to spot it**: Lay a straight horizontal line across adjacent columns and inspect paragraph starts, `indent-size` (`em`), and `paragraph-gap` (`lines`).
- **what to do**: Follow `paragraph-signal` strictly, snap vertical spacing to integer multiples of `line-height` when `baseline-grid = "locked"`, and avoid fractional gaps.

## 5. Missing fold marks, wrong page numbering, or colliding furniture
- **what goes wrong**: Letters omit DIN 5008 `fold-marks` or place them at wrong heights, `page-numbering` switches format or drifts from `arabic`/`roman-lower`/`page-of-total`, or running headers/footers collide with body content or `header-rule`/`footer-rule`.
- **how to spot it**: Measure fold tick coordinates along the left edge of page 1 (87/192/148.5 mm for Form A; 105/210/148.5 mm for Form B), read every folio string, and inspect top/bottom furniture clearances.
- **what to do**: Place fold/punch ticks at exact standard y-coordinates on page 1, format folios consistently, and keep running boxes outside the body frame.

## 6. Weak contrast, polarity clash, or screen-only styling in print
- **what goes wrong**: Light-on-light or muted captions fall below `look.contrast-min` (`4.5:1`), dark screen polarity leaks onto un-bled white paper, or drop shadows/gradients clutter printed rules (`cdsl/guide.md`).
- **how to spot it**: Check text/ink pairs against `ground` and `surface` contrast ratios and check that non-white print grounds carry `bleed > 0`.
- **what to do**: Use crisp `ink`/`ink-muted` pairs meeting `contrast-min`, match `bleed > 0` to non-white grounds, and keep dividers crisp `hairline` or `double` strokes.

## 7. Missing marks or rough parts inside finished print PDFs
- **what goes wrong**: Downstream bindings or inspections lack `page` / `figure` marks, or a finished (`rough: false`) document still embeds a `rough: true` text, image, graphic, or report part.
- **how to spot it**: Inspect `chain.toml` marks (`page`, `page:<section>`, `figure:<id>`) and verify no contracted part carries `rough = true` when the parent is finished.
- **what to do**: Emit full `page` and `figure` marks on both rough and finished versions and re-order finished parts before accepting a finished PDF.
