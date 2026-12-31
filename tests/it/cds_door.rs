use std::path::PathBuf;
use std::process::Command;

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::door::{Bundle, CommandDoor};
use cgs::kit::Env;
use cgs::noun::{Order, OrderId};
use cgs::sink::MemorySink;
use cgs::store::{FsStore, OrderState};
use cgsp::brief::KIND_PRINT;
use cgsp::generator::Print;
use serde_json::json;

use crate::common::{stand_in_tools, temp_dir};

#[test]
fn real_cds_door_for_print_document() {
    let Some(door_bin) = std::env::var_os("CDS_DOOR_BIN") else {
        eprintln!("skipping real_cds_door_for_print_document: CDS_DOOR_BIN is not set");
        return;
    };
    let Some(pieces_dir) = std::env::var_os("CDS_PIECES_DIR") else {
        eprintln!("skipping real_cds_door_for_print_document: CDS_PIECES_DIR is not set");
        return;
    };
    let door_path = PathBuf::from(door_bin);
    let pieces_path = PathBuf::from(pieces_dir);
    if !door_path.is_file() || !pieces_path.is_dir() {
        eprintln!(
            "skipping real_cds_door_for_print_document: {} or {} missing",
            door_path.display(),
            pieces_path.display()
        );
        return;
    }

    let out = Command::new(&door_path)
        .args(["door", "--kind", KIND_PRINT, "--pieces"])
        .arg(&pieces_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cds door --kind {KIND_PRINT} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Bundle::from_json(&out.stdout)
        .unwrap_or_else(|e| panic!("cds door --kind {KIND_PRINT} invalid JSON bundle: {e}"));

    let tmp = temp_dir("cgsp-real-cds");
    let store = FsStore::new(tmp.join("store"));
    let sink = MemorySink::default();
    let door = CommandDoor::new(&door_path).with_pieces(&pieces_path);
    let print = Print::new();

    let order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "brief": {
            "title": "Real door print document",
            "summary": "A4 technical brief verified through the real cds door.",
            "documentKind": "brief",
            "sections": [
                {
                    "id": "overview",
                    "title": "Overview",
                    "paragraphs": [
                        "Verified end-to-end through the real cds door CommandDoor integration."
                    ]
                }
            ],
            "rights": {
                "holder": "The test",
                "license": "LicenseRef-Test",
                "territories": ["001"],
                "audience": "general"
            }
        },
        "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let mut env = Env::new(
        &store,
        &sink,
        &door,
        Context {
            actor: Actor::rule("cgs.p.test"),
            cause: Cause::Outside(External::new("test", "cds-door", "print").unwrap()),
            run: None,
            key: IdempotencyKey::new("real-cds/print").unwrap(),
        },
    );
    let parts = crate::common::default_parts(&tmp);
    let tools = stand_in_tools();
    env.parts = Some(&parts);
    env.tools = Some(&tools);
    let outcome = cgs::kit::run(&print, &order, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made);
}
