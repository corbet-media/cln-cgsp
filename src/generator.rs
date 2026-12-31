//! The `cgsp` implementation of `cgs::kit::Generator`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::descriptions::Uses;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Styles,
};
use cgs::tools::ToolCatalog;
use cgs::{CONTRACT, Refusal, Result};
use serde_json::{Map, json};

use crate::brief::{self, KIND_PRINT, MarkRole, PrintBrief};
use crate::checks;
use crate::plan::{self, ToolMark, ToolResult};
use crate::style::ResolvedPrintStyle;

pub const USES_TOML: &str = include_str!("../uses.toml");
pub const MISTAKES_MD: &str = include_str!("../skill/mistakes.md");
pub const TOOLS_DEFAULT_TOML: &str = include_str!("../tools/default.toml");
pub const TYPST_TOOL_TOML: &str = include_str!("../tools/typst/tool.toml");

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Result<Self> {
        use std::os::unix::fs::DirBuilderExt as _;

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("cgsp-{label}-{}-{id}", std::process::id()));
            let mut builder = std::fs::DirBuilder::new();
            builder.mode(0o700);
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(Refusal::unavailable(format!("{}: {e}", path.display())));
                }
            }
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Paged print documents (`print.document`) planned by code and rendered to PDF through the
/// root's `ToolsPort`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Print;

impl Print {
    pub fn new() -> Self {
        Self
    }
}

impl Generator for Print {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: CONTRACT,
            letter: "p".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND_PRINT.to_owned(),
                brief: brief::schema_for(KIND_PRINT).expect("valid print brief schema"),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: vec![
                    "text.passage".to_owned(),
                    "image.picture".to_owned(),
                    "graphic.chart".to_owned(),
                    "graphic.diagram".to_owned(),
                    "graphic.icon".to_owned(),
                    "graphic.card".to_owned(),
                    "graphic.markup".to_owned(),
                    "report.document".to_owned(),
                ],
                marks: vec![
                    MarkDecl::new("page", MarkKind::Page),
                    MarkDecl::new("figure", MarkKind::Place).with_sometimes(),
                ],
                rough: true,
            }],
            checks: checks::declared(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn tools(&self) -> Result<Option<ToolCatalog>> {
        ToolCatalog::from_texts(TOOLS_DEFAULT_TOML, &[("typst", TYPST_TOOL_TOML)]).map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all()
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        if make.order.kind != KIND_PRINT {
            return Err(Refusal::invalid(format!(
                "cgsp makes no kind {:?}",
                make.order.kind
            )));
        }

        let tool = make.tool.ok_or_else(|| {
            Refusal::unavailable("print.document generation requires a configured tool in tools/")
        })?;
        let mut style = ResolvedPrintStyle::resolve_for_order(
            make.entries,
            make.person_words,
            make.order.language.as_deref(),
            make.design.usual(),
        );
        style.colours.refuse_contradictions()?;
        for key in tool.spec().uses.less_far.keys() {
            if let Some((cat, field)) = key.split_once('.') {
                if let Some(fields) = style.used_fields.get_mut(cat) {
                    fields.retain(|f| f != field);
                    if fields.is_empty() {
                        style.used_fields.remove(cat);
                    }
                }
                style
                    .not_followed
                    .retain(|nf| !(nf.category == cat && nf.field == field));
            }
        }

        let brief = PrintBrief::from_map(&make.order.brief, make.order.rough)?;
        let rights = brief.rights.to_cgs_rights();
        style.fit_furniture(&brief);

        let work = TempDir::new("work")?;
        let compiled = plan::compile(make, &style, work.path())?;
        let built = tool.build(&compiled.print_plan, work.path())?;
        let result: ToolResult = built.parse_result()?;
        let pdf_bytes = built.read_file(&result.pdf_path)?;

        let mut marks = compiled.marks;
        for tm in &result.marks {
            let converted = tool_mark_to_cgs(tm);
            if let Some(existing) = marks
                .iter_mut()
                .find(|m| m.id == converted.id && m.kind == converted.kind)
            {
                *existing = converted;
            } else {
                marks.push(converted);
            }
        }

        let lang = make
            .order
            .language
            .clone()
            .or_else(|| style.tone.language_tag.clone())
            .unwrap_or_else(|| "und".to_owned());
        let alt = match compiled.brief_alt {
            Some(map) if !map.is_empty() => map,
            _ => BTreeMap::from([(
                lang.clone(),
                format!(
                    "{}: {} ({} pages)",
                    compiled.print_plan.title,
                    compiled.print_plan.summary,
                    compiled.print_plan.pages.len()
                ),
            )]),
        };

        let mut settings = Map::new();
        settings.insert("tool".to_owned(), json!(tool.facts()));
        settings.insert("rough".to_owned(), json!(make.order.rough));
        settings.insert("description".to_owned(), json!(style.description_name));
        settings.insert("parts".to_owned(), json!(compiled.print_plan.parts));
        settings.insert("plan".to_owned(), json!(compiled.print_plan));

        Ok(Made {
            outputs: vec![MadeOutput {
                role: "pdf".to_owned(),
                bytes: pdf_bytes,
                media_type: result.pdf_media_type,
                pixels: None,
                duration_ms: None,
            }],
            alt,
            captions: Vec::new(),
            language: make
                .order
                .language
                .clone()
                .or_else(|| style.tone.language_tag.clone()),
            rights,
            people: compiled.people,
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            adjustments: style.adjustments(&compiled.print_plan.pages),
            used_fields: style.used_fields,
            not_followed: style.not_followed,
            // Root records open and unrun `cdsq` checks via `openChecks`/`unprovenChecks`.
            check_results: Vec::new(),
            marks,
        })
    }
}

fn tool_mark_to_cgs(m: &ToolMark) -> Mark {
    match m.role {
        MarkRole::Page => {
            let id = if m.id == "page" || m.id.starts_with("page:") {
                m.id.clone()
            } else {
                format!("page:{}", m.id)
            };
            Mark {
                id,
                kind: MarkKind::Page,
                position: MarkPosition::Number(i64::from(m.page.max(1))),
                length: m.length,
                words: m.words.clone(),
            }
        }
        MarkRole::Figure => {
            let id = if m.id == "figure" || m.id.starts_with("figure:") {
                m.id.clone()
            } else {
                format!("figure:{}", m.id)
            };
            let pos = if let (Some(x), Some(y), Some(w), Some(h)) =
                (m.x_mm, m.y_mm, m.width_mm, m.height_mm)
            {
                MarkPosition::Coords(vec![
                    i64::from(m.page.max(1)),
                    (x * 1000.0).round() as i64,
                    (y * 1000.0).round() as i64,
                    (w * 1000.0).round() as i64,
                    (h * 1000.0).round() as i64,
                ])
            } else {
                MarkPosition::Text(format!("p{}", m.page.max(1)))
            };
            Mark {
                id,
                kind: MarkKind::Place,
                position: pos,
                length: m.length,
                words: m.words.clone(),
            }
        }
    }
}
