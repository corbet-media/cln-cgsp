use std::collections::BTreeMap;
use std::path::Path;

use cgs::Code;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Order, OrderId,
    Rights, Styles,
};
use cgs::parts::LocalParts;
use cgs::store::{OrderState, Store as _, VersionQuery};
use cgsp::brief::KIND_PRINT;
use cgsp::generator::Print;
use serde_json::{Map, json};

use crate::common::{World, capture_tools, make_order};

struct StandInPartGen {
    letter: &'static str,
    kind: &'static str,
    role: &'static str,
    media_type: &'static str,
    mark_id: &'static str,
    bytes: Vec<u8>,
}

impl Generator for StandInPartGen {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: vec![MarkDecl::new(self.mark_id.to_owned(), MarkKind::Place)],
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

    fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
        let rev_tag = make
            .order
            .brief
            .get("revisionTag")
            .and_then(|v| v.as_str())
            .unwrap_or("v1");
        let payload = if self.media_type.starts_with("text/") {
            let txt = String::from_utf8_lossy(&self.bytes).replace("{REV}", rev_tag);
            txt.into_bytes()
        } else {
            self.bytes.clone()
        };
        Ok(Made {
            outputs: vec![MadeOutput {
                role: self.role.to_owned(),
                bytes: payload,
                media_type: self.media_type.to_owned(),
                pixels: if self.kind == "image.picture" {
                    Some(cgs::noun::Pixels {
                        width: 1920,
                        height: 1080,
                    })
                } else {
                    None
                },
                duration_ms: None,
            }],
            alt: BTreeMap::from([("en".to_owned(), format!("Part {} ({rev_tag})", self.kind))]),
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
            marks: vec![Mark {
                id: self.mark_id.to_owned(),
                kind: MarkKind::Place,
                position: if self.mark_id == "frame" {
                    MarkPosition::Coords(vec![0, 0, 1000, 1000])
                } else if self.mark_id == "canvas" {
                    MarkPosition::Coords(vec![120, 80])
                } else {
                    MarkPosition::Text("ok".to_owned())
                },
                length: Some(1),
                words: Some(format!("{} mark ({rev_tag})", self.kind)),
            }],
        })
    }
}

struct FailingPartGen;

impl Generator for FailingPartGen {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "g".to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: "graphic.diagram".to_owned(),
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
        Err(cgs::Refusal::unavailable("diagram renderer down"))
    }
}

fn build_parts_host(root: &Path, fail_diag: bool) -> LocalParts {
    build_parts_host_with::<StandInPartGen>(root, fail_diag, None)
}

fn build_parts_host_with<G: Generator + Send + Sync + 'static>(
    root: &Path,
    fail_diag: bool,
    custom_image: Option<(&str, G)>,
) -> LocalParts {
    let tiny_svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120\" height=\"80\"><rect width=\"120\" height=\"80\" fill=\"#1D4ED8\"/></svg>".to_vec();
    let tiny_png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut lp = LocalParts::new()
        .route(
            "text.passage",
            root.join("cgst"),
            root.join("store-t"),
            StandInPartGen {
                letter: "t",
                kind: "text.passage",
                role: "text",
                media_type: "text/markdown",
                mark_id: "paragraph",
                bytes: b"# Subhead Kept\n\nContracted prose passage {REV} explaining telemetry calibration.\n\nSecond paragraph of contracted passage {REV}.".to_vec(),
            },
        )
        .route(
            "report.document",
            root.join("cgsr"),
            root.join("store-r"),
            StandInPartGen {
                letter: "r",
                kind: "report.document",
                role: "document",
                media_type: "text/markdown",
                mark_id: "chapter",
                bytes: b"# Executive Summary\n\nImported report prose {REV} for print typesetting.\n\n# Methodology\n\nDetailed field steps.".to_vec(),
            },
        );
    lp = if let Some((tag, img_gen)) = custom_image {
        lp.route(
            "image.picture",
            root.join(format!("cgsi-{tag}")),
            root.join(format!("store-i-{tag}")),
            img_gen,
        )
    } else {
        lp.route(
            "image.picture",
            root.join("cgsi"),
            root.join("store-i"),
            StandInPartGen {
                letter: "i",
                kind: "image.picture",
                role: "picture",
                media_type: "image/png",
                mark_id: "frame",
                bytes: tiny_png,
            },
        )
    };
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
        if fail_diag && *gkind == "graphic.diagram" {
            lp = lp.route(
                *gkind,
                root.join(format!("cgsg-{idx}")),
                root.join(format!("st-g-{idx}")),
                FailingPartGen,
            );
        } else {
            lp = lp.route(
                *gkind,
                root.join(format!("cgsg-{idx}")),
                root.join(format!("store-g-{idx}")),
                StandInPartGen {
                    letter: "g",
                    kind: gkind,
                    role: "svg",
                    media_type: "image/svg+xml",
                    mark_id: "canvas",
                    bytes: tiny_svg.clone(),
                },
            );
        }
    }
    lp
}

