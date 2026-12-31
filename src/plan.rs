//! Compiles a `print.document` brief + resolved `cds` style + inputs + contracted parts
//! (`text.passage`, `image.picture`, `graphic.*`, `report.document`) into a deterministic [`PrintPlan`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cgs::kit::{InputBlob, Make, PartsCall};
use cgs::noun::{Mark, MarkKind, MarkPosition};
use cgs::parts::{PartOrder, PartWork};
use cgs::{Refusal, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::brief::{BriefRights, DocumentKind, FigureSpec, FloatWidth, PrintBrief, TableSpec};
use crate::style::{self, PT_PER_CSS_PX, ResolvedPrintStyle};
use crate::tone;

pub const PT_PER_MM: f64 = 72.0 / 25.4;
pub const PDF_MEDIA_TYPE: &str = "application/pdf";

/// Page or figure landmark returned by a print rendering tool in `out/result.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolMark {
    pub id: String,
    pub role: crate::brief::MarkRole,
    pub page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
}

/// Output descriptor written to `out/result.json` by a print rendering tool.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResult {
    pub pdf_path: String,
    #[serde(default = "default_pdf_media_type")]
    pub pdf_media_type: String,
    #[serde(default)]
    pub marks: Vec<ToolMark>,
}

fn default_pdf_media_type() -> String {
    PDF_MEDIA_TYPE.to_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanInput {
    pub role: String,
    pub media_type: String,
    pub path: String,
    pub digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedPart {
    pub role: String,
    pub kind: String,
    pub work: String,
    pub version: u32,
    pub rough: bool,
    pub media_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoldMark {
    pub label: String,
    pub y_mm: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnRectMm {
    pub index: u32,
    pub x_mm: f64,
    pub width_mm: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarginColumnRectMm {
    pub side: String,
    pub x_mm: f64,
    pub width_mm: f64,
    pub gap_mm: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningFurniture {
    pub place: String,
    pub rule: String,
    pub left_text: Option<String>,
    pub centre_text: Option<String>,
    pub right_text: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PlannedBlock {
    #[serde(rename_all = "camelCase")]
    Title {
        title: String,
        subtitle: Option<String>,
        author: Option<String>,
        date: Option<String>,
        brand_name: Option<String>,
        brand_slogan: Option<String>,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        font_pt: f64,
        #[serde(default)]
        weight: f64,
        #[serde(default)]
        tracking_em: f64,
    },
    #[serde(rename_all = "camelCase")]
    Heading {
        section_id: String,
        level: u32,
        text: String,
        placement: String,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        font_pt: f64,
        #[serde(default)]
        weight: f64,
        #[serde(default)]
        tracking_em: f64,
    },
    #[serde(rename_all = "camelCase")]
    Paragraph {
        section_id: String,
        column: u32,
        lines: Vec<String>,
        indent_mm: f64,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
        font_pt: f64,
        leading_pt: f64,
        alignment: String,
        #[serde(default)]
        weight: f64,
    },
    #[serde(rename_all = "camelCase")]
    Figure {
        figure_id: String,
        section_id: String,
        caption: String,
        alt: Option<String>,
        float_width: String,
        asset_path: Option<String>,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    #[serde(rename_all = "camelCase")]
    Table {
        table_id: String,
        section_id: String,
        caption: Option<String>,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    #[serde(rename_all = "camelCase")]
    Callout {
        section_id: String,
        title: Option<String>,
        body: String,
        tone: Option<String>,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
    #[serde(rename_all = "camelCase")]
    Note {
        note_id: String,
        section_id: String,
        placement: String,
        text: String,
        x_mm: f64,
        y_mm: f64,
        width_mm: f64,
        height_mm: f64,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPage {
    pub page_number: u32,
    pub folio: String,
    pub parity: String,
    pub page_type: String,
    pub trim_width_mm: f64,
    pub trim_height_mm: f64,
    pub bleed_mm: f64,
    pub margin_top_mm: f64,
    pub margin_bottom_mm: f64,
    pub margin_left_mm: f64,
    pub margin_right_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_column: Option<MarginColumnRectMm>,
    pub body_x_mm: f64,
    pub body_y_mm: f64,
    pub body_width_mm: f64,
    pub body_height_mm: f64,
    pub columns: Vec<ColumnRectMm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flowlines_mm: Vec<f64>,
    #[serde(default)]
    pub grid_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<RunningFurniture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<RunningFurniture>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fold_marks: Vec<FoldMark>,
    pub blocks: Vec<PlannedBlock>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineSectionPlan {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPlan {
    pub contract: u16,
    pub kind: String,
    pub rough: bool,
    pub document_kind: DocumentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub summary: String,
    pub author: Option<String>,
    pub date: Option<String>,
    pub reference: Option<String>,
    pub copyright: Option<String>,
    pub contact: Option<String>,
    pub recipient: Option<String>,
    pub continuous: bool,
    #[serde(default)]
    pub outline_plan: Vec<OutlineSectionPlan>,
    pub pages: Vec<PlannedPage>,
    pub parts: Vec<AttachedPart>,
    pub inputs: Vec<PlanInput>,
    pub design: Value,
    pub words: Vec<String>,
}

pub struct CompiledPlan {
    pub print_plan: PrintPlan,
    pub marks: Vec<Mark>,
    pub brief_alt: Option<BTreeMap<String, String>>,
    pub people: Vec<String>,
    pub used_part_works: Vec<PartWork>,
}

struct ResolvedFigure {
    id: String,
    caption: String,
    alt: Option<String>,
    width: FloatWidth,
    asset_path: Option<String>,
    intrinsic_aspect: Option<f64>,
}

struct ResolvedSection {
    id: String,
    title: String,
    level: u32,
    page_type: Option<String>,
    paragraphs: Vec<String>,
    figures: Vec<ResolvedFigure>,
    tables: Vec<TableSpec>,
    callouts: Vec<(Option<String>, String, Option<String>)>,
    notes: Vec<(String, String)>,
    outline_meta: Option<OutlineSectionPlan>,
}

pub fn compile(
    make: &Make<'_>,
    style: &ResolvedPrintStyle,
    work_dir: &Path,
) -> Result<CompiledPlan> {
    let brief = PrintBrief::from_map(&make.order.brief, make.order.rough)?;
    validate_style_before_parts(style, make.inputs)?;
    let staged_inputs = stage_inputs(make.inputs, work_dir)?;
    stage_fonts(make.inputs, work_dir)?;
    let mut words: Vec<String> = make.person_words.iter().map(|n| n.text.clone()).collect();
    words.extend(style.entry_words.iter().cloned());

    let (mut sections, attached_parts, used_part_works) =
        resolve_sections_and_parts(make, &brief, style, work_dir, &staged_inputs)?;

    if sections.is_empty() && make.order.rough {
        sections.push(ResolvedSection {
            id: "rough-outline".to_owned(),
            title: format_doc_text(&brief.title, style),
            level: 1,
            page_type: Some("opener".to_owned()),
            paragraphs: vec![tone::apply_prefer_words(
                &brief.summary,
                &style.tone.prefer_words,
            )],
            figures: Vec::new(),
            tables: Vec::new(),
            callouts: Vec::new(),
            notes: Vec::new(),
            outline_meta: None,
        });
    }

    let outline_plan: Vec<OutlineSectionPlan> = sections
        .iter()
        .filter_map(|s| s.outline_meta.clone())
        .collect();
    let pages = paginate(&brief, &sections, style);
    let marks = build_marks(&pages, &sections);

    let language = make
        .order
        .language
        .clone()
        .or_else(|| style.tone.language_tag.clone());

    let print_plan = PrintPlan {
        contract: cgs::CONTRACT,
        kind: make.order.kind.clone(),
        rough: make.order.rough,
        document_kind: brief.document_kind,
        language,
        title: format_doc_text(&brief.title, style),
        subtitle: brief
            .subtitle
            .as_deref()
            .map(|s| tone::apply_prefer_words(s, &style.tone.prefer_words)),
        summary: brief.summary.clone(),
        author: brief.author.clone(),
        date: brief.date.clone(),
        reference: brief.reference.clone(),
        copyright: brief.copyright.clone(),
        contact: brief.contact.clone(),
        recipient: brief.recipient.clone(),
        continuous: style.page.continuous,
        outline_plan,
        pages,
        parts: attached_parts,
        inputs: staged_inputs.all,
        design: style.design_json(),
        words,
    };

    Ok(CompiledPlan {
        print_plan,
        marks,
        brief_alt: brief.alt.clone(),
        people: brief.people.clone(),
        used_part_works,
    })
}

fn format_doc_text(raw: &str, style: &ResolvedPrintStyle) -> String {
    let swapped = tone::apply_prefer_words(raw, &style.tone.prefer_words);
    match &style.tone.heading_case {
        Some(hc) => tone::format_heading(&swapped, hc),
        None => swapped,
    }
}

fn sanitize_role_stem(role: &str) -> String {
    role.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

struct StagedAssetEntry {
    plan_input: PlanInput,
    aspect: Option<f64>,
    output_role: Option<String>,
}

struct StagedInputs {
    primary: BTreeMap<String, PlanInput>,
    all: Vec<PlanInput>,
    companions: Vec<StagedAssetEntry>,
}

fn stage_inputs(
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    work_dir: &Path,
) -> Result<StagedInputs> {
    if inputs.is_empty() {
        return Ok(StagedInputs {
            primary: BTreeMap::new(),
            all: Vec::new(),
            companions: Vec::new(),
        });
    }
    let dir = work_dir.join("inputs");
    std::fs::create_dir_all(&dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", dir.display())))?;
    let mut primary = BTreeMap::new();
    let mut all = Vec::new();
    let mut companions = Vec::new();
    for (idx, (role, blobs)) in inputs.iter().enumerate() {
        let safe_role = sanitize_role_stem(role);
        for (b_idx, blob) in blobs.iter().enumerate() {
            let ext = match blob.descriptor.media_type.as_str() {
                "image/png" => "png",
                "image/jpeg" => "jpg",
                "image/svg+xml" => "svg",
                "text/markdown" => "md",
                "text/plain" => "txt",
                "application/json" => "json",
                "font/ttf" | "application/font-sfnt" | "application/x-font-ttf" => "ttf",
                "font/otf" | "application/vnd.ms-opentype" | "application/x-font-opentype" => "otf",
                _ => "bin",
            };
            let rel = if b_idx == 0 {
                format!("inputs/{idx:02}-{safe_role}.{ext}")
            } else {
                format!("inputs/{idx:02}-{b_idx:02}-{safe_role}.{ext}")
            };
            std::fs::write(work_dir.join(&rel), &blob.bytes)
                .map_err(|e| Refusal::unavailable(format!("{rel}: {e}")))?;
            let plan_input = PlanInput {
                role: role.clone(),
                media_type: blob.descriptor.media_type.clone(),
                path: rel,
                digest: blob.descriptor.digest.to_string(),
            };
            let aspect = blob
                .output
                .as_ref()
                .and_then(|o| o.pixels)
                .map(|p| (p.width as f64 / p.height.max(1) as f64).clamp(0.25, 4.0))
                .or_else(|| raster_aspect_from_bytes(&blob.bytes));
            let output_role = blob.output.as_ref().map(|o| o.role.clone());
            if b_idx == 0 {
                primary.insert(role.clone(), plan_input.clone());
            }
            all.push(plan_input.clone());
            companions.push(StagedAssetEntry {
                plan_input,
                aspect,
                output_role,
            });
        }
    }
    Ok(StagedInputs {
        primary,
        all,
        companions,
    })
}

const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    (
        "NotoSans-Regular.ttf",
        include_bytes!("../fonts/NotoSans-Regular.ttf"),
    ),
    (
        "NotoSans-Bold.ttf",
        include_bytes!("../fonts/NotoSans-Bold.ttf"),
    ),
    (
        "NotoSans-Italic.ttf",
        include_bytes!("../fonts/NotoSans-Italic.ttf"),
    ),
    (
        "NotoSansMono-Regular.ttf",
        include_bytes!("../fonts/NotoSansMono-Regular.ttf"),
    ),
    (
        "NotoSerif-Regular.ttf",
        include_bytes!("../fonts/NotoSerif-Regular.ttf"),
    ),
    (
        "NotoSerif-Bold.ttf",
        include_bytes!("../fonts/NotoSerif-Bold.ttf"),
    ),
    (
        "NotoSerif-Italic.ttf",
        include_bytes!("../fonts/NotoSerif-Italic.ttf"),
    ),
];

fn validate_style_before_parts(
    style: &ResolvedPrintStyle,
    inputs: &BTreeMap<String, Vec<InputBlob>>,
) -> Result<()> {
    let has_font_inputs = inputs.iter().any(|(role, blobs)| {
        matches!(role.as_str(), "font" | "fonts")
            || blobs
                .iter()
                .any(|b| is_font_media_type(&b.descriptor.media_type))
    });
    if !has_font_inputs {
        for (field, stack) in [
            ("look.displayFace", &style.look.display_face),
            ("look.bodyFace", &style.look.body_face),
            ("look.monoFace", &style.look.mono_face),
        ] {
            let resolvable = stack.iter().any(|item| {
                matches!(
                    item.trim().to_ascii_lowercase().as_str(),
                    "noto sans"
                        | "noto serif"
                        | "noto sans mono"
                        | "sans-serif"
                        | "sansserif"
                        | "ui-sans-serif"
                        | "system-ui"
                        | "serif"
                        | "ui-serif"
                        | "monospace"
                        | "ui-monospace"
                )
            });
            if !resolvable {
                return Err(Refusal::invalid(format!(
                    "{field} font stack {:?} has no match in bundled OFL fonts and no font inputs were supplied",
                    stack
                )));
            }
        }
    }
    Ok(())
}

fn is_font_media_type(mt: &str) -> bool {
    mt.starts_with("font/")
        || matches!(
            mt,
            "application/font-sfnt"
                | "application/vnd.ms-opentype"
                | "application/x-font-ttf"
                | "application/x-font-opentype"
        )
}

/// Populates `work_dir/fonts/` with bundled OFL-1.1 fonts plus any font blobs
/// from `make.inputs`, so the engine runs exclusively against the plan folder.
fn stage_fonts(inputs: &BTreeMap<String, Vec<InputBlob>>, work_dir: &Path) -> Result<()> {
    let fonts_dir = work_dir.join("fonts");
    std::fs::create_dir_all(&fonts_dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", fonts_dir.display())))?;
    for (name, bytes) in BUNDLED_FONTS {
        std::fs::write(fonts_dir.join(name), bytes)
            .map_err(|e| Refusal::unavailable(format!("{name}: {e}")))?;
    }
    for (idx, (role, blobs)) in inputs.iter().enumerate() {
        let safe_role = sanitize_role_stem(role);
        for (b_idx, blob) in blobs.iter().enumerate() {
            let mt = blob.descriptor.media_type.as_str();
            let is_font = is_font_media_type(mt) || matches!(role.as_str(), "font" | "fonts");
            if !is_font {
                continue;
            }
            if mt == "font/woff2" {
                return Err(Refusal::invalid(
                    "font/woff2 inputs are not supported; provide font/ttf or font/otf fonts",
                ));
            }
            let ext = match mt {
                "font/otf" | "application/vnd.ms-opentype" | "application/x-font-opentype" => "otf",
                _ => "ttf",
            };
            let filename = format!("input-{idx:02}-{b_idx:02}-{safe_role}.{ext}");
            std::fs::write(fonts_dir.join(&filename), &blob.bytes)
                .map_err(|e| Refusal::unavailable(format!("fonts/{filename}: {e}")))?;
        }
    }
    Ok(())
}

fn ensure_rights(brief_map: &mut Map<String, Value>, rights: &BriefRights) {
    if !brief_map.contains_key("rights") {
        brief_map.insert(
            "rights".to_owned(),
            json!({
                "holder": rights.holder,
                "license": rights.license,
                "territories": rights.territories,
                "audience": rights.audience,
            }),
        );
    }
}

struct PartSpecRef<'a> {
    role: &'a str,
    kind: &'a str,
    brief: Map<String, Value>,
    entries: &'a BTreeMap<String, String>,
    forward_cats: &'a [&'a str],
    words: Option<&'a String>,
    share: Option<&'a crate::brief::BriefShare>,
    rough_override: Option<bool>,
    optional: bool,
}

fn build_part_order(
    make: &Make<'_>,
    spec: PartSpecRef<'_>,
    rights: &BriefRights,
) -> Result<PartOrder> {
    let mut brief_map = spec.brief;
    ensure_rights(&mut brief_map, rights);
    let mut po = PartOrder::new(spec.role, spec.kind).with_brief(brief_map);
    for &cat in spec.forward_cats {
        if !spec.entries.contains_key(cat)
            && let Some(expr) = make.order.entries.get(cat)
        {
            po = po.with_entry(cat, expr);
        }
    }
    for (cat, expr) in spec.entries {
        po = po.with_entry(cat, expr);
    }
    if let Some(w) = spec.words {
        po = po.with_words(w);
    } else if let Some(w) = &make.order.words {
        po = po.with_words(w);
    }
    if make.order.rough {
        if spec.rough_override == Some(false) {
            return Err(Refusal::invalid(format!(
                "rough order cannot contract non-rough part {:?}",
                spec.role
            )));
        }
        if spec.share.is_some() {
            return Err(Refusal::invalid(format!(
                "rough order cannot assign paid share to part {:?}",
                spec.role
            )));
        }
        po = po.rough();
    } else {
        if spec.rough_override == Some(true) {
            return Err(Refusal::invalid(format!(
                "finished print.document cannot contract rough part {:?}",
                spec.role
            )));
        }
        if let Some(share) = spec.share {
            let money = share.to_cgs_money()?;
            po = po.with_share(money);
        }
    }
    if spec.optional {
        po = po.optional();
    }
    Ok(po)
}

fn resolve_sections_and_parts(
    make: &Make<'_>,
    brief: &PrintBrief,
    style: &ResolvedPrintStyle,
    work_dir: &Path,
    staged_inputs: &StagedInputs,
) -> Result<(Vec<ResolvedSection>, Vec<AttachedPart>, Vec<PartWork>)> {
    let mut part_orders: Vec<PartOrder> = Vec::new();
    let mut dependent_markups: Vec<(PartOrder, String, String)> = Vec::new();
    let mut batch1_kinds: BTreeMap<String, String> = BTreeMap::new();
    let mut part_kinds: BTreeMap<String, String> = BTreeMap::new();

    if let Some(rp) = &brief.source_report {
        let mut po = build_part_order(
            make,
            PartSpecRef {
                role: &rp.role,
                kind: "report.document",
                brief: rp.brief.clone(),
                entries: &rp.entries,
                forward_cats: &["brand", "page", "outline", "graphic", "tone", "look"],
                words: rp.words.as_ref(),
                share: rp.share.as_ref(),
                rough_override: rp.rough,
                optional: false,
            },
            &brief.rights,
        )?;
        po = po.with_need_mark("chapter", Some(MarkKind::Place));
        batch1_kinds.insert(rp.role.clone(), "report.document".to_owned());
        part_kinds.insert(rp.role.clone(), "report.document".to_owned());
        part_orders.push(po);
    }

    for sec in &brief.sections {
        if let Some(tp) = &sec.text_part {
            let mut po = build_part_order(
                make,
                PartSpecRef {
                    role: &tp.role,
                    kind: "text.passage",
                    brief: tp.brief.clone(),
                    entries: &tp.entries,
                    forward_cats: &["brand", "tone"],
                    words: tp.words.as_ref(),
                    share: tp.share.as_ref(),
                    rough_override: tp.rough,
                    optional: tp.optional,
                },
                &brief.rights,
            )?;
            po = po.with_need_mark("paragraph", Some(MarkKind::Place));
            batch1_kinds.insert(tp.role.clone(), "text.passage".to_owned());
            part_kinds.insert(tp.role.clone(), "text.passage".to_owned());
            part_orders.push(po);
        }
        for fig in &sec.figures {
            if let Some(gp) = &fig.graphic_part {
                let mut po = build_part_order(
                    make,
                    PartSpecRef {
                        role: &gp.role,
                        kind: &gp.kind,
                        brief: gp.brief.clone(),
                        entries: &gp.entries,
                        forward_cats: &["brand", "graphic", "look", "tone"],
                        words: gp.words.as_ref(),
                        share: gp.share.as_ref(),
                        rough_override: gp.rough,
                        optional: gp.optional,
                    },
                    &brief.rights,
                )?;
                po = po.with_need_mark("canvas", Some(MarkKind::Place));
                part_kinds.insert(gp.role.clone(), gp.kind.clone());
                if let Some(dep_role) = &gp.input_part {
                    let fwd_role = gp
                        .brief
                        .get("picture")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("picture")
                        .to_owned();
                    dependent_markups.push((po, dep_role.clone(), fwd_role));
                } else {
                    batch1_kinds.insert(gp.role.clone(), gp.kind.clone());
                    part_orders.push(po);
                }
            }
            if let Some(ip) = &fig.image_part {
                let mut po = build_part_order(
                    make,
                    PartSpecRef {
                        role: &ip.role,
                        kind: "image.picture",
                        brief: ip.brief.clone(),
                        entries: &ip.entries,
                        forward_cats: &["brand", "image", "look", "tone"],
                        words: ip.words.as_ref(),
                        share: ip.share.as_ref(),
                        rough_override: ip.rough,
                        optional: ip.optional,
                    },
                    &brief.rights,
                )?;
                po = po.with_need_mark("frame", Some(MarkKind::Place));
                batch1_kinds.insert(ip.role.clone(), "image.picture".to_owned());
                part_kinds.insert(ip.role.clone(), "image.picture".to_owned());
                part_orders.push(po);
            }
        }
    }

    // Validate direct inputs, markdown image targets, and static empty sections before contracting
    // or spending on child parts via make.parts.
    if brief.source_report.is_none()
        && let Some(ri) = &brief.source_report_input
    {
        let blobs = make
            .inputs
            .get(ri)
            .ok_or_else(|| Refusal::invalid(format!("unknown sourceReportInput role {ri:?}")))?;
        let blob = blobs
            .iter()
            .find(|b| {
                matches!(
                    b.descriptor.media_type.as_str(),
                    "text/markdown" | "text/plain"
                )
            })
            .or_else(|| blobs.first())
            .ok_or_else(|| Refusal::invalid(format!("unknown sourceReportInput role {ri:?}")))?;
        let md = std::str::from_utf8(&blob.bytes)
            .map_err(|e| Refusal::invalid(format!("sourceReportInput {ri:?} is not UTF-8: {e}")))?;
        validate_markdown_image_targets(md)?;
    }

    for (idx, sec) in brief.sections.iter().enumerate() {
        if let Some(ir) = &sec.input_role {
            let blob = make.inputs.get(ir).and_then(|v| v.first()).ok_or_else(|| {
                Refusal::invalid(format!("section {:?}: unknown inputRole {ir:?}", sec.id))
            })?;
            std::str::from_utf8(&blob.bytes).map_err(|e| {
                Refusal::invalid(format!(
                    "section {:?} inputRole {ir:?} not UTF-8: {e}",
                    sec.id
                ))
            })?;
        }
        for fig in &sec.figures {
            if let Some(ir) = &fig.input_role
                && make.inputs.get(ir).and_then(|v| v.first()).is_none()
            {
                return Err(Refusal::invalid(format!(
                    "figure {:?}: unknown inputRole {ir:?}",
                    fig.id
                )));
            }
        }
        let outline_part = style.outline.parts.iter().find(|p| {
            sec.role
                .as_deref()
                .is_some_and(|r| p.role.as_deref() == Some(r))
                || p.id == sec.id
        });
        let statically_empty = sec.text_part.is_none()
            && sec.input_role.is_none()
            && sec.paragraphs.is_empty()
            && sec.figures.is_empty()
            && sec.tables.is_empty()
            && sec.callouts.is_empty()
            && sec.notes.is_empty();
        if statically_empty
            && !make.order.rough
            && !outline_part.is_some_and(|op| {
                matches!(op.presence.as_deref(), Some("optional" | "zero-or-more"))
            })
        {
            return Err(Refusal::invalid(format!(
                "sections[{idx}] ({}): empty section is not allowed unless outline.presence is optional/zero-or-more or rough: true",
                sec.id
            )));
        }
    }

    // Validate dependent graphic inputPart references before contracting or spending on any parts.
    // `image.picture` lives in cgsi's separate store; graphic.markup can only mark up a sibling
    // `graphic.*` part in batch 1 via `inputPart` (no self-cycles or batch-2 chains).
    for (po, dep_role, _) in &dependent_markups {
        if dep_role == &po.role {
            return Err(Refusal::invalid(format!(
                "graphicPart {:?}: inputPart cannot reference itself",
                po.role
            )));
        }
        let Some(dep_kind) = batch1_kinds.get(dep_role) else {
            if part_kinds.contains_key(dep_role) {
                return Err(Refusal::invalid(format!(
                    "graphicPart {:?}: inputPart {dep_role:?} is itself dependent and cannot be chained; reference a batch-1 graphic.* part",
                    po.role
                )));
            }
            return Err(Refusal::invalid(format!(
                "graphicPart {:?}: unknown inputPart role {dep_role:?}",
                po.role
            )));
        };
        if !dep_kind.starts_with("graphic.") {
            return Err(Refusal::invalid(format!(
                "graphicPart {:?}: inputPart {dep_role:?} ({dep_kind}) must be a sibling graphic.* part; graphic.markup can only mark up a sibling graphic.* part via inputPart",
                po.role
            )));
        }
    }

    // Verify combined part shares across batch 1 and batch 2 fit within order costLimit upfront
    // so batch 1 never spends when combined shares exceed the budget.
    let mut combined_shares = cgs::noun::Amount::parse("0")?;
    for po in part_orders
        .iter()
        .chain(dependent_markups.iter().map(|(p, _, _)| p))
    {
        if let Some(share) = &po.share
            && !share.amount.is_zero()
        {
            combined_shares = combined_shares
                .checked_add(&share.amount)
                .ok_or_else(|| Refusal::invalid("part share total overflows"))?;
        }
    }
    if !combined_shares.is_zero()
        && let Some(limit) = &make.order.limits.cost_limit
        && limit.amount.minus(&combined_shares).is_none()
    {
        return Err(Refusal::needs_approval(
            cgs::cal::convention::agent::ApprovalId::mint()
                .map_err(|e| Refusal::unavailable(format!("mint approval id: {e}")))?,
            "part shares across batches exceed order costLimit",
        ));
    }

    let mut attached_parts = Vec::new();
    let mut used_part_works = Vec::new();
    let mut part_works_by_role: BTreeMap<String, PartWork> = BTreeMap::new();

    if !part_orders.is_empty() || !dependent_markups.is_empty() {
        let call: &PartsCall<'_> = make.parts.ok_or_else(|| {
            Refusal::unavailable(
                "brief contracts parts via make.parts, but host gave no route list (--routes)",
            )
        })?;
        if !part_orders.is_empty() {
            let results = call.order(&part_orders)?;
            for (role, pw) in results.works {
                used_part_works.push(pw.clone());
                part_works_by_role.insert(role, pw);
            }
        }
        if !dependent_markups.is_empty() {
            let mut batch2 = Vec::with_capacity(dependent_markups.len());
            for (po, dep_role, fwd_role) in dependent_markups {
                let Some(src_pw) = part_works_by_role.get(&dep_role) else {
                    if po.optional {
                        continue;
                    }
                    return Err(Refusal::not_found(format!(
                        "graphicPart {:?}: inputPart {dep_role:?} was not built before {}",
                        po.role, po.kind
                    )));
                };
                batch2.push(po.with_input(cgs::noun::Input::Creation {
                    role: fwd_role,
                    creation: src_pw.info.creation,
                    version: src_pw.info.version,
                }));
            }
            if !batch2.is_empty() {
                let res2 = call.order(&batch2)?;
                for (role, pw) in res2.works {
                    used_part_works.push(pw.clone());
                    part_works_by_role.insert(role, pw);
                }
            }
        }
    }

    let assets_dir = work_dir.join("assets");
    if !part_works_by_role.is_empty() {
        std::fs::create_dir_all(&assets_dir)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", assets_dir.display())))?;
    }

    let mut sections = Vec::new();

    if let Some(rp) = &brief.source_report {
        if let Some(pw) = part_works_by_role.get(&rp.role) {
            if !make.order.rough && pw.info.rough {
                return Err(Refusal::invalid(format!(
                    "finished print.document cannot embed rough report.document part {:?}",
                    rp.role
                )));
            }
            let doc_out = pw
                .info
                .outputs
                .iter()
                .find(|o| o.role == "document")
                .or_else(|| pw.info.outputs.first())
                .ok_or_else(|| {
                    Refusal::unavailable(format!(
                        "report part {:?} has no document output",
                        rp.role
                    ))
                })?;
            let bytes = pw.read_output(&doc_out.role)?;
            let md = String::from_utf8(bytes).map_err(|e| {
                Refusal::unavailable(format!(
                    "report part {:?} output is not UTF-8: {e}",
                    rp.role
                ))
            })?;
            attached_parts.push(AttachedPart {
                role: rp.role.clone(),
                kind: "report.document".to_owned(),
                work: pw.work.clone(),
                version: pw.version,
                rough: pw.info.rough,
                media_type: doc_out.descriptor.media_type.clone(),
                asset_path: None,
                marks: pw.marks.clone(),
            });
            sections.extend(apply_report_marks(
                parse_markdown_sections(&md, style, Some(pw), work_dir, staged_inputs)?,
                &pw.marks,
            ));
        }
    } else if let Some(ri) = &brief.source_report_input {
        let blobs = make
            .inputs
            .get(ri)
            .ok_or_else(|| Refusal::invalid(format!("unknown sourceReportInput role {ri:?}")))?;
        let blob = blobs
            .iter()
            .find(|b| {
                matches!(
                    b.descriptor.media_type.as_str(),
                    "text/markdown" | "text/plain"
                )
            })
            .or_else(|| blobs.first())
            .ok_or_else(|| Refusal::invalid(format!("unknown sourceReportInput role {ri:?}")))?;
        let md = std::str::from_utf8(&blob.bytes)
            .map_err(|e| Refusal::invalid(format!("sourceReportInput {ri:?} is not UTF-8: {e}")))?;
        sections.extend(parse_markdown_sections(
            md,
            style,
            None,
            work_dir,
            staged_inputs,
        )?);
    }

    for (idx, sec) in brief.sections.iter().enumerate() {
        let mut paragraphs = sec.paragraphs.clone();

        if let Some(ir) = &sec.input_role {
            let blob = make.inputs.get(ir).and_then(|v| v.first()).ok_or_else(|| {
                Refusal::invalid(format!("section {:?}: unknown inputRole {ir:?}", sec.id))
            })?;
            let txt = std::str::from_utf8(&blob.bytes).map_err(|e| {
                Refusal::invalid(format!(
                    "section {:?} inputRole {ir:?} not UTF-8: {e}",
                    sec.id
                ))
            })?;
            paragraphs.extend(split_paragraphs(txt));
        }

        if let Some(tp) = &sec.text_part
            && let Some(pw) = part_works_by_role.get(&tp.role)
        {
            if !make.order.rough && pw.info.rough {
                return Err(Refusal::invalid(format!(
                    "finished print.document cannot embed rough text.passage part {:?}",
                    tp.role
                )));
            }
            let txt_out = pw
                .info
                .outputs
                .iter()
                .find(|o| o.role == "text")
                .or_else(|| pw.info.outputs.first())
                .ok_or_else(|| {
                    Refusal::unavailable(format!("text part {:?} has no text output", tp.role))
                })?;
            let bytes = pw.read_output(&txt_out.role)?;
            let txt = String::from_utf8(bytes).map_err(|e| {
                Refusal::unavailable(format!("text part {:?} output is not UTF-8: {e}", tp.role))
            })?;
            attached_parts.push(AttachedPart {
                role: tp.role.clone(),
                kind: "text.passage".to_owned(),
                work: pw.work.clone(),
                version: pw.version,
                rough: pw.info.rough,
                media_type: txt_out.descriptor.media_type.clone(),
                asset_path: None,
                marks: pw.marks.clone(),
            });
            paragraphs.extend(split_paragraphs(&txt));
            if paragraphs.is_empty()
                && let Some(pm) = pw.mark("paragraph")
                && let Some(w) = &pm.words
                && !w.trim().is_empty()
            {
                paragraphs.push(w.trim().to_owned());
            }
        }

        if paragraphs.is_empty() && make.order.rough {
            paragraphs.push(format!("[rough section: {}]", sec.title));
        }

        let mut figures = Vec::new();
        for fig in &sec.figures {
            let resolved = resolve_figure(
                fig,
                make,
                style,
                work_dir,
                staged_inputs,
                &part_works_by_role,
                &part_kinds,
                &mut attached_parts,
            )?;
            figures.push(resolved);
        }

        let outline_part = style.outline.parts.iter().find(|p| {
            sec.role
                .as_deref()
                .is_some_and(|r| p.role.as_deref() == Some(r))
                || p.id == sec.id
        });
        let is_empty_sec = paragraphs.is_empty()
            && figures.is_empty()
            && sec.tables.is_empty()
            && sec.callouts.is_empty()
            && sec.notes.is_empty();
        if is_empty_sec && !make.order.rough {
            if let Some(op) = outline_part
                && matches!(op.presence.as_deref(), Some("optional" | "zero-or-more"))
            {
                continue;
            }
            return Err(Refusal::invalid(format!(
                "sections[{idx}] ({}): empty section is not allowed unless outline.presence is optional/zero-or-more or rough: true",
                sec.id
            )));
        }
        let level = sec
            .level
            .or_else(|| outline_part.and_then(|p| p.level))
            .unwrap_or(1);

        let mut title = format_doc_text(&sec.title, style);
        if idx > 0
            && let Some(op) = outline_part
            && let Some(tr) = &op.transition
            && tr == "signpost"
            && !title.starts_with(&format!("{}.", idx + 1))
        {
            title = format!("{}. {title}", idx + 1);
        }

        let tables: Vec<TableSpec> = sec
            .tables
            .iter()
            .map(|t| format_table_spec(t, style))
            .collect();

        let paragraphs: Vec<String> = paragraphs
            .into_iter()
            .map(|p| tone::apply_prefer_words(&p, &style.tone.prefer_words))
            .collect();

        sections.push(ResolvedSection {
            id: sec.id.clone(),
            title,
            level,
            page_type: sec.page_type.clone(),
            paragraphs,
            figures,
            tables,
            callouts: sec
                .callouts
                .iter()
                .map(|c| {
                    (
                        c.title
                            .as_deref()
                            .map(|t| tone::apply_prefer_words(t, &style.tone.prefer_words)),
                        tone::apply_prefer_words(&c.body, &style.tone.prefer_words),
                        c.tone.clone(),
                    )
                })
                .collect(),
            notes: sec
                .notes
                .iter()
                .map(|n| {
                    (
                        n.id.clone(),
                        tone::apply_prefer_words(&n.text, &style.tone.prefer_words),
                    )
                })
                .collect(),
            outline_meta: outline_part.map(|op| OutlineSectionPlan {
                id: sec.id.clone(),
                role: op.role.clone(),
                level: op.level,
                transition: op.transition.clone(),
                presence: op.presence.clone(),
            }),
        });
    }

    Ok((sections, attached_parts, used_part_works))
}

#[allow(clippy::too_many_arguments)]
fn resolve_figure(
    fig: &FigureSpec,
    make: &Make<'_>,
    style: &ResolvedPrintStyle,
    work_dir: &Path,
    staged_inputs: &StagedInputs,
    part_works_by_role: &BTreeMap<String, PartWork>,
    part_kinds: &BTreeMap<String, String>,
    attached_parts: &mut Vec<AttachedPart>,
) -> Result<ResolvedFigure> {
    let default_fw = match style.page.float_width.as_str() {
        "column" => FloatWidth::Column,
        "outer-margin" => FloatWidth::OuterMargin,
        "full-bleed" => FloatWidth::FullBleed,
        "spread" => FloatWidth::Spread,
        _ => FloatWidth::SpanAll,
    };
    let width = fig.width.unwrap_or(default_fw);
    let caption = tone::apply_prefer_words(&fig.caption, &style.tone.prefer_words);
    let configured_aspect = style
        .image
        .aspect
        .as_deref()
        .and_then(style::parse_aspect_ratio);

    if let Some(ir) = &fig.input_role {
        let staged = staged_inputs.primary.get(ir).ok_or_else(|| {
            Refusal::invalid(format!("figure {:?}: unknown inputRole {ir:?}", fig.id))
        })?;
        let blob_aspect = make
            .inputs
            .get(ir)
            .and_then(|v| v.first())
            .and_then(|blob| {
                blob.output
                    .as_ref()
                    .and_then(|o| o.pixels)
                    .map(|p| (p.width as f64 / p.height.max(1) as f64).clamp(0.25, 4.0))
                    .or_else(|| raster_aspect_from_bytes(&blob.bytes))
            });
        return Ok(ResolvedFigure {
            id: fig.id.clone(),
            caption,
            alt: fig.alt.clone(),
            width,
            asset_path: Some(staged.path.clone()),
            intrinsic_aspect: configured_aspect.or(blob_aspect),
        });
    }

    let part_role = fig
        .graphic_part
        .as_ref()
        .map(|g| g.role.as_str())
        .or_else(|| fig.image_part.as_ref().map(|i| i.role.as_str()));

    if let Some(role) = part_role
        && let Some(pw) = part_works_by_role.get(role)
    {
        if !make.order.rough && pw.info.rough {
            return Err(Refusal::invalid(format!(
                "finished print.document cannot embed rough figure part {role:?}"
            )));
        }
        let out_meta = pw
            .info
            .outputs
            .iter()
            .find(|o| matches!(o.role.as_str(), "png" | "svg" | "picture"))
            .or_else(|| pw.info.outputs.first())
            .ok_or_else(|| {
                Refusal::unavailable(format!("figure part {role:?} produced no visual output"))
            })?;
        let bytes = pw.read_output(&out_meta.role)?;
        let ext = match out_meta.descriptor.media_type.as_str() {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/svg+xml" => "svg",
            _ => "bin",
        };
        let asset_idx = attached_parts.len();
        let rel = format!("assets/{asset_idx:02}-{}.{ext}", sanitize_role_stem(role));
        std::fs::write(work_dir.join(&rel), &bytes)
            .map_err(|e| Refusal::unavailable(format!("{rel}: {e}")))?;

        let is_image_part = part_kinds.get(role).is_some_and(|k| k == "image.picture");
        let visual_mark = if is_image_part {
            pw.mark("frame")
        } else {
            pw.mark("canvas")
        };
        // Per KINDS.md and cgsi, `frame` marks cover normalized 0..=1000 space, so image.picture
        // aspect ratio must come from output pixels or raster headers rather than `frame` coords.
        let part_aspect = if is_image_part {
            out_meta
                .pixels
                .map(|p| (p.width as f64 / p.height.max(1) as f64).clamp(0.25, 4.0))
                .or_else(|| raster_aspect_from_bytes(&bytes))
        } else {
            visual_mark.and_then(mark_aspect_ratio).or_else(|| {
                out_meta
                    .pixels
                    .map(|p| (p.width as f64 / p.height.max(1) as f64).clamp(0.25, 4.0))
                    .or_else(|| raster_aspect_from_bytes(&bytes))
            })
        };
        let alt = fig
            .alt
            .clone()
            .or_else(|| visual_mark.and_then(|m| m.words.clone()));

        attached_parts.push(AttachedPart {
            role: role.to_owned(),
            kind: part_kinds.get(role).cloned().unwrap_or_default(),
            work: pw.work.clone(),
            version: pw.version,
            rough: pw.info.rough,
            media_type: out_meta.descriptor.media_type.clone(),
            asset_path: Some(rel.clone()),
            marks: pw.marks.clone(),
        });
        return Ok(ResolvedFigure {
            id: fig.id.clone(),
            caption,
            alt,
            width,
            asset_path: Some(rel),
            intrinsic_aspect: configured_aspect.or(part_aspect),
        });
    }

    Ok(ResolvedFigure {
        id: fig.id.clone(),
        caption,
        alt: fig.alt.clone(),
        width,
        asset_path: None,
        intrinsic_aspect: configured_aspect,
    })
}

fn raster_aspect_from_bytes(bytes: &[u8]) -> Option<f64> {
    let (w, h) = cgs_convert::picture_size(bytes).ok()?;
    if w > 0 && h > 0 {
        Some((w as f64 / h as f64).clamp(0.25, 4.0))
    } else {
        None
    }
}

fn mark_aspect_ratio(mark: &Mark) -> Option<f64> {
    match &mark.position {
        MarkPosition::Coords(c) => {
            let (w, h) = if c.len() >= 4 {
                (c[2] as f64, c[3] as f64)
            } else if c.len() >= 2 {
                (c[0] as f64, c[1] as f64)
            } else {
                return None;
            };
            if w > 0.0 && h > 0.0 {
                Some((w / h).clamp(0.4, 3.5))
            } else {
                None
            }
        }
        MarkPosition::Text(s) => {
            let (w_s, h_s) = s.split_once('x').or_else(|| s.split_once('×'))?;
            let w: f64 = w_s.trim().parse().ok()?;
            let h: f64 = h_s.trim().parse().ok()?;
            if w > 0.0 && h > 0.0 {
                Some((w / h).clamp(0.4, 3.5))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn apply_report_marks(mut sections: Vec<ResolvedSection>, marks: &[Mark]) -> Vec<ResolvedSection> {
    let chapter_marks: Vec<&Mark> = marks
        .iter()
        .filter(|m| m.id == "chapter" || m.id.starts_with("chapter:"))
        .collect();
    if chapter_marks.is_empty() {
        return sections;
    }
    for (idx, sec) in sections.iter_mut().enumerate() {
        if sec.page_type.is_none() && (sec.level == 1 || idx < chapter_marks.len()) {
            sec.page_type = Some("opener".to_owned());
        }
    }
    sections
}

fn format_table_spec(tbl: &TableSpec, style: &ResolvedPrintStyle) -> TableSpec {
    let caption = tbl
        .caption
        .as_deref()
        .map(|c| tone::apply_prefer_words(c, &style.tone.prefer_words));
    let headers = tbl
        .headers
        .iter()
        .map(|h| tone::apply_prefer_words(h, &style.tone.prefer_words))
        .collect();
    let rows = tbl
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    let swapped = tone::apply_prefer_words(cell, &style.tone.prefer_words);
                    format_number_cell(&swapped, &style.graphic.number_format)
                })
                .collect()
        })
        .collect();
    TableSpec {
        id: tbl.id.clone(),
        caption,
        headers,
        rows,
    }
}

fn format_number_cell(raw: &str, mode: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return raw.to_owned();
    }
    // Only format strict numeric strings (optional +/-, digits, optional decimal).
    let (sign, unsigned) = if let Some(rest) = trimmed.strip_prefix('-') {
        ("-", rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        ("", rest)
    } else {
        ("", trimmed)
    };
    let clean_digits = unsigned.replace(',', "");
    if clean_digits.is_empty()
        || !clean_digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        || clean_digits.matches('.').count() > 1
    {
        return raw.to_owned();
    }
    let Ok(val) = format!("{sign}{clean_digits}").parse::<f64>() else {
        return raw.to_owned();
    };
    if !val.is_finite() {
        return raw.to_owned();
    }
    match mode {
        "plain" => format!("{sign}{clean_digits}"),
        "compact-si" => {
            let abs = val.abs();
            if abs >= 1_000_000_000.0 {
                trim_trailing_zeros(val / 1_000_000_000.0, "G")
            } else if abs >= 1_000_000.0 {
                trim_trailing_zeros(val / 1_000_000.0, "M")
            } else if abs >= 1_000.0 {
                trim_trailing_zeros(val / 1_000.0, "k")
            } else {
                format!("{sign}{clean_digits}")
            }
        }
        "scientific" => format!("{val:.2e}"),
        _ => {
            // "grouped"
            let (int_part, frac_part) = match clean_digits.split_once('.') {
                Some((i, f)) => (i, Some(f)),
                None => (clean_digits.as_str(), None),
            };
            let grouped = group_thousands(int_part);
            match frac_part {
                Some(f) => format!("{sign}{grouped}.{f}"),
                None => format!("{sign}{grouped}"),
            }
        }
    }
}

fn trim_trailing_zeros(v: f64, suffix: &str) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}{suffix}")
}

fn group_thousands(int_digits: &str) -> String {
    if int_digits.len() <= 3 {
        return int_digits.to_owned();
    }
    let mut out = String::new();
    for (i, ch) in int_digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn validate_md_image_target(raw_target: &str) -> Result<&str> {
    let target = raw_target
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(['<', '>']);
    if target.is_empty() {
        return Err(Refusal::invalid("markdown image link must not be empty"));
    }
    if target.contains('\0')
        || target.contains('\\')
        || target.contains("://")
        || target.starts_with('/')
        || target.starts_with("data:")
        || target.starts_with("file:")
        || target.starts_with("http:")
        || target.starts_with("https:")
        || target.contains(':')
    {
        return Err(Refusal::invalid(format!(
            "markdown image target {target:?} must be a clean relative path without scheme or leading /"
        )));
    }
    for comp in std::path::Path::new(target).components() {
        if !matches!(comp, std::path::Component::Normal(_)) {
            return Err(Refusal::invalid(format!(
                "markdown image target {target:?} must not escape with parent directory traversal"
            )));
        }
    }
    Ok(target)
}

fn validate_markdown_image_targets(md: &str) -> Result<()> {
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("![")
            && let Some((_, after_alt)) = trimmed[2..].split_once("](")
            && let Some(path_part) = after_alt.strip_suffix(')')
        {
            validate_md_image_target(path_part)?;
        }
    }
    Ok(())
}

fn validate_and_stage_md_asset(
    raw_target: &str,
    fig_idx: usize,
    report_pw: Option<&PartWork>,
    work_dir: &Path,
    staged_inputs: &StagedInputs,
) -> Result<(Option<String>, Option<f64>)> {
    let target = validate_md_image_target(raw_target)?;

    let basename = Path::new(target)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(target);
    let stem = Path::new(target)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(target);

    if let Some(pw) = report_pw
        && let Some(out) = pw
            .info
            .outputs
            .iter()
            .find(|o| o.role == target || o.role == basename || o.role == stem)
    {
        let bytes = pw.read_output(&out.role)?;
        let ext = Path::new(target)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("bin");
        let assets_dir = work_dir.join("assets");
        std::fs::create_dir_all(&assets_dir)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", assets_dir.display())))?;
        let rel = format!("assets/rep-{fig_idx:02}-{}.{ext}", sanitize_role_stem(stem));
        std::fs::write(work_dir.join(&rel), &bytes)
            .map_err(|e| Refusal::unavailable(format!("{rel}: {e}")))?;
        let ar = out
            .pixels
            .map(|p| (p.width as f64 / p.height.max(1) as f64).clamp(0.25, 4.0))
            .or_else(|| raster_aspect_from_bytes(&bytes));
        return Ok((Some(rel), ar));
    }

    if let Some(entry) = staged_inputs.companions.iter().find(|e| {
        e.plan_input.role == target
            || e.plan_input.role == basename
            || e.plan_input.role == stem
            || e.output_role
                .as_deref()
                .is_some_and(|r| r == target || r == basename || r == stem)
    }) {
        return Ok((Some(entry.plan_input.path.clone()), entry.aspect));
    }

    // Do not leak unverified Markdown paths into plan.json when no verified store asset backs them.
    Ok((None, None))
}

fn parse_markdown_sections(
    md: &str,
    style: &ResolvedPrintStyle,
    report_pw: Option<&PartWork>,
    work_dir: &Path,
    staged_inputs: &StagedInputs,
) -> Result<Vec<ResolvedSection>> {
    let mut out = Vec::new();
    let mut cur_title: Option<String> = None;
    let mut cur_level = 1u32;
    let mut cur_paras: Vec<String> = Vec::new();
    let mut cur_tables: Vec<TableSpec> = Vec::new();
    let mut cur_figures: Vec<ResolvedFigure> = Vec::new();
    let mut buf: Vec<String> = Vec::new();
    let mut idx = 0usize;
    let mut tbl_idx = 0usize;
    let mut fig_idx = 0usize;

    let flush_para = |buf: &mut Vec<String>, paras: &mut Vec<String>| {
        if !buf.is_empty() {
            let joined = buf.join(" ");
            let trimmed = joined.trim();
            if !trimmed.is_empty() {
                paras.push(tone::apply_prefer_words(trimmed, &style.tone.prefer_words));
            }
            buf.clear();
        }
    };

    let push_section = |out: &mut Vec<ResolvedSection>,
                        idx: &mut usize,
                        title: String,
                        level: u32,
                        id_override: Option<String>,
                        paras: &mut Vec<String>,
                        tables: &mut Vec<TableSpec>,
                        figures: &mut Vec<ResolvedFigure>| {
        *idx += 1;
        let tables_fmt: Vec<TableSpec> = std::mem::take(tables)
            .into_iter()
            .map(|t| format_table_spec(&t, style))
            .collect();
        out.push(ResolvedSection {
            id: id_override.unwrap_or_else(|| format!("report-sec-{}", *idx)),
            title,
            level,
            page_type: None,
            paragraphs: std::mem::take(paras),
            figures: std::mem::take(figures),
            tables: tables_fmt,
            callouts: Vec::new(),
            notes: Vec::new(),
            outline_meta: None,
        });
    };

    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();

        let heading = trimmed
            .strip_prefix("#### ")
            .map(|r| (4u32, r))
            .or_else(|| trimmed.strip_prefix("### ").map(|r| (3u32, r)))
            .or_else(|| trimmed.strip_prefix("## ").map(|r| (2u32, r)))
            .or_else(|| trimmed.strip_prefix("# ").map(|r| (1u32, r)));

        if let Some((lvl, rest)) = heading {
            flush_para(&mut buf, &mut cur_paras);
            if let Some(title) = cur_title.take() {
                push_section(
                    &mut out,
                    &mut idx,
                    title,
                    cur_level,
                    None,
                    &mut cur_paras,
                    &mut cur_tables,
                    &mut cur_figures,
                );
            } else if !cur_paras.is_empty() || !cur_tables.is_empty() || !cur_figures.is_empty() {
                push_section(
                    &mut out,
                    &mut idx,
                    format_doc_text("Preamble", style),
                    2,
                    Some("report-preamble".to_owned()),
                    &mut cur_paras,
                    &mut cur_tables,
                    &mut cur_figures,
                );
            }
            cur_title = Some(format_doc_text(rest.trim(), style));
            cur_level = lvl;
            i += 1;
            continue;
        }

        // Markdown image syntax: ![alt](path)
        if trimmed.starts_with("![")
            && let Some((alt_part, after_alt)) = trimmed[2..].split_once("](")
            && let Some(path_part) = after_alt.strip_suffix(')')
        {
            flush_para(&mut buf, &mut cur_paras);
            fig_idx += 1;
            let alt_clean = alt_part.trim().to_owned();
            let caption = if alt_clean.is_empty() {
                format!("Figure {fig_idx}")
            } else {
                tone::apply_prefer_words(&alt_clean, &style.tone.prefer_words)
            };
            let (staged_asset, asset_aspect) = validate_and_stage_md_asset(
                path_part,
                fig_idx,
                report_pw,
                work_dir,
                staged_inputs,
            )?;
            cur_figures.push(ResolvedFigure {
                id: format!("report-fig-{fig_idx}"),
                caption,
                alt: (!alt_clean.is_empty()).then_some(alt_clean),
                width: FloatWidth::SpanAll,
                asset_path: staged_asset,
                intrinsic_aspect: style
                    .image
                    .aspect
                    .as_deref()
                    .and_then(style::parse_aspect_ratio)
                    .or(asset_aspect),
            });
            i += 1;
            continue;
        }

        // Markdown pipe table: header row + separator row (| --- | ... |)
        if trimmed.starts_with('|')
            && i + 1 < lines.len()
            && is_md_table_separator(lines[i + 1].trim())
        {
            flush_para(&mut buf, &mut cur_paras);
            let headers = split_md_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_line = lines[i].trim();
                if !row_line.starts_with('|') || is_md_table_separator(row_line) {
                    break;
                }
                rows.push(split_md_table_row(row_line));
                i += 1;
            }
            tbl_idx += 1;
            cur_tables.push(TableSpec {
                id: format!("report-tbl-{tbl_idx}"),
                caption: None,
                headers,
                rows,
            });
            continue;
        }

        if trimmed.is_empty() {
            flush_para(&mut buf, &mut cur_paras);
        } else {
            buf.push(trimmed.to_owned());
        }
        i += 1;
    }

    flush_para(&mut buf, &mut cur_paras);
    if let Some(title) = cur_title {
        push_section(
            &mut out,
            &mut idx,
            title,
            cur_level,
            None,
            &mut cur_paras,
            &mut cur_tables,
            &mut cur_figures,
        );
    } else if !cur_paras.is_empty() || !cur_tables.is_empty() || !cur_figures.is_empty() {
        push_section(
            &mut out,
            &mut idx,
            format_doc_text("Document", style),
            1,
            None,
            &mut cur_paras,
            &mut cur_tables,
            &mut cur_figures,
        );
    }
    Ok(out)
}

fn is_md_table_separator(line: &str) -> bool {
    if !line.starts_with('|') {
        return false;
    }
    let cells = split_md_table_row(line);
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '))
}

fn split_md_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|s| s.trim().to_owned())
        .collect()
}

fn split_paragraphs(txt: &str) -> Vec<String> {
    let mut paras = Vec::new();
    let mut buf = Vec::new();
    for line in txt.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            if !buf.is_empty() {
                paras.push(buf.join(" "));
                buf.clear();
            }
            let heading_text = t.trim_start_matches('#').trim();
            if !heading_text.is_empty() {
                paras.push(heading_text.to_owned());
            }
            continue;
        }
        if t.is_empty() {
            if !buf.is_empty() {
                paras.push(buf.join(" "));
                buf.clear();
            }
        } else {
            buf.push(t.to_owned());
        }
    }
    if !buf.is_empty() {
        paras.push(buf.join(" "));
    }
    paras
}

fn compute_fold_marks(fold_marks: &str, height_mm: f64) -> Vec<FoldMark> {
    match fold_marks {
        "din-5008-a" => vec![
            FoldMark {
                label: "fold-1".to_owned(),
                y_mm: 87.0,
            },
            FoldMark {
                label: "punch".to_owned(),
                y_mm: 148.5,
            },
            FoldMark {
                label: "fold-2".to_owned(),
                y_mm: 192.0,
            },
        ],
        "din-5008-b" => vec![
            FoldMark {
                label: "fold-1".to_owned(),
                y_mm: 105.0,
            },
            FoldMark {
                label: "punch".to_owned(),
                y_mm: 148.5,
            },
            FoldMark {
                label: "fold-2".to_owned(),
                y_mm: 210.0,
            },
        ],
        "trifold" => vec![
            FoldMark {
                label: "fold-1".to_owned(),
                y_mm: (height_mm / 3.0 * 100.0).round() / 100.0,
            },
            FoldMark {
                label: "fold-2".to_owned(),
                y_mm: (2.0 * height_mm / 3.0 * 100.0).round() / 100.0,
            },
        ],
        "bifold" => vec![FoldMark {
            label: "fold-1".to_owned(),
            y_mm: (height_mm / 2.0 * 100.0).round() / 100.0,
        }],
        _ => Vec::new(),
    }
}

fn format_folio(num: u32, total: u32, scheme: &str) -> String {
    match scheme {
        "roman-lower" => to_roman_lower(num),
        "page-of-total" => format!("{num} / {total}"),
        _ => num.to_string(),
    }
}

fn to_roman_lower(mut n: u32) -> String {
    if n == 0 {
        return "0".to_owned();
    }
    let table = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (val, sym) in table {
        while n >= val {
            out.push_str(sym);
            n -= val;
        }
    }
    out
}

fn compute_page_geometry(
    page_num: u32,
    page_type: &str,
    style: &ResolvedPrintStyle,
    trim_h_override: Option<f64>,
) -> PlannedPage {
    let p = &style.page;
    let parity = if page_num % 2 == 1 { "recto" } else { "verso" };
    let trim_w = p.width_mm;
    let trim_h = trim_h_override.unwrap_or(p.height_mm);
    let inner = p.margin_inner_mm + p.binding_offset_mm;
    let outer = p.margin_outer_mm;

    let (margin_left, margin_right) = if p.sides == "facing" && parity == "verso" {
        (outer, inner)
    } else {
        (inner, outer)
    };

    let printable_x = margin_left;
    let printable_w = (trim_w - margin_left - margin_right).max(15.0);

    let (margin_column, body_x, body_w) = match p.margin_column.as_str() {
        "none" => (None, printable_x, printable_w),
        side => {
            let mc_w = p.margin_column_width_mm.max(12.0).min(printable_w * 0.4);
            let mc_g = p.margin_column_gap_mm.max(2.0);
            let on_left = match side {
                "left" => true,
                "right" => false,
                "outer" => p.sides == "facing" && parity == "verso",
                _ => false,
            };
            if on_left {
                (
                    Some(MarginColumnRectMm {
                        side: "left".to_owned(),
                        x_mm: printable_x,
                        width_mm: mc_w,
                        gap_mm: mc_g,
                    }),
                    printable_x + mc_w + mc_g,
                    (printable_w - mc_w - mc_g).max(15.0),
                )
            } else {
                let bw = (printable_w - mc_w - mc_g).max(15.0);
                (
                    Some(MarginColumnRectMm {
                        side: "right".to_owned(),
                        x_mm: printable_x + bw + mc_g,
                        width_mm: mc_w,
                        gap_mm: mc_g,
                    }),
                    printable_x,
                    bw,
                )
            }
        }
    };

    let cols = p.columns.max(1);
    let col_gap = if cols > 1 { p.column_gap_mm } else { 0.0 };
    let total_gap = col_gap * f64::from(cols - 1);
    let col_w = ((body_w - total_gap) / f64::from(cols)).max(10.0);
    let columns = (0..cols)
        .map(|i| ColumnRectMm {
            index: i,
            x_mm: body_x + f64::from(i) * (col_w + col_gap),
            width_mm: col_w,
        })
        .collect();

    let body_y = p.margin_top_mm;
    let body_h = (trim_h - p.margin_top_mm - p.margin_bottom_mm).max(20.0);
    let flowlines_mm = match p.grid_kind.as_str() {
        "modular" => (0..4)
            .map(|i| body_y + (body_h * (f64::from(i) / 4.0)))
            .collect(),
        "hierarchical" => vec![body_y, body_y + body_h * 0.25, body_y + body_h * 0.65],
        _ => Vec::new(),
    };
    let fold_marks = if page_num == 1 || (p.sides == "facing" && parity == "recto") {
        compute_fold_marks(&p.fold_marks, trim_h)
    } else {
        Vec::new()
    };

    PlannedPage {
        page_number: page_num,
        folio: String::new(),
        parity: parity.to_owned(),
        page_type: page_type.to_owned(),
        trim_width_mm: trim_w,
        trim_height_mm: trim_h,
        bleed_mm: p.bleed_mm,
        margin_top_mm: p.margin_top_mm,
        margin_bottom_mm: p.margin_bottom_mm,
        margin_left_mm: margin_left,
        margin_right_mm: margin_right,
        margin_column,
        body_x_mm: body_x,
        body_y_mm: body_y,
        body_width_mm: body_w,
        body_height_mm: body_h,
        columns,
        flowlines_mm,
        grid_kind: p.grid_kind.clone(),
        header: None,
        footer: None,
        fold_marks,
        blocks: Vec::new(),
    }
}

fn wrap_lines(text: &str, max_chars: usize, auto_hyphenate: bool) -> Vec<String> {
    let cap = max_chars.max(12);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for raw_word in text.split_whitespace() {
        let mut word = raw_word.to_owned();
        if auto_hyphenate && word.chars().count() > cap.min(14) {
            // Split long tokens with an explicit soft hyphenation break when "auto" is active.
            let split_at = ((cap / 2).max(4)).min(word.chars().count() - 2);
            let mut chars = word.chars();
            let head: String = chars.by_ref().take(split_at).collect();
            let tail: String = chars.collect();
            if cur.is_empty() {
                lines.push(format!("{head}-"));
            } else if cur.chars().count() + 1 + head.chars().count() < cap {
                cur.push(' ');
                cur.push_str(&head);
                cur.push('-');
                lines.push(cur);
                cur = String::new();
            } else {
                lines.push(cur);
                lines.push(format!("{head}-"));
                cur = String::new();
            }
            word = tail;
        }
        if cur.is_empty() {
            cur.push_str(&word);
        } else if cur.chars().count() + 1 + word.chars().count() <= cap {
            cur.push(' ');
            cur.push_str(&word);
        } else {
            lines.push(cur);
            cur = word;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn target_line_chars(col_width_mm: f64, style: &ResolvedPrintStyle) -> usize {
    let body_pt = style.look.body_pt();
    let avg_char_mm = (body_pt * 0.52) / PT_PER_MM;
    let geom_chars = (col_width_mm / avg_char_mm).floor().max(12.0) as usize;
    let [min_m, max_m] = style.page.measure;
    if geom_chars >= min_m as usize {
        geom_chars.min(max_m as usize)
    } else {
        geom_chars.max(12)
    }
}

fn page_max_used_y(col_end_y: &[f64], cur_y_mm: f64) -> f64 {
    col_end_y.iter().copied().fold(cur_y_mm, f64::max)
}

/// Top y-coordinate for a continuation column on the same page, staying below opener sinkage and any full-width title.
fn same_page_col_top_y(pg: &PlannedPage, opener_sinkage_mm: f64, line_mm: f64) -> f64 {
    let base = pg.body_y_mm
        + if matches!(pg.page_type.as_str(), "opener" | "first-page") {
            opener_sinkage_mm
        } else {
            0.0
        };
    pg.blocks
        .iter()
        .filter_map(|b| match b {
            PlannedBlock::Title {
                y_mm, height_mm, ..
            } => Some(*y_mm + *height_mm + line_mm),
            _ => None,
        })
        .fold(base, f64::max)
}

fn paginate(
    brief: &PrintBrief,
    sections: &[ResolvedSection],
    style: &ResolvedPrintStyle,
) -> Vec<PlannedPage> {
    let p = &style.page;
    let body_pt = style.look.body_pt();
    let leading_pt = body_pt * style.look.line_height;
    let line_mm = leading_pt / PT_PER_MM;
    let display_pt = style.look.display_pt();
    let heading_pt = style.look.heading_pt();
    let gap_lines = match p.paragraph_signal.as_str() {
        "indent" => 0.0,
        "both" | "space" => {
            let g = p.paragraph_gap_lines;
            if p.baseline_grid == "locked" {
                g.round().max(1.0)
            } else {
                g
            }
        }
        _ => 1.0,
    };
    let indent_mm = match p.paragraph_signal.as_str() {
        "indent" | "both" => (p.indent_size_em * body_pt) / PT_PER_MM,
        _ => 0.0,
    };
    let space_gap_mm = style.look.space_step_pt(2, 1.5) / PT_PER_MM;
    let block_gap_mm = (style.graphic.element_gap_px * PT_PER_CSS_PX / PT_PER_MM)
        .max(space_gap_mm)
        .max(line_mm);
    let neg_space_mult = match style.image.negative_space.as_deref() {
        Some("tight") => 0.5,
        Some("generous" | "airy") => 1.8,
        _ => 1.0,
    };

    let mut pages: Vec<PlannedPage> = Vec::new();
    let has_cover = p.page_types.iter().any(|t| t == "cover");
    let has_title = p.page_types.iter().any(|t| t == "title");
    let first_page_kind = if brief.document_kind == DocumentKind::Letter
        || p.page_types.iter().any(|t| t == "first-page")
    {
        "first-page"
    } else {
        "opener"
    };

    if has_cover {
        let mut cov = compute_page_geometry(1, "cover", style, None);
        cov.blocks.push(PlannedBlock::Title {
            title: format_doc_text(&brief.title, style),
            subtitle: brief.subtitle.clone(),
            author: brief.author.clone(),
            date: brief.date.clone(),
            brand_name: style.brand.display_name.clone(),
            brand_slogan: style.brand.slogan.clone(),
            x_mm: cov.body_x_mm,
            y_mm: cov.body_y_mm + p.opener_sinkage_mm,
            width_mm: cov.body_width_mm,
            height_mm: 36.0,
            font_pt: display_pt,
            weight: style.look.weight_display,
            tracking_em: style.look.tracking_display_em,
        });
        pages.push(cov);
    }
    if has_title {
        let next_num = pages.len() as u32 + 1;
        let mut tp = compute_page_geometry(next_num, "title", style, None);
        tp.blocks.push(PlannedBlock::Title {
            title: format_doc_text(&brief.title, style),
            subtitle: brief.subtitle.clone(),
            author: brief.author.clone(),
            date: brief.date.clone(),
            brand_name: style.brand.display_name.clone(),
            brand_slogan: style.brand.slogan.clone(),
            x_mm: tp.body_x_mm,
            y_mm: tp.body_y_mm + p.opener_sinkage_mm,
            width_mm: tp.body_width_mm,
            height_mm: 30.0,
            font_pt: display_pt,
            weight: style.look.weight_display,
            tracking_em: style.look.tracking_display_em,
        });
        pages.push(tp);
    }

    if !pages.is_empty()
        && sections.first().is_some_and(|s| s.level == 1)
        && matches!(p.section_start.as_str(), "recto" | "verso")
    {
        let cand_num = pages.len() as u32 + 1;
        let need_recto = p.section_start == "recto";
        let need_verso = p.section_start == "verso";
        if (need_recto && cand_num % 2 == 0) || (need_verso && cand_num % 2 == 1) {
            let bp = compute_page_geometry(cand_num, "blank", style, None);
            pages.push(bp);
        }
    }

    let start_page_num = pages.len() as u32 + 1;
    let first_pg = compute_page_geometry(start_page_num, first_page_kind, style, None);
    let num_cols = first_pg.columns.len().max(1);
    pages.push(first_pg);

    let mut cur_page_idx = pages.len() - 1;
    let mut cur_col = 0usize;
    let mut cur_y_mm = pages[cur_page_idx].body_y_mm + p.opener_sinkage_mm;
    let mut col_end_y = vec![cur_y_mm; num_cols];

    if !has_cover && !has_title {
        let pg = &mut pages[cur_page_idx];
        let title_h = (display_pt * style.look.line_height_display / PT_PER_MM) * 2.2 + 6.0;
        pg.blocks.push(PlannedBlock::Title {
            title: format_doc_text(&brief.title, style),
            subtitle: brief.subtitle.clone(),
            author: brief.author.clone(),
            date: brief.date.clone(),
            brand_name: style.brand.display_name.clone(),
            brand_slogan: style.brand.slogan.clone(),
            x_mm: pg.body_x_mm,
            y_mm: cur_y_mm,
            width_mm: pg.body_width_mm,
            height_mm: title_h,
            font_pt: display_pt,
            weight: style.look.weight_display,
            tracking_em: style.look.tracking_display_em,
        });
        cur_y_mm += title_h + line_mm;
        col_end_y.fill(cur_y_mm);
    }

    let mut endnotes: Vec<(String, String, String)> = Vec::new();
    let auto_hyphenate = p.hyphenation == "auto";
    let mut page_footnotes: Vec<usize> = vec![0; pages.len()];
    let mut page_sidenote_y: Vec<f64> = pages.iter().map(|pg| pg.body_y_mm).collect();

    let push_new_page = |pages: &mut Vec<PlannedPage>,
                         page_footnotes: &mut Vec<usize>,
                         page_sidenote_y: &mut Vec<f64>,
                         page_type: &str,
                         style: &ResolvedPrintStyle| {
        let next_num = pages.len() as u32 + 1;
        let pg = compute_page_geometry(next_num, page_type, style, None);
        page_footnotes.push(0);
        page_sidenote_y.push(pg.body_y_mm);
        pages.push(pg);
    };

    for (sec_idx, sec) in sections.iter().enumerate() {
        let is_major = sec.level == 1;
        if sec_idx > 0 && is_major && p.section_start != "inline" {
            let next_num = pages.len() as u32 + 1;
            let need_recto = p.section_start == "recto";
            let need_verso = p.section_start == "verso";
            if (need_recto && next_num % 2 == 0) || (need_verso && next_num % 2 == 1) {
                push_new_page(
                    &mut pages,
                    &mut page_footnotes,
                    &mut page_sidenote_y,
                    "blank",
                    style,
                );
            }
            let pt = sec.page_type.as_deref().unwrap_or("opener");
            push_new_page(
                &mut pages,
                &mut page_footnotes,
                &mut page_sidenote_y,
                pt,
                style,
            );
            cur_page_idx = pages.len() - 1;
            cur_col = 0;
            cur_y_mm = pages[cur_page_idx].body_y_mm + p.opener_sinkage_mm;
            col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
        }

        let sec_fn_count = if p.notes_placement == "footnote" {
            sec.notes.len()
        } else {
            0
        };
        let fn_reserve_on = |pg_idx: usize, pf: &[usize]| -> f64 {
            let n = pf.get(pg_idx).copied().unwrap_or(0) + sec_fn_count;
            if n > 0 {
                n as f64 * (line_mm * 1.6) + 2.0
            } else {
                0.0
            }
        };

        let heading_h =
            (heading_pt * style.look.line_height_display / PT_PER_MM).max(line_mm) + 2.0;
        if !p.continuous {
            let max_y = pages[cur_page_idx].body_y_mm + pages[cur_page_idx].body_height_mm
                - fn_reserve_on(cur_page_idx, &page_footnotes);
            if cur_y_mm + heading_h + line_mm * 2.0 > max_y {
                push_new_page(
                    &mut pages,
                    &mut page_footnotes,
                    &mut page_sidenote_y,
                    "body",
                    style,
                );
                cur_page_idx = pages.len() - 1;
                cur_col = 0;
                cur_y_mm = pages[cur_page_idx].body_y_mm;
                col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
            }
        }

        let (hx, hw) = {
            let pg = &pages[cur_page_idx];
            if p.heading_placement == "margin-side"
                && let Some(mc) = &pg.margin_column
            {
                (mc.x_mm, mc.width_mm)
            } else {
                let col = &pg.columns[cur_col.min(pg.columns.len() - 1)];
                if p.heading_placement == "run-in" && !sec.paragraphs.is_empty() {
                    (
                        col.x_mm,
                        (col.width_mm * 0.36).max(24.0).min(col.width_mm * 0.6),
                    )
                } else {
                    (col.x_mm, col.width_mm)
                }
            }
        };
        pages[cur_page_idx].blocks.push(PlannedBlock::Heading {
            section_id: sec.id.clone(),
            level: sec.level,
            text: sec.title.clone(),
            placement: p.heading_placement.clone(),
            x_mm: hx,
            y_mm: cur_y_mm,
            width_mm: hw,
            height_mm: heading_h,
            font_pt: heading_pt,
            weight: style.look.weight_display,
            tracking_em: style.look.tracking_display_em,
        });
        let run_in_first = p.heading_placement == "run-in" && !sec.paragraphs.is_empty();
        if p.heading_placement != "margin-side" && !run_in_first {
            let extra = if p.heading_placement == "hangline" {
                line_mm * 0.9
            } else {
                line_mm * 0.5
            };
            // On a locked grid the first line under a heading stands on a line of the grid again.
            let advance = heading_h + extra;
            cur_y_mm += if p.baseline_grid == "locked" {
                (advance / line_mm).ceil() * line_mm
            } else {
                advance
            };
            col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm);
        }

        for (pi, para) in sec.paragraphs.iter().enumerate() {
            let mut is_first_chunk = true;
            let mut using_run_in_slot = run_in_first && pi == 0;
            let (mut eff_x, mut eff_w) = {
                let col_rect = &pages[cur_page_idx].columns[cur_col];
                if using_run_in_slot {
                    let offset = hw + 3.0;
                    (
                        col_rect.x_mm + offset,
                        (col_rect.width_mm - offset).max(20.0),
                    )
                } else {
                    (col_rect.x_mm, col_rect.width_mm)
                }
            };
            let mut lines = wrap_lines(para, target_line_chars(eff_w, style), auto_hyphenate);

            while !lines.is_empty() {
                let max_y = pages[cur_page_idx].body_y_mm + pages[cur_page_idx].body_height_mm
                    - fn_reserve_on(cur_page_idx, &page_footnotes);
                let para_h = lines.len() as f64 * line_mm;

                if p.continuous || cur_y_mm + para_h <= max_y {
                    let effective_indent =
                        if is_first_chunk && pi == 0 && p.paragraph_signal == "indent" {
                            0.0
                        } else if is_first_chunk {
                            indent_mm
                        } else {
                            0.0
                        };
                    pages[cur_page_idx].blocks.push(PlannedBlock::Paragraph {
                        section_id: sec.id.clone(),
                        column: cur_col as u32,
                        lines,
                        indent_mm: effective_indent,
                        x_mm: eff_x,
                        y_mm: cur_y_mm,
                        width_mm: eff_w,
                        height_mm: para_h,
                        font_pt: body_pt,
                        leading_pt,
                        alignment: p.text_alignment.clone(),
                        weight: style.look.weight_body,
                    });
                    cur_y_mm += para_h + gap_lines * line_mm;
                    col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm);
                    break;
                }

                let avail_lines = ((max_y - cur_y_mm) / line_mm).floor().max(0.0) as usize;
                let at_col_top = cur_y_mm
                    <= same_page_col_top_y(&pages[cur_page_idx], p.opener_sinkage_mm, line_mm)
                        + 0.1;
                if avail_lines >= 2 && avail_lines < lines.len() {
                    let mut head_lines = lines.drain(..avail_lines).collect::<Vec<_>>();
                    // Preserve literal hyphens in non-auto-hyphenated prose by moving an
                    // alphabetic hyphen-ending line across the page break intact.
                    if p.hyphenation == "no-across-page"
                        && head_lines.len() >= 2
                        && head_lines.last().is_some_and(|last| {
                            last.ends_with('-')
                                && last.len() > 2
                                && last
                                    .chars()
                                    .rev()
                                    .nth(1)
                                    .is_some_and(|c| c.is_ascii_alphabetic())
                        })
                        && let Some(moved) = head_lines.pop()
                    {
                        lines.insert(0, moved);
                    }
                    let head_h = head_lines.len() as f64 * line_mm;
                    let effective_indent =
                        if is_first_chunk && pi == 0 && p.paragraph_signal == "indent" {
                            0.0
                        } else if is_first_chunk {
                            indent_mm
                        } else {
                            0.0
                        };
                    pages[cur_page_idx].blocks.push(PlannedBlock::Paragraph {
                        section_id: sec.id.clone(),
                        column: cur_col as u32,
                        lines: head_lines,
                        indent_mm: effective_indent,
                        x_mm: eff_x,
                        y_mm: cur_y_mm,
                        width_mm: eff_w,
                        height_mm: head_h,
                        font_pt: body_pt,
                        leading_pt,
                        alignment: p.text_alignment.clone(),
                        weight: style.look.weight_body,
                    });
                    col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm + head_h);
                    is_first_chunk = false;
                } else if at_col_top {
                    // Column itself is shorter than the remaining paragraph; emit remaining lines cleanly.
                    let rem_h = lines.len() as f64 * line_mm;
                    let effective_indent =
                        if is_first_chunk && pi == 0 && p.paragraph_signal == "indent" {
                            0.0
                        } else if is_first_chunk {
                            indent_mm
                        } else {
                            0.0
                        };
                    pages[cur_page_idx].blocks.push(PlannedBlock::Paragraph {
                        section_id: sec.id.clone(),
                        column: cur_col as u32,
                        lines,
                        indent_mm: effective_indent,
                        x_mm: eff_x,
                        y_mm: cur_y_mm,
                        width_mm: eff_w,
                        height_mm: rem_h,
                        font_pt: body_pt,
                        leading_pt,
                        alignment: p.text_alignment.clone(),
                        weight: style.look.weight_body,
                    });
                    cur_y_mm += rem_h + gap_lines * line_mm;
                    col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm);
                    break;
                }

                // Advance to next column or next body page and recompute slot width / wrap.
                if cur_col + 1 < pages[cur_page_idx].columns.len() {
                    cur_col += 1;
                    cur_y_mm =
                        same_page_col_top_y(&pages[cur_page_idx], p.opener_sinkage_mm, line_mm);
                } else {
                    push_new_page(
                        &mut pages,
                        &mut page_footnotes,
                        &mut page_sidenote_y,
                        "body",
                        style,
                    );
                    cur_page_idx = pages.len() - 1;
                    cur_col = 0;
                    cur_y_mm = pages[cur_page_idx].body_y_mm;
                    col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
                }
                let col_rect = &pages[cur_page_idx].columns[cur_col];
                let new_w = col_rect.width_mm;
                if (new_w - eff_w).abs() > 0.5 || using_run_in_slot {
                    using_run_in_slot = false;
                    eff_x = col_rect.x_mm;
                    eff_w = new_w;
                    let joined_rem = lines.join(" ");
                    lines =
                        wrap_lines(&joined_rem, target_line_chars(eff_w, style), auto_hyphenate);
                } else {
                    eff_x = col_rect.x_mm;
                    eff_w = new_w;
                }
            }
        }

        for fig in &sec.figures {
            let is_wide_float = !matches!(fig.width, FloatWidth::Column);
            if is_wide_float {
                cur_y_mm = page_max_used_y(&col_end_y, cur_y_mm);
                cur_col = 0;
            }
            let fw_est = match fig.width {
                FloatWidth::Column => pages[cur_page_idx].columns[cur_col].width_mm,
                _ => pages[cur_page_idx].body_width_mm,
            };
            let fig_h = fig
                .intrinsic_aspect
                .map(|ar| (fw_est / ar).clamp(22.0, 120.0))
                .unwrap_or(44.0);
            let max_y = pages[cur_page_idx].body_y_mm + pages[cur_page_idx].body_height_mm
                - fn_reserve_on(cur_page_idx, &page_footnotes);
            if !p.continuous && cur_y_mm + fig_h > max_y {
                push_new_page(
                    &mut pages,
                    &mut page_footnotes,
                    &mut page_sidenote_y,
                    "body",
                    style,
                );
                cur_page_idx = pages.len() - 1;
                cur_col = 0;
                cur_y_mm = pages[cur_page_idx].body_y_mm;
                col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
            }
            let pg = &pages[cur_page_idx];
            let (fx, fw) = match fig.width {
                FloatWidth::Column => {
                    let c = &pg.columns[cur_col];
                    (c.x_mm, c.width_mm)
                }
                FloatWidth::OuterMargin => {
                    if let Some(mc) = &pg.margin_column {
                        (
                            pg.body_x_mm.min(mc.x_mm),
                            pg.body_width_mm + mc.width_mm + mc.gap_mm,
                        )
                    } else {
                        (pg.body_x_mm, pg.body_width_mm)
                    }
                }
                FloatWidth::FullBleed | FloatWidth::Spread => {
                    (-pg.bleed_mm, pg.trim_width_mm + 2.0 * pg.bleed_mm)
                }
                FloatWidth::SpanAll => (pg.body_x_mm, pg.body_width_mm),
            };
            let fig_top = cur_y_mm + if neg_space_mult > 1.0 { 2.0 } else { 0.0 };
            pages[cur_page_idx].blocks.push(PlannedBlock::Figure {
                figure_id: fig.id.clone(),
                section_id: sec.id.clone(),
                caption: fig.caption.clone(),
                alt: fig.alt.clone(),
                float_width: fig.width.as_str().to_owned(),
                asset_path: fig.asset_path.clone(),
                x_mm: fx,
                y_mm: fig_top,
                width_mm: fw,
                height_mm: fig_h,
            });
            cur_y_mm = fig_top + fig_h + block_gap_mm * neg_space_mult;
            if is_wide_float {
                col_end_y.fill(cur_y_mm);
            } else {
                col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm);
            }
        }

        for tbl in &sec.tables {
            cur_y_mm = page_max_used_y(&col_end_y, cur_y_mm);
            cur_col = 0;
            let tw_est = pages[cur_page_idx].body_width_mm;
            let ncols = tbl.headers.len().max(1);
            let cell_chars = (((tw_est / ncols as f64) - 3.5)
                / ((body_pt * 0.90 * 0.52) / PT_PER_MM))
                .floor()
                .max(8.0) as usize;
            let hdr_lines = tbl
                .headers
                .iter()
                .map(|h| wrap_lines(h, cell_chars, false).len())
                .max()
                .unwrap_or(1);
            let mut tbl_h = (hdr_lines as f64 * line_mm) + 3.2;
            for r in &tbl.rows {
                let r_lines = r
                    .iter()
                    .map(|c| wrap_lines(c, cell_chars, false).len())
                    .max()
                    .unwrap_or(1);
                tbl_h += (r_lines as f64 * line_mm) + 3.2;
            }
            if tbl.caption.is_some() {
                tbl_h += line_mm + 2.5;
            }
            let max_y = pages[cur_page_idx].body_y_mm + pages[cur_page_idx].body_height_mm
                - fn_reserve_on(cur_page_idx, &page_footnotes);
            if !p.continuous && cur_y_mm + tbl_h > max_y {
                push_new_page(
                    &mut pages,
                    &mut page_footnotes,
                    &mut page_sidenote_y,
                    "body",
                    style,
                );
                cur_page_idx = pages.len() - 1;
                cur_col = 0;
                cur_y_mm = pages[cur_page_idx].body_y_mm;
                col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
            }
            let (tx, tw) = {
                let pg = &pages[cur_page_idx];
                (pg.body_x_mm, pg.body_width_mm)
            };
            pages[cur_page_idx].blocks.push(PlannedBlock::Table {
                table_id: tbl.id.clone(),
                section_id: sec.id.clone(),
                caption: tbl.caption.clone(),
                headers: tbl.headers.clone(),
                rows: tbl.rows.clone(),
                x_mm: tx,
                y_mm: cur_y_mm,
                width_mm: tw,
                height_mm: tbl_h,
            });
            cur_y_mm += tbl_h + block_gap_mm;
            col_end_y.fill(cur_y_mm);
        }

        for (ctitle, cbody, ctone) in &sec.callouts {
            let cal_cw = pages[cur_page_idx]
                .columns
                .get(cur_col)
                .map(|c| c.width_mm)
                .unwrap_or(pages[cur_page_idx].body_width_mm);
            let cal_label = match ctitle {
                Some(t) => format!("{t}: {cbody}"),
                None => cbody.clone(),
            };
            let cal_chars = ((cal_cw - 6.0).max(16.0) / ((body_pt * 0.90 * 0.52) / PT_PER_MM))
                .floor()
                .max(12.0) as usize;
            let cal_lines = wrap_lines(&cal_label, cal_chars, false).len().max(1);
            let cal_pad = (style.look.space_step_pt(1, 1.0) / PT_PER_MM).max(2.0);
            let cal_h = (cal_lines as f64 * line_mm + cal_pad * 2.0 + 4.0).max(14.0);
            let max_y = pages[cur_page_idx].body_y_mm + pages[cur_page_idx].body_height_mm
                - fn_reserve_on(cur_page_idx, &page_footnotes);
            if !p.continuous && cur_y_mm + cal_h > max_y {
                if cur_col + 1 < pages[cur_page_idx].columns.len() {
                    cur_col += 1;
                    cur_y_mm =
                        same_page_col_top_y(&pages[cur_page_idx], p.opener_sinkage_mm, line_mm);
                } else {
                    push_new_page(
                        &mut pages,
                        &mut page_footnotes,
                        &mut page_sidenote_y,
                        "body",
                        style,
                    );
                    cur_page_idx = pages.len() - 1;
                    cur_col = 0;
                    cur_y_mm = pages[cur_page_idx].body_y_mm;
                    col_end_y = vec![cur_y_mm; pages[cur_page_idx].columns.len().max(1)];
                }
            }
            let (cx, cw) = {
                let col_rect = &pages[cur_page_idx].columns[cur_col];
                (col_rect.x_mm, col_rect.width_mm)
            };
            pages[cur_page_idx].blocks.push(PlannedBlock::Callout {
                section_id: sec.id.clone(),
                title: ctitle.clone(),
                body: cbody.clone(),
                tone: ctone.clone(),
                x_mm: cx,
                y_mm: cur_y_mm,
                width_mm: cw,
                height_mm: cal_h,
            });
            cur_y_mm += cal_h + block_gap_mm;
            col_end_y[cur_col] = col_end_y[cur_col].max(cur_y_mm);
        }

        let existing_fn = page_footnotes[cur_page_idx];
        let note_total = sec.notes.len();
        for (ni, (nid, ntext)) in sec.notes.iter().enumerate() {
            match p.notes_placement.as_str() {
                "none" => {}
                "endnote" => endnotes.push((sec.id.clone(), nid.clone(), ntext.clone())),
                "sidenote" => {
                    let pg = &mut pages[cur_page_idx];
                    let (nx, nw) = if let Some(mc) = &pg.margin_column {
                        (mc.x_mm, mc.width_mm)
                    } else {
                        (pg.body_x_mm, pg.body_width_mm)
                    };
                    let sn_chars = (nw / ((body_pt * 0.85 * 0.52) / PT_PER_MM))
                        .floor()
                        .max(10.0) as usize;
                    let sn_lines = wrap_lines(&format!("[{nid}] {ntext}"), sn_chars, false)
                        .len()
                        .max(1);
                    let sn_h = sn_lines as f64 * (line_mm * 0.95) + 1.5;
                    let mut sn_y = (cur_y_mm - line_mm)
                        .max(pg.body_y_mm)
                        .max(page_sidenote_y[cur_page_idx]);
                    if !p.continuous {
                        let max_sn_y = (pg.body_y_mm + pg.body_height_mm - sn_h).max(pg.body_y_mm);
                        sn_y = sn_y.min(max_sn_y);
                    }
                    page_sidenote_y[cur_page_idx] = sn_y + sn_h + 1.0;
                    pg.blocks.push(PlannedBlock::Note {
                        note_id: nid.clone(),
                        section_id: sec.id.clone(),
                        placement: "sidenote".to_owned(),
                        text: ntext.clone(),
                        x_mm: nx,
                        y_mm: sn_y,
                        width_mm: nw,
                        height_mm: sn_h,
                    });
                }
                _ => {
                    let pg = &mut pages[cur_page_idx];
                    let slot = existing_fn + note_total - ni;
                    let ny = pg.body_y_mm + pg.body_height_mm - slot as f64 * (line_mm * 1.6);
                    pg.blocks.push(PlannedBlock::Note {
                        note_id: nid.clone(),
                        section_id: sec.id.clone(),
                        placement: "footnote".to_owned(),
                        text: ntext.clone(),
                        x_mm: pg.body_x_mm,
                        y_mm: ny,
                        width_mm: pg.body_width_mm,
                        height_mm: line_mm * 1.5,
                    });
                }
            }
        }
        if p.notes_placement == "footnote" {
            page_footnotes[cur_page_idx] += note_total;
        }
    }

    if !endnotes.is_empty() {
        let mut ap = compute_page_geometry(pages.len() as u32 + 1, "appendix", style, None);
        let mut ny = ap.body_y_mm;
        for (sid, nid, ntext) in endnotes {
            if !p.continuous && ny + line_mm * 1.6 > ap.body_y_mm + ap.body_height_mm {
                pages.push(ap);
                ap = compute_page_geometry(pages.len() as u32 + 1, "appendix", style, None);
                ny = ap.body_y_mm;
            }
            ap.blocks.push(PlannedBlock::Note {
                note_id: nid,
                section_id: sid,
                placement: "endnote".to_owned(),
                text: ntext,
                x_mm: ap.body_x_mm,
                y_mm: ny,
                width_mm: ap.body_width_mm,
                height_mm: line_mm * 1.5,
            });
            ny += line_mm * 1.8;
        }
        pages.push(ap);
    }

    if p.continuous && pages.len() == 1 {
        let sn_end = page_sidenote_y.first().copied().unwrap_or(0.0);
        let content_end = page_max_used_y(&col_end_y, cur_y_mm).max(sn_end) + p.margin_bottom_mm;
        pages[0].trim_height_mm = content_end.max(80.0);
        pages[0].body_height_mm =
            (pages[0].trim_height_mm - p.margin_top_mm - p.margin_bottom_mm).max(20.0);
    }

    // Apply `bottom-edge = "flush"` per column within remaining footnote-cleared height,
    // quantizing shifts to `line_mm` multiples whenever `baseline-grid = "locked"`.
    if !p.continuous && p.bottom_edge == "flush" {
        let next_is_body: Vec<bool> = (0..pages.len())
            .map(|i| pages.get(i + 1).is_some_and(|n| n.page_type == "body"))
            .collect();
        for (pi, pg) in pages.iter_mut().enumerate() {
            if !next_is_body[pi] || matches!(pg.page_type.as_str(), "blank" | "cover") {
                continue;
            }
            let has_wide = pg
                .blocks
                .iter()
                .any(|b| matches!(b, PlannedBlock::Figure { .. } | PlannedBlock::Table { .. }));
            if has_wide {
                continue;
            }
            let fn_count = pg
                .blocks
                .iter()
                .filter(|b| {
                    matches!(b, PlannedBlock::Note { placement, .. } if placement == "footnote")
                })
                .count();
            let fn_reserve = if fn_count > 0 {
                fn_count as f64 * (line_mm * 1.6) + 2.0
            } else {
                0.0
            };
            let max_bottom = pg.body_y_mm + pg.body_height_mm - fn_reserve;
            let num_cols = pg.columns.len().max(1);
            for col_idx in 0..num_cols {
                let mut col_block_indices = Vec::new();
                let mut last_bottom = 0.0f64;
                for (bi, blk) in pg.blocks.iter().enumerate() {
                    let matches_col = match blk {
                        PlannedBlock::Paragraph { column, .. } => *column as usize == col_idx,
                        PlannedBlock::Heading {
                            placement, x_mm, ..
                        } => {
                            placement != "margin-side"
                                && pg
                                    .columns
                                    .get(col_idx)
                                    .is_some_and(|c| (*x_mm - c.x_mm).abs() <= 1.0)
                        }
                        PlannedBlock::Callout { x_mm, .. } => pg
                            .columns
                            .get(col_idx)
                            .is_some_and(|c| (*x_mm - c.x_mm).abs() <= 1.0),
                        PlannedBlock::Title { .. } => col_idx == 0,
                        PlannedBlock::Figure { .. }
                        | PlannedBlock::Table { .. }
                        | PlannedBlock::Note { .. } => false,
                    };
                    if matches_col {
                        let b = match blk {
                            PlannedBlock::Title {
                                y_mm, height_mm, ..
                            }
                            | PlannedBlock::Heading {
                                y_mm, height_mm, ..
                            }
                            | PlannedBlock::Paragraph {
                                y_mm, height_mm, ..
                            }
                            | PlannedBlock::Callout {
                                y_mm, height_mm, ..
                            } => y_mm + height_mm,
                            _ => 0.0,
                        };
                        last_bottom = last_bottom.max(b);
                        col_block_indices.push(bi);
                    }
                }
                if col_block_indices.len() < 2 {
                    continue;
                }
                let raw_slack = (max_bottom - last_bottom).clamp(0.0, line_mm * 4.0);
                let slack = if p.baseline_grid == "locked" {
                    (raw_slack / line_mm).floor() * line_mm
                } else {
                    raw_slack
                };
                if slack <= 0.2 {
                    continue;
                }
                let intervals = col_block_indices.len() - 1;
                if p.baseline_grid == "locked" {
                    let total_steps = (slack / line_mm).round() as usize;
                    for (pos, &bi) in col_block_indices.iter().enumerate() {
                        let added_steps = (pos * total_steps) / intervals;
                        let dy = added_steps as f64 * line_mm;
                        match &mut pg.blocks[bi] {
                            PlannedBlock::Title { y_mm, .. }
                            | PlannedBlock::Heading { y_mm, .. }
                            | PlannedBlock::Paragraph { y_mm, .. }
                            | PlannedBlock::Callout { y_mm, .. } => *y_mm += dy,
                            _ => {}
                        }
                    }
                } else {
                    let step = slack / intervals as f64;
                    for (pos, &bi) in col_block_indices.iter().enumerate() {
                        let dy = step * pos as f64;
                        match &mut pg.blocks[bi] {
                            PlannedBlock::Title { y_mm, .. }
                            | PlannedBlock::Heading { y_mm, .. }
                            | PlannedBlock::Paragraph { y_mm, .. }
                            | PlannedBlock::Callout { y_mm, .. } => *y_mm += dy,
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    let total_pages = pages.len() as u32;
    let mut active_section_title = format_doc_text(&brief.title, style);
    for pg in &mut pages {
        if let Some(ht) = pg.blocks.iter().find_map(|b| match b {
            PlannedBlock::Heading { text, .. } => Some(text.as_str()),
            _ => None,
        }) {
            active_section_title = ht.to_owned();
        }
        pg.folio = format_folio(pg.page_number, total_pages, &p.page_numbering);
        if matches!(pg.page_type.as_str(), "blank" | "cover") {
            continue;
        }
        let suppress_header = total_pages > 1
            && pg.page_type == "opener"
            && p.page_types.iter().any(|t| t == "opener");
        if !suppress_header && p.header_place != "none" {
            pg.header = Some(build_furniture(
                &p.header_place,
                &p.header_rule,
                &p.header_content,
                brief,
                style,
                pg,
                &active_section_title,
            ));
        }
        if p.footer_place != "none" {
            let mut ftr = build_furniture(
                &p.footer_place,
                &p.footer_rule,
                &p.footer_content,
                brief,
                style,
                pg,
                &active_section_title,
            );
            if pg.header.is_none()
                && let Some(sn) = &style.brand.short_name
            {
                let already = [&ftr.left_text, &ftr.centre_text, &ftr.right_text]
                    .iter()
                    .any(|t| t.as_deref().is_some_and(|s| s.contains(sn)));
                if !already {
                    match &mut ftr.left_text {
                        Some(s) => *s = format!("{sn}  |  {s}"),
                        None => ftr.left_text = Some(sn.clone()),
                    }
                }
            }
            pg.footer = Some(ftr);
        }
    }

    pages
}

/// What the order gives for one word of `header-content` or `footer-content`. The page's own
/// number and the title of the section are always there.
pub fn furniture_text<'a>(token: &str, brief: &'a PrintBrief) -> Option<&'a str> {
    match token {
        "author" => brief.author.as_deref(),
        "date" => brief.date.as_deref(),
        "reference" => brief.reference.as_deref(),
        "copyright" => brief.copyright.as_deref(),
        "contact" => brief.contact.as_deref(),
        _ => None,
    }
}

fn build_furniture(
    place: &str,
    rule: &str,
    content: &[String],
    brief: &PrintBrief,
    style: &ResolvedPrintStyle,
    pg: &PlannedPage,
    active_section_title: &str,
) -> RunningFurniture {
    let mut items: Vec<String> = content
        .iter()
        .filter_map(|tok| match tok.as_str() {
            "page-number" => Some(pg.folio.clone()),
            "document-title" => Some(format_doc_text(&brief.title, style)),
            "chapter-title" | "section-title" => Some(active_section_title.to_owned()),
            given => furniture_text(given, brief).map(str::to_owned),
        })
        .collect();

    if let Some(sn) = &style.brand.short_name
        && !sn.trim().is_empty()
        && !items.iter().any(|s| s.contains(sn))
    {
        items.insert(0, sn.clone());
    }

    let joined = items.join("  |  ");

    let is_outer_right = !(style.page.sides == "facing" && pg.parity == "verso");
    let (mut left_text, mut centre_text, mut right_text) = (None, None, None);

    match place {
        "centre" => centre_text = (!joined.is_empty()).then_some(joined),
        "outer" => {
            if is_outer_right {
                right_text = (!joined.is_empty()).then_some(joined);
            } else {
                left_text = (!joined.is_empty()).then_some(joined);
            }
        }
        "inner" => {
            if is_outer_right {
                left_text = (!joined.is_empty()).then_some(joined);
            } else {
                right_text = (!joined.is_empty()).then_some(joined);
            }
        }
        "split" => {
            if items.len() >= 2 {
                let mid = items.len() / 2;
                let a = items[..mid].join("  |  ");
                let b = items[mid..].join("  |  ");
                if is_outer_right {
                    left_text = Some(a);
                    right_text = Some(b);
                } else {
                    left_text = Some(b);
                    right_text = Some(a);
                }
            } else if !joined.is_empty() {
                if is_outer_right {
                    right_text = Some(joined);
                } else {
                    left_text = Some(joined);
                }
            }
        }
        "full-width" => {
            left_text = (!joined.is_empty()).then_some(joined);
        }
        _ => {}
    }

    RunningFurniture {
        place: place.to_owned(),
        rule: rule.to_owned(),
        left_text,
        centre_text,
        right_text,
    }
}

fn build_marks(pages: &[PlannedPage], sections: &[ResolvedSection]) -> Vec<Mark> {
    let mut marks = Vec::new();
    let total_pages = pages.len().max(1) as u64;
    marks.push(Mark {
        id: "page".to_owned(),
        kind: MarkKind::Page,
        position: MarkPosition::Number(1),
        length: Some(total_pages),
        words: Some(format!("{total_pages} page(s)")),
    });

    let mut seen_sections = BTreeSet::new();
    let mut first_figure: Option<(u32, f64, f64, String)> = None;
    let mut fig_count = 0u64;
    let mut seen_figs = BTreeSet::new();

    for pg in pages {
        for blk in &pg.blocks {
            match blk {
                PlannedBlock::Heading {
                    section_id, text, ..
                } => {
                    if seen_sections.insert(section_id.clone()) {
                        marks.push(Mark {
                            id: format!("page:{section_id}"),
                            kind: MarkKind::Page,
                            position: MarkPosition::Number(i64::from(pg.page_number)),
                            length: Some(1),
                            words: Some(text.clone()),
                        });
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
                    fig_count += 1;
                    if first_figure.is_none() {
                        first_figure = Some((pg.page_number, *x_mm, *y_mm, caption.clone()));
                    }
                    if seen_figs.insert(figure_id.clone()) {
                        marks.push(Mark {
                            id: format!("figure:{figure_id}"),
                            kind: MarkKind::Place,
                            position: MarkPosition::Coords(vec![
                                i64::from(pg.page_number),
                                (*x_mm * 1000.0).round() as i64,
                                (*y_mm * 1000.0).round() as i64,
                                (*width_mm * 1000.0).round() as i64,
                                (*height_mm * 1000.0).round() as i64,
                            ]),
                            length: Some(1),
                            words: Some(caption.clone()),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    for sec in sections {
        if seen_sections.insert(sec.id.clone()) {
            marks.push(Mark {
                id: format!("page:{}", sec.id),
                kind: MarkKind::Page,
                position: MarkPosition::Number(1),
                length: Some(1),
                words: Some(sec.title.clone()),
            });
        }
    }

    let (fig_pos, fig_words) = match first_figure {
        Some((p, x, y, cap)) => (
            MarkPosition::Text(format!("p{p}:({x:.1}mm,{y:.1}mm)")),
            Some(cap),
        ),
        None => (
            MarkPosition::Text("none".to_owned()),
            Some("no figures in document".to_owned()),
        ),
    };
    marks.push(Mark {
        id: "figure".to_owned(),
        kind: MarkKind::Place,
        position: fig_pos,
        length: Some(fig_count),
        words: fig_words,
    });

    marks
}
