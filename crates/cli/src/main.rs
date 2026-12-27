use clap::{Parser, Subcommand};
use ocm_core::{Engine, ProjectFilter};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "ocmc",
    about = "OpenCargoManager CLI — inspect and safely clean Rust build outputs"
)]
struct Cli {
    /// Custom SQLite database path
    #[arg(long)]
    db: Option<PathBuf>,

    /// Emit JSON output
    #[arg(long)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Scan one or more root directories for Rust build outputs and caches
    Scan {
        /// Directories to scan (uses saved roots if omitted)
        roots: Vec<PathBuf>,
        /// Glob patterns to exclude
        #[arg(long = "exclude")]
        excludes: Vec<String>,
        /// Force full re-measurement ignoring cached marker timestamps
        #[arg(long)]
        full: bool,
    },
    /// Run automatic cleanup rules (for Task Scheduler or cron)
    Auto {
        /// Preview what rules would delete without deleting anything
        #[arg(long)]
        dry_run: bool,
    },
    /// Show projects from the last scan
    List {
        /// Filter query
        #[arg(long)]
        query: Option<String>,
    },
    /// Inspect global CARGO_HOME cache
    Cache,
    /// List installed rustup toolchains and targets
    Toolchains,
    /// Preview and optionally delete items by ID
    Clean {
        /// Item IDs from `list` or `cache`
        item_ids: Vec<u64>,
        /// Actually perform deletion (default is dry-run preview)
        #[arg(long)]
        yes: bool,
    },
    /// Rescue installer/executable artifacts from a project into a folder
    Rescue { project_id: u64, dest: PathBuf },
    /// Show cleanup history
    History,
    /// Run the local loopback MCP HTTP server secured with a Bearer token
    Mcp {
        /// Port to bind on 127.0.0.1 (defaults to saved MCP port, 3847)
        #[arg(long)]
        port: Option<u16>,
        /// Bearer token (defaults to OCM_MCP_TOKEN env var or saved token)
        #[arg(long)]
        token: Option<String>,
        /// Print the active bearer token on startup
        #[arg(long)]
        show_token: bool,
    },
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(Engine::default_db_path);
    let engine = match Engine::open(&db_path) {
        Ok(e) => std::sync::Arc::new(e),
        Err(err) => {
            eprintln!("Failed to open database at {}: {err}", db_path.display());
            std::process::exit(1);
        }
    };

