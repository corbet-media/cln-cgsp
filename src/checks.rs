//! Output-measured quality checks for `cgsp` and offered `cdsq` entry checks.

use cgs::faces::Fonts;
use cgs::kit::{Check, Fault, Finding, Made, MadeOutput, Make};
use cgs::noun::{CdsqAnswer, CheckDecl, MarkKind, MarkPosition};
use cgs::reason::ReasonCode;
use cgs_colour::{CvdKind, Rgba, contrast, oklab_distance};

use crate::pdf::{self, ParsedPdf};
use crate::plan::{PDF_MEDIA_TYPE, PT_PER_MM, PrintPlan};
use crate::style::ResolvedPrintStyle;
use cgs::noun::cdsq_answer as ans;

pub const CHECKS: [(&str, ReasonCode); 12] = [
    ("p.format", ReasonCode::Format),
    ("p.dimensions", ReasonCode::Dimensions),
    ("p.safe_area", ReasonCode::SafeArea),
    ("p.layout", ReasonCode::OffStyle),
    ("p.typography", ReasonCode::Type),
    ("p.contrast", ReasonCode::Contrast),
    ("p.palette", ReasonCode::Palette),
    ("p.brand_text", ReasonCode::TextWrong),
    ("p.tone.language_tag", ReasonCode::Language),
    ("p.tone.prefer_words", ReasonCode::OffStyle),
    ("p.tone.heading_case", ReasonCode::Type),
    ("p.marks", ReasonCode::Mark),
];

pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    match id {
        "p.dimensions" => vec![
            ans("page", "format", "page.format"),
            ans("page", "width", "page.width"),
            ans("page", "height", "page.height"),
            ans("page", "orientation", "page.orientation"),
        ],
        "p.safe_area" => vec![
            ans("page", "sides", "page.sides"),
            ans("page", "margin-top", "layout.margin"),
            ans("page", "margin-bottom", "layout.margin"),
            ans("page", "margin-inner", "layout.margin"),
            ans("page", "margin-outer", "layout.margin"),
            ans("page", "margin-column-width", "layout.margin_column_width"),
            ans("page", "margin-column-gap", "layout.margin_column_gap"),
            ans("page", "opener-sinkage", "page.opener_sinkage"),
            ans("page", "binding-offset", "page.binding_offset"),
            ans("page", "bleed", "page.bleed"),
            ans("page", "fold-marks", "page.fold_marks"),
        ],
        "p.layout" => vec![
            ans("page", "columns", "layout.columns"),
            ans("page", "column-gap", "layout.column_gap"),
            ans("page", "column-rule", "layout.column_rule"),
            ans("page", "section-start", "page.section_start"),
            ans("page", "header-place", "page.margin_place"),
            ans("page", "header-rule", "page.margin_rule"),
            ans("page", "footer-place", "page.margin_place"),
            ans("page", "footer-rule", "page.margin_rule"),
            ans("page", "page-numbering", "page.numbering"),
            ans("page", "bottom-edge", "page.bottom_edge"),
        ],
        "p.typography" => vec![
            ans("page", "measure", "type.line_measure"),
            ans("page", "baseline-grid", "layout.baseline_grid"),
            ans("page", "paragraph-signal", "text.paragraph_signal"),
            ans("page", "indent-size", "text.indent_size"),
            ans("page", "paragraph-gap", "text.paragraph_gap"),
            ans("page", "hyphenation", "text.hyphenation"),
            ans("look", "display-face", "type.font_family"),
            ans("look", "body-face", "type.font_family"),
            ans("look", "type-base", "type.font_size"),
        ],
        "p.contrast" => vec![
            ans("look", "contrast-min", "colour.contrast"),
            ans("graphic", "mark-contrast-min", "colour.contrast"),
        ],
        "p.palette" => vec![
            ans("brand", "polarity", "colour.polarity"),
            ans("graphic", "polarity", "colour.polarity"),
            ans("look", "polarity", "colour.polarity"),
            ans("look", "ground", "colour.srgb"),
            ans("look", "ink", "colour.srgb"),
        ],
        "p.brand_text" => vec![
            ans("brand", "display-name", "text.exact_match"),
            ans("brand", "slogan", "text.exact_match"),
            ans("brand", "short-name", "text.exact_match"),
        ],
        "p.tone.language_tag" => vec![ans("tone", "language-tag", "text.language_tag")],
        "p.tone.prefer_words" => vec![ans("tone", "prefer-words", "text.prefer_words")],
        "p.tone.heading_case" => vec![ans("tone", "heading-case", "text.heading_case")],
        _ => Vec::new(),
    }
}

pub fn declared() -> Vec<CheckDecl> {
    cgs::noun::declared_checks(&CHECKS, cdsq_answers)
}

struct PCheck(&'static str, ReasonCode);

impl Check for PCheck {
    fn id(&self) -> &str {
        self.0
    }

    fn code(&self) -> ReasonCode {
        self.1
    }

    fn commit(&self) -> Option<String> {
        option_env!("CGS_BUILD_COMMIT").map(str::to_owned)
    }

    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        run_check(self.0, made, make)
    }
}

pub fn all() -> Vec<Box<dyn Check>> {
    CHECKS
        .iter()
        .map(|&(id, code)| Box::new(PCheck(id, code)) as Box<dyn Check>)
        .collect()
}

fn find_pdf(outputs: &[MadeOutput]) -> Option<&MadeOutput> {
    outputs.iter().find(|o| o.role == "pdf")
}

fn parsed_plan(made: &Made) -> Option<PrintPlan> {
    made.settings
        .get("plan")
        .and_then(|v| serde_json::from_value::<PrintPlan>(v.clone()).ok())
}

fn run_check(id: &str, made: &Made, make: &Make<'_>) -> Finding {
    let mut style = ResolvedPrintStyle::resolve_for_order(
        make.entries,
        make.person_words,
        make.order.language.as_deref(),
        make.design.usual(),
    );
    // The page is held against the families that were taken, as it was made with them. Where there
    // is none the assembly has refused the order already.
    if let Ok(fonts) = Fonts::new(make.design, make.inputs) {
        let _ = style.take_faces(&fonts);
    }
    match id {
        "p.format" => check_format(made),
        "p.dimensions" => check_dimensions(made, &style),
        "p.safe_area" => check_safe_area(made, &style),
        "p.layout" => check_layout(made, &style),
        "p.typography" => check_typography(made, &style),
        "p.contrast" => check_contrast(made, &style),
        "p.palette" => check_palette(made, &style),
        "p.brand_text" => check_brand_text(made, &style),
        "p.tone.language_tag" => check_tone_field("cdsq.tone.language-tag", made, make, &style),
        "p.tone.prefer_words" => check_tone_field("cdsq.tone.prefer-words", made, make, &style),
        "p.tone.heading_case" => check_tone_field("cdsq.tone.heading-case", made, make, &style),
        "p.marks" => check_marks(made, make),
        other => Finding::fail(format!("unknown check {other}")),
    }
}

fn parse_pdf_or_fault(made: &Made) -> Result<ParsedPdf, Finding> {
    let Some(out) = find_pdf(made.outputs.as_slice()) else {
        return Err(Finding::Faults(vec![Fault::new(
            "missing output with role \"pdf\"",
            "emit a pdf output in Made::outputs",
        )]));
    };
    if out.media_type != PDF_MEDIA_TYPE {
        return Err(Finding::Faults(vec![Fault::new(
            format!(
                "pdf output has media type {:?}, expected {PDF_MEDIA_TYPE:?}",
                out.media_type
            ),
            "set pdf output media_type to application/pdf",
        )]));
    }
    if out.bytes.is_empty() {
        return Err(Finding::Faults(vec![Fault::new(
            "pdf output is empty (0 bytes)",
            "write valid PDF bytes from the print engine",
        )]));
    }
    pdf::parse_pdf(&out.bytes).map_err(|err| {
        Finding::Faults(vec![Fault::new(
            format!("invalid PDF output: {err}"),
            "emit valid PDF 1.4+ with %PDF- header, /Catalog, /Pages, /Page objects, and %%EOF trailer",
        )])
    })
}

fn check_format(made: &Made) -> Finding {
    match parse_pdf_or_fault(made) {
        Ok(_) => Finding::Pass,
        Err(finding) => finding,
    }
}

