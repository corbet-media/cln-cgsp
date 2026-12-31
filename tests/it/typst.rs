use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use cgs::Code;
use cgs::door::FileDoor;
use cgs::kit::{Check, Generator, Made, MadeOutput, Make};
use cgs::noun::{By, Declaration, Determinism, Input, KindDecl, Order, OrderId, Rights, Styles};
use cgs::store::{OrderState, Store as _, VersionQuery};
use cgs::tools::{CliTools, ToolBuilt, ToolFacts, ToolSpec, ToolsPort};
use cgsp::generator::Print;
use cgsp::pdf::{ParsedPdf, parse_pdf};
use cgsp::plan::PrintPlan;
use serde_json::{Map, Value, json};

use crate::common::{World, make_order, temp_dir};

type CapturedRun = std::sync::Arc<std::sync::Mutex<Option<(PrintPlan, Vec<u8>)>>>;

struct InspectTools {
    inner: CliTools,
    last: CapturedRun,
}

impl ToolsPort for InspectTools {
    fn facts_raw(&self, tool: &str, spec: Option<&ToolSpec>) -> cgs::Result<ToolFacts> {
        self.inner.facts_raw(tool, spec)
    }

    fn build_raw(
        &self,
        tool: &str,
        spec: Option<&ToolSpec>,
        plan_val: &Value,
        work_dir: &Path,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> cgs::Result<ToolBuilt> {
        let built = self.inner.build_raw(tool, spec, plan_val, work_dir, stop)?;
        if let Ok(plan) = serde_json::from_value::<PrintPlan>(plan_val.clone())
            && let Ok(res) = built.parse_result::<cgsp::plan::ToolResult>()
            && let Ok(pdf_bytes) = built.read_file(&res.pdf_path)
        {
            *self.last.lock().unwrap() = Some((plan, pdf_bytes));
        }
        Ok(built)
    }
}

fn format_last_pdf(last: &std::sync::Mutex<Option<(PrintPlan, Vec<u8>)>>) -> String {
    let Some((plan, pdf_bytes)) = last.lock().unwrap().clone() else {
        return "no engine output captured".to_owned();
    };
    let mut diag = format!(
        "pages_planned={} design_page={}\n",
        plan.pages.len(),
        plan.design["page"]
    );
    match parse_pdf(&pdf_bytes) {
        Ok(p) => {
            for pg in &p.pages {
                let trim = pg.effective_trim();
                diag.push_str(&format!(
                    "page {} readable={} trim={:.2}x{:.2} fonts={:?}\n",
                    pg.page_number,
                    pg.stream_readable,
                    trim.width_mm(),
                    trim.height_mm(),
                    pg.fonts
                ));
                for sp in &pg.text_spans {
                    let x = (sp.x_pt - trim.x0) / cgsp::plan::PT_PER_MM;
                    let y = trim.height_mm() - (sp.y_pt - trim.y0) / cgsp::plan::PT_PER_MM;
                    diag.push_str(&format!(
                        "  p{} span x={x:.2} y_top={y:.2} pt={:.2} {:?}\n",
                        pg.page_number, sp.font_pt, sp.text
                    ));
                }
            }
        }
        Err(e) => diag.push_str(&format!("parse_pdf err: {e}\n")),
    }
    diag
}

struct AssetGen {
    kind: &'static str,
    role: &'static str,
    media_type: &'static str,
    bytes: Vec<u8>,
}

impl Generator for AssetGen {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "t".to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: false,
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
                role: self.role.to_owned(),
                bytes: self.bytes.clone(),
                media_type: self.media_type.to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            alt: BTreeMap::from([("en".to_owned(), "fixture".to_owned())]),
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

fn store_blob_input(
    world: &World,
    door: &FileDoor,
    role: &str,
    media_type: &'static str,
    bytes: Vec<u8>,
) -> Input {
    let asset_gen = AssetGen {
        kind: "text.passage",
        role: "asset",
        media_type,
        bytes,
    };
    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "text.passage",
        "brief": { "topic": role },
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let made = cgs::kit::run(&asset_gen, &ord, &world.env(&ord, door)).unwrap();
    Input::Creation {
        role: role.to_owned(),
        creation: made.creations[0].creation,
        version: made.creations[0].version,
    }
}

fn bundle_with_entries(
    entries_by_cat: BTreeMap<&str, Vec<(&str, Value)>>,
    label: &str,
) -> FileDoor {
    let mut bundle: Value =
        serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
    for (cat, fields) in entries_by_cat {
        let piece = match cat {
            "page" => "cdsp",
            "look" => "cdsl",
            "brand" => "cdsb",
            "outline" => "cdso",
            "graphic" => "cdsg",
            "image" => "cdsi",
            "tone" => "cdst",
            other => other,
        };
        let field_arr: Vec<Value> = fields
            .into_iter()
            .map(|(id, value)| json!({ "id": id, "value": value, "about": "", "level": "entry" }))
            .collect();
        bundle["entries"][cat] = json!({
            "piece": piece,
            "commit": "2222222222222222222222222222222222222222",
            "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "asked": format!("test-{cat}"),
            "resolved": format!("test-{cat}"),
            "about": format!("test {cat} entry"),
            "state": "agreed",
            "fields": field_arr,
        });
    }
    let path = temp_dir(label).join("bundle.json");
    std::fs::write(&path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    crate::common::file_door(path)
}

fn typst_tools() -> CliTools {
    let bin = Path::new(env!("CARGO_BIN_EXE_cgsp-typst"));
    assert!(
        bin.is_file(),
        "missing built sibling engine cgsp-typst at {}",
        bin.display()
    );
    CliTools::new().with_letter("p").with_program("typst", bin)
}

fn minimal_valid_png() -> Vec<u8> {
    // 1x1 RGBA PNG encoded cleanly in pure bytes (CRC valid).
    vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, b'I',
        b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ]
}

fn assert_real_typst_pdf_basics(
    pdf_bytes: &[u8],
    expected_pages: Option<usize>,
    expected_text_in_order: &[&str],
) -> ParsedPdf {
    cgsp::pdf::validate_xref(pdf_bytes).expect("typst PDF must have valid xref/startxref");
    if let Ok(qpdf) = Command::new("qpdf").arg("--version").output()
        && qpdf.status.success()
    {
        let chk_dir = temp_dir("qpdf-chk");
        let chk_pdf = chk_dir.join("out.pdf");
        std::fs::write(&chk_pdf, pdf_bytes).unwrap();
        let res = Command::new("qpdf")
            .arg("--check")
            .arg(&chk_pdf)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&chk_dir);
        assert!(
            res.status.success(),
            "qpdf --check failed: {}{}",
            String::from_utf8_lossy(&res.stdout),
            String::from_utf8_lossy(&res.stderr)
        );
    }

