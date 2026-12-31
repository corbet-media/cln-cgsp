use std::collections::BTreeSet;

use cgs::descriptions::Uses;
use cgsp::brief::{KIND_PRINT, PrintBrief, schema_for};
use cgsp::generator::Print;
use serde_json::{Map, Value, json};

#[test]
fn uses_toml_parses_and_matches_cds_forms_contract() {
    let text = include_str!("../../uses.toml");
    let uses = Uses::from_toml(text).expect("uses.toml must parse cleanly");
    assert_eq!(uses.contract, 1);
    let expected: BTreeSet<&str> = [
        "page", "brand", "look", "outline", "graphic", "image", "tone",
    ]
    .into_iter()
    .collect();
    let actual: BTreeSet<&str> = uses.category.keys().map(String::as_str).collect();
    assert_eq!(actual, expected);
    assert!(
        uses.category["page"].len() == 41,
        "expected 41 followed cdsp fields in uses.toml, got {}",
        uses.category["page"].len()
    );
}

#[test]
fn print_brief_collects_all_faults_and_rejects_unknown_fields() {
    let schema = schema_for(KIND_PRINT).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();

    let empty = Map::new();
    let err = PrintBrief::from_map(&empty, false).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid);

    let mut bad_obj = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "   ",
        "summary": "",
        "sections": [
            {
                "id": "",
                "title": " ",
                "paragraphs": [""],
                "figures": [
                    { "id": "", "caption": "" }
                ],
                "tables": [
                    { "id": "t1", "headers": ["A", "B"], "rows": [["only-one"]] }
                ]
            }
        ],
        "rights": {
            "holder": "",
            "license": "",
            "territories": [],
            "audience": ""
        }
    }))
    .unwrap();
    let err = PrintBrief::from_map(&bad_obj, false).unwrap_err();
    assert!(err.reason.contains("title:"), "{}", err.reason);
    assert!(err.reason.contains("summary:"), "{}", err.reason);
    assert!(err.reason.contains("rights.holder:"), "{}", err.reason);
    assert!(err.reason.contains("rights.territories:"), "{}", err.reason);
    assert!(err.reason.contains("sections[0].id:"), "{}", err.reason);
    assert!(
        err.reason.contains("sections[0].figures[0].id:"),
        "{}",
        err.reason
    );
    assert!(
        err.reason.contains("sections[0].tables[0].rows[0]:"),
        "{}",
        err.reason
    );

    bad_obj.insert("unexpectedField".to_owned(), json!(123));
    let unknown_err = PrintBrief::from_map(&bad_obj, false).unwrap_err();
    assert_eq!(unknown_err.code, cgs::Code::Invalid);
    assert!(unknown_err.reason.contains("unknown field"));

    // Rough brief allows empty sections
    let rough_val = json!({
        "title": "Rough print skeleton",
        "summary": "Page geometry check before prose arrives.",
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    });
    assert!(validator.validate(&rough_val).is_ok());
    let rough_map = rough_val.as_object().unwrap().clone();
    assert!(PrintBrief::from_map(&rough_map, true).is_ok());
    assert!(PrintBrief::from_map(&rough_map, false).is_err());

    // Invalid part role containing `/` is caught upfront in PrintBrief::from_map.
    let bad_role_map = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Bad Role",
        "summary": "Role with slash must refuse upfront.",
        "sections": [{
            "id": "s1",
            "title": "One",
            "textPart": { "role": "bad/role" }
        }],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let role_err = PrintBrief::from_map(&bad_role_map, false).unwrap_err();
    assert_eq!(role_err.code, cgs::Code::Invalid);
    assert!(
        role_err.reason.contains("without slashes"),
        "{}",
        role_err.reason
    );

    // Invalid graphicPart.kind and unsupported BriefShare currency fail upfront in PrintBrief::from_map.
    let bad_kind_share = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Bad Kind and Share",
        "summary": "Unknown graphic kind and EUR share must both refuse upfront.",
        "sections": [{
            "id": "s1",
            "title": "One",
            "textPart": {
                "role": "prose",
                "share": { "amount": "0.50", "currency": "EUR" }
            },
            "figures": [{
                "id": "f1",
                "caption": "Fig",
                "graphicPart": {
                    "role": "fig",
                    "kind": "graphic.bogus"
                }
            }]
        }],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let ks_err = PrintBrief::from_map(&bad_kind_share, false).unwrap_err();
    assert_eq!(ks_err.code, cgs::Code::Invalid);
    assert!(
        ks_err.reason.contains("graphic.bogus") && ks_err.reason.contains("share.currency"),
        "{}",
        ks_err.reason
    );
}