fn check_dimensions(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    let mut faults = Vec::new();
    let expected_w = style.page.width_mm;
    let expected_h = style.page.height_mm;

    for pg in &pdf.pages {
        let trim = pg.effective_trim();
        let w = trim.width_mm();
        let h = trim.height_mm();
        if (w - expected_w).abs() > 0.5 {
            faults.push(
                Fault::new(
                    format!(
                        "page {} trimmed width {w:.2} mm differs from configured {expected_w:.2} mm",
                        pg.page_number
                    ),
                    "set PDF TrimBox/MediaBox width to match page.width",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
        }
        if !style.page.continuous && (h - expected_h).abs() > 0.5 {
            faults.push(
                Fault::new(
                    format!(
                        "page {} trimmed height {h:.2} mm differs from configured {expected_h:.2} mm",
                        pg.page_number
                    ),
                    "set PDF TrimBox/MediaBox height to match page.height",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
        }
        if !style.page.continuous {
            match style.page.orientation.as_str() {
                // A square page is upright and wide at once.
                "portrait" if h < w - 0.05 => faults.push(
                    Fault::new(
                        format!("page {} ({w:.1}x{h:.1} mm) is not portrait", pg.page_number),
                        "make the page at least as high as wide for portrait orientation",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                ),
                "landscape" if w < h - 0.05 => faults.push(
                    Fault::new(
                        format!(
                            "page {} ({w:.1}x{h:.1} mm) is not landscape",
                            pg.page_number
                        ),
                        "ensure width > height for landscape orientation",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                ),
                "square" if (w - h).abs() > 0.5 => faults.push(
                    Fault::new(
                        format!("page {} ({w:.1}x{h:.1} mm) is not square", pg.page_number),
                        "ensure width == height for square orientation",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                ),
                _ => {}
            }
        }
    }
    Finding::from_faults(faults)
}

fn check_safe_area(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    let plan = parsed_plan(made);
    let mut faults = Vec::new();
    let p = &style.page;

    for pg in &pdf.pages {
        if p.bleed_mm > 0.0 {
            let Some(trim) = &pg.trim_box else {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} omits /TrimBox while page.bleed = {:.1} mm",
                            pg.page_number, p.bleed_mm
                        ),
                        "emit /TrimBox inset by bleed inside /MediaBox or /BleedBox",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                continue;
            };
            let outer = pg.bleed_box.as_ref().unwrap_or(&pg.media_box);
            let bleed_left = (trim.x0 - outer.x0) / PT_PER_MM;
            let bleed_right = (outer.x1 - trim.x1) / PT_PER_MM;
            let bleed_bottom = (trim.y0 - outer.y0) / PT_PER_MM;
            let bleed_top = (outer.y1 - trim.y1) / PT_PER_MM;
            for (edge, actual) in [
                ("left", bleed_left),
                ("right", bleed_right),
                ("bottom", bleed_bottom),
                ("top", bleed_top),
            ] {
                if (actual - p.bleed_mm).abs() > 0.5 {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} {edge} bleed {actual:.2} mm != {:.2} mm",
                                pg.page_number, p.bleed_mm
                            ),
                            "set /MediaBox and /BleedBox to extend by bleed on all four edges",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                }
            }
        }

        if !pg.stream_readable {
            if faults.is_empty() {
                return Finding::unproven(
                    "PDF content stream could not be decoded for safe-area check",
                );
            }
            continue;
        }
        let trim = pg.effective_trim();
        let trim_w = trim.width_mm();
        let trim_h = trim.height_mm();
        let parity = if pg.page_number % 2 == 1 {
            "recto"
        } else {
            "verso"
        };
        let inner = p.margin_inner_mm + p.binding_offset_mm;
        let outer = p.margin_outer_mm;
        let (expected_left, expected_right) = if p.sides == "facing" && parity == "verso" {
            (outer, inner)
        } else {
            (inner, outer)
        };

        let plan_pg = plan
            .as_ref()
            .and_then(|pl| pl.pages.iter().find(|pp| pp.page_number == pg.page_number));
        let page_type = plan_pg.map(|pp| pp.page_type.as_str()).unwrap_or("body");
        if page_type != "blank" && pg.text_spans.is_empty() {
            faults.push(
                Fault::new(
                    format!(
                        "page {} rendered zero text spans (empty /Contents)",
                        pg.page_number
                    ),
                    "render document content onto every non-blank PDF page",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
            continue;
        }

        let is_expected_furniture_text =
            |text: &str, f: &Option<crate::plan::RunningFurniture>| -> bool {
                let Some(rf) = f else {
                    return false;
                };
                [&rf.left_text, &rf.centre_text, &rf.right_text]
                    .iter()
                    .any(|slot| {
                        slot.as_deref()
                            .is_some_and(|s| s == text || s.contains(text))
                    })
            };

        let mc_track = if p.margin_column != "none" {
            plan_pg.and_then(|pp| pp.margin_column.clone()).or_else(|| {
                let printable_w = (trim_w - expected_left - expected_right).max(15.0);
                let mc_w = p.margin_column_width_mm.max(12.0).min(printable_w * 0.4);
                let mc_g = p.margin_column_gap_mm.max(2.0);
                let on_left = match p.margin_column.as_str() {
                    "left" => true,
                    "right" => false,
                    "outer" => p.sides == "facing" && parity == "verso",
                    _ => false,
                };
                Some(if on_left {
                    crate::plan::MarginColumnRectMm {
                        side: "left".to_owned(),
                        x_mm: expected_left,
                        width_mm: mc_w,
                        gap_mm: mc_g,
                    }
                } else {
                    let bw = (printable_w - mc_w - mc_g).max(15.0);
                    crate::plan::MarginColumnRectMm {
                        side: "right".to_owned(),
                        x_mm: expected_left + bw + mc_g,
                        width_mm: mc_w,
                        gap_mm: mc_g,
                    }
                })
            })
        } else {
            None
        };

        let header_ok = plan_pg.is_none() && p.header_place != "none";
        let footer_ok = plan_pg.is_none() && p.footer_place != "none";

        // Check spans stay within top/bottom/left/right margins and respect margin-column track & gap.
        for sp in &pg.text_spans {
            let x_mm = (sp.x_pt - trim.x0) / PT_PER_MM;
            let y_top_mm = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
            if y_top_mm < p.margin_top_mm - 0.5 {
                let allowed_hdr = plan_pg.is_some_and(|pp| {
                    pp.header.is_some() && is_expected_furniture_text(&sp.text, &pp.header)
                }) || (header_ok
                    && y_top_mm >= (p.margin_top_mm * 0.35).max(4.0));
                if !allowed_hdr {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} text {:?} at y={y_top_mm:.1} mm intrudes into top margin ({:.1} mm)",
                                pg.page_number, sp.text, p.margin_top_mm
                            ),
                            "keep non-header content below page.margin-top",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                    break;
                }
                continue;
            }
            if y_top_mm > trim_h - p.margin_bottom_mm + 0.5 {
                let allowed_ftr = plan_pg.is_some_and(|pp| {
                    pp.footer.is_some() && is_expected_furniture_text(&sp.text, &pp.footer)
                }) || (footer_ok
                    && y_top_mm <= trim_h - (p.margin_bottom_mm * 0.25).max(4.0));
                if !allowed_ftr {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} text {:?} at y={y_top_mm:.1} mm intrudes into bottom margin ({:.1} mm)",
                                pg.page_number, sp.text, p.margin_bottom_mm
                            ),
                            "keep non-footer content above page.margin-bottom",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                    break;
                }
                continue;
            }
            if x_mm < expected_left - 0.6 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} body text at x={x_mm:.1} mm intrudes into left margin ({expected_left:.1} mm)",
                            pg.page_number
                        ),
                        "respect margin-inner, margin-outer, and binding-offset on recto/verso pages",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
            if x_mm > trim_w - expected_right + 0.6 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} body text at x={x_mm:.1} mm crosses right margin ({:.1} mm)",
                            pg.page_number,
                            trim_w - expected_right
                        ),
                        "keep all body text within right printable edge",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
            if let Some(mc) = &mc_track {
                // Verify gap between body track and marginalia track is respected by non-margin-side body spans.
                let is_sidenote = plan_pg.is_some_and(|pp| {
                    pp.blocks.iter().any(|b| match b {
                        crate::plan::PlannedBlock::Note {
                            placement,
                            note_id,
                            text,
                            ..
                        } => {
                            placement == "sidenote"
                                && (sp.text.contains(text)
                                    || format!("[{note_id}] {text}").contains(&sp.text))
                                && x_mm >= mc.x_mm - 0.6
                                && x_mm <= mc.x_mm + mc.width_mm + 0.6
                        }
                        _ => false,
                    })
                });
                let is_marginalia = (p.heading_placement == "margin-side"
                    && sp.font_pt > style.look.body_pt() + 0.8)
                    || is_sidenote;
                if !is_marginalia {
                    if mc.side == "left" && x_mm < mc.x_mm + mc.width_mm + mc.gap_mm - 0.8 {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} body span x={x_mm:.1} mm intrudes into left margin-column/gap ({:.1} mm)",
                                    pg.page_number,
                                    mc.x_mm + mc.width_mm + mc.gap_mm
                                ),
                                "respect margin-column-width and margin-column-gap",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                        break;
                    } else if mc.side == "right" && x_mm >= mc.x_mm - mc.gap_mm + 0.8 {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} body span x={x_mm:.1} mm intrudes into right margin-column/gap ({:.1} mm)",
                                    pg.page_number,
                                    mc.x_mm - mc.gap_mm
                                ),
                                "respect margin-column-width and margin-column-gap",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                        break;
                    }
                }
            }
        }

        // Check facing-page margin mirroring when inner and outer margins differ cleanly.
        if p.sides == "facing"
            && (inner - outer).abs() >= 2.0
            && page_type != "cover"
            && matches!(p.text_alignment.as_str(), "left" | "justify")
        {
            let eff_left = if let Some(mc) = &mc_track
                && mc.side == "left"
            {
                mc.x_mm + mc.width_mm + mc.gap_mm
            } else {
                expected_left
            };
            let body_pt = style.look.body_pt();
            let para_lines: Vec<&str> = plan_pg
                .map(|pp| {
                    pp.blocks
                        .iter()
                        .filter_map(|b| match b {
                            crate::plan::PlannedBlock::Paragraph { lines, .. } => Some(lines),
                            _ => None,
                        })
                        .flat_map(|ls| ls.iter().map(String::as_str))
                        .collect()
                })
                .unwrap_or_default();
            let has_plan_paras = !para_lines.is_empty();
            let min_body_x = pg
                .text_spans
                .iter()
                .filter(|sp| {
                    let y = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
                    y >= p.margin_top_mm - 0.5
                        && y <= trim_h - p.margin_bottom_mm + 0.5
                        && (sp.font_pt - body_pt).abs() <= 1.2
                        && (!has_plan_paras || para_lines.contains(&sp.text.as_str()))
                })
                .map(|sp| (sp.x_pt - trim.x0) / PT_PER_MM)
                .reduce(f64::min);
            let indent_tol = (p.indent_size_em * body_pt / PT_PER_MM) + 2.5;
            if let Some(min_x) = min_body_x
                && min_x > eff_left + indent_tol
            {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} ({parity}) body text at x={min_x:.1} mm does not match facing margin {eff_left:.1} mm",
                            pg.page_number
                        ),
                        "mirror inner and outer margins between recto and verso pages when page.sides = \"facing\"",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
        }

        // Check opener sinkage on page matching an opener/first-page in plan.
        if let Some(pl) = &plan
            && let Some(plan_pg) = pl.pages.iter().find(|pp| pp.page_number == pg.page_number)
            && matches!(plan_pg.page_type.as_str(), "opener" | "first-page")
            && p.opener_sinkage_mm > 0.0
        {
            let body_tops: Vec<f64> = pg
                .text_spans
                .iter()
                .filter_map(|sp| {
                    let y_base = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
                    let block_top = y_base - (sp.font_pt * 0.75 / PT_PER_MM);
                    (y_base >= p.margin_top_mm - 0.5
                        && y_base <= trim_h - p.margin_bottom_mm + 0.5
                        && block_top >= p.margin_top_mm - 1.5)
                        .then_some(block_top)
                })
                .collect();
            if let Some(first_y) = body_tops.into_iter().reduce(f64::min)
                && first_y + 1.5 < p.margin_top_mm + p.opener_sinkage_mm
            {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} ({}) top drop {first_y:.1} mm is above margin-top + opener-sinkage ({:.1} mm)",
                            pg.page_number,
                            plan_pg.page_type,
                            p.margin_top_mm + p.opener_sinkage_mm
                        ),
                        "apply page.opener-sinkage below margin-top on opener and first-page masters",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
        }
    }

    // Check fold marks on page 1 when configured.
    if p.fold_marks != "none"
        && let Some(p1) = pdf.pages.first()
        && p1.stream_readable
    {
        let trim = p1.effective_trim();
        let trim_h = trim.height_mm();
        let expected_ys: Vec<f64> = match p.fold_marks.as_str() {
            "din-5008-a" => vec![87.0, 148.5, 192.0],
            "din-5008-b" => vec![105.0, 148.5, 210.0],
            "trifold" => vec![trim_h / 3.0, 2.0 * trim_h / 3.0],
            "bifold" => vec![trim_h / 2.0],
            _ => Vec::new(),
        };
        let left_ticks: Vec<f64> = p1
            .lines
            .iter()
            .filter(|ln| {
                let x0 = (ln.x0_pt - trim.x0) / PT_PER_MM;
                let x1 = (ln.x1_pt - trim.x0) / PT_PER_MM;
                let dy = (ln.y1_pt - ln.y0_pt).abs() / PT_PER_MM;
                x0.min(x1) <= 10.0 && x0.max(x1) <= 20.0 && dy <= 0.5 && (x1 - x0).abs() >= 1.5
            })
            .map(|ln| trim_h - ((ln.y0_pt + ln.y1_pt) * 0.5 - trim.y0) / PT_PER_MM)
            .collect();

        for exp_y in expected_ys {
            if !left_ticks.iter().any(|&y| (y - exp_y).abs() <= 0.6) {
                faults.push(
                    Fault::new(
                        format!(
                            "page 1 missing {} fold/punch mark at y={exp_y:.1} mm along left edge",
                            p.fold_marks
                        ),
                        "draw left-edge fold and punch tick lines at exact standard y coordinates",
                    )
                    .with_place("page 1"),
                );
            }
        }
    }

    Finding::from_faults(faults)
}