    if let Err(err) = run(engine, cli.json, cli.command) {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn run(engine: std::sync::Arc<Engine>, as_json: bool, cmd: Commands) -> ocm_core::Result<()> {
    match cmd {
        Commands::Scan {
            roots,
            excludes,
            full,
        } => {
            for pat in excludes {
                engine.add_exclusion(&pat)?;
            }
            let override_roots = if roots.is_empty() {
                None
            } else {
                for r in &roots {
                    engine.add_scan_root(r)?;
                }
                Some(roots)
            };

            let done = engine.run_scan_with_mode(
                override_roots,
                full,
                |p| {
                    if !as_json {
                        eprint!(
                            "\r[{:>11}] {} dirs, {} projects",
                            p.phase, p.scanned_dirs, p.found_projects
                        );
                    }
                },
                |proj| {
                    if !as_json {
                        eprintln!(
                            "\n  Found {} ({}) — {}{}",
                            proj.name,
                            fmt_bytes(proj.total_bytes),
                            proj.target_path.display(),
                            if proj.is_orphan { " [orphan]" } else { "" }
                        );
                    }
                },
            )?;

            if as_json {
                let projects = engine.list_projects(&ProjectFilter::default())?;
                let payload = serde_json::json!({
                    "done": done,
                    "projects": projects,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                eprintln!();
                println!(
                    "Done in {} ms — {} projects, {} cache items, {} total",
                    done.duration_ms,
                    done.projects,
                    done.cache_items,
                    fmt_bytes(done.total_bytes)
                );
                for w in done.warnings {
                    eprintln!("Warning: {w}");
                }
            }
        }
        Commands::List { query } => {
            let projects = engine.list_projects(&ProjectFilter {
                query,
                sort_by: Some("size".into()),
                sort_desc: true,
                ..Default::default()
            })?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&projects)?);
            } else {
                for p in projects {
                    println!(
                        "#{:<4} {:<28} {:>10}  {:?}  {}{}",
                        p.id,
                        p.name,
                        fmt_bytes(p.total_bytes),
                        p.safety,
                        p.target_path.display(),
                        if p.in_use { " [IN USE]" } else { "" }
                    );
                    for item in p.items {
                        println!(
                            "       item #{:<4} {:<13} {:>10}  {:?}  {}",
                            item.id,
                            item.kind.as_str(),
                            fmt_bytes(item.bytes),
                            item.safety,
                            item.path.display()
                        );
                    }
                }
            }
        }
        Commands::Cache => {
            let items = engine.list_cache_items()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                for item in items {
                    println!(
                        "#{:<4} {:<14} {:>10}  {:?}  {}",
                        item.id,
                        item.kind.as_str(),
                        fmt_bytes(item.bytes),
                        item.safety,
                        item.path.display()
                    );
                }
            }
        }
        Commands::Toolchains => {
            let toolchains = engine.list_toolchains();
            if as_json {
                println!("{}", serde_json::to_string_pretty(&toolchains)?);
            } else {
                for tc in toolchains {
                    println!(
                        "{}{}  {}  targets: {}",
                        tc.name,
                        if tc.is_default { " (default)" } else { "" },
                        tc.bytes.map(fmt_bytes).unwrap_or_else(|| "?".into()),
                        tc.targets.join(", ")
                    );
                }
            }
        }
        Commands::Clean { item_ids, yes } => {
            let plan = engine.build_plan(&item_ids)?;
            if !yes {
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&plan)?);
                } else {
                    println!(
                        "Preview plan #{} ({} total, {} deletable, mode: {:?})",
                        plan.id,
                        fmt_bytes(plan.total_bytes),
                        fmt_bytes(plan.deletable_bytes),
                        plan.delete_mode
                    );
                    for item in &plan.items {
                        println!(
                            "  [{}] {:>10}  {}",
                            item.id,
                            fmt_bytes(item.bytes),
                            item.path.display()
                        );
                    }
                    for w in &plan.warnings {
                        println!(
                            "  {} {}",
                            if w.blocking { "BLOCKED:" } else { "WARN:" },
                            w.message
                        );
                    }
                    println!("Re-run with --yes to delete.");
                }
                return Ok(());
            }

            let summary = engine.run_plan(plan.id, |entry| {
                if !as_json {
                    println!(
                        "  [{:?}] {:>10}  {} — {}",
                        entry.status,
                        fmt_bytes(entry.bytes),
                        entry.path.display(),
                        entry.message
                    );
                }
            })?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Freed {} ({} deleted, {} skipped, {} failed)",
                    fmt_bytes(summary.freed_bytes),
                    summary.deleted_count,
                    summary.skipped_count,
                    summary.failed_count
                );
            }
        }
        Commands::Rescue { project_id, dest } => {
            let res = engine.rescue_artifacts(project_id, &dest)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Copied {} file(s) ({})",
                    res.copied.len(),
                    fmt_bytes(res.total_bytes)
                );
                for p in res.copied {
                    println!("  -> {}", p.display());
                }
                for s in res.skipped {
                    eprintln!("  Skipped: {s}");
                }
            }
        }
        Commands::Auto { dry_run } => {
            let result = engine.run_auto_clean(dry_run, |entry| {
                if !as_json {
                    println!(
                        "  [{:?}] {:>10}  {} — {}",
                        entry.status,
                        fmt_bytes(entry.bytes),
                        entry.path.display(),
                        entry.message
                    );
                }
            })?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!(
                    "Auto clean ({}): {} candidate(s), {} total",
                    if dry_run { "dry run" } else { "executed" },
                    result.report.candidates.len(),
                    fmt_bytes(result.report.total_bytes)
                );
                for c in &result.report.candidates {
                    println!(
                        "  [{}] {:>10}  {} — {}",
                        c.rule,
                        fmt_bytes(c.bytes),
                        c.path.display(),
                        c.reason
                    );
                }
                for s in &result.report.skipped {
                    println!("  [skip] {} — {}", s.project_name, s.reason);
                }
                for w in &result.report.warnings {
                    println!("  [warn] {}", w.message);
                }
                if let Some(ref sum) = result.summary {
                    println!(
                        "Freed {} ({} deleted, {} skipped, {} failed)",
                        fmt_bytes(sum.freed_bytes),
                        sum.deleted_count,
                        sum.skipped_count,
                        sum.failed_count
                    );
                }
            }
        }
        Commands::History => {
            let history = engine.list_cleanup_history()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&history)?);
            } else {
                for rec in history {
                    println!(
                        "Cleanup #{} [{}] at {} — freed {} ({:?}, {} entries)",
                        rec.id,
                        rec.source,
                        rec.started_at,
                        fmt_bytes(rec.freed_bytes),
                        rec.delete_mode,
                        rec.entries.len()
                    );
                }
            }
        }
        Commands::Mcp {
            port,
            token,
            show_token,
        } => {
            let cfg = engine.get_mcp_config()?;
            let bind_port = port.unwrap_or(cfg.port);
            let bearer = token
                .or_else(|| std::env::var("OCM_MCP_TOKEN").ok())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(cfg.token);
            let _handle = ocm_core::mcp::McpServerHandle::start(
                std::sync::Arc::clone(&engine),
                bind_port,
                bearer.clone(),
            )?;
            println!("OpenCargoManager MCP server listening on http://127.0.0.1:{bind_port}/mcp");
            if show_token {
                println!("Bearer token: {bearer}");
            } else {
                println!("Using saved Bearer token (pass --show-token or view it in Tools → MCP Server).");
            }
            println!("Press Ctrl+C to stop.");
            loop {
                std::thread::sleep(std::time::Duration::from_secs(3600));
            }
        }
    }
    Ok(())
}

fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
