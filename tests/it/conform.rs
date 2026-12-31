use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use cgs::middle::conform::{GeneratorRun, conform_generator};
use cgs::noun::{Order, OrderId};
use cgs::store::{OrderState, Store as _};
use cgsp::brief::{KIND_PRINT, schema_for};
use cgsp::generator::Print;
use serde_json::{Value, json};

use crate::common::{World, temp_dir};

fn run_no_txtbsy(cmd: &mut Command) -> std::process::Output {
    for _ in 0..40 {
        match cmd.output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("command failed: {e}"),
        }
    }
    cmd.output().unwrap()
}

#[test]
fn orders_validate_and_run_through_standin_engine() {
    let orders_dir = Path::new("orders");
    let mut files: Vec<_> = std::fs::read_dir(orders_dir)
        .expect("orders/ directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(
        (8..=12).contains(&files.len()),
        "expected 8..=12 orders in orders/, found {}",
        files.len()
    );

    let schema = jsonschema::validator_for(&schema_for(KIND_PRINT).unwrap()).unwrap();
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let mut seen_ids: BTreeSet<OrderId> = BTreeSet::new();

    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(path).unwrap();
        let value: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|e| panic!("{}: invalid json: {e}", path.display()));
        let ord: Order = serde_json::from_value(value.clone())
            .unwrap_or_else(|e| panic!("{}: invalid Order: {e}", path.display()));
        assert!(
            seen_ids.insert(ord.order),
            "{}: duplicate order id",
            path.display()
        );
        let brief_val = value.get("brief").expect("order brief");
        schema.validate(brief_val).unwrap();

        let world = World::new(&format!("ord-{name}"));
        let env = world.env(&ord, &door);
        let outcome = cgs::kit::run(&Print::new(), &ord, &env)
            .unwrap_or_else(|e| panic!("{}: kit refused: {e}", path.display()));
        assert_eq!(
            outcome.state,
            OrderState::Made,
            "{}: reasons={:?}",
            path.display(),
            outcome.reasons
        );
        let created = outcome.creations[0];
        let info = world
            .store
            .info(
                created.creation,
                cgs::store::VersionQuery::Version(created.version),
            )
            .unwrap();
        let roles: Vec<&str> = info.outputs.iter().map(|o| o.role.as_str()).collect();
        assert_eq!(roles, ["pdf"], "{}", path.display());

        if name == "09-letter-size-article" {
            let pdf_bytes = world
                .store
                .read_blob(&info.outputs[0].descriptor.digest, 0, None)
                .unwrap();
            let parsed = cgsp::pdf::parse_pdf(&pdf_bytes).unwrap();
            let trim = parsed.pages[0].effective_trim();
            assert!(
                (trim.width_mm() - 215.9).abs() < 0.6 && (trim.height_mm() - 279.4).abs() < 0.6,
                "order 09 must render US Letter (215.9x279.4 mm), got {:.1}x{:.1} mm",
                trim.width_mm(),
                trim.height_mm()
            );
        }
    }
}