fn check_layout(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    let plan = parsed_plan(made);
    let mut faults = Vec::new();
    let p = &style.page;

    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven(
            "PDF content stream filter could not be decoded for layout check",
        );
    }

    for pg in &pdf.pages {
        let trim = pg.effective_trim();
        let trim_h = trim.height_mm();
        let trim_w = trim.width_mm();
        let plan_pg = plan
            .as_ref()
            .and_then(|pl| pl.pages.iter().find(|pp| pp.page_number == pg.page_number));
        let page_type = plan_pg.map(|pp| pp.page_type.as_str()).unwrap_or("body");

        if page_type == "blank" {
            if !pg.text_spans.is_empty() || !pg.lines.is_empty() {
                faults.push(
                    Fault::new(
                        format!(
                            "intentional blank page {} carries furniture or content",
                            pg.page_number
                        ),
                        "suppress all running headers, footers, rules, and text on blank pages",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
            continue;
        }
        if pg.text_spans.is_empty() {
            faults.push(
                Fault::new(
                    format!(
                        "page {} rendered zero text spans (empty /Contents)",
                        pg.page_number
                    ),
                    "render layout content onto every non-blank PDF page",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
            continue;
        }

        // Running header & footer band checks.
        if page_type != "cover" {
            let header_lines: Vec<_> = pg
                .lines
                .iter()
                .filter(|ln| {
                    let y0 = trim_h - (ln.y0_pt - trim.y0) / PT_PER_MM;
                    let y1 = trim_h - (ln.y1_pt - trim.y0) / PT_PER_MM;
                    let len = (ln.x1_pt - ln.x0_pt).abs() / PT_PER_MM;
                    (y0 - y1).abs() < 0.5 && y0 < p.margin_top_mm && len > 20.0
                })
                .collect();
            let suppress_header = pdf.pages.len() > 1
                && page_type == "opener"
                && p.page_types.iter().any(|t| t == "opener");
            let expect_header = plan_pg
                .map(|pp| pp.header.is_some())
                .unwrap_or(!suppress_header && p.header_place != "none");

            if expect_header && p.header_place != "none" {
                let hdr_spans: Vec<&pdf::PdfTextSpan> = pg
                    .text_spans
                    .iter()
                    .filter(|sp| trim_h - (sp.y_pt - trim.y0) / PT_PER_MM < p.margin_top_mm - 0.5)
                    .collect();
                check_band_place(
                    BandCheckArgs {
                        spans: &hdr_spans,
                        trim_x0: trim.x0,
                        trim_w,
                        page_num: pg.page_number,
                        band_name: "header",
                        place: &p.header_place,
                        facing_verso: p.sides == "facing" && pg.page_number % 2 == 0,
                    },
                    &mut faults,
                );
                match p.header_rule.as_str() {
                    "none" if !header_lines.is_empty() => faults.push(
                        Fault::new(
                            format!(
                                "page {} draws header rule when header-rule = \"none\"",
                                pg.page_number
                            ),
                            "omit header rule line when header-rule is none",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "hairline" if header_lines.len() != 1 => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected 1 header hairline rule, found {}",
                                pg.page_number,
                                header_lines.len()
                            ),
                            "draw a single horizontal rule below the running header",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "double" if header_lines.len() < 2 => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected double header rule (2 lines), found {}",
                                pg.page_number,
                                header_lines.len()
                            ),
                            "draw two horizontal rules below the running header",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    _ => {}
                }
            }

            let footer_lines: Vec<_> = pg
                .lines
                .iter()
                .filter(|ln| {
                    let y0 = trim_h - (ln.y0_pt - trim.y0) / PT_PER_MM;
                    let y1 = trim_h - (ln.y1_pt - trim.y0) / PT_PER_MM;
                    let len = (ln.x1_pt - ln.x0_pt).abs() / PT_PER_MM;
                    (y0 - y1).abs() < 0.5 && y0 > trim_h - p.margin_bottom_mm && len > 20.0
                })
                .collect();
            let expect_footer = plan_pg
                .map(|pp| pp.footer.is_some())
                .unwrap_or(p.footer_place != "none");
            if expect_footer && p.footer_place != "none" {
                let ftr_spans: Vec<&pdf::PdfTextSpan> = pg
                    .text_spans
                    .iter()
                    .filter(|sp| {
                        trim_h - (sp.y_pt - trim.y0) / PT_PER_MM > trim_h - p.margin_bottom_mm + 0.5
                    })
                    .collect();
                check_band_place(
                    BandCheckArgs {
                        spans: &ftr_spans,
                        trim_x0: trim.x0,
                        trim_w,
                        page_num: pg.page_number,
                        band_name: "footer",
                        place: &p.footer_place,
                        facing_verso: p.sides == "facing" && pg.page_number % 2 == 0,
                    },
                    &mut faults,
                );
                match p.footer_rule.as_str() {
                    "none" if !footer_lines.is_empty() => faults.push(
                        Fault::new(
                            format!(
                                "page {} draws footer rule when footer-rule = \"none\"",
                                pg.page_number
                            ),
                            "omit footer rule line when footer-rule is none",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "hairline" if footer_lines.len() != 1 => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected 1 footer hairline rule, found {}",
                                pg.page_number,
                                footer_lines.len()
                            ),
                            "draw a single horizontal rule above the running footer",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "double" if footer_lines.len() < 2 => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected double footer rule (2 lines), found {}",
                                pg.page_number,
                                footer_lines.len()
                            ),
                            "draw two horizontal rules above the running footer",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    _ => {}
                }
            }

            // Check page-numbering folio pattern when page-number is in header or footer.
            let has_header_num = expect_header
                && p.header_place != "none"
                && p.header_content.iter().any(|c| c == "page-number");
            let has_footer_num = expect_footer
                && p.footer_place != "none"
                && p.footer_content.iter().any(|c| c == "page-number");
            if has_header_num || has_footer_num {
                let expected_folio = plan_pg.map(|pp| pp.folio.as_str()).unwrap_or("");
                let margin_text: String = pg
                    .text_spans
                    .iter()
                    .filter(|sp| {
                        let y = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
                        (has_header_num && y < p.margin_top_mm)
                            || (has_footer_num && y > trim_h - p.margin_bottom_mm)
                    })
                    .map(|sp| sp.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !expected_folio.is_empty() && !margin_text.contains(expected_folio) {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} running margin text {margin_text:?} missing folio {expected_folio:?} ({})",
                                pg.page_number, p.page_numbering
                            ),
                            "render page numbers matching page.page-numbering",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                }
            }
        }

        // Column count and column-gap check directly on rendered PDF spans.
        let body_pt = style.look.body_pt();
        let body_spans: Vec<&pdf::PdfTextSpan> = pg
            .text_spans
            .iter()
            .filter(|sp| {
                let y = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
                y >= p.margin_top_mm - 0.5
                    && y <= trim_h - p.margin_bottom_mm + 0.5
                    && (sp.font_pt - body_pt).abs() <= 1.5
            })
            .collect();

        if p.columns > 1 {
            let plan_multi_col = plan_pg.is_none_or(|pp| {
                let cols_used: std::collections::BTreeSet<u32> = pp
                    .blocks
                    .iter()
                    .filter_map(|b| match b {
                        crate::plan::PlannedBlock::Paragraph { column, .. } => Some(*column),
                        _ => None,
                    })
                    .collect();
                cols_used.len() >= 2
            });
            if plan_multi_col && body_spans.len() >= 4 {
                let mut xs: Vec<f64> = body_spans
                    .iter()
                    .map(|sp| (sp.x_pt - trim.x0) / PT_PER_MM)
                    .collect();
                xs.sort_by(|a, b| a.total_cmp(b));
                let clusters =
                    cluster_positions(&xs, (p.indent_size_em * body_pt / PT_PER_MM) + 4.0);
                if clusters.len() < p.columns as usize {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} rendered {} body text column(s), expected {} (page.columns)",
                                pg.page_number,
                                clusters.len(),
                                p.columns
                            ),
                            "lay out body prose across all configured page.columns",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                } else {
                    let expected_step = plan_pg
                        .and_then(|pp| {
                            pp.columns
                                .get(1)
                                .zip(pp.columns.first())
                                .map(|(c1, c0)| c1.x_mm - c0.x_mm)
                        })
                        .unwrap_or_else(|| {
                            let printable =
                                (trim_w - p.margin_inner_mm - p.margin_outer_mm).max(20.0);
                            (printable - p.column_gap_mm * f64::from(p.columns - 1))
                                / f64::from(p.columns)
                                + p.column_gap_mm
                        });
                    let actual_step = clusters[1] - clusters[0];
                    let expected_col_w = expected_step - p.column_gap_mm;
                    let implied_gap = actual_step - expected_col_w;
                    if implied_gap + 2.0 < p.column_gap_mm {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} column separation implied gap {implied_gap:.1} mm < page.column-gap {:.1} mm",
                                    pg.page_number, p.column_gap_mm
                                ),
                                "separate adjacent body columns by page.column-gap",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                    }
                }
            }
        }

        // Bottom-edge check on flowing continuation pages (breaking naturally into next body page)
        // when bottom-edge = "flush". Chapter-ending short pages before opener/appendix breaks and
        // figure/table pages are not feather-stretched.
        let next_is_body = plan
            .as_ref()
            .and_then(|pl| {
                pl.pages
                    .iter()
                    .find(|n| n.page_number == pg.page_number + 1)
            })
            .is_some_and(|n| n.page_type == "body");
        let check_flush_here = plan_pg.is_none_or(|pp| {
            next_is_body
                && !pp.blocks.iter().any(|b| {
                    matches!(
                        b,
                        crate::plan::PlannedBlock::Figure { .. }
                            | crate::plan::PlannedBlock::Table { .. }
                    )
                })
                && pp
                    .blocks
                    .iter()
                    .any(|b| matches!(b, crate::plan::PlannedBlock::Paragraph { .. }))
        });
        if !p.continuous
            && p.bottom_edge == "flush"
            && page_type == "body"
            && (pg.page_number as usize) < pdf.pages.len()
            && check_flush_here
            && !body_spans.is_empty()
        {
            let line_mm = (body_pt * style.look.line_height) / PT_PER_MM;
            let lowest_y = body_spans
                .iter()
                .map(|sp| trim_h - (sp.y_pt - trim.y0) / PT_PER_MM)
                .fold(0.0f64, f64::max);
            let target_bottom = trim_h - p.margin_bottom_mm;
            if target_bottom - lowest_y > line_mm * 5.0 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} stops at y={lowest_y:.1} mm above bottom margin {target_bottom:.1} mm while bottom-edge = \"flush\"",
                            pg.page_number
                        ),
                        "align full non-final body pages close to the bottom margin when bottom-edge = \"flush\"",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
        }

        // Column rule check when columns > 1.
        if p.columns > 1
            && let Some(pp) = plan_pg
            && pp.columns.len() > 1
        {
            let (para_min, para_max) =
                pp.blocks
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(mn, mx), b| match b {
                        crate::plan::PlannedBlock::Paragraph {
                            y_mm, height_mm, ..
                        } => (mn.min(*y_mm), mx.max(*y_mm + *height_mm)),
                        _ => (mn, mx),
                    });
            let has_body = para_min.is_finite();
            // Do not demand a >10 mm vertical column rule on short trailing pages with <11 mm of prose.
            let needs_col_rule = has_body && (para_max - para_min) >= 11.0;
            if has_body {
                let vlines: Vec<f64> = pg
                    .lines
                    .iter()
                    .filter(|ln| {
                        let dx = (ln.x1_pt - ln.x0_pt).abs() / PT_PER_MM;
                        let dy = (ln.y1_pt - ln.y0_pt).abs() / PT_PER_MM;
                        let xm = ((ln.x0_pt + ln.x1_pt) * 0.5 - trim.x0) / PT_PER_MM;
                        let y_top0 = trim_h - (ln.y0_pt.max(ln.y1_pt) - trim.y0) / PT_PER_MM;
                        let y_top1 = trim_h - (ln.y0_pt.min(ln.y1_pt) - trim.y0) / PT_PER_MM;
                        let in_gutter = pp.columns.windows(2).any(|pair| {
                            xm >= pair[0].x_mm + pair[0].width_mm - 1.5 && xm <= pair[1].x_mm + 1.5
                        });
                        let inside_box = pp.blocks.iter().any(|b| match b {
                            crate::plan::PlannedBlock::Table {
                                x_mm,
                                y_mm,
                                width_mm,
                                height_mm,
                                ..
                            }
                            | crate::plan::PlannedBlock::Figure {
                                x_mm,
                                y_mm,
                                width_mm,
                                height_mm,
                                ..
                            }
                            | crate::plan::PlannedBlock::Callout {
                                x_mm,
                                y_mm,
                                width_mm,
                                height_mm,
                                ..
                            } => {
                                xm >= *x_mm - 1.0
                                    && xm <= *x_mm + *width_mm + 1.0
                                    && y_top0 >= *y_mm - 1.0
                                    && y_top1 <= *y_mm + *height_mm + 1.5
                            }
                            _ => false,
                        });
                        dx < 0.5
                            && dy > 10.0
                            && xm > 10.0
                            && xm < trim_w - 10.0
                            && in_gutter
                            && !inside_box
                    })
                    .map(|ln| ((ln.x0_pt + ln.x1_pt) * 0.5 - trim.x0) / PT_PER_MM)
                    .collect();
                let alleys = (p.columns - 1) as usize;
                match p.column_rule.as_str() {
                    "none" if !vlines.is_empty() => faults.push(
                        Fault::new(
                            format!("page {} draws vertical column rules when column-rule = \"none\"", pg.page_number),
                            "omit column rules when column-rule is none",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "hairline" if needs_col_rule && vlines.len() < alleys => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected at least {alleys} vertical hairline column rule(s), found {}",
                                pg.page_number,
                                vlines.len()
                            ),
                            "draw vertical hairline rule centred in each column gap",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    "double" if needs_col_rule && vlines.len() < alleys * 2 => faults.push(
                        Fault::new(
                            format!(
                                "page {} expected double vertical rules ({} lines), found {}",
                                pg.page_number,
                                alleys * 2,
                                vlines.len()
                            ),
                            "draw double vertical rule in each column gap",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    ),
                    _ => {}
                }
            }
        }
    }

    // Section-start parity verification on major (level == 1) rendered PDF divisions and marks.
    if matches!(p.section_start.as_str(), "recto" | "verso") {
        let mut faulted_pages = std::collections::BTreeSet::new();
        let mut major_section_ids = std::collections::BTreeSet::new();
        let body_pt = style.look.body_pt();
        if let Some(pl) = &plan {
            let mut seen_secs = std::collections::BTreeSet::new();
            for pp in &pl.pages {
                for blk in &pp.blocks {
                    if let crate::plan::PlannedBlock::Heading {
                        level,
                        section_id,
                        text,
                        ..
                    } = blk
                        && *level == 1
                        && seen_secs.insert(section_id.clone())
                    {
                        major_section_ids.insert(section_id.clone());
                        let is_first_major = seen_secs.len() == 1;
                        let rendered_pg = pdf.pages.iter().find(|pg| {
                            let tr = pg.effective_trim();
                            let th = tr.height_mm();
                            pg.text_spans.iter().any(|sp| {
                                let y_mm = th - (sp.y_pt - tr.y0) / PT_PER_MM;
                                let in_body = y_mm >= p.margin_top_mm - 0.5
                                    && y_mm <= th - p.margin_bottom_mm + 0.5;
                                in_body && sp.text == *text && sp.font_pt > body_pt + 0.5
                            }) || pg.text_spans.iter().any(|sp| {
                                let y_mm = th - (sp.y_pt - tr.y0) / PT_PER_MM;
                                y_mm >= p.margin_top_mm - 0.5
                                    && y_mm <= th - p.margin_bottom_mm + 0.5
                                    && sp.text == *text
                            })
                        });
                        if let Some(rendered_pg) = rendered_pg {
                            let pg_num = rendered_pg.page_number;
                            if is_first_major && pg_num == 1 {
                                continue;
                            }
                            if p.section_start == "recto" && pg_num % 2 == 0 {
                                faulted_pages.insert(format!("page:{section_id}"));
                                faults.push(
                                    Fault::new(
                                        format!(
                                            "section {section_id:?} rendered on even page {pg_num} despite section-start = \"recto\""
                                        ),
                                        "insert a blank verso so major divisions start on odd recto pages",
                                    )
                                    .with_place(format!("page {pg_num}")),
                                );
                            } else if p.section_start == "verso" && pg_num % 2 == 1 {
                                faulted_pages.insert(format!("page:{section_id}"));
                                faults.push(
                                    Fault::new(
                                        format!(
                                            "section {section_id:?} rendered on odd page {pg_num} despite section-start = \"verso\""
                                        ),
                                        "start division on an even verso page",
                                    )
                                    .with_place(format!("page {pg_num}")),
                                );
                            }
                        }
                    }
                }
            }
        }
        for m in &made.marks {
            if let Some(sid) = m.id.strip_prefix("page:")
                && m.kind == MarkKind::Page
            {
                if !major_section_ids.is_empty() && !major_section_ids.contains(sid) {
                    continue;
                }
                if faulted_pages.contains(&m.id) {
                    continue;
                }
                if let MarkPosition::Number(pg_num) = m.position {
                    if pg_num == 1 {
                        continue;
                    }
                    if p.section_start == "recto" && pg_num % 2 == 0 {
                        faults.push(
                            Fault::new(
                                format!("{} starts on even page {pg_num} despite section-start = \"recto\"", m.id),
                                "insert a blank verso so major divisions start on odd recto pages",
                            )
                            .with_place(m.id.clone()),
                        );
                    } else if p.section_start == "verso" && pg_num % 2 == 1 {
                        faults.push(
                            Fault::new(
                                format!("{} starts on odd page {pg_num} despite section-start = \"verso\"", m.id),
                                "start division on an even verso page",
                            )
                            .with_place(m.id.clone()),
                        );
                    }
                }
            }
        }
    }

    Finding::from_faults(faults)
}

