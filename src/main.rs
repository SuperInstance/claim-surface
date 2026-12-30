//! claim-surface CLI: summary / json / jsonl / diff.

use std::env;
use std::io::Write;
use std::process::ExitCode;

use claim_surface::review::ReviewScope;
use claim_surface::{analyze_surface, extract};

const USAGE: &str = "claim-surface -- extract a Lean challenge file's claim surface

USAGE:
  claim-surface summary <FILE>              human-readable summary
  claim-surface json    <FILE>              full JSON report to stdout
  claim-surface jsonl   <FILE> <KIND>       JSONL to stdout
  claim-surface diff    <A> <B>             JSON diff report

KIND for jsonl:
  decls | theorems | collisions | review-units | edges

For review-units, pass --all to trust nothing (review all Prop decls)
instead of the default (trust Mathlib/Lean core; review the headline closure).

This tool produces evidence + review units. It never issues a fidelity verdict.";

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))
}

/// Write `s` to stdout, treating a broken pipe as a clean exit (a downstream
/// reader such as `head` closed early). Returns the process exit code.
fn emit(s: &str) -> ExitCode {
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    match lock.write_all(s.as_bytes()).and_then(|_| lock.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error writing stdout: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("{}", USAGE);
        return ExitCode::from(2);
    }
    let cmd = args[1].as_str();
    match cmd {
        "summary" => {
            let src = match read(&args[2]) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{}", e);
                    return ExitCode::FAILURE;
                }
            };
            emit(&summary_string(&src))
        }
        "json" => {
            let src = match read(&args[2]) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{}", e);
                    return ExitCode::FAILURE;
                }
            };
            let (surface, resolver, closure) = analyze_surface(&src);
            let v = claim_surface::report::summary_json(&surface, &resolver, &closure);
            emit(&claim_surface::json::to_string(&v))
        }
        "jsonl" => {
            if args.len() < 4 {
                eprintln!("{}", USAGE);
                return ExitCode::from(2);
            }
            let src = match read(&args[2]) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{}", e);
                    return ExitCode::FAILURE;
                }
            };
            let (surface, resolver, _closure) = analyze_surface(&src);
            let trust_all = args.iter().any(|a| a == "--all");
            let out = match args[3].as_str() {
                "decls" => claim_surface::report::decls_jsonl(&surface),
                "theorems" => claim_surface::report::theorems_jsonl(&surface),
                "collisions" => claim_surface::report::collisions_jsonl(&surface),
                "review-units" => {
                    let scope = if trust_all {
                        ReviewScope::AllProps
                    } else {
                        ReviewScope::HeadlineClosure
                    };
                    let units = claim_surface::review_units(&surface, &resolver, scope);
                    claim_surface::report::review_units_jsonl(&units)
                }
                "edges" => claim_surface::report::edges_jsonl(&surface, &resolver),
                other => {
                    eprintln!("unknown KIND '{}'", other);
                    return ExitCode::from(2);
                }
            };
            emit(&out)
        }
        "diff" => {
            if args.len() < 4 {
                eprintln!("{}", USAGE);
                return ExitCode::from(2);
            }
            let a = match read(&args[2]) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{}", e);
                    return ExitCode::FAILURE;
                }
            };
            let b = match read(&args[3]) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("{}", e);
                    return ExitCode::FAILURE;
                }
            };
            let sa = extract(&a);
            let sb = extract(&b);
            let d = claim_surface::diff(&sa, &sb);
            let v = claim_surface::json::Value::obj(vec![
                (
                    "added".to_string(),
                    claim_surface::json::Value::arr(
                        d.added
                            .iter()
                            .map(|x| claim_surface::json::Value::str(x))
                            .collect(),
                    ),
                ),
                (
                    "removed".to_string(),
                    claim_surface::json::Value::arr(
                        d.removed
                            .iter()
                            .map(|x| claim_surface::json::Value::str(x))
                            .collect(),
                    ),
                ),
                (
                    "changed".to_string(),
                    claim_surface::json::Value::arr(
                        d.changed
                            .iter()
                            .map(|c| {
                                claim_surface::json::Value::obj(vec![
                                    ("fqn".to_string(), claim_surface::json::Value::str(&c.fqn)),
                                    (
                                        "old_digest".to_string(),
                                        claim_surface::json::Value::str(c.old_digest.hex()),
                                    ),
                                    (
                                        "new_digest".to_string(),
                                        claim_surface::json::Value::str(c.new_digest.hex()),
                                    ),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "changed_count".to_string(),
                    claim_surface::json::Value::int(d.changed_count as i64),
                ),
                (
                    "headline_clause_delta".to_string(),
                    claim_surface::json::Value::int(d.headline_clause_delta),
                ),
                (
                    "prop_valued_delta".to_string(),
                    claim_surface::json::Value::int(d.prop_valued_delta),
                ),
            ]);
            emit(&claim_surface::json::to_string(&v))
        }
        _ => {
            eprintln!("{}", USAGE);
            ExitCode::from(2)
        }
    }
}

fn summary_string(src: &str) -> String {
    use std::fmt::Write as _;
    let (surface, resolver, closure) = analyze_surface(src);
    let c = &surface.counts;
    let mut out = String::new();
    let _ = writeln!(out, "claim-surface summary (evidence; no fidelity verdict)");
    let _ = writeln!(out, "  named declaration records : {}", c.named_decls);
    let _ = writeln!(
        out,
        "  keyword-counted           : {} ({} anonymous instances)",
        c.keyword_counted, c.anonymous_instances
    );
    let _ = writeln!(out, "  Prop-valued declarations  : {}", c.prop_valued);
    for (k, v) in &c.prop_by_kind {
        let _ = writeln!(out, "    {:12} : {}", k.as_str(), v);
    }
    let _ = writeln!(
        out,
        "  single-line def..:Prop    : {}",
        c.single_line_def_prop
    );
    let _ = writeln!(out, "  headline theorems         : {}", c.headline_theorems);
    let _ = writeln!(
        out,
        "  top-level clauses         : {} (total AND: {})",
        c.top_level_clauses, c.total_and
    );
    let _ = writeln!(
        out,
        "  distinct dotted atoms     : {} union / {} summed",
        c.union_atoms, c.summed_atoms
    );
    let _ = writeln!(
        out,
        "  short-name dups           : {} ({} FQN dups)",
        c.short_name_dups, c.fqn_dups
    );
    let _ = writeln!(
        out,
        "  sorry sites               : {} ({} inside instances)",
        c.sorry_sites, c.sorry_in_instance
    );
    let _ = writeln!(out, "  new_file uses             : {}", c.new_file_uses);
    let _ = writeln!(out, "  vacuity findings          : {}", c.vacuity);
    let _ = writeln!(
        out,
        "  closure (strict)          : {} decls / {} Prop",
        closure.strict_decls, closure.strict_prop
    );
    let _ = writeln!(
        out,
        "  closure (loose)           : {} decls / {} Prop",
        closure.loose_decls, closure.loose_prop
    );
    let _ = writeln!(
        out,
        "  closure (strict core)     : {} decls / {} Prop (dotted+@, no bare)",
        closure.strict_core_decls, closure.strict_core_prop
    );
    let _ = writeln!(
        out,
        "  ambiguous tokens          : {}",
        closure.ambiguity_total
    );
    let units_trusted =
        claim_surface::review_units(&surface, &resolver, ReviewScope::HeadlineClosure).len();
    let units_all = claim_surface::review_units(&surface, &resolver, ReviewScope::AllProps).len();
    let _ = writeln!(
        out,
        "  review units              : {} (trust Mathlib/core) / {} (trust nothing)",
        units_trusted, units_all
    );
    let aliases: Vec<&str> = surface
        .headline
        .iter()
        .filter(|t| t.is_type_of_alias)
        .map(|t| t.fqn.as_str())
        .collect();
    let _ = writeln!(out, "  type_of% aliases          : {:?}", aliases);
    let _ = writeln!(out, "  collisions (top)          :");
    for col in surface.collisions.iter().take(10) {
        let lines: Vec<u32> = col.entries.iter().map(|e| e.line).collect();
        let _ = writeln!(
            out,
            "    {:20} x{} lines {:?}",
            col.short_name, col.count, lines
        );
    }
    let _ = writeln!(out, "  findings                  :");
    for f in &surface.findings {
        let _ = writeln!(
            out,
            "    {}",
            claim_surface::json::to_string(&claim_surface::report::finding_to_json(f))
        );
    }
    out
}
