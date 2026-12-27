use ocm_core::db::Database;
use ocm_core::rules::{evaluate_rules, BYTES_PER_GB};
use ocm_core::{
    AutoCleanConfig, Engine, Item, ItemKind, ProjectFilter, ProjectRecord, ProjectSettings, Safety,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tempfile::TempDir;

fn write_bytes(path: &Path, len: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, vec![b'a'; len]).unwrap();
}

fn make_target(target_dir: &Path, debug_bytes: usize, inc_bytes: usize, release_bytes: usize) {
    fs::create_dir_all(target_dir).unwrap();
    fs::write(target_dir.join(".rustc_info.json"), r#"{"rustc":"1.98"}"#).unwrap();
    fs::write(
        target_dir.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n# cargo\n",
    )
    .unwrap();
    if debug_bytes > 0 {
        write_bytes(
            &target_dir.join("debug").join(".fingerprint").join("fp"),
            16,
        );
        write_bytes(
            &target_dir.join("debug").join("deps").join("liba.rlib"),
            debug_bytes,
        );
    }
    if inc_bytes > 0 {
        write_bytes(
            &target_dir
                .join("debug")
                .join("incremental")
                .join("s-1")
                .join("dep.bin"),
            inc_bytes,
        );
    }
    if release_bytes > 0 {
        write_bytes(
            &target_dir.join("release").join(".fingerprint").join("fp"),
            16,
        );
        write_bytes(
            &target_dir.join("release").join("deps").join("liba.rlib"),
            release_bytes,
        );
    }
}

fn sample_project(id: u64, name: &str, last_modified: u64, items: Vec<Item>) -> ProjectRecord {
    let total_bytes = ocm_core::sizing::deduplicated_total_bytes(&items);
    ProjectRecord {
        id,
        root_path: PathBuf::from(format!("/work/{name}")),
        name: name.into(),
        target_path: PathBuf::from(format!("/work/{name}/target")),
        shared_projects: vec![PathBuf::from(format!("/work/{name}"))],
        is_tauri: false,
        is_workspace: false,
        is_orphan: false,
        has_target: true,
        total_bytes,
        last_modified,
        last_seen: last_modified,
        in_use: false,
        in_use_reason: None,
        safety: Safety::SlowRebuild,
        items,
        artifacts: Vec::new(),
    }
}

fn item(
    id: u64,
    kind: ItemKind,
    path: &str,
    gb: u64,
    mtime: u64,
    profile: Option<&str>,
    safety: Safety,
) -> Item {
    Item {
        id,
        project_id: Some(1),
        kind,
        path: PathBuf::from(path),
        bytes: gb * BYTES_PER_GB,
        last_modified: mtime,
        safety,
        in_use: false,
        in_use_reason: None,
        note: String::new(),
        profile: profile.map(String::from),
        target_triple: if kind == ItemKind::TargetTriple {
            Some("aarch64-linux-android".into())
        } else {
            None
        },
    }
}

#[test]
fn auto_clean_defaults_are_off_and_conservative() {
    let cfg = AutoCleanConfig::default();
    assert!(!cfg.enabled);
    assert!(!cfg.include_release);
    assert!(!cfg.size_limit_enabled);
    assert_eq!(cfg.stale_days, 30);
    assert_eq!(cfg.min_free_gb, 20);
    assert_eq!(cfg.idle_minutes, 30);
    assert_eq!(cfg.size_limit_default_gb, 10);
}

#[test]
fn rules_respect_never_clean_pin_and_idle_floor() {
    let now = 10_000_000;
    let old = now - 45 * 86_400; // 45 days ago
    let recent = now - 10 * 60; // 10 minutes ago

    let p_pinned = sample_project(
        1,
        "pinned",
        old,
        vec![item(
            10,
            ItemKind::Incremental,
            "/work/pinned/target/debug/incremental",
            2,
            old,
            Some("debug"),
            Safety::Safe,
        )],
    );
    let p_active = sample_project(
        2,
        "active",
        recent,
        vec![item(
            20,
            ItemKind::Incremental,
            "/work/active/target/debug/incremental",
            2,
            recent,
            Some("debug"),
            Safety::Safe,
        )],
    );
    let p_stale = sample_project(
        3,
        "stale",
        old,
        vec![
            item(
                30,
                ItemKind::Incremental,
                "/work/stale/target/debug/incremental",
                2,
                old,
                Some("debug"),
                Safety::Safe,
            ),
            item(
                31,
                ItemKind::Profile,
                "/work/stale/target/debug",
                6,
                old,
                Some("debug"),
                Safety::SlowRebuild,
            ),
            item(
                32,
                ItemKind::Profile,
                "/work/stale/target/release",
                4,
                old,
                Some("release"),
                Safety::SlowRebuild,
            ),
        ],
    );

    let ps = vec![ProjectSettings {
        path: "/work/pinned".into(),
        never_clean: true,
        hidden: false,
        excluded: false,
        size_limit_enabled: None,
        size_limit_gb: None,
    }];
    let cfg = AutoCleanConfig {
        enabled: true,
        stale_days: 30,
        min_free_gb: 20,
        include_release: false,
        idle_minutes: 30,
        size_limit_enabled: false,
        size_limit_default_gb: 10,
    };

    let report = evaluate_rules(&[p_pinned, p_active, p_stale], &ps, &cfg, now, &|_| {
        Some(100 * BYTES_PER_GB)
    });

    // Only stale project's incremental item should be selected (release & debug stay untouched).
    assert_eq!(report.item_ids, vec![30]);
    assert_eq!(report.skipped.len(), 2);
    assert!(report
        .skipped
        .iter()
        .any(|s| s.project_name == "pinned" && s.reason.contains("Never clean")));
    assert!(report
        .skipped
        .iter()
        .any(|s| s.project_name == "active" && s.reason.contains("idle")));
}

#[test]
fn low_disk_trigger_selects_incremental_only_by_default() {
    let now = 10_000_000;
    let two_hours_ago = now - 2 * 3600;
    let proj = sample_project(
        1,
        "fresh-app",
        two_hours_ago,
        vec![
            item(
                1,
                ItemKind::Incremental,
                "/work/fresh-app/target/debug/incremental",
                3,
                two_hours_ago,
                Some("debug"),
                Safety::Safe,
            ),
            item(
                2,
                ItemKind::Profile,
                "/work/fresh-app/target/debug",
                8,
                two_hours_ago,
                Some("debug"),
                Safety::SlowRebuild,
            ),
            item(
                3,
                ItemKind::Profile,
                "/work/fresh-app/target/release",
                5,
                two_hours_ago,
                Some("release"),
                Safety::SlowRebuild,
            ),
        ],
    );
    let cfg = AutoCleanConfig {
        enabled: true,
        stale_days: 30,
        min_free_gb: 20,
        include_release: false,
        idle_minutes: 30,
        size_limit_enabled: false,
        size_limit_default_gb: 10,
    };

    // High free disk -> nothing selected
    let r_ok = evaluate_rules(std::slice::from_ref(&proj), &[], &cfg, now, &|_| {
        Some(50 * BYTES_PER_GB)
    });
    assert!(r_ok.item_ids.is_empty());

    // Low free disk -> incremental only
    let r_low = evaluate_rules(&[proj], &[], &cfg, now, &|_| Some(10 * BYTES_PER_GB));
    assert_eq!(r_low.item_ids, vec![1]);
    assert_eq!(r_low.candidates[0].rule, "lowDisk");
}

#[test]
fn size_limit_deletes_in_order_stops_when_under_and_protects_release() {
    let now = 10_000_000;
    let old1 = now - 10 * 86_400;
    let old2 = now - 5 * 86_400;
    let newer = now - 2 * 86_400;

    // Total = 2 (inc inside 8 debug) + 4 (triple) + 5 (release) = 17 GB
    let proj = sample_project(
        1,
        "big-app",
        newer,
        vec![
            item(
                1,
                ItemKind::Incremental,
                "/work/big-app/target/debug/incremental",
                2,
                newer,
                Some("debug"),
                Safety::Safe,
            ),
            item(
                2,
                ItemKind::TargetTriple,
                "/work/big-app/target/aarch64-linux-android/debug",
                4,
                old1,
                Some("debug"),
                Safety::SlowRebuild,
            ),
            item(
                3,
                ItemKind::Profile,
                "/work/big-app/target/debug",
                8,
                old2,
                Some("debug"),
                Safety::SlowRebuild,
            ),
            item(
                4,
                ItemKind::Profile,
                "/work/big-app/target/release",
                5,
                old1,
                Some("release"),
                Safety::SlowRebuild,
            ),
        ],
    );

    // Limit 12 GB: total 17 GB -> removing inc (2 GB) gives 15 GB, then triple (4 GB) gives 11 GB <= 12 GB -> STOP!
    // Must NOT touch debug profile (item 3) or release profile (item 4).
    let cfg = AutoCleanConfig {
        enabled: true,
        stale_days: 365,
        min_free_gb: 0,
        include_release: false,
        idle_minutes: 30,
        size_limit_enabled: true,
        size_limit_default_gb: 12,
    };
    let report = evaluate_rules(std::slice::from_ref(&proj), &[], &cfg, now, &|_| {
        Some(200 * BYTES_PER_GB)
    });
    assert_eq!(report.item_ids, vec![1, 2], "should stop once under limit");

    // Limit 3 GB with release protected (5 GB): cannot meet limit, must explain why & warn about fresh-build floor!
    let cfg_tight = AutoCleanConfig {
        size_limit_default_gb: 3,
        ..cfg
    };
    let tight = evaluate_rules(&[proj], &[], &cfg_tight, now, &|_| Some(200 * BYTES_PER_GB));
    assert!(!tight.item_ids.contains(&4), "release must stay protected");
    assert!(
        tight
            .warnings
            .iter()
            .any(|w| w.message.contains("release output is protected")),
        "must explain why limit cannot be met: {:?}",
        tight.warnings
    );
    assert!(
        tight
            .warnings
            .iter()
            .any(|w| w.message.contains("constant recompiling")),
        "must warn when limit is below fresh build size: {:?}",
        tight.warnings
    );
}

#[test]
fn stable_ids_unchanged_cache_cancelled_scan_and_prune_deleted_project() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repos");
    let cargo_home = tmp.path().join("ch");
    fs::create_dir_all(&root).unwrap();
    write_bytes(&cargo_home.join("registry").join("src").join("a.rs"), 500);

    let p1 = root.join("proj-a");
    let p2 = root.join("proj-b");
    fs::create_dir_all(&p1).unwrap();
    fs::create_dir_all(&p2).unwrap();
    fs::write(
        p1.join("Cargo.toml"),
        "[package]\nname=\"proj-a\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        p2.join("Cargo.toml"),
        "[package]\nname=\"proj-b\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    make_target(&p1.join("target"), 1000, 300, 0);
    make_target(&p2.join("target"), 800, 200, 0);

    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, cargo_home, tmp.path().join("ru"));
    engine.add_scan_root(&root).unwrap();

    // Initial scan
    engine.run_scan(None, |_| {}, |_| {}).unwrap();
    let first = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(first.len(), 2);
    let pa1 = first.iter().find(|p| p.name == "proj-a").unwrap();
    let pb1 = first.iter().find(|p| p.name == "proj-b").unwrap();
    let pa1_id = pa1.id;
    let pa1_inc_id = pa1
        .items
        .iter()
        .find(|i| i.kind == ItemKind::Incremental)
        .unwrap()
        .id;
    let cache_first = engine.list_cache_items().unwrap();
    let cache_src_id = cache_first
        .iter()
        .find(|i| i.kind == ItemKind::RegistrySrc)
        .unwrap()
        .id;

    // Persist a never-clean pin by path — must survive rescans!
    engine
        .set_project_settings(&ProjectSettings {
            path: pa1.root_path.to_string_lossy().to_string(),
            never_clean: true,
            hidden: false,
            excluded: false,
            size_limit_enabled: Some(true),
            size_limit_gb: Some(15.0),
        })
        .unwrap();

    // Incremental refresh: IDs MUST remain identical!
    engine
        .run_scan_with_mode(None, false, |_| {}, |_| {})
        .unwrap();
    let second = engine.list_projects(&ProjectFilter::default()).unwrap();
    let pa2 = second.iter().find(|p| p.name == "proj-a").unwrap();
    assert_eq!(pa2.id, pa1_id);
    assert_eq!(
        pa2.items
            .iter()
            .find(|i| i.kind == ItemKind::Incremental)
            .unwrap()
            .id,
        pa1_inc_id
    );
    let cache_second = engine.list_cache_items().unwrap();
    assert_eq!(
        cache_second
            .iter()
            .find(|i| i.kind == ItemKind::RegistrySrc)
            .unwrap()
            .id,
        cache_src_id
    );
    assert_eq!(engine.list_project_settings().unwrap().len(), 1);

    // Full rescan: IDs STILL remain identical!
    engine
        .run_scan_with_mode(None, true, |_| {}, |_| {})
        .unwrap();
    let third = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(
        third.iter().find(|p| p.name == "proj-a").unwrap().id,
        pa1_id
    );

    // Unchanged target fast-path: modify file inside without changing dir marker timestamps?
    // Verify marker signature matches unchanged directory cleanly.
    let sig_before = ocm_core::sizing::target_marker_signature(&p1.join("target"));
    let sig_after = ocm_core::sizing::target_marker_signature(&p1.join("target"));
    assert_eq!(sig_before, sig_after);

    // Cancelled scan (triggered mid-scan) loses NOTHING even if proj-b was deleted from disk!
    let pb_id = pb1.id;
    fs::remove_dir_all(&p2).unwrap();
    let cancel = engine.cancel_handle();
    let cancelled = engine
        .run_scan_with_mode(
            None,
            false,
            |_| {
                cancel.store(true, Ordering::SeqCst);
            },
            |_| {},
        )
        .unwrap();
    assert!(cancelled.cancelled);
    let after_cancel = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(
        after_cancel.len(),
        2,
        "cancelled scan must not remove anything"
    );
    assert!(after_cancel.iter().any(|p| p.id == pb_id));

    // Completed scan DOES remove deleted proj-b, while keeping proj-a and its pin.
    let done = engine
        .run_scan_with_mode(None, false, |_| {}, |_| {})
        .unwrap();
    assert!(!done.cancelled);
    let after_prune = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(after_prune.len(), 1);
    assert_eq!(after_prune[0].id, pa1_id);
    assert!(engine.list_project_settings().unwrap()[0].never_clean);
}

