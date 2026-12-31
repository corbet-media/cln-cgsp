#![forbid(unsafe_code)]

mod render;

use std::path::PathBuf;
use std::process::ExitCode;

use cgs::Refusal;
use cgsp::plan::PrintPlan;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(refusal) => {
            if let Ok(json) = serde_json::to_string(&refusal) {
                eprintln!("{json}");
            } else {
                eprintln!("{refusal}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> cgs::Result<()> {
    match args.first().map(String::as_str) {
        Some("facts") if args.len() == 1 => {
            let facts = render::typst_facts()?;
            let out = serde_json::to_string_pretty(&facts)
                .map_err(|e| Refusal::unavailable(format!("cannot serialize engine facts: {e}")))?;
            println!("{out}");
            Ok(())
        }
        Some("build") => {
            let (plan_path, out_dir) = parse_build_args(&args[1..])?;
            let plan_dir = plan_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));
            let plan_bytes = std::fs::read(&plan_path)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", plan_path.display())))?;
            let plan: PrintPlan = serde_json::from_slice(&plan_bytes)
                .map_err(|e| Refusal::invalid(format!("invalid print plan JSON: {e}")))?;
            render::build(&plan, plan_dir, &out_dir)
        }
        _ => Err(Refusal::invalid(
            "usage: cgsp-typst <facts | build --plan <plan.json> --out <dir>>",
        )),
    }
}

fn parse_build_args(args: &[String]) -> cgs::Result<(PathBuf, PathBuf)> {
    let mut plan = None;
    let mut out = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--plan" if i + 1 < args.len() => {
                plan = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                return Err(Refusal::invalid(format!(
                    "unknown cgsp-typst argument {other:?}"
                )));
            }
        }
    }
    match (plan, out) {
        (Some(p), Some(o)) => Ok((p, o)),
        _ => Err(Refusal::invalid(
            "usage: cgsp-typst build --plan <plan.json> --out <dir>",
        )),
    }
}
