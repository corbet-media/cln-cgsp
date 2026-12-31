//! Brief types, JSON Schema, and all-faults-at-once validation for `print.document`.

use std::collections::{BTreeMap, BTreeSet};

use cgs::noun::{Rights, ThirdParty, is_work_path};

fn is_plain_role(role: &str) -> bool {
    !role.contains('/') && is_work_path(role)
}
use cgs::{Refusal, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const KIND_PRINT: &str = "print.document";

/// Third-party rights entry declared on the brief.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefThirdParty {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub what: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub source: String,
}

/// Rights carried into `CreationInfo.rights`, stated explicitly by whoever orders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefRights {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub holder: String,
    /// An SPDX licence expression.
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    /// ISO 3166-1 alpha-2 codes, or `001` for the world.
    #[schemars(length(min = 1))]
    pub territories: Vec<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub audience: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<BriefThirdParty>,
}

impl BriefRights {
    fn collect_faults(&self, faults: &mut Vec<String>) {
        if self.holder.trim().is_empty() {
            faults.push("rights.holder: must not be blank (state the rights holder)".to_owned());
        }
        if self.license.trim().is_empty() {
            faults.push("rights.license: must not be blank (state an SPDX licence)".to_owned());
        }
        if self.audience.trim().is_empty() {
            faults.push("rights.audience: must not be blank (state intended audience)".to_owned());
        }
        if self.territories.is_empty() || self.territories.iter().any(|t| t.trim().is_empty()) {
            faults.push(
                "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
            );
        }
        for (i, tp) in self.third_party.iter().enumerate() {
            if tp.what.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].what: must not be blank"));
            }
            if tp.license.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].license: must not be blank"));
            }
            if tp.source.trim().is_empty() {
                faults.push(format!("rights.thirdParty[{i}].source: must not be blank"));
            }
        }
    }

    pub fn to_cgs_rights(&self) -> Rights {
        Rights {
            holder: self.holder.clone(),
            license: self.license.clone(),
            territories: self.territories.clone(),
            audience: self.audience.clone(),
            third_party: self
                .third_party
                .iter()
                .map(|tp| ThirdParty {
                    what: tp.what.clone(),
                    license: tp.license.clone(),
                    source: tp.source.clone(),
                })
                .collect(),
        }
    }
}

/// Landmark role matching `KINDS.md` marks for `cgsp` (`page`, `figure`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MarkRole {
    Page,
    Figure,
}

/// High-level print document format archetype.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DocumentKind {
    Book,
    #[default]
    Report,
    Article,
    Letter,
    Manual,
    Brief,
}

/// Float / figure width constraint matching `cdsp.float-width`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FloatWidth {
    Column,
    SpanAll,
    OuterMargin,
    FullBleed,
    Spread,
}

impl FloatWidth {
    pub fn as_str(self) -> &'static str {
        match self {
            FloatWidth::Column => "column",
            FloatWidth::SpanAll => "span-all",
            FloatWidth::OuterMargin => "outer-margin",
            FloatWidth::FullBleed => "full-bleed",
            FloatWidth::Spread => "spread",
        }
    }
}

pub const VALID_GRAPHIC_KINDS: [&str; 5] = [
    "graphic.chart",
    "graphic.diagram",
    "graphic.icon",
    "graphic.card",
    "graphic.markup",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefShare {
    #[schemars(regex(pattern = r"^(0|[1-9][0-9]*)(\.[0-9]+)?$"))]
    pub amount: String,
    #[schemars(length(min = 3, max = 3))]
    pub currency: String,
}

impl BriefShare {
    pub fn to_cgs_money(&self) -> Result<cgs::noun::Money> {
        let amt = cgs::noun::Amount::parse(&self.amount)
            .map_err(|r| Refusal::invalid(format!("share.amount: {}", r.reason)))?;
        if self.currency != "USD" {
            return Err(Refusal::invalid("share.currency: must be USD"));
        }
        Ok(cgs::noun::Money {
            amount: amt,
            currency: self.currency.clone(),
        })
    }
}

/// Contracted `text.passage` part specification for a section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextPartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
}