fn check_typography(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven("PDF content stream could not be decoded for typography check");
    }

    let mut faults = Vec::new();
    let expected_body_pt = style.look.body_pt();
    let leading_pt = expected_body_pt * style.look.line_height;
    let plan = parsed_plan(made);
    // "Drop-in" may break at the hyphen it was written with; only a new hyphen splits a word.
    let written = made.settings.get("plan").map(|plan| plan.to_string());
    let brings_its_hyphen = |line: &str| {
        let word = line.split_whitespace().next_back().unwrap_or(line);
        written.as_ref().is_some_and(|text| text.contains(word))
    };

    let mut saw_any_font = false;
    let mut body_sizes = Vec::new();
    let mut checked_display_face = false;
    let mut checked_body_face = false;

    for (pg_idx, pg) in pdf.pages.iter().enumerate() {
        if !pg.fonts.is_empty() {
            saw_any_font = true;
        }
        let trim = pg.effective_trim();
        let trim_h = trim.height_mm();
        let plan_pg = plan
            .as_ref()
            .and_then(|pl| pl.pages.iter().find(|p| p.page_number == pg.page_number));
        let page_type = plan_pg.map(|pp| pp.page_type.as_str()).unwrap_or("body");
        if page_type != "blank" && pg.text_spans.is_empty() {
            faults.push(
                Fault::new(
                    format!(
                        "page {} rendered zero text spans (empty /Contents)",
                        pg.page_number
                    ),
                    "render typography content onto every non-blank PDF page",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
            continue;
        }

        let mut heading_texts: Vec<&str> = Vec::new();
        let mut prose_texts: Vec<&str> = Vec::new();
        if let Some(pp) = plan_pg {
            for blk in &pp.blocks {
                match blk {
                    crate::plan::PlannedBlock::Title {
                        title,
                        subtitle,
                        author,
                        brand_name,
                        brand_slogan,
                        ..
                    } => {
                        heading_texts.push(title.as_str());
                        if let Some(s) = subtitle {
                            heading_texts.push(s.as_str());
                        }
                        if let Some(a) = author {
                            heading_texts.push(a.as_str());
                        }
                        if let Some(b) = brand_name {
                            heading_texts.push(b.as_str());
                        }
                        if let Some(s) = brand_slogan {
                            heading_texts.push(s.as_str());
                        }
                    }
                    crate::plan::PlannedBlock::Heading { text, .. } => {
                        heading_texts.push(text.as_str());
                    }
                    crate::plan::PlannedBlock::Paragraph { lines, .. } => {
                        for ln in lines {
                            prose_texts.push(ln.as_str());
                        }
                    }
                    _ => {}
                }
            }
        }

        let mut body_spans: Vec<&pdf::PdfTextSpan> = Vec::new();
        for sp in &pg.text_spans {
            let y_mm = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
            let in_body = y_mm >= style.page.margin_top_mm - 0.5
                && y_mm <= trim_h - style.page.margin_bottom_mm + 0.5;
            if !in_body {
                continue;
            }
            let is_heading = if plan_pg.is_some() {
                heading_texts.iter().any(|h| *h == sp.text)
                    || (prose_texts.iter().all(|p| *p != sp.text)
                        && sp.font_pt > expected_body_pt + 1.5)
            } else {
                sp.font_pt > expected_body_pt + 1.5
            };
            let is_prose = if plan_pg.is_some() {
                prose_texts.iter().any(|p| *p == sp.text)
            } else {
                !is_heading && (sp.font_pt - expected_body_pt).abs() <= 2.5
            };

            if is_heading {
                if !checked_display_face && let Some(bf) = pg.fonts.get(&sp.font_key) {
                    checked_display_face = true;
                    if !font_stack_matches(bf, &style.look.display_face) {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} display font {bf:?} does not match look.display-face {:?}",
                                    pg.page_number, style.look.display_face
                                ),
                                "declare and use a display /Font matching look.display-face",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                    }
                }
            } else if is_prose {
                body_sizes.push(sp.font_pt);
                body_spans.push(sp);
                if !checked_body_face && let Some(bf) = pg.fonts.get(&sp.font_key) {
                    checked_body_face = true;
                    if !font_stack_matches(bf, &style.look.body_face) {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} body font {bf:?} does not match look.body-face {:?}",
                                    pg.page_number, style.look.body_face
                                ),
                                "declare and use a body /Font matching look.body-face",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                    }
                }
            }

            if style.page.hyphenation == "none"
                && sp.text.ends_with('-')
                && sp.text.len() > 2
                && sp
                    .text
                    .chars()
                    .rev()
                    .nth(1)
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && !brings_its_hyphen(&sp.text)
            {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} line ends with word hyphen {:?} while hyphenation = \"none\"",
                            pg.page_number, sp.text
                        ),
                        "do not break words with trailing hyphens when hyphenation is none",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
        }

        // Check `hyphenation = "no-across-page"` on last body span of non-final pages.
        if style.page.hyphenation == "no-across-page"
            && pg_idx + 1 < pdf.pages.len()
            && let Some(last_sp) = body_spans.iter().min_by(|a, b| a.y_pt.total_cmp(&b.y_pt))
            && last_sp.text.ends_with('-')
            && last_sp.text.len() > 2
            && last_sp
                .text
                .chars()
                .rev()
                .nth(1)
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            faults.push(
                Fault::new(
                    format!(
                        "page {} last body line ends with hyphen {:?} while hyphenation = \"no-across-page\"",
                        pg.page_number, last_sp.text
                    ),
                    "avoid hyphenated word breaks across page boundaries",
                )
                .with_place(format!("page {}", pg.page_number)),
            );
        }

        // Check rendered line measure on PDF body spans against `page.measure`.
        let [min_m, max_m] = style.page.measure;
        for sp in &body_spans {
            let chars = sp.text.chars().count() as u32;
            if chars > max_m + 6 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} PDF body span ({chars} chars) exceeds page.measure max {max_m}",
                            pg.page_number
                        ),
                        "wrap body prose lines inside page.measure bounds",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
        }

        // Group body spans by column for vertical rhythm, measure min, baseline-grid, and paragraph signal checks.
        let col_tol_mm = (style.page.indent_size_em * expected_body_pt / PT_PER_MM) + 4.0;
        let col_w_mm = plan_pg
            .and_then(|pp| pp.columns.first().map(|c| c.width_mm))
            .unwrap_or_else(|| {
                (trim.width_mm() - style.page.margin_inner_mm - style.page.margin_outer_mm)
                    .max(20.0)
                    / f64::from(style.page.columns.max(1))
            });
        let col_fits_min =
            (col_w_mm * PT_PER_MM / (expected_body_pt * 0.52)).floor() >= f64::from(min_m);

        let mut sorted_body = body_spans.clone();
        sorted_body.sort_by(|a, b| b.y_pt.total_cmp(&a.y_pt));

        // Bucket spans into columns by left edge cluster.
        let mut col_groups: Vec<(f64, Vec<&pdf::PdfTextSpan>)> = Vec::new();
        for sp in sorted_body {
            let x_mm = (sp.x_pt - trim.x0) / PT_PER_MM;
            if let Some(grp) = col_groups
                .iter_mut()
                .find(|(base_x, _)| (x_mm - *base_x).abs() <= col_tol_mm)
            {
                if x_mm < grp.0 {
                    grp.0 = x_mm;
                }
                grp.1.push(sp);
            } else {
                col_groups.push((x_mm, vec![sp]));
            }
        }

        let mut non_final_wrap_lens = Vec::new();
        let expected_indent_mm = (style.page.indent_size_em * expected_body_pt) / PT_PER_MM;
        let eff_gap_lines = if style.page.baseline_grid == "locked" {
            style.page.paragraph_gap_lines.round().max(1.0)
        } else {
            style.page.paragraph_gap_lines
        };

        // Beside a run-in heading the first paragraph is narrower than its column.
        let beside_heading = |x_mm: f64| {
            plan_pg.is_some_and(|page| {
                page.blocks.iter().any(|block| match block {
                    crate::plan::PlannedBlock::Heading {
                        placement,
                        x_mm: heading_x,
                        width_mm,
                        ..
                    } => placement == "run-in" && x_mm > heading_x + width_mm - 1.0,
                    _ => false,
                })
            })
        };

        for (base_x_mm, col_spans) in &col_groups {
            for w in col_spans.windows(2) {
                let prev = w[0];
                let cur = w[1];
                let dy_pt = prev.y_pt - cur.y_pt;
                if dy_pt <= 0.5 {
                    continue;
                }
                // Consecutive wrapped lines within the same paragraph.
                if dy_pt <= leading_pt * 1.35 && !beside_heading(*base_x_mm) {
                    non_final_wrap_lens.push(prev.text.chars().count() as f64);
                }
                // Locked baseline grid check.
                if style.page.baseline_grid == "locked" && dy_pt < leading_pt * 5.0 {
                    let mult = dy_pt / leading_pt;
                    let off_pt = (mult - mult.round()).abs() * leading_pt;
                    if off_pt > 2.2 {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} vertical line step {dy_pt:.1} pt is off locked baseline grid (leading {leading_pt:.1} pt)",
                                    pg.page_number
                                ),
                                "align body line positions to multiples of body leading when baseline-grid = \"locked\"",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                        break;
                    }
                }
                // Inter-paragraph vertical spacing check (avoid gaps caused by headings between spans).
                if dy_pt > leading_pt * 1.35 && dy_pt < leading_pt * 4.5 {
                    let has_heading_between = pg.text_spans.iter().any(|other| {
                        other.y_pt < prev.y_pt - 0.5
                            && other.y_pt > cur.y_pt + 0.5
                            && other.font_pt > expected_body_pt + 1.0
                    });
                    if !has_heading_between {
                        if style.page.paragraph_signal == "indent" && dy_pt > leading_pt * 1.45 {
                            faults.push(
                                Fault::new(
                                    format!(
                                        "page {} inserts vertical paragraph gap ({dy_pt:.1} pt) despite paragraph-signal = \"indent\"",
                                        pg.page_number
                                    ),
                                    "set paragraph-gap to 0 when paragraph-signal = \"indent\"",
                                )
                                .with_place(format!("page {}", pg.page_number)),
                            );
                            break;
                        } else if matches!(style.page.paragraph_signal.as_str(), "space" | "both") {
                            let expected_dy = (1.0 + eff_gap_lines) * leading_pt;
                            let feathered =
                                !style.page.continuous && style.page.bottom_edge == "flush";
                            let bad_gap = if feathered {
                                dy_pt + leading_pt * 0.65 < expected_dy
                            } else {
                                (dy_pt - expected_dy).abs() > leading_pt * 0.65
                            };
                            if bad_gap {
                                faults.push(
                                    Fault::new(
                                        format!(
                                            "page {} inter-paragraph step {dy_pt:.1} pt differs from expected {expected_dy:.1} pt (paragraph-gap = {})",
                                            pg.page_number, style.page.paragraph_gap_lines
                                        ),
                                        "separate paragraphs by page.paragraph-gap lines",
                                    )
                                    .with_place(format!("page {}", pg.page_number)),
                                );
                                break;
                            }
                        }
                    }
                }
            }

            // Indent width check when paragraph-signal includes indent.
            if matches!(style.page.paragraph_signal.as_str(), "indent" | "both")
                && expected_indent_mm > 1.2
                && matches!(style.page.text_alignment.as_str(), "left" | "justify")
            {
                let mut saw_indent = false;
                let mut saw_para_break = false;
                for w in col_spans.windows(2) {
                    let dy_pt = w[0].y_pt - w[1].y_pt;
                    if dy_pt > leading_pt * 1.35 && dy_pt < leading_pt * 4.5 {
                        saw_para_break = true;
                        break;
                    }
                }
                for sp in col_spans {
                    let dx_mm = (sp.x_pt - trim.x0) / PT_PER_MM - base_x_mm;
                    if dx_mm > 0.8 {
                        saw_indent = true;
                        if (dx_mm - expected_indent_mm).abs() > 2.5 {
                            faults.push(
                                Fault::new(
                                    format!(
                                        "page {} first-line indent {dx_mm:.1} mm differs from indent-size ({expected_indent_mm:.1} mm)",
                                        pg.page_number
                                    ),
                                    "render first-line paragraph indent matching page.indent-size",
                                )
                                .with_place(format!("page {}", pg.page_number)),
                            );
                            break;
                        }
                    }
                }
                if let Some(pp) = plan_pg {
                    for blk in &pp.blocks {
                        if let crate::plan::PlannedBlock::Paragraph {
                            lines,
                            indent_mm,
                            x_mm,
                            alignment,
                            ..
                        } = blk
                            && *indent_mm > 1.2
                            && matches!(alignment.as_str(), "left" | "justify")
                            && let Some(first_line) = lines.first()
                            && let Some(sp) = pg.text_spans.iter().find(|s| s.text == *first_line)
                        {
                            let dx_mm = (sp.x_pt - trim.x0) / PT_PER_MM - *x_mm;
                            if dx_mm <= 0.8 {
                                faults.push(
                                    Fault::new(
                                        format!(
                                            "page {} omitted first-line indent on paragraph {:?} (expected {:.1} mm)",
                                            pg.page_number, first_line, indent_mm
                                        ),
                                        "indent first lines of paragraphs according to page.indent-size",
                                    )
                                    .with_place(format!("page {}", pg.page_number)),
                                );
                                break;
                            }
                        }
                    }
                } else if saw_para_break && !saw_indent {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} rendered zero first-line indents across multiple paragraphs despite paragraph-signal = {:?}",
                                pg.page_number, style.page.paragraph_signal
                            ),
                            "indent subsequent paragraphs according to page.indent-size",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                }
            }
        }

        if col_fits_min && non_final_wrap_lens.len() >= 2 {
            let avg_len =
                non_final_wrap_lens.iter().sum::<f64>() / non_final_wrap_lens.len() as f64;
            if avg_len + 10.0 < f64::from(min_m) {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} average wrapped body line {avg_len:.1} chars is narrower than page.measure min {min_m}",
                            pg.page_number
                        ),
                        "ensure body line measure reaches page.measure minimum",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
        }
    }

    if !saw_any_font && pdf.pages.iter().any(|pg| !pg.text_spans.is_empty()) {
        faults.push(Fault::new(
            "PDF pages draw text without /Font resource declarations",
            "embed /Font dictionaries matching look.display-face, body-face, and mono-face",
        ));
    }

    if !body_sizes.is_empty() {
        let avg_pt: f64 = body_sizes.iter().sum::<f64>() / body_sizes.len() as f64;
        if (avg_pt - expected_body_pt).abs() > 1.2 {
            faults.push(Fault::new(
                format!(
                    "body text size {avg_pt:.1} pt ({:.1} px) differs from look.type-base {:.1} px ({expected_body_pt:.1} pt)",
                    avg_pt / crate::style::PT_PER_CSS_PX,
                    style.look.type_base_px
                ),
                "render body prose at look.type-base (CSS px converted via * 72 / 96)",
            ));
        }
    }

    Finding::from_faults(faults)
}

