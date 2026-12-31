---
name: cgsp
description: Make paged print documents (`print.document`) as PDF files with `cds` page/look/brand/tone rules, contracted parts, and `page`/`figure` marks through the root `ToolsPort`.
---

# cgsp: print documents

1. **Look at `works/` first.** Run `cgsp list --store .` and `cgsp find --store . <words>` to see past print documents and `works/<name>/notes.md`. Where derived `cds` entry fields disagree with the person's verbatim `words`, the person's words win.
2. **Code plans; `ToolsPort` (`typst` -> `cgsp-typst`) renders PDF.** Identical orders and descriptions yield identical `PrintPlan` geometry, marks, and deterministic Tagged PDF 1.7 using only fonts and assets staged in the plan folder. Without the configured tool binary or `typst`, `cgsp run` refuses with `unavailable`.

## Kind & borders

| Use `cgsp` (`print.document`) when | Does not belong here |
|---|---|
| Output is a paged PDF for print or reading: books, manuals, formal letters (DIN 5008), multi-column briefs, or typeset reports (`pdf`, `page` and `figure` marks) | Markdown-first reports (`cgsr`), blog posts (`cgsb`), slide decks (`cgsd`), interactive web (`cgsw`, `cgsu`), standalone prose (`cgst`), standalone charts (`cgsg`) |

## Brief, `cds`, parts, and `rough`

- **Schema**: `schema/print.document.brief.json` (`cgsp schema print.document`).
- **Mandatory fields**: `title`, `summary`, `rights` (`holder`, SPDX `license`, `territories`, `audience`), plus at least one entry in `sections` (or `sourceReport` / `sourceReportInput`, or `"rough": true` on the order).
- **`cds` categories (`uses.toml`)**: Pass `entries` (`page`, `look`, `brand`, `outline`, `graphic`, `image`, `tone`). Without entries, `cgsp` uses `cgsp-neutral-light` (A4 portrait, single-sided, 20 mm margins, left-aligned prose, `#FFFFFF` ground, `#0F172A` ink). Unfollowed fields are reported in `notFollowed`.
- **Contracted parts (`make.parts`)**: Attach `textPart` (`text.passage`), `graphicPart` (`graphic.*`), `imagePart` (`image.picture`), or `sourceReport` (finished `report.document`). Pass description names (`entries`), never retellings. Single-part revisions (`order.part`) replace only that part.
- **Rough wholes**: Set `"rough": true` on the order for full page geometry, placeholder sections, and `page` / `figure` marks without spending. Never mark a rough version finished (`latest` stays clean).

## Examples (`brief` payloads)

### Direct multi-section print brief

```json
{
  "title": "Q4 Field Inspection Manual",
  "summary": "Printable pocket guide for pump station checks.",
  "documentKind": "manual",
  "author": "Operations Desk",
  "date": "2026-12-28",
  "reference": "OPS-MAN-04",
  "sections": [
    {
      "id": "intake",
      "title": "Intake checks",
      "paragraphs": [
        "Inspect the strainer housing and record static line pressure before opening the bypass valve."
      ],
      "callouts": [
        { "title": "Safety", "body": "Lock out the main breaker prior to unbolting cover plates.", "tone": "warning" }
      ]
    }
  ],
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```

### Contracting prose and a figure part

```json
{
  "title": "Annual Pump Telemetry Digest",
  "summary": "Typeset print edition with contracted prose and chart.",
  "documentKind": "report",
  "sections": [
    {
      "id": "overview",
      "title": "Annual overview",
      "textPart": {
        "role": "overview-text",
        "brief": { "topic": "Annual pump uptime summary", "audience": "operators", "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" } }
      },
      "figures": [
        {
          "id": "uptime-chart",
          "caption": "Station uptime across four quarters.",
          "width": "span-all",
          "graphicPart": {
            "role": "uptime-chart",
            "kind": "graphic.chart",
            "brief": { "chart": "bar", "title": "Uptime (%)", "takeaway": "All stations above 98%." }
          }
        }
      ]
    }
  ],
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```
