use std::collections::BTreeMap;

use cgs::descriptions::{EntryView, Uses};
use cgs::door::{Bundle, EntryState, LoadedEntry, ResolvedField, ResolvedPart, ShowWords};
use cgs::noun::{Order, PersonNote, PersonNoteKind};
use cgs::store::OrderState;
use cgsp::brief::KIND_PRINT;
use cgsp::generator::Print;
use cgsp::style::ResolvedPrintStyle;
use serde_json::{Value, json};

use crate::common::{World, base_brief, capture_tools, make_order};

fn rf(id: &str, value: Value) -> ResolvedField {
    ResolvedField {
        id: id.to_owned(),
        value: Some(value),
        unit: None,
        category: None,
        level: "entry".to_owned(),
        about: String::new(),
        value_about: None,
        example: None,
    }
}

fn full_loaded_entry(
    category: &str,
    piece: &str,
    resolved: &str,
    fields: Vec<ResolvedField>,
) -> LoadedEntry {
    LoadedEntry {
        piece: piece.to_owned(),
        commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        digest: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
            .to_owned(),
        asked: resolved.to_owned(),
        resolved: resolved.to_owned(),
        about: format!("Test {category} entry"),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields,
        parts: Vec::new(),
        words: vec![ShowWords {
            level: "entry".to_owned(),
            path: "words.md".to_owned(),
            text: format!("words for {category}"),
        }],
        examples: Vec::new(),
        references: BTreeMap::new(),
        files: Vec::new(),
    }
}

