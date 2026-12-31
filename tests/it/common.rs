use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::door::{Door, FileDoor};
use cgs::kit::{Check, Env, Generator, Made, MadeOutput, Make};
use cgs::noun::{By, Declaration, Determinism, KindDecl, Order, OrderId, Rights, Styles};
use cgs::parts::{LocalParts, Parts};
use cgs::sink::MemorySink;
use cgs::store::FsStore;
use cgs::tools::{LocalTools, ToolBuilt, ToolFacts};
use cgs_colour::Rgba;
use cgsp::brief::MarkRole;
use cgsp::plan::{PDF_MEDIA_TYPE, PT_PER_MM, PlannedBlock, PrintPlan, ToolMark, ToolResult};
use serde_json::{Map, json};

pub fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("cgsp-test-{label}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// The fonts that `fixtures/door.json` and the answers made from it list, written out once.
fn fonts_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = temp_dir("fonts");
        cgs_testfonts::write(&dir).unwrap();
        dir
    })
}

/// A door that answers with a saved bundle and hands over the test fonts.
pub fn file_door(bundle: impl Into<PathBuf>) -> FileDoor {
    FileDoor::new(bundle).with_files(fonts_dir())
}

/// `fixtures/door.json` with its files beside it, for what takes the path of a saved answer.
pub fn saved_door() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let dir = temp_dir("saved-door");
        let path = dir.join("door.json");
        let answer = std::fs::read("tests/it/fixtures/door.json").unwrap();
        let answer = serde_json::from_slice(&answer).unwrap();
        cgs_testfonts::save(&path, &answer, &[]).unwrap();
        path
    })
}

pub struct World {
    pub root: PathBuf,
    pub store: FsStore,
    pub sink: MemorySink,
    pub parts: LocalParts,
    pub tools: LocalTools,
}

impl World {
    pub fn new(label: &str) -> Self {
        let root = temp_dir(label);
        let store = FsStore::new(root.join("store"));
        let sink = MemorySink::default();
        let parts = default_parts(&root);
        let tools = stand_in_tools();
        Self {
            root,
            store,
            sink,
            parts,
            tools,
        }
    }

    pub fn env<'a>(&'a self, order: &Order, door: &'a dyn Door) -> Env<'a> {
        let mut env = Env::new(
            &self.store,
            &self.sink,
            door,
            Context {
                actor: Actor::rule("cgs.p.test"),
                cause: Cause::Outside(External::new("test", "cgsp", "run").unwrap()),
                run: None,
                key: IdempotencyKey::new(&format!("k-{}", order.order)).unwrap(),
            },
        );
        env.parts = Some(&self.parts);
        env.tools = Some(&self.tools);
        env
    }

    pub fn env_with_parts<'a>(
        &'a self,
        order: &Order,
        door: &'a dyn Door,
        parts: &'a dyn Parts,
    ) -> Env<'a> {
        let mut env = self.env(order, door);
        env.parts = Some(parts);
        env
    }
}

struct NullPartGen(&'static str, &'static str);