fn font_stack_matches(base_font: &str, stack: &[String]) -> bool {
    let bare = base_font
        .split_once('+')
        .map_or(base_font, |(_, rest)| rest)
        .to_ascii_lowercase()
        .replace(['-', ' '], "");
    stack.iter().any(|item| {
        let tok = item.trim().to_ascii_lowercase();
        match tok.as_str() {
            "serif" => {
                bare.contains("times")
                    || bare.contains("serif")
                    || bare.contains("georgia")
                    || bare.contains("garamond")
                    || bare.contains("palatino")
                    || bare.contains("charter")
                    || bare.contains("libertin")
            }
            "sans-serif" | "sansserif" => {
                bare.contains("helvetica")
                    || bare.contains("arial")
                    || bare.contains("inter")
                    || bare.contains("sans")
                    || bare.contains("dejavu")
                    || bare.contains("liberation")
                    || bare.contains("noto")
            }
            "monospace" => {
                bare.contains("courier") || bare.contains("mono") || bare.contains("consolas")
            }
            other => {
                let norm = other.replace(['-', ' '], "");
                bare.contains(&norm) || norm.contains(&bare)
            }
        }
    })
}

struct BandCheckArgs<'a> {
    spans: &'a [&'a pdf::PdfTextSpan],
    trim_x0: f64,
    trim_w: f64,
    page_num: u32,
    band_name: &'a str,
    place: &'a str,
    facing_verso: bool,
}