#[test]
fn invalid_alt_language_tag_refuses_before_paid_parts() {
    use cgs::Code;
    use cgs::door::FileDoor;
    use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
    use cgs::noun::{By, Declaration, Determinism, KindDecl, MarkDecl, MarkKind, Rights, Styles};
    use cgs::parts::LocalParts;
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let bad_alt = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Bad Alt Language",
        "summary": "Underscore locale tag must refuse before any part spends.",
        "alt": { "english_uk": "Pump bay" },
        "sections": [{
            "id": "s1",
            "title": "Bay view",
            "paragraphs": ["Context prose."]
        }],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let alt_err = PrintBrief::from_map(&bad_alt, false).unwrap_err();
    assert_eq!(alt_err.code, Code::Invalid);
    assert!(
        alt_err.reason.contains("alt.english_uk"),
        "{}",
        alt_err.reason
    );

    struct CountingPart {
        calls: Arc<AtomicUsize>,
        kind: &'static str,
    }
    impl Generator for CountingPart {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "i".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: self.kind.to_owned(),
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
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "picture".to_owned(),
                    bytes: vec![0x89, b'P', b'N', b'G'],
                    media_type: "image/png".to_owned(),
                    pixels: Some(cgs::noun::Pixels {
                        width: 64,
                        height: 64,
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
                marks: Vec::new(),
            })
        }
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let world = crate::common::World::new("bad-alt-no-spend");
    let mut parts = LocalParts::new().route(
        "image.picture",
        world.root.join("cgsi"),
        world.root.join("st-i"),
        CountingPart {
            calls: Arc::clone(&calls),
            kind: "image.picture",
        },
    );
    for (idx, need) in [
        "text.passage",
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "report.document",
    ]
    .iter()
    .enumerate()
    {
        parts = parts.route(
            *need,
            world.root.join(format!("stub-{idx}")),
            world.root.join(format!("st-stub-{idx}")),
            CountingPart {
                calls: Arc::clone(&calls),
                kind: need,
            },
        );
    }
    let mut ord = crate::common::make_order(
        KIND_PRINT,
        json!({
            "title": "Paid Order Bad Alt",
            "summary": "Invalid brief.alt must refuse before paid imagePart runs.",
            "alt": { "english_uk": "Pump bay" },
            "sections": [{
                "id": "s1",
                "title": "Bay view",
                "figures": [{
                    "id": "f1",
                    "caption": "Bay",
                    "imagePart": {
                        "role": "bay",
                        "share": { "amount": "0.25", "currency": "USD" },
                        "brief": { "title": "Bay" }
                    }
                }]
            }],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    let appr = cgs::spend::record(
        &world.store,
        &world.sink,
        &cgs::cal::convention::agent::Context {
            actor: cgs::cal::convention::envelope::Actor::rule("cgs.p.test"),
            cause: cgs::cal::convention::envelope::Cause::Outside(
                cgs::cal::convention::external::External::new("test", "cgsp", "approve").unwrap(),
            ),
            run: None,
            key: cgs::cal::convention::agent::IdempotencyKey::new("k-appr-bad-alt").unwrap(),
        },
        "p",
        cgs::spend::NewApproval {
            from: cgs::spend::From::Owner(cgs::spend::Said {
                words: "approve up to 1.00 USD".to_owned(),
                source: cgs::spend::Source {
                    session: "sess".to_owned(),
                    message: "0b8f8a52-6a0e-4c4e-9d0a-000000000010".to_owned(),
                    form: cgs::spend::SaidAs::User,
                    at: cgs::cal::convention::time::Instant::parse("2027-01-04T09:00:00Z").unwrap(),
                },
            }),
            ceiling: serde_json::from_value(json!({ "amount": "1.00", "currency": "USD" }))
                .unwrap(),
            order: Some(ord.order),
            model: None,
        },
    )
    .unwrap();
    ord.approval = Some(appr.id);
    ord.limits.cost_limit =
        serde_json::from_value(json!({ "amount": "1.00", "currency": "USD" })).unwrap();
    let approvals = cgs::spend::StoreApprovals(&world.store);
    let door = FileDoor::new(std::path::Path::new("tests/it/fixtures/door.json").to_path_buf());
    let tools = crate::common::stand_in_tools();
    let mut env = world.env_with_parts(&ord, &door, &parts);
    env.tools = Some(&tools);
    env.approvals = &approvals;
    let err = cgs::kit::run(&Print::new(), &ord, &env).unwrap_err();
    assert_eq!(err.code, Code::Invalid);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "paid part must not run");
}

#[test]
fn graphic_markup_requires_input_part_and_rejects_input_role() {
    // 1. graphic.markup without inputPart refuses upfront even when brief.picture is present.
    let no_part_map = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Markup without inputPart",
        "summary": "brief.picture alone must not bypass missing inputPart.",
        "sections": [{
            "id": "s1",
            "title": "One",
            "figures": [{
                "id": "f1",
                "caption": "Marked figure",
                "graphicPart": {
                    "role": "mk",
                    "kind": "graphic.markup",
                    "brief": {
                        "picture": "foo",
                        "items": [{ "type": "frame", "id": "f1", "x": 10, "y": 10, "width": 50, "height": 50 }]
                    }
                }
            }]
        }],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    let no_part_err = PrintBrief::from_map(&no_part_map, false).unwrap_err();
    assert_eq!(no_part_err.code, cgs::Code::Invalid);
    assert!(
        no_part_err.reason.contains("inputPart"),
        "{}",
        no_part_err.reason
    );

    // 2. Removed graphicPart.inputRole is rejected by deny_unknown_fields.
    let with_input_role = serde_json::from_value::<Map<String, Value>>(json!({
        "title": "Markup with removed inputRole",
        "summary": "Cross-store graphicPart.inputRole must fail deserialization.",
        "sections": [{
            "id": "s1",
            "title": "One",
            "figures": [{
                "id": "f1",
                "caption": "Marked figure",
                "graphicPart": {
                    "role": "mk",
                    "kind": "graphic.markup",
                    "inputRole": "photo",
                    "brief": { "items": [{ "type": "frame", "id": "f1", "x": 10, "y": 10, "width": 50, "height": 50 }] }
                }
            }]
        }],
        "rights": {
            "holder": "House",
            "license": "CC-BY-4.0",
            "territories": ["001"],
            "audience": "general"
        }
    }))
    .unwrap();
    assert_eq!(
        PrintBrief::from_map(&with_input_role, false)
            .unwrap_err()
            .code,
        cgs::Code::Invalid
    );
}
