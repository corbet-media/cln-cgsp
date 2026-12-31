//! Resolved `cds` descriptions (`page`, `brand`, `look`, `outline`, `graphic`, `image`, `tone`)
//! backed by `cgs-design`. Person's verbatim words always win over derived fields.

use std::collections::BTreeMap;

use cgs::Result;
use cgs::descriptions::{EntryView, FieldAdjustment, MadeNotFollowed, Uses};
use cgs::door::Usual;
use cgs::faces::Fonts;
use cgs::noun::PersonNote;
use cgs_colour::{Rgba, contrast};
use cgs_design::number::{Compact, Form, Habit, Numbers};
use cgs_design::words::has_affirmative_phrase;
use cgs_design::{
    BrandTokens, DesignReader, MarkRules, OpenChoice, OutlineSpec, PageLayout, Palette,
    PaletteOptions, PaletteRole, REASON_UNKNOWN_VALUE, Shown, Spacing, SurfaceStyle, Typography,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::brief::PrintBrief;
use crate::plan::{self, PlannedBlock, PlannedPage};
use crate::tone::{self, ToneGuidance};
use crate::usual;

pub const NEUTRAL_DESCRIPTION: &str = "cgs-neutral-light";
pub const PT_PER_CSS_PX: f64 = cgs_design::PT_PER_CSS_PX;

/// The least margin in which a line of a running header or footer stands clear of the text.
const LEAST_BAND_MM: f64 = 8.0;

pub type BrandParams = BrandTokens;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageParams {
    pub look_ref: Option<String>,
    pub format: String,
    pub continuous: bool,
    pub width_mm: f64,
    pub height_mm: f64,
    pub orientation: String,
    pub sides: String,
    pub margin_top_mm: f64,
    pub margin_bottom_mm: f64,
    pub margin_inner_mm: f64,
    pub margin_outer_mm: f64,
    pub grid_kind: String,
    pub columns: u32,
    pub column_gap_mm: f64,
    pub column_rule: String,
    pub measure: [u32; 2],
    pub margin_column: String,
    pub margin_column_width_mm: f64,
    pub margin_column_gap_mm: f64,
    pub baseline_grid: String,
    pub page_types: Vec<String>,
    pub section_start: String,
    pub opener_sinkage_mm: f64,
    pub heading_placement: String,
    pub float_width: String,
    pub notes_placement: String,
    pub header_place: String,
    pub header_content: Vec<String>,
    pub header_rule: String,
    pub footer_place: String,
    pub footer_content: Vec<String>,
    pub footer_rule: String,
    pub page_numbering: String,
    pub text_alignment: String,
    pub paragraph_signal: String,
    pub indent_size_em: f64,
    pub paragraph_gap_lines: f64,
    pub hyphenation: String,
    pub bottom_edge: String,
    pub binding_offset_mm: f64,
    pub bleed_mm: f64,
    pub fold_marks: String,
}

impl Default for PageParams {
    fn default() -> Self {
        Self::from_layout(PageLayout::neutral())
    }
}

impl PageParams {
    fn from_layout(layout: PageLayout) -> Self {
        let usual = usual::copy();
        Self {
            look_ref: layout.look_ref,
            format: layout.format,
            continuous: layout.continuous,
            width_mm: layout.width_mm,
            height_mm: layout.height_mm,
            orientation: layout.orientation,
            sides: layout.sides,
            margin_top_mm: layout.margin_top_mm,
            margin_bottom_mm: layout.margin_bottom_mm,
            margin_inner_mm: layout.margin_inner_mm,
            margin_outer_mm: layout.margin_outer_mm,
            grid_kind: layout.grid_kind,
            columns: layout.columns,
            column_gap_mm: layout.column_gap_mm,
            column_rule: layout.column_rule,
            measure: layout.measure,
            margin_column: layout.margin_column,
            margin_column_width_mm: layout.margin_column_width_mm,
            margin_column_gap_mm: layout.margin_column_gap_mm,
            baseline_grid: layout.baseline_grid,
            page_types: usual.copied("page.page-types"),
            section_start: usual.copied("page.section-start"),
            opener_sinkage_mm: usual.copied("page.opener-sinkage"),
            heading_placement: usual.copied("page.heading-placement"),
            float_width: usual.copied("page.float-width"),
            notes_placement: usual.copied("page.notes-placement"),
            header_place: usual.copied("page.header-place"),
            header_content: usual.copied("page.header-content"),
            header_rule: usual.copied("page.header-rule"),
            footer_place: usual.copied("page.footer-place"),
            footer_content: usual.copied("page.footer-content"),
            footer_rule: usual.copied("page.footer-rule"),
            page_numbering: usual.copied("page.page-numbering"),
            text_alignment: usual.copied("page.text-alignment"),
            paragraph_signal: usual.copied("page.paragraph-signal"),
            indent_size_em: usual.copied("page.indent-size"),
            paragraph_gap_lines: usual.copied("page.paragraph-gap"),
            hyphenation: usual.copied("page.hyphenation"),
            bottom_edge: usual.copied("page.bottom-edge"),
            binding_offset_mm: usual.copied("page.binding-offset"),
            bleed_mm: usual.copied("page.bleed"),
            fold_marks: usual.copied("page.fold-marks"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookParams {
    pub brand: Option<String>,
    pub polarity: String,
    pub ground: String,
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    /// Filled boxes. A brand's name is set in `accent_text`, the bar beside a callout is drawn in
    /// `accent_mark`; so are info, success, warning and danger, which stand nowhere else.
    pub accent: String,
    pub accent_text: String,
    pub accent_mark: String,
    pub accent_ink: String,
    /// Frames of tables and boxes: the look's hairline, unless the graphic asks for a contrast.
    pub border: String,
    /// Lines of the page itself: under headings, over notes, beside columns.
    pub rule: String,
    pub palette: Vec<String>,
    pub info: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub contrast_min: f64,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    /// Base font size in 96 dpi CSS px (`cdsl.type-base`).
    pub type_base_px: f64,
    pub type_ratio: f64,
    /// Explicit font stops in 96 dpi CSS px (`cdsl.type-steps`).
    pub type_steps_px: Option<Vec<f64>>,
    pub weight_display: f64,
    pub weight_body: f64,
    pub line_height: f64,
    pub line_height_display: f64,
    pub tracking_display_em: f64,
    pub radius_px: f64,
    pub border_width_px: f64,
    pub border_style: String,
    pub space_base_px: f64,
    /// Multipliers of `space-base` (`cdsl.space-steps`).
    pub space_steps: Option<Vec<f64>>,
}

/// The muted ink, which every text can be read in, unless marks are asked to stand out even more.
fn rule_colour(pal: &Palette) -> Rgba {
    let enough = [pal.ground, pal.surface, pal.surface_alt]
        .into_iter()
        .all(|ground| contrast(pal.ink_muted, ground) >= pal.mark_contrast_min);
    if enough {
        pal.ink_muted
    } else {
        pal.marks.border
    }
}

impl LookParams {
    fn from_blocks(
        brand: Option<String>,
        pal: &Palette,
        typo: &Typography,
        surf: &SurfaceStyle,
        space: &Spacing,
    ) -> Self {
        Self {
            brand,
            polarity: pal.polarity.as_str().to_owned(),
            ground: pal.ground.hex(),
            surface: pal.surface.hex(),
            surface_alt: pal.surface_alt.hex(),
            ink: pal.ink.hex(),
            ink_muted: pal.ink_muted.hex(),
            accent: pal.accent.hex(),
            accent_text: pal.text.accent.hex(),
            accent_mark: pal.marks.accent.hex(),
            accent_ink: pal.accent_ink.hex(),
            border: pal.border.hex(),
            rule: rule_colour(pal).hex(),
            palette: pal.series.iter().map(|c| c.hex()).collect(),
            info: pal.mark_of(PaletteRole::Info).hex(),
            success: pal.mark_of(PaletteRole::Success).hex(),
            warning: pal.mark_of(PaletteRole::Warning).hex(),
            danger: pal.mark_of(PaletteRole::Danger).hex(),
            contrast_min: pal.contrast_min,
            display_face: typo.display_face.clone(),
            body_face: typo.body_face.clone(),
            mono_face: typo.mono_face.clone(),
            type_base_px: typo.type_base_px,
            type_ratio: typo.type_ratio,
            type_steps_px: typo.type_steps_px.clone(),
            weight_display: typo.weight_display,
            weight_body: typo.weight_body,
            line_height: typo.line_height,
            line_height_display: typo.line_height_display,
            tracking_display_em: typo.tracking_display_em,
            radius_px: surf.radius_px,
            border_width_px: surf.border_width_px,
            border_style: surf.border_style.clone(),
            space_base_px: space.base_px,
            space_steps: space.steps.clone(),
        }
    }

    pub fn body_pt(&self) -> f64 {
        self.type_base_px * PT_PER_CSS_PX
    }

    pub fn heading_pt(&self) -> f64 {
        self.type_steps_px
            .as_ref()
            .and_then(|s| s.get(1).copied())
            .map(|px| px * PT_PER_CSS_PX)
            .unwrap_or(self.body_pt() * self.type_ratio)
    }

    pub fn display_pt(&self) -> f64 {
        self.type_steps_px
            .as_ref()
            .and_then(|s| s.last().copied())
            .map(|px| px * PT_PER_CSS_PX)
            .unwrap_or(self.body_pt() * self.type_ratio * self.type_ratio)
    }

    /// A step of the spacing scale. The usual scale starts with 0.5, 1 and 1.5, so a cell takes
    /// step 0, a box step 1 and the gap between blocks step 2.
    pub fn space_step_pt(&self, index: usize, fallback_mult: f64) -> f64 {
        let mult = self
            .space_steps
            .as_ref()
            .and_then(|s| s.get(index).copied().or_else(|| s.last().copied()))
            .unwrap_or(fallback_mult);
        self.space_base_px * mult * PT_PER_CSS_PX
    }
}

impl Default for LookParams {
    fn default() -> Self {
        let pal = Palette::neutral(cgs_design::Polarity::Light);
        let typo = Typography::neutral();
        let surf = SurfaceStyle::neutral();
        let space = Spacing::neutral();
        Self::from_blocks(None, &pal, &typo, &surf, &space)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlinePartSpec {
    pub id: String,
    pub role: Option<String>,
    pub level: Option<u32>,
    pub transition: Option<String>,
    pub presence: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineParams {
    pub entry: Option<String>,
    pub parts: Vec<OutlinePartSpec>,
}

impl From<OutlineSpec> for OutlineParams {
    fn from(spec: OutlineSpec) -> Self {
        Self {
            entry: spec.entry,
            parts: spec
                .parts
                .into_iter()
                .map(|p| OutlinePartSpec {
                    id: p.id,
                    role: p.role,
                    level: p.level,
                    transition: p.transition.map(OpenChoice::into_string),
                    presence: p.presence,
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicParams {
    pub look_ref: Option<String>,
    pub polarity: Option<String>,
    pub mark_contrast_min: f64,
    pub stroke_width_px: f64,
    pub dash_style: String,
    pub element_gap_px: f64,
    pub number_format: String,
}

impl Default for GraphicParams {
    fn default() -> Self {
        let usual = usual::copy();
        Self {
            look_ref: None,
            polarity: None,
            mark_contrast_min: usual.copied("graphic.mark-contrast-min"),
            stroke_width_px: usual.copied("graphic.stroke-width"),
            dash_style: usual.copied("graphic.dash-style"),
            element_gap_px: usual.copied("graphic.element-gap"),
            number_format: usual.copied("graphic.number-format"),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageParams {
    pub look_ref: Option<String>,
    pub aspect: Option<String>,
    pub negative_space: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedPrintStyle {
    pub description_name: String,
    /// All colours with their forms; `look` holds those the page shows.
    pub colours: Palette,
    pub page: PageParams,
    pub brand: BrandParams,
    /// What the brand asks of its logo; followed only where one is drawn.
    pub mark: MarkRules,
    pub look: LookParams,
    pub outline: OutlineParams,
    pub graphic: GraphicParams,
    pub image: ImageParams,
    pub tone: ToneGuidance,
    /// The language the pages are written in: the order's, else the tone's; `None` is English.
    pub language: Option<String>,
    pub entry_words: Vec<String>,
    pub person_words: Vec<String>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
}

impl ResolvedPrintStyle {
    /// Puts the family whose files are at hand at the head of each face's list, so that the plan
    /// names what is drawn, and tells which families were passed over. A list that already begins
    /// with it stays as it is.
    pub fn take_faces(&mut self, fonts: &Fonts) -> Result<Vec<FieldAdjustment>> {
        let look = &mut self.look;
        let told = [
            fonts.take("look.display-face", &mut look.display_face)?,
            fonts.take("look.body-face", &mut look.body_face)?,
            fonts.take("look.mono-face", &mut look.mono_face)?,
        ];
        Ok(told.into_iter().flatten().collect())
    }

    /// No logo is drawn: what the brand asks of it was not followed by anything.
    pub fn forget_mark_rules(&mut self) {
        if let Some(fields) = self.used_fields.get_mut("brand") {
            fields.retain(|field| field != "clear-space" && field != "min-size-mm");
            if fields.is_empty() {
                self.used_fields.remove("brand");
            }
        }
    }

    /// Without an order: its language and the door's usual values are missing.
    pub fn resolve(entries: &BTreeMap<String, EntryView>, person_notes: &[PersonNote]) -> Self {
        Self::resolve_for_order(entries, person_notes, None, usual::copy())
    }

    pub fn resolve_for_order(
        entries: &BTreeMap<String, EntryView>,
        person_notes: &[PersonNote],
        order_language: Option<&str>,
        usual: &Usual,
    ) -> Self {
        let uses = Uses::from_toml(crate::generator::USES_TOML).ok();
        let mut reader = DesignReader::new(entries, person_notes, uses.as_ref())
            .with_usual(usual.or(usual::copy()));
        reader.delegate_category("tone");
        reader.follow_ref("page", "look");
        reader.follow_ref("graphic", "look");
        reader.follow_ref("image", "look");
        reader.follow_ref("look", "brand");

        let mut page = resolve_page(&mut reader);
        let brand = BrandTokens::read(&mut reader);
        let mark = MarkRules::in_print(&mut reader);
        let look_brand_ref = reader
            .reference(&["look.brand"], "brand", true)
            .map(|r| r.expr);
        let pal = Palette::read(
            &mut reader,
            PaletteOptions {
                allow_substrate: false,
                graphic_polarity_fallback: true,
                graphic_overrides_look_polarity: false,
            },
        );
        let typo = Typography::read(&mut reader, None);
        let surf = SurfaceStyle::read(&mut reader);
        let space = Spacing::read(&mut reader);
        let mut look = LookParams::from_blocks(look_brand_ref, &pal, &typo, &surf, &space);
        if reader.has_field("graphic.mark-contrast-min") {
            look.border = pal.marks.border.hex();
        }

        let mut outline = OutlineSpec::read(&mut reader);
        for part in &mut outline.parts {
            // A word of one's own for a transition is for somebody who writes; type is set by code.
            if let Some(OpenChoice::Custom(_)) = part.transition {
                part.transition = None;
                reader.reject("outline", "transition", REASON_UNKNOWN_VALUE);
            }
            // The bookmarks of a PDF and the headings of a page know six levels.
            if part.level.is_some_and(|level| level > 6) {
                part.level = None;
                reader.reject("outline", "level", "no heading is deeper than level 6");
            }
        }
        let outline = OutlineParams::from(outline);
        let mut graphic = resolve_graphic(&mut reader, &surf, &space, pal.polarity);
        let image = resolve_image(&mut reader);

        apply_print_person_words(person_notes, &mut page, &mut graphic);

        let entry_words =
            reader.collect_entry_words(&["page", "brand", "look", "outline", "graphic", "image"]);
        let description_name = reader.joined_description_name(
            &[
                "page", "brand", "look", "outline", "graphic", "image", "tone",
            ],
            "+",
            NEUTRAL_DESCRIPTION,
        );

        let mut record = reader.finish();

        let tone = tone::resolve_tone(
            entries,
            uses.as_ref(),
            order_language,
            &mut record.used_fields,
            &mut record.not_followed,
        );

        let language = order_language
            .map(str::to_owned)
            .or_else(|| tone.language_tag.clone());

        Self {
            description_name,
            colours: pal,
            page,
            brand,
            mark,
            look,
            outline,
            graphic,
            image,
            tone,
            language,
            entry_words,
            person_words: person_notes.iter().map(|n| n.text.clone()).collect(),
            used_fields: record.used_fields,
            not_followed: record.not_followed,
        }
    }

    /// A header needs a margin to stand in and something to say. Where the page or the order has
    /// neither, it is left out and the record says why; so is a footer.
    pub fn fit_furniture(&mut self, brief: &PrintBrief) {
        let page = &mut self.page;
        let bands = [
            (
                "header",
                page.margin_top_mm,
                &mut page.header_place,
                &page.header_content,
                &page.header_rule,
            ),
            (
                "footer",
                page.margin_bottom_mm,
                &mut page.footer_place,
                &page.footer_content,
                &page.footer_rule,
            ),
        ];
        let mut told = Vec::new();
        for (band, margin, place, content, rule) in bands {
            if place == "none" {
                continue;
            }
            let own = [
                "page-number",
                "document-title",
                "chapter-title",
                "section-title",
            ];
            let says = |token: &String| {
                own.contains(&token.as_str()) || plan::furniture_text(token, brief).is_some()
            };
            if margin < LEAST_BAND_MM {
                let reason = format!("a margin of {margin} mm has no room for it");
                for (field, value) in [
                    ("place", json!(place)),
                    ("content", json!(content)),
                    ("rule", json!(rule)),
                ] {
                    told.push((format!("{band}-{field}"), value, reason.clone()));
                }
            } else if !content.iter().any(says) && self.brand.short_name.is_none() {
                let reason = format!("the order gives no {}", content.join(", no "));
                told.push((format!("{band}-content"), json!(content), reason));
            } else {
                continue;
            }
            *place = "none".to_owned();
        }
        for (field, value, reason) in told {
            self.leave(&field, value, reason);
        }
    }

    /// Moves a field of `page` from those followed to those that are not.
    fn leave(&mut self, field: &str, value: Value, reason: String) {
        let Some(used) = self.used_fields.get_mut("page") else {
            return;
        };
        let Some(at) = used.iter().position(|f| f == field) else {
            return;
        };
        used.remove(at);
        if used.is_empty() {
            self.used_fields.remove("page");
        }
        self.not_followed.push(MadeNotFollowed {
            category: "page".to_owned(),
            field: field.to_owned(),
            value,
            reason,
        });
    }

    /// The writer of the numbers in printed tables, and what to tell where the language of the
    /// pages cannot be written as the design asks.
    pub fn numbers(&self) -> (Numbers, Option<FieldAdjustment>) {
        // The design says one of the four forms, so the fallback is never taken.
        let form = Form::named(&self.graphic.number_format).unwrap_or(Form::Grouped);
        // Print shortens to two decimals and writes a billion as `G`.
        let habit = Habit {
            compact: Compact {
                places: 2,
                large_places: 2,
                billion: 'G',
                ..Habit::USUAL.compact
            },
            ..Habit::USUAL
        };
        Numbers::new(form, habit, self.language.as_deref())
    }

    /// Which said colours these pages show in another form.
    pub fn adjustments(&self, pages: &[PlannedPage]) -> Vec<FieldAdjustment> {
        let mut shown = Vec::new();
        if self.look.border != self.colours.border.hex() {
            shown.push(Shown::Mark(PaletteRole::Border));
        }
        for block in pages.iter().flat_map(|page| &page.blocks) {
            let new = match block {
                PlannedBlock::Title {
                    brand_name,
                    brand_slogan,
                    ..
                } if brand_name.is_some() || brand_slogan.is_some() => {
                    Shown::Text(PaletteRole::Accent)
                }
                PlannedBlock::Callout { tone, .. } => match tone.as_deref() {
                    Some("info") => Shown::Mark(PaletteRole::Info),
                    Some("success") => Shown::Mark(PaletteRole::Success),
                    Some("warning") => Shown::Mark(PaletteRole::Warning),
                    Some("danger") => Shown::Mark(PaletteRole::Danger),
                    Some("accent") => continue,
                    _ => Shown::Mark(PaletteRole::Accent),
                },
                _ => continue,
            };
            if !shown.contains(&new) {
                shown.push(new);
            }
        }
        self.colours.adjustments(&shown)
    }

    pub fn design_json(&self) -> Value {
        let mut design = json!({
            "description": self.description_name,
            "page": self.page,
            "brand": self.brand,
            "look": self.look,
            "outline": self.outline,
            "graphic": self.graphic,
            "image": self.image,
            "tone": self.tone,
            "entryWords": self.entry_words,
            "personWords": self.person_words,
        });
        // Only where the brand asks something: a plan of a design without it reads as before.
        if self.mark.clear_space.is_some() || self.mark.min_height.is_some() {
            design["mark"] = json!({
                "clearSpace": self.mark.clear_space,
                "minSizeMm": self.mark.min_height,
            });
        }
        design
    }
}

/// An endless page has no next one: sections follow each other, and nothing gets a page to itself.
fn keep_on_one_page(reader: &mut DesignReader<'_>, page: &mut PageParams) {
    const NO_NEXT: &str = "a continuous page has no next page";
    if page.section_start != "inline" {
        reader.reject_used("page", "section-start", NO_NEXT);
        page.section_start = "inline".to_owned();
    }
    let own_page = |kind: &String| matches!(kind.as_str(), "cover" | "title" | "blank");
    if page.page_types.iter().any(own_page) {
        reader.reject_used("page", "page-types", NO_NEXT);
        page.page_types.retain(|kind| !own_page(kind));
    }
    // The end of the text and the foot of the page are the same place.
    if page.notes_placement == "endnote" {
        page.notes_placement = "footnote".to_owned();
    }
}

fn resolve_page(reader: &mut DesignReader<'_>) -> PageParams {
    let mut out = PageParams::from_layout(PageLayout::read(reader));

    const CONTENT_TOKENS: &[&str] = &[
        "document-title",
        "chapter-title",
        "section-title",
        "author",
        "date",
        "page-number",
        "reference",
        "copyright",
        "contact",
    ];
    out.page_types = reader.choices(
        &["page.page-types"],
        &[
            "cover",
            "title",
            "front-matter",
            "opener",
            "body",
            "first-page",
            "appendix",
            "blank",
        ],
        false,
        &out.page_types,
    );
    out.section_start = reader.choice(
        &["page.section-start"],
        &["recto", "verso", "new-page", "inline"],
        &out.section_start,
    );
    out.opener_sinkage_mm = reader.number(
        &["page.opener-sinkage"],
        Some("mm"),
        Some(0.0),
        None,
        out.opener_sinkage_mm,
    );
    out.heading_placement = reader.choice(
        &["page.heading-placement"],
        &["inline-block", "hangline", "margin-side", "run-in"],
        &out.heading_placement,
    );
    out.float_width = reader.choice(
        &["page.float-width"],
        &["column", "span-all", "outer-margin", "full-bleed", "spread"],
        &out.float_width,
    );
    out.notes_placement = reader.choice(
        &["page.notes-placement"],
        &["none", "footnote", "sidenote", "endnote"],
        &out.notes_placement,
    );
    if out.continuous {
        keep_on_one_page(reader, &mut out);
    }
    out.header_place = reader.choice(
        &["page.header-place"],
        &["none", "outer", "inner", "centre", "split", "full-width"],
        &out.header_place,
    );
    out.header_content = reader.choices(
        &["page.header-content"],
        CONTENT_TOKENS,
        false,
        &out.header_content,
    );
    out.header_rule = reader.choice(
        &["page.header-rule"],
        &["none", "hairline", "double"],
        &out.header_rule,
    );
    out.footer_place = reader.choice(
        &["page.footer-place"],
        &["none", "outer", "inner", "centre", "split", "full-width"],
        &out.footer_place,
    );
    out.footer_content = reader.choices(
        &["page.footer-content"],
        CONTENT_TOKENS,
        false,
        &out.footer_content,
    );
    out.footer_rule = reader.choice(
        &["page.footer-rule"],
        &["none", "hairline", "double"],
        &out.footer_rule,
    );
    out.page_numbering = reader.choice(
        &["page.page-numbering"],
        &["arabic", "roman-lower", "page-of-total"],
        &out.page_numbering,
    );
    out.text_alignment = reader.choice(
        &["page.text-alignment"],
        &["left", "justify", "centre", "right"],
        &out.text_alignment,
    );
    out.paragraph_signal = reader.choice(
        &["page.paragraph-signal"],
        &["indent", "space", "both"],
        &out.paragraph_signal,
    );
    out.indent_size_em = reader.number(
        &["page.indent-size"],
        Some("em"),
        Some(0.0),
        None,
        out.indent_size_em,
    );
    out.paragraph_gap_lines = reader.number(
        &["page.paragraph-gap"],
        Some("lines"),
        Some(0.0),
        None,
        out.paragraph_gap_lines,
    );
    out.hyphenation = reader.choice(
        &["page.hyphenation"],
        &["auto", "no-across-page", "none"],
        &out.hyphenation,
    );
    out.bottom_edge = reader.choice(
        &["page.bottom-edge"],
        &["flush", "ragged"],
        &out.bottom_edge,
    );
    out.binding_offset_mm = reader.number(
        &["page.binding-offset"],
        Some("mm"),
        Some(0.0),
        None,
        out.binding_offset_mm,
    );
    out.bleed_mm = reader.number(&["page.bleed"], Some("mm"), Some(0.0), None, out.bleed_mm);
    out.fold_marks = reader.choice(
        &["page.fold-marks"],
        &["none", "din-5008-a", "din-5008-b", "trifold", "bifold"],
        &out.fold_marks,
    );

    out
}

fn resolve_graphic(
    reader: &mut DesignReader<'_>,
    surf: &SurfaceStyle,
    space: &Spacing,
    _look_polarity: cgs_design::Polarity,
) -> GraphicParams {
    let mut out = GraphicParams {
        look_ref: reader
            .reference(&["graphic.look"], "look", false)
            .map(|r| r.expr),
        ..GraphicParams::default()
    };
    out.polarity = reader.opt_choice(&["graphic.polarity"], &["light", "dark"]);
    out.mark_contrast_min = reader.number(
        &["graphic.mark-contrast-min"],
        Some("ratio"),
        Some(1.0),
        Some(21.0),
        out.mark_contrast_min,
    );
    out.stroke_width_px = surf
        .stroke_width_px
        .unwrap_or_else(|| reader.usual_number("graphic.stroke-width", out.stroke_width_px));
    if let Some(ds) = &surf.dash_style {
        out.dash_style = ds.clone();
    }
    out.element_gap_px = space
        .element_gap_px
        .unwrap_or_else(|| reader.usual_number("graphic.element-gap", out.element_gap_px));
    out.number_format = reader.choice(
        &["graphic.number-format"],
        &["compact-si", "grouped", "plain", "scientific"],
        &out.number_format,
    );
    out
}

fn resolve_image(reader: &mut DesignReader<'_>) -> ImageParams {
    let mut out = ImageParams::default();
    if reader.entry("image").is_none() {
        return out;
    }
    out.look_ref = reader
        .reference(&["image.look"], "look", false)
        .map(|r| r.expr);
    if let Some(raw_aspect) = reader.text(&["image.aspect"]) {
        let trimmed = raw_aspect.trim();
        if trimmed == "auto" || parse_aspect_ratio(trimmed).is_some() {
            out.aspect = Some(trimmed.to_owned());
        } else {
            reader.reject(
                "image",
                "aspect",
                "expected W:H ratio (e.g. 3:2, 16:9) or auto",
            );
        }
    }
    out.negative_space = reader.opt_choice(
        &["image.negative-space"],
        &["tight", "balanced", "generous", "minimal", "expansive"],
    );
    out
}

pub fn parse_aspect_ratio(s: &str) -> Option<f64> {
    let (w, h) = s.split_once(':')?;
    let wf: f64 = w.trim().parse().ok()?;
    let hf: f64 = h.trim().parse().ok()?;
    if wf > 0.0 && hf > 0.0 {
        Some(wf / hf)
    } else {
        None
    }
}

fn apply_print_person_words(
    notes: &[PersonNote],
    page: &mut PageParams,
    graphic: &mut GraphicParams,
) {
    for note in notes {
        let lower = note.text.to_ascii_lowercase();
        if ["dark mode", "dark polarity", "dark theme"]
            .iter()
            .any(|p| has_affirmative_phrase(&lower, p))
        {
            graphic.polarity = Some("dark".to_owned());
        } else if ["light mode", "light polarity", "light theme"]
            .iter()
            .any(|p| has_affirmative_phrase(&lower, p))
        {
            graphic.polarity = Some("light".to_owned());
        }

        if has_affirmative_phrase(&lower, "no bleed")
            || has_affirmative_phrase(&lower, "zero bleed")
        {
            page.bleed_mm = 0.0;
        }
        if has_affirmative_phrase(&lower, "ragged bottom") {
            page.bottom_edge = "ragged".to_owned();
        } else if has_affirmative_phrase(&lower, "flush bottom") {
            page.bottom_edge = "flush".to_owned();
        }
        if has_affirmative_phrase(&lower, "page-of-total") {
            page.page_numbering = "page-of-total".to_owned();
        } else if has_affirmative_phrase(&lower, "roman-lower") {
            page.page_numbering = "roman-lower".to_owned();
        }
    }
}