fn check_band_place(args: BandCheckArgs<'_>, faults: &mut Vec<Fault>) {
    let BandCheckArgs {
        spans,
        trim_x0,
        trim_w,
        page_num,
        band_name,
        place,
        facing_verso,
    } = args;
    if spans.is_empty() {
        faults.push(
            Fault::new(
                format!(
                    "page {page_num} missing {band_name} text despite {band_name}-place = {place:?}"
                ),
                format!("render running {band_name} when {band_name}-place is not none"),
            )
            .with_place(format!("page {page_num}")),
        );
        return;
    }
    let spans_pos: Vec<(f64, f64)> = spans
        .iter()
        .map(|sp| {
            let x = (sp.x_pt - trim_x0) / PT_PER_MM;
            let est_w = sp.text.chars().count() as f64 * (sp.font_pt * 0.45) / PT_PER_MM;
            (x, x + est_w * 0.5)
        })
        .collect();
    let xs: Vec<f64> = spans_pos.iter().map(|(x, _)| *x).collect();
    let mid = trim_w * 0.5;
    let is_outer_right = !facing_verso;
    let has_right = || {
        spans_pos
            .iter()
            .any(|&(x, xc)| x >= mid - 12.0 || xc >= mid - 5.0)
    };
    let has_left = || spans_pos.iter().any(|&(x, _)| x <= mid + 12.0);
    let ok = match place {
        "centre" => spans_pos
            .iter()
            .any(|&(_, xc)| xc >= trim_w * 0.30 && xc <= trim_w * 0.70),
        "outer" => {
            if is_outer_right {
                has_right()
            } else {
                has_left()
            }
        }
        "inner" => {
            if is_outer_right {
                has_left()
            } else {
                has_right()
            }
        }
        "split" => {
            spans_pos.len() >= 2
                && spans_pos.iter().any(|&(x, _)| x <= mid + 5.0)
                && spans_pos
                    .iter()
                    .any(|&(x, xc)| x >= mid - 5.0 || xc >= mid - 5.0)
        }
        "full-width" => xs.iter().any(|&x| x <= trim_w * 0.4),
        _ => true,
    };
    if !ok {
        faults.push(
            Fault::new(
                format!("page {page_num} {band_name} spans at x={xs:.1?} mm violate {band_name}-place = {place:?}"),
                format!("position {band_name} furniture according to page.{band_name}-place"),
            )
            .with_place(format!("page {page_num}")),
        );
    }
}

fn cluster_positions(sorted_xs: &[f64], tol: f64) -> Vec<f64> {
    let mut clusters: Vec<f64> = Vec::new();
    for &x in sorted_xs {
        if let Some(last) = clusters.last()
            && (x - *last).abs() <= tol
        {
            continue;
        }
        clusters.push(x);
    }
    clusters
}

fn embedded_figure_interiors_mm(
    plan: Option<&PrintPlan>,
    page_number: u32,
) -> Vec<(f64, f64, f64, f64)> {
    let Some(plan_pg) =
        plan.and_then(|pl| pl.pages.iter().find(|pp| pp.page_number == page_number))
    else {
        return Vec::new();
    };
    plan_pg
        .blocks
        .iter()
        .filter_map(|blk| match blk {
            crate::plan::PlannedBlock::Figure {
                asset_path: Some(_),
                x_mm,
                y_mm,
                width_mm,
                height_mm,
                ..
            } => {
                let img_h = (height_mm - 7.0).max(8.0);
                // Exclude 0.15 mm perimeter so cgsp's frame stroke stays checked while embedded asset interiors stay owned by their generator.
                Some((
                    x_mm + 0.15,
                    y_mm + 0.15,
                    (width_mm - 0.30).max(0.0),
                    (img_h - 0.30).max(0.0),
                ))
            }
            _ => None,
        })
        .collect()
}

