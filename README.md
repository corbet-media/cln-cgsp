# cgsp: media, print

Paged print documents (`print.document`) planned from `cds` descriptions (`page`, `look`, `brand`, `outline`, `tone`, `graphic`, `image`), optional contracted parts (`text.passage`, `image.picture`, `graphic.*`, `report.document`), and rendered to PDF (`role: "pdf"`, `application/pdf`) through the root's `ToolsPort` (`tools/default.toml`, default `typst`) on [cgs](https://git.corbet.ch/corbet-media/cln-cgs).

## What `cgsp` makes — and where the border is

- **Makes**: `print.document` (`Determinism::Repeatable`, `rough: true`) — `pdf` (`application/pdf`), plus `page` (`MarkKind::Page`) and `figure` (`MarkKind::Place`) marks. Covers books, reports, manuals, technical briefs, articles, and letters (including DIN 5008 fold/punch marks, facing-page spreads, bleed, and binding offset).
- **Does NOT make**:
  - Markdown-first analytical reports with bundled figures/tables (`cgsr`).
  - Web articles / blog posts (`cgsb`) or interactive web pages (`cgsw`, `cgsu`).
  - Slide presentations (`cgsd`) or performed keynotes (`cgsk`).
  - Standalone prose (`cgst`), illustrations (`cgsi`), or charts/diagrams (`cgsg`), which `cgsp` contracts out via `make.parts` when needed.
  - Print shop prepress imposition (signatures, plate traps, CMYK ICC separation) or physical bindery production.

## Commands

| Command | What it does |
|---|---|
| `cgsp declaration` | Print the `cgs` declaration JSON (kind, brief schema, marks, `needs`, `cdsq` check answers) |
| `cgsp schema [--write \| --check \| <kind>]` | Print, write, or verify `schema/print.document.brief.json` |
| `cgsp run --order <file> --store <dir> --door <cds or bundle.json>` | Plan, contract parts, build PDF via `make.tool`, emit marks, and run code checks |
| `cgsp info \| read \| list \| find \| parts \| note \| offer \| pick \| plan \| send \| approve \| manifest \| reasons \| heard \| returns \| propose \| conform` | Root `cgs` store and workflow commands |

Exit codes: `0` done, `1` refused, `2` usage, `3` abandoned or stale schema.

## `cds` categories, parts, `words`, and `rough`

| Item | Behaviour |
|---|---|
| `cds` categories (`uses.toml`) | Follows `page`, `look`, `brand`, `outline`, `tone`, `graphic`, and `image` (`cgsp-neutral-light` fallback). Person verbatim `words` override derived entry fields; unfollowed fields are reported in `notFollowed` |
| Parts (`make.parts`) | Contracts independent parallel parts (`text.passage` needing `paragraph`, `image.picture` needing `frame`, `graphic.*` needing `canvas`, or `report.document` needing `chapter`) with `entries`; single-part revisions (`order.part`) keep unchanged parts byte for byte |
| `rough: true` | Builds complete page skeleton, geometry, and `page`/`figure` marks (and rough contracted parts) without spending; `current` points to rough versions, never `latest` |
| `tone` (`cdst`) | `src/tone.rs` reads `cdst` via shared `cgs-tone` (`Tone::read`) and runs `p.tone.language_tag`, `p.tone.prefer_words`, and `p.tone.heading_case` through `cgs_tone::check`; semantic/open tone fields stay `Unproven` |

## Kitchen (`tools/`) and `cgsp-typst`

The root owns `ToolsPort` (`CliTools` / `LocalTools`), tool selection (`tools/default.toml`, `order.tool`, or `candidates`/`tools`), and timeouts; `src/` knows no tool by name. `Generator::tools()` declares `tools/default.toml` (`typst` default) and `tools/typst/tool.toml`, invoking `cgsp-typst` (`tools/typst/`, `facts` and `build --plan <file> --out <dir>`). `cgsp-typst` translates the validated `PrintPlan` into Typst source on stdin and runs `typst` (`--ignore-system-fonts --ignore-embedded-fonts --root <plan_dir> --font-path <plan_dir>/fonts --creation-timestamp 0 --pdf-standard 1.7`, with `/TrimBox`/`/BleedBox` stamped for bleed > 0) to produce a deterministic Tagged PDF 1.7 with document language (`/Lang`), figure `/Alt` descriptions, `/PageLabels`, `/Outlines` bookmarks, and embedded fonts sourced exclusively from the plan folder. `fonts/` there holds what the design brings (`cds` 0.4.1 or newer, `cds door --files`) and the order's font inputs; the family that is taken stands first in each list of the plan, and one passed over is told in the adjustments. Where the brand has a logo file for the ground of the pages (`cgs::mark`), the title block draws it in place of the brand's name, with the name as its alternative text and the slogan below it as text: two lines of the body text high, never below the brand's `min-size-mm` unless half the block is too narrow, with its `clear-space` around it. When `typst` or `cgsp-typst` is missing, `cgs` refuses with `unavailable` naming what to install. Unit/pipe tests exercise `LocalTools` stand-ins and `line/engine`, alongside full `cgsp-typst` and `line.sh p` integration tests.
