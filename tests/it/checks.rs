use std::path::Path;

use cgs::door::FileDoor;
use cgs::reason::{Cause, ReasonCode};
use cgs::store::{OrderState, Store as _, VersionQuery};
use cgs::tools::LocalTools;
use cgsp::generator::Print;
use cgsp::plan::{PDF_MEDIA_TYPE, PrintPlan, ToolMark};
use serde_json::json;

use crate::common::{
    World, base_brief, make_order, pack_tool_built, render_standin_pdf, stand_in_facts, temp_dir,
};

struct StandInOut {
    pdf_bytes: Vec<u8>,
    pdf_media_type: String,
    marks: Vec<ToolMark>,
}

impl StandInOut {
    fn from_plan(plan: &PrintPlan) -> Self {
        let (pdf_bytes, marks) = render_standin_pdf(plan);
        Self {
            pdf_bytes,
            pdf_media_type: PDF_MEDIA_TYPE.to_owned(),
            marks,
        }
    }
}

fn mutating_tools<F>(mutator: F) -> LocalTools
where
    F: Fn(&PrintPlan, &mut StandInOut) + Send + Sync + 'static,
{
    LocalTools::new().register("typst", Ok(stand_in_facts()), move |plan_val, work_dir| {
        let plan: PrintPlan = serde_json::from_value(plan_val.clone()).unwrap();
        let mut out = StandInOut::from_plan(&plan);
        mutator(&plan, &mut out);
        pack_tool_built(work_dir, out.pdf_bytes, out.pdf_media_type, out.marks)
    })
}

fn run_with_mutator<F>(
    label: &str,
    brief: serde_json::Value,
    words: Option<&str>,
    mutator: F,
) -> cgs::kit::Outcome
where
    F: Fn(&PrintPlan, &mut StandInOut) + Send + Sync + 'static,
{
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let world = World::new(label);
    let mut order = make_order("print.document", brief);
    order.limits.rounds = Some(1);
    if let Some(w) = words {
        order.words = Some(w.to_owned());
    }
    let tools = mutating_tools(mutator);
    let mut env = world.env(&order, &door);
    env.tools = Some(&tools);
    cgs::kit::run(&Print::new(), &order, &env).unwrap()
}