fn pt_in_asset_interior(
    pg: &crate::pdf::PdfPageInfo,
    interiors_mm: &[(f64, f64, f64, f64)],
    x_pt: f64,
    y_pt: f64,
) -> bool {
    if interiors_mm.is_empty() {
        return false;
    }
    let trim = pg.effective_trim();
    let trim_h = (trim.y1 - trim.y0) / PT_PER_MM;
    let x_mm = (x_pt - trim.x0) / PT_PER_MM;
    let y_top_mm = trim_h - (y_pt - trim.y0) / PT_PER_MM;
    interiors_mm.iter().any(|&(ix, iy, iw, ih)| {
        x_mm >= ix && x_mm <= ix + iw && y_top_mm >= iy && y_top_mm <= iy + ih
    })
}

fn check_contrast(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven("PDF content stream could not be decoded for contrast check");
    }
    let Ok(ground) = Rgba::parse(&style.look.ground) else {
        return Finding::unproven("look.ground is not valid hex");
    };
    let plan = parsed_plan(made);
    let min_text = style.look.contrast_min;
    let min_mark = style.graphic.mark_contrast_min;
    // Frames are as pale as the look says; where a contrast of lines is asked for, `look.border` is
    // no longer the said one and is measured like every other.
    let hairline = style.colours.border;
    let mut faults = Vec::new();

    for pg in &pdf.pages {
        let interiors = embedded_figure_interiors_mm(plan.as_ref(), pg.page_number);
        let media_w = pg.media_box.x1 - pg.media_box.x0;
        let media_h = pg.media_box.y1 - pg.media_box.y0;
        let page_bg = pg
            .rects
            .iter()
            .find(|r| r.w_pt > media_w * 0.8 && r.h_pt > media_h * 0.8)
            .and_then(|r| r.fill_rgb)
            .map(rgb01_to_rgba)
            .unwrap_or(ground);

        for sp in &pg.text_spans {
            if pt_in_asset_interior(pg, &interiors, sp.x_pt, sp.y_pt) {
                continue;
            }
            let bg = pg
                .rects
                .iter()
                .rev()
                .find(|r| {
                    r.w_pt < media_w * 0.95
                        && sp.x_pt >= r.x_pt - 2.0
                        && sp.x_pt <= r.x_pt + r.w_pt + 2.0
                        && sp.y_pt >= r.y_pt - 2.0
                        && sp.y_pt <= r.y_pt + r.h_pt + 2.0
                })
                .and_then(|r| r.fill_rgb)
                .map(rgb01_to_rgba)
                .unwrap_or(page_bg);

            let fg = rgb01_to_rgba(sp.fill_rgb);
            let ratio = contrast(fg, bg);
            if ratio + 0.01 < min_text {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} text {:?} contrast {ratio:.2}:1 below look.contrast-min {min_text:.2}:1",
                            pg.page_number, sp.text
                        ),
                        "use look.ink or look.accent-ink pairs meeting look.contrast-min",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
        }

        for ln in &pg.lines {
            if pt_in_asset_interior(pg, &interiors, ln.x0_pt, ln.y0_pt)
                && pt_in_asset_interior(pg, &interiors, ln.x1_pt, ln.y1_pt)
            {
                continue;
            }
            let fg = rgb01_to_rgba(ln.stroke_rgb);
            if fg == hairline {
                continue;
            }
            let ratio = contrast(fg, page_bg);
            if ratio + 0.01 < min_mark {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} rule/mark contrast {ratio:.2}:1 below graphic.mark-contrast-min {min_mark:.2}:1",
                            pg.page_number
                        ),
                        "draw rules and marks with contrast >= graphic.mark-contrast-min",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
        }
    }

    Finding::from_faults(faults)
}

fn check_palette(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven("PDF content stream could not be decoded for palette check");
    }
    let look = &style.look;
    let allowed: Vec<Rgba> = [
        &look.ground,
        &look.surface,
        &look.surface_alt,
        &look.ink,
        &look.ink_muted,
        &look.accent,
        &look.accent_text,
        &look.accent_mark,
        &look.accent_ink,
        &look.border,
        &look.rule,
        &look.info,
        &look.success,
        &look.warning,
        &look.danger,
    ]
    .into_iter()
    .chain(&look.palette)
    .filter_map(|hex| Rgba::parse(hex).ok())
    .collect();
    let mut faults = Vec::new();

    let plan = parsed_plan(made);
    let expected_ground = Rgba::parse(&style.look.ground).ok();
    let expected_ink = Rgba::parse(&style.look.ink).ok();
    let body_pt = style.look.body_pt();
    for pg in &pdf.pages {
        let trim = pg.effective_trim();
        let trim_h = trim.height_mm();
        let media_w = pg.media_box.x1 - pg.media_box.x0;
        let media_h = pg.media_box.y1 - pg.media_box.y0;
        let is_blank = plan
            .as_ref()
            .and_then(|pl| pl.pages.iter().find(|p| p.page_number == pg.page_number))
            .is_some_and(|pp| pp.page_type == "blank");
        if !is_blank {
            let page_bg = pg
                .rects
                .iter()
                .find(|r| r.w_pt > media_w * 0.8 && r.h_pt > media_h * 0.8)
                .and_then(|r| r.fill_rgb)
                .map(rgb01_to_rgba)
                .unwrap_or_else(|| Rgba::new(255, 255, 255, 255));
            if let Some(exp_g) = expected_ground
                && oklab_distance(page_bg, exp_g, CvdKind::Normal) > 0.025
            {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} rendered background {} differs from look.ground {}",
                            pg.page_number,
                            page_bg.hex().to_ascii_uppercase(),
                            style.look.ground
                        ),
                        "render PDF page background colour matching look.ground",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
            let bg_lum = page_bg.luminance();
            if style.look.polarity == "dark" && bg_lum > 0.25 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} rendered background luminance {bg_lum:.3} is light while polarity = \"dark\"",
                            pg.page_number
                        ),
                        "paint dark page background rect matching look.ground when polarity = \"dark\"",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            } else if style.look.polarity == "light" && bg_lum < 0.25 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} rendered background luminance {bg_lum:.3} is dark while polarity = \"light\"",
                            pg.page_number
                        ),
                        "render light page background matching look.ground when polarity = \"light\"",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
            }
            if let Some(exp_ink) = expected_ink {
                let plan_pg = plan
                    .as_ref()
                    .and_then(|pl| pl.pages.iter().find(|p| p.page_number == pg.page_number));
                let para_lines: Vec<&str> = plan_pg
                    .map(|pp| {
                        pp.blocks
                            .iter()
                            .filter_map(|b| match b {
                                crate::plan::PlannedBlock::Paragraph { lines, .. } => Some(lines),
                                _ => None,
                            })
                            .flat_map(|ls| ls.iter().map(String::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                let prose_spans: Vec<&pdf::PdfTextSpan> = if !para_lines.is_empty() {
                    pg.text_spans
                        .iter()
                        .filter(|sp| para_lines.contains(&sp.text.as_str()))
                        .collect()
                } else {
                    Vec::new()
                };
                // Check rendered paragraph prose spans against look.ink; fall back to body-size non-rect
                // spans only when no plan is attached and paragraph lines are unlabelled.
                let check_spans: Vec<&pdf::PdfTextSpan> = if !prose_spans.is_empty() {
                    prose_spans
                } else if plan_pg.is_none() {
                    pg.text_spans
                        .iter()
                        .filter(|sp| {
                            let y = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
                            let in_body = y >= style.page.margin_top_mm - 0.5
                                && y <= trim_h - style.page.margin_bottom_mm + 0.5;
                            let in_sub_rect = pg.rects.iter().any(|r| {
                                r.w_pt < media_w * 0.95
                                    && sp.x_pt >= r.x_pt - 2.0
                                    && sp.x_pt <= r.x_pt + r.w_pt + 2.0
                                    && sp.y_pt >= r.y_pt - 2.0
                                    && sp.y_pt <= r.y_pt + r.h_pt + 2.0
                            });
                            in_body && !in_sub_rect && (sp.font_pt - body_pt).abs() <= 0.8
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                if let Some(sp) = check_spans.first() {
                    let actual_ink = rgb01_to_rgba(sp.fill_rgb);
                    if oklab_distance(actual_ink, exp_ink, CvdKind::Normal) > 0.025 {
                        faults.push(
                            Fault::new(
                                format!(
                                    "page {} primary body ink {} differs from look.ink {}",
                                    pg.page_number,
                                    actual_ink.hex().to_ascii_uppercase(),
                                    style.look.ink
                                ),
                                "render body prose text using look.ink colour",
                            )
                            .with_place(format!("page {}", pg.page_number)),
                        );
                    }
                }
            }
            if let Some(first_sp) = pg.text_spans.first() {
                let ink_lum = rgb01_to_rgba(first_sp.fill_rgb).luminance();
                if style.look.polarity == "dark" && ink_lum <= bg_lum {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} text ink luminance ({ink_lum:.3}) is not lighter than dark background ({bg_lum:.3})",
                                pg.page_number
                            ),
                            "use light text ink on dark background",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                } else if style.look.polarity == "light" && ink_lum >= bg_lum {
                    faults.push(
                        Fault::new(
                            format!(
                                "page {} text ink luminance ({ink_lum:.3}) is not darker than light background ({bg_lum:.3})",
                                pg.page_number
                            ),
                            "use dark text ink on light background",
                        )
                        .with_place(format!("page {}", pg.page_number)),
                    );
                }
            }
        }

        let interiors = embedded_figure_interiors_mm(plan.as_ref(), pg.page_number);
        let used_colors: Vec<[f64; 3]> = if !interiors.is_empty() && !pg.color_uses.is_empty() {
            pg.color_uses
                .iter()
                .filter(|&&(_, x_pt, y_pt)| !pt_in_asset_interior(pg, &interiors, x_pt, y_pt))
                .map(|&(rgb, _, _)| rgb)
                .collect()
        } else {
            pg.all_rgb_colors.clone()
        };
        for rgb in &used_colors {
            let actual = rgb01_to_rgba(*rgb);
            let min_dist = allowed
                .iter()
                .map(|&a| oklab_distance(actual, a, CvdKind::Normal))
                .fold(f64::INFINITY, f64::min);
            if min_dist > 0.12 {
                faults.push(
                    Fault::new(
                        format!(
                            "page {} uses off-palette colour {} (OKLab distance {min_dist:.3})",
                            pg.page_number,
                            actual.hex().to_ascii_uppercase()
                        ),
                        "render PDF text, fills, and strokes using colours from the resolved look palette",
                    )
                    .with_place(format!("page {}", pg.page_number)),
                );
                break;
            }
        }
    }

    Finding::from_faults(faults)
}

fn check_brand_text(made: &Made, style: &ResolvedPrintStyle) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven("PDF content stream could not be decoded for brand text check");
    }
    let mut all_text = String::new();
    for pg in &pdf.pages {
        for sp in &pg.text_spans {
            all_text.push_str(&sp.text);
            all_text.push('\n');
        }
    }
    let mut faults = Vec::new();
    // Where the logo stands in the name's place, the name is the picture's alternative text.
    let as_logo = |name: &str| {
        parsed_plan(made).is_some_and(|plan| {
            plan.pages.iter().flat_map(|page| &page.blocks).any(|block| {
                matches!(block, crate::plan::PlannedBlock::Title { logo: Some(logo), .. } if logo.alt == name)
            })
        })
    };
    if let Some(dn) = &style.brand.display_name
        && !all_text.contains(dn)
        && !as_logo(dn)
    {
        faults.push(Fault::new(
            format!("brand display-name {dn:?} missing from rendered PDF text"),
            "print brand.display-name on the cover, title, or opening page",
        ));
    }
    if let Some(sl) = &style.brand.slogan
        && !all_text.contains(sl)
    {
        faults.push(Fault::new(
            format!("brand slogan {sl:?} missing from rendered PDF text"),
            "print brand.slogan in the title/imprint block",
        ));
    }
    let plan = parsed_plan(made);
    let has_running_furniture = plan.as_ref().map_or(
        style.page.footer_place != "none"
            || (style.page.header_place != "none" && pdf.pages.len() > 1),
        |pl| {
            pl.pages
                .iter()
                .any(|pp| pp.header.is_some() || pp.footer.is_some())
        },
    );
    if let Some(sn) = &style.brand.short_name
        && has_running_furniture
        && !all_text.contains(sn)
    {
        faults.push(Fault::new(
            format!("brand short-name {sn:?} missing from running headers/footers"),
            "print brand.short-name in running furniture when set",
        ));
    }
    Finding::from_faults(faults)
}