impl Generator for NullPartGen {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.0.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.1.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: true,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }

    fn assemble(&self, _make: &Make<'_>) -> cgs::Result<Made> {
        Ok(Made {
            outputs: vec![MadeOutput {
                role: "text".to_owned(),
                bytes: b"stub".to_vec(),
                media_type: "text/plain".to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            alt: BTreeMap::from([("en".to_owned(), "stub".to_owned())]),
            captions: Vec::new(),
            language: Some("en".to_owned()),
            rights: Rights {
                holder: "House".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings: Map::new(),
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: Vec::new(),
        })
    }
}

pub fn default_parts(root: &Path) -> LocalParts {
    let mut lp = LocalParts::new()
        .route(
            "text.passage",
            root.join("cgst"),
            root.join("st-t"),
            NullPartGen("t", "text.passage"),
        )
        .route(
            "image.picture",
            root.join("cgsi"),
            root.join("st-i"),
            NullPartGen("i", "image.picture"),
        )
        .route(
            "report.document",
            root.join("cgsr"),
            root.join("st-r"),
            NullPartGen("r", "report.document"),
        );
    for (idx, gkind) in [
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
    ]
    .iter()
    .enumerate()
    {
        lp = lp.route(
            *gkind,
            root.join(format!("cgsg-{idx}")),
            root.join(format!("st-g-{idx}")),
            NullPartGen("g", gkind),
        );
    }
    lp
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn stand_in_facts() -> ToolFacts {
    let mut extra = Map::new();
    extra.insert("backend".to_owned(), json!("pure-rust-pdf-1.4"));
    extra.insert("pdfVersion".to_owned(), json!("1.4"));
    ToolFacts {
        name: "typst".to_owned(),
        version: "0.1.0".to_owned(),
        extra,
    }
}

pub fn pack_tool_built(
    work_dir: &Path,
    pdf_bytes: Vec<u8>,
    media_type: String,
    marks: Vec<ToolMark>,
) -> cgs::Result<ToolBuilt> {
    let out_dir = work_dir.join("out");
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| cgs::Refusal::unavailable(format!("{}: {e}", out_dir.display())))?;
    std::fs::write(out_dir.join("standin.pdf"), pdf_bytes)
        .map_err(|e| cgs::Refusal::unavailable(format!("write standin.pdf: {e}")))?;
    let result = serde_json::to_value(ToolResult {
        pdf_path: "standin.pdf".to_owned(),
        pdf_media_type: media_type,
        marks,
    })
    .unwrap();
    Ok(ToolBuilt { result, out_dir })
}

pub fn stand_in_tools() -> LocalTools {
    LocalTools::new().register("typst", Ok(stand_in_facts()), |plan_val, work_dir| {
        let plan: PrintPlan = serde_json::from_value(plan_val.clone()).unwrap();
        let (pdf_bytes, marks) = render_standin_pdf(&plan);
        pack_tool_built(work_dir, pdf_bytes, PDF_MEDIA_TYPE.to_owned(), marks)
    })
}

pub fn capture_tools(cap: std::sync::Arc<std::sync::Mutex<Option<PrintPlan>>>) -> LocalTools {
    LocalTools::new().register("typst", Ok(stand_in_facts()), move |plan_val, work_dir| {
        let plan: PrintPlan = serde_json::from_value(plan_val.clone()).unwrap();
        *cap.lock().unwrap() = Some(plan.clone());
        let (pdf_bytes, marks) = render_standin_pdf(&plan);
        pack_tool_built(work_dir, pdf_bytes, PDF_MEDIA_TYPE.to_owned(), marks)
    })
}

pub fn render_standin_pdf(plan: &PrintPlan) -> (Vec<u8>, Vec<ToolMark>) {
    let look = &plan.design["look"];
    let ground_rgb = hex_rgb01(look["ground"].as_str().unwrap_or("#FFFFFF"));
    let surface_rgb = hex_rgb01(look["surface"].as_str().unwrap_or("#F8FAFC"));
    let ink_rgb = hex_rgb01(look["ink"].as_str().unwrap_or("#0F172A"));
    let muted_rgb = hex_rgb01(look["inkMuted"].as_str().unwrap_or("#475569"));
    let accent_rgb = hex_rgb01(look["accentText"].as_str().unwrap());
    let border_rgb = hex_rgb01(look["border"].as_str().unwrap_or("#CBD5E1"));
    let polarity = look["polarity"].as_str().unwrap_or("light");
    let body_pt = look["typeBasePx"].as_f64().unwrap_or(14.0) * (72.0 / 96.0);
    let rule_rgb = hex_rgb01(look["rule"].as_str().unwrap());
    let pick_font = |arr_key: &str, bold: bool| -> &'static str {
        // The whole list: its head is the family that was taken, the look's own wish follows.
        let is_serif = look[arr_key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
            .map(str::to_ascii_lowercase)
            .any(|face| {
                face.contains("serif") && !face.contains("sans")
                    || face.contains("times")
                    || face.contains("georgia")
                    || face.contains("garamond")
            });
        match (is_serif, bold) {
            (true, false) => "Times-Roman",
            (true, true) => "Times-Bold",
            (false, false) => "Helvetica",
            (false, true) => "Helvetica-Bold",
        }
    };
    let f1_base = pick_font("bodyFace", false);
    let f2_base = pick_font("displayFace", true);
    let column_rule = plan.design["page"]["columnRule"].as_str().unwrap_or("none");
    let _ = border_rgb;

    let mut marks = Vec::new();
    let total_pages = plan.pages.len().max(1) as u64;
    marks.push(ToolMark {
        id: "page".to_owned(),
        role: MarkRole::Page,
        page: 1,
        x_mm: None,
        y_mm: None,
        width_mm: None,
        height_mm: None,
        length: Some(total_pages),
        words: Some(format!("{total_pages} page(s)")),
    });

    // Build PDF objects:
    // 1: Catalog, 2: Pages, 3: Font F1 (Helvetica), 4: Font F2 (Helvetica-Bold), 5: Font F3 (Courier),
    // 6: Info, then pairs of (Page, ContentStream) per page.
    let mut objects: Vec<(u32, String)> = Vec::new();
    let mut page_obj_ids = Vec::new();
    let mut next_id = 7u32;

    for pg in &plan.pages {
        let bleed_pt = pg.bleed_mm * PT_PER_MM;
        let trim_w_pt = pg.trim_width_mm * PT_PER_MM;
        let trim_h_pt = pg.trim_height_mm * PT_PER_MM;
        let media_w_pt = trim_w_pt + 2.0 * bleed_pt;
        let media_h_pt = trim_h_pt + 2.0 * bleed_pt;

        let mut stream = String::new();
        if pg.page_type != "blank" {
            if polarity == "dark" || ground_rgb != [1.0, 1.0, 1.0] {
                stream.push_str(&format!(
                    "{:.3} {:.3} {:.3} rg\n0 0 {:.2} {:.2} re f\n",
                    ground_rgb[0], ground_rgb[1], ground_rgb[2], media_w_pt, media_h_pt
                ));
            }

            let to_pdf_x = |x_mm: f64| (pg.bleed_mm + x_mm) * PT_PER_MM;
            let to_pdf_y = |y_top_mm: f64| (pg.bleed_mm + pg.trim_height_mm - y_top_mm) * PT_PER_MM;

            // Fold marks along left trim edge.
            if !pg.fold_marks.is_empty() {
                stream.push_str(&format!(
                    "{:.3} {:.3} {:.3} RG 0.5 w\n",
                    ink_rgb[0], ink_rgb[1], ink_rgb[2]
                ));
                for fm in &pg.fold_marks {
                    let y = to_pdf_y(fm.y_mm);
                    let x0 = to_pdf_x(2.0);
                    let x1 = to_pdf_x(7.0);
                    stream.push_str(&format!("{x0:.2} {y:.2} m {x1:.2} {y:.2} l S\n"));
                }
            }

            // Running header & footer.
            if let Some(hdr) = &pg.header {
                let hy = to_pdf_y((pg.margin_top_mm * 0.55).max(5.0));
                draw_furniture_text(
                    &mut stream,
                    hdr,
                    pg.body_x_mm,
                    pg.body_width_mm,
                    hy,
                    muted_rgb,
                    (body_pt * 0.85).max(7.5),
                    &to_pdf_x,
                );
                let rule_y = to_pdf_y((pg.margin_top_mm - 2.0).max(8.0));
                draw_horiz_rule(
                    &mut stream,
                    &hdr.rule,
                    to_pdf_x(pg.body_x_mm),
                    to_pdf_x(pg.body_x_mm + pg.body_width_mm),
                    rule_y,
                    rule_rgb,
                );
            }
            if let Some(ftr) = &pg.footer {
                let fy = to_pdf_y(pg.trim_height_mm - (pg.margin_bottom_mm * 0.45).max(5.0));
                draw_furniture_text(
                    &mut stream,
                    ftr,
                    pg.body_x_mm,
                    pg.body_width_mm,
                    fy,
                    muted_rgb,
                    (body_pt * 0.85).max(7.5),
                    &to_pdf_x,
                );
                let rule_y = to_pdf_y(pg.trim_height_mm - pg.margin_bottom_mm + 2.0);
                draw_horiz_rule(
                    &mut stream,
                    &ftr.rule,
                    to_pdf_x(pg.body_x_mm),
                    to_pdf_x(pg.body_x_mm + pg.body_width_mm),
                    rule_y,
                    rule_rgb,
                );
            }

            // Vertical column rules when columns > 1 and page has paragraphs.
            let has_paras = pg
                .blocks
                .iter()
                .any(|b| matches!(b, PlannedBlock::Paragraph { .. }));
            if has_paras && pg.columns.len() > 1 && column_rule != "none" {
                let top_y = to_pdf_y(pg.body_y_mm);
                let bot_y = to_pdf_y(pg.body_y_mm + pg.body_height_mm);
                stream.push_str(&format!(
                    "{:.3} {:.3} {:.3} RG 0.5 w\n",
                    rule_rgb[0], rule_rgb[1], rule_rgb[2]
                ));
                for pair in pg.columns.windows(2) {
                    let mid_x = to_pdf_x((pair[0].x_mm + pair[0].width_mm + pair[1].x_mm) * 0.5);
                    if column_rule == "double" {
                        stream.push_str(&format!(
                            "{:.2} {top_y:.2} m {:.2} {bot_y:.2} l S\n{:.2} {top_y:.2} m {:.2} {bot_y:.2} l S\n",
                            mid_x - 1.2,
                            mid_x - 1.2,
                            mid_x + 1.2,
                            mid_x + 1.2
                        ));
                    } else {
                        stream.push_str(&format!(
                            "{mid_x:.2} {top_y:.2} m {mid_x:.2} {bot_y:.2} l S\n"
                        ));
                    }
                }
            }

            for blk in &pg.blocks {
                match blk {
                    PlannedBlock::Title {
                        title,
                        subtitle,
                        author,
                        brand_name,
                        brand_slogan,
                        x_mm,
                        y_mm,
                        font_pt,
                        ..
                    } => {
                        let tx = to_pdf_x(*x_mm);
                        let mut ty = to_pdf_y(*y_mm + (*font_pt / PT_PER_MM));
                        draw_text(&mut stream, "F2", *font_pt, tx, ty, ink_rgb, title);
                        if let Some(sub) = subtitle {
                            ty -= *font_pt * 1.3;
                            draw_text(&mut stream, "F1", body_pt + 1.0, tx, ty, muted_rgb, sub);
                        }
                        if let Some(bn) = brand_name {
                            ty -= body_pt * 1.3;
                            let line = match brand_slogan {
                                Some(sl) => format!("{bn} - {sl}"),
                                None => bn.clone(),
                            };
                            draw_text(&mut stream, "F2", body_pt, tx, ty, accent_rgb, &line);
                        } else if let Some(sl) = brand_slogan {
                            ty -= body_pt * 1.3;
                            draw_text(&mut stream, "F1", body_pt, tx, ty, accent_rgb, sl);
                        }
                        if let Some(au) = author {
                            ty -= body_pt * 1.2;
                            draw_text(&mut stream, "F1", body_pt, tx, ty, muted_rgb, au);
                        }
                    }
                    PlannedBlock::Heading {
                        section_id,
                        text,
                        x_mm,
                        y_mm,
                        font_pt,
                        ..
                    } => {
                        marks.push(ToolMark {
                            id: format!("page:{section_id}"),
                            role: MarkRole::Page,
                            page: pg.page_number,
                            x_mm: Some(*x_mm),
                            y_mm: Some(*y_mm),
                            width_mm: None,
                            height_mm: None,
                            length: Some(1),
                            words: Some(text.clone()),
                        });
                        draw_text(
                            &mut stream,
                            "F2",
                            *font_pt,
                            to_pdf_x(*x_mm),
                            to_pdf_y(*y_mm + (*font_pt / PT_PER_MM)),
                            ink_rgb,
                            text,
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
                        ..
                    } => {
                        let line_mm = leading_pt / PT_PER_MM;
                        for (li, line) in lines.iter().enumerate() {
                            let first_indent = if li == 0 { *indent_mm } else { 0.0 };
                            let x_off_mm = match alignment.as_str() {
                                "right" => {
                                    let est_w =
                                        line.chars().count() as f64 * (font_pt * 0.45 / PT_PER_MM);
                                    (width_mm - est_w).max(0.0)
                                }
                                "centre" => {
                                    let est_w =
                                        line.chars().count() as f64 * (font_pt * 0.45 / PT_PER_MM);
                                    ((width_mm - est_w) * 0.5).max(0.0)
                                }
                                _ => first_indent,
                            };
                            let lx = to_pdf_x(*x_mm + x_off_mm);
                            let ly = to_pdf_y(*y_mm + (li as f64 + 0.8) * line_mm);
                            draw_text(&mut stream, "F1", *font_pt, lx, ly, ink_rgb, line);
                        }
                    }
                    PlannedBlock::Figure {
                        figure_id,
                        caption,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        ..
                    } => {
                        marks.push(ToolMark {
                            id: format!("figure:{figure_id}"),
                            role: MarkRole::Figure,
                            page: pg.page_number,
                            x_mm: Some(*x_mm),
                            y_mm: Some(*y_mm),
                            width_mm: Some(*width_mm),
                            height_mm: Some(*height_mm),
                            length: Some(1),
                            words: Some(caption.clone()),
                        });
                        let rx = to_pdf_x(*x_mm);
                        let ry = to_pdf_y(*y_mm + *height_mm - 6.0);
                        let rw = *width_mm * PT_PER_MM;
                        let rh = (*height_mm - 8.0).max(8.0) * PT_PER_MM;
                        stream.push_str(&format!(
                            "{:.3} {:.3} {:.3} rg\n{rx:.2} {ry:.2} {rw:.2} {rh:.2} re f\n",
                            surface_rgb[0], surface_rgb[1], surface_rgb[2]
                        ));
                        draw_text(
                            &mut stream,
                            "F1",
                            (body_pt * 0.9).max(8.0),
                            to_pdf_x((*x_mm).max(pg.body_x_mm)),
                            to_pdf_y(*y_mm + *height_mm - 1.5),
                            ink_rgb,
                            caption,
                        );
                    }
                    PlannedBlock::Table {
                        headers,
                        rows,
                        x_mm,
                        y_mm,
                        width_mm,
                        ..
                    } => {
                        let col_w = *width_mm / headers.len().max(1) as f64;
                        let row_h = 5.5;
                        for (ci, h) in headers.iter().enumerate() {
                            draw_text(
                                &mut stream,
                                "F2",
                                (body_pt * 0.9).max(8.0),
                                to_pdf_x(*x_mm + ci as f64 * col_w),
                                to_pdf_y(*y_mm + 4.0),
                                ink_rgb,
                                h,
                            );
                        }
                        for (ri, r) in rows.iter().enumerate() {
                            for (ci, cell) in r.iter().enumerate() {
                                draw_text(
                                    &mut stream,
                                    "F1",
                                    (body_pt * 0.9).max(8.0),
                                    to_pdf_x(*x_mm + ci as f64 * col_w),
                                    to_pdf_y(*y_mm + 4.0 + (ri as f64 + 1.0) * row_h),
                                    ink_rgb,
                                    cell,
                                );
                            }
                        }
                    }
                    PlannedBlock::Callout {
                        title,
                        body,
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        ..
                    } => {
                        let rx = to_pdf_x(*x_mm);
                        let ry = to_pdf_y(*y_mm + *height_mm);
                        let rw = *width_mm * PT_PER_MM;
                        let rh = *height_mm * PT_PER_MM;
                        stream.push_str(&format!(
                            "{:.3} {:.3} {:.3} rg\n{rx:.2} {ry:.2} {rw:.2} {rh:.2} re f\n",
                            surface_rgb[0], surface_rgb[1], surface_rgb[2]
                        ));
                        let label = match title {
                            Some(t) => format!("{t}: {body}"),
                            None => body.clone(),
                        };
                        draw_text(
                            &mut stream,
                            "F1",
                            (body_pt * 0.95).max(8.0),
                            to_pdf_x(*x_mm + 2.0),
                            to_pdf_y(*y_mm + 5.0),
                            ink_rgb,
                            &label,
                        );
                    }
                    PlannedBlock::Note {
                        note_id,
                        text,
                        x_mm,
                        y_mm,
                        ..
                    } => {
                        draw_text(
                            &mut stream,
                            "F1",
                            (body_pt * 0.85).max(7.5),
                            to_pdf_x(*x_mm),
                            to_pdf_y(*y_mm + 3.0),
                            muted_rgb,
                            &format!("[{note_id}] {text}"),
                        );
                    }
                }
            }
        }

        let page_id = next_id;
        let content_id = next_id + 1;
        next_id += 2;
        page_obj_ids.push(page_id);

        let boxes = if pg.bleed_mm > 0.0 {
            format!(
                "/MediaBox [0 0 {media_w_pt:.2} {media_h_pt:.2}] /BleedBox [0 0 {media_w_pt:.2} {media_h_pt:.2}] /TrimBox [{bleed_pt:.2} {bleed_pt:.2} {:.2} {:.2}]",
                bleed_pt + trim_w_pt,
                bleed_pt + trim_h_pt
            )
        } else {
            format!(
                "/MediaBox [0 0 {media_w_pt:.2} {media_h_pt:.2}] /TrimBox [0 0 {media_w_pt:.2} {media_h_pt:.2}]"
            )
        };

        objects.push((
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R {boxes} /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {content_id} 0 R >>"
            ),
        ));
        objects.push((
            content_id,
            format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()),
        ));
    }

    let lang_entry = plan
        .language
        .as_deref()
        .map(|l| format!(" /Lang ({})", escape_pdf_str(l)))
        .unwrap_or_default();
    let kids: Vec<String> = page_obj_ids.iter().map(|id| format!("{id} 0 R")).collect();
    let mut all_objs = vec![
        (
            1u32,
            format!("<< /Type /Catalog /Pages 2 0 R{lang_entry} >>"),
        ),
        (
            2u32,
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                page_obj_ids.len()
            ),
        ),
        (
            3u32,
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f1_base} >>"),
        ),
        (
            4u32,
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f2_base} >>"),
        ),
        (
            5u32,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_owned(),
        ),
        (
            6u32,
            format!("<< /Title ({}) >>", escape_pdf_str(&plan.title)),
        ),
    ];
    all_objs.extend(objects);
    all_objs.sort_by_key(|(id, _)| *id);

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(all_objs.len() + 1);
    offsets.push(0usize);
    for (id, body) in &all_objs {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{id} 0 obj\n{body}\nendobj\n"));
    }
    let xref_pos = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        all_objs.len() + 1
    ));
    for off in offsets.iter().skip(1) {
        pdf.push_str(&format!("{off:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
        all_objs.len() + 1
    ));

    // Deduplicate page:<section> marks keeping first occurrence.
    let mut seen = BTreeMap::new();
    let mut dedup_marks = Vec::new();
    for m in marks {
        if let std::collections::btree_map::Entry::Vacant(e) = seen.entry(m.id.clone()) {
            e.insert(true);
            dedup_marks.push(m);
        }
    }

    (pdf.into_bytes(), dedup_marks)
}