fn full_bundle(
    overrides: &BTreeMap<(&str, &str), Value>,
    extra_entries: Vec<(&str, LoadedEntry)>,
) -> (Bundle, Value) {
    let ov = |cat: &str, fid: &str, default: Value| -> Value {
        overrides.get(&(cat, fid)).cloned().unwrap_or(default)
    };

    let omit_explicit_dims = (overrides.contains_key(&("page", "orientation"))
        || overrides.contains_key(&("page", "format")))
        && !overrides.contains_key(&("page", "width"))
        && !overrides.contains_key(&("page", "height"));

    let mut page_fields = vec![
        rf(
            "character",
            ov("page", "character", json!(["austere", "structured"])),
        ),
        rf(
            "signature",
            ov("page", "signature", json!("Asymmetric hairline spread")),
        ),
        rf("never", ov("page", "never", json!(["cramped edges"]))),
        rf("look", ov("page", "look", json!("house-look"))),
        rf("format", ov("page", "format", json!("a4"))),
    ];
    if !omit_explicit_dims {
        page_fields.push(rf("width", ov("page", "width", json!(210.0))));
        page_fields.push(rf("height", ov("page", "height", json!(297.0))));
    }
    page_fields.extend([
        rf("orientation", ov("page", "orientation", json!("portrait"))),
        rf("sides", ov("page", "sides", json!("single"))),
        rf("margin-top", ov("page", "margin-top", json!(22.0))),
        rf("margin-bottom", ov("page", "margin-bottom", json!(24.0))),
        rf("margin-inner", ov("page", "margin-inner", json!(20.0))),
        rf("margin-outer", ov("page", "margin-outer", json!(20.0))),
        rf("grid-kind", ov("page", "grid-kind", json!("manuscript"))),
        rf("columns", ov("page", "columns", json!(1))),
        rf("column-gap", ov("page", "column-gap", json!(6.0))),
        rf("column-rule", ov("page", "column-rule", json!("none"))),
        rf("measure", ov("page", "measure", json!([48, 72]))),
        rf("margin-column", ov("page", "margin-column", json!("none"))),
        rf(
            "margin-column-width",
            ov("page", "margin-column-width", json!(24.0)),
        ),
        rf(
            "margin-column-gap",
            ov("page", "margin-column-gap", json!(5.0)),
        ),
        rf(
            "baseline-grid",
            ov("page", "baseline-grid", json!("locked")),
        ),
        rf(
            "page-types",
            ov("page", "page-types", json!(["opener", "body"])),
        ),
        rf(
            "section-start",
            ov("page", "section-start", json!("new-page")),
        ),
        rf("opener-sinkage", ov("page", "opener-sinkage", json!(16.0))),
        rf(
            "heading-placement",
            ov("page", "heading-placement", json!("inline-block")),
        ),
        rf("float-width", ov("page", "float-width", json!("span-all"))),
        rf(
            "notes-placement",
            ov("page", "notes-placement", json!("footnote")),
        ),
        rf("header-place", ov("page", "header-place", json!("outer"))),
        rf(
            "header-content",
            ov("page", "header-content", json!(["document-title"])),
        ),
        rf("header-rule", ov("page", "header-rule", json!("hairline"))),
        rf("footer-place", ov("page", "footer-place", json!("outer"))),
        rf(
            "footer-content",
            ov("page", "footer-content", json!(["page-number"])),
        ),
        rf("footer-rule", ov("page", "footer-rule", json!("none"))),
        rf(
            "page-numbering",
            ov("page", "page-numbering", json!("arabic")),
        ),
        rf(
            "text-alignment",
            ov("page", "text-alignment", json!("left")),
        ),
        rf(
            "paragraph-signal",
            ov("page", "paragraph-signal", json!("both")),
        ),
        rf("indent-size", ov("page", "indent-size", json!(1.5))),
        rf("paragraph-gap", ov("page", "paragraph-gap", json!(0.65))),
        rf("hyphenation", ov("page", "hyphenation", json!("none"))),
        rf("bottom-edge", ov("page", "bottom-edge", json!("ragged"))),
        rf("binding-offset", ov("page", "binding-offset", json!(0.0))),
        rf("bleed", ov("page", "bleed", json!(0.0))),
        rf("fold-marks", ov("page", "fold-marks", json!("none"))),
    ]);

    let brand_fields = vec![
        rf(
            "character",
            ov("brand", "character", json!(["precise", "factual"])),
        ),
        rf(
            "signature",
            ov("brand", "signature", json!("Swiss hairline grid")),
        ),
        rf("never", ov("brand", "never", json!(["neon gradients"]))),
        rf("accent", ov("brand", "accent", json!("#1D4ED8"))),
        rf("ground", ov("brand", "ground", json!("#FFFFFF"))),
        rf("ink", ov("brand", "ink", json!("#0F172A"))),
        rf(
            "palette",
            ov("brand", "palette", json!(["#1D4ED8", "#0F766E"])),
        ),
        rf("polarity", ov("brand", "polarity", json!("light"))),
        rf(
            "display-face",
            ov("brand", "display-face", json!(["Helvetica", "sans-serif"])),
        ),
        rf(
            "body-face",
            ov("brand", "body-face", json!(["Helvetica", "sans-serif"])),
        ),
        rf(
            "mono-face",
            ov("brand", "mono-face", json!(["Courier", "monospace"])),
        ),
        rf(
            "display-name",
            ov("brand", "display-name", json!("House Press")),
        ),
        rf(
            "slogan",
            ov("brand", "slogan", json!("Measured Print Systems")),
        ),
        rf("short-name", ov("brand", "short-name", json!("HOUSE"))),
        rf("clear-space", ov("brand", "clear-space", json!(2.0))),
        rf("min-size-mm", ov("brand", "min-size-mm", json!(12.0))),
    ];

    let look_fields = vec![
        rf("brand", ov("look", "brand", json!("house-brand"))),
        rf(
            "character",
            ov("look", "character", json!(["crisp", "editorial"])),
        ),
        rf(
            "signature",
            ov("look", "signature", json!("High-contrast ink on white")),
        ),
        rf("never", ov("look", "never", json!(["muddy greys"]))),
        rf("polarity", ov("look", "polarity", json!("light"))),
        rf("ground", ov("look", "ground", json!("#FFFFFF"))),
        rf("surface", ov("look", "surface", json!("#F8FAFC"))),
        rf("surface-alt", ov("look", "surface-alt", json!("#F1F5F9"))),
        rf("ink", ov("look", "ink", json!("#0F172A"))),
        rf("ink-muted", ov("look", "ink-muted", json!("#475569"))),
        rf("accent", ov("look", "accent", json!("#1D4ED8"))),
        rf("accent-ink", ov("look", "accent-ink", json!("#FFFFFF"))),
        rf("border", ov("look", "border", json!("#CBD5E1"))),
        rf(
            "palette",
            ov("look", "palette", json!(["#1D4ED8", "#D97706"])),
        ),
        rf("info", ov("look", "info", json!("#0369A1"))),
        rf("success", ov("look", "success", json!("#15803D"))),
        rf("warning", ov("look", "warning", json!("#B45309"))),
        rf("danger", ov("look", "danger", json!("#B91C1C"))),
        rf("contrast-min", ov("look", "contrast-min", json!(4.5))),
        rf(
            "display-face",
            ov("look", "display-face", json!(["Helvetica", "sans-serif"])),
        ),
        rf(
            "body-face",
            ov("look", "body-face", json!(["Helvetica", "sans-serif"])),
        ),
        rf(
            "mono-face",
            ov("look", "mono-face", json!(["Courier", "monospace"])),
        ),
        rf("type-base", ov("look", "type-base", json!(14.0))),
        rf("type-ratio", ov("look", "type-ratio", json!(1.25))),
        rf(
            "type-steps",
            ov("look", "type-steps", json!([14.0, 18.0, 24.0])),
        ),
        rf("weight-display", ov("look", "weight-display", json!(700.0))),
        rf("weight-body", ov("look", "weight-body", json!(400.0))),
        rf("line-height", ov("look", "line-height", json!(1.4))),
        rf(
            "line-height-display",
            ov("look", "line-height-display", json!(1.2)),
        ),
        rf(
            "tracking-display",
            ov("look", "tracking-display", json!(-0.01)),
        ),
        rf("radius", ov("look", "radius", json!(2.0))),
        rf("border-width", ov("look", "border-width", json!(0.75))),
        rf("border-style", ov("look", "border-style", json!("solid"))),
        rf("space-base", ov("look", "space-base", json!(8.0))),
        rf(
            "space-steps",
            ov("look", "space-steps", json!([0.5, 1.0, 2.0])),
        ),
    ];

    let mut outline_entry = full_loaded_entry(
        "outline",
        "cdso",
        "house-outline",
        vec![
            rf(
                "character",
                ov("outline", "character", json!(["brisk", "methodical"])),
            ),
            rf(
                "signature",
                ov("outline", "signature", json!("Answer-first spine")),
            ),
            rf("never", ov("outline", "never", json!(["buried lead"]))),
            rf("aim", ov("outline", "aim", json!("inform"))),
            rf(
                "progression",
                ov("outline", "progression", json!("answer-first")),
            ),
            rf("flow", ov("outline", "flow", json!("linear"))),
            rf("unit", ov("outline", "unit", json!("pages"))),
            rf("size", ov("outline", "size", json!([2, 8]))),
        ],
    );
    outline_entry.parts = vec![ResolvedPart {
        id: "details".to_owned(),
        about: String::new(),
        level: "entry".to_owned(),
        fields: vec![
            rf("role", ov("outline", "role", json!("proof"))),
            rf("mode", ov("outline", "mode", json!("text"))),
            rf("part-size", ov("outline", "part-size", json!([1, 3]))),
            rf("share", ov("outline", "share", json!([30, 50]))),
            rf("level", ov("outline", "level", json!(1))),
            rf("transition", ov("outline", "transition", json!("direct"))),
            rf("presence", ov("outline", "presence", json!("required"))),
        ],
    }];

    let graphic_fields = vec![
        rf("look", ov("graphic", "look", json!("house-look"))),
        rf(
            "character",
            ov("graphic", "character", json!(["restrained", "clear"])),
        ),
        rf(
            "signature",
            ov("graphic", "signature", json!("Direct data ink")),
        ),
        rf("never", ov("graphic", "never", json!(["3d bars"]))),
        rf(
            "colour-strategy",
            ov("graphic", "colour-strategy", json!("accent-highlight")),
        ),
        rf("polarity", ov("graphic", "polarity", json!("light"))),
        rf(
            "mark-contrast-min",
            ov("graphic", "mark-contrast-min", json!(3.0)),
        ),
        rf("stroke-width", ov("graphic", "stroke-width", json!(1.0))),
        rf("dash-style", ov("graphic", "dash-style", json!("solid"))),
        rf("element-gap", ov("graphic", "element-gap", json!(12.0))),
        rf(
            "number-format",
            ov("graphic", "number-format", json!("grouped")),
        ),
    ];

    let image_fields = vec![
        rf("look", ov("image", "look", json!("house-look"))),
        rf(
            "character",
            ov("image", "character", json!(["documentary", "crisp"])),
        ),
        rf(
            "signature",
            ov("image", "signature", json!("Natural daylight plate")),
        ),
        rf("never", ov("image", "never", json!(["hdr glow"]))),
        rf("aspect", ov("image", "aspect", json!("3:2"))),
        rf("contrast", ov("image", "contrast", json!("medium"))),
        rf("light-key", ov("image", "light-key", json!("mid-key"))),
        rf(
            "negative-space",
            ov("image", "negative-space", json!("balanced")),
        ),
        rf("text-in-image", ov("image", "text-in-image", json!("none"))),
    ];

    let tone_fields = vec![
        rf(
            "character",
            ov("tone", "character", json!(["plain", "exact"])),
        ),
        rf(
            "signature",
            ov("tone", "signature", json!("Short active clauses")),
        ),
        rf("never", ov("tone", "never", json!(["marketing hype"]))),
        rf("formality", ov("tone", "formality", json!("neutral"))),
        rf("warmth", ov("tone", "warmth", json!("neutral"))),
        rf(
            "enthusiasm",
            ov("tone", "enthusiasm", json!("matter-of-fact")),
        ),
        rf("respect", ov("tone", "respect", json!("candid"))),
        rf("directness", ov("tone", "directness", json!("direct"))),
        rf("certainty", ov("tone", "certainty", json!("balanced"))),
        rf("speaker", ov("tone", "speaker", json!("impersonal"))),
        rf("reader", ov("tone", "reader", json!("third-person"))),
        rf("address-form", ov("tone", "address-form", json!("formal"))),
        rf("language-tag", ov("tone", "language-tag", json!("en"))),
        rf("written-for", ov("tone", "written-for", json!("prose"))),
        rf(
            "sentence-structure",
            ov("tone", "sentence-structure", json!("paratactic")),
        ),
        rf(
            "sentence-rhythm",
            ov("tone", "sentence-rhythm", json!("steady")),
        ),
        rf("sentence-length", ov("tone", "sentence-length", json!(16))),
        rf("paragraph-length", ov("tone", "paragraph-length", json!(4))),
        rf(
            "grammatical-voice",
            ov("tone", "grammatical-voice", json!("active")),
        ),
        rf("tense", ov("tone", "tense", json!("present"))),
        rf("vocabulary", ov("tone", "vocabulary", json!("technical"))),
        rf(
            "concreteness",
            ov("tone", "concreteness", json!("concrete")),
        ),
        rf(
            "figurative-language",
            ov("tone", "figurative-language", json!("literal")),
        ),
        rf("contractions", ov("tone", "contractions", json!("never"))),
        rf(
            "prefer-words",
            ov("tone", "prefer-words", json!(["utilize -> use"])),
        ),
        rf(
            "aside-marks",
            ov("tone", "aside-marks", json!(["parentheses"])),
        ),
        rf(
            "heading-case",
            ov("tone", "heading-case", json!("sentence")),
        ),
        rf("list-use", ov("tone", "list-use", json!("selective"))),
        rf("emphasis", ov("tone", "emphasis", json!(["none"]))),
        rf(
            "exclamation-marks",
            ov("tone", "exclamation-marks", json!("never")),
        ),
        rf("emoji", ov("tone", "emoji", json!("never"))),
    ];

    let mut entries = BTreeMap::new();
    entries.insert(
        "page".to_owned(),
        full_loaded_entry("page", "cdsp", "house-page", page_fields),
    );
    entries.insert(
        "brand".to_owned(),
        full_loaded_entry("brand", "cdsb", "house-brand", brand_fields),
    );
    entries.insert(
        "look".to_owned(),
        full_loaded_entry("look", "cdsl", "house-look", look_fields),
    );
    entries.insert("outline".to_owned(), outline_entry);
    entries.insert(
        "graphic".to_owned(),
        full_loaded_entry("graphic", "cdsg", "house-graphic", graphic_fields),
    );
    entries.insert(
        "image".to_owned(),
        full_loaded_entry("image", "cdsi", "house-image", image_fields),
    );
    entries.insert(
        "tone".to_owned(),
        full_loaded_entry("tone", "cdst", "house-tone", tone_fields),
    );
    for (k, v) in extra_entries {
        entries.insert(k.to_owned(), v);
    }

    let mut bundle_val = json!({
        "contract": 1,
        "query": { "kind": "print.document" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [
            { "kind": "own", "source": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "kind": "own", "source": "cdsp", "commit": "3333333333333333333333333333333333333333" },
            { "kind": "own", "source": "cdso", "commit": "4444444444444444444444444444444444444444" },
            { "kind": "own", "source": "cdsi", "commit": "5555555555555555555555555555555555555555" },
            { "kind": "own", "source": "cdsg", "commit": "6666666666666666666666666666666666666666" },
            { "kind": "own", "source": "cdst", "commit": "7777777777777777777777777777777777777777" },
            { "kind": "own", "source": "cdsl", "commit": "8888888888888888888888888888888888888888" }
        ],
        "pieces": [
            { "piece": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "piece": "cdsp", "commit": "3333333333333333333333333333333333333333" },
            { "piece": "cdso", "commit": "4444444444444444444444444444444444444444" },
            { "piece": "cdsi", "commit": "5555555555555555555555555555555555555555" },
            { "piece": "cdsg", "commit": "6666666666666666666666666666666666666666" },
            { "piece": "cdst", "commit": "7777777777777777777777777777777777777777" },
            { "piece": "cdsl", "commit": "8888888888888888888888888888888888888888" }
        ],
        "rules": {},
        "provenance": {},
        "entries": entries
    });
    cgs_testfonts::add_to(&mut bundle_val);
    let bundle = Bundle::from_json(&serde_json::to_vec(&bundle_val).unwrap()).unwrap();
    (bundle, bundle_val)
}

fn to_entry_views(bundle: &Bundle) -> BTreeMap<String, EntryView> {
    bundle
        .entries()
        .iter()
        .map(|(cat, e)| {
            (
                cat.clone(),
                EntryView {
                    category: cat.clone(),
                    piece: e.piece.clone(),
                    commit: e.commit.clone(),
                    digest: e.digest.clone(),
                    asked: e.asked.clone(),
                    resolved: e.resolved.clone(),
                    about: e.about.clone(),
                    state: e.state,
                    fallbacks: e.fallbacks.clone(),
                    fields: e.fields.clone(),
                    parts: e.parts.clone(),
                    words: e.words.clone(),
                    examples: Vec::new(),
                    references: BTreeMap::new(),
                },
            )
        })
        .collect()
}

#[test]
fn every_followed_field_in_uses_toml_changes_design_parameters() {
    let uses = Uses::from_toml(include_str!("../../uses.toml")).unwrap();
    let (base_bundle, _) = full_bundle(&BTreeMap::new(), Vec::new());
    let base_views = to_entry_views(&base_bundle);
    let base_style = ResolvedPrintStyle::resolve(&base_views, &[]);
    let base_json = base_style.design_json();
    // The look counts more than its brand, so the brand's fields are followed where it stands alone.
    let mut brand_alone = base_views.clone();
    brand_alone.retain(|cat, _| cat == "brand");
    let brand_alone = ResolvedPrintStyle::resolve(&brand_alone, &[]);

    // Every field declared in uses.toml must appear in used_fields on the full bundle.
    for (cat, fields) in &uses.category {
        let style = if cat == "brand" {
            &brand_alone
        } else {
            &base_style
        };
        let used = style
            .used_fields
            .get(cat)
            .unwrap_or_else(|| panic!("category {cat} missing from used_fields"));
        for fid in fields.keys() {
            assert!(
                used.iter().any(|u| u == fid),
                "followed field {cat}.{fid} was not recorded in used_fields"
            );
        }
    }

    // Mutate EVERY followed field in uses.toml and verify compiled PrintPlan / checks / design change!
    let alt_values: BTreeMap<(&str, &str), Value> = [
        // page (41)
        (("page", "look"), json!("alt-look")),
        (("page", "format"), json!("a5")),
        (("page", "width"), json!(165.0)),
        (("page", "height"), json!(240.0)),
        (("page", "orientation"), json!("landscape")),
        (("page", "sides"), json!("facing")),
        (("page", "margin-top"), json!(28.0)),
        (("page", "margin-bottom"), json!(30.0)),
        (("page", "margin-inner"), json!(26.0)),
        (("page", "margin-outer"), json!(32.0)),
        (("page", "grid-kind"), json!("modular")),
        (("page", "columns"), json!(2)),
        (("page", "column-gap"), json!(9.0)),
        (("page", "column-rule"), json!("hairline")),
        (("page", "measure"), json!([36, 44])),
        (("page", "margin-column"), json!("outer")),
        (("page", "margin-column-width"), json!(34.0)),
        (("page", "margin-column-gap"), json!(8.0)),
        (("page", "baseline-grid"), json!("free")),
        (
            ("page", "page-types"),
            json!(["cover", "title", "opener", "body", "blank"]),
        ),
        (("page", "section-start"), json!("verso")),
        (("page", "opener-sinkage"), json!(25.0)),
        (("page", "heading-placement"), json!("run-in")),
        (("page", "float-width"), json!("column")),
        (("page", "notes-placement"), json!("endnote")),
        (("page", "header-place"), json!("split")),
        (
            ("page", "header-content"),
            json!(["chapter-title", "reference"]),
        ),
        (("page", "header-rule"), json!("double")),
        (("page", "footer-place"), json!("centre")),
        (
            ("page", "footer-content"),
            json!(["copyright", "page-number"]),
        ),
        (("page", "footer-rule"), json!("hairline")),
        (("page", "page-numbering"), json!("page-of-total")),
        (("page", "text-alignment"), json!("justify")),
        (("page", "paragraph-signal"), json!("indent")),
        (("page", "indent-size"), json!(2.2)),
        (("page", "paragraph-gap"), json!(2.0)),
        (("page", "hyphenation"), json!("auto")),
        (("page", "bottom-edge"), json!("flush")),
        (("page", "binding-offset"), json!(6.0)),
        (("page", "bleed"), json!(3.0)),
        (("page", "fold-marks"), json!("din-5008-a")),
        // brand (11)
        (("brand", "accent"), json!("#B45309")),
        (("brand", "ground"), json!("#FFFBEB")),
        (("brand", "ink"), json!("#1C1917")),
        (("brand", "palette"), json!(["#B45309", "#047857"])),
        (("brand", "polarity"), json!("dark")),
        (("brand", "display-face"), json!(["Georgia", "serif"])),
        (("brand", "body-face"), json!(["Georgia", "serif"])),
        (("brand", "mono-face"), json!(["Fira Code", "monospace"])),
        (("brand", "display-name"), json!("Alpine Guild")),
        (("brand", "slogan"), json!("Built to Last")),
        (("brand", "short-name"), json!("GUILD")),
        (("brand", "clear-space"), json!(3.0)),
        (("brand", "min-size-mm"), json!(20.0)),
        // look (32)
        (("look", "brand"), json!("alt-brand")),
        (("look", "polarity"), json!("dark")),
        (("look", "ground"), json!("#FEFCE8")),
        (("look", "surface"), json!("#FEF9C3")),
        (("look", "surface-alt"), json!("#FDE68A")),
        (("look", "ink"), json!("#1C1917")),
        (("look", "ink-muted"), json!("#44403C")),
        (("look", "accent"), json!("#1E40AF")),
        (("look", "accent-ink"), json!("#FEF3C7")),
        (("look", "border"), json!("#6B7280")),
        (("look", "palette"), json!(["#3B82F6", "#10B981"])),
        (("look", "info"), json!("#0284C7")),
        (("look", "success"), json!("#166534")),
        (("look", "warning"), json!("#D97706")),
        (("look", "danger"), json!("#991B1B")),
        (("look", "contrast-min"), json!(5.5)),
        (("look", "display-face"), json!(["Times-Roman", "serif"])),
        (("look", "body-face"), json!(["Times-Roman", "serif"])),
        (("look", "mono-face"), json!(["Courier-Bold", "monospace"])),
        (("look", "type-base"), json!(16.0)),
        (("look", "type-ratio"), json!(1.33)),
        (("look", "type-steps"), json!([16.0, 20.0, 28.0])),
        (("look", "weight-display"), json!(800.0)),
        (("look", "weight-body"), json!(450.0)),
        (("look", "line-height"), json!(1.55)),
        (("look", "line-height-display"), json!(1.15)),
        (("look", "tracking-display"), json!(0.02)),
        (("look", "radius"), json!(6.0)),
        (("look", "border-width"), json!(1.5)),
        (("look", "border-style"), json!("dashed")),
        (("look", "space-base"), json!(10.0)),
        (("look", "space-steps"), json!([0.75, 2.0, 4.0])),
        // outline (4)
        (("outline", "role"), json!("solution")),
        (("outline", "level"), json!(2)),
        (("outline", "transition"), json!("signpost")),
        (("outline", "presence"), json!("optional")),
        // graphic (7)
        (("graphic", "look"), json!("alt-graphic-look")),
        (("graphic", "polarity"), json!("dark")),
        (("graphic", "mark-contrast-min"), json!(4.5)),
        (("graphic", "stroke-width"), json!(2.0)),
        (("graphic", "dash-style"), json!("dash-dot")),
        (("graphic", "element-gap"), json!(18.0)),
        (("graphic", "number-format"), json!("compact-si")),
        // image (3)
        (("image", "look"), json!("alt-image-look")),
        (("image", "aspect"), json!("16:9")),
        (("image", "negative-space"), json!("generous")),
        // tone (3)
        (("tone", "language-tag"), json!("de-CH")),
        (("tone", "prefer-words"), json!(["deploy -> install"])),
        (("tone", "heading-case"), json!("upper")),
    ]
    .into_iter()
    .collect();

    // Rich brief exercising pages, columns, figures, tables (`12000`), callouts, notes, optional section, and words.
    let plan_order = crate::common::make_order(
        cgsp::brief::KIND_PRINT,
        json!({
            "title": "Deploy Telemetry Report",
            "summary": "Comprehensive field verification.",
            "author": "Operations Desk",
            "reference": "REF-99",
            "copyright": "Copyright House",
            "sections": [
                {
                    "id": "intro",
                    "title": "Introduction and supercalifragilisticexpialidocious benchmark deploy",
                    "paragraphs": [
                        "First paragraph detailing steady calibration and electrohydrodynamical procedures across remote stations with long continuous prose spanning enough characters to trigger wrapping cleanly.",
                        "Second paragraph detailing secondary inspection schedules and periodic hydrostatic verification.",
                        "Third paragraph adding additional content so pages and bottom-edge spacing respond cleanly to parameter changes."
                    ],
                    "figures": [
                        { "id": "f1", "caption": "Deploy chart", "graphicPart": { "role": "fig-chart", "kind": "graphic.chart", "brief": { "chart": "bar" } } }
                    ],
                    "tables": [
                        { "id": "t1", "caption": "Totals", "headers": ["Deploy Metric", "Value"], "rows": [["Count", "12000"]] }
                    ],
                    "callouts": [
                        { "title": "Note", "body": "Verify valve state.", "tone": "info" }
                    ],
                    "notes": [
                        { "id": "n1", "text": "Calibration note." }
                    ]
                },
                {
                    "id": "details",
                    "role": "proof",
                    "title": "Detailed Measurements",
                    "paragraphs": [
                        "Measured flow rates match expected targets cleanly across all pressure intervals and multiple stations.",
                        "Station beta pressure telemetry remained stable throughout the forty-eight hour thermal soak test.",
                        "Station gamma flow valve response stayed within nominal tolerance bands across peak demand.",
                        "Station delta bypass manifold confirmed clean seating under differential cold start load.",
                        "Station epsilon acoustic sensor readings showed zero cavitation during transition ramps.",
                        "Station zeta secondary strainer differential held steady after scheduled backflush cycles.",
                        "Station eta outlet thermowell tracked reference calibration standards within two tenths.",
                        "Station theta seal purge pressure remained above minimum threshold across standby shifts.",
                        "Station iota actuator current draw remained nominal across thirty consecutive stroke cycles.",
                        "Station kappa discharge check valve closed cleanly with zero measurable reverse flow.",
                        "Station lambda suction header equalized smoothly ahead of turbine pump start sequence.",
                        "Station mu instrumentation cabinet humidity stayed within storage limits during rain events.",
                        "Station nu telemetry uplink maintained continuous packet integrity over satellite failover.",
                        "Station xi relief pilot lifted precisely at set cracking pressure on bench verification.",
                        "Station omicron lubrication oil viscosity tested clean at scheduled interval sampling.",
                        "Station pi accumulator precharge pressure matched seasonal temperature compensation curves.",
                        "Station rho isolation gate stem torque fell well inside standard manual operator limits.",
                        "Station sigma differential transmitter zero stability passed post-calibration verification.",
                        "Station tau standby generator transfer completed cleanly under simulated utility outage."
                    ]
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );

    let compile_for = |bundle_val: &Value,
                       views: &BTreeMap<String, EntryView>,
                       require_made: bool| {
        struct CanvasChartGen;
        impl cgs::kit::Generator for CanvasChartGen {
            fn declaration(&self) -> cgs::noun::Declaration {
                cgs::noun::Declaration {
                    contract: cgs::CONTRACT,
                    letter: "g".to_owned(),
                    version: "0.1.0".to_owned(),
                    kinds: vec![cgs::noun::KindDecl {
                        kind: "graphic.chart".to_owned(),
                        brief: json!({ "type": "object" }),
                        styles: cgs::noun::Styles::none(),
                        presets: BTreeMap::new(),
                        determinism: cgs::noun::Determinism::Repeatable,
                        needs: Vec::new(),
                        marks: vec![cgs::noun::MarkDecl::new(
                            "canvas",
                            cgs::noun::MarkKind::Place,
                        )],
                        rough: true,
                    }],
                    checks: Vec::new(),
                }
            }
            fn corrects_itself(&self) -> bool {
                false
            }
            fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
                Vec::new()
            }
            fn assemble(&self, _make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
                Ok(cgs::kit::Made {
                    outputs: vec![cgs::kit::MadeOutput {
                        role: "svg".to_owned(),
                        bytes: b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
                        media_type: "image/svg+xml".to_owned(),
                        pixels: None,
                        duration_ms: None,
                    }],
                    alt: BTreeMap::from([("en".to_owned(), "chart".to_owned())]),
                    captions: Vec::new(),
                    language: Some("en".to_owned()),
                    rights: cgs::noun::Rights {
                        holder: "House".to_owned(),
                        license: "CC-BY-4.0".to_owned(),
                        territories: vec!["001".to_owned()],
                        audience: "general".to_owned(),
                        third_party: Vec::new(),
                    },
                    people: Vec::new(),
                    settings: serde_json::Map::new(),
                    prompt: None,
                    seed: None,
                    by: cgs::noun::By::CODE,
                    used_fields: BTreeMap::new(),
                    not_followed: Vec::new(),
                    adjustments: Vec::new(),
                    check_results: Vec::new(),
                    marks: vec![cgs::noun::Mark {
                        id: "canvas".to_owned(),
                        kind: cgs::noun::MarkKind::Place,
                        position: cgs::noun::MarkPosition::Coords(vec![120, 80]),
                        length: Some(1),
                        words: None,
                    }],
                })
            }
        }

        let style = ResolvedPrintStyle::resolve(views, &[]);
        let w = World::new("st-compile");
        struct StubOtherGen(&'static str, &'static str);
        impl cgs::kit::Generator for StubOtherGen {
            fn declaration(&self) -> cgs::noun::Declaration {
                cgs::noun::Declaration {
                    contract: cgs::CONTRACT,
                    letter: self.0.to_owned(),
                    version: "0.1.0".to_owned(),
                    kinds: vec![cgs::noun::KindDecl {
                        kind: self.1.to_owned(),
                        brief: json!({ "type": "object" }),
                        styles: cgs::noun::Styles::none(),
                        presets: BTreeMap::new(),
                        determinism: cgs::noun::Determinism::Repeatable,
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
            fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
                Vec::new()
            }
            fn assemble(&self, _make: &cgs::kit::Make<'_>) -> cgs::Result<cgs::kit::Made> {
                unreachable!()
            }
        }
        let mut parts = cgs::parts::LocalParts::new()
            .route(
                "graphic.chart",
                w.root.join("cgsg"),
                w.root.join("st-g"),
                CanvasChartGen,
            )
            .route(
                "text.passage",
                w.root.join("cgst"),
                w.root.join("st-t"),
                StubOtherGen("t", "text.passage"),
            )
            .route(
                "image.picture",
                w.root.join("cgsi"),
                w.root.join("st-i"),
                StubOtherGen("i", "image.picture"),
            )
            .route(
                "report.document",
                w.root.join("cgsr"),
                w.root.join("st-r"),
                StubOtherGen("r", "report.document"),
            );
        for (i, k) in [
            "graphic.diagram",
            "graphic.icon",
            "graphic.card",
            "graphic.markup",
        ]
        .iter()
        .enumerate()
        {
            parts = parts.route(
                *k,
                w.root.join(format!("cgsg-{i}")),
                w.root.join(format!("st-g-{i}")),
                StubOtherGen("g", k),
            );
        }
        // With a logo, so that what a brand asks of it has something to act on.
        let logo: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3 1"/>"#;
        let door_path = w.root.join("bundle.json");
        cgs_testfonts::save(
            &door_path,
            bundle_val,
            &[("brand", "horizontal-light.svg", logo)],
        )
        .unwrap();
        let door = cgs::door::FileDoor::new(door_path);
        let cap = std::sync::Arc::new(std::sync::Mutex::new(None));
        let cap_tools = capture_tools(std::sync::Arc::clone(&cap));
        let print = Print::new();
        let mut ord = plan_order.clone();
        ord.work = Some("st-verify".to_owned());
        let mut env = w.env_with_parts(&ord, &door, &parts);
        env.tools = Some(&cap_tools);
        let outcome = cgs::kit::run(&print, &ord, &env).unwrap();
        if require_made && outcome.state != OrderState::Made {
            let chain_txt =
                std::fs::read_to_string(w.root.join("store/works/st-verify/versions/1/chain.toml"))
                    .unwrap_or_default();
            panic!(
                "expected Made, got {:?}: reasons={:?}\n{chain_txt}",
                outcome.state, outcome.reasons
            );
        }
        let plan = cap.lock().unwrap().clone().expect("plan captured");
        (style, serde_json::to_value(&plan).unwrap())
    };

    let strip_design = |plan_json: &Value| -> Value {
        let mut v = plan_json.clone();
        if let Some(obj) = v.as_object_mut() {
            obj.remove("design");
        }
        v
    };

    let (base_bundle_2, base_val_2) = full_bundle(&BTreeMap::new(), Vec::new());
    let base_views_2 = to_entry_views(&base_bundle_2);
    let (_, base_plan_json) = compile_for(&base_val_2, &base_views_2, true);

    // Build without look to test brand fallback fields end-to-end.
    let no_look_ov = BTreeMap::new();
    let (base_nl_plan_json, base_no_look) = {
        let (b, mut bv) = full_bundle(&no_look_ov, Vec::new());
        bv["entries"].as_object_mut().unwrap().remove("look");
        let mut v = to_entry_views(&b);
        v.remove("look");
        let (st, pj) = compile_for(&bv, &v, true);
        (pj, st.design_json())
    };

    let (col2_base_b, col2_base_v) = {
        let mut cov = BTreeMap::new();
        cov.insert(("page", "columns"), json!(2));
        full_bundle(&cov, Vec::new())
    };
    let (_, col2_plan_json) = compile_for(&col2_base_v, &to_entry_views(&col2_base_b), true);

    let (mc_base_b, mc_base_v) = {
        let mut mov = BTreeMap::new();
        mov.insert(("page", "margin-column"), json!("outer"));
        full_bundle(&mov, Vec::new())
    };
    let (_, mc_plan_json) = compile_for(&mc_base_v, &to_entry_views(&mc_base_b), true);

    for (cat, fields) in &uses.category {
        for fid in fields.keys() {
            let new_val = alt_values
                .get(&(cat.as_str(), fid.as_str()))
                .unwrap_or_else(|| panic!("missing test alt value for {cat}.{fid}"))
                .clone();
            let mut ov = BTreeMap::new();
            let needs_col2 =
                cat.as_str() == "page" && matches!(fid.as_str(), "column-gap" | "float-width");
            let needs_mc = cat.as_str() == "page"
                && matches!(fid.as_str(), "margin-column-width" | "margin-column-gap");
            if needs_col2 {
                ov.insert(("page", "columns"), json!(2));
            }
            if needs_mc {
                ov.insert(("page", "margin-column"), json!("outer"));
            }
            ov.insert((cat.as_str(), fid.as_str()), new_val);
            let (b, mut bv) = full_bundle(&ov, Vec::new());
            let mut v = to_entry_views(&b);
            // Single-field dark polarity/ground/ink inversions break paired contrast when varied alone.
            let breaks_pair = matches!(
                (cat.as_str(), fid.as_str()),
                ("brand", "polarity")
                    | ("look", "polarity")
                    | ("look", "ground")
                    | ("look", "surface")
                    | ("look", "surface-alt")
                    | ("look", "ink")
                    | ("look", "ink-muted")
            );
            // "dark" over said light paper: the paper is the more exact word, and that is told.
            if (cat.as_str(), fid.as_str()) == ("look", "polarity") {
                let told = ResolvedPrintStyle::resolve(&v, &[]).not_followed;
                let told = told
                    .iter()
                    .find(|n| (&*n.category, &*n.field) == ("look", "polarity"));
                assert!(
                    told.is_some_and(|n| n.reason.contains("light side")),
                    "{told:?}"
                );
                continue;
            }
            if *cat == "brand" {
                bv["entries"].as_object_mut().unwrap().remove("look");
                v.remove("look");
                let (mutated_st, mutated_plan) = compile_for(&bv, &v, !breaks_pair);
                assert_ne!(
                    mutated_st.design_json(),
                    base_no_look,
                    "changing {cat}.{fid} did not change resolved design parameters"
                );
                assert_ne!(
                    mutated_plan, base_nl_plan_json,
                    "changing {cat}.{fid} did not change compiled PrintPlan"
                );
            } else {
                let (mutated_st, mutated_plan) = compile_for(&bv, &v, !breaks_pair);
                assert_ne!(
                    mutated_st.design_json(),
                    base_json,
                    "changing {cat}.{fid} did not change resolved design parameters"
                );
                assert_ne!(
                    mutated_plan, base_plan_json,
                    "changing {cat}.{fid} did not change compiled PrintPlan"
                );
                let ref_plan = if needs_col2 {
                    &col2_plan_json
                } else if needs_mc {
                    &mc_plan_json
                } else {
                    &base_plan_json
                };
                if (cat.as_str() == "outline"
                    && matches!(fid.as_str(), "role" | "level" | "transition"))
                    || (cat.as_str() == "page"
                        && !matches!(fid.as_str(), "look" | "grid-kind" | "column-rule"))
                {
                    assert_ne!(
                        strip_design(&mutated_plan),
                        strip_design(ref_plan),
                        "changing {cat}.{fid} only affected plan.design, leaving pages/outlinePlan unchanged"
                    );
                }
                if (cat.as_str(), fid.as_str()) == ("graphic", "number-format") {
                    assert!(
                        serde_json::to_string(&mutated_plan["pages"])
                            .unwrap()
                            .contains("\"12k\""),
                        "graphic.number-format = compact-si must format 12000 as 12k in plan tables"
                    );
                }
                if (cat.as_str(), fid.as_str()) == ("graphic", "dash-style") {
                    assert!(
                        !mutated_st
                            .not_followed
                            .iter()
                            .any(|nf| nf.category == "graphic" && nf.field == "dash-style"),
                        "dash-dot is valid cdsg value and must not trigger MadeNotFollowed"
                    );
                }
            }
        }
    }
}

#[test]
fn unfollowed_fields_reported_and_person_words_win() {
    let mut ov = BTreeMap::new();
    // Unsupported open-choice format value must be reported in Made::not_followed.
    ov.insert(("page", "format"), json!("tabloid-custom"));
    let mut extra_look = full_loaded_entry(
        "look",
        "cdsl",
        "house-look",
        vec![
            rf("polarity", json!("light")),
            rf("shadow", json!("0 4px 12px rgba(0,0,0,0.2)")),
        ],
    );
    extra_look.fields.push(rf("elevation", json!("raised")));
    let mut extra_ui = full_loaded_entry(
        "ui",
        "cdsu",
        "house-ui",
        vec![rf("density", json!("compact"))],
    );
    extra_ui.piece = "cdsu".to_owned();

    let (bundle, bundle_val) = full_bundle(&ov, vec![("look", extra_look), ("ui", extra_ui)]);
    let world = World::new("not-followed");
    let dir = world.root.join("door");
    std::fs::create_dir_all(&dir).unwrap();
    let door_path = dir.join("bundle.json");
    std::fs::write(&door_path, serde_json::to_vec(&bundle_val).unwrap()).unwrap();
    let door = crate::common::file_door(door_path);

    let mut order: Order = make_order(KIND_PRINT, base_brief());
    order.entries.insert("ui".to_owned(), "house-ui".to_owned());
    order.words = Some("landscape, 2 columns, dark mode".to_owned());

    let outcome = cgs::kit::run(&Print::new(), &order, &world.env(&order, &door)).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome);

    // Unfollowed category `ui`, unfollowed fields `look.shadow`/`look.elevation`, and unsupported `page.format` are reported.
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "ui" && nf.field == "*"),
        "expected unfollowed ui category: {:?}",
        outcome.not_followed
    );
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "look" && nf.field == "shadow"),
        "expected unfollowed look.shadow: {:?}",
        outcome.not_followed
    );
    assert!(
        outcome
            .not_followed
            .iter()
            .any(|nf| nf.category == "page" && nf.field == "format"),
        "expected MadeNotFollowed for page.format: {:?}",
        outcome.not_followed
    );

    // Person's verbatim words win over derived entry fields.
    let views = to_entry_views(&bundle);
    let notes = vec![PersonNote {
        at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
        kind: PersonNoteKind::Order,
        text: "a5, landscape, 2 columns, dark mode, facing pages, roman-lower".to_owned(),
        by: None,
        decision: None,
        chosen: None,
    }];
    let resolved = ResolvedPrintStyle::resolve(&views, &notes);
    assert_eq!(resolved.page.format, "a5");
    assert_eq!(resolved.page.orientation, "landscape");
    assert_eq!(resolved.page.columns, 2);
    assert_eq!(resolved.page.sides, "facing");
    assert_eq!(resolved.page.page_numbering, "roman-lower");
    assert_eq!(resolved.look.polarity, "dark");

    // Negation, bare English words ("letter", "legal"), and phrase order in apply_person_words.
    let letter_prose = vec![PersonNote {
        at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
        kind: PersonNoteKind::Order,
        text: "formal letter with legal footer".to_owned(),
        by: None,
        decision: None,
        chosen: None,
    }];
    let res_prose = ResolvedPrintStyle::resolve(&views, &letter_prose);
    assert_eq!(
        res_prose.page.format, "a4",
        "bare words 'letter' and 'legal' must not silently switch A4 size"
    );

    let negated = vec![PersonNote {
        at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
        kind: PersonNoteKind::Order,
        text: "use A5 instead of A4, no dark mode".to_owned(),
        by: None,
        decision: None,
        chosen: None,
    }];
    let res_neg = ResolvedPrintStyle::resolve(&views, &negated);
    assert_eq!(res_neg.page.format, "a5");
    assert_eq!(res_neg.look.polarity, "light");

    // Invalid graphic/image/tone values must emit MadeNotFollowed (never drop silently).
    let mut bad_ov = BTreeMap::new();
    bad_ov.insert(("graphic", "dash-style"), json!("zigzag"));
    bad_ov.insert(("image", "aspect"), json!("wide-banner"));
    bad_ov.insert(("tone", "heading-case"), json!("camel"));
    let (bad_b, _) = full_bundle(&bad_ov, Vec::new());
    let bad_views = to_entry_views(&bad_b);
    let bad_resolved = ResolvedPrintStyle::resolve(&bad_views, &[]);
    assert!(
        bad_resolved
            .not_followed
            .iter()
            .any(|nf| nf.category == "graphic" && nf.field == "dash-style")
    );
    assert!(
        bad_resolved
            .not_followed
            .iter()
            .any(|nf| nf.category == "image" && nf.field == "aspect")
    );
    assert!(
        bad_resolved
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "heading-case")
    );

    // Brand ground/ink/accent are preserved when look inherits brand and sets polarity = "light".
    let mut brand_pol_ov = BTreeMap::new();
    brand_pol_ov.insert(("brand", "ground"), json!("#FFFBEB"));
    brand_pol_ov.insert(("brand", "ink"), json!("#1C1917"));
    brand_pol_ov.insert(("brand", "accent"), json!("#B45309"));
    let (bp_b, _) = full_bundle(
        &brand_pol_ov,
        vec![(
            "look",
            full_loaded_entry(
                "look",
                "cdsl",
                "brand-inherit-look",
                vec![
                    rf("brand", json!("house-brand")),
                    rf("polarity", json!("light")),
                ],
            ),
        )],
    );
    let bp_views = to_entry_views(&bp_b);
    let bp_res = ResolvedPrintStyle::resolve(&bp_views, &[]);
    assert_eq!(bp_res.look.ground, "#fffbeb");
    assert_eq!(bp_res.look.ink, "#1c1917");
    assert_eq!(bp_res.look.accent, "#b45309");

    // Explicit portrait dimensions (210x297) with orientation="landscape" emit MadeNotFollowed.
    let mut ori_conflict = BTreeMap::new();
    ori_conflict.insert(("page", "width"), json!(210.0));
    ori_conflict.insert(("page", "height"), json!(297.0));
    ori_conflict.insert(("page", "orientation"), json!("landscape"));
    let (ori_b, _) = full_bundle(&ori_conflict, Vec::new());
    let ori_res = ResolvedPrintStyle::resolve(&to_entry_views(&ori_b), &[]);
    assert!(
        ori_res
            .not_followed
            .iter()
            .any(|nf| nf.category == "page" && nf.field == "orientation"),
        "expected MadeNotFollowed on width/height vs orientation conflict: {:?}",
        ori_res.not_followed
    );

    // graphic.stroke-width = 0.0 is valid; malformed page lists and outline fields report MadeNotFollowed.
    let mut list_ov = BTreeMap::new();
    list_ov.insert(("graphic", "stroke-width"), json!(0.0));
    list_ov.insert(("page", "header-content"), json!(["watermark"]));
    list_ov.insert(("page", "page-types"), json!(["cover", "nonexistent"]));
    list_ov.insert(("outline", "transition"), json!("bridge"));
    let (list_b, _) = full_bundle(&list_ov, Vec::new());
    let list_res = ResolvedPrintStyle::resolve(&to_entry_views(&list_b), &[]);
    assert!(
        !list_res
            .not_followed
            .iter()
            .any(|nf| nf.category == "graphic" && nf.field == "stroke-width")
    );
    assert!(
        list_res
            .not_followed
            .iter()
            .any(|nf| nf.category == "page" && nf.field == "header-content")
    );
    assert!(
        list_res
            .not_followed
            .iter()
            .any(|nf| nf.category == "page" && nf.field == "page-types")
    );
    assert!(
        list_res
            .not_followed
            .iter()
            .any(|nf| nf.category == "outline" && nf.field == "transition")
    );

    // Dark look referencing light brand keeps dark ground & light ink instead of copying light brand ground/ink.
    let mut dark_look_ov = BTreeMap::new();
    dark_look_ov.insert(("brand", "polarity"), json!("light"));
    dark_look_ov.insert(("brand", "ground"), json!("#FFFFFF"));
    dark_look_ov.insert(("brand", "ink"), json!("#0F172A"));
    dark_look_ov.insert(("brand", "accent"), json!("#B45309"));
    let (dl_b, _) = full_bundle(
        &dark_look_ov,
        vec![(
            "look",
            full_loaded_entry(
                "look",
                "cdsl",
                "dark-look-on-light-brand",
                vec![
                    rf("brand", json!("house-brand")),
                    rf("polarity", json!("dark")),
                ],
            ),
        )],
    );
    let dl_res = ResolvedPrintStyle::resolve(&to_entry_views(&dl_b), &[]);
    assert_eq!(dl_res.look.polarity, "dark");
    assert_ne!(dl_res.look.ground, "#FFFFFF");
    assert_ne!(dl_res.look.ink, "#0F172A");
    assert_eq!(dl_res.look.accent, "#b45309");

    // Multi-part outline with mixed valid + invalid part fields deduplicates not_followed and never
    // lists the same field in both used_fields and not_followed.
    let mut multi_outline = full_loaded_entry("outline", "cdso", "mixed-outline", Vec::new());
    multi_outline.parts = vec![
        ResolvedPart {
            id: "p1".to_owned(),
            about: String::new(),
            level: "entry".to_owned(),
            fields: vec![
                rf("role", json!("proof")),
                rf("level", json!(7)),
                rf("transition", json!("direct")),
            ],
        },
        ResolvedPart {
            id: "p2".to_owned(),
            about: String::new(),
            level: "entry".to_owned(),
            fields: vec![
                rf("role", json!("summary")),
                rf("level", json!(8)),
                rf("transition", json!("bridge")),
            ],
        },
    ];
    let (_, mut mixed_bundle_val) = full_bundle(&BTreeMap::new(), vec![("outline", multi_outline)]);
    let mixed_door_path = crate::common::temp_dir("mixed-cdso").join("bundle.json");
    // Strip UI if any, keep standard entries + unfollowed custom checks cleanly.
    std::fs::write(
        &mixed_door_path,
        serde_json::to_vec(&mixed_bundle_val).unwrap(),
    )
    .unwrap();
    let _ = &mut mixed_bundle_val;
    let mixed_world = World::new("mixed-cdso-run");
    let mixed_ord = make_order(KIND_PRINT, base_brief());
    let mixed_out = cgs::kit::run(
        &Print::new(),
        &mixed_ord,
        &mixed_world.env(&mixed_ord, &crate::common::file_door(mixed_door_path)),
    )
    .unwrap();
    assert_eq!(mixed_out.state, OrderState::Made, "{:?}", mixed_out.reasons);
    assert_eq!(
        mixed_out
            .not_followed
            .iter()
            .filter(|nf| nf.category == "outline" && nf.field == "level")
            .count(),
        1
    );
    assert_eq!(
        mixed_out
            .not_followed
            .iter()
            .filter(|nf| nf.category == "outline" && nf.field == "transition")
            .count(),
        1
    );

    // UTF-8 whole-word matching: replacing "caf" must not mutate "café".
    let mut utf_ov = BTreeMap::new();
    utf_ov.insert(("tone", "prefer-words"), json!(["caf -> coffee"]));
    let (utf_b, _) = full_bundle(&utf_ov, Vec::new());
    let utf_res = ResolvedPrintStyle::resolve(&to_entry_views(&utf_b), &[]);
    let out_txt =
        cgsp::tone::apply_prefer_words("Serve hot café at caf.", &utf_res.tone.prefer_words);
    assert!(out_txt.contains("café"), "UTF-8 word damaged: {out_txt}");
    assert!(
        out_txt.contains("coffee"),
        "ASCII whole word not replaced: {out_txt}"
    );
}

#[test]
fn tone_prefer_words_heading_case_and_matching_order_language() {
    // 1. Compound prefer-words replacement already present must not duplicate trailing words.
    let mut ov = BTreeMap::new();
    ov.insert(("tone", "prefer-words"), json!(["client -> client team"]));
    let (b, _) = full_bundle(&ov, Vec::new());
    let res = ResolvedPrintStyle::resolve(&to_entry_views(&b), &[]);
    assert_eq!(
        cgsp::tone::apply_prefer_words(
            "Notify the client team and the client.",
            &res.tone.prefer_words
        ),
        "Notify the client team and the client team."
    );

    // 2. sentence and title-ap heading formatting normalize non-initial / ALL-CAPS headings cleanly.
    assert_eq!(
        cgsp::tone::format_heading("Summary Of The Results", "sentence"),
        "Summary of the results"
    );
    assert_eq!(
        cgsp::tone::format_heading("VALVE SHUTDOWN", "sentence"),
        "Valve shutdown"
    );
    assert_eq!(
        cgsp::tone::format_heading("VALVE SHUTDOWN", "title-ap"),
        "Valve Shutdown"
    );
    assert_eq!(
        cgsp::tone::format_heading("GUIDE TO PDF OUTPUT", "title-chicago"),
        "Guide to Pdf Output"
    );

    // 3. Matching order.language == tone.language-tag keeps language-tag in used_fields without notFollowed.
    let mut lang_ov = BTreeMap::new();
    lang_ov.insert(("tone", "language-tag"), json!("en-GB"));
    let (lb, _) = full_bundle(&lang_ov, Vec::new());
    let lviews = to_entry_views(&lb);
    let mut used = BTreeMap::new();
    let mut nf = Vec::new();
    let tone = cgsp::tone::resolve_tone(
        &lviews,
        Uses::from_toml(cgsp::generator::USES_TOML).ok().as_ref(),
        Some("en-GB"),
        &mut used,
        &mut nf,
    );
    assert_eq!(tone.language_tag.as_deref(), Some("en-GB"));
    assert!(
        !nf.iter()
            .any(|m| m.category == "tone" && m.field == "language-tag"),
        "matching order.language must not report tone.language-tag in notFollowed: {nf:?}"
    );
    assert!(
        used.get("tone")
            .is_some_and(|fs| fs.iter().any(|f| f == "language-tag")),
        "matching order.language must keep tone.language-tag in used_fields: {used:?}"
    );
}

/// A page of a millimetre, a header without a margin and a footer about a contact nobody gave:
/// each is left out, and the record says why.
#[test]
fn what_has_no_room_or_nothing_to_say_is_left_out_and_told() {
    let ov = BTreeMap::from([
        (("page", "width"), json!(1.0)),
        (("page", "margin-top"), json!(0.0)),
        (("page", "header-place"), json!("outer")),
        (("page", "footer-place"), json!("outer")),
        (("page", "footer-content"), json!(["contact"])),
        (("brand", "short-name"), json!("")),
    ]);
    let (bundle, _) = full_bundle(&ov, Vec::new());
    let mut style = ResolvedPrintStyle::resolve(&to_entry_views(&bundle), &[]);
    let order = make_order(KIND_PRINT, base_brief());
    let mut brief = cgsp::brief::PrintBrief::from_map(&order.brief, false).unwrap();
    brief.contact = None;
    style.fit_furniture(&brief);
    assert!(style.page.width_mm > 100.0);
    assert_eq!(style.page.header_place, "none");
    assert_eq!(style.page.footer_place, "none");
    for (field, why) in [
        ("width", "no room for text"),
        ("header-place", "no room for it"),
        ("header-content", "no room for it"),
        ("footer-content", "the order gives no contact"),
    ] {
        let told = style.not_followed.iter().find(|nf| nf.field == field);
        let told = told.unwrap_or_else(|| panic!("{field} is not told"));
        assert!(told.reason.contains(why), "{field}: {}", told.reason);
        assert!(
            !style.used_fields["page"].iter().any(|f| f == field),
            "{field}"
        );
    }
}

/// `page.format = "continuous"` with a description made for sheets: one page, and that is told.
#[test]
fn a_continuous_page_keeps_what_has_no_next_page() {
    let mut said = BTreeMap::new();
    said.insert(("page", "format"), json!("continuous"));
    said.insert(("page", "section-start"), json!("recto"));
    said.insert(("page", "page-types"), json!(["cover", "opener", "body"]));
    said.insert(("page", "notes-placement"), json!("endnote"));
    let (bundle, _) = full_bundle(&said, Vec::new());
    let style = ResolvedPrintStyle::resolve(&to_entry_views(&bundle), &[]);
    assert!(style.page.continuous, "{:?}", style.page);
    assert_eq!(style.page.section_start, "inline");
    assert_eq!(style.page.page_types, ["opener", "body"]);
    assert_eq!(style.page.notes_placement, "footnote");
    for field in ["section-start", "page-types"] {
        let told = style.not_followed.iter().find(|n| n.field == field);
        assert!(
            told.is_some_and(|n| n.reason.contains("no next page")),
            "{field}"
        );
    }
}

#[test]
fn a_german_print_writes_its_table_numbers_the_german_way() {
    let world = World::new("german-numbers");
    let door = crate::common::file_door(crate::common::saved_door());
    let mut brief = base_brief();
    brief["sections"][0]["tables"] = json!([{
        "id": "t1",
        "headers": ["Messung", "Wert"],
        "rows": [["Impulse", "1234567"], ["Anteil", "0.5"], ["Vermerk", "1,5"]]
    }]);
    let mut order = make_order(KIND_PRINT, brief);
    order.language = Some("de".to_owned());
    let captured = std::sync::Arc::new(std::sync::Mutex::new(None));
    let tools = capture_tools(std::sync::Arc::clone(&captured));
    let mut env = world.env(&order, &door);
    env.tools = Some(&tools);
    let outcome = cgs::kit::run(&Print::new(), &order, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{outcome:#?}");
    let plan = captured.lock().unwrap().clone().expect("plan captured");
    let pages = serde_json::to_string(&plan.pages).unwrap();
    // The orderer's own `1,5` is German already and stays.
    for written in ["\"1.234.567\"", "\"0,5\"", "\"1,5\""] {
        assert!(pages.contains(written), "{written} missing in {pages}");
    }
}