#[test]
fn contracts_all_four_needs_and_supports_rough_and_single_part_revision() {
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts");
    let parts: LocalParts = build_parts_host_with::<StandInPartGen>(&world.root, false, None);
    let print = Print::new();

    // 1. Rough whole with contracted parts (rough: true passes rough down to parts).
    let rough_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "work": "annual-print",
        "rough": true,
        "brief": {
            "title": "Annual Telemetry Printout",
            "summary": "Combines contracted passage, chart, and picture.",
            "sections": [
                {
                    "id": "overview",
                    "title": "Overview",
                    "textPart": {
                        "role": "prose-overview",
                        "brief": { "topic": "uptime", "revisionTag": "r0" }
                    },
                    "figures": [
                        {
                            "id": "uptime-chart",
                            "caption": "Quarterly uptime",
                            "graphicPart": {
                                "role": "fig-chart",
                                "kind": "graphic.chart",
                                "brief": { "chart": "bar" }
                            }
                        },
                        {
                            "id": "station-photo",
                            "caption": "Pump house exterior",
                            "imagePart": {
                                "role": "fig-photo",
                                "brief": { "subject": "pump station" }
                            }
                        }
                    ]
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let r_out = cgs::kit::run(
        &print,
        &rough_order,
        &world.env_with_parts(&rough_order, &door, &parts),
    )
    .unwrap();
    assert_eq!(r_out.state, OrderState::Made);
    assert!(r_out.rough);
    let v1 = r_out.creations[0];

    // 2. Finished whole with all three parts finished.
    let fin_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "revises": { "creation": v1.creation, "version": v1.version },
        "brief": {
            "title": "Annual Telemetry Printout",
            "summary": "Combines contracted passage, chart, and picture.",
            "sections": [
                {
                    "id": "overview",
                    "title": "Overview",
                    "textPart": {
                        "role": "prose-overview",
                        "brief": { "topic": "uptime", "revisionTag": "v1" }
                    },
                    "figures": [
                        {
                            "id": "uptime-chart",
                            "caption": "Quarterly uptime",
                            "graphicPart": {
                                "role": "fig-chart",
                                "kind": "graphic.chart",
                                "brief": { "chart": "bar" }
                            }
                        },
                        {
                            "id": "station-photo",
                            "caption": "Pump house exterior",
                            "imagePart": {
                                "role": "fig-photo",
                                "brief": { "subject": "pump station" }
                            }
                        }
                    ]
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:05:00.000Z[UTC]"
    }))
    .unwrap();
    let f_out = cgs::kit::run(
        &print,
        &fin_order,
        &world.env_with_parts(&fin_order, &door, &parts),
    )
    .unwrap();
    assert_eq!(f_out.state, OrderState::Made);
    assert!(!f_out.rough);
    let v2 = f_out.creations[0];

    let chain_v2 = std::fs::read_to_string(
        world
            .root
            .join("store/works/annual-print/versions/2/chain.toml"),
    )
    .unwrap();
    assert!(chain_v2.contains("prose-overview"));
    assert!(chain_v2.contains("fig-chart"));
    assert!(chain_v2.contains("fig-photo"));

    // 3. Single-part revision (`order.part = "prose-overview"`): exchanges prose-overview while keeping fig-chart & fig-photo at their exact recorded versions!
    let rev_part_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "revises": { "creation": v2.creation, "version": v2.version },
        "part": "prose-overview",
        "brief": {
            "title": "Annual Telemetry Printout",
            "summary": "Combines contracted passage, chart, and picture.",
            "sections": [
                {
                    "id": "overview",
                    "title": "Overview",
                    "textPart": {
                        "role": "prose-overview",
                        "brief": { "topic": "uptime", "revisionTag": "v2-edited" }
                    },
                    "figures": [
                        {
                            "id": "uptime-chart",
                            "caption": "Quarterly uptime",
                            "graphicPart": {
                                "role": "fig-chart",
                                "kind": "graphic.chart",
                                "brief": { "chart": "bar" }
                            }
                        },
                        {
                            "id": "station-photo",
                            "caption": "Pump house exterior",
                            "imagePart": {
                                "role": "fig-photo",
                                "brief": { "subject": "pump station" }
                            }
                        }
                    ]
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:10:00.000Z[UTC]"
    }))
    .unwrap();
    let p_out = cgs::kit::run(
        &print,
        &rev_part_order,
        &world.env_with_parts(&rev_part_order, &door, &parts),
    )
    .unwrap();
    assert_eq!(p_out.state, OrderState::Made);
    let v3 = p_out.creations[0];
    let info_v3 = world
        .store
        .info(v3.creation, VersionQuery::Version(v3.version))
        .unwrap();
    let pdf_v3 = world
        .store
        .read_blob(&info_v3.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    assert!(
        String::from_utf8_lossy(&pdf_v3).contains("v2-edited"),
        "revised prose-overview content must appear in v3 PDF"
    );
    let chain_v3 = std::fs::read_to_string(
        world
            .root
            .join("store/works/annual-print/versions/3/chain.toml"),
    )
    .unwrap();
    let v3_toml: toml::Table = chain_v3.parse().unwrap();
    let used = v3_toml["works_used"].as_array().unwrap();
    let ver_of = |role: &str| -> i64 {
        used.iter()
            .find(|w| w.get("role").and_then(toml::Value::as_str) == Some(role))
            .and_then(|w| w.get("version"))
            .and_then(toml::Value::as_integer)
            .unwrap()
    };
    assert_eq!(
        ver_of("prose-overview"),
        3,
        "revised part must advance version: {chain_v3}"
    );
    assert_eq!(
        ver_of("fig-chart"),
        2,
        "unchanged fig-chart must keep v2 version: {chain_v3}"
    );
    assert_eq!(
        ver_of("fig-photo"),
        2,
        "unchanged fig-photo must keep v2 version: {chain_v3}"
    );

    // 4. Finished print.document rejects a rough part!
    let rough_part_in_fin: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "brief": {
            "title": "Bad rough child",
            "summary": "Should refuse rough part in finished work.",
            "sections": [
                {
                    "id": "s1",
                    "title": "Sec",
                    "textPart": {
                        "role": "prose",
                        "rough": true,
                        "brief": { "topic": "x" }
                    }
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:15:00.000Z[UTC]"
    }))
    .unwrap();
    let err = cgs::kit::run(
        &print,
        &rough_part_in_fin,
        &world.env_with_parts(&rough_part_in_fin, &door, &parts),
    )
    .unwrap_err();
    assert_eq!(err.code, Code::Invalid);

    // 5. Contracting a finished report.document (`sourceReport`) imports its chapters cleanly.
    let rep_order = make_order(
        KIND_PRINT,
        json!({
            "title": "Typeset Report Print Edition",
            "summary": "Imports sections from contracted report.document.",
            "sourceReport": {
                "role": "base-report",
                "brief": { "topic": "Telemetry", "revisionTag": "rep-v1" }
            },
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let rep_out = cgs::kit::run(
        &print,
        &rep_order,
        &world.env_with_parts(&rep_order, &door, &parts),
    )
    .unwrap();
    assert_eq!(rep_out.state, OrderState::Made);
    let rep_info = world
        .store
        .info(
            rep_out.creations[0].creation,
            VersionQuery::Version(rep_out.creations[0].version),
        )
        .unwrap();
    let rep_pdf = world
        .store
        .read_blob(&rep_info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let rep_txt = String::from_utf8_lossy(&rep_pdf);
    assert!(rep_txt.contains("Executive Summary"));
    assert!(rep_txt.contains("rep-v1"));
}

#[test]
fn rough_part_exchange_optional_missing_and_inputs() {
    use cgs::noun::Input;

    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-extra");
    let parts: LocalParts = build_parts_host_with::<StandInPartGen>(&world.root, false, None);
    let print = Print::new();

    // 1. Rough whole with 3 rough parts, then exchange ONE rough part leaving others at v1.
    let rough_brief = |chart_tag: &str| {
        json!({
            "title": "Rough Whole",
            "summary": "Exchanges rough parts individually.",
            "sections": [{
                "id": "overview",
                "title": "Overview",
                "textPart": { "role": "prose-overview", "brief": { "revisionTag": "r1" } },
                "figures": [
                    { "id": "chart-1", "caption": "Chart", "graphicPart": { "role": "fig-chart", "kind": "graphic.chart", "brief": { "revisionTag": chart_tag } } },
                    { "id": "photo-1", "caption": "Photo", "imagePart": { "role": "fig-photo", "brief": { "revisionTag": "p1" } } }
                ]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        })
    };
    let r1: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "work": "rough-exchange",
        "rough": true,
        "brief": rough_brief("c1"),
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out1 = cgs::kit::run(&print, &r1, &world.env_with_parts(&r1, &door, &parts)).unwrap();
    assert_eq!(out1.state, OrderState::Made);
    let v1 = out1.creations[0];

    let r2: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "revises": { "creation": v1.creation, "version": v1.version },
        "part": "fig-chart",
        "rough": true,
        "brief": rough_brief("c2"),
        "requestedAt": "2027-01-04T09:02:00.000Z[UTC]"
    }))
    .unwrap();
    let r2_captured = std::sync::Arc::new(std::sync::Mutex::new(None));
    let r2_tools = capture_tools(std::sync::Arc::clone(&r2_captured));
    let mut r2_env = world.env_with_parts(&r2, &door, &parts);
    r2_env.tools = Some(&r2_tools);
    let out2 = cgs::kit::run(&print, &r2, &r2_env).unwrap();
    assert_eq!(out2.state, OrderState::Made);
    assert!(out2.rough);
    let chain_r2: toml::Table = std::fs::read_to_string(
        world
            .root
            .join("store/works/rough-exchange/versions/2/chain.toml"),
    )
    .unwrap()
    .parse()
    .unwrap();
    let used2 = chain_r2["works_used"].as_array().unwrap();
    let ver2 = |role: &str| {
        used2
            .iter()
            .find(|w| w.get("role").and_then(toml::Value::as_str) == Some(role))
            .and_then(|w| w.get("version"))
            .and_then(toml::Value::as_integer)
            .unwrap()
    };
    assert_eq!(ver2("fig-chart"), 2);
    assert_eq!(ver2("prose-overview"), 1);
    assert_eq!(ver2("fig-photo"), 1);

    // Verify PrintPlan recorded part marks (`frame` / `canvas` / `paragraph`) and `# Subhead Kept` heading was preserved.
    let plan2 = r2_captured.lock().unwrap().clone().expect("plan2 captured");
    assert!(
        plan2
            .parts
            .iter()
            .any(|p| p.marks.iter().any(|m| m.id == "frame"))
    );
    assert!(
        serde_json::to_string(&plan2.pages)
            .unwrap()
            .contains("Subhead Kept"),
        "split_paragraphs must preserve # heading lines from text.passage"
    );

    // 2. Parent `rough: true` refuses child `rough: false`.
    let bad_rough_child: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "rough": true,
        "brief": {
            "title": "Bad Child",
            "summary": "Rough parent cannot force non-rough child",
            "sections": [{ "id": "s1", "title": "Sec", "textPart": { "role": "prose", "rough": false } }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:05:00.000Z[UTC]"
    }))
    .unwrap();
    let err = cgs::kit::run(
        &print,
        &bad_rough_child,
        &world.env_with_parts(&bad_rough_child, &door, &parts),
    )
    .unwrap_err();
    assert_eq!(err.code, Code::Invalid);

    // 3. `optional: true` failing part succeeds.
    let parts_fail_diag = build_parts_host(&world.root, true);
    let opt_order = make_order(
        KIND_PRINT,
        json!({
            "title": "Optional Figure Test",
            "summary": "Missing optional graphic.diagram still builds print.document.",
            "sections": [{
                "id": "s1",
                "title": "Section One",
                "paragraphs": ["Primary paragraph remains present cleanly even without optional diagram."],
                "figures": [{
                    "id": "opt-diag",
                    "caption": "Optional Diagram",
                    "graphicPart": {
                        "role": "diag-opt",
                        "kind": "graphic.diagram",
                        "brief": { "diagram": "flow" },
                        "optional": true
                    }
                }]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let opt_out = cgs::kit::run(
        &print,
        &opt_order,
        &world.env_with_parts(&opt_order, &door, &parts_fail_diag),
    )
    .unwrap();
    assert_eq!(opt_out.state, OrderState::Made);

    // 4. `inputRole` and `sourceReportInput` with preamble, ###, table, and ![...](...) figure.
    let rep_gen = StandInPartGen {
        letter: "r",
        kind: "report.document",
        role: "document",
        media_type: "text/markdown",
        mark_id: "chapter",
        bytes: b"Introductory preamble text.\n\n# Chapter One\n\nBody paragraph.\n\n| Metric | Value |\n| --- | --- |\n| Flux | 12000 |\n\n### Subsection Three\n\n![Valve diagram](assets/valve.png)\n".to_vec(),
    };
    let rep_stub_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "report.document",
        "brief": { "topic": "stub" },
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let rep_made =
        cgs::kit::run(&rep_gen, &rep_stub_ord, &world.env(&rep_stub_ord, &door)).unwrap();

    let sec_gen = StandInPartGen {
        letter: "t",
        kind: "text.passage",
        role: "text",
        media_type: "text/plain",
        mark_id: "paragraph",
        bytes: b"# Extra Heading\n\nExtra section prose.\n".to_vec(),
    };
    let sec_stub_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "text.passage",
        "brief": { "topic": "stub" },
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let sec_made =
        cgs::kit::run(&sec_gen, &sec_stub_ord, &world.env(&sec_stub_ord, &door)).unwrap();

    let mut inp_order = make_order(
        KIND_PRINT,
        json!({
            "title": "Markdown Input Test",
            "summary": "Parses preamble, subheadings, tables, and markdown figures.",
            "sourceReportInput": "rep-md",
            "sections": [{
                "id": "append",
                "title": "Appendix",
                "inputRole": "sec-txt"
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    inp_order.work = Some("md-input-work".to_owned());
    inp_order.inputs = vec![
        Input::Creation {
            role: "rep-md".to_owned(),
            creation: rep_made.creations[0].creation,
            version: rep_made.creations[0].version,
        },
        Input::Creation {
            role: "sec-txt".to_owned(),
            creation: sec_made.creations[0].creation,
            version: sec_made.creations[0].version,
        },
    ];
    let inp_captured = std::sync::Arc::new(std::sync::Mutex::new(None));
    let inp_tools = capture_tools(std::sync::Arc::clone(&inp_captured));
    let mut inp_env = world.env_with_parts(&inp_order, &door, &parts);
    inp_env.tools = Some(&inp_tools);
    let inp_out = cgs::kit::run(&print, &inp_order, &inp_env).unwrap();
    assert_eq!(inp_out.state, OrderState::Made);
    let inp_plan = inp_captured
        .lock()
        .unwrap()
        .clone()
        .expect("inp_plan captured");
    let plan_dump = serde_json::to_string(&inp_plan.pages).unwrap();
    assert!(
        plan_dump.contains("Introductory preamble text"),
        "missing preamble"
    );
    assert!(
        plan_dump.contains("Subsection Three"),
        "missing ### heading"
    );
    assert!(plan_dump.contains("Flux"), "missing markdown table");
    assert!(
        plan_dump.contains("Valve diagram"),
        "missing markdown figure"
    );
    let inp_chain = std::fs::read_to_string(
        world
            .root
            .join("store/works/md-input-work/versions/1/chain.toml"),
    )
    .unwrap();
    assert!(
        inp_chain.contains("figure:report-fig-1"),
        "expected figure:report-fig-1 mark in chain.toml: {inp_chain}"
    );

    // 5. Image part 16:9 pixels determine figure aspect ratio (not normalized 0..1000 frame coords).
    let aspect_cap = std::sync::Arc::new(std::sync::Mutex::new(None));
    let aspect_tools = capture_tools(std::sync::Arc::clone(&aspect_cap));
    let aspect_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "rough": true,
        "brief": {
            "title": "16:9 Photo Frame Test",
            "summary": "Checks descriptor pixels drive image.picture figure aspect ratio.",
            "sections": [{
                "id": "s1",
                "title": "Photo",
                "paragraphs": ["Intro."],
                "figures": [{
                    "id": "wide-photo",
                    "caption": "Wide shot",
                    "imagePart": { "role": "fig-photo", "brief": { "subject": "hall" } }
                }]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:10:00.000Z[UTC]"
    }))
    .unwrap();
    let mut aspect_env = world.env_with_parts(&aspect_ord, &door, &parts);
    aspect_env.tools = Some(&aspect_tools);
    let aspect_out = cgs::kit::run(&print, &aspect_ord, &aspect_env).unwrap();
    assert_eq!(
        aspect_out.state,
        OrderState::Made,
        "{:?}",
        aspect_out.reasons
    );
    let aspect_plan = aspect_cap.lock().unwrap().clone().expect("aspect plan");
    let fig_dims = aspect_plan
        .pages
        .iter()
        .flat_map(|pg| pg.blocks.iter())
        .find_map(|b| match b {
            cgsp::plan::PlannedBlock::Figure {
                figure_id,
                width_mm,
                height_mm,
                ..
            } if figure_id == "wide-photo" => Some((*width_mm, *height_mm)),
            _ => None,
        })
        .expect("wide-photo figure block");
    let expected_16_9_h = fig_dims.0 / (16.0 / 9.0);
    assert!(
        (fig_dims.1 - expected_16_9_h).abs() < 1.0,
        "expected exact 16:9 height ~{expected_16_9_h:.1} mm, got {}x{}",
        fig_dims.0,
        fig_dims.1
    );

    // 6. Traversal in Markdown ![...](...) image link refuses upfront with Code::Invalid.
    let trav_gen = StandInPartGen {
        letter: "r",
        kind: "report.document",
        role: "document",
        media_type: "text/markdown",
        mark_id: "chapter",
        bytes: b"# Leak\n\n![leak](../../../../etc/passwd)\n".to_vec(),
    };
    let trav_stub: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "report.document",
        "brief": { "topic": "stub" },
        "requestedAt": "2027-01-04T09:12:00.000Z[UTC]"
    }))
    .unwrap();
    let trav_made = cgs::kit::run(&trav_gen, &trav_stub, &world.env(&trav_stub, &door)).unwrap();
    let mut trav_ord = make_order(
        KIND_PRINT,
        json!({
            "title": "Traversal Guard",
            "summary": "Rejects traversal paths in markdown figures.",
            "sourceReportInput": "rep-trav",
            "sections": [{ "id": "s1", "title": "S1", "paragraphs": ["ok"] }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    trav_ord.inputs = vec![Input::Creation {
        role: "rep-trav".to_owned(),
        creation: trav_made.creations[0].creation,
        version: trav_made.creations[0].version,
    }];
    let trav_err = cgs::kit::run(
        &print,
        &trav_ord,
        &world.env_with_parts(&trav_ord, &door, &parts),
    )
    .unwrap_err();
    assert_eq!(trav_err.code, cgs::Code::Invalid, "{}", trav_err.reason);

    // 7. Rough child part inside finished order with paid sibling must refuse BEFORE paid child runs.
    let paid_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    struct CountingImageGen(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl Generator for CountingImageGen {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "i".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: "image.picture".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![MarkDecl::new("frame", MarkKind::Place)],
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
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "picture".to_owned(),
                    bytes: vec![137, 80, 78, 71, 13, 10, 26, 10],
                    media_type: "image/png".to_owned(),
                    pixels: Some(cgs::noun::Pixels {
                        width: 800,
                        height: 600,
                    }),
                    duration_ms: None,
                }],
                alt: BTreeMap::from([("en".to_owned(), "counted".to_owned())]),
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
                marks: vec![Mark {
                    id: "frame".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![0, 0, 1000, 1000]),
                    length: None,
                    words: None,
                }],
            })
        }
    }
    let parts_counted = build_parts_host_with(
        &world.root,
        false,
        Some((
            "counted",
            CountingImageGen(std::sync::Arc::clone(&paid_calls)),
        )),
    );
    let mix_id = OrderId::mint().unwrap();
    let mix_yes = cgs::spend::record(
        &world.store,
        &world.sink,
        &cgs::cal::convention::agent::Context {
            actor: cgs::cal::convention::envelope::Actor::rule("cgs.p.test"),
            cause: cgs::cal::convention::envelope::Cause::Outside(
                cgs::cal::convention::external::External::new("test", "cgsp", "approve").unwrap(),
            ),
            run: None,
            key: cgs::cal::convention::agent::IdempotencyKey::new(&format!("k-appr-{mix_id}"))
                .unwrap(),
        },
        "p",
        cgs::spend::NewApproval {
            from: cgs::spend::From::Owner(cgs::spend::Said {
                words: "approve up to 1.00 USD for print".to_owned(),
                source: cgs::spend::Source {
                    session: "sess".to_owned(),
                    message: "0b8f8a52-6a0e-4c4e-9d0a-000000000009".to_owned(),
                    form: cgs::spend::SaidAs::User,
                    at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
                },
            }),
            order: Some(mix_id),
            ceiling: cgs::noun::Money {
                amount: cgs::noun::Amount::parse("1.00").unwrap(),
                currency: "USD".to_owned(),
            },
            model: None,
        },
    )
    .unwrap();
    let approvals = cgs::spend::StoreApprovals(&world.store);
    let mix_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": mix_id,
        "kind": KIND_PRINT,
        "rough": false,
        "approval": mix_yes.id,
        "limits": { "costLimit": { "amount": "1.00", "currency": "USD" } },
        "brief": {
            "title": "Early Rough Guard",
            "summary": "Refuses rough child inside finished order before paid sibling spends.",
            "sections": [
                {
                    "id": "s1",
                    "title": "One",
                    "paragraphs": ["Image wrapper."],
                    "figures": [{
                        "id": "p1",
                        "caption": "Paid",
                        "imagePart": {
                            "role": "paid-pic",
                            "share": { "amount": "0.25", "currency": "USD" },
                            "brief": { "subject": "y" }
                        }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Two",
                    "textPart": { "role": "prose", "rough": true, "brief": { "topic": "x" } }
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:15:00.000Z[UTC]"
    }))
    .unwrap();
    let mut mix_env = world.env_with_parts(&mix_ord, &door, &parts_counted);
    mix_env.approvals = &approvals;
    let mix_err = cgs::kit::run(&print, &mix_ord, &mix_env).unwrap_err();
    assert_eq!(mix_err.code, cgs::Code::Invalid, "{}", mix_err.reason);
    assert_eq!(
        paid_calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "paid sibling must not run when rough child violates finished order"
    );

    // 8. Missing `inputRole` and static empty non-optional section refuse BEFORE contracting/spending on paid parts.
    let bad_inp_id = OrderId::mint().unwrap();
    let bad_inp_yes = cgs::spend::record(
        &world.store,
        &world.sink,
        &cgs::cal::convention::agent::Context {
            actor: cgs::cal::convention::envelope::Actor::rule("cgs.p.test"),
            cause: cgs::cal::convention::envelope::Cause::Outside(
                cgs::cal::convention::external::External::new("test", "cgsp", "approve").unwrap(),
            ),
            run: None,
            key: cgs::cal::convention::agent::IdempotencyKey::new(&format!("k-appr-{bad_inp_id}"))
                .unwrap(),
        },
        "p",
        cgs::spend::NewApproval {
            from: cgs::spend::From::Owner(cgs::spend::Said {
                words: "approve up to 1.00 USD for print".to_owned(),
                source: cgs::spend::Source {
                    session: "sess".to_owned(),
                    message: "0b8f8a52-6a0e-4c4e-9d0a-000000000010".to_owned(),
                    form: cgs::spend::SaidAs::User,
                    at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
                },
            }),
            order: Some(bad_inp_id),
            ceiling: cgs::noun::Money {
                amount: cgs::noun::Amount::parse("1.00").unwrap(),
                currency: "USD".to_owned(),
            },
            model: None,
        },
    )
    .unwrap();
    let bad_inp_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": bad_inp_id,
        "kind": KIND_PRINT,
        "rough": false,
        "approval": bad_inp_yes.id,
        "limits": { "costLimit": { "amount": "1.00", "currency": "USD" } },
        "brief": {
            "title": "Pre-Order Input Guard",
            "summary": "Typo in section inputRole must refuse before paid sibling runs.",
            "sections": [
                {
                    "id": "s1",
                    "title": "Paid Figure",
                    "paragraphs": ["Image."],
                    "figures": [{
                        "id": "p1",
                        "caption": "Paid",
                        "imagePart": {
                            "role": "paid-pic",
                            "share": { "amount": "0.25", "currency": "USD" },
                            "brief": { "subject": "y" }
                        }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Typo Input",
                    "inputRole": "nonexistent-role"
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:20:00.000Z[UTC]"
    }))
    .unwrap();
    let mut bad_inp_env = world.env_with_parts(&bad_inp_ord, &door, &parts_counted);
    bad_inp_env.approvals = &approvals;
    let bad_inp_err = cgs::kit::run(&print, &bad_inp_ord, &bad_inp_env).unwrap_err();
    assert_eq!(
        bad_inp_err.code,
        cgs::Code::Invalid,
        "{}",
        bad_inp_err.reason
    );
    assert_eq!(
        paid_calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "paid sibling must not run when section inputRole is missing"
    );

    // 9. Multi-output report.document creation carries companion `valve.png` with 16:9 pixels -> Figure gets assetPath and aspect.
    struct MultiOutReportGen;
    impl Generator for MultiOutReportGen {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "r".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: "report.document".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![MarkDecl::new("chapter", MarkKind::Place)],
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
                outputs: vec![
                    MadeOutput {
                        role: "document".to_owned(),
                        bytes:
                            b"# Report\n\nSee valve figure.\n\n![Valve diagram](assets/valve.png)\n"
                                .to_vec(),
                        media_type: "text/markdown".to_owned(),
                        pixels: None,
                        duration_ms: None,
                    },
                    MadeOutput {
                        role: "valve.png".to_owned(),
                        bytes: vec![137, 80, 78, 71, 13, 10, 26, 10],
                        media_type: "image/png".to_owned(),
                        pixels: Some(cgs::noun::Pixels {
                            width: 1920,
                            height: 1080,
                        }),
                        duration_ms: None,
                    },
                ],
                alt: BTreeMap::from([("en".to_owned(), "multi-output report".to_owned())]),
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
                marks: vec![Mark {
                    id: "chapter".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Text("ok".to_owned()),
                    length: Some(1),
                    words: None,
                }],
            })
        }
    }
    let multi_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "report.document",
        "brief": { "topic": "companion" },
        "requestedAt": "2027-01-04T09:25:00.000Z[UTC]"
    }))
    .unwrap();
    let multi_made = cgs::kit::run(
        &MultiOutReportGen,
        &multi_ord,
        &world.env(&multi_ord, &door),
    )
    .unwrap();
    let mut comp_ord = make_order(
        KIND_PRINT,
        json!({
            "title": "Companion Input Asset",
            "summary": "Multi-blob input stages companion image and resolves 16:9 pixels.",
            "sourceReportInput": "rep-bundle",
            "sections": [{ "id": "s1", "title": "Appendix", "paragraphs": ["Tail."] }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    comp_ord.inputs = vec![Input::Creation {
        role: "rep-bundle".to_owned(),
        creation: multi_made.creations[0].creation,
        version: multi_made.creations[0].version,
    }];
    let comp_cap = std::sync::Arc::new(std::sync::Mutex::new(None));
    let comp_tools = capture_tools(std::sync::Arc::clone(&comp_cap));
    let mut comp_env = world.env_with_parts(&comp_ord, &door, &parts);
    comp_env.tools = Some(&comp_tools);
    let comp_out = cgs::kit::run(&Print::new(), &comp_ord, &comp_env).unwrap();
    assert_eq!(comp_out.state, OrderState::Made, "{:?}", comp_out.reasons);
    let comp_plan = comp_cap.lock().unwrap().clone().unwrap();
    let valve_fig = comp_plan
        .pages
        .iter()
        .flat_map(|pg| pg.blocks.iter())
        .find_map(|b| match b {
            cgsp::plan::PlannedBlock::Figure {
                caption,
                asset_path,
                width_mm,
                height_mm,
                ..
            } if caption.contains("Valve") => Some((asset_path.clone(), *width_mm, *height_mm)),
            _ => None,
        })
        .expect("companion Valve figure");
    assert!(
        valve_fig
            .0
            .as_deref()
            .is_some_and(|p| p.starts_with("inputs/") && p.ends_with(".png")),
        "expected staged companion asset path, got {:?}",
        valve_fig.0
    );
    let exp_h = valve_fig.1 / (16.0 / 9.0);
    assert!(
        (valve_fig.2 - exp_h).abs() < 1.0,
        "expected 16:9 companion height ~{exp_h:.1} mm, got {}x{}",
        valve_fig.1,
        valve_fig.2
    );
}

#[test]
fn graphic_markup_forwards_input_picture_and_validates_missing_input() {
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-markup-fwd");

    #[derive(Clone, Copy)]
    struct MarkupPartGen;
    impl Generator for MarkupPartGen {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "g".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: "graphic.markup".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![MarkDecl::new("canvas", MarkKind::Place)],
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
        fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
            let expect_role = make
                .order
                .brief
                .get("picture")
                .and_then(|v| v.as_str())
                .unwrap_or("picture");
            let pic = make
                .inputs
                .get(expect_role)
                .and_then(|v| v.first())
                .ok_or_else(|| {
                    cgs::Refusal::invalid(format!(
                        "graphic.markup expected {expect_role:?} input forwarded by parent"
                    ))
                })?;
            assert!(!pic.bytes.is_empty());
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "svg".to_owned(),
                    bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect x="10" y="10" width="80" height="80" fill="#1D4ED8"/></svg>"##.to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: None,
                    duration_ms: None,
                }],
                alt: BTreeMap::from([("en".to_owned(), "markup".to_owned())]),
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
                marks: vec![Mark {
                    id: "canvas".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![0, 0, 1000, 1000]),
                    length: Some(1),
                    words: None,
                }],
            })
        }
    }

    let shared_g_store = world.root.join("st-g-shared");
    let mut parts = LocalParts::new()
        .route(
            "graphic.diagram",
            world.root.join("cgsg-diag"),
            shared_g_store.clone(),
            StandInPartGen {
                letter: "g",
                kind: "graphic.diagram",
                role: "svg",
                mark_id: "canvas",
                bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><rect width="120" height="80" fill="#1D4ED8"/></svg>"##.to_vec(),
                media_type: "image/svg+xml",
            },
        )
        .route(
            "graphic.markup",
            world.root.join("cgsg-mk"),
            shared_g_store,
            MarkupPartGen,
        );
    for (idx, (need, mark)) in [
        ("text.passage", "paragraph"),
        ("image.picture", "frame"),
        ("graphic.chart", "canvas"),
        ("graphic.icon", "canvas"),
        ("graphic.card", "canvas"),
        ("report.document", "chapter"),
    ]
    .iter()
    .enumerate()
    {
        parts = parts.route(
            *need,
            world.root.join(format!("p-{idx}")),
            world.root.join(format!("st-p-{idx}")),
            StandInPartGen {
                letter: "x",
                kind: need,
                role: "out",
                mark_id: mark,
                bytes: b"stub".to_vec(),
                media_type: "text/plain",
            },
        );
    }

    // 1. Sibling graphic.diagram + dependent graphic.markup in shared graphic store passes cleanly.
    let ord = make_order(
        "print.document",
        json!({
            "title": "Markup Part Test",
            "summary": "Tests graphic.diagram -> graphic.markup input forwarding.",
            "sections": [{
                "id": "s1",
                "title": "Bay markup",
                "figures": [
                    {
                        "id": "base-diag",
                        "caption": "Base intake diagram.",
                        "graphicPart": {
                            "role": "bay-diag",
                            "kind": "graphic.diagram",
                            "brief": { "title": "Intake bay" }
                        }
                    },
                    {
                        "id": "marked-diag",
                        "caption": "Annotated intake diagram.",
                        "graphicPart": {
                            "role": "bay-markup",
                            "kind": "graphic.markup",
                            "inputPart": "bay-diag",
                            "brief": {
                                "picture": "base",
                                "items": [{ "type": "frame", "id": "f1", "x": 100, "y": 100, "width": 500, "height": 500 }]
                            }
                        }
                    }
                ]
            }],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    let out = cgs::kit::run(
        &Print::new(),
        &ord,
        &world.env_with_parts(&ord, &door, &parts),
    )
    .unwrap();
    assert_eq!(out.state, OrderState::Made, "{:?}", out.reasons);

    // 2. Cross-store imagePart -> graphic.markup refuses upfront as Code::Invalid before batch 1 runs.
    let cross_ord = make_order(
        "print.document",
        json!({
            "title": "Cross-store Markup Refusal",
            "summary": "Tests cross-store imagePart inputPart rejection.",
            "sections": [{
                "id": "s1",
                "title": "Bad cross-store",
                "figures": [
                    {
                        "id": "base-photo",
                        "caption": "Intake photo.",
                        "imagePart": {
                            "role": "bay-photo",
                            "brief": { "title": "Intake bay" }
                        }
                    },
                    {
                        "id": "marked-photo",
                        "caption": "Annotated photo.",
                        "graphicPart": {
                            "role": "bay-markup",
                            "kind": "graphic.markup",
                            "inputPart": "bay-photo",
                            "brief": {
                                "picture": "base",
                                "items": [{ "type": "frame", "id": "f1", "x": 100, "y": 100, "width": 500, "height": 500 }]
                            }
                        }
                    }
                ]
            }],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    let cross_err = cgs::kit::run(
        &Print::new(),
        &cross_ord,
        &world.env_with_parts(&cross_ord, &door, &parts),
    )
    .unwrap_err();
    assert_eq!(cross_err.code, Code::Invalid);
}

#[test]
fn self_chained_input_part_and_two_batch_share_overflow_refuse_before_paid_parts() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountedPaidImage(Arc<AtomicUsize>);
    impl Generator for CountedPaidImage {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "i".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: "image.picture".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![MarkDecl::new("frame", MarkKind::Place)],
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
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "picture".to_owned(),
                    bytes: vec![0x89, b'P', b'N', b'G'],
                    media_type: "image/png".to_owned(),
                    pixels: Some(cgs::noun::Pixels {
                        width: 64,
                        height: 48,
                    }),
                    duration_ms: None,
                }],
                alt: BTreeMap::from([("en".to_owned(), "bay".to_owned())]),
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
                marks: vec![Mark {
                    id: "frame".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![0, 0, 1000, 1000]),
                    length: Some(1),
                    words: None,
                }],
            })
        }
    }

    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("parts-wave-share-guard");
    let paid_calls = Arc::new(AtomicUsize::new(0));
    let shared_g_store = world.root.join("st-g-guard");
    let mut parts = LocalParts::new()
        .route(
            "image.picture",
            world.root.join("cgsi-cnt"),
            world.root.join("st-i-cnt"),
            CountedPaidImage(Arc::clone(&paid_calls)),
        )
        .route(
            "graphic.diagram",
            world.root.join("cgsg-diag2"),
            shared_g_store.clone(),
            StandInPartGen {
                letter: "g",
                kind: "graphic.diagram",
                role: "svg",
                mark_id: "canvas",
                bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><rect width="120" height="80" fill="#1D4ED8"/></svg>"##.to_vec(),
                media_type: "image/svg+xml",
            },
        )
        .route(
            "graphic.markup",
            world.root.join("cgsg-mk2"),
            shared_g_store,
            StandInPartGen {
                letter: "g",
                kind: "graphic.markup",
                role: "svg",
                mark_id: "canvas",
                bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80"><rect width="120" height="80" fill="#1D4ED8"/></svg>"##.to_vec(),
                media_type: "image/svg+xml",
            },
        );
    for (idx, (need, mark)) in [
        ("text.passage", "paragraph"),
        ("graphic.chart", "canvas"),
        ("graphic.icon", "canvas"),
        ("graphic.card", "canvas"),
        ("report.document", "chapter"),
    ]
    .iter()
    .enumerate()
    {
        parts = parts.route(
            *need,
            world.root.join(format!("pg-{idx}")),
            world.root.join(format!("st-pg-{idx}")),
            StandInPartGen {
                letter: "x",
                kind: need,
                role: "out",
                mark_id: mark,
                bytes: b"stub".to_vec(),
                media_type: "text/plain",
            },
        );
    }

    let make_approved = |oid: OrderId| {
        cgs::spend::record(
            &world.store,
            &world.sink,
            &cgs::cal::convention::agent::Context {
                actor: cgs::cal::convention::envelope::Actor::rule("cgs.p.test"),
                cause: cgs::cal::convention::envelope::Cause::Outside(
                    cgs::cal::convention::external::External::new("test", "cgsp", "approve")
                        .unwrap(),
                ),
                run: None,
                key: cgs::cal::convention::agent::IdempotencyKey::new(&format!("k-appr-{oid}"))
                    .unwrap(),
            },
            "p",
            cgs::spend::NewApproval {
                from: cgs::spend::From::Owner(cgs::spend::Said {
                    words: "approve up to 1.00 USD".to_owned(),
                    source: cgs::spend::Source {
                        session: "sess".to_owned(),
                        message: oid.to_string(),
                        form: cgs::spend::SaidAs::User,
                        at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z")
                            .unwrap(),
                    },
                }),
                ceiling: serde_json::from_value(json!({ "amount": "1.00", "currency": "USD" }))
                    .unwrap(),
                order: Some(oid),
                model: None,
            },
        )
        .unwrap()
    };
    let approvals = cgs::spend::StoreApprovals(&world.store);

    // 1. Self-referencing inputPart (`mk1 -> mk1`) refuses Code::Invalid before batch 1 paid imagePart runs.
    let self_oid = OrderId::mint().unwrap();
    let self_app = make_approved(self_oid);
    let mut self_ord = make_order(
        "print.document",
        json!({
            "title": "Self-referencing markup",
            "summary": "Must refuse Code::Invalid before paid imagePart runs.",
            "sections": [{
                "id": "s1",
                "title": "Self cycle",
                "figures": [
                    {
                        "id": "paid-pic",
                        "caption": "Bay photo.",
                        "imagePart": {
                            "role": "bay-photo",
                            "share": { "amount": "0.25", "currency": "USD" },
                            "brief": { "title": "Bay" }
                        }
                    },
                    {
                        "id": "self-mk",
                        "caption": "Self markup.",
                        "graphicPart": {
                            "role": "mk1",
                            "kind": "graphic.markup",
                            "inputPart": "mk1",
                            "brief": { "items": [{ "type": "frame", "id": "f1", "x": 10, "y": 10, "width": 50, "height": 50 }] }
                        }
                    }
                ]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    self_ord.order = self_oid;
    self_ord.approval = Some(self_app.id);
    self_ord.limits.cost_limit =
        serde_json::from_value(json!({ "amount": "1.00", "currency": "USD" })).unwrap();
    let mut env1 = world.env_with_parts(&self_ord, &door, &parts);
    env1.approvals = &approvals;
    let err1 = cgs::kit::run(&Print::new(), &self_ord, &env1).unwrap_err();
    assert_eq!(err1.code, Code::Invalid);
    assert_eq!(paid_calls.load(Ordering::SeqCst), 0);

    // 2. Chained inputPart (`mk2 -> mk1 -> diag`) refuses Code::Invalid before batch 1 paid imagePart runs.
    let chain_oid = OrderId::mint().unwrap();
    let chain_app = make_approved(chain_oid);
    let mut chain_ord = make_order(
        "print.document",
        json!({
            "title": "Chained markup",
            "summary": "Chained batch-2 inputPart must refuse Code::Invalid before paid imagePart runs.",
            "sections": [{
                "id": "s1",
                "title": "Chained",
                "figures": [
                    {
                        "id": "paid-pic",
                        "caption": "Bay photo.",
                        "imagePart": {
                            "role": "bay-photo",
                            "share": { "amount": "0.25", "currency": "USD" },
                            "brief": { "title": "Bay" }
                        }
                    },
                    {
                        "id": "base-diag",
                        "caption": "Diagram.",
                        "graphicPart": {
                            "role": "diag",
                            "kind": "graphic.diagram",
                            "brief": { "title": "Loop" }
                        }
                    },
                    {
                        "id": "mk1",
                        "caption": "First markup.",
                        "graphicPart": {
                            "role": "mk1",
                            "kind": "graphic.markup",
                            "inputPart": "diag",
                            "brief": { "items": [{ "type": "frame", "id": "f1", "x": 10, "y": 10, "width": 50, "height": 50 }] }
                        }
                    },
                    {
                        "id": "mk2",
                        "caption": "Chained second markup.",
                        "graphicPart": {
                            "role": "mk2",
                            "kind": "graphic.markup",
                            "inputPart": "mk1",
                            "brief": { "items": [{ "type": "frame", "id": "f2", "x": 20, "y": 20, "width": 50, "height": 50 }] }
                        }
                    }
                ]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    chain_ord.order = chain_oid;
    chain_ord.approval = Some(chain_app.id);
    chain_ord.limits.cost_limit =
        serde_json::from_value(json!({ "amount": "1.00", "currency": "USD" })).unwrap();
    let mut env2 = world.env_with_parts(&chain_ord, &door, &parts);
    env2.approvals = &approvals;
    let err2 = cgs::kit::run(&Print::new(), &chain_ord, &env2).unwrap_err();
    assert_eq!(err2.code, Code::Invalid);
    assert_eq!(paid_calls.load(Ordering::SeqCst), 0);

    // 3. Combined batch 1 + batch 2 shares exceeding order costLimit (0.40 + 0.20 > 0.50) refuse before batch 1 runs.
    let cap_oid = OrderId::mint().unwrap();
    let cap_app = make_approved(cap_oid);
    let mut cap_ord = make_order(
        "print.document",
        json!({
            "title": "Two-batch share cap",
            "summary": "Combined batch 1 + batch 2 share overflow must refuse before batch 1 runs.",
            "sections": [{
                "id": "s1",
                "title": "Share overflow",
                "figures": [
                    {
                        "id": "paid-pic",
                        "caption": "Bay photo.",
                        "imagePart": {
                            "role": "bay-photo",
                            "share": { "amount": "0.40", "currency": "USD" },
                            "brief": { "title": "Bay" }
                        }
                    },
                    {
                        "id": "base-diag",
                        "caption": "Diagram.",
                        "graphicPart": {
                            "role": "diag",
                            "kind": "graphic.diagram",
                            "brief": { "title": "Loop" }
                        }
                    },
                    {
                        "id": "mk1",
                        "caption": "Markup.",
                        "graphicPart": {
                            "role": "mk1",
                            "kind": "graphic.markup",
                            "inputPart": "diag",
                            "share": { "amount": "0.20", "currency": "USD" },
                            "brief": { "items": [{ "type": "frame", "id": "f1", "x": 10, "y": 10, "width": 50, "height": 50 }] }
                        }
                    }
                ]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    cap_ord.order = cap_oid;
    cap_ord.approval = Some(cap_app.id);
    cap_ord.limits.cost_limit =
        serde_json::from_value(json!({ "amount": "0.50", "currency": "USD" })).unwrap();
    let mut env3 = world.env_with_parts(&cap_ord, &door, &parts);
    env3.approvals = &approvals;
    let err3 = cgs::kit::run(&Print::new(), &cap_ord, &env3).unwrap_err();
    assert_eq!(err3.code, Code::NeedsApproval);
    assert_eq!(paid_calls.load(Ordering::SeqCst), 0);
}
