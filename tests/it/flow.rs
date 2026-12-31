use std::path::Path;

use cgs::door::FileDoor;
use cgs::noun::{Order, OrderId, VersionRef};
use cgs::store::{OrderState, Store as _, VersionQuery};
use cgsp::brief::KIND_PRINT;
use cgsp::generator::Print;
use serde_json::json;

use crate::common::{World, base_brief, capture_tools, make_order};

#[test]
fn rough_like_revises_and_skill_length_hold() {
    let skill_md = std::fs::read_to_string("skill/README.md").unwrap();
    assert!(
        skill_md.contains("works/"),
        "skill must point to works/ first"
    );
    assert!(
        skill_md.lines().count() <= 100 && skill_md.len() <= 5000,
        "skill must fit within two pages"
    );
    let mistakes_md = std::fs::read_to_string("skill/mistakes.md").unwrap();
    assert!(mistakes_md.contains("**what goes wrong**"));
    assert!(mistakes_md.contains("**how to spot it**"));
    assert!(mistakes_md.contains("**what to do**"));

    let door = FileDoor::new(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new("flow");
    let print = Print::new();

    // 1. Rough whole version keeps `current`, never `latest`.
    let rough_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "work": "field-manual",
        "rough": true,
        "brief": {
            "title": "Field Manual (Rough)",
            "summary": "Skeleton check",
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2027-01-04T09:00:00.000Z[UTC]"
    }))
    .unwrap();
    let r_out = cgs::kit::run(&print, &rough_order, &world.env(&rough_order, &door)).unwrap();
    assert_eq!(r_out.state, OrderState::Made);
    assert!(r_out.rough);
    let v1 = r_out.creations[0];
    let work_dir = world.root.join("store/works/field-manual");
    assert!(work_dir.join("current").exists());
    assert!(
        !work_dir.join("latest").exists(),
        "rough must never set latest"
    );

    // 2. Revises into finished version updates `latest`.
    let fin_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "revises": { "creation": v1.creation, "version": v1.version },
        "brief": base_brief(),
        "requestedAt": "2027-01-04T09:05:00.000Z[UTC]"
    }))
    .unwrap();
    let f_out = cgs::kit::run(&print, &fin_order, &world.env(&fin_order, &door)).unwrap();
    assert_eq!(f_out.state, OrderState::Made);
    assert!(!f_out.rough);
    let v2 = f_out.creations[0];
    assert!(
        work_dir.join("latest").exists(),
        "finished version must set latest"
    );
    let info2 = world
        .store
        .info(v2.creation, VersionQuery::Version(v2.version))
        .unwrap();
    assert_eq!(info2.previous, Some(v1.version));

    // 3. `like` inherits brief and adds parent provenance.
    let like_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": KIND_PRINT,
        "like": { "creation": v2.creation, "version": v2.version },
        "brief": {
            "title": "Follow-on Manual Edition"
        },
        "requestedAt": "2027-01-04T09:10:00.000Z[UTC]"
    }))
    .unwrap();
    let l_out = cgs::kit::run(&print, &like_order, &world.env(&like_order, &door)).unwrap();
    assert_eq!(l_out.state, OrderState::Made);
    let v3 = l_out.creations[0];
    let info3 = world
        .store
        .info(v3.creation, VersionQuery::Version(v3.version))
        .unwrap();
    assert!(info3.parents.contains(&VersionRef {
        creation: v2.creation,
        version: v2.version
    }));

    // 4. `words` win over derived settings and visibly change PrintPlan & PDF bytes.
    let mut base_order = make_order(KIND_PRINT, base_brief());
    base_order.words = None;
    let base_out = cgs::kit::run(&print, &base_order, &world.env(&base_order, &door)).unwrap();
    assert_eq!(base_out.state, OrderState::Made);
    let base_info = world
        .store
        .info(
            base_out.creations[0].creation,
            VersionQuery::Version(base_out.creations[0].version),
        )
        .unwrap();
    let base_pdf = cgsp::pdf::parse_pdf(
        &world
            .store
            .read_blob(&base_info.outputs[0].descriptor.digest, 0, None)
            .unwrap(),
    )
    .unwrap();
    assert!(
        base_pdf.pages[0].effective_trim().width_mm()
            < base_pdf.pages[0].effective_trim().height_mm()
    );

    let captured = std::sync::Arc::new(std::sync::Mutex::new(None));
    let cap_tools = capture_tools(std::sync::Arc::clone(&captured));
    let w_order = {
        let mut o = make_order(KIND_PRINT, base_brief());
        o.words = Some("landscape, 2 columns, dark mode".to_owned());
        o
    };
    let mut w_env = world.env(&w_order, &door);
    w_env.tools = Some(&cap_tools);
    let w_out = cgs::kit::run(&print, &w_order, &w_env).unwrap();
    assert_eq!(w_out.state, OrderState::Made);
    let w_info = world
        .store
        .info(
            w_out.creations[0].creation,
            VersionQuery::Version(w_out.creations[0].version),
        )
        .unwrap();
    let w_plan = captured.lock().unwrap().clone().expect("plan captured");
    assert_eq!(w_plan.pages[0].columns.len(), 2);
    assert!(w_plan.pages[0].trim_width_mm > w_plan.pages[0].trim_height_mm);
    assert_eq!(w_plan.design["look"]["polarity"], "dark");

    let w_pdf = cgsp::pdf::parse_pdf(
        &world
            .store
            .read_blob(&w_info.outputs[0].descriptor.digest, 0, None)
            .unwrap(),
    )
    .unwrap();
    let trim = w_pdf.pages[0].effective_trim();
    assert!(
        trim.width_mm() > trim.height_mm(),
        "PDF TrimBox must be landscape"
    );
    assert!(
        w_pdf.pages[0].rects.iter().any(|r| r.fill_rgb.is_some()),
        "dark mode must paint full-page background rect in PDF"
    );
}