    let parsed = parse_pdf(pdf_bytes).expect("typst PDF must parse cleanly");
    assert_eq!(parsed.version, "1.7", "expected deterministic PDF 1.7");
    assert!(parsed.has_tags, "expected Tagged PDF /StructTreeRoot");
    assert!(parsed.lang.is_some(), "expected catalog /Lang");
    assert!(
        parsed.fonts_embedded,
        "expected every font in Typst PDF to be embedded (/FontFile*)"
    );
    assert!(
        !parsed.pages.is_empty(),
        "expected at least one rendered PDF page"
    );
    if let Some(exp) = expected_pages {
        assert_eq!(parsed.pages.len(), exp, "rendered page count mismatch");
    }
    let mut combined_text = String::new();
    for pg in &parsed.pages {
        assert!(
            pg.stream_readable,
            "page {} content stream must be readable",
            pg.page_number
        );
        for sp in &pg.text_spans {
            combined_text.push_str(&sp.text);
            combined_text.push('\n');
        }
    }
    let mut cursor = 0usize;
    for frag in expected_text_in_order {
        let pos = combined_text[cursor..].find(frag).unwrap_or_else(|| {
            panic!(
                "expected text fragment {frag:?} in reading order after byte {cursor}, got:\n{combined_text}"
            )
        });
        cursor += pos + frag.len();
    }
    parsed
}

#[test]
fn typst_missing_runtime_tool_fails_with_one_clear_sentence() {
    let bin = env!("CARGO_BIN_EXE_cgsp-typst");
    let out = Command::new(bin)
        .env("TYPST_BIN", "/nonexistent/typst")
        .arg("facts")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let msg = String::from_utf8_lossy(&out.stderr);
    assert!(
        msg.contains("typst") && msg.contains("nix shell nixpkgs#typst"),
        "expected clear missing-typst refusal naming install command, got: {msg}"
    );
}

#[test]
fn typst_discovers_sibling_adapter_when_cgsp_engine_unset() {
    let cgsp_bin = Path::new(env!("CARGO_BIN_EXE_cgsp"));
    let typst_adapter = Path::new(env!("CARGO_BIN_EXE_cgsp-typst"));
    assert_eq!(
        cgsp_bin.parent(),
        typst_adapter.parent(),
        "cgsp and cgsp-typst binaries must sit in the same target folder"
    );

    let work = temp_dir("sibling-discovery");
    let store = work.join("store");
    let dummy_part = work.join("dummy-part.py");
    std::fs::write(
        &dummy_part,
        r##"#!/usr/bin/env python3
import json, sys
if sys.argv[1] == "declaration":
    print(json.dumps({
        "contract": 1, "letter": "t", "version": "0.1.0",
        "kinds": [
            {"kind": k, "brief": {"type": "object"}, "styles": [], "presets": {}, "determinism": "repeatable", "needs": [], "marks": [], "rough": True}
            for k in ["text.passage", "image.picture", "graphic.chart", "graphic.diagram", "graphic.icon", "graphic.card", "graphic.markup", "report.document"]
        ],
        "checks": []
    }))
"##,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dummy_part, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let routes_path = work.join("routes.json");
    let route_entries: Vec<Value> = [
        "text.passage",
        "image.picture",
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "report.document",
    ]
    .iter()
    .enumerate()
    .map(|(i, k)| {
        let st = work.join(format!("pstore-{i}"));
        std::fs::create_dir_all(&st).unwrap();
        json!({"kind": k, "program": dummy_part, "store": st})
    })
    .collect();
    std::fs::write(&routes_path, serde_json::to_vec(&route_entries).unwrap()).unwrap();

    let run = Command::new(cgsp_bin)
        .env_remove("CGSP_TOOL_TYPST")
        .env_remove("CGSP_ENGINE")
        .args([
            "run",
            "--order",
            "orders/01-a4-technical-brief.json",
            "--store",
            store.to_str().unwrap(),
            "--door",
            crate::common::saved_door().to_str().unwrap(),
            "--routes",
            routes_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let summary: Value = serde_json::from_slice(&run.stdout).unwrap_or_else(|_| {
        panic!(
            "non-JSON stdout from cgsp run (exit={:?}): stdout={} stderr={}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        )
    });
    assert!(
        run.status.success(),
        "expected cgsp run with unset CGSP_TOOL_TYPST/CGSP_ENGINE to discover sibling cgsp-typst, status={:?}, stdout={summary}, stderr={}",
        run.status.code(),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(summary["state"], "made", "{summary}");
}

#[test]
fn typst_renders_all_orders_to_verified_store_works() {
    let mut files: Vec<_> = std::fs::read_dir(Path::new("orders"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let tools = typst_tools();

    let mut seen_doc_kinds = BTreeSet::new();
    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        let ord: Order = serde_json::from_slice(&bytes).unwrap();
        if let Some(dk) = ord.brief.get("documentKind").and_then(|v| v.as_str()) {
            seen_doc_kinds.insert(dk.to_owned());
        }
        let world = World::new(&format!("typst-{name}"));
        let last = std::sync::Arc::new(std::sync::Mutex::new(None));
        let insp = InspectTools {
            inner: tools.clone(),
            last: std::sync::Arc::clone(&last),
        };
        let mut env = world.env(&ord, &door);
        env.tools = Some(&insp);
        let outcome = cgs::kit::run(&Print::new(), &ord, &env)
            .unwrap_or_else(|e| panic!("{name} kit refused: {e}"));
        if outcome.state != OrderState::Made {
            panic!(
                "{name}: unexpected non-Made state; reasons={:?}\n{}",
                outcome.reasons,
                format_last_pdf(&last)
            );
        }

        let created = outcome.creations[0];
        let info = world
            .store
            .info(created.creation, VersionQuery::Version(created.version))
            .unwrap();
        let pdf_bytes = world
            .store
            .read_blob(&info.outputs[0].descriptor.digest, 0, None)
            .unwrap();
        let title = ord.brief["title"].as_str().unwrap();
        let planned_pages = last.lock().unwrap().as_ref().map(|(p, _)| p.pages.len());
        let parsed = assert_real_typst_pdf_basics(&pdf_bytes, planned_pages, &[title]);
        if name == "04-formal-confirmation-letter" {
            assert!(
                parsed.page_labels.iter().any(|l| l.contains(":D:")),
                "04 letter with page-of-total must emit decimal /PageLabels, got {:?}",
                parsed.page_labels
            );
        }
        assert!(
            !parsed.bookmarks.is_empty(),
            "{name}: expected /Outlines bookmarks in real Typst PDF"
        );
    }

    for kind in ["book", "report", "article", "letter", "manual", "brief"] {
        assert!(
            seen_doc_kinds.contains(kind),
            "expected orders/ to exercise documentKind {kind:?}"
        );
    }
}

#[test]
fn typst_determinism_identical_bytes_across_tz_epoch_and_readonly_concurrent_plan() {
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let ord: Order =
        serde_json::from_slice(&std::fs::read("orders/02-a5-book-chapter-facing.json").unwrap())
            .unwrap();
    let insp = InspectTools {
        inner: typst_tools(),
        last: std::sync::Arc::new(std::sync::Mutex::new(None)),
    };
    let last_ref = std::sync::Arc::clone(&insp.last);
    let w_cap = World::new("det-cap");
    let mut w_cap_env = w_cap.env(&ord, &door);
    w_cap_env.tools = Some(&insp);
    let ok = cgs::kit::run(&Print::new(), &ord, &w_cap_env).unwrap();
    assert_eq!(ok.state, OrderState::Made, "{:?}", ok.reasons);
    let (mut plan, _) = last_ref.lock().unwrap().clone().unwrap();
    plan.inputs.clear();

    // Prepare one shared, read-only plan directory and build concurrently under different TZ / SOURCE_DATE_EPOCH.
    let shared = temp_dir("det-ro");
    let fonts_dir = shared.join("fonts");
    std::fs::create_dir_all(&fonts_dir).unwrap();
    for (name, bytes) in [
        ("NotoSans-Regular.ttf", cgs_testfonts::SANS_REGULAR),
        ("NotoSans-Bold.ttf", cgs_testfonts::SANS_BOLD),
        ("NotoSansMono-Regular.ttf", cgs_testfonts::MONO_REGULAR),
    ] {
        std::fs::write(fonts_dir.join(name), bytes).unwrap();
    }
    let plan_path = shared.join("plan.json");
    std::fs::write(&plan_path, serde_json::to_vec(&plan).unwrap()).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o555)).unwrap();
    }

    let out1 = temp_dir("det-out-1");
    let out2 = temp_dir("det-out-2");
    let bin = env!("CARGO_BIN_EXE_cgsp-typst");
    let c1 = Command::new(bin)
        .env("TZ", "America/New_York")
        .env("SOURCE_DATE_EPOCH", "1700000000")
        .args([
            "build",
            "--plan",
            plan_path.to_str().unwrap(),
            "--out",
            out1.to_str().unwrap(),
        ])
        .spawn()
        .unwrap();
    let c2 = Command::new(bin)
        .env("TZ", "Asia/Tokyo")
        .env("SOURCE_DATE_EPOCH", "1800000000")
        .args([
            "build",
            "--plan",
            plan_path.to_str().unwrap(),
            "--out",
            out2.to_str().unwrap(),
        ])
        .spawn()
        .unwrap();
    let r1 = c1.wait_with_output().unwrap();
    let r2 = c2.wait_with_output().unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755));
    }

    assert!(
        r1.status.success(),
        "run1 failed: {}",
        String::from_utf8_lossy(&r1.stderr)
    );
    assert!(
        r2.status.success(),
        "run2 failed: {}",
        String::from_utf8_lossy(&r2.stderr)
    );
    let pdf1 = std::fs::read(out1.join("output.pdf")).unwrap();
    let pdf2 = std::fs::read(out2.join("output.pdf")).unwrap();
    assert_eq!(
        pdf1, pdf2,
        "cgsp-typst output must be byte-identical across concurrent read-only runs and different TZ/SOURCE_DATE_EPOCH"
    );
    let raw_str = String::from_utf8_lossy(&pdf1);
    assert!(
        !raw_str.contains(&shared.to_string_lossy().to_string()) && !raw_str.contains("/tmp/"),
        "rendered PDF must not leak workspace or temp paths"
    );
}

#[test]
fn typst_missing_font_refuses_before_paid_parts_and_input_only_font_loads() {
    use cgs::parts::LocalParts;
    let paid_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    struct PaidCountingPart(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl Generator for PaidCountingPart {
        fn declaration(&self) -> Declaration {
            Declaration {
                contract: cgs::CONTRACT,
                letter: "t".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![KindDecl {
                    kind: "text.passage".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: vec![cgs::noun::MarkDecl::new(
                        "paragraph",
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
        fn checks(&self) -> Vec<Box<dyn Check>> {
            Vec::new()
        }
        fn assemble(&self, _: &Make<'_>) -> cgs::Result<Made> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            panic!("paid part must not run when font or colour validation fails");
        }
    }

    // A design that lists no font at all. (A single family without a file is not this case: the
    // usual one is taken and told, see below.)
    let mut fontless: Value =
        serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
    fontless["fonts"] = json!([]);
    let fontless_path = temp_dir("font-missing-door").join("bundle.json");
    std::fs::write(&fontless_path, serde_json::to_vec(&fontless).unwrap()).unwrap();
    let door_missing = crate::common::file_door(fontless_path);
    let ord = make_order(
        "print.document",
        json!({
            "documentKind": "brief",
            "title": "Font refusal check",
            "summary": "Verify missing font refuses before contracting paid parts.",
            "sections": [{
                "id": "s1",
                "title": "Body",
                "textPart": {
                    "role": "prose",
                    "brief": { "topic": "fail-fast" }
                }
            }],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    let world_bad = World::new("font-missing");
    let mut custom_parts = LocalParts::new().route(
        "text.passage",
        world_bad.root.join("t"),
        world_bad.root.join("st-t"),
        PaidCountingPart(std::sync::Arc::clone(&paid_calls)),
    );
    for (idx, k) in [
        "image.picture",
        "graphic.chart",
        "graphic.diagram",
        "graphic.icon",
        "graphic.card",
        "graphic.markup",
        "report.document",
    ]
    .into_iter()
    .enumerate()
    {
        custom_parts = custom_parts.route(
            k,
            world_bad.root.join(format!("sib-{idx}")),
            world_bad.root.join(format!("st-sib-{idx}")),
            AssetGen {
                kind: k,
                role: "stub",
                media_type: "text/plain",
                bytes: b"stub".to_vec(),
            },
        );
    }
    let tools_bad = typst_tools();
    let mut bad_env = world_bad.env_with_parts(&ord, &door_missing, &custom_parts);
    bad_env.tools = Some(&tools_bad);
    let err = cgs::kit::run(&Print::new(), &ord, &bad_env)
        .expect_err("missing font must refuse before paid parts");
    assert_eq!(err.code, Code::Unavailable, "{err}");
    assert_eq!(paid_calls.load(std::sync::atomic::Ordering::SeqCst), 0);

    // A family that nobody holds is passed over, and said.
    let mut missing_map = BTreeMap::new();
    missing_map.insert(
        "look",
        vec![("body-face", json!(["NonExistentProprietaryFont"]))],
    );
    let door_passed = bundle_with_entries(missing_map, "font-passed-door");
    let ord_passed = make_order("print.document", crate::common::base_brief());
    let world_passed = World::new("font-passed");
    let tools_passed = typst_tools();
    let mut passed_env = world_passed.env(&ord_passed, &door_passed);
    passed_env.tools = Some(&tools_passed);
    let made = cgs::kit::run(&Print::new(), &ord_passed, &passed_env).unwrap();
    assert_eq!(made.state, OrderState::Made, "{:?}", made.reasons);
    let told: Vec<&str> = made.adjustments.iter().map(|a| a.reason.as_str()).collect();
    assert!(
        told.contains(&"NonExistentProprietaryFont has no file here; Noto Sans was taken"),
        "{told:?}"
    );

    // Reject font/woff2 inputs cleanly.
    let base_door =
        crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let mut ord_woff = make_order(
        "print.document",
        json!({
            "documentKind": "brief",
            "title": "WOFF2 check",
            "summary": "Reject woff2 font inputs.",
            "sections": [{ "id": "s1", "title": "Body", "paragraphs": ["Hi."] }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let world_woff = World::new("font-woff2");
    ord_woff.inputs = vec![store_blob_input(
        &world_woff,
        &base_door,
        "font",
        "font/woff2",
        b"wOF2dummy".to_vec(),
    )];
    let mut woff_env = world_woff.env(&ord_woff, &base_door);
    woff_env.tools = Some(&tools_bad);
    let woff_err = cgs::kit::run(&Print::new(), &ord_woff, &woff_env)
        .expect_err("font/woff2 must be refused cleanly");
    assert_eq!(woff_err.code, Code::Invalid, "{woff_err}");

    // Isolate cgsp-typst with a fonts/ directory containing ONLY Noto Sans Mono (no Noto Sans!):
    // requesting "Noto Sans" refuses, whereas requesting "Noto Sans Mono" succeeds and embeds only that.
    let insp = InspectTools {
        inner: typst_tools(),
        last: std::sync::Arc::new(std::sync::Mutex::new(None)),
    };
    let last_cap = std::sync::Arc::clone(&insp.last);
    let ord_simple = make_order(
        "print.document",
        json!({
            "documentKind": "brief",
            "title": "Input Font Only",
            "summary": "Verify strict plan fonts folder isolation.",
            "sections": [{ "id": "s1", "title": "Only Mono", "paragraphs": ["Rendered strictly from fonts folder."] }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let w_iso = World::new("font-iso");
    let mut w_iso_env = w_iso.env(&ord_simple, &base_door);
    w_iso_env.tools = Some(&insp);
    cgs::kit::run(&Print::new(), &ord_simple, &w_iso_env).unwrap();
    let (base_plan, _) = last_cap.lock().unwrap().clone().unwrap();

    let mono_only_dir = temp_dir("mono-only-plan");
    let mono_fonts = mono_only_dir.join("fonts");
    std::fs::create_dir_all(&mono_fonts).unwrap();
    std::fs::write(
        mono_fonts.join("NotoSansMono-Regular.ttf"),
        cgs_testfonts::MONO_REGULAR,
    )
    .unwrap();
    let mut mono_plan = base_plan.clone();
    mono_plan.inputs.clear();
    mono_plan.design["look"]["displayFace"] = json!(["Noto Sans Mono"]);
    mono_plan.design["look"]["bodyFace"] = json!(["Noto Sans Mono"]);
    mono_plan.design["look"]["monoFace"] = json!(["Noto Sans Mono"]);
    let mono_plan_path = mono_only_dir.join("plan.json");
    std::fs::write(&mono_plan_path, serde_json::to_vec(&mono_plan).unwrap()).unwrap();
    let out_ok = temp_dir("mono-only-out");
    let ok_res = Command::new(env!("CARGO_BIN_EXE_cgsp-typst"))
        .args([
            "build",
            "--plan",
            mono_plan_path.to_str().unwrap(),
            "--out",
            out_ok.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        ok_res.status.success(),
        "{}",
        String::from_utf8_lossy(&ok_res.stderr)
    );
    let parsed_mono = parse_pdf(&std::fs::read(out_ok.join("output.pdf")).unwrap()).unwrap();
    assert!(parsed_mono.fonts_embedded);
    assert!(
        parsed_mono.pages[0]
            .fonts
            .values()
            .all(|bf| bf.contains("NotoSansMono")),
        "expected exclusively the mono font, got {:?}",
        parsed_mono.pages[0].fonts
    );

    let mut sans_in_mono_dir = base_plan;
    sans_in_mono_dir.inputs.clear();
    let sans_plan_path = mono_only_dir.join("plan-missing-sans.json");
    std::fs::write(
        &sans_plan_path,
        serde_json::to_vec(&sans_in_mono_dir).unwrap(),
    )
    .unwrap();
    let out_fail = temp_dir("mono-missing-sans-out");
    let fail_res = Command::new(env!("CARGO_BIN_EXE_cgsp-typst"))
        .args([
            "build",
            "--plan",
            sans_plan_path.to_str().unwrap(),
            "--out",
            out_fail.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !fail_res.status.success(),
        "requesting Noto Sans when only the mono font is in fonts/ must error"
    );

    // End-to-end cgs::kit::run with a custom non-bundled font family ("Test Font") supplied solely
    // as a `font/ttf` input; stage_fonts stages it and Typst embeds TestFont in the output PDF.
    let mut custom_ttf = cgs_testfonts::SANS_REGULAR.to_vec();
    let replace_bytes = |buf: &mut Vec<u8>, from: &[u8], to: &[u8]| {
        assert_eq!(from.len(), to.len());
        let mut idx = 0;
        while idx + from.len() <= buf.len() {
            if &buf[idx..idx + from.len()] == from {
                buf[idx..idx + to.len()].copy_from_slice(to);
                idx += to.len();
            } else {
                idx += 1;
            }
        }
    };
    let utf16be = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect() };
    replace_bytes(&mut custom_ttf, b"Noto Sans", b"Test Font");
    replace_bytes(&mut custom_ttf, b"NotoSans", b"TestFont");
    replace_bytes(
        &mut custom_ttf,
        &utf16be("Noto Sans"),
        &utf16be("Test Font"),
    );
    replace_bytes(&mut custom_ttf, &utf16be("NotoSans"), &utf16be("TestFont"));

    let mut font_cats = BTreeMap::new();
    font_cats.insert(
        "look",
        vec![
            ("display-face", json!(["Test Font"])),
            ("body-face", json!(["Test Font"])),
            ("mono-face", json!(["Test Font"])),
        ],
    );
    let custom_font_door = bundle_with_entries(font_cats, "custom-input-font-door");
    let world_custom_font = World::new("custom-input-font");
    let mut ord_custom_font = ord_simple;
    ord_custom_font.inputs = vec![store_blob_input(
        &world_custom_font,
        &custom_font_door,
        "font",
        "font/ttf",
        custom_ttf,
    )];
    let custom_tools = typst_tools();
    let mut custom_env = world_custom_font.env(&ord_custom_font, &custom_font_door);
    custom_env.tools = Some(&custom_tools);
    let custom_outcome = cgs::kit::run(&Print::new(), &ord_custom_font, &custom_env).unwrap();
    assert_eq!(
        custom_outcome.state,
        OrderState::Made,
        "{:?}",
        custom_outcome.reasons
    );
    let custom_info = world_custom_font
        .store
        .info(
            custom_outcome.creations[0].creation,
            VersionQuery::Version(custom_outcome.creations[0].version),
        )
        .unwrap();
    let custom_pdf = world_custom_font
        .store
        .read_blob(&custom_info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let parsed_custom = parse_pdf(&custom_pdf).unwrap();
    assert!(parsed_custom.fonts_embedded);
    assert!(
        parsed_custom.pages[0]
            .fonts
            .values()
            .any(|bf| bf.contains("TestFont")),
        "expected staged input font TestFont embedded in PDF, got {:?}",
        parsed_custom.pages[0].fonts
    );
}

#[test]
fn typst_plan_fields_tags_lang_alt_labels_bookmarks_bleed_and_assets_verified() {
    let mut cats = BTreeMap::new();
    cats.insert(
        "page",
        vec![
            ("bleed", json!(3.0)),
            ("page-numbering", json!("roman-lower")),
            ("columns", json!(2)),
            ("column-rule", json!("double")),
            ("fold-marks", json!("din-5008-a")),
            ("notes-placement", json!("footnote")),
            ("margin-top", json!(22.0)),
            ("margin-bottom", json!(22.0)),
        ],
    );
    cats.insert(
        "look",
        vec![
            ("polarity", json!("dark")),
            ("ground", json!("#0F172A")),
            ("surface", json!("#1E293B")),
            ("surface-alt", json!("#334155")),
            ("ink", json!("#F8FAFC")),
            ("ink-muted", json!("#CBD5E1")),
            ("accent", json!("#38BDF8")),
            ("accent-ink", json!("#082F49")),
            ("border", json!("#64748B")),
            ("border-width", json!(1.5)),
            ("border-style", json!("dotted")),
            ("space-base", json!(12.0)),
            ("type-base", json!(14.0)),
        ],
    );
    cats.insert(
        "graphic",
        vec![
            ("stroke-width", json!(2.0)),
            ("dash-style", json!("dashed")),
        ],
    );
    // Deliberately set tone.language-tag to "en" so we verify order.language ("de-CH") wins.
    cats.insert("tone", vec![("language-tag", json!("en"))]);
    let door = bundle_with_entries(cats, "typst-full-door");

    let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='120' height='60'><rect width='120' height='60' fill='#1E293B'/><circle cx='60' cy='30' r='20' fill='#38BDF8'/></svg>";
    let png = minimal_valid_png();

    // Title, heading, and alt text include `"Upstream"`/`"Downstream"`/`"endobj"` substrings to
    // regress-test string-aware PDF object scanning.
    let mut ord = make_order(
        "print.document",
        json!({
            "documentKind": "report",
            "title": "Upstream stream endobj Pruefung",
            "subtitle": "Vollstaendiger Plan",
            "author": "Ingenieurbureau",
            "date": "2026-12-29",
            "reference": "PRJ-42",
            "summary": "Alle Planfelder werden geprueft.",
            "sections": [
                {
                    "id": "kap1",
                    "title": "Upstream Kapitel Eins",
                    "level": 1,
                    "paragraphs": [
                        "Erster Absatz im zweispaltigen Bericht ueber Anlagenbau, Wartung und sichere Grenzwerte fuer alle Komponenten.",
                        "Zweiter Absatz mit weiterer Beschreibung fuer Tabellen, Abbildungen, Hinweise und Fussnoten im Dokument."
                    ],
                    "figures": [
                        {
                            "id": "fig-png",
                            "caption": "Rasterbild",
                            "alt": "Downstream PNG marker",
                            "inputRole": "raster-fig",
                            "width": "column"
                        },
                        {
                            "id": "fig-svg",
                            "caption": "Vektordiagramm",
                            "alt": "Upstream vector schematic",
                            "inputRole": "vector-fig",
                            "width": "span-all"
                        }
                    ],
                    "tables": [
                        {
                            "id": "tbl-1",
                            "caption": "Messwerte",
                            "headers": ["Kanal", "Wert"],
                            "rows": [["P1", "4.2 bar"], ["P2", "3.8 bar"]]
                        }
                    ],
                    "callouts": [
                        {
                            "title": "Warnung",
                            "body": "Druck vor Oeffnung abbauen.",
                            "tone": "warning"
                        }
                    ],
                    "notes": [
                        {
                            "id": "n1",
                            "text": "Gemaess Normblatt Abschnitt 4."
                        }
                    ]
                },
                {
                    "id": "kap2",
                    "title": "Kapitel Zwei",
                    "level": 1,
                    "paragraphs": ["Zweites Kapitel fuer Seitenumbruch und Inhaltsverzeichnis."],
                    "callouts": [
                        {
                            "title": "Hinweis",
                            "body": "Akzentfarbe auf Hervorhebung.",
                            "tone": "accent"
                        }
                    ]
                }
            ],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    ord.language = Some("de-CH".to_owned());

    let world = World::new("typst-full-fields");
    ord.inputs = vec![
        store_blob_input(&world, &door, "raster-fig", "image/png", png),
        store_blob_input(&world, &door, "vector-fig", "image/svg+xml", svg.to_vec()),
    ];
    let last_plan = std::sync::Arc::new(std::sync::Mutex::new(None));
    let insp = InspectTools {
        inner: typst_tools(),
        last: std::sync::Arc::clone(&last_plan),
    };
    let mut env = world.env(&ord, &door);
    env.tools = Some(&insp);

    let outcome = cgs::kit::run(&Print::new(), &ord, &env).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}\n{}",
        outcome.reasons,
        format_last_pdf(&last_plan)
    );

    let info = world
        .store
        .info(
            outcome.creations[0].creation,
            VersionQuery::Version(outcome.creations[0].version),
        )
        .unwrap();
    let pdf_bytes = world
        .store
        .read_blob(&info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let captured_plan = last_plan.lock().unwrap().clone().unwrap().0;

    let parsed = assert_real_typst_pdf_basics(
        &pdf_bytes,
        Some(captured_plan.pages.len()),
        &[
            "Upstream stream endobj Pruefung",
            "Upstream Kapitel Eins",
            "Messwerte",
            "Warnung: Druck vor Oeffnung abbauen.",
            "[n1] Gemaess Normblatt Abschnitt 4.",
            "Kapitel Zwei",
        ],
    );
    assert_eq!(
        parsed.lang.as_deref(),
        Some("de-CH"),
        "order.language must override tone.language-tag"
    );
    assert_eq!(
        parsed.info_title.as_deref(),
        Some("Upstream stream endobj Pruefung")
    );
    assert!(
        parsed.image_xobject_count >= 1,
        "expected real /Image XObject embedded for raster-fig"
    );
    let combined_spans: String = parsed
        .pages
        .iter()
        .flat_map(|pg| pg.text_spans.iter().map(|s| s.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !combined_spans.contains("\nFigure\n") && !combined_spans.ends_with("Figure"),
        "expected real asset rendering rather than placeholder Figure box"
    );
    assert!(
        parsed
            .bookmarks
            .iter()
            .any(|b| b.contains("Upstream Kapitel Eins"))
            && parsed.bookmarks.iter().any(|b| b.contains("Kapitel Zwei")),
        "expected /Outlines bookmarks even with 'stream' in title, got {:?}",
        parsed.bookmarks
    );
    assert!(
        parsed
            .alt_texts
            .iter()
            .any(|a| a == "Downstream PNG marker")
            && parsed
                .alt_texts
                .iter()
                .any(|a| a == "Upstream vector schematic"),
        "expected figure /Alt texts in tagged structure tree, got {:?}",
        parsed.alt_texts
    );
    assert!(
        parsed.page_labels.iter().any(|l| l.contains(":r:")),
        "expected lowercase roman /PageLabels, got {:?}",
        parsed.page_labels
    );

    let p0 = &parsed.pages[0];
    let trim = p0
        .trim_box
        .as_ref()
        .expect("expected /TrimBox when bleed > 0");
    let bleed = p0
        .bleed_box
        .as_ref()
        .expect("expected /BleedBox when bleed > 0");
    assert!((trim.width_mm() - 210.0).abs() < 0.5);
    assert!((trim.height_mm() - 297.0).abs() < 0.5);
    assert!((bleed.width_mm() - 216.0).abs() < 0.5);
    assert!((bleed.height_mm() - 303.0).abs() < 0.5);

    // Every two-column body line must fit within the 82 mm left column (zero cross-alley overflow).
    for sp in &p0.text_spans {
        let x_mm = (sp.x_pt - trim.x0) / cgsp::plan::PT_PER_MM;
        if x_mm < 100.0 && sp.text.starts_with("Erster Absatz") {
            let approx_end_mm =
                x_mm + (sp.text.chars().count() as f64 * sp.font_pt * 0.52 / cgsp::plan::PT_PER_MM);
            assert!(
                approx_end_mm <= 105.0,
                "column 0 line {:?} (x={x_mm:.1}, est_end={approx_end_mm:.1}) must stay clear of gutter 105 mm",
                sp.text
            );
        }
    }

    // Verify clipped double vertical column rule stops before SpanAll figure / full-width table.
    let vlines: Vec<(f64, f64, f64)> = p0
        .lines
        .iter()
        .filter(|ln| {
            let dx = (ln.x1_pt - ln.x0_pt).abs() / cgsp::plan::PT_PER_MM;
            let dy = (ln.y1_pt - ln.y0_pt).abs() / cgsp::plan::PT_PER_MM;
            let xm = ((ln.x0_pt + ln.x1_pt) * 0.5 - trim.x0) / cgsp::plan::PT_PER_MM;
            dx < 0.5 && dy > 10.0 && (xm - 105.0).abs() < 2.0
        })
        .map(|ln| {
            let th = trim.height_mm();
            let y_top = th - (ln.y0_pt.max(ln.y1_pt) - trim.y0) / cgsp::plan::PT_PER_MM;
            let y_bot = th - (ln.y0_pt.min(ln.y1_pt) - trim.y0) / cgsp::plan::PT_PER_MM;
            (
                ((ln.x0_pt + ln.x1_pt) * 0.5 - trim.x0) / cgsp::plan::PT_PER_MM,
                y_top,
                y_bot,
            )
        })
        .collect();
    assert!(
        vlines.len() >= 2,
        "expected double vertical column rules in alley 105 mm, got {vlines:?}"
    );
    assert!(
        vlines
            .iter()
            .all(|&(_, yt, yb)| yt >= 22.0 && yb < trim.height_mm() - 40.0),
        "column rules must be clipped away from title and bottom full-width blocks, got {vlines:?}"
    );
    // Page 0 has at least 2 rects: dark background + rounded callout fill (#1E293B).
    assert!(
        p0.rects.len() >= 2,
        "expected background + rounded callout rects, got {}",
        p0.rects.len()
    );

    // Assert wired design tokens directly in rendered PDF primitives:
    // 1. `graphic.dash-style = "dashed"` + `graphic.stroke-width = 2.0` (2.0 * 0.75 * 0.65 = 0.975 pt
    //    on double column rule) using `colors.rule` (#CBD5E1).
    let rgb_near = |a: [f64; 3], hex: [u8; 3]| -> bool {
        (a[0] - hex[0] as f64 / 255.0).abs() < 0.03
            && (a[1] - hex[1] as f64 / 255.0).abs() < 0.03
            && (a[2] - hex[2] as f64 / 255.0).abs() < 0.03
    };
    assert!(
        p0.lines.iter().any(|ln| {
            rgb_near(ln.stroke_rgb, [0xCB, 0xD5, 0xE1])
                && !ln.dash.is_empty()
                && (ln.width_pt - 0.975).abs() < 0.08
        }),
        "expected dashed graphic column rule with width ~0.975 pt (#CBD5E1); lines={:?}",
        p0.lines
    );

    // 2. `look.border = #64748B`, `look.border-width = 1.5` (1.125 pt), `look.border-style = "dotted"`
    //    on page 2 table / warning callout borders.
    let p1 = parsed
        .pages
        .get(1)
        .expect("expected page 2 with table and warning callout");
    assert!(
        p1.lines.iter().any(|ln| {
            rgb_near(ln.stroke_rgb, [0x64, 0x74, 0x8B])
                && !ln.dash.is_empty()
                && (ln.width_pt - 1.125).abs() < 0.08
        }),
        "expected dotted #64748B border line with width ~1.125 pt on page 2; lines={:?}",
        p1.lines
    );

    // 3. `look.accent` (#38BDF8), `look.accent-ink` (#082F49), and `look.space-base = 12.0`
    //    (callout inset 12 * 0.75 / PT_PER_MM = 3.175 mm) on page 3 `"accent"` callout.
    let p2 = parsed
        .pages
        .get(2)
        .expect("expected page 3 for Kapitel Zwei and accent callout");
    let accent_rect = p2
        .rects
        .iter()
        .find(|r| {
            r.fill_rgb
                .is_some_and(|rgb| rgb_near(rgb, [0x38, 0xBD, 0xF8]))
        })
        .expect("expected accent callout background fill #38BDF8 on page 3");
    let accent_span = p2
        .text_spans
        .iter()
        .find(|s| s.text.contains("Hinweis") && rgb_near(s.fill_rgb, [0x08, 0x2F, 0x49]))
        .expect("expected accent callout text span rendered in look.accent-ink #082F49");
    let inset_mm = (accent_span.x_pt - accent_rect.x_pt) / cgsp::plan::PT_PER_MM;
    assert!(
        inset_mm >= 2.8,
        "expected callout inset reflecting look.space-base=12.0 (>= 2.8 mm), got {inset_mm:.2} mm"
    );
}

#[test]
fn typst_refuses_invalid_plan_fields_symlinks_and_covers_remaining_modes() {
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());

    // 1. Continuous single-page output + BCP 47 3-subtag (`zh-Hans-CN` -> `zh-CN`) + sidenotes + justify + facing.
    let mut cats = BTreeMap::new();
    cats.insert(
        "page",
        vec![
            ("format", json!("continuous")),
            ("width", json!(180.0)),
            ("notes-placement", json!("sidenote")),
            ("margin-column", json!("outer")),
            ("margin-column-width", json!(35.0)),
            ("margin-column-gap", json!(5.0)),
            ("text-alignment", json!("justify")),
            ("paragraph-signal", json!("indent")),
            ("indent-size", json!(2.0)),
        ],
    );
    cats.insert(
        "brand",
        vec![
            ("display-name", json!("Alpine Press")),
            ("slogan", json!("Measured Print")),
            ("short-name", json!("ALPINE")),
        ],
    );
    cats.insert("look", vec![("type-base", json!(14.0))]);
    cats.insert("tone", vec![("language-tag", json!("zh-Hans-CN"))]);
    let door_cont = bundle_with_entries(cats, "cont-door");
    let ord_cont = make_order(
        "print.document",
        json!({
            "documentKind": "article",
            "title": "Continuous Scroll Check",
            "summary": "Verify continuous 1-page, sidenote, justify, indent, brand, and 3-subtag BCP 47.",
            "sections": [{
                "id": "s1",
                "title": "Section One",
                "paragraphs": [
                    "First justified indented paragraph exercising continuous vertical layout without page breaks and margin column sidenotes.",
                    "Second indented paragraph confirming consistent rhythm and brand header visibility."
                ],
                "notes": [{ "id": "sn1", "text": "Margin sidenote check." }]
            }],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let w_cont = World::new("typst-cont");
    let cont_tools = typst_tools();
    let mut cont_env = w_cont.env(&ord_cont, &door_cont);
    cont_env.tools = Some(&cont_tools);
    let cont_out = cgs::kit::run(&Print::new(), &ord_cont, &cont_env).unwrap();
    assert_eq!(cont_out.state, OrderState::Made, "{:?}", cont_out.reasons);
    let cont_info = w_cont
        .store
        .info(
            cont_out.creations[0].creation,
            VersionQuery::Version(cont_out.creations[0].version),
        )
        .unwrap();
    let cont_pdf = w_cont
        .store
        .read_blob(&cont_info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let parsed_cont = assert_real_typst_pdf_basics(
        &cont_pdf,
        Some(1),
        &[
            "Continuous Scroll Check",
            "Alpine Press - Measured Print",
            "Section One",
            "[sn1] Margin sidenote",
        ],
    );
    assert_eq!(parsed_cont.lang.as_deref(), Some("zh-CN"));

    // 2. Rough skeleton PDF renders cleanly with ROUGH marker.
    let ord_rough: Order =
        serde_json::from_slice(&std::fs::read("orders/06-rough-print-skeleton.json").unwrap())
            .unwrap();
    let world_rough = World::new("typst-rough-check");
    let mut rough_env = world_rough.env(&ord_rough, &door);
    rough_env.tools = Some(&cont_tools);
    let rough_out = cgs::kit::run(&Print::new(), &ord_rough, &rough_env).unwrap();
    assert_eq!(rough_out.state, OrderState::Made, "{:?}", rough_out.reasons);
    let r_info = world_rough
        .store
        .info(
            rough_out.creations[0].creation,
            VersionQuery::Version(rough_out.creations[0].version),
        )
        .unwrap();
    let rough_pdf = world_rough
        .store
        .read_blob(&r_info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    assert_real_typst_pdf_basics(
        &rough_pdf,
        Some(2),
        &[
            "ROUGH",
            "Quarterly Fleet Audit Printout (Rough)",
            "Executive summary",
            "Audit findings",
        ],
    );

    // 3. Direct cgsp-typst contract / enum / symlink-escape refusals.
    let base_ord: Order =
        serde_json::from_slice(&std::fs::read("orders/01-a4-technical-brief.json").unwrap())
            .unwrap();
    let insp = InspectTools {
        inner: typst_tools(),
        last: std::sync::Arc::new(std::sync::Mutex::new(None)),
    };
    let last_ref = std::sync::Arc::clone(&insp.last);
    let base_world = World::new("base-cap");
    let mut base_env = base_world.env(&base_ord, &door);
    base_env.tools = Some(&insp);
    let ok = cgs::kit::run(&Print::new(), &base_ord, &base_env).unwrap();
    assert_eq!(ok.state, OrderState::Made);
    let (valid_plan, _) = last_ref.lock().unwrap().clone().unwrap();

    let run_bad_plan_with_fs =
        |suffix: &str, setup_fs: &dyn Fn(&Path), mutator: &dyn Fn(&mut PrintPlan)| -> String {
            let dir = temp_dir(suffix);
            let out_dir = dir.join("out");
            let fonts_dir = dir.join("fonts");
            std::fs::create_dir_all(&fonts_dir).unwrap();
            for (dst, src) in [
                ("NotoSans-Regular.ttf", cgs_testfonts::SANS_REGULAR),
                ("NotoSans-Bold.ttf", cgs_testfonts::SANS_BOLD),
                ("NotoSansMono-Regular.ttf", cgs_testfonts::MONO_REGULAR),
            ] {
                std::fs::write(fonts_dir.join(dst), src).unwrap();
            }
            setup_fs(&dir);
            let mut p = valid_plan.clone();
            p.inputs.clear();
            mutator(&mut p);
            let plan_path = dir.join("plan.json");
            std::fs::write(&plan_path, serde_json::to_vec(&p).unwrap()).unwrap();
            let res = Command::new(env!("CARGO_BIN_EXE_cgsp-typst"))
                .args([
                    "build",
                    "--plan",
                    plan_path.to_str().unwrap(),
                    "--out",
                    out_dir.to_str().unwrap(),
                ])
                .output()
                .unwrap();
            assert!(
                !res.status.success(),
                "{suffix}: expected cgsp-typst refusal"
            );
            String::from_utf8_lossy(&res.stderr).into_owned()
        };
    let run_bad_plan = |suffix: &str, mutator: &dyn Fn(&mut PrintPlan)| -> String {
        run_bad_plan_with_fs(suffix, &|_| {}, mutator)
    };

    assert!(run_bad_plan("bad-contract", &|p| p.contract = 99).contains("contract"));
    assert!(
        run_bad_plan("bad-kind", &|p| p.kind = "audio.track".to_owned()).contains("print.document")
    );
    assert!(run_bad_plan("empty-pages", &|p| p.pages.clear()).contains("zero pages"));
    let err_cont = run_bad_plan("bad-cont", &|p| {
        p.continuous = true;
        let second = p.pages[0].clone();
        p.pages.push(second);
    });
    assert!(err_cont.contains("continuous"), "{err_cont}");

    let err_align = run_bad_plan("bad-align", &|p| {
        p.pages[0].blocks.push(cgsp::plan::PlannedBlock::Paragraph {
            section_id: "s1".to_owned(),
            column: 0,
            lines: vec!["x".to_owned()],
            indent_mm: 0.0,
            x_mm: 20.0,
            y_mm: 40.0,
            width_mm: 50.0,
            height_mm: 5.0,
            font_pt: 10.5,
            leading_pt: 14.7,
            alignment: "diagonal".to_owned(),
            weight: 400.0,
        });
    });
    assert!(err_align.contains("alignment"), "{err_align}");

    let err_hlevel = run_bad_plan("bad-heading-level", &|p| {
        p.pages[0].blocks.push(cgsp::plan::PlannedBlock::Heading {
            section_id: "s1".to_owned(),
            level: 0,
            text: "Bad".to_owned(),
            placement: "inline-block".to_owned(),
            x_mm: 20.0,
            y_mm: 40.0,
            width_mm: 50.0,
            height_mm: 8.0,
            font_pt: 14.0,
            weight: 600.0,
            tracking_em: 0.0,
        });
    });
    assert!(err_hlevel.contains("heading level"), "{err_hlevel}");

    let err_hplace = run_bad_plan("bad-heading-place", &|p| {
        p.pages[0].blocks.push(cgsp::plan::PlannedBlock::Heading {
            section_id: "s1".to_owned(),
            level: 2,
            text: "Bad".to_owned(),
            placement: "floating".to_owned(),
            x_mm: 20.0,
            y_mm: 40.0,
            width_mm: 50.0,
            height_mm: 8.0,
            font_pt: 14.0,
            weight: 600.0,
            tracking_em: 0.0,
        });
    });
    assert!(err_hplace.contains("heading placement"), "{err_hplace}");

    // Relative `--plan plan.json` invocation from inside plan_dir (parent() == Some("")).
    {
        let rel_dir = temp_dir("rel-plan-dir");
        let fonts_dir = rel_dir.join("fonts");
        std::fs::create_dir_all(&fonts_dir).unwrap();
        for (dst, src) in [
            ("NotoSans-Regular.ttf", cgs_testfonts::SANS_REGULAR),
            ("NotoSans-Bold.ttf", cgs_testfonts::SANS_BOLD),
            ("NotoSansMono-Regular.ttf", cgs_testfonts::MONO_REGULAR),
        ] {
            std::fs::write(fonts_dir.join(dst), src).unwrap();
        }
        let mut rp = valid_plan.clone();
        rp.inputs.clear();
        std::fs::write(rel_dir.join("plan.json"), serde_json::to_vec(&rp).unwrap()).unwrap();
        let rel_res = Command::new(env!("CARGO_BIN_EXE_cgsp-typst"))
            .current_dir(&rel_dir)
            .args(["build", "--plan", "plan.json", "--out", "out"])
            .output()
            .unwrap();
        assert!(
            rel_res.status.success(),
            "relative --plan plan.json failed: {}",
            String::from_utf8_lossy(&rel_res.stderr)
        );
        assert!(rel_dir.join("out/output.pdf").is_file());
    }

    // UN M.49 numeric region tag (`es-419`) compiles cleanly without failing Typst region validation,
    // and short 2-column prose clamps vertical column rules cleanly above trailing whitespace.
    {
        let mut es_cats = BTreeMap::new();
        es_cats.insert(
            "page",
            vec![("columns", json!(2)), ("column-rule", json!("hairline"))],
        );
        let es_door = bundle_with_entries(es_cats, "es419-short-2col");
        let mut ord_es = make_order(
            "print.document",
            json!({
                "documentKind": "brief",
                "title": "Short Two-Column Note",
                "summary": "Verify es-419 compiles and short 2-column rule stops near prose end.",
                "sections": [{
                    "id": "s1",
                    "title": "Section One",
                    "paragraphs": [
                        "First short paragraph on a tall A4 sheet with enough lines to draw a bounded column rule without stretching down the page.",
                        "Second short paragraph still stopping well above the middle of the sheet so blank whitespace stays clean."
                    ]
                }],
                "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
            }),
        );
        ord_es.language = Some("es-419".to_owned());
        let w_es = World::new("typst-es419");
        let last_es = std::sync::Arc::new(std::sync::Mutex::new(None));
        let insp_es = InspectTools {
            inner: typst_tools(),
            last: std::sync::Arc::clone(&last_es),
        };
        let mut es_env = w_es.env(&ord_es, &es_door);
        es_env.tools = Some(&insp_es);
        let es_out = cgs::kit::run(&Print::new(), &ord_es, &es_env).unwrap();
        assert_eq!(
            es_out.state,
            OrderState::Made,
            "{:?}\n{}",
            es_out.reasons,
            format_last_pdf(&last_es)
        );
        let es_info = w_es
            .store
            .info(
                es_out.creations[0].creation,
                VersionQuery::Version(es_out.creations[0].version),
            )
            .unwrap();
        let es_pdf = w_es
            .store
            .read_blob(&es_info.outputs[0].descriptor.digest, 0, None)
            .unwrap();
        let parsed_es = parse_pdf(&es_pdf).unwrap();
        assert_eq!(parsed_es.lang.as_deref(), Some("es"));
        let p0 = &parsed_es.pages[0];
        let th = p0.media_box.height_mm();
        let tw = p0.media_box.width_mm();
        let col_rules: Vec<f64> = p0
            .lines
            .iter()
            .filter(|ln| {
                let dx = (ln.x1_pt - ln.x0_pt).abs() / cgsp::plan::PT_PER_MM;
                let dy = (ln.y1_pt - ln.y0_pt).abs() / cgsp::plan::PT_PER_MM;
                let xm = (ln.x0_pt + ln.x1_pt) * 0.5 / cgsp::plan::PT_PER_MM;
                dx < 0.5 && dy > 8.0 && (xm - tw * 0.5).abs() < 3.0
            })
            .map(|ln| th - ln.y0_pt.min(ln.y1_pt) / cgsp::plan::PT_PER_MM)
            .collect();
        assert!(!col_rules.is_empty(), "expected clamped 2-col rule");
        assert!(
            col_rules.iter().all(|&yb| yb < th * 0.45),
            "short 2-column rule must stop after prose instead of extending to bottom margin: yb={col_rules:?}, th={th}"
        );
    }

    let err_curdir = run_bad_plan("bad-curdir", &|p| {
        p.pages[0].blocks.push(cgsp::plan::PlannedBlock::Figure {
            figure_id: "f-cur".to_owned(),
            section_id: "s1".to_owned(),
            caption: "Cur".to_owned(),
            alt: None,
            float_width: "column".to_owned(),
            asset_path: Some("./fig.png".to_owned()),
            x_mm: 20.0,
            y_mm: 40.0,
            width_mm: 50.0,
            height_mm: 30.0,
        });
    });
    assert!(
        err_curdir.contains("`.`") || err_curdir.contains("relative"),
        "{err_curdir}"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let err_font_sym = run_bad_plan_with_fs(
            "font-symlink",
            &|dir| {
                let target = std::fs::canonicalize("Cargo.toml").unwrap();
                symlink(target, dir.join("fonts/sym.ttf")).unwrap();
            },
            &|_| {},
        );
        assert!(
            err_font_sym.contains("symbolic link") || err_font_sym.contains("symlink"),
            "{err_font_sym}"
        );

        let ext_dir = temp_dir("ext-assets-target");
        let ext_png = ext_dir.join("leak.png");
        std::fs::write(&ext_png, minimal_valid_png()).unwrap();
        let err_dir_sym = run_bad_plan_with_fs(
            "dir-symlink",
            &|dir| {
                symlink(&ext_dir, dir.join("assets")).unwrap();
            },
            &|p| {
                p.pages[0].blocks.push(cgsp::plan::PlannedBlock::Figure {
                    figure_id: "f-sym".to_owned(),
                    section_id: "s1".to_owned(),
                    caption: "Sym".to_owned(),
                    alt: None,
                    float_width: "column".to_owned(),
                    asset_path: Some("assets/leak.png".to_owned()),
                    x_mm: 20.0,
                    y_mm: 40.0,
                    width_mm: 50.0,
                    height_mm: 30.0,
                });
            },
        );
        assert!(
            err_dir_sym.contains("symbolic link") || err_dir_sym.contains("symlink"),
            "{err_dir_sym}"
        );
    }

    let err_trav = run_bad_plan("bad-trav", &|p| {
        if let Some(pg) = p.pages.first_mut() {
            pg.blocks.push(cgsp::plan::PlannedBlock::Figure {
                figure_id: "f-bad".to_owned(),
                section_id: "s1".to_owned(),
                caption: "Escape".to_owned(),
                alt: None,
                float_width: "column".to_owned(),
                asset_path: Some("../../etc/passwd".to_owned()),
                x_mm: 20.0,
                y_mm: 40.0,
                width_mm: 50.0,
                height_mm: 30.0,
            });
        }
    });
    assert!(err_trav.contains("relative"), "{err_trav}");

    // 4. Verify cover + blank verso parity + facing inner/outer + endnote appendix on real Typst PDF.
    let mut fc_cats = BTreeMap::new();
    fc_cats.insert(
        "page",
        vec![
            ("sides", json!("facing")),
            ("margin-inner", json!(28.0)),
            ("margin-outer", json!(14.0)),
            ("section-start", json!("recto")),
            ("notes-placement", json!("endnote")),
            (
                "page-types",
                json!(["cover", "opener", "body", "appendix", "blank"]),
            ),
        ],
    );
    let door_fc = bundle_with_entries(fc_cats, "facing-endnote-door");
    let ord_fc = make_order(
        "print.document",
        json!({
            "documentKind": "book",
            "title": "Facing & Endnote Book",
            "summary": "Tests cover, blank verso, mirrored margins, and appendix endnotes.",
            "sections": [
                {
                    "id": "ch1",
                    "title": "Chapter I",
                    "level": 1,
                    "paragraphs": ["Recto chapter prose."],
                    "notes": [{ "id": "en1", "text": "Endnote item one." }]
                },
                {
                    "id": "ch2",
                    "title": "Chapter II",
                    "level": 1,
                    "paragraphs": ["Second chapter prose starting on recto."]
                }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        }),
    );
    let w_fc = World::new("typst-fc");
    let fc_tools = typst_tools();
    let mut fc_env = w_fc.env(&ord_fc, &door_fc);
    fc_env.tools = Some(&fc_tools);
    let fc_out = cgs::kit::run(&Print::new(), &ord_fc, &fc_env).unwrap();
    assert_eq!(fc_out.state, OrderState::Made, "{:?}", fc_out.reasons);
    let fc_info = w_fc
        .store
        .info(
            fc_out.creations[0].creation,
            VersionQuery::Version(fc_out.creations[0].version),
        )
        .unwrap();
    let fc_pdf = w_fc
        .store
        .read_blob(&fc_info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let parsed_fc = assert_real_typst_pdf_basics(
        &fc_pdf,
        None,
        &[
            "Facing & Endnote Book",
            "Chapter I",
            "Chapter II",
            "[en1] Endnote item one.",
        ],
    );
    assert!(
        parsed_fc.pages.iter().any(|pg| pg.text_spans.is_empty()),
        "expected blank verso page for recto section-start"
    );
}

#[test]
fn invented_second_tool_and_candidates_work_without_src_knowing_names() {
    use cgs::tools::{LocalTools, ToolCatalog};

    struct TwoToolPrint(ToolCatalog);
    impl Generator for TwoToolPrint {
        fn declaration(&self) -> Declaration {
            Print::new().declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn takes_files(&self) -> bool {
            Print::new().takes_files()
        }
        fn uses(&self) -> cgs::Result<Option<cgs::descriptions::Uses>> {
            Print::new().uses()
        }
        fn tools(&self) -> cgs::Result<Option<ToolCatalog>> {
            Ok(Some(self.0.clone()))
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            Print::new().checks()
        }
        fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
            Print::new().assemble(make)
        }
    }

    let alt_toml = r#"
contract = 1
name = "mini-pdf"
version = "0.2.0"
license = "MIT"
state = "ready"
needs = []
kinds = ["print.document"]
"#;
    let catalog = ToolCatalog::from_texts(
        cgsp::generator::TOOLS_DEFAULT_TOML,
        &[
            ("typst", cgsp::generator::TYPST_TOOL_TOML),
            ("mini-pdf", alt_toml),
        ],
    )
    .unwrap();

    let invoked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let inv1 = std::sync::Arc::clone(&invoked);
    let inv2 = std::sync::Arc::clone(&invoked);
    let mut facts1 = crate::common::stand_in_facts();
    facts1.name = "typst".to_owned();
    let mut facts2 = crate::common::stand_in_facts();
    facts2.name = "mini-pdf".to_owned();

    let tools = LocalTools::new()
        .register("typst", Ok(facts1), move |plan_val, work_dir| {
            inv1.lock().unwrap().push("typst".to_owned());
            let plan: PrintPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let (pdf, marks) = crate::common::render_standin_pdf(&plan);
            crate::common::pack_tool_built(
                work_dir,
                pdf,
                cgsp::plan::PDF_MEDIA_TYPE.to_owned(),
                marks,
            )
        })
        .register("mini-pdf", Ok(facts2), move |plan_val, work_dir| {
            inv2.lock().unwrap().push("mini-pdf".to_owned());
            let plan: PrintPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let (pdf, marks) = crate::common::render_standin_pdf(&plan);
            crate::common::pack_tool_built(
                work_dir,
                pdf,
                cgsp::plan::PDF_MEDIA_TYPE.to_owned(),
                marks,
            )
        });

    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let brief = crate::common::base_brief();

    // 1. Order explicitly naming the invented second tool `"mini-pdf"`
    let w1 = World::new("second-tool-single");
    let ord1: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsp::brief::KIND_PRINT,
        "tool": "mini-pdf",
        "brief": brief,
        "requestedAt": "2026-12-28T19:30:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let mut env1 = w1.env(&ord1, &door);
    env1.tools = Some(&tools);
    let out1 = cgs::kit::run(&TwoToolPrint(catalog.clone()), &ord1, &env1).unwrap();
    assert_eq!(out1.state, OrderState::Made, "{:?}", out1.reasons);
    assert_eq!(
        out1.tool.as_ref().map(|t| t.name.as_str()),
        Some("mini-pdf")
    );
    assert_eq!(invoked.lock().unwrap().as_slice(), &["mini-pdf"]);

    // 2. Side-by-side candidates comparing both tools (`tools: ["typst", "mini-pdf"]`)
    invoked.lock().unwrap().clear();
    let w2 = World::new("second-tool-candidates");
    let ord2: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": cgsp::brief::KIND_PRINT,
        "candidates": 2,
        "tools": ["typst", "mini-pdf"],
        "pick": "person",
        "brief": crate::common::base_brief(),
        "requestedAt": "2026-12-28T19:30:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let mut env2 = w2.env(&ord2, &door);
    env2.tools = Some(&tools);
    let out2 = cgs::kit::run(&TwoToolPrint(catalog), &ord2, &env2).unwrap();
    assert_eq!(out2.state, OrderState::NeedsChoice, "{:?}", out2.reasons);
    assert_eq!(out2.candidates.len(), 2);
    let called = invoked.lock().unwrap().clone();
    assert_eq!(called.len(), 2, "{called:?}");
    assert!(called.contains(&"typst".to_owned()), "{called:?}");
    assert!(called.contains(&"mini-pdf".to_owned()), "{called:?}");
}

/// A wordmark three times as wide as high.
const LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 100"><rect width="300" height="100" fill="#1d4ed8"/></svg>"##;

/// The first order drawn with a brand of these fields, with or without a logo of its own.
fn print_for_brand(
    label: &str,
    brand: &[(&str, Value)],
    logo: bool,
) -> (cgs::kit::Outcome, PrintPlan, ParsedPdf) {
    let answer = std::fs::read("tests/it/fixtures/door.json").unwrap();
    let mut answer: Value = serde_json::from_slice(&answer).unwrap();
    let fields: Vec<Value> = brand
        .iter()
        .map(|(id, value)| json!({ "id": id, "value": value, "level": "entry", "about": "" }))
        .collect();
    answer["entries"]["brand"] = json!({
        "piece": "cdsb", "commit": "0000000", "asked": "house",
        "digest": format!("sha256:{}", "0".repeat(64)),
        "resolved": "house", "about": "A test brand.", "fields": fields
    });
    let saved = temp_dir(label).join("door.json");
    let files: &[(&str, &str, &[u8])] = if logo {
        &[("brand", "horizontal-light.svg", LOGO)]
    } else {
        &[]
    };
    cgs_testfonts::save(&saved, &answer, files).unwrap();
    let ord: Order =
        serde_json::from_slice(&std::fs::read("orders/01-a4-technical-brief.json").unwrap())
            .unwrap();
    let tools = InspectTools {
        inner: typst_tools(),
        last: CapturedRun::default(),
    };
    let world = World::new(label);
    let door = FileDoor::new(saved);
    let mut env = world.env(&ord, &door);
    env.tools = Some(&tools);
    let outcome = cgs::kit::run(&Print::new(), &ord, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome.reasons);
    let (plan, pdf) = tools.last.lock().unwrap().clone().unwrap();
    (outcome, plan, parse_pdf(&pdf).unwrap())
}

fn title_block(plan: &PrintPlan) -> (Option<&str>, Option<(f64, f64)>) {
    let mut blocks = plan.pages.iter().flat_map(|page| &page.blocks);
    blocks
        .find_map(|block| match block {
            cgsp::plan::PlannedBlock::Title {
                brand_name, logo, ..
            } => Some((
                brand_name.as_deref(),
                logo.as_ref().map(|l| (l.width_mm, l.height_mm)),
            )),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_brand_with_a_logo_shows_it_in_place_of_its_name() {
    let brand = [("display-name", json!("House Press"))];
    let (outcome, plan, pdf) = print_for_brand("logo-none", &brand, false);
    assert_eq!(title_block(&plan), (Some("House Press"), None));
    assert!(outcome.adjustments.iter().all(|a| a.category != "brand"));

    let (outcome, plan, pdf_with) = print_for_brand("logo", &brand, true);
    let (name, logo) = title_block(&plan);
    let (width, height) = logo.unwrap();
    assert_eq!(name, None);
    assert!((width / height - 3.0).abs() < 1e-9, "{width} {height}");
    assert!(outcome.adjustments.iter().all(|a| a.category != "brand"));
    // The name is the picture's alternative text, and no longer a line of the page.
    assert!(pdf_with.alt_texts.iter().any(|alt| alt == "House Press"));
    assert!(!pdf.alt_texts.iter().any(|alt| alt == "House Press"));

    // The brand's smallest height is held, until half the title block is too narrow for it.
    let larger = [
        ("display-name", json!("House Press")),
        ("min-size-mm", json!(height + 3.0)),
    ];
    let (outcome, plan, _) = print_for_brand("logo-min", &larger, true);
    assert!((title_block(&plan).1.unwrap().1 - height - 3.0).abs() < 1e-9);
    assert!(outcome.adjustments.iter().all(|a| a.category != "brand"));
    let huge = [("min-size-mm", json!(100.0))];
    let (outcome, plan, _) = print_for_brand("logo-huge", &huge, true);
    let block = plan.pages[0].body_width_mm;
    assert!((title_block(&plan).1.unwrap().0 - block / 2.0).abs() < 1e-9);
    let told = outcome
        .adjustments
        .iter()
        .find(|a| a.field == "min-size-mm");
    assert_eq!(told.unwrap().requested, "100 mm");
}