/// Contracted `graphic.*` part specification for a figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GraphicPartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub kind: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_part: Option<String>,
}

/// Contracted `image.picture` part specification for a figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImagePartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default)]
    pub optional: bool,
}

/// Contracted finished `report.document` part specification (`KINDS.md`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReportPartSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub role: String,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<BriefShare>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
}

/// One figure attached inside a section (from an input blob, a contracted `graphic.*`, or a contracted `image.picture`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FigureSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<FloatWidth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphic_part: Option<GraphicPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_part: Option<ImagePartSpec>,
}

/// One table placed inside a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// One callout / highlight box inside a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CalloutSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// One footnote / sidenote / endnote inside a section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub text: String,
}

/// One section or division of the print document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionSpec {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub id: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_part: Option<TextPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<FigureSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<TableSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callouts: Vec<CalloutSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NoteSpec>,
}

/// Typed brief for `print.document`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrintBrief {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub summary: String,
    #[serde(default)]
    pub document_kind: DocumentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipient: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_report: Option<ReportPartSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_report_input: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    pub rights: BriefRights,
}

impl PrintBrief {
    /// Deserializes and validates the entire brief, collecting all faults at once.
    pub fn from_map(map: &Map<String, Value>, rough: bool) -> Result<Self> {
        let value = Value::Object(map.clone());
        let brief: PrintBrief =
            serde_json::from_value(value).map_err(|e| Refusal::invalid(format!("brief: {e}")))?;

        let mut faults = Vec::new();
        if brief.title.trim().is_empty() {
            faults.push("title: must not be blank (state the document title)".to_owned());
        }
        if brief.summary.trim().is_empty() {
            faults.push("summary: must not be blank (state what the document covers)".to_owned());
        }
        brief.rights.collect_faults(&mut faults);

        if let Some(alt) = &brief.alt {
            for (lang, text) in alt {
                if !cgs::noun::is_language(lang) {
                    faults.push(format!("alt.{lang}: must be a valid BCP 47 language tag"));
                }
                if text.trim().is_empty() {
                    faults.push(format!("alt.{lang}: text alternative must not be blank"));
                }
            }
        }
        for (pi, p) in brief.people.iter().enumerate() {
            if p.trim().is_empty() {
                faults.push(format!("people[{pi}]: consent reference must not be blank"));
            }
        }

        if brief.source_report.is_some() && brief.source_report_input.is_some() {
            faults
                .push("sourceReport / sourceReportInput: set at most one report source".to_owned());
        }
        if let Some(rp) = &brief.source_report {
            if !is_plain_role(&rp.role) {
                faults.push(format!(
                    "sourceReport.role: {:?} must be lowercase letters, digits, and hyphens without slashes",
                    rp.role
                ));
            }
            if rp.brief.is_empty() {
                faults.push(
                    "sourceReport.brief: provide the brief object for report.document".to_owned(),
                );
            }
            if let Some(share) = &rp.share
                && let Err(e) = share.to_cgs_money()
            {
                faults.push(format!("sourceReport.share: {}", e.reason));
            }
        }
        if let Some(ri) = &brief.source_report_input
            && !is_plain_role(ri)
        {
            faults.push(format!(
                "sourceReportInput: {ri:?} must be lowercase letters, digits, and hyphens"
            ));
        }

        let has_report = brief.source_report.is_some() || brief.source_report_input.is_some();
        if !rough && !has_report && brief.sections.is_empty() {
            faults.push(
                "sections: provide at least one section (or set sourceReport / sourceReportInput, or use rough: true)"
                    .to_owned(),
            );
        }

        let mut seen_sections = BTreeSet::new();
        let mut seen_figures = BTreeSet::new();
        let mut seen_part_roles = BTreeSet::new();
        if let Some(rp) = &brief.source_report
            && !rp.role.trim().is_empty()
        {
            seen_part_roles.insert(rp.role.clone());
        }

        for (si, sec) in brief.sections.iter().enumerate() {
            if sec.id.trim().is_empty() {
                faults.push(format!("sections[{si}].id: must not be blank"));
            } else if !seen_sections.insert(sec.id.clone()) {
                faults.push(format!(
                    "sections[{si}].id: duplicate section id {:?}",
                    sec.id
                ));
            }
            if sec.title.trim().is_empty() {
                faults.push(format!("sections[{si}].title: must not be blank"));
            }
            if let Some(lvl) = sec.level
                && !(1..=6).contains(&lvl)
            {
                faults.push(format!(
                    "sections[{si}].level: must be between 1 and 6, got {lvl}"
                ));
            }
            if let Some(pt) = &sec.page_type
                && !matches!(
                    pt.as_str(),
                    "cover"
                        | "title"
                        | "front-matter"
                        | "opener"
                        | "body"
                        | "first-page"
                        | "appendix"
                )
            {
                faults.push(format!(
                    "sections[{si}].pageType: unsupported pageType {pt:?} (use cover, title, front-matter, opener, body, first-page, or appendix)"
                ));
            }
            if let Some(tp) = &sec.text_part {
                if !is_plain_role(&tp.role) {
                    faults.push(format!(
                        "sections[{si}].textPart.role: {:?} must be lowercase letters, digits, and hyphens without slashes",
                        tp.role
                    ));
                } else if !seen_part_roles.insert(tp.role.clone()) {
                    faults.push(format!(
                        "sections[{si}].textPart.role: duplicate part role {:?}",
                        tp.role
                    ));
                }
                if tp.brief.is_empty() {
                    faults.push(format!(
                        "sections[{si}].textPart.brief: provide the brief object for text.passage"
                    ));
                }
                if let Some(share) = &tp.share
                    && let Err(e) = share.to_cgs_money()
                {
                    faults.push(format!("sections[{si}].textPart.share: {}", e.reason));
                }
            }
            if let Some(ir) = &sec.input_role
                && !is_plain_role(ir)
            {
                faults.push(format!(
                    "sections[{si}].inputRole: {ir:?} must be lowercase letters, digits, and hyphens"
                ));
            }
            // Allow empty sections when tied to an outline slot (`role`), which may be
            // `presence = "optional" | "zero-or-more"` (verified once entries are resolved).
            if !rough
                && sec.role.is_none()
                && sec.paragraphs.is_empty()
                && sec.text_part.is_none()
                && sec.input_role.is_none()
                && sec.tables.is_empty()
                && sec.figures.is_empty()
                && sec.callouts.is_empty()
            {
                faults.push(format!(
                    "sections[{si}] ({}): provide paragraphs, textPart, inputRole, tables, callouts, or figures (or use rough: true)",
                    sec.id
                ));
            }
            for (pi, p) in sec.paragraphs.iter().enumerate() {
                if p.trim().is_empty() {
                    faults.push(format!(
                        "sections[{si}].paragraphs[{pi}]: paragraph must not be blank"
                    ));
                }
            }
            for (fi, fig) in sec.figures.iter().enumerate() {
                if fig.id.trim().is_empty() {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}].id: must not be blank"
                    ));
                } else if !seen_figures.insert(fig.id.clone()) {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}].id: duplicate figure id {:?}",
                        fig.id
                    ));
                }
                if fig.caption.trim().is_empty() {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}].caption: must not be blank"
                    ));
                }
                let src_count = usize::from(fig.input_role.is_some())
                    + usize::from(fig.graphic_part.is_some())
                    + usize::from(fig.image_part.is_some());
                if src_count > 1 {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}]: set at most one of inputRole, graphicPart, or imagePart"
                    ));
                }
                if !rough && src_count == 0 {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}]: set inputRole, graphicPart, or imagePart (or use rough: true)"
                    ));
                }
                if let Some(ir) = &fig.input_role
                    && !is_plain_role(ir)
                {
                    faults.push(format!(
                        "sections[{si}].figures[{fi}].inputRole: {ir:?} must be lowercase letters, digits, and hyphens"
                    ));
                }
                if let Some(gp) = &fig.graphic_part {
                    if !is_plain_role(&gp.role) {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.role: {:?} must be lowercase letters, digits, and hyphens without slashes",
                            gp.role
                        ));
                    } else if !seen_part_roles.insert(gp.role.clone()) {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.role: duplicate part role {:?}",
                            gp.role
                        ));
                    }
                    if !VALID_GRAPHIC_KINDS.contains(&gp.kind.as_str()) {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.kind: expected one of {}, got {:?}",
                            VALID_GRAPHIC_KINDS.join(", "),
                            gp.kind
                        ));
                    }
                    if gp.brief.is_empty() {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.brief: provide the brief object for {}",
                            gp.kind
                        ));
                    }
                    if let Some(ip) = &gp.input_part
                        && !is_plain_role(ip)
                    {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.inputPart: {ip:?} must be lowercase letters, digits, and hyphens"
                        ));
                    }
                    if gp.kind == "graphic.markup" && gp.input_part.is_none() {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart: \"graphic.markup\" requires inputPart naming a sibling graphic.* part"
                        ));
                    }
                    if let Some(share) = &gp.share
                        && let Err(e) = share.to_cgs_money()
                    {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].graphicPart.share: {}",
                            e.reason
                        ));
                    }
                }
                if let Some(ip) = &fig.image_part {
                    if !is_plain_role(&ip.role) {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].imagePart.role: {:?} must be lowercase letters, digits, and hyphens without slashes",
                            ip.role
                        ));
                    } else if !seen_part_roles.insert(ip.role.clone()) {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].imagePart.role: duplicate part role {:?}",
                            ip.role
                        ));
                    }
                    if ip.brief.is_empty() {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].imagePart.brief: provide the brief object for image.picture"
                        ));
                    }
                    if let Some(share) = &ip.share
                        && let Err(e) = share.to_cgs_money()
                    {
                        faults.push(format!(
                            "sections[{si}].figures[{fi}].imagePart.share: {}",
                            e.reason
                        ));
                    }
                }
            }
            for (ti, tbl) in sec.tables.iter().enumerate() {
                if tbl.id.trim().is_empty() {
                    faults.push(format!("sections[{si}].tables[{ti}].id: must not be blank"));
                }
                if tbl.headers.is_empty() {
                    faults.push(format!(
                        "sections[{si}].tables[{ti}].headers: provide at least one column header"
                    ));
                }
                for (ri, row) in tbl.rows.iter().enumerate() {
                    if row.len() != tbl.headers.len() {
                        faults.push(format!(
                            "sections[{si}].tables[{ti}].rows[{ri}]: expected {} cells matching headers, got {}",
                            tbl.headers.len(),
                            row.len()
                        ));
                    }
                }
            }
            for (ci, cal) in sec.callouts.iter().enumerate() {
                if cal.body.trim().is_empty() {
                    faults.push(format!(
                        "sections[{si}].callouts[{ci}].body: must not be blank"
                    ));
                }
            }
            for (ni, note) in sec.notes.iter().enumerate() {
                if note.id.trim().is_empty() || note.text.trim().is_empty() {
                    faults.push(format!(
                        "sections[{si}].notes[{ni}]: id and text must not be blank"
                    ));
                }
            }
        }

        if !faults.is_empty() {
            return Err(Refusal::invalid(faults.join("; ")));
        }
        Ok(brief)
    }
}

pub fn schema_for(kind: &str) -> Result<Value> {
    if kind != KIND_PRINT {
        return Err(Refusal::invalid(format!("cgsp makes no kind {kind:?}")));
    }
    let root = schemars::schema_for!(PrintBrief);
    serde_json::to_value(root).map_err(|e| Refusal::unavailable(format!("schema serialize: {e}")))
}

pub fn schema_files() -> Vec<(&'static str, String)> {
    let val = schema_for(KIND_PRINT).expect("valid print brief schema");
    let mut text = serde_json::to_string_pretty(&val).expect("pretty print brief schema");
    text.push('\n');
    vec![("print.document.brief.json", text)]
}