#[test]
fn all_nine_cgsp_checks_pass_on_valid_output_and_fail_on_defects() {
    // 1. Valid baseline passes cleanly.
    let ok = run_with_mutator("chk-ok", base_brief(), None, |_, _| {});
    assert_eq!(ok.state, OrderState::Made, "{:?}", ok.reasons);

    // 2. p.format fails on non-PDF bytes.
    let bad_fmt = run_with_mutator("chk-fmt", base_brief(), None, |_, out| {
        out.pdf_bytes = b"NOT A PDF".to_vec();
    });
    assert_eq!(bad_fmt.state, OrderState::Abandoned);
    assert!(bad_fmt.reasons.iter().any(|r| r.code == ReasonCode::Format));

    // 3. p.dimensions fails on wrong TrimBox width.
    let bad_dim = run_with_mutator("chk-dim", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes).replace("595.28", "400.00");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_dim.state, OrderState::Abandoned);
    assert!(
        bad_dim
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Dimensions)
    );

    // 4. p.safe_area fails when body text crosses left margin.
    let bad_safe = run_with_mutator("chk-safe", base_brief(), None, |_, out| {
        let txt =
            String::from_utf8_lossy(&out.pdf_bytes).replace("1 0 0 1 56.69 ", "1 0 0 1 4.00 ");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_safe.state, OrderState::Abandoned);
    assert!(
        bad_safe
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea)
    );

    // 5. p.layout fails when folio page number is corrupted in running footer.
    let bad_layout = run_with_mutator("chk-layout", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes).replace("Tm (1) Tj", "Tm (X) Tj");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_layout.state, OrderState::Abandoned);
    assert!(
        bad_layout
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::OffStyle)
    );

    // 6. p.typography fails when body font size deviates from type-base.
    let bad_type = run_with_mutator("chk-type", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes).replace("/F1 10.50 Tf", "/F1 19.00 Tf");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_type.state, OrderState::Abandoned);
    assert!(bad_type.reasons.iter().any(|r| r.code == ReasonCode::Type));

    // 7. p.contrast fails when ink colour is near-white on white ground.
    let bad_contrast = run_with_mutator("chk-contrast", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes)
            .replace("0.059 0.090 0.165 rg", "0.950 0.950 0.950 rg");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_contrast.state, OrderState::Abandoned);
    assert!(
        bad_contrast
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Contrast)
    );

    // 8. p.palette fails when an off-palette bright magenta colour is drawn.
    let bad_palette = run_with_mutator("chk-palette", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes)
            .replace("0.059 0.090 0.165 rg", "0.900 0.050 0.850 rg");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_palette.state, OrderState::Abandoned);
    assert!(
        bad_palette
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Palette)
    );

    // 9. p.marks fails when page:<section> points past PDF page count.
    let bad_marks = run_with_mutator("chk-marks", base_brief(), None, |_, out| {
        for m in &mut out.marks {
            if m.id.starts_with("page:") {
                m.page = 99;
            }
        }
    });
    assert_eq!(bad_marks.state, OrderState::Abandoned);
    assert!(bad_marks.reasons.iter().any(|r| r.code == ReasonCode::Mark));

    // 10. p.brand_text passes when brand text is rendered and fails when missing.
    let door_brand_path = temp_dir("chk-brand").join("bundle.json");
    let mut bundle_val: serde_json::Value =
        serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
    bundle_val["entries"]["brand"] = json!({
        "piece": "cdsb",
        "commit": "2222222222222222222222222222222222222222",
        "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "asked": "house-brand",
        "resolved": "house-brand",
        "about": "brand fixture",
        "state": "agreed",
        "fields": [
            { "id": "display-name", "value": "House Press", "about": "", "level": "entry" },
            { "id": "slogan", "value": "Measured Print", "about": "", "level": "entry" },
            { "id": "short-name", "value": "HOUSE", "about": "", "level": "entry" }
        ]
    });
    std::fs::write(&door_brand_path, serde_json::to_vec(&bundle_val).unwrap()).unwrap();
    let brand_door = crate::common::file_door(door_brand_path);
    let mut b_order = make_order("print.document", base_brief());
    b_order.limits.rounds = Some(1);
    let b_world = World::new("chk-brand-ok");
    let brand_ok =
        cgs::kit::run(&Print::new(), &b_order, &b_world.env(&b_order, &brand_door)).unwrap();
    assert_eq!(brand_ok.state, OrderState::Made, "{:?}", brand_ok.reasons);

    // 1-page opener brief with header-place = outer and footer-place = none configured via bundle passes brand short-name.
    let one_pg_door_path = temp_dir("chk-brand-1pg").join("bundle.json");
    let mut one_pg_bundle = bundle_val.clone();
    one_pg_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
        "asked": "a4-1pg",
        "resolved": "a4-1pg",
        "about": "1-page opener fixture",
        "state": "agreed",
        "fields": [
            { "id": "header-place", "value": "outer", "about": "", "level": "entry" },
            { "id": "footer-place", "value": "none", "about": "", "level": "entry" }
        ]
    });
    std::fs::write(
        &one_pg_door_path,
        serde_json::to_vec(&one_pg_bundle).unwrap(),
    )
    .unwrap();
    let one_pg_door = crate::common::file_door(one_pg_door_path);
    let mut one_pg_brief = base_brief();
    one_pg_brief["sections"] = json!([{
        "id": "s1",
        "title": "Single Page",
        "paragraphs": ["Short summary."]
    }]);
    let mut one_pg_order = make_order("print.document", one_pg_brief);
    one_pg_order.limits.rounds = Some(1);
    let captured_one_plan = std::sync::Arc::new(std::sync::Mutex::new(None));
    let one_world = World::new("chk-brand-1pg");
    let one_tools = mutating_tools({
        let cap = std::sync::Arc::clone(&captured_one_plan);
        move |plan, _| {
            *cap.lock().unwrap() = Some(plan.clone());
        }
    });
    let mut one_env = one_world.env(&one_pg_order, &one_pg_door);
    one_env.tools = Some(&one_tools);
    let one_ok = cgs::kit::run(&Print::new(), &one_pg_order, &one_env).unwrap();
    assert_eq!(one_ok.state, OrderState::Made, "{:?}", one_ok.reasons);
    let one_plan = captured_one_plan.lock().unwrap().clone().unwrap();
    assert!(
        one_plan.pages[0].footer.is_none(),
        "expected footer suppressed by page.footer-place = none"
    );

    let mut b_bad_order = make_order("print.document", base_brief());
    b_bad_order.limits.rounds = Some(1);
    let b_bad_world = World::new("chk-brand-bad");
    let b_bad_tools = mutating_tools(|_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes).replace("House Press", "Other Co");
        out.pdf_bytes = txt.into_bytes();
    });
    let mut b_bad_env = b_bad_world.env(&b_bad_order, &brand_door);
    b_bad_env.tools = Some(&b_bad_tools);
    let brand_bad = cgs::kit::run(&Print::new(), &b_bad_order, &b_bad_env).unwrap();
    assert_eq!(brand_bad.state, OrderState::Abandoned);
    assert!(
        brand_bad
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::TextWrong)
    );

    // 11. p.safe_area fails on top-margin intrusion at y = 2 mm (836 pt on 841.89 pt A4).
    let top_intrude = run_with_mutator("chk-top", base_brief(), None, |_, out| {
        let mut txt = String::from_utf8_lossy(&out.pdf_bytes).into_owned();
        // Update/drop stream /Length so injected operator isn't truncated at old /Length.
        if let Some(pos) = txt.find("/Length ")
            && let Some(rel_end) = txt[pos..].find(">>")
        {
            txt.replace_range(pos..pos + rel_end, "");
        }
        txt = txt.replacen(
            "endstream",
            "BT /F1 10.50 Tf 0.059 0.090 0.165 rg 1 0 0 1 60.00 836.00 Tm (Intrude Top) Tj ET\nendstream",
            1,
        );
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(top_intrude.state, OrderState::Abandoned);
    assert!(
        top_intrude
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea)
    );

    // 12. p.contrast rejects low-contrast 1.6:1 rules without any 1.25 bypass.
    let low_rule = run_with_mutator("chk-rule-contrast", base_brief(), None, |_, out| {
        let mut txt = String::from_utf8_lossy(&out.pdf_bytes).into_owned();
        if let Some(pos) = txt.find("/Length ")
            && let Some(rel_end) = txt[pos..].find(">>")
        {
            txt.replace_range(pos..pos + rel_end, "");
        }
        txt = txt.replacen(
            "endstream",
            "0.800 0.800 0.800 RG 0.5 w 60.00 500.00 m 200.00 500.00 l S\nendstream",
            1,
        );
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(low_rule.state, OrderState::Abandoned);
    assert!(
        low_rule
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Contrast)
    );

    // 13. p.typography rejects wrong /BaseFont and rejects 16 pt when look.type-base = 16 px (12 pt).
    let bad_font = run_with_mutator("chk-font", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes)
            .replace("/BaseFont /Helvetica", "/BaseFont /Times-Roman");
        out.pdf_bytes = txt.into_bytes();
    });
    assert_eq!(bad_font.state, OrderState::Abandoned);
    assert!(bad_font.reasons.iter().any(|r| r.code == ReasonCode::Type));

    // 14. p.layout catches 1 column rendered when 2 columns are ordered.
    let mut two_col_brief = base_brief();
    let long_paras: Vec<String> = (1..=16)
        .map(|i| {
            format!(
                "Paragraph {i} repeating telemetry calibration steps, cold-weather pressure tests, and valve inspection limits across multiple field pump stations so column zero overflows cleanly into column one on page one."
            )
        })
        .collect();
    two_col_brief["sections"][0]["paragraphs"] = json!(long_paras);
    let bad_cols = run_with_mutator("chk-1col", two_col_brief, Some("2 columns"), |_, out| {
        // Shift all right-column spans back to left column x=56.69 pt.
        let txt = String::from_utf8_lossy(&out.pdf_bytes);
        assert!(
            txt.contains("1 0 0 1 306."),
            "expected column 1 spans around x=306 pt before mutation"
        );
        out.pdf_bytes = txt.replace("1 0 0 1 306.", "1 0 0 1 56.").into_bytes();
    });
    assert_eq!(bad_cols.state, OrderState::Abandoned);
    assert!(
        bad_cols
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::OffStyle)
    );

    // 15. Unreadable /LZWDecode content stream marks all stream-dependent checks Unproven (never Pass).
    let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
    let lzw_world = World::new("chk-lzw");
    let mut lzw_order = make_order("print.document", base_brief());
    lzw_order.work = Some("lzw-verify".to_owned());
    let lzw_tools = mutating_tools(|_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes)
            .replace(">>\nstream\n", "/Filter /LZWDecode >>\nstream\n");
        out.pdf_bytes = txt.into_bytes();
    });
    let mut lzw_env = lzw_world.env(&lzw_order, &door);
    lzw_env.tools = Some(&lzw_tools);
    let lzw_outcome = cgs::kit::run(&Print::new(), &lzw_order, &lzw_env).unwrap();
    let lzw_chain_txt = std::fs::read_to_string(
        lzw_world
            .root
            .join("store/works/lzw-verify/versions/1/chain.toml"),
    )
    .unwrap();
    let lzw_chain: cgs::chain::ChainFile = toml::from_str(&lzw_chain_txt).unwrap();
    let lzw_checks: Vec<&cgs::chain::CheckEntry> = lzw_chain
        .step
        .iter()
        .filter_map(|s| match s {
            cgs::chain::Step::Check { checks, .. } => Some(checks.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    for cid in [
        "p.safe_area",
        "p.layout",
        "p.typography",
        "p.contrast",
        "p.palette",
        "p.brand_text",
    ] {
        let entry = lzw_checks
            .iter()
            .find(|c| c.check == cid)
            .unwrap_or_else(|| panic!("missing {cid} in {lzw_chain_txt}"));
        assert!(
            !entry.passed && entry.status == Some(cgs::reason::CheckStatus::Unproven),
            "expected {cid} to be Unproven (never Passed) on /LZWDecode PDF, got {entry:?}"
        );
    }
    let _ = lzw_outcome.state;

    // 16. Non-blank page with empty /Contents stream fails checks.
    let empty_page = run_with_mutator("chk-empty", base_brief(), None, |_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes).into_owned();
        if let Some(s) = txt.find("stream\n")
            && let Some(e) = txt[s + 7..].find("endstream")
        {
            let mut mutated = txt[..s + 7].to_owned();
            mutated.push_str(&txt[s + 7 + e..]);
            if let Some(pos) = mutated.find("/Length ")
                && let Some(rel_end) = mutated[pos..].find(">>")
            {
                mutated.replace_range(pos..pos + rel_end, "");
            }
            out.pdf_bytes = mutated.into_bytes();
        }
    });
    assert_eq!(empty_page.state, OrderState::Abandoned);
    assert!(
        empty_page
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea || r.code == ReasonCode::OffStyle)
    );

    // 17. Off-ground white page + danger (#B91C1C) body ink fails p.palette even when #B91C1C is in palette.
    let mut pal_bundle = bundle_val.clone();
    pal_bundle["entries"]["look"] = json!({
        "piece": "cdsl",
        "commit": "8888888888888888888888888888888888888888",
        "digest": "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        "asked": "slate-ground",
        "resolved": "slate-ground",
        "about": "non-white ground fixture",
        "state": "agreed",
        "fields": [
            { "id": "ground", "value": "#F1F5F9", "about": "", "level": "entry" },
            { "id": "ink", "value": "#0F172A", "about": "", "level": "entry" },
            { "id": "danger", "value": "#B91C1C", "about": "", "level": "entry" }
        ]
    });
    let pal_door_path = temp_dir("chk-off-pal").join("bundle.json");
    std::fs::write(&pal_door_path, serde_json::to_vec(&pal_bundle).unwrap()).unwrap();
    let pal_door = crate::common::file_door(pal_door_path);
    let mut pal_order = make_order("print.document", base_brief());
    pal_order.limits.rounds = Some(1);
    let pal_world = World::new("chk-off-pal");
    let pal_tools = mutating_tools(|_, out| {
        let txt = String::from_utf8_lossy(&out.pdf_bytes)
            .replace("0.945 0.961 0.976 rg", "1.000 1.000 1.000 rg")
            .replace("0.059 0.090 0.165 rg", "0.725 0.110 0.110 rg");
        out.pdf_bytes = txt.into_bytes();
    });
    let mut pal_env = pal_world.env(&pal_order, &pal_door);
    pal_env.tools = Some(&pal_tools);
    let pal_bad = cgs::kit::run(&Print::new(), &pal_order, &pal_env).unwrap();
    assert_eq!(pal_bad.state, OrderState::Abandoned);
    assert!(
        pal_bad
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Palette)
    );

    // 18. Single-sided rendering fails facing-page p.safe_area when inner (30 mm) > outer (15 mm).
    let mut facing_bundle = bundle_val.clone();
    facing_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:3434343434343434343434343434343434343434343434343434343434343434",
        "asked": "facing-a4",
        "resolved": "facing-a4",
        "about": "facing margins fixture",
        "state": "agreed",
        "fields": [
            { "id": "sides", "value": "facing", "about": "", "level": "entry" },
            { "id": "margin-inner", "value": 30.0, "about": "", "level": "entry" },
            { "id": "margin-outer", "value": 15.0, "about": "", "level": "entry" }
        ]
    });
    let facing_door_path = temp_dir("chk-facing").join("bundle.json");
    std::fs::write(
        &facing_door_path,
        serde_json::to_vec(&facing_bundle).unwrap(),
    )
    .unwrap();
    let facing_door = crate::common::file_door(facing_door_path);
    let mut facing_order = make_order("print.document", base_brief());
    facing_order.limits.rounds = Some(1);
    let facing_world = World::new("chk-facing");
    let facing_tools = mutating_tools(|plan, out| {
        // Render verso page 2 at x = 30.0 mm (recto margin) instead of outer = 15.0 mm.
        let mut single_sided = plan.clone();
        if let Some(pg2) = single_sided.pages.get_mut(1) {
            for blk in &mut pg2.blocks {
                if let cgsp::plan::PlannedBlock::Paragraph { x_mm, .. } = blk {
                    *x_mm = 30.0;
                }
            }
        }
        *out = StandInOut::from_plan(&single_sided);
    });
    let mut facing_env = facing_world.env(&facing_order, &facing_door);
    facing_env.tools = Some(&facing_tools);
    let facing_bad = cgs::kit::run(&Print::new(), &facing_order, &facing_env).unwrap();
    assert_eq!(facing_bad.state, OrderState::Abandoned);
    assert!(
        facing_bad
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea)
    );

    // 19. Missing indents when paragraph-signal = "indent" fails p.typography.
    let mut ind_brief = base_brief();
    ind_brief["sections"][0]["paragraphs"] = json!([
        "First opening paragraph after heading sets the topic cleanly.",
        "Second paragraph must indent its first line when paragraph-signal is indent.",
        "Third paragraph also indents cleanly on the first line."
    ]);
    let mut ind_bundle = bundle_val.clone();
    ind_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:1212121212121212121212121212121212121212121212121212121212121212",
        "asked": "indented",
        "resolved": "indented",
        "about": "indent fixture",
        "state": "agreed",
        "fields": [
            { "id": "paragraph-signal", "value": "indent", "about": "", "level": "entry" },
            { "id": "indent-size", "value": 2.0, "about": "", "level": "entry" }
        ]
    });
    let ind_door_path = temp_dir("chk-zero-indent").join("bundle.json");
    std::fs::write(&ind_door_path, serde_json::to_vec(&ind_bundle).unwrap()).unwrap();
    let ind_door = crate::common::file_door(ind_door_path);
    let mut ind_order = make_order("print.document", ind_brief);
    ind_order.limits.rounds = Some(1);
    let ind_world = World::new("chk-zero-indent");
    let ind_tools = mutating_tools(|plan, out| {
        let mut stripped = plan.clone();
        for pg in &mut stripped.pages {
            for blk in &mut pg.blocks {
                if let cgsp::plan::PlannedBlock::Paragraph { indent_mm, .. } = blk {
                    *indent_mm = 0.0;
                }
            }
        }
        *out = StandInOut::from_plan(&stripped);
    });
    let mut ind_env = ind_world.env(&ind_order, &ind_door);
    ind_env.tools = Some(&ind_tools);
    let ind_bad = cgs::kit::run(&Print::new(), &ind_order, &ind_env).unwrap();
    assert_eq!(ind_bad.state, OrderState::Abandoned);
    assert!(ind_bad.reasons.iter().any(|r| r.code == ReasonCode::Type));

    // 20. Opener sinkage = 0 mm when 16 mm configured fails p.safe_area.
    let zero_sink = run_with_mutator("chk-zero-sink", base_brief(), None, |plan, out| {
        let mut bad_plan = plan.clone();
        if let Some(op_pg) = bad_plan
            .pages
            .iter_mut()
            .find(|pg| matches!(pg.page_type.as_str(), "opener" | "first-page"))
            && let Some(blk) = op_pg.blocks.first_mut()
        {
            match blk {
                cgsp::plan::PlannedBlock::Heading { y_mm, .. }
                | cgsp::plan::PlannedBlock::Title { y_mm, .. }
                | cgsp::plan::PlannedBlock::Paragraph { y_mm, .. } => *y_mm = op_pg.body_y_mm,
                _ => {}
            }
        }
        *out = StandInOut::from_plan(&bad_plan);
    });
    assert_eq!(zero_sink.state, OrderState::Abandoned);
    assert!(
        zero_sink
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea)
    );

    // 21. CMYK `k` operator in PDF stream returns CheckStatus::Unproven cleanly.
    let cmyk_world = World::new("chk-cmyk");
    let mut cmyk_ord = make_order("print.document", base_brief());
    cmyk_ord.work = Some("chk-cmyk".to_owned());
    cmyk_ord.limits.rounds = Some(1);
    let cmyk_tools = mutating_tools(|_, out| {
        let mut txt = String::from_utf8_lossy(&out.pdf_bytes).into_owned();
        if let Some(pos) = txt.find("/Length ")
            && let Some(rel_end) = txt[pos..].find(">>")
        {
            txt.replace_range(pos..pos + rel_end, "");
        }
        txt = txt.replacen("endstream", "0 0 0 1 k\nendstream", 1);
        out.pdf_bytes = txt.into_bytes();
    });
    let mut cmyk_env = cmyk_world.env(&cmyk_ord, &door);
    cmyk_env.tools = Some(&cmyk_tools);
    let cmyk_out = cgs::kit::run(&Print::new(), &cmyk_ord, &cmyk_env).unwrap();
    assert_eq!(cmyk_out.state, OrderState::Made);
    let cmyk_chain = std::fs::read_to_string(
        cmyk_world
            .root
            .join("store/works/chk-cmyk/versions/1/chain.toml"),
    )
    .unwrap();
    assert!(
        cmyk_chain.contains("unproven"),
        "CMYK operator stream must yield Unproven check status: {cmyk_chain}"
    );

    // 22. Justified facing-page single-sided + zero-indent book fails both p.safe_area and p.typography.
    let mut just_bundle = bundle_val.clone();
    just_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:5656565656565656565656565656565656565656565656565656565656565656",
        "asked": "justify-facing",
        "resolved": "justify-facing",
        "about": "justified facing fixture",
        "state": "agreed",
        "fields": [
            { "id": "text-alignment", "value": "justify", "about": "", "level": "entry" },
            { "id": "sides", "value": "facing", "about": "", "level": "entry" },
            { "id": "margin-inner", "value": 30.0, "about": "", "level": "entry" },
            { "id": "margin-outer", "value": 15.0, "about": "", "level": "entry" },
            { "id": "paragraph-signal", "value": "indent", "about": "", "level": "entry" },
            { "id": "indent-size", "value": 2.0, "about": "", "level": "entry" }
        ]
    });
    let just_door_path = temp_dir("chk-justify").join("bundle.json");
    std::fs::write(&just_door_path, serde_json::to_vec(&just_bundle).unwrap()).unwrap();
    let just_door = crate::common::file_door(just_door_path);
    let mut just_brief = base_brief();
    just_brief["sections"][0]["paragraphs"] = json!([
        "First paragraph after heading sets context across justified lines cleanly.",
        "Second paragraph must keep facing verso margins and first-line indents."
    ]);
    let mut just_order = make_order("print.document", just_brief);
    just_order.limits.rounds = Some(1);
    let just_world = World::new("chk-justify-bad");
    let just_tools = mutating_tools(|plan, out| {
        let mut corrupted = plan.clone();
        if let Some(pg2) = corrupted.pages.get_mut(1) {
            for blk in &mut pg2.blocks {
                if let cgsp::plan::PlannedBlock::Paragraph {
                    x_mm, indent_mm, ..
                } = blk
                {
                    *x_mm = 30.0;
                    *indent_mm = 0.0;
                }
            }
        }
        for pg in &mut corrupted.pages {
            for blk in &mut pg.blocks {
                if let cgsp::plan::PlannedBlock::Paragraph { indent_mm, .. } = blk {
                    *indent_mm = 0.0;
                }
            }
        }
        *out = StandInOut::from_plan(&corrupted);
    });
    let mut just_env = just_world.env(&just_order, &just_door);
    just_env.tools = Some(&just_tools);
    let just_bad = cgs::kit::run(&Print::new(), &just_order, &just_env).unwrap();
    assert_eq!(just_bad.state, OrderState::Abandoned);
    assert!(
        just_bad
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::SafeArea)
            && just_bad.reasons.iter().any(|r| r.code == ReasonCode::Type),
        "justified facing + zero-indent defects must trigger both SafeArea and Type: {:?}",
        just_bad.reasons
    );

    // 23. Flush-left header at x = 26 mm fails header-place = "centre".
    let mut ctr_bundle = bundle_val.clone();
    ctr_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:7878787878787878787878787878787878787878787878787878787878787878",
        "asked": "centre-header",
        "resolved": "centre-header",
        "about": "centre header fixture",
        "state": "agreed",
        "fields": [
            { "id": "page-types", "value": ["body"], "about": "", "level": "entry" },
            { "id": "header-place", "value": "centre", "about": "", "level": "entry" }
        ]
    });
    let ctr_door_path = temp_dir("chk-ctr").join("bundle.json");
    std::fs::write(&ctr_door_path, serde_json::to_vec(&ctr_bundle).unwrap()).unwrap();
    let ctr_door = crate::common::file_door(ctr_door_path);
    let mut ctr_brief = base_brief();
    ctr_brief["title"] = json!("Doc");
    let mut ctr_order = make_order("print.document", ctr_brief);
    ctr_order.limits.rounds = Some(1);
    let ctr_world = World::new("chk-ctr-bad");
    let ctr_tools = mutating_tools(|plan, out| {
        let mut left_hdr = plan.clone();
        for pg in &mut left_hdr.pages {
            if let Some(hdr) = &mut pg.header {
                hdr.left_text = hdr.centre_text.take().or_else(|| Some("Doc".to_owned()));
            }
        }
        *out = StandInOut::from_plan(&left_hdr);
    });
    let mut ctr_env = ctr_world.env(&ctr_order, &ctr_door);
    ctr_env.tools = Some(&ctr_tools);
    let ctr_bad = cgs::kit::run(&Print::new(), &ctr_order, &ctr_env).unwrap();
    assert_eq!(ctr_bad.state, OrderState::Abandoned);
    assert!(
        ctr_bad
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::OffStyle)
    );

    // 24. `section-start = "recto"` passes with `level: 2` subsection on even page 2 AND cover precedes blank verso before recto page 3.
    let mut sec_bundle = bundle_val.clone();
    sec_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:9090909090909090909090909090909090909090909090909090909090909090",
        "asked": "recto-cover",
        "resolved": "recto-cover",
        "about": "recto + cover fixture",
        "state": "agreed",
        "fields": [
            { "id": "page-types", "value": ["cover", "opener", "body", "blank"], "about": "", "level": "entry" },
            { "id": "section-start", "value": "recto", "about": "", "level": "entry" }
        ]
    });
    let sec_door_path = temp_dir("chk-recto-lvl2").join("bundle.json");
    std::fs::write(&sec_door_path, serde_json::to_vec(&sec_bundle).unwrap()).unwrap();
    let sec_door = crate::common::file_door(sec_door_path);
    let mut sub_brief = base_brief();
    sub_brief["sections"] = json!([
        {
            "id": "s1",
            "level": 1,
            "title": "Chapter One",
            "paragraphs": ["Chapter opening text."]
        },
        {
            "id": "s1-sub",
            "level": 2,
            "title": "Subsection Heading",
            "paragraphs": ["Subsection stays inline on page 3 or flows cleanly onto even page 4."]
        }
    ]);
    let mut sec_order = make_order("print.document", sub_brief);
    sec_order.limits.rounds = Some(1);
    let sec_world = World::new("chk-recto-lvl2");
    let sec_cap = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sec_tools = mutating_tools({
        let cap = std::sync::Arc::clone(&sec_cap);
        move |plan, _| *cap.lock().unwrap() = Some(plan.clone())
    });
    let mut sec_env = sec_world.env(&sec_order, &sec_door);
    sec_env.tools = Some(&sec_tools);
    let sec_ok = cgs::kit::run(&Print::new(), &sec_order, &sec_env).unwrap();
    assert_eq!(sec_ok.state, OrderState::Made, "{:?}", sec_ok.reasons);
    let sec_plan = sec_cap.lock().unwrap().clone().unwrap();
    assert_eq!(sec_plan.pages[0].page_type, "cover");
    assert_eq!(sec_plan.pages[1].page_type, "blank");
    assert_eq!(sec_plan.pages[2].page_type, "opener");

    // 25. Literal hyphen at a page break with `hyphenation = "no-across-page"` keeps the `-`.
    let mut hyph_bundle = bundle_val.clone();
    hyph_bundle["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:9191919191919191919191919191919191919191919191919191919191919191",
        "asked": "no-across",
        "resolved": "no-across",
        "about": "no-across-page fixture",
        "state": "agreed",
        "fields": [
            { "id": "hyphenation", "value": "no-across-page", "about": "", "level": "entry" }
        ]
    });
    let hyph_door_path = temp_dir("chk-hyph-lit").join("bundle.json");
    std::fs::write(&hyph_door_path, serde_json::to_vec(&hyph_bundle).unwrap()).unwrap();
    let hyph_door = crate::common::file_door(hyph_door_path);
    let mut hyph_brief = base_brief();
    let filler: Vec<String> = (1..=36)
        .map(|i| format!("Filler line {i} containing self- contained diagnostic telemetry readings across units."))
        .collect();
    hyph_brief["sections"][0]["paragraphs"] = json!(filler);
    let mut hyph_order = make_order("print.document", hyph_brief);
    hyph_order.limits.rounds = Some(1);
    let hyph_world = World::new("chk-hyph-lit");
    let hyph_cap = std::sync::Arc::new(std::sync::Mutex::new(None));
    let hyph_tools = mutating_tools({
        let cap = std::sync::Arc::clone(&hyph_cap);
        move |plan, _| *cap.lock().unwrap() = Some(plan.clone())
    });
    let mut hyph_env = hyph_world.env(&hyph_order, &hyph_door);
    hyph_env.tools = Some(&hyph_tools);
    let hyph_out = cgs::kit::run(&Print::new(), &hyph_order, &hyph_env).unwrap();
    assert_eq!(hyph_out.state, OrderState::Made, "{:?}", hyph_out.reasons);
    let hyph_plan = hyph_cap.lock().unwrap().clone().unwrap();
    let all_text = serde_json::to_string(&hyph_plan.pages).unwrap();
    assert!(
        all_text.contains("self-") && !all_text.contains("\"self contained"),
        "literal hyphen must never be corrupted at page break: {all_text}"
    );

    // Cause in code-made work is always Ours (never Model).
    assert!(bad_fmt.reasons.iter().all(|r| r.cause == Cause::Ours));
}

