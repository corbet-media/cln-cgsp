#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use cgs::tools::ToolFacts;
use cgs::{Refusal, Result};
use cgsp::brief::{DocumentKind, MarkRole};
use cgsp::pdf::{catalog_page_ids, slice_indirect_objects, validate_xref};
use cgsp::plan::{
    PDF_MEDIA_TYPE, PT_PER_MM, PlannedBlock, PlannedPage, PrintPlan, ToolMark, ToolResult,
};
use cgsp::style::{GraphicParams, LookParams, PageParams};
use rustix::fs::{CWD, Mode, OFlags, openat};
use rustix::io::Errno;
use serde_json::{Map, json};

const TYPST_BIN_ENV: &str = "TYPST_BIN";
const DETERMINISTIC_CREATION_TS: &str = "0";

struct ResolvedFonts {
    display: String,
    body: String,
    mono: String,
}

/// Finds the Typst CLI binary (`TYPST_BIN` override or `typst` on `PATH`) and reads its version.
pub fn typst_facts() -> Result<ToolFacts> {
    let bin = find_typst_bin()?;
    let out = Command::new(&bin).arg("--version").output().map_err(|e| {
        Refusal::unavailable(format!(
            "typst executable ({}) could not run: {e}. Install typst (`nix shell nixpkgs#typst`).",
            bin.display()
        ))
    })?;
    if !out.status.success() {
        return Err(Refusal::unavailable(format!(
            "typst --version failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let ver_line = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let version = ver_line
        .split_whitespace()
        .nth(1)
        .unwrap_or(ver_line.as_str())
        .to_owned();
    let mut extra = Map::new();
    extra.insert("backend".to_owned(), json!("typst"));
    extra.insert("pdfVersion".to_owned(), json!("1.7"));
    Ok(ToolFacts {
        name: "typst".to_owned(),
        version,
        extra,
    })
}

fn find_typst_bin() -> Result<PathBuf> {
    if let Some(env_bin) = std::env::var_os(TYPST_BIN_ENV).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(env_bin);
        if !path.is_file() {
            return Err(Refusal::unavailable(format!(
                "{TYPST_BIN_ENV} ({}) is missing or not a file: install typst (`nix shell nixpkgs#typst`)",
                path.display()
            )));
        }
        return Ok(path);
    }
    let probe = Command::new("typst").arg("--version").output();
    match probe {
        Ok(o) if o.status.success() => Ok(PathBuf::from("typst")),
        _ => Err(Refusal::unavailable(
            "typst is not installed or not on PATH: install typst (`nix shell nixpkgs#typst`) to build print.document PDFs",
        )),
    }
}

/// Renders a validated [`PrintPlan`] via Typst into `<out_dir>/output.pdf` and `result.json`.
pub fn build(plan: &PrintPlan, plan_dir: &Path, out_dir: &Path) -> Result<()> {
    let typst_bin = find_typst_bin()?;
    validate_plan(plan, plan_dir)?;

    let _fonts_fd = validate_dir_files_nofollow(plan_dir, "fonts")?;
    let fonts_dir = plan_dir.join("fonts");
    let available_fonts = list_plan_fonts(&typst_bin, &fonts_dir)?;

    let look: LookParams = parse_design_section(&plan.design, "look")?;
    let page_params: PageParams = parse_design_section(&plan.design, "page")?;
    let graphic: GraphicParams = parse_design_section(&plan.design, "graphic")?;
    validate_style_enums(&look, &page_params, &graphic)?;
    let language_tag = plan.language.as_deref().or_else(|| {
        plan.design
            .get("tone")
            .and_then(|t| t.get("languageTag"))
            .and_then(|v| v.as_str())
    });

    let fonts = ResolvedFonts {
        display: resolve_font_stack(&look.display_face, &available_fonts, "look.displayFace")?,
        body: resolve_font_stack(&look.body_face, &available_fonts, "look.bodyFace")?,
        mono: resolve_font_stack(&look.mono_face, &available_fonts, "look.monoFace")?,
    };

    std::fs::create_dir_all(out_dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;

    let src = render_typst_source(plan, &look, &page_params, &graphic, language_tag, &fonts);

    // Pipe Typst source on stdin (`-`) so `plan_dir` is never mutated and concurrent builds never clash.
    let pdf_rel = "output.pdf";
    let pdf_path = out_dir.join(pdf_rel);
    let mut child = Command::new(&typst_bin)
        .arg("compile")
        .arg("--ignore-system-fonts")
        .arg("--ignore-embedded-fonts")
        .arg("--root")
        .arg(plan_dir)
        .arg("--font-path")
        .arg(&fonts_dir)
        .arg("--creation-timestamp")
        .arg(DETERMINISTIC_CREATION_TS)
        .arg("--pdf-standard")
        .arg("1.7")
        .arg("-")
        .arg(&pdf_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Refusal::unavailable(format!("failed to invoke typst compile: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(src.as_bytes())
            && e.kind() != std::io::ErrorKind::BrokenPipe
        {
            return Err(Refusal::unavailable(format!(
                "failed writing typst stdin: {e}"
            )));
        }
        drop(stdin);
    }
    let compile = child
        .wait_with_output()
        .map_err(|e| Refusal::unavailable(format!("failed waiting on typst compile: {e}")))?;

    let stderr = String::from_utf8_lossy(&compile.stderr);
    if !compile.status.success() {
        return Err(Refusal::invalid(format!(
            "typst compile failed ({}): {}",
            compile.status,
            stderr.trim()
        )));
    }
    if stderr.contains("unknown font family") {
        return Err(Refusal::invalid(format!(
            "typst reported missing font family instead of silent replacement: {}",
            stderr.trim()
        )));
    }

    if plan.pages.iter().any(|p| p.bleed_mm > 0.0) {
        let raw = std::fs::read(&pdf_path)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", pdf_path.display())))?;
        let stamped = stamp_trim_and_bleed_boxes(&raw, &plan.pages)?;
        std::fs::write(&pdf_path, stamped)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", pdf_path.display())))?;
    }

    let marks = collect_tool_marks(plan);
    let result = ToolResult {
        pdf_path: pdf_rel.to_owned(),
        pdf_media_type: PDF_MEDIA_TYPE.to_owned(),
        marks,
    };
    let result_bytes = serde_json::to_vec_pretty(&result)
        .map_err(|e| Refusal::unavailable(format!("cannot serialize result.json: {e}")))?;
    std::fs::write(out_dir.join("result.json"), result_bytes)
        .map_err(|e| Refusal::unavailable(format!("out/result.json: {e}")))?;

    Ok(())
}

fn parse_design_section<T: serde::de::DeserializeOwned>(
    design: &serde_json::Value,
    key: &str,
) -> Result<T> {
    let section = design
        .get(key)
        .ok_or_else(|| Refusal::invalid(format!("plan.design missing {key:?} section")))?;
    serde_json::from_value(section.clone())
        .map_err(|e| Refusal::invalid(format!("plan.design.{key} invalid: {e}")))
}

fn validate_plan(plan: &PrintPlan, plan_dir: &Path) -> Result<()> {
    if plan.contract != cgs::CONTRACT {
        return Err(Refusal::invalid(format!(
            "plan contract {} != expected {}",
            plan.contract,
            cgs::CONTRACT
        )));
    }
    if plan.kind != "print.document" {
        return Err(Refusal::invalid(format!(
            "cgsp-typst only supports kind \"print.document\", got {:?}",
            plan.kind
        )));
    }
    if plan.pages.is_empty() {
        return Err(Refusal::invalid("print plan contains zero pages"));
    }
    if plan.continuous && plan.pages.len() != 1 {
        return Err(Refusal::invalid(format!(
            "continuous plan must have 1 page, got {}",
            plan.pages.len()
        )));
    }
    for inp in &plan.inputs {
        let _ = open_rel_regular(plan_dir, &inp.path)?;
    }
    for part in &plan.parts {
        if let Some(asset) = &part.asset_path {
            let _ = open_rel_regular(plan_dir, asset)?;
        }
    }
    for pg in &plan.pages {
        if !matches!(
            pg.page_type.as_str(),
            "cover"
                | "title"
                | "front-matter"
                | "opener"
                | "body"
                | "first-page"
                | "appendix"
                | "blank"
        ) {
            return Err(Refusal::invalid(format!(
                "page {} unsupported page_type {:?}",
                pg.page_number, pg.page_type
            )));
        }
        if pg.trim_width_mm <= 0.0 || pg.trim_height_mm <= 0.0 {
            return Err(Refusal::invalid(format!(
                "page {} has non-positive dimensions {}x{} mm",
                pg.page_number, pg.trim_width_mm, pg.trim_height_mm
            )));
        }
        if pg.bleed_mm < 0.0 {
            return Err(Refusal::invalid(format!(
                "page {} has negative bleed {:.2} mm",
                pg.page_number, pg.bleed_mm
            )));
        }
        if let Some(hdr) = &pg.header
            && rule_stroke_pt(&hdr.rule, 0.5).is_err()
        {
            return Err(Refusal::invalid(format!(
                "page {} unsupported header rule {:?}",
                pg.page_number, hdr.rule
            )));
        }
        if let Some(ftr) = &pg.footer
            && rule_stroke_pt(&ftr.rule, 0.5).is_err()
        {
            return Err(Refusal::invalid(format!(
                "page {} unsupported footer rule {:?}",
                pg.page_number, ftr.rule
            )));
        }
        for blk in &pg.blocks {
            match blk {
                PlannedBlock::Heading {
                    level, placement, ..
                } => {
                    if !(1..=6).contains(level) {
                        return Err(Refusal::invalid(format!(
                            "page {} unsupported heading level {level} (expected 1..=6)",
                            pg.page_number
                        )));
                    }
                    if !matches!(
                        placement.as_str(),
                        "inline-block" | "hangline" | "margin-side" | "run-in"
                    ) {
                        return Err(Refusal::invalid(format!(
                            "page {} unsupported heading placement {placement:?}",
                            pg.page_number
                        )));
                    }
                }
                PlannedBlock::Figure {
                    asset_path: Some(asset),
                    ..
                } => {
                    let _ = open_rel_regular(plan_dir, asset)?;
                }
                PlannedBlock::Paragraph { alignment, .. }
                    if !matches!(alignment.as_str(), "left" | "justify" | "centre" | "right") =>
                {
                    return Err(Refusal::invalid(format!(
                        "page {} unsupported paragraph alignment {alignment:?}",
                        pg.page_number
                    )));
                }
                PlannedBlock::Callout { tone: Some(t), .. }
                    if !matches!(
                        t.as_str(),
                        "info" | "success" | "warning" | "danger" | "accent" | "neutral"
                    ) =>
                {
                    return Err(Refusal::invalid(format!(
                        "page {} unsupported callout tone {t:?}",
                        pg.page_number
                    )));
                }
                PlannedBlock::Note { placement, .. }
                    if !matches!(placement.as_str(), "footnote" | "sidenote" | "endnote") =>
                {
                    return Err(Refusal::invalid(format!(
                        "page {} unsupported note placement {placement:?}",
                        pg.page_number
                    )));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn validate_style_enums(
    look: &LookParams,
    page: &PageParams,
    graphic: &GraphicParams,
) -> Result<()> {
    let _ = folio_numbering(&page.page_numbering)?;
    let _ = rule_stroke_pt(&page.column_rule, 0.5)?;
    let _ = dash_pattern(&graphic.dash_style, "graphic.dashStyle")?;
    if !matches!(
        look.border_style.as_str(),
        "solid" | "dashed" | "dotted" | "none"
    ) {
        return Err(Refusal::invalid(format!(
            "unsupported look.borderStyle {:?}",
            look.border_style
        )));
    }
    Ok(())
}

fn list_plan_fonts(typst_bin: &Path, fonts_dir: &Path) -> Result<BTreeSet<String>> {
    let out = Command::new(typst_bin)
        .arg("fonts")
        .arg("--ignore-system-fonts")
        .arg("--ignore-embedded-fonts")
        .arg("--font-path")
        .arg(fonts_dir)
        .output()
        .map_err(|e| Refusal::unavailable(format!("failed to run typst fonts: {e}")))?;
    if !out.status.success() {
        return Err(Refusal::unavailable(format!(
            "typst fonts failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let families: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if families.is_empty() {
        return Err(Refusal::invalid(format!(
            "no fonts found inside plan folder {}",
            fonts_dir.display()
        )));
    }
    Ok(families)
}

fn resolve_font_stack(
    stack: &[String],
    available: &BTreeSet<String>,
    field: &str,
) -> Result<String> {
    if stack.is_empty() {
        return Err(Refusal::invalid(format!("{field} font stack is empty")));
    }
    for entry in stack {
        let trimmed = entry.trim();
        if let Some(exact) = available
            .iter()
            .find(|avail| avail.eq_ignore_ascii_case(trimmed))
        {
            return Ok(exact.clone());
        }
        let generic_target = match trimmed.to_ascii_lowercase().as_str() {
            "sans-serif" | "sansserif" | "ui-sans-serif" | "system-ui" => Some("Noto Sans"),
            "serif" | "ui-serif" => Some("Noto Serif"),
            "monospace" | "ui-monospace" => Some("Noto Sans Mono"),
            _ => None,
        };
        if let Some(target) = generic_target
            && let Some(exact) = available
                .iter()
                .find(|avail| avail.eq_ignore_ascii_case(target))
        {
            return Ok(exact.clone());
        }
    }
    Err(Refusal::invalid(format!(
        "{field} font family not present in plan fonts folder: requested {:?}, available {:?}",
        stack, available
    )))
}

fn typst_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => {}
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn typst_quote(s: &str) -> String {
    format!("\"{}\"", typst_escape(s))
}

fn typst_text(s: &str) -> String {
    format!("#({})", typst_quote(s))
}

fn folio_numbering(folio: &str) -> Result<Option<&'static str>> {
    match folio {
        "arabic" | "page-of-total" => Ok(Some("1")),
        "roman-lower" => Ok(Some("i")),
        "roman-upper" => Ok(Some("I")),
        "alpha-lower" => Ok(Some("a")),
        "alpha-upper" => Ok(Some("A")),
        "none" => Ok(None),
        other => Err(Refusal::invalid(format!(
            "unsupported page.pageNumbering {other:?}"
        ))),
    }
}

fn doc_kind_label(kind: DocumentKind) -> &'static str {
    match kind {
        DocumentKind::Book => "book",
        DocumentKind::Report => "report",
        DocumentKind::Article => "article",
        DocumentKind::Letter => "letter",
        DocumentKind::Manual => "manual",
        DocumentKind::Brief => "brief",
    }
}

/// Parses BCP 47 primary language and optional ISO 3166-1 alpha-2 region (including after a script
/// subtag such as `zh-Hans-CN`). Numeric UN M.49 regions like `es-419` are omitted from `region`
/// because Typst requires two-letter ISO 3166-1 alpha-2 region codes.
fn split_lang_region(tag: Option<&str>) -> (&str, Option<&str>) {
    let Some(raw) = tag.map(str::trim).filter(|s| !s.is_empty()) else {
        return ("en", None);
    };
    let mut parts = raw.split('-');
    let lang = parts.next().unwrap_or("en");
    let region = parts.find(|sub| sub.len() == 2 && sub.chars().all(|c| c.is_ascii_alphabetic()));
    (lang, region)
}

fn typst_weight(w: f64, fallback: f64) -> u32 {
    let eff = if w >= 1.0 { w } else { fallback };
    (eff.round() as i64).clamp(100, 900) as u32
}

fn rule_stroke_pt(rule: &str, base_pt: f64) -> Result<Option<f64>> {
    match rule {
        "none" => Ok(None),
        "hairline" => Ok(Some((base_pt * 0.5).max(0.25))),
        "thin" => Ok(Some(base_pt.max(0.35))),
        "medium" => Ok(Some((base_pt * 1.6).max(0.8))),
        "thick" => Ok(Some((base_pt * 2.5).max(1.5))),
        "double" => Ok(Some((base_pt * 0.65).max(0.35))),
        other => Err(Refusal::invalid(format!(
            "unsupported rule style {other:?}"
        ))),
    }
}

fn dash_pattern(style: &str, field: &str) -> Result<Option<&'static str>> {
    match style {
        "solid" | "none" => Ok(None),
        "dashed" => Ok(Some("\"dashed\"")),
        "dotted" => Ok(Some("\"dotted\"")),
        "dash-dot" => Ok(Some("\"dash-dotted\"")),
        other => Err(Refusal::invalid(format!("unsupported {field} {other:?}"))),
    }
}

fn render_typst_source(
    plan: &PrintPlan,
    look: &LookParams,
    page_params: &PageParams,
    graphic: &GraphicParams,
    language_tag: Option<&str>,
    fonts: &ResolvedFonts,
) -> String {
    let mut out = String::with_capacity(8192);
    let mut keywords: Vec<String> = vec![doc_kind_label(plan.document_kind).to_owned()];
    if plan.rough {
        keywords.push("rough".to_owned());
    }
    if let Some(r) = &plan.reference {
        keywords.push(format!("ref:{r}"));
    }
    if let Some(c) = &plan.copyright {
        keywords.push(format!("copyright:{c}"));
    }
    if let Some(c) = &plan.contact {
        keywords.push(format!("contact:{c}"));
    }
    if let Some(r) = &plan.recipient {
        keywords.push(format!("recipient:{r}"));
    }
    for w in &plan.words {
        keywords.push(w.clone());
    }
    let kw_list = keywords
        .iter()
        .map(|k| typst_quote(k))
        .collect::<Vec<_>>()
        .join(", ");
    let author_expr = plan
        .author
        .as_deref()
        .map(typst_quote)
        .unwrap_or_else(|| "()".to_owned());

    let _ = writeln!(
        out,
        "#set document(\n  title: {},\n  author: {},\n  description: {},\n  keywords: ({},),\n  date: none,\n)",
        typst_quote(&plan.title),
        author_expr,
        typst_quote(&plan.summary),
        kw_list
    );

    let (lang, region) = split_lang_region(language_tag);
    let region_arg = region
        .map(|r| format!(", region: {}", typst_quote(r)))
        .unwrap_or_default();
    let body_pt = look.body_pt();
    let _ = writeln!(
        out,
        "#set text(lang: {}{region_arg}, font: {}, size: {body_pt:.2}pt, fill: rgb({}))",
        typst_quote(lang),
        typst_quote(&fonts.body),
        typst_quote(&look.ink),
    );
    let _ = writeln!(
        out,
        "#show raw: set text(font: {})",
        typst_quote(&fonts.mono)
    );

    let needs_explicit_fill =
        look.polarity == "dark" || !look.ground.eq_ignore_ascii_case("#FFFFFF");

    for (idx, pg) in plan.pages.iter().enumerate() {
        let media_w = pg.trim_width_mm + 2.0 * pg.bleed_mm;
        let media_h = pg.trim_height_mm + 2.0 * pg.bleed_mm;
        let fill_expr = if pg.page_type != "blank" && needs_explicit_fill {
            format!("rgb({})", typst_quote(&look.ground))
        } else {
            "none".to_owned()
        };
        let numbering_expr = if pg.page_type != "blank" && pg.page_type != "cover" {
            folio_numbering(&page_params.page_numbering)
                .ok()
                .flatten()
                .map(typst_quote)
                .unwrap_or_else(|| "none".to_owned())
        } else {
            "none".to_owned()
        };

        let _ = writeln!(
            out,
            "#page(\n  width: {media_w:.3}mm,\n  height: {media_h:.3}mm,\n  margin: 0pt,\n  header: none,\n  footer: none,\n  fill: {fill_expr},\n  numbering: {numbering_expr},\n)["
        );

        // Emit plan metadata marker inside page 1 so outline_plan stays traceable without an extra page.
        if idx == 0 && !plan.outline_plan.is_empty() {
            let secs = plan
                .outline_plan
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(
                out,
                "#metadata({})",
                typst_quote(&format!("outline:{secs}"))
            );
        }

        if pg.page_type != "blank" {
            emit_page_body(&mut out, pg, plan, look, page_params, graphic, fonts);
        }

        out.push_str("]\n");
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn emit_page_body(
    out: &mut String,
    pg: &PlannedPage,
    plan: &PrintPlan,
    look: &LookParams,
    page_params: &PageParams,
    graphic: &GraphicParams,
    fonts: &ResolvedFonts,
) {
    let ox = pg.bleed_mm;
    let oy = pg.bleed_mm;
    let body_pt = look.body_pt();
    let furn_pt = (body_pt * 0.85).max(7.5);
    let cap_pt = (body_pt * 0.90).max(8.0);
    let note_pt = (body_pt * 0.85).max(7.5);
    let stroke_base_pt = (graphic.stroke_width_px * (72.0 / 96.0)).max(0.25);
    let border_pt = (look.border_width_px * (72.0 / 96.0)).max(0.0);
    let div_dash = dash_pattern(&graphic.dash_style, "graphic.dashStyle")
        .ok()
        .flatten();
    let border_dash = dash_pattern(&look.border_style, "look.borderStyle")
        .ok()
        .flatten();

    // Place `[ROUGH]` badge below the Title headline (or top body corner) so it neither violates
    // opener_sinkage nor overlaps a long title.
    if plan.rough && pg.page_number == 1 {
        let title_badge_y = pg.blocks.iter().find_map(|b| match b {
            PlannedBlock::Title {
                y_mm, height_mm, ..
            } => Some((*y_mm + (*height_mm - 3.5).max(6.5)).min(*y_mm + *height_mm)),
            _ => None,
        });
        let first_block_y = pg
            .blocks
            .iter()
            .map(|b| match b {
                PlannedBlock::Title { y_mm, .. }
                | PlannedBlock::Heading { y_mm, .. }
                | PlannedBlock::Paragraph { y_mm, .. }
                | PlannedBlock::Figure { y_mm, .. }
                | PlannedBlock::Table { y_mm, .. }
                | PlannedBlock::Callout { y_mm, .. }
                | PlannedBlock::Note { y_mm, .. } => *y_mm,
            })
            .fold(f64::INFINITY, f64::min);
        let ry = oy
            + title_badge_y.unwrap_or_else(|| {
                if first_block_y.is_finite() {
                    first_block_y
                } else {
                    pg.body_y_mm
                }
            });
        let _ = writeln!(
            out,
            "#place(top + left, dx: {:.3}mm, dy: {ry:.3}mm)[#box(width: {:.3}mm)[#align(right)[#text(font: {}, size: 7.5pt, fill: rgb({}))[ROUGH]]]]",
            ox + pg.body_x_mm,
            pg.body_width_mm,
            typst_quote(&fonts.mono),
            typst_quote(&look.ink_muted),
        );
    }

    // Fold marks along left trim edge.
    for fm in &pg.fold_marks {
        let _ = writeln!(
            out,
            "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#line(length: 5mm, stroke: {stroke_base_pt:.2}pt + rgb({}))]",
            ox + 2.0,
            oy + fm.y_mm,
            typst_quote(&look.rule),
        );
    }

    // Running header & rule.
    if let Some(hdr) = &pg.header {
        let base_mm = (pg.margin_top_mm * 0.55).max(5.0);
        let top_mm = (base_mm - (furn_pt * 0.72 / PT_PER_MM)).max(1.5);
        emit_furniture_band(
            out,
            ox + pg.body_x_mm,
            oy + top_mm,
            pg.body_width_mm,
            hdr,
            furn_pt,
            &look.ink_muted,
            fonts,
        );
        emit_horiz_rule(
            out,
            ox + pg.body_x_mm,
            oy + (pg.margin_top_mm - 2.0).max(8.0),
            pg.body_width_mm,
            &hdr.rule,
            stroke_base_pt,
            &look.rule,
            div_dash,
        );
    }

    // Running footer & rule.
    if let Some(ftr) = &pg.footer {
        let base_mm = pg.trim_height_mm - (pg.margin_bottom_mm * 0.45).max(5.0);
        let top_mm = (base_mm - (furn_pt * 0.72 / PT_PER_MM))
            .max(pg.trim_height_mm - pg.margin_bottom_mm + 2.5);
        emit_furniture_band(
            out,
            ox + pg.body_x_mm,
            oy + top_mm,
            pg.body_width_mm,
            ftr,
            furn_pt,
            &look.ink_muted,
            fonts,
        );
        emit_horiz_rule(
            out,
            ox + pg.body_x_mm,
            oy + pg.trim_height_mm - pg.margin_bottom_mm + 2.0,
            pg.body_width_mm,
            &ftr.rule,
            stroke_base_pt,
            &look.rule,
            div_dash,
        );
    }

    // Multi-column rules clipped cleanly to unobstructed multi-column prose spans.
    if pg.columns.len() > 1 && page_params.column_rule != "none" {
        let col_bands = unobstructed_column_rule_spans(pg);
        if let Ok(Some(stroke_pt)) = rule_stroke_pt(&page_params.column_rule, stroke_base_pt) {
            let stroke = stroke_spec(&look.rule, stroke_pt, div_dash);
            for (y_a, y_b) in col_bands {
                let seg_len = y_b - y_a;
                for pair in pg.columns.windows(2) {
                    let mid_x = (pair[0].x_mm + pair[0].width_mm + pair[1].x_mm) * 0.5;
                    if page_params.column_rule == "double" {
                        for delta_mm in [-0.45_f64, 0.45_f64] {
                            let _ = writeln!(
                                out,
                                "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#line(angle: 90deg, length: {seg_len:.3}mm, stroke: {stroke})]",
                                ox + mid_x + delta_mm,
                                oy + y_a,
                            );
                        }
                    } else {
                        let _ = writeln!(
                            out,
                            "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#line(angle: 90deg, length: {seg_len:.3}mm, stroke: {stroke})]",
                            ox + mid_x,
                            oy + y_a,
                        );
                    }
                }
            }
        }
    }

    let dash = div_dash;

    for blk in &pg.blocks {
        match blk {
            PlannedBlock::Title {
                title,
                subtitle,
                author,
                date,
                brand_name,
                brand_slogan,
                logo,
                x_mm,
                y_mm,
                width_mm,
                font_pt,
                weight,
                tracking_em,
                ..
            } => {
                let w = typst_weight(*weight, look.weight_display);
                let _ = write!(
                    out,
                    "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#stack(dir: ttb, spacing: 6.5pt,\n  text(font: {}, size: {font_pt:.2}pt, weight: {w}, tracking: {tracking_em:.3}em, fill: rgb({}))[{}]",
                    ox + x_mm,
                    oy + y_mm,
                    typst_quote(&fonts.display),
                    typst_quote(&look.ink),
                    typst_text(title),
                );
                if let Some(sub) = subtitle {
                    let _ = write!(
                        out,
                        ",\n  text(font: {}, size: {:.2}pt, fill: rgb({}))[{}]",
                        typst_quote(&fonts.body),
                        body_pt + 1.0,
                        typst_quote(&look.ink_muted),
                        typst_text(sub),
                    );
                }
                if let Some(logo) = logo {
                    let _ = write!(
                        out,
                        ",\n  pad(top: {pad:.3}mm, bottom: {pad:.3}mm, image({}, width: {:.3}mm, height: {:.3}mm, fit: \"contain\", alt: {}))",
                        typst_quote(&format!("/{}", logo.asset_path)),
                        logo.width_mm,
                        logo.height_mm,
                        typst_quote(&logo.alt),
                        pad = logo.pad_mm,
                    );
                }
                if let Some(bn) = brand_name {
                    let line = match brand_slogan {
                        Some(sl) => format!("{bn} - {sl}"),
                        None => bn.clone(),
                    };
                    let _ = write!(
                        out,
                        ",\n  text(font: {}, size: {body_pt:.2}pt, weight: 700, fill: rgb({}))[{}]",
                        typst_quote(&fonts.display),
                        typst_quote(&look.accent_text),
                        typst_text(&line),
                    );
                } else if let Some(sl) = brand_slogan {
                    let _ = write!(
                        out,
                        ",\n  text(font: {}, size: {body_pt:.2}pt, fill: rgb({}))[{}]",
                        typst_quote(&fonts.body),
                        typst_quote(&look.accent_text),
                        typst_text(sl),
                    );
                }
                let byline: Option<String> = match (author, date) {
                    (Some(a), Some(d)) => Some(format!("{a} — {d}")),
                    (Some(a), None) => Some(a.clone()),
                    (None, Some(d)) => Some(d.clone()),
                    (None, None) => None,
                };
                if let Some(bl) = byline {
                    let _ = write!(
                        out,
                        ",\n  text(font: {}, size: {body_pt:.2}pt, fill: rgb({}))[{}]",
                        typst_quote(&fonts.body),
                        typst_quote(&look.ink_muted),
                        typst_text(&bl),
                    );
                }
                out.push_str("\n)]]\n");
            }
            PlannedBlock::Heading {
                section_id: _,
                level,
                text,
                placement: _,
                x_mm,
                y_mm,
                width_mm,
                font_pt,
                weight,
                tracking_em,
                ..
            } => {
                let w = typst_weight(*weight, look.weight_display);
                let _ = writeln!(
                    out,
                    "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#show heading: it => {{ set text(font: {}, size: {font_pt:.2}pt, weight: {w}, tracking: {tracking_em:.3}em, fill: rgb({})); it.body }}\n#heading(level: {level}, outlined: true)[{}]]]",
                    ox + x_mm,
                    oy + y_mm,
                    typst_quote(&fonts.display),
                    typst_quote(&look.ink),
                    typst_text(text),
                );
            }
            PlannedBlock::Paragraph {
                lines,
                indent_mm,
                x_mm,
                y_mm,
                width_mm,
                font_pt,
                leading_pt,
                alignment,
                weight,
                ..
            } => {
                let line_mm = leading_pt / PT_PER_MM;
                let w = typst_weight(*weight, look.weight_body);
                for (li, line) in lines.iter().enumerate() {
                    let line_indent = if li == 0 { *indent_mm } else { 0.0 };
                    let lx = ox + x_mm + line_indent;
                    let ly = oy + y_mm + (li as f64) * line_mm;
                    let avail_w = (width_mm - line_indent).max(5.0);
                    let justify_tail = if alignment == "justify" && li + 1 < lines.len() {
                        "#linebreak(justify: true)"
                    } else {
                        ""
                    };
                    let styled = format!(
                        "#text(font: {}, size: {font_pt:.2}pt, weight: {w}, fill: rgb({}))[{}]{justify_tail}",
                        typst_quote(&fonts.body),
                        typst_quote(&look.ink),
                        typst_text(line),
                    );
                    let inner = match alignment.as_str() {
                        "right" => format!("#box(width: {avail_w:.3}mm)[#align(right)[{styled}]]"),
                        "centre" => {
                            format!("#box(width: {avail_w:.3}mm)[#align(center)[{styled}]]")
                        }
                        "justify" if li + 1 < lines.len() => {
                            format!("#box(width: {avail_w:.3}mm)[{styled}]")
                        }
                        _ => styled,
                    };
                    let _ = writeln!(
                        out,
                        "#place(top + left, dx: {lx:.3}mm, dy: {ly:.3}mm)[{inner}]"
                    );
                }
            }
            PlannedBlock::Figure {
                caption,
                alt,
                asset_path,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
                ..
            } => {
                let img_h = (height_mm - 7.0).max(8.0);
                let alt_text = alt.as_deref().unwrap_or(caption.as_str());
                let box_stroke = stroke_spec(&look.rule, stroke_base_pt, dash);
                let visual = if let Some(rel) = asset_path {
                    format!(
                        "box(width: {width_mm:.3}mm, height: {img_h:.3}mm, stroke: {box_stroke})[#align(center + horizon)[#image({}, width: {width_mm:.3}mm, height: {img_h:.3}mm, fit: \"contain\", alt: {})]]",
                        typst_quote(&format!("/{rel}")),
                        typst_quote(alt_text),
                    )
                } else {
                    format!(
                        "box(width: {width_mm:.3}mm, height: {img_h:.3}mm, fill: rgb({}), stroke: {box_stroke}, inset: 2mm)[#align(center + horizon)[#text(font: {}, size: {cap_pt:.2}pt, fill: rgb({}))[Figure]]]",
                        typst_quote(&look.surface),
                        typst_quote(&fonts.body),
                        typst_quote(&look.ink),
                    )
                };
                let _ = writeln!(
                    out,
                    "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#figure(\n  {visual},\n  alt: {},\n  supplement: none,\n  numbering: none,\n  gap: 2.0mm,\n  caption: text(font: {}, size: {cap_pt:.2}pt, fill: rgb({}))[{}],\n)]]",
                    ox + x_mm,
                    oy + y_mm,
                    typst_quote(alt_text),
                    typst_quote(&fonts.body),
                    typst_quote(&look.ink),
                    typst_text(caption),
                );
            }
            PlannedBlock::Table {
                caption,
                headers,
                rows,
                x_mm,
                y_mm,
                width_mm,
                ..
            } => {
                let ncols = headers.len().max(1);
                let col_spec = (0..ncols).map(|_| "1fr").collect::<Vec<_>>().join(", ");
                let tbl_pad_mm = (look.space_step_pt(0, 0.5) / PT_PER_MM).clamp(1.0, 2.5);
                let tbl_stroke = if look.border_style == "none" || border_pt <= 0.01 {
                    "none".to_owned()
                } else {
                    stroke_spec(&look.border, border_pt.max(0.3), border_dash)
                };
                let mut cells = String::new();
                for h in headers {
                    let _ = write!(
                        cells,
                        "\n  table.cell(fill: rgb({}))[#text(font: {}, size: {cap_pt:.2}pt, weight: 700, fill: rgb({}))[{}]],",
                        typst_quote(&look.surface),
                        typst_quote(&fonts.display),
                        typst_quote(&look.ink),
                        typst_text(h),
                    );
                }
                for (ri, r) in rows.iter().enumerate() {
                    let row_fill = if ri % 2 == 1 {
                        &look.surface_alt
                    } else {
                        &look.ground
                    };
                    for c_idx in 0..ncols {
                        let cell_txt = r.get(c_idx).map(String::as_str).unwrap_or("");
                        let _ = write!(
                            cells,
                            "\n  table.cell(fill: rgb({}))[#text(font: {}, size: {cap_pt:.2}pt, fill: rgb({}))[{}]],",
                            typst_quote(row_fill),
                            typst_quote(&fonts.body),
                            typst_quote(&look.ink),
                            typst_text(cell_txt),
                        );
                    }
                }
                let tbl = format!(
                    "table(columns: ({col_spec}), inset: {tbl_pad_mm:.2}mm, stroke: {tbl_stroke},{cells}\n)",
                );
                if let Some(cap) = caption {
                    let _ = writeln!(
                        out,
                        "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#figure(\n  {tbl},\n  kind: table,\n  supplement: none,\n  numbering: none,\n  gap: 1.5mm,\n  caption: text(font: {}, size: {cap_pt:.2}pt, fill: rgb({}))[{}],\n)]]",
                        ox + x_mm,
                        oy + y_mm,
                        typst_quote(&fonts.body),
                        typst_quote(&look.ink),
                        typst_text(cap),
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#{tbl}]]",
                        ox + x_mm,
                        oy + y_mm,
                    );
                }
            }
            PlannedBlock::Callout {
                title,
                body,
                tone: callout_tone,
                x_mm,
                y_mm,
                width_mm,
                height_mm,
                ..
            } => {
                let (fill_hex, text_hex, stripe_hex) = match callout_tone.as_deref() {
                    Some("info") => (&look.surface, &look.ink, &look.info),
                    Some("success") => (&look.surface, &look.ink, &look.success),
                    Some("warning") => (&look.surface, &look.ink, &look.warning),
                    Some("danger") => (&look.surface, &look.ink, &look.danger),
                    Some("accent") => (&look.accent, &look.accent_ink, &look.accent_ink),
                    _ => (&look.surface, &look.ink, &look.accent_mark),
                };
                let radius_pt = (look.radius_px * 0.75).max(0.0);
                let cal_pad_mm = (look.space_step_pt(1, 1.0) / PT_PER_MM).clamp(1.5, 4.5);
                let label = match title {
                    Some(t) => format!("{t}: {body}"),
                    None => body.clone(),
                };
                let rest_stroke = if look.border_style == "none" || border_pt <= 0.01 {
                    "none".to_owned()
                } else {
                    stroke_spec(&look.border, border_pt.max(0.3), border_dash)
                };
                let left_pt = border_pt.max(2.0);
                let _ = writeln!(
                    out,
                    "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#block(width: {width_mm:.3}mm, height: {height_mm:.3}mm, fill: rgb({}), stroke: (left: {left_pt:.2}pt + rgb({}), rest: {rest_stroke}), radius: {radius_pt:.2}pt, inset: {cal_pad_mm:.2}mm)[#text(font: {}, size: {cap_pt:.2}pt, fill: rgb({}))[{}]]]",
                    ox + x_mm,
                    oy + y_mm,
                    typst_quote(fill_hex),
                    typst_quote(stripe_hex),
                    typst_quote(&fonts.body),
                    typst_quote(text_hex),
                    typst_text(&label),
                );
            }
            PlannedBlock::Note {
                note_id,
                placement,
                text,
                x_mm,
                y_mm,
                width_mm,
                ..
            } => {
                if placement == "footnote" {
                    let rule_w = (width_mm * 0.35).max(15.0);
                    let stroke =
                        stroke_spec(&look.rule, (stroke_base_pt * 0.65).max(0.3), div_dash);
                    let _ = writeln!(
                        out,
                        "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#line(length: {rule_w:.3}mm, stroke: {stroke})]",
                        ox + x_mm,
                        oy + y_mm,
                    );
                }
                let txt_y = if placement == "footnote" {
                    y_mm + 2.2
                } else {
                    *y_mm
                };
                let _ = writeln!(
                    out,
                    "#place(top + left, dx: {:.3}mm, dy: {:.3}mm)[#box(width: {width_mm:.3}mm)[#text(font: {}, size: {note_pt:.2}pt, fill: rgb({}))[{}]]]",
                    ox + x_mm,
                    oy + txt_y,
                    typst_quote(&fonts.body),
                    typst_quote(&look.ink_muted),
                    typst_text(&format!("[{note_id}] {text}")),
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_furniture_band(
    out: &mut String,
    dx_mm: f64,
    dy_mm: f64,
    width_mm: f64,
    rf: &cgsp::plan::RunningFurniture,
    pt: f64,
    ink: &str,
    fonts: &ResolvedFonts,
) {
    if let Some(left) = &rf.left_text {
        let _ = writeln!(
            out,
            "#place(top + left, dx: {dx_mm:.3}mm, dy: {dy_mm:.3}mm)[#text(font: {}, size: {pt:.2}pt, fill: rgb({}))[{}]]",
            typst_quote(&fonts.body),
            typst_quote(ink),
            typst_text(left),
        );
    }
    if let Some(centre) = &rf.centre_text {
        let _ = writeln!(
            out,
            "#place(top + left, dx: {dx_mm:.3}mm, dy: {dy_mm:.3}mm)[#box(width: {width_mm:.3}mm)[#align(center)[#text(font: {}, size: {pt:.2}pt, fill: rgb({}))[{}]]]]",
            typst_quote(&fonts.body),
            typst_quote(ink),
            typst_text(centre),
        );
    }
    if let Some(right) = &rf.right_text {
        let _ = writeln!(
            out,
            "#place(top + left, dx: {dx_mm:.3}mm, dy: {dy_mm:.3}mm)[#box(width: {width_mm:.3}mm)[#align(right)[#text(font: {}, size: {pt:.2}pt, fill: rgb({}))[{}]]]]",
            typst_quote(&fonts.body),
            typst_quote(ink),
            typst_text(right),
        );
    }
}

fn stroke_spec(paint_hex: &str, pt: f64, dash: Option<&str>) -> String {
    if let Some(d) = dash {
        format!(
            "(paint: rgb({}), thickness: {pt:.2}pt, dash: {d})",
            typst_quote(paint_hex)
        )
    } else {
        format!("{pt:.2}pt + rgb({})", typst_quote(paint_hex))
    }
}

/// Computes open vertical intervals where multi-column rules may run without crossing full-width
/// blocks (`Title`, `Table`, `span-all`/`full-bleed`/`spread` `Figure`, or `footnote`).
fn unobstructed_column_rule_spans(pg: &PlannedPage) -> Vec<(f64, f64)> {
    let mut para_min = f64::INFINITY;
    let mut para_max = f64::NEG_INFINITY;
    let mut blockers: Vec<(f64, f64)> = Vec::new();
    for blk in &pg.blocks {
        match blk {
            PlannedBlock::Paragraph {
                y_mm, height_mm, ..
            } => {
                para_min = para_min.min(*y_mm);
                para_max = para_max.max(*y_mm + *height_mm);
            }
            PlannedBlock::Title {
                y_mm, height_mm, ..
            } => {
                blockers.push((*y_mm, *y_mm + *height_mm + 2.0));
            }
            PlannedBlock::Table {
                y_mm, height_mm, ..
            } => {
                blockers.push((*y_mm - 1.5, *y_mm + *height_mm + 1.5));
            }
            PlannedBlock::Figure {
                y_mm,
                height_mm,
                width_mm,
                ..
            } if *width_mm >= pg.body_width_mm * 0.85 => {
                blockers.push((*y_mm - 1.5, *y_mm + *height_mm + 1.5));
            }
            PlannedBlock::Note {
                placement,
                y_mm,
                height_mm,
                ..
            } if placement == "footnote" => {
                blockers.push((*y_mm - 1.5, *y_mm + *height_mm + 1.5));
            }
            _ => {}
        }
    }
    if !para_min.is_finite() {
        return Vec::new();
    }
    let mut intervals = vec![(pg.body_y_mm, pg.body_y_mm + pg.body_height_mm)];
    for (ba, bb) in blockers {
        let mut next = Vec::new();
        for (ia, ib) in intervals {
            if bb <= ia || ba >= ib {
                next.push((ia, ib));
            } else {
                if ba > ia {
                    next.push((ia, ba));
                }
                if bb < ib {
                    next.push((bb, ib));
                }
            }
        }
        intervals = next;
    }
    intervals
        .into_iter()
        .map(|(a, b)| (a.max(para_min), b.min(para_max)))
        .filter(|(a, b)| (*b - *a) >= 10.5)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn emit_horiz_rule(
    out: &mut String,
    dx_mm: f64,
    dy_mm: f64,
    width_mm: f64,
    rule: &str,
    default_pt: f64,
    rule_hex: &str,
    dash: Option<&str>,
) {
    let Ok(Some(thickness)) = rule_stroke_pt(rule, default_pt) else {
        return;
    };
    let stroke = stroke_spec(rule_hex, thickness, dash);
    if rule == "double" {
        for off_mm in [-0.35_f64, 0.35_f64] {
            let _ = writeln!(
                out,
                "#place(top + left, dx: {dx_mm:.3}mm, dy: {:.3}mm)[#line(length: {width_mm:.3}mm, stroke: {stroke})]",
                dy_mm + off_mm,
            );
        }
    } else {
        let _ = writeln!(
            out,
            "#place(top + left, dx: {dx_mm:.3}mm, dy: {dy_mm:.3}mm)[#line(length: {width_mm:.3}mm, stroke: {stroke})]",
        );
    }
}

fn collect_tool_marks(plan: &PrintPlan) -> Vec<ToolMark> {
    let total_pages = plan.pages.len().max(1) as u64;
    let mut marks = vec![ToolMark {
        id: "page".to_owned(),
        role: MarkRole::Page,
        page: 1,
        x_mm: None,
        y_mm: None,
        width_mm: None,
        height_mm: None,
        length: Some(total_pages),
        words: Some(format!("{total_pages} page(s)")),
    }];
    for pg in &plan.pages {
        for blk in &pg.blocks {
            match blk {
                PlannedBlock::Heading {
                    section_id,
                    text,
                    x_mm,
                    y_mm,
                    ..
                } => marks.push(ToolMark {
                    id: format!("page:{section_id}"),
                    role: MarkRole::Page,
                    page: pg.page_number,
                    x_mm: Some(*x_mm),
                    y_mm: Some(*y_mm),
                    width_mm: None,
                    height_mm: None,
                    length: Some(1),
                    words: Some(text.clone()),
                }),
                PlannedBlock::Figure {
                    figure_id,
                    caption,
                    x_mm,
                    y_mm,
                    width_mm,
                    height_mm,
                    ..
                } => marks.push(ToolMark {
                    id: format!("figure:{figure_id}"),
                    role: MarkRole::Figure,
                    page: pg.page_number,
                    x_mm: Some(*x_mm),
                    y_mm: Some(*y_mm),
                    width_mm: Some(*width_mm),
                    height_mm: Some(*height_mm),
                    length: Some(1),
                    words: Some(caption.clone()),
                }),
                _ => {}
            }
        }
    }
    marks
}

fn clean_rel_components<'a>(rel: &'a str, what: &str) -> Result<Vec<&'a std::ffi::OsStr>> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() || rel.trim().is_empty() {
        return Err(Refusal::conflict(format!(
            "{what} {rel:?} must be a clean relative path"
        )));
    }
    let parts: Vec<&std::ffi::OsStr> = rel_path
        .components()
        .map(|c| match c {
            std::path::Component::Normal(p) => Ok(p),
            _ => Err(Refusal::conflict(format!(
                "{what} {rel:?} must not use `.`, `..`, or prefixes"
            ))),
        })
        .collect::<Result<_>>()?;
    if parts.is_empty() {
        return Err(Refusal::conflict(format!(
            "{what} {rel:?} must be a clean relative path"
        )));
    }
    Ok(parts)
}

fn open_base_dir_nofollow(base: &Path) -> Result<rustix::fd::OwnedFd> {
    let dir_flags =
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    openat(CWD, base, dir_flags, Mode::empty()).map_err(|e| {
        if e == Errno::LOOP || e == Errno::NOTDIR {
            Refusal::conflict(format!(
                "{}: base directory is a symlink or not a directory",
                base.display()
            ))
        } else {
            Refusal::unavailable(format!("{}: {e}", base.display()))
        }
    })
}

fn open_rel_regular(base: &Path, rel: &str) -> Result<std::fs::File> {
    let parts = clean_rel_components(rel, "relative path")?;
    let mut dir_fd = open_base_dir_nofollow(base)?;
    let dir_flags =
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;

    for comp in &parts[..parts.len() - 1] {
        dir_fd = openat(&dir_fd, *comp, dir_flags, Mode::empty()).map_err(|e| {
            if e == Errno::LOOP || e == Errno::NOTDIR {
                Refusal::conflict(format!(
                    "path {rel:?} traverses a symbolic link or non-directory"
                ))
            } else {
                Refusal::invalid(format!("path {rel:?}: {e}"))
            }
        })?;
    }

    let leaf = parts[parts.len() - 1];
    let leaf_flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let leaf_fd = openat(&dir_fd, leaf, leaf_flags, Mode::empty()).map_err(|e| {
        if e == Errno::LOOP {
            Refusal::conflict(format!("path {rel:?} follows a symbolic link"))
        } else {
            Refusal::invalid(format!("path {rel:?}: {e}"))
        }
    })?;

    let file = std::fs::File::from(leaf_fd);
    let meta = file
        .metadata()
        .map_err(|e| Refusal::invalid(format!("path {rel:?}: {e}")))?;
    if !meta.file_type().is_file() {
        return Err(Refusal::conflict(format!(
            "path {rel:?} is not an ordinary file"
        )));
    }
    Ok(file)
}

fn validate_dir_files_nofollow(base: &Path, rel_dir: &str) -> Result<rustix::fd::OwnedFd> {
    let parts = clean_rel_components(rel_dir, "directory path")?;
    let mut dir_fd = open_base_dir_nofollow(base)?;
    let dir_flags =
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;

    for comp in &parts {
        dir_fd = openat(&dir_fd, *comp, dir_flags, Mode::empty()).map_err(|e| {
            if e == Errno::LOOP || e == Errno::NOTDIR {
                Refusal::conflict(format!(
                    "directory {rel_dir:?} traverses a symbolic link or non-directory"
                ))
            } else {
                Refusal::invalid(format!("directory {rel_dir:?}: {e}"))
            }
        })?;
    }

    let rd = std::fs::read_dir(base.join(rel_dir))
        .map_err(|e| Refusal::invalid(format!("directory {rel_dir:?}: {e}")))?;
    let leaf_flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    for entry in rd {
        let entry = entry.map_err(|e| Refusal::invalid(format!("directory {rel_dir:?}: {e}")))?;
        let name = entry.file_name();
        let fd = openat(&dir_fd, name.as_os_str(), leaf_flags, Mode::empty()).map_err(|e| {
            if e == Errno::LOOP {
                Refusal::conflict(format!(
                    "{rel_dir}/{} follows a symbolic link",
                    name.to_string_lossy()
                ))
            } else {
                Refusal::invalid(format!("{rel_dir}/{}: {e}", name.to_string_lossy()))
            }
        })?;
        let meta = std::fs::File::from(fd)
            .metadata()
            .map_err(|e| Refusal::invalid(format!("{rel_dir}/{}: {e}", name.to_string_lossy())))?;
        if !meta.file_type().is_file() {
            return Err(Refusal::conflict(format!(
                "{rel_dir}/{} must be an ordinary regular file",
                name.to_string_lossy()
            )));
        }
    }
    Ok(dir_fd)
}

/// Inserts deterministic `/TrimBox` and `/BleedBox` into leaf `/Page` objects emitted by
/// `typst compile --pdf-standard 1.7`, following `/Catalog -> /Pages -> /Kids` order and
/// recomputing exact classic `xref` offsets verified via `validate_xref`.
fn stamp_trim_and_bleed_boxes(bytes: &[u8], plan_pages: &[PlannedPage]) -> Result<Vec<u8>> {
    let header_end = find_bytes(bytes, 0, b"\n")
        .or_else(|| find_bytes(bytes, 0, b"\r"))
        .ok_or_else(|| Refusal::unavailable("invalid PDF header from typst"))?;
    let mut prefix_end = header_end + 1;
    if bytes.get(prefix_end) == Some(&b'%')
        && let Some(eol) = find_bytes(bytes, prefix_end, b"\n")
    {
        prefix_end = eol + 1;
    }

    let xref_pos = rfind_bytes(bytes, b"\nxref")
        .map(|p| p + 1)
        .or_else(|| rfind_bytes(bytes, b"\r\nxref").map(|p| p + 2))
        .ok_or_else(|| Refusal::unavailable("typst PDF missing classic xref table"))?;
    let trailer_pos = find_bytes(bytes, xref_pos, b"trailer")
        .ok_or_else(|| Refusal::unavailable("typst PDF missing trailer dict"))?;
    let startxref_pos = find_bytes(bytes, trailer_pos, b"startxref")
        .ok_or_else(|| Refusal::unavailable("typst PDF missing startxref"))?;
    let trailer_slice = std::str::from_utf8(&bytes[trailer_pos..startxref_pos])
        .map_err(|_| Refusal::unavailable("non-UTF8 PDF trailer"))?
        .trim_end();

    let leaf_ids = catalog_page_ids(bytes)
        .map_err(|e| Refusal::unavailable(format!("cannot walk typst PDF page tree: {e}")))?;
    if leaf_ids.len() != plan_pages.len() {
        return Err(Refusal::unavailable(format!(
            "typst rendered {} leaf page(s) != planned {} page(s)",
            leaf_ids.len(),
            plan_pages.len()
        )));
    }

    let mut page_boxes = std::collections::BTreeMap::new();
    for (oid, pg) in leaf_ids.into_iter().zip(plan_pages.iter()) {
        if pg.bleed_mm > 0.0 {
            let bleed_pt = pg.bleed_mm * PT_PER_MM;
            let trim_w_pt = pg.trim_width_mm * PT_PER_MM;
            let trim_h_pt = pg.trim_height_mm * PT_PER_MM;
            let media_w_pt = trim_w_pt + 2.0 * bleed_pt;
            let media_h_pt = trim_h_pt + 2.0 * bleed_pt;
            page_boxes.insert(
                oid,
                format!(
                    "/TrimBox[{:.3} {:.3} {:.3} {:.3}]/BleedBox[0 0 {:.3} {:.3}]",
                    bleed_pt,
                    bleed_pt,
                    bleed_pt + trim_w_pt,
                    bleed_pt + trim_h_pt,
                    media_w_pt,
                    media_h_pt
                ),
            );
        }
    }

    let raw_spans = slice_indirect_objects(bytes)
        .map_err(|e| Refusal::unavailable(format!("cannot slice typst PDF objects: {e}")))?;

    let mut out = Vec::with_capacity(bytes.len() + 512);
    out.extend_from_slice(&bytes[..prefix_end]);
    let mut offsets: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    let mut max_id = 0u32;
    let mut injected_count = 0usize;

    for (oid, start, end) in raw_spans {
        max_id = max_id.max(oid);
        offsets.insert(oid, out.len());
        let obj_bytes = &bytes[start..end];
        if let Some(boxes) = page_boxes.get(&oid) {
            let obj_str = std::str::from_utf8(obj_bytes).map_err(|_| {
                Refusal::unavailable(format!("leaf page object {oid} is not UTF-8"))
            })?;
            let injected = inject_boxes_after_page_type(obj_str, boxes).ok_or_else(|| {
                Refusal::unavailable(format!("failed to inject /TrimBox on page object {oid}"))
            })?;
            injected_count += 1;
            out.extend_from_slice(injected.as_bytes());
        } else {
            out.extend_from_slice(obj_bytes);
        }
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
    }
    if injected_count != page_boxes.len() {
        return Err(Refusal::unavailable(format!(
            "injected bleed boxes on {injected_count}/{} page objects",
            page_boxes.len()
        )));
    }

    let new_xref_pos = out.len();
    let _ = writeln!(out_str(&mut out), "xref\n0 {}", max_id + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for oid in 1..=max_id {
        if let Some(off) = offsets.get(&oid) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }
    out.extend_from_slice(trailer_slice.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(format!("startxref\n{new_xref_pos}\n%%EOF\n").as_bytes());
    validate_xref(&out)
        .map_err(|e| Refusal::unavailable(format!("post-bleed PDF xref invalid: {e}")))?;
    Ok(out)
}

fn inject_boxes_after_page_type(obj_str: &str, boxes: &str) -> Option<String> {
    for pat in ["/Type/Page", "/Type /Page"] {
        let mut search = 0usize;
        while let Some(rel) = obj_str[search..].find(pat) {
            let idx = search + rel;
            let after_idx = idx + pat.len();
            let after = obj_str.as_bytes().get(after_idx).copied();
            if after.is_none_or(|b| {
                b.is_ascii_whitespace() || matches!(b, b'/' | b'>' | b'<' | b'[' | b']')
            }) {
                let mut res = String::with_capacity(obj_str.len() + boxes.len());
                res.push_str(&obj_str[..after_idx]);
                res.push_str(boxes);
                res.push_str(&obj_str[after_idx..]);
                return Some(res);
            }
            search = after_idx;
        }
    }
    None
}

struct ByteWriter<'a>(&'a mut Vec<u8>);
impl std::fmt::Write for ByteWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}
fn out_str(buf: &mut Vec<u8>) -> ByteWriter<'_> {
    ByteWriter(buf)
}

fn find_bytes(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

fn rfind_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}