#[test]
fn conform_generator_passes_via_standin_engine_cli_and_missing_engine_refuses() {
    let bin = env!("CARGO_BIN_EXE_cgsp");

    let schema_check = Command::new(bin)
        .args(["schema", "--check"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        schema_check.status.success(),
        "cgsp schema --check failed: {}",
        String::from_utf8_lossy(&schema_check.stderr)
    );

    let decl = Command::new(bin).arg("declaration").output().unwrap();
    assert!(decl.status.success());
    let decl_json: Value = serde_json::from_slice(&decl.stdout).unwrap();
    assert_eq!(decl_json["letter"], "p");

    // Create a minimal routes file declaring all 8 part kinds needed by print.document.
    let work = temp_dir("missing-engine-cli");
    let dummy_part = work.join("dummy-part.py");
    std::fs::write(
        &dummy_part,
        r##"#!/usr/bin/env python3
import json, sys
if sys.argv[1] == "declaration":
    print(json.dumps({
        "contract": 1,
        "letter": "t",
        "version": "0.1.0",
        "kinds": [
            {"kind": k, "brief": {"type": "object"}, "styles": [], "presets": {}, "determinism": "repeatable", "needs": [], "marks": [], "rough": True}
            for k in ["text.passage", "image.picture", "graphic.chart", "graphic.diagram", "graphic.icon", "graphic.card", "graphic.markup", "report.document"]
        ],
        "checks": []
    }))
    sys.exit(0)
sys.exit(1)
"##,
    )
    .unwrap();
    std::fs::set_permissions(&dummy_part, std::fs::Permissions::from_mode(0o755)).unwrap();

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
        let st = work.join(format!("part-store-{i}"));
        std::fs::create_dir_all(&st).unwrap();
        serde_json::json!({"kind": k, "program": dummy_part, "store": st})
    })
    .collect();
    std::fs::write(&routes_path, serde_json::to_vec(&route_entries).unwrap()).unwrap();

    // Without CGSP_TOOL_TYPST, CGSP_ENGINE, or sibling cgsp-typst beside cgsp, `cgsp run` refuses `unavailable`.
    let solo_dir = work.join("solo-bin");
    std::fs::create_dir_all(&solo_dir).unwrap();
    let solo_bin = solo_dir.join("cgsp");
    std::fs::copy(bin, &solo_bin).unwrap();
    let store = work.join("store");
    let mut cmd = Command::new(&solo_bin);
    cmd.env_remove("CGSP_TOOL_TYPST")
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
        ]);
    let run = run_no_txtbsy(&mut cmd);
    assert_eq!(run.status.code(), Some(1));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("unavailable") && combined.contains("typst"),
        "expected unavailable naming typst, got:\n{combined}"
    );

    // Conform check through solo_bin (no sibling cgsp-typst) using CGSP_ENGINE = line/engine.
    let line_engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("line/engine");
    let wrapper = work.join("cgsp-with-line-engine");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexport CGSP_ENGINE='{}'\nexec '{}' \"$@\"\n",
            line_engine.display(),
            solo_bin.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();

    let findings = conform_generator(&GeneratorRun {
        program: &wrapper,
        orders: Path::new("orders"),
        door: crate::common::saved_door(),
        pieces: None,
        clients: None,
        campaigns: None,
        routes: Some(&routes_path),
        cai: None,
        tools: Some(Path::new("tools")),
    })
    .unwrap();
    assert!(
        findings.is_empty(),
        "cgs conform --generator findings (via line/engine): {findings:#?}"
    );

    // Confirm sibling cgsp-typst path also passes conform_generator.
    let findings_sibling = conform_generator(&GeneratorRun {
        program: Path::new(bin),
        orders: Path::new("orders"),
        door: crate::common::saved_door(),
        pieces: None,
        clients: None,
        campaigns: None,
        routes: Some(&routes_path),
        cai: None,
        tools: Some(Path::new("tools")),
    })
    .unwrap();
    assert!(
        findings_sibling.is_empty(),
        "cgs conform --generator findings (via sibling cgsp-typst): {findings_sibling:#?}"
    );
}