#[allow(clippy::too_many_arguments)]
fn draw_furniture_text(
    stream: &mut String,
    f: &cgsp::plan::RunningFurniture,
    body_x_mm: f64,
    body_w_mm: f64,
    y_pt: f64,
    rgb: [f64; 3],
    font_pt: f64,
    to_pdf_x: &dyn Fn(f64) -> f64,
) {
    if let Some(txt) = &f.left_text {
        draw_text(stream, "F1", font_pt, to_pdf_x(body_x_mm), y_pt, rgb, txt);
    }
    if let Some(txt) = &f.centre_text {
        draw_text(
            stream,
            "F1",
            font_pt,
            to_pdf_x(body_x_mm + body_w_mm * 0.4),
            y_pt,
            rgb,
            txt,
        );
    }
    if let Some(txt) = &f.right_text {
        let x = to_pdf_x(body_x_mm + body_w_mm) - (txt.chars().count() as f64 * font_pt * 0.45);
        draw_text(
            stream,
            "F1",
            font_pt,
            x.max(to_pdf_x(body_x_mm)),
            y_pt,
            rgb,
            txt,
        );
    }
}

fn draw_horiz_rule(
    stream: &mut String,
    rule: &str,
    x0_pt: f64,
    x1_pt: f64,
    y_pt: f64,
    rgb: [f64; 3],
) {
    match rule {
        "hairline" => stream.push_str(&format!(
            "{:.3} {:.3} {:.3} RG 0.5 w\n{x0_pt:.2} {y_pt:.2} m {x1_pt:.2} {y_pt:.2} l S\n",
            rgb[0], rgb[1], rgb[2]
        )),
        "double" => stream.push_str(&format!(
            "{:.3} {:.3} {:.3} RG 0.5 w\n{x0_pt:.2} {y_pt:.2} m {x1_pt:.2} {y_pt:.2} l S\n{x0_pt:.2} {:.2} m {x1_pt:.2} {:.2} l S\n",
            rgb[0],
            rgb[1],
            rgb[2],
            y_pt - 1.5,
            y_pt - 1.5
        )),
        _ => {}
    }
}