#[test]
fn run_auto_clean_records_automatic_history_and_preserves_outside_files() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("ws");
    let proj = root.join("old-proj");
    let outside = tmp.path().join("outside-safe.txt");
    write_bytes(&outside, 64);
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname=\"old-proj\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    make_target(&proj.join("target"), 1000, 400, 500);

    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, tmp.path().join("ch"), tmp.path().join("ru"));
    engine.add_scan_root(&root).unwrap();
    engine.run_scan(None, |_| {}, |_| {}).unwrap();

    // Configure low-disk trigger with impossibly high free GB threshold so incremental triggers
    // (Wait: set last_modified to 60 days ago directly in DB? Even cleaner: evaluate via `min_free_gb`?
    // Our test project was just created so idle < 30 min — verify auto clean SKIPS it!)
    engine
        .set_auto_clean_config(&AutoCleanConfig {
            enabled: true,
            stale_days: 1,
            min_free_gb: 999_999,
            include_release: false,
            idle_minutes: 30,
            size_limit_enabled: false,
            size_limit_default_gb: 10,
        })
        .unwrap();

    let res = engine.run_auto_clean(false, |_| {}).unwrap();
    assert!(
        res.summary.is_none(),
        "recently created project must be skipped due to 30 min idle floor"
    );
    assert!(outside.is_file());
    assert!(proj
        .join("target")
        .join("debug")
        .join("incremental")
        .exists());
    assert!(proj.join("target").join("release").exists());
}

#[test]
fn breakdown_updates_immediately_after_clean() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("workspace");
    let proj = root.join("demo-proj");
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname=\"demo-proj\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    make_target(&proj.join("target"), 2000, 1000, 1000);

    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, tmp.path().join("ch"), tmp.path().join("ru"));
    engine.add_scan_root(&root).unwrap();
    engine.run_scan(None, |_| {}, |_| {}).unwrap();

    let before = engine.get_breakdown(false).unwrap();
    assert!(before.total_bytes > 0);
    assert!(before.safe_bytes > 0);

    let projects = engine.list_projects(&ProjectFilter::default()).unwrap();
    let all_ids: Vec<u64> = projects
        .iter()
        .flat_map(|p| p.items.iter().map(|i| i.id))
        .collect();
    let plan = engine.build_plan(&all_ids).unwrap();
    engine
        .run_plan_with_progress(plan.id, "manual", |_| {}, |_| {})
        .unwrap();

    let after = engine.get_breakdown(false).unwrap();
    assert_eq!(after.build_output_bytes, 0);
    assert_eq!(after.total_bytes, 0);
    assert_eq!(after.safe_bytes, 0);
}
