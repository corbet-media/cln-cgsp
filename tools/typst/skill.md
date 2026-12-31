# typst (`cgsp-typst`)

`cgsp-typst` compiles a validated `PrintPlan` (`plan.json`) on Typst's stdin into a deterministic Tagged PDF 1.7 using `typst compile --ignore-system-fonts --ignore-embedded-fonts --root <plan_dir> --font-path <plan_dir>/fonts --creation-timestamp 0 --pdf-standard 1.7 - <pdf>`.

## How it runs

- `cgs` discovers sibling `cgsp-typst` via `ToolsPort` (`CliTools`) or runs `CGSP_TOOL_TYPST` / `CGSP_ENGINE`.
- All font files under `<plan_dir>/fonts` and all asset paths are verified regular non-symlinks before compiling.
- Missing font families in Typst (`typst fonts` preflight or stderr `"unknown font family"`) fail cleanly (`Invalid`); missing `typst` binary refuses with `Unavailable`.

## Traps

1. **Always check `typst`'s stderr for `"unknown font family"`:** Typst prints a warning and exits 0 if a family is missing; `cgsp-typst` fails both before and after compiling if that warning appears.
2. **Never write inside `<plan_dir>`:** Pass the generated Typst document over stdin (`-`) so concurrent builds on read-only plan folders never collide.
3. **Only pass 2-letter ISO 3166-1 alpha-2 `region:` to Typst:** Typst rejects 3-digit UN M.49 subtags such as `es-419`; omit numeric subtags in Typst while keeping the full BCP 47 tag in PDF `/Lang`.
4. **`/TrimBox`, `/BleedBox`, and `footer: none`:** Keep `--pdf-standard 1.7` so `/TrimBox` and `/BleedBox` can be stamped via `/Catalog -> /Pages -> /Kids` without `/ObjStm` compression, and keep `footer: none` with `numbering: "..."` for `/PageLabels` without duplicate bottom folios.