fn draw_text(
    stream: &mut String,
    font: &str,
    size_pt: f64,
    x_pt: f64,
    y_pt: f64,
    rgb: [f64; 3],
    text: &str,
) {
    let esc = escape_pdf_str(text);
    stream.push_str(&format!(
        "BT /{font} {size_pt:.2} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {x_pt:.2} {y_pt:.2} Tm ({esc}) Tj ET\n",
        rgb[0], rgb[1], rgb[2]
    ));
}

fn escape_pdf_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn hex_rgb01(hex: &str) -> [f64; 3] {
    let c = Rgba::parse(hex).unwrap_or(Rgba::rgb(15, 23, 42));
    [
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
    ]
}

pub fn make_order(kind: &str, brief: serde_json::Value) -> Order {
    serde_json::from_value(serde_json::json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": kind,
        "brief": brief,
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap()
}

pub fn base_brief() -> serde_json::Value {
    serde_json::json!({
        "title": "Standard Print Test Document",
        "summary": "Multi-section print layout verification document.",
        "documentKind": "report",
        "author": "Operations Desk",
        "date": "2026-12-28",
        "reference": "PRN-100",
        "copyright": "Copyright House",
        "contact": "House Press, Zurich",
        "sections": [
            {
                "id": "intro",
                "title": "Introduction and system overview",
                "paragraphs": [
                    "First paragraph explaining system boundaries, calibration baselines, and operator responsibilities across cold-weather deployments.",
                    "Second paragraph detailing periodic inspection intervals, pressure thresholds, and emergency isolation procedures for field crews."
                ],
                "notes": [
                    { "id": "n1", "text": "Reference note for field calibration." }
                ]
            },
            {
                "id": "details",
                "title": "Detailed measurements",
                "paragraphs": [
                    "Measured flow curves confirm linear valve response between twenty and eighty percent stroke across all test rigs."
                ]
            }
        ],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    })
}