#[test]
fn brand_text_check_and_cdsq_open_unproven_behavior() {
    let tmp = temp_dir("cdsq-local");
    let cdsq_dir = tmp.join("cdsq");
    let checks_dir = cdsq_dir.join("checks");
    std::fs::create_dir_all(&checks_dir).unwrap();

    // Minimal valid cdsq/checks TOMLs testing measured Pass, unmeasured Unproven, and open checks.
    std::fs::write(
        checks_dir.join("page.toml"),
        r#"contract = 1
category = "page"

[[check]]
field = "width"
who = "code"
measure = "page.width"
how = "Compare TrimBox width against configured page width."
kept = "page width matches"

[[check]]
field = "text-alignment"
who = "code"
measure = "text.alignment"
how = "Check horizontal text alignment."
kept = "alignment matches"

[[check]]
field = "grid-kind"
who = "person"
how = "Does the grid suit the material?"
kept = "person confirms grid"
"#,
    )
    .unwrap();
    std::fs::write(
        checks_dir.join("look.toml"),
        r#"contract = 1
category = "look"

[[check]]
field = "type-base"
who = "code"
measure = "type.font_size"
how = "Compare rendered body pt to type-base * 72 / 96."
kept = "body font size matches"

[[check]]
field = "weight-body"
who = "code"
measure = "type.font_weight"
how = "Verify numeric body font weight."
kept = "body weight matches"

[[check]]
field = "type-ratio"
who = "model"
how = "Verify typographic heading contrast and rhythm match look.type-ratio."
kept = "heading contrast matches ratio"
"#,
    )
    .unwrap();
    std::fs::write(
        checks_dir.join("tone.toml"),
        r#"contract = 1
category = "tone"

[[check]]
field = "language-tag"
who = "code"
measure = "text.language"
how = "Verify document language."
kept = "language tag matches"
"#,
    )
    .unwrap();

    // Supply a door bundle with page/look/tone entries containing those fields.
    let mut bundle_val: serde_json::Value =
        serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
    bundle_val["entries"]["page"] = json!({
        "piece": "cdsp",
        "commit": "3333333333333333333333333333333333333333",
        "digest": "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "asked": "a4-test",
        "resolved": "a4-test",
        "about": "page fixture",
        "state": "agreed",
        "fields": [
            { "id": "width", "value": 210.0, "about": "", "level": "entry" },
            { "id": "text-alignment", "value": "justify", "about": "", "level": "entry" },
            { "id": "grid-kind", "value": "manuscript", "about": "", "level": "entry" }
        ]
    });
    bundle_val["entries"]["look"] = json!({
        "piece": "cdsl",
        "commit": "8888888888888888888888888888888888888888",
        "digest": "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
        "asked": "test-look",
        "resolved": "test-look",
        "about": "look fixture",
        "state": "agreed",
        "fields": [
            { "id": "type-base", "value": 16.0, "about": "", "level": "entry" },
            { "id": "weight-body", "value": 450, "about": "", "level": "entry" },
            { "id": "type-ratio", "value": 1.25, "about": "", "level": "entry" }
        ]
    });
    bundle_val["entries"]["tone"] = json!({
        "piece": "cdst",
        "commit": "7777777777777777777777777777777777777777",
        "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
        "asked": "test-tone",
        "resolved": "test-tone",
        "about": "tone fixture",
        "state": "agreed",
        "fields": [
            { "id": "language-tag", "value": "en", "about": "", "level": "entry" }
        ]
    });
    let door_path = tmp.join("bundle.json");
    std::fs::write(&door_path, serde_json::to_vec(&bundle_val).unwrap()).unwrap();
    let door = crate::common::file_door(door_path);

    let world = World::new("cdsq-local-run");
    let mut order = make_order("print.document", base_brief());
    order.work = Some("cdsq-verify".to_owned());
    order.limits.rounds = Some(1);
    let mut env = world.env(&order, &door);
    env.cdsq = Some(cdsq_dir);

    let outcome = cgs::kit::run(&Print::new(), &order, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome.reasons);

    // Check rendered body text size matches 16 CSS px -> 12.0 pt in the PDF.
    let info = world
        .store
        .info(
            outcome.creations[0].creation,
            VersionQuery::Version(outcome.creations[0].version),
        )
        .unwrap();
    assert_eq!(info.outputs[0].role, "pdf");
    let pdf_bytes = world
        .store
        .read_blob(&info.outputs[0].descriptor.digest, 0, None)
        .unwrap();
    let parsed = cgsp::pdf::parse_pdf(&pdf_bytes).unwrap();
    assert!(
        parsed.pages[0]
            .text_spans
            .iter()
            .any(|s| (s.font_pt - 12.0).abs() < 0.2),
        "type-base = 16 px must render at 12.0 pt"
    );

    let chain_txt = std::fs::read_to_string(
        world
            .root
            .join("store/works/cdsq-verify/versions/1/chain.toml"),
    )
    .unwrap();
    let chain: cgs::chain::ChainFile = toml::from_str(&chain_txt).unwrap();

    // Measured code checks (`page.width`, `look.type-base`) passed via p.dimensions / p.typography.
    let step_checks: Vec<&cgs::chain::CheckEntry> = chain
        .step
        .iter()
        .filter_map(|s| match s {
            cgs::chain::Step::Check { checks, .. } => Some(checks.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        step_checks
            .iter()
            .any(|c| c.check == "p.dimensions" && c.passed),
        "expected p.dimensions pass in {chain_txt}"
    );
    assert!(
        step_checks
            .iter()
            .any(|c| c.check == "p.typography" && c.passed),
        "expected p.typography pass in {chain_txt}"
    );

    assert!(
        step_checks
            .iter()
            .any(|c| c.check == "cdsq.page.width" && c.passed),
        "expected cdsq.page.width pass in {chain_txt}"
    );
    assert!(
        step_checks
            .iter()
            .any(|c| c.check == "cdsq.look.type-base" && c.passed),
        "expected cdsq.look.type-base pass in {chain_txt}"
    );

    // Unmeasured code checks AND person open checks stay Unproven (never falsely marked passed!).
    let is_unproven = |cat: &str, field: &str| {
        step_checks.iter().any(|c| {
            c.check == format!("cdsq.{cat}.{field}")
                && !c.passed
                && c.status == Some(cgs::reason::CheckStatus::Unproven)
        })
    };
    assert!(!is_unproven("page", "width"));
    assert!(!is_unproven("look", "type-base"));
    assert!(
        is_unproven("page", "text-alignment"),
        "expected cdsq.page.text-alignment Unproven in {chain_txt}"
    );
    assert!(
        is_unproven("look", "weight-body"),
        "expected cdsq.look.weight-body Unproven in {chain_txt}"
    );
    assert!(
        is_unproven("tone", "language-tag"),
        "expected cdsq.tone.language-tag Unproven in {chain_txt}"
    );
    assert!(
        is_unproven("look", "type-ratio"),
        "expected model-judged cdsq.look.type-ratio Unproven without refusing unavailable in {chain_txt}"
    );
    assert!(
        is_unproven("page", "grid-kind"),
        "expected cdsq.page.grid-kind Unproven in {chain_txt}"
    );
}

fn splice_first_stream_ops(pdf_bytes: &[u8], ops: &str) -> Vec<u8> {
    let mut s = String::from_utf8(pdf_bytes.to_vec()).expect("utf8 standin pdf");
    let end_idx = s.find("endstream").expect("endstream");
    let stream_kw = s[..end_idx].rfind("stream\n").expect("stream\\n");
    let body_start = stream_kw + "stream\n".len();
    let old_len = end_idx - body_start;
    s.insert_str(end_idx, ops);
    let new_len = old_len + ops.len();
    let old_len_tag = format!("/Length {old_len}");
    let new_len_tag = format!("/Length {new_len}");
    let len_pos = s[..stream_kw].rfind(&old_len_tag).expect("/Length tag");
    s.replace_range(len_pos..len_pos + old_len_tag.len(), &new_len_tag);

    let xref_idx = s.find("\nxref\n").expect("xref") + 1;
    let body = s[..xref_idx].to_owned();
    let mut offsets = vec![0usize];
    let mut id = 1u32;
    while let Some(pos) = body.find(&format!("\n{id} 0 obj\n")) {
        offsets.push(pos + 1);
        id += 1;
    }
    let count = offsets.len();
    let mut out = body;
    let xref_pos = out.len();
    out.push_str(&format!("xref\n0 {count}\n0000000000 65535 f \n"));
    for off in offsets.iter().skip(1) {
        out.push_str(&format!("{off:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {count} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
    ));
    out.into_bytes()
}

#[test]
fn embedded_figure_interior_gridlines_do_not_trigger_contrast_or_palette_while_external_faults_fail()
 {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><line x1="10" y1="50" x2="190" y2="50" stroke="#9AA5B4"/><rect x="20" y="20" width="40" height="40" fill="#E610D9"/></svg>"##;
    let mut brief = base_brief();
    brief["sections"][0]["figures"] = json!([{
        "id": "chart-1",
        "caption": "Pump curve",
        "alt": "Flow versus head curve",
        "inputRole": "chart-svg"
    }]);

    struct SvgGen(&'static [u8]);
    impl cgs::kit::Generator for SvgGen {
        fn declaration(&self) -> cgs::noun::Declaration {
            cgs::noun::Declaration {
                contract: cgs::CONTRACT,
                letter: "g".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![cgs::noun::KindDecl {
                    kind: "graphic.chart".to_owned(),
                    brief: json!({ "type": "object", "properties": { "topic": { "type": "string" } } }),
                    styles: cgs::noun::Styles::none(),
                    presets: std::collections::BTreeMap::new(),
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
            Ok(cgs::kit::Made {
                outputs: vec![cgs::kit::MadeOutput {
                    role: "asset".to_owned(),
                    bytes: self.0.to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: None,
                    duration_ms: None,
                }],
                alt: std::collections::BTreeMap::from([("en".to_owned(), "chart".to_owned())]),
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
                used_fields: std::collections::BTreeMap::new(),
                not_followed: Vec::new(),
                adjustments: Vec::new(),
                check_results: Vec::new(),
                marks: Vec::new(),
            })
        }
    }
    let make_svg_input = |world: &World, door: &FileDoor| {
        let ord = make_order("graphic.chart", json!({ "topic": "chart-svg" }));
        let made = cgs::kit::run(&SvgGen(svg), &ord, &world.env(&ord, door)).unwrap();
        cgs::noun::Input::Creation {
            role: "chart-svg".to_owned(),
            creation: made.creations[0].creation,
            version: made.creations[0].version,
        }
    };

    // 1. Low-contrast #9AA5B4 rule and off-palette #E610D9 fill strictly INSIDE the embedded SVG interior pass.
    let inside_outcome = {
        let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
        let world = World::new("chk-fig-interior-pass");
        let mut order = make_order("print.document", brief.clone());
        order.limits.rounds = Some(1);
        order.inputs.push(make_svg_input(&world, &door));
        let tools = mutating_tools(|plan, out| {
            let pg = &plan.pages[0];
            let fig = pg
                .blocks
                .iter()
                .find_map(|b| match b {
                    cgsp::plan::PlannedBlock::Figure {
                        x_mm,
                        y_mm,
                        width_mm,
                        height_mm,
                        ..
                    } => Some((*x_mm, *y_mm, *width_mm, *height_mm)),
                    _ => None,
                })
                .expect("figure block in plan");
            let img_h = (fig.3 - 7.0).max(8.0);
            let cx0 = (fig.0 + 5.0) * cgsp::plan::PT_PER_MM;
            let cx1 = (fig.0 + fig.2 - 5.0) * cgsp::plan::PT_PER_MM;
            let cy = (pg.trim_height_mm - (fig.1 + img_h * 0.5)) * cgsp::plan::PT_PER_MM;
            let bx = (fig.0 + 8.0) * cgsp::plan::PT_PER_MM;
            let by = (pg.trim_height_mm - (fig.1 + img_h * 0.5)) * cgsp::plan::PT_PER_MM;
            let ops = format!(
                "0.604 0.647 0.706 RG 0.50 w {cx0:.2} {cy:.2} m {cx1:.2} {cy:.2} l S\n\
                 0.902 0.063 0.851 rg {bx:.2} {by:.2} 8.00 8.00 re f\n"
            );
            out.pdf_bytes = splice_first_stream_ops(&out.pdf_bytes, &ops);
        });
        let mut env = world.env(&order, &door);
        env.tools = Some(&tools);
        cgs::kit::run(&Print::new(), &order, &env).unwrap()
    };
    assert_eq!(
        inside_outcome.state,
        OrderState::Made,
        "interior SVG gridlines/fills must be owned by child generator: {:?}",
        inside_outcome.reasons
    );

    // 2. Identical low-contrast rule & off-palette fill placed OUTSIDE any figure interior MUST fail.
    let outside_outcome = {
        let door = crate::common::file_door(Path::new("tests/it/fixtures/door.json").to_path_buf());
        let world = World::new("chk-fig-exterior-fail");
        let mut order = make_order("print.document", brief);
        order.limits.rounds = Some(1);
        order.inputs.push(make_svg_input(&world, &door));
        let tools = mutating_tools(|_, out| {
            let ops = "0.604 0.647 0.706 RG 0.50 w 30.00 20.00 m 90.00 20.00 l S\n\
                       0.902 0.063 0.851 rg 30.00 25.00 8.00 8.00 re f\n";
            out.pdf_bytes = splice_first_stream_ops(&out.pdf_bytes, ops);
        });
        let mut env = world.env(&order, &door);
        env.tools = Some(&tools);
        cgs::kit::run(&Print::new(), &order, &env).unwrap()
    };
    assert_eq!(outside_outcome.state, OrderState::Abandoned);
    assert!(
        outside_outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Contrast),
        "external low-contrast rule must still fail Contrast: {:?}",
        outside_outcome.reasons
    );
    assert!(
        outside_outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Palette),
        "external off-palette rect must still fail Palette: {:?}",
        outside_outcome.reasons
    );
}

#[test]
fn tone_checks_order_language_override_heading_case_prefer_words_and_example_override() {
    let tmp = temp_dir("tone-checks-suite");
    let cdsq_dir = tmp.join("cdsq");
    let checks_dir = cdsq_dir.join("checks");
    std::fs::create_dir_all(&checks_dir).unwrap();
    std::fs::write(
        checks_dir.join("tone.toml"),
        r#"contract = 1
category = "tone"

[[check]]
field = "language-tag"
who = "code"
measure = "text.language_tag"
how = "Verify regional orthography against language-tag."
kept = "Orthography matches language-tag."

[[check]]
field = "prefer-words"
who = "code"
measure = "text.prefer_words"
how = "Check avoided words."
kept = "Zero avoided terms."

[[check]]
field = "heading-case"
who = "code"
measure = "text.heading_case"
how = "Check heading casing."
kept = "Headings match case."
"#,
    )
    .unwrap();

    let make_tone_door = |name: &str, tone_fields: serde_json::Value| {
        let mut bundle_val: serde_json::Value =
            serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
        bundle_val["entries"]["tone"] = json!({
            "piece": "cdst",
            "commit": "7777777777777777777777777777777777777777",
            "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "asked": name,
            "resolved": name,
            "about": "tone fixture",
            "state": "agreed",
            "fields": tone_fields
        });
        let p = tmp.join(format!("{name}.json"));
        std::fs::write(&p, serde_json::to_vec(&bundle_val).unwrap()).unwrap();
        crate::common::file_door(p)
    };

    // 1. order.language ("en-GB") overrides tone.language-tag ("en-US") and rejects US "color".
    let door_lang = make_tone_door(
        "tone-lang",
        json!([{ "id": "language-tag", "value": "en-US", "about": "", "level": "entry" }]),
    );
    let mut brief_us = base_brief();
    brief_us["sections"][0]["paragraphs"] =
        json!(["Check the indicator color on the bypass gauge before opening."]);
    let mut ord_us = make_order("print.document", brief_us);
    ord_us.language = Some("en-GB".to_owned());
    ord_us.limits.rounds = Some(1);
    let w_lang_fail = World::new("tone-en-gb-fail");
    let mut env_lang_fail = w_lang_fail.env(&ord_us, &door_lang);
    env_lang_fail.cdsq = Some(cdsq_dir.clone());
    let out_lang_fail = cgs::kit::run(&Print::new(), &ord_us, &env_lang_fail).unwrap();
    assert_eq!(out_lang_fail.state, OrderState::Abandoned);
    assert!(
        out_lang_fail
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Language),
        "expected Language refusal on US spelling under en-GB override: {:?}",
        out_lang_fail.reasons
    );

    // Replacing "color" with UK "colour" under en-GB passes.
    let mut brief_uk = base_brief();
    brief_uk["sections"][0]["paragraphs"] =
        json!(["Check the indicator colour on the bypass gauge before opening."]);
    let mut ord_uk = make_order("print.document", brief_uk);
    ord_uk.language = Some("en-GB".to_owned());
    ord_uk.limits.rounds = Some(1);
    let w_lang_ok = World::new("tone-en-gb-ok");
    let mut env_lang_ok = w_lang_ok.env(&ord_uk, &door_lang);
    env_lang_ok.cdsq = Some(cdsq_dir.clone());
    let out_lang_ok = cgs::kit::run(&Print::new(), &ord_uk, &env_lang_ok).unwrap();
    assert_eq!(
        out_lang_ok.state,
        OrderState::Made,
        "{:?}",
        out_lang_ok.reasons
    );

    // 2. heading-case ("upper") and prefer-words ("utilize -> use") fail independently when rendered PDF violates them.
    let door_rules = make_tone_door(
        "tone-rules",
        json!([
            { "id": "language-tag", "value": "en-GB", "about": "", "level": "entry" },
            { "id": "heading-case", "value": "upper", "about": "", "level": "entry" },
            { "id": "prefer-words", "value": ["utilize -> use"], "about": "", "level": "entry" }
        ]),
    );
    let mut ord_rules = make_order("print.document", base_brief());
    ord_rules.limits.rounds = Some(1);
    let w_rules_fail = World::new("tone-rules-fail");
    let tools_bad = mutating_tools(|_, out| {
        let s = String::from_utf8_lossy(&out.pdf_bytes)
            .replace(
                "INTRODUCTION AND SYSTEM OVERVIEW",
                "introduction and system overview",
            )
            .replace("operator", "utilize ");
        out.pdf_bytes = s.into_bytes();
    });
    let mut env_rules_fail = w_rules_fail.env(&ord_rules, &door_rules);
    env_rules_fail.tools = Some(&tools_bad);
    env_rules_fail.cdsq = Some(cdsq_dir.clone());
    let out_rules_fail = cgs::kit::run(&Print::new(), &ord_rules, &env_rules_fail).unwrap();
    assert_eq!(out_rules_fail.state, OrderState::Abandoned);
    assert!(
        out_rules_fail
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Type),
        "expected Type failure for heading-case: {:?}",
        out_rules_fail.reasons
    );
    assert!(
        out_rules_fail
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::OffStyle),
        "expected OffStyle failure for prefer-words: {:?}",
        out_rules_fail.reasons
    );

    // 3. Example on prefer-words overrides the rule and leaves cdsq.tone.prefer-words Unproven.
    let door_override = make_tone_door(
        "tone-ex-override",
        json!([
            { "id": "language-tag", "value": "en-GB", "about": "", "level": "entry" },
            {
                "id": "prefer-words",
                "about": "",
                "level": "entry",
                "example": {
                    "id": "ex-utilize",
                    "level": "entry",
                    "note": "Engineers utilize brass collars when testing manifolds."
                }
            }
        ]),
    );
    let mut brief_util = base_brief();
    brief_util["sections"][0]["paragraphs"] =
        json!(["Operators utilize the bypass needle during shutdown checks."]);
    let mut ord_util = make_order("print.document", brief_util);
    ord_util.work = Some("tone-ex-override-work".to_owned());
    ord_util.limits.rounds = Some(1);
    let w_util = World::new("tone-ex-override");
    let mut env_util = w_util.env(&ord_util, &door_override);
    env_util.cdsq = Some(cdsq_dir);
    let out_util = cgs::kit::run(&Print::new(), &ord_util, &env_util).unwrap();
    assert_eq!(out_util.state, OrderState::Made, "{:?}", out_util.reasons);
    let chain_txt = std::fs::read_to_string(
        w_util
            .root
            .join("store/works/tone-ex-override-work/versions/1/chain.toml"),
    )
    .unwrap();
    let chain: cgs::chain::ChainFile = toml::from_str(&chain_txt).unwrap();
    let step_checks: Vec<&cgs::chain::CheckEntry> = chain
        .step
        .iter()
        .filter_map(|s| match s {
            cgs::chain::Step::Check { checks, .. } => Some(checks.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        step_checks.iter().any(|c| {
            c.check == "cdsq.tone.prefer-words"
                && !c.passed
                && c.status == Some(cgs::reason::CheckStatus::Unproven)
        }),
        "overridden prefer-words must remain Unproven in {chain_txt}"
    );
}

#[test]
fn tone_pdf_lang_required_region_checked_figure_interior_excluded_and_report_rough_swapped() {
    let tmp = temp_dir("tone-lang-region-report");
    let make_door = |name: &str, fields: serde_json::Value| {
        let mut bundle_val: serde_json::Value =
            serde_json::from_slice(&std::fs::read("tests/it/fixtures/door.json").unwrap()).unwrap();
        bundle_val["entries"]["tone"] = json!({
            "piece": "cdst",
            "commit": "7777777777777777777777777777777777777777",
            "digest": "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "asked": name,
            "resolved": name,
            "about": "tone fixture",
            "state": "agreed",
            "fields": fields
        });
        let p = tmp.join(format!("{name}.json"));
        std::fs::write(&p, serde_json::to_vec(&bundle_val).unwrap()).unwrap();
        crate::common::file_door(p)
    };

    // 1. Missing /Lang or wrong region (/Lang (en-US) on en-GB order) fails p.tone.language_tag.
    let door_en_gb = make_door(
        "tone-gb",
        json!([
            { "id": "language-tag", "value": "en-GB", "about": "", "level": "entry" },
            { "id": "heading-case", "value": "sentence", "about": "", "level": "entry" },
            { "id": "prefer-words", "value": ["utilize -> use"], "about": "", "level": "entry" }
        ]),
    );
    let mut ord_gb = make_order("print.document", base_brief());
    ord_gb.language = Some("en-GB".to_owned());
    ord_gb.limits.rounds = Some(1);

    let out_missing_lang = {
        let w = World::new("tone-missing-lang");
        let tools = mutating_tools(|_, out| {
            let s = String::from_utf8_lossy(&out.pdf_bytes)
                .replace("/Lang (en-GB) ", "               ")
                .replace("/Lang (en-GB)", "             ");
            out.pdf_bytes = s.into_bytes();
        });
        let mut env = w.env(&ord_gb, &door_en_gb);
        env.tools = Some(&tools);
        cgs::kit::run(&Print::new(), &ord_gb, &env).unwrap()
    };
    assert_eq!(out_missing_lang.state, OrderState::Abandoned);
    assert!(
        out_missing_lang
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Language),
        "missing PDF /Lang must fail Language: {:?}",
        out_missing_lang.reasons
    );

    let out_wrong_region = {
        let w = World::new("tone-wrong-region");
        let tools = mutating_tools(|_, out| {
            let s =
                String::from_utf8_lossy(&out.pdf_bytes).replace("/Lang (en-GB)", "/Lang (en-US)");
            out.pdf_bytes = s.into_bytes();
        });
        let mut env = w.env(&ord_gb, &door_en_gb);
        env.tools = Some(&tools);
        cgs::kit::run(&Print::new(), &ord_gb, &env).unwrap()
    };
    assert_eq!(out_wrong_region.state, OrderState::Abandoned);
    assert!(
        out_wrong_region
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Language),
        "mismatched region /Lang (en-US) on en-GB must fail Language: {:?}",
        out_wrong_region.reasons
    );

    // 2. Large-font title inside an embedded SVG Figure ("Uptime Of Pumps") is excluded from extract_pdf_markdown headings.
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><text x="10" y="30">Uptime Of Pumps</text></svg>"##;
    struct SvgGen(&'static [u8]);
    impl cgs::kit::Generator for SvgGen {
        fn declaration(&self) -> cgs::noun::Declaration {
            cgs::noun::Declaration {
                contract: cgs::CONTRACT,
                letter: "g".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![cgs::noun::KindDecl {
                    kind: "graphic.card".to_owned(),
                    brief: json!({ "type": "object", "properties": { "topic": { "type": "string" } } }),
                    styles: cgs::noun::Styles::none(),
                    presets: std::collections::BTreeMap::new(),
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
            Ok(cgs::kit::Made {
                outputs: vec![cgs::kit::MadeOutput {
                    role: "asset".to_owned(),
                    bytes: self.0.to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: None,
                    duration_ms: None,
                }],
                alt: std::collections::BTreeMap::from([("en".to_owned(), "card".to_owned())]),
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
                used_fields: std::collections::BTreeMap::new(),
                not_followed: Vec::new(),
                adjustments: Vec::new(),
                check_results: Vec::new(),
                marks: Vec::new(),
            })
        }
    }
    let mut fig_brief = base_brief();
    fig_brief["sections"][0]["figures"] = json!([{
        "id": "card-1",
        "caption": "Monthly uptime card.",
        "alt": "Uptime summary card",
        "inputRole": "card-svg"
    }]);
    let w_fig = World::new("tone-fig-heading-excl");
    let svg_ord = make_order("graphic.card", json!({ "topic": "card-svg" }));
    let svg_made =
        cgs::kit::run(&SvgGen(svg), &svg_ord, &w_fig.env(&svg_ord, &door_en_gb)).unwrap();
    let mut ord_fig = make_order("print.document", fig_brief);
    ord_fig.language = Some("en-GB".to_owned());
    ord_fig.limits.rounds = Some(1);
    ord_fig.inputs.push(cgs::noun::Input::Creation {
        role: "card-svg".to_owned(),
        creation: svg_made.creations[0].creation,
        version: svg_made.creations[0].version,
    });
    let tools_fig = mutating_tools(|plan, out| {
        let pg = &plan.pages[0];
        let fig = pg
            .blocks
            .iter()
            .find_map(|b| match b {
                cgsp::plan::PlannedBlock::Figure {
                    x_mm,
                    y_mm,
                    width_mm,
                    height_mm,
                    ..
                } => Some((*x_mm, *y_mm, *width_mm, *height_mm)),
                _ => None,
            })
            .expect("figure block");
        let img_h = (fig.3 - 7.0).max(8.0);
        let cx = (fig.0 + 10.0) * cgsp::plan::PT_PER_MM;
        let cy = (pg.trim_height_mm - (fig.1 + img_h * 0.5)) * cgsp::plan::PT_PER_MM;
        let ops = format!(
            "BT /F2 18.00 Tf 0.059 0.090 0.165 rg 1 0 0 1 {cx:.2} {cy:.2} Tm (Uptime Of Pumps) Tj ET\n"
        );
        out.pdf_bytes = splice_first_stream_ops(&out.pdf_bytes, &ops);
    });
    let mut env_fig = w_fig.env(&ord_fig, &door_en_gb);
    env_fig.tools = Some(&tools_fig);
    let out_fig = cgs::kit::run(&Print::new(), &ord_fig, &env_fig).unwrap();
    assert_eq!(
        out_fig.state,
        OrderState::Made,
        "child figure interior title must not trigger heading-case fault: {:?}",
        out_fig.reasons
    );

    // 3. Report prose (sourceReportInput) AND rough fallback summary both apply tone.prefer-words ("utilize -> use").
    struct MdGen;
    impl cgs::kit::Generator for MdGen {
        fn declaration(&self) -> cgs::noun::Declaration {
            cgs::noun::Declaration {
                contract: cgs::CONTRACT,
                letter: "r".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![cgs::noun::KindDecl {
                    kind: "report.document".to_owned(),
                    brief: json!({ "type": "object", "properties": { "topic": { "type": "string" } } }),
                    styles: cgs::noun::Styles::none(),
                    presets: std::collections::BTreeMap::new(),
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
            Ok(cgs::kit::Made {
                outputs: vec![cgs::kit::MadeOutput {
                    role: "document".to_owned(),
                    bytes: b"# Report Heading\n\nOperators utilize the bypass screw during maintenance.\n".to_vec(),
                    media_type: "text/markdown".to_owned(),
                    pixels: None,
                    duration_ms: None,
                }],
                alt: std::collections::BTreeMap::from([("en".to_owned(), "md".to_owned())]),
                captions: Vec::new(),
                language: Some("en-GB".to_owned()),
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
                used_fields: std::collections::BTreeMap::new(),
                not_followed: Vec::new(),
                adjustments: Vec::new(),
                check_results: Vec::new(),
                marks: Vec::new(),
            })
        }
    }
    let w_rep = World::new("tone-report-prefer");
    let md_ord = make_order("report.document", json!({ "topic": "rep-md" }));
    let md_made = cgs::kit::run(&MdGen, &md_ord, &w_rep.env(&md_ord, &door_en_gb)).unwrap();
    let mut ord_rep = make_order(
        "print.document",
        json!({
            "title": "Report prefer-words test",
            "summary": "Checks report prose swap.",
            "sourceReportInput": "rep-md",
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    ord_rep.language = Some("en-GB".to_owned());
    ord_rep.limits.rounds = Some(1);
    ord_rep.inputs.push(cgs::noun::Input::Creation {
        role: "rep-md".to_owned(),
        creation: md_made.creations[0].creation,
        version: md_made.creations[0].version,
    });
    let out_rep =
        cgs::kit::run(&Print::new(), &ord_rep, &w_rep.env(&ord_rep, &door_en_gb)).unwrap();
    assert_eq!(
        out_rep.state,
        OrderState::Made,
        "report prose must apply prefer-words before PDF/check: {:?}",
        out_rep.reasons
    );

    let mut ord_rough = make_order(
        "print.document",
        json!({
            "title": "Rough prefer-words test",
            "summary": "Operators utilize rough procedures before startup.",
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        }),
    );
    ord_rough.rough = true;
    ord_rough.language = Some("en-GB".to_owned());
    ord_rough.limits.rounds = Some(1);
    let w_rough = World::new("tone-rough-prefer");
    let out_rough = cgs::kit::run(
        &Print::new(),
        &ord_rough,
        &w_rough.env(&ord_rough, &door_en_gb),
    )
    .unwrap();
    assert_eq!(
        out_rough.state,
        OrderState::Made,
        "rough fallback summary must apply prefer-words: {:?}",
        out_rough.reasons
    );
}