#[test]
fn line_engine_matches_house_fonts_refuses_bad_args_and_returns_cli_forwards() {
    let bin = env!("CARGO_BIN_EXE_cgsp");
    let work = temp_dir("line-engine-direct");
    let line_engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("line/engine");

    // 1. Missing CLI arguments on line/engine return non-zero with a clean JSON refusal (no IndexError).
    let no_args = Command::new(&line_engine).output().unwrap();
    assert!(!no_args.status.success());
    let err_txt = String::from_utf8_lossy(&no_args.stderr);
    assert!(
        !err_txt.contains("IndexError") && !err_txt.contains("Traceback"),
        "line/engine crashed on missing args:\n{err_txt}"
    );
    let combined_err = format!("{}{err_txt}", String::from_utf8_lossy(&no_args.stdout));
    assert!(
        combined_err.contains("\"code\":\"invalid\"")
            || combined_err.contains("\"code\": \"invalid\""),
        "expected JSON refusal, got: {combined_err}"
    );

    // 2. Build solo cgsp (no sibling cgsp-typst) running line/engine against line/orders/03-print-graphics.json-like entry bundle ("Noto Sans").
    let solo_bin = work.join("cgsp");
    std::fs::copy(bin, &solo_bin).unwrap();
    let mut line_look_bundle: Value =
        serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
    line_look_bundle["entries"]["look"] = json!({
        "piece": "cdsl",
        "commit": "8888888888888888888888888888888888888888",
        "digest": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
        "asked": "house-light",
        "resolved": "house-light",
        "about": "house light fixture",
        "state": "agreed",
        "fields": [
            { "id": "display-face", "value": ["Noto Sans"], "about": "", "level": "entry" },
            { "id": "body-face", "value": ["Noto Sans"], "about": "", "level": "entry" },
            { "id": "mono-face", "value": ["Noto Sans Mono"], "about": "", "level": "entry" },
            { "id": "type-base", "value": 14.0, "about": "", "level": "entry" }
        ]
    });
    let door_path = work.join("door.json");
    std::fs::write(&door_path, serde_json::to_vec(&line_look_bundle).unwrap()).unwrap();
    cgs_testfonts::write(&door_path.with_extension("files")).unwrap();
    let mut routes_all: Vec<Value> = Vec::new();
    let dummy_part = work.join("dummy-part-line.py");
    std::fs::write(
        &dummy_part,
        r##"#!/usr/bin/env python3
import json, sys
if sys.argv[1] == "declaration":
    print(json.dumps({
        "contract": 1, "letter": "t", "version": "0.1.0",
        "kinds": [{"kind": k, "brief": {"type": "object"}, "styles": [], "presets": {}, "determinism": "repeatable", "needs": [], "marks": [], "rough": True}
                  for k in ["text.passage", "image.picture", "graphic.chart", "graphic.diagram", "graphic.icon", "graphic.card", "graphic.markup", "report.document"]],
        "checks": []
    }))
    sys.exit(0)
sys.exit(1)
"##,
    )
    .unwrap();
    std::fs::set_permissions(&dummy_part, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (i, k) in [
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
    {
        let st = work.join(format!("l-part-store-{i}"));
        std::fs::create_dir_all(&st).unwrap();
        routes_all.push(json!({"kind": k, "program": dummy_part, "store": st}));
    }
    let routes_path = work.join("routes.json");
    std::fs::write(&routes_path, serde_json::to_vec(&routes_all).unwrap()).unwrap();
    let ord_path = work.join("order.json");
    std::fs::write(
        &ord_path,
        serde_json::to_vec(&crate::common::make_order(
            "print.document",
            crate::common::base_brief(),
        ))
        .unwrap(),
    )
    .unwrap();
    let store = work.join("store");
    let mut run_cmd = Command::new(&solo_bin);
    run_cmd.env("CGSP_ENGINE", &line_engine).args([
        "run",
        "--order",
        ord_path.to_str().unwrap(),
        "--store",
        store.to_str().unwrap(),
        "--door",
        door_path.to_str().unwrap(),
        "--routes",
        routes_path.to_str().unwrap(),
    ]);
    let run = run_no_txtbsy(&mut run_cmd);
    assert!(
        run.status.success(),
        "solo cgsp via line/engine must satisfy Noto Sans typography check:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    // 3. Forwarded root commands (`heard`, `returns`) reach cgs::cli::run_root instead of cgs::cli::main.
    let returns_out = Command::new(bin)
        .args(["returns", "--store", store.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        returns_out.status.success(),
        "cgsp returns failed (status {:?}): {}",
        returns_out.status.code(),
        String::from_utf8_lossy(&returns_out.stderr)
    );
    let heard_usage = Command::new(bin).arg("heard").output().unwrap();
    assert!(
        String::from_utf8_lossy(&heard_usage.stderr).contains("cgs heard --store"),
        "cgsp heard did not reach run_root:\n{}",
        String::from_utf8_lossy(&heard_usage.stderr)
    );
}