fn check_tone_field(
    cdsq_id: &str,
    made: &Made,
    make: &Make<'_>,
    style: &ResolvedPrintStyle,
) -> Finding {
    let spec = &style.tone.spec;
    let is_active = match cdsq_id {
        "cdsq.tone.language-tag" => {
            spec.language_tag.is_some()
                || (make.entries.contains_key("tone") && make.order.language.is_some())
        }
        "cdsq.tone.prefer-words" => spec.prefer_words.is_some(),
        "cdsq.tone.heading-case" => spec.heading_case.is_some(),
        _ => false,
    };
    if !is_active {
        return Finding::Pass;
    }

    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    if pdf.pages.iter().any(|pg| !pg.stream_readable) {
        return Finding::unproven(format!(
            "PDF content stream could not be decoded for {cdsq_id}"
        ));
    }

    if cdsq_id == "cdsq.tone.language-tag"
        && let Some(expected) = make
            .order
            .language
            .as_deref()
            .or(style.tone.language_tag.as_deref())
    {
        match pdf.lang.as_deref() {
            None => {
                return Finding::Faults(vec![Fault::new(
                    format!("{cdsq_id}: PDF Catalog is missing /Lang (expected {expected:?})"),
                    "emit /Lang matching order.language or tone.language-tag",
                )]);
            }
            Some(actual) => {
                let (exp_primary, exp_region) = bcp47_lang_and_region(expected);
                let (got_primary, got_region) = bcp47_lang_and_region(actual);
                let region_mismatch = matches!(
                    (exp_region, got_region),
                    (Some(er), Some(gr)) if !er.eq_ignore_ascii_case(gr)
                );
                if !got_primary.eq_ignore_ascii_case(exp_primary) || region_mismatch {
                    return Finding::Faults(vec![Fault::new(
                        format!(
                            "{cdsq_id}: PDF Catalog /Lang is {actual:?}, expected {expected:?}"
                        ),
                        "emit /Lang matching order.language or tone.language-tag",
                    )]);
                }
            }
        }
    }

    let plan = parsed_plan(made);
    let doc_md = extract_pdf_markdown(&pdf, plan.as_ref(), style);
    let opts = cgs_tone::CheckOptions {
        language_override: make.order.language.as_deref(),
        ..Default::default()
    };
    match cgs_tone::check(cdsq_id, spec, &doc_md, &opts) {
        cgs_tone::CheckOutcome::Pass => Finding::Pass,
        cgs_tone::CheckOutcome::Fail(cfaults) => Finding::Faults(
            cfaults
                .into_iter()
                .map(|f| Fault {
                    note: format!("{cdsq_id}: {}", f.note),
                    fix: Some(f.fix),
                    place: Some(f.place),
                    time_ms: None,
                    cause: None,
                })
                .collect(),
        ),
        cgs_tone::CheckOutcome::Unproven { reason } => {
            Finding::unproven(format!("{cdsq_id}: {reason}"))
        }
    }
}

fn bcp47_lang_and_region(tag: &str) -> (&str, Option<&str>) {
    let mut parts = tag.split('-');
    let primary = parts.next().unwrap_or(tag);
    let region = parts.find(|sub| sub.len() == 2 && sub.chars().all(|c| c.is_ascii_alphabetic()));
    (primary, region)
}

fn extract_pdf_markdown(
    pdf: &ParsedPdf,
    plan: Option<&PrintPlan>,
    style: &ResolvedPrintStyle,
) -> String {
    let body_pt = style.look.body_pt();
    let p = &style.page;
    let mut out = Vec::new();
    for pg in &pdf.pages {
        let interiors = embedded_figure_interiors_mm(plan, pg.page_number);
        let trim = pg.effective_trim();
        let trim_h = trim.height_mm();
        let mut pending_heading: Option<(String, f64, f64)> = None;
        for sp in &pg.text_spans {
            if pt_in_asset_interior(pg, &interiors, sp.x_pt, sp.y_pt) {
                continue;
            }
            let txt = sp.text.trim();
            if txt.is_empty() {
                continue;
            }
            let y_mm = trim_h - (sp.y_pt - trim.y0) / PT_PER_MM;
            let in_margin =
                y_mm < p.margin_top_mm - 0.5 || y_mm > trim_h - p.margin_bottom_mm + 0.5;
            let is_heading = !in_margin && sp.font_pt > body_pt + 1.0;
            if is_heading {
                if let Some((ref mut htext, last_y, last_pt)) = pending_heading {
                    let max_step_mm = (last_pt * 1.8 / PT_PER_MM).max(6.0);
                    if (sp.font_pt - last_pt).abs() <= 0.6 && (y_mm - last_y).abs() <= max_step_mm {
                        htext.push(' ');
                        htext.push_str(txt);
                        pending_heading = Some((htext.clone(), y_mm, sp.font_pt));
                        continue;
                    }
                    out.push(format!("# {htext}"));
                }
                pending_heading = Some((txt.to_owned(), y_mm, sp.font_pt));
            } else {
                if let Some((htext, _, _)) = pending_heading.take() {
                    out.push(format!("# {htext}"));
                }
                out.push(txt.to_owned());
            }
        }
        if let Some((htext, _, _)) = pending_heading.take() {
            out.push(format!("# {htext}"));
        }
    }
    out.join("\n")
}

fn check_marks(made: &Made, make: &Make<'_>) -> Finding {
    let pdf = match parse_pdf_or_fault(made) {
        Ok(p) => p,
        Err(f) => return f,
    };
    let page_count = pdf.pages.len() as i64;
    let mut faults = Vec::new();

    if !made
        .marks
        .iter()
        .any(|m| m.id == "page" && m.kind == MarkKind::Page)
    {
        faults.push(Fault::new(
            "missing required top-level \"page\" (MarkKind::Page) mark",
            "emit \"page\" MarkKind::Page mark",
        ));
    }
    if !made
        .marks
        .iter()
        .any(|m| m.id == "figure" && m.kind == MarkKind::Place)
    {
        faults.push(Fault::new(
            "missing required top-level \"figure\" (MarkKind::Place) mark",
            "emit \"figure\" MarkKind::Place mark",
        ));
    }

    for m in &made.marks {
        if m.kind == MarkKind::Page
            && let MarkPosition::Number(n) = m.position
            && (n < 1 || n > page_count)
        {
            faults.push(Fault::new(
                format!(
                    "mark {:?} points to page {n}, outside PDF page range 1..={page_count}",
                    m.id
                ),
                "align page marks with physical PDF page count",
            ));
        }
    }

    if let Some(pl) = parsed_plan(made) {
        if !make.order.rough {
            for part in &pl.parts {
                if part.rough {
                    faults.push(Fault::new(
                        format!(
                            "finished print.document embeds rough part {:?} ({})",
                            part.role, part.kind
                        ),
                        "re-order finished part before producing a finished PDF",
                    ));
                }
            }
        }
        for pg in &pl.pages {
            for blk in &pg.blocks {
                if let crate::plan::PlannedBlock::Figure { figure_id, .. } = blk {
                    let expected_id = format!("figure:{figure_id}");
                    if !made
                        .marks
                        .iter()
                        .any(|m| m.id == expected_id && m.kind == MarkKind::Place)
                    {
                        faults.push(Fault::new(
                            format!("figure {figure_id:?} lacks {expected_id:?} mark"),
                            "emit figure:<id> MarkKind::Place mark for every placed figure",
                        ));
                    }
                }
            }
        }
    }

    Finding::from_faults(faults)
}

fn rgb01_to_rgba(rgb: [f64; 3]) -> Rgba {
    Rgba::new(
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    )
}
