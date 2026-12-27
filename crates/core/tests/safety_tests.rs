use ocm_core::db::Database;
use ocm_core::discovery::discover_targets;
use ocm_core::safety::{is_reparse_or_symlink, validate_deletion_target};
use ocm_core::{CleanEntryStatus, Engine, ItemKind, ProjectFilter, Safety};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use tempfile::TempDir;

fn write_bytes(path: &Path, len: usize) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, vec![b'x'; len]).unwrap();
}

fn make_cargo_target(
    target_dir: &Path,
    debug_bytes: usize,
    inc_bytes: usize,
    release_bytes: usize,
) {
    fs::create_dir_all(target_dir).unwrap();
    fs::write(target_dir.join(".rustc_info.json"), r#"{"rustc":"1.98"}"#).unwrap();
    fs::write(
        target_dir.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n",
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

fn make_fake_cargo_home(root: &Path) -> std::path::PathBuf {
    let ch = root.join("fake-cargo-home");
    write_bytes(&ch.join("registry").join("src").join("a.rs"), 1024);
    write_bytes(&ch.join("registry").join("cache").join("a.crate"), 2048);
    write_bytes(&ch.join("registry").join("index").join("idx"), 512);
    write_bytes(
        &ch.join("git").join("checkouts").join("repo").join("lib.rs"),
        768,
    );
    write_bytes(
        &ch.join("git").join("db").join("repo.git").join("pack"),
        4096,
    );
    write_bytes(&ch.join("bin").join("cargo.exe"), 300);
    fs::write(ch.join("config.toml"), "[net]\noffline = true\n").unwrap();
    fs::write(
        ch.join("credentials.toml"),
        "[registry]\ntoken = \"secret\"\n",
    )
    .unwrap();
    write_bytes(&ch.join("mystery-dir").join("data.bin"), 128);
    ch
}

#[cfg(windows)]
fn create_dir_link(link: &Path, target: &Path) -> bool {
    std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(unix)]
fn create_dir_link(link: &Path, target: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[test]
fn discovery_covers_all_fixture_cases_and_ignores_maven_and_links() {
    let tmp = TempDir::new().unwrap();
    let scan_root = tmp.path().join("projects");
    let outside = tmp.path().join("outside-keep");
    fs::create_dir_all(&scan_root).unwrap();
    fs::create_dir_all(&outside).unwrap();
    write_bytes(&outside.join("important.txt"), 50);

    // 1. Plain crate
    let plain = scan_root.join("plain-crate");
    fs::create_dir_all(&plain).unwrap();
    fs::write(
        plain.join("Cargo.toml"),
        "[package]\nname = \"plain-crate\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(plain.join("src_keep.rs"), "fn main() {}").unwrap();
    make_cargo_target(&plain.join("target"), 1000, 400, 500);

    // 2. Workspace
    let ws = scan_root.join("my-workspace");
    fs::create_dir_all(ws.join("crates").join("app")).unwrap();
    fs::write(
        ws.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/app\"]\n",
    )
    .unwrap();
    fs::write(
        ws.join("crates").join("app").join("Cargo.toml"),
        "[package]\nname = \"ws-app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    make_cargo_target(&ws.join("target"), 2000, 300, 0);

    // 3. Tauri app with rescuable installers
    let tauri = scan_root.join("desktop-app");
    fs::create_dir_all(tauri.join("src-tauri")).unwrap();
    fs::write(
        tauri.join("src-tauri").join("Cargo.toml"),
        "[package]\nname = \"desktop-app\"\nversion = \"0.1.0\"\n[dependencies]\ntauri = \"2\"\n",
    )
    .unwrap();
    fs::write(tauri.join("src-tauri").join("tauri.conf.json"), "{}").unwrap();
    make_cargo_target(&tauri.join("src-tauri").join("target"), 500, 0, 1000);
    write_bytes(
        &tauri
            .join("src-tauri")
            .join("target")
            .join("release")
            .join("desktop-app.exe"),
        2048,
    );
    write_bytes(
        &tauri
            .join("src-tauri")
            .join("target")
            .join("release")
            .join("bundle")
            .join("msi")
            .join("desktop-app_0.1.0.msi"),
        4096,
    );

    // 4. Custom target-dir
    let custom = scan_root.join("custom-proj");
    let custom_out = scan_root.join("custom-target-out");
    fs::create_dir_all(custom.join(".cargo")).unwrap();
    fs::write(
        custom.join("Cargo.toml"),
        "[package]\nname = \"custom-proj\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        custom.join(".cargo").join("config.toml"),
        "[build]\ntarget-dir = \"../custom-target-out\"\n",
    )
    .unwrap();
    make_cargo_target(&custom_out, 1200, 0, 0);

    // 5. Shared target used by two projects
    let shared_a = scan_root.join("shared-a");
    let shared_b = scan_root.join("shared-b");
    let shared_out = scan_root.join("shared-target");
    for (dir, name) in [(&shared_a, "shared-a"), (&shared_b, "shared-b")] {
        fs::create_dir_all(dir.join(".cargo")).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        fs::write(
            dir.join(".cargo").join("config.toml"),
            "[build]\ntarget-dir = \"../shared-target\"\n",
        )
        .unwrap();
    }
    make_cargo_target(&shared_out, 1500, 200, 0);

    // 6. Orphaned target (no Cargo.toml next to it)
    let orphan_parent = scan_root.join("deleted-project");
    make_cargo_target(&orphan_parent.join("target"), 800, 0, 0);

    // 7. Maven target (MUST be ignored!)
    let maven = scan_root.join("java-service");
    fs::create_dir_all(maven.join("target").join("classes")).unwrap();
    fs::write(maven.join("pom.xml"), "<project></project>").unwrap();
    write_bytes(
        &maven.join("target").join("classes").join("Main.class"),
        999,
    );

    // 8. Broken Cargo.toml (still discovered safely)
    let broken = scan_root.join("broken-manifest");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("Cargo.toml"), "[package\nthis is invalid toml").unwrap();
    make_cargo_target(&broken.join("target"), 300, 0, 0);

    // 9. Non-English UTF-8 names
    let intl = scan_root.join("プロジェクト-München-مشروع");
    fs::create_dir_all(&intl).unwrap();
    fs::write(
        intl.join("Cargo.toml"),
        "[package]\nname = \"intl-app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    make_cargo_target(&intl.join("target"), 450, 0, 0);

    // 10. Deep / long path
    let deep = scan_root
        .join("nested_alpha_folder")
        .join("nested_beta_folder")
        .join("nested_gamma_folder")
        .join("nested_delta_folder")
        .join("long-crate");
    fs::create_dir_all(&deep).unwrap();
    fs::write(
        deep.join("Cargo.toml"),
        "[package]\nname = \"long-crate\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    make_cargo_target(&deep.join("target"), 250, 0, 0);

    // 11. Junction/symlink pointing outside
    let fake_target_outside = outside.join("target");
    make_cargo_target(&fake_target_outside, 777, 0, 0);
    let link_holder = scan_root.join("linked-proj");
    fs::create_dir_all(&link_holder).unwrap();
    fs::write(
        link_holder.join("Cargo.toml"),
        "[package]\nname = \"linked-proj\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let link_path = link_holder.join("target");
    let link_created = create_dir_link(&link_path, &fake_target_outside);

    let cancel = AtomicBool::new(false);
    let (discovered, _warnings) =
        discover_targets(std::slice::from_ref(&scan_root), &[], &cancel, |_| {}).unwrap();
    let names: Vec<&str> = discovered.iter().map(|d| d.name.as_str()).collect();

    assert!(
        names.contains(&"plain-crate"),
        "missing plain-crate: {names:?}"
    );
    assert!(
        names.contains(&"my-workspace"),
        "missing workspace: {names:?}"
    );
    assert!(
        names.contains(&"desktop-app"),
        "missing tauri app: {names:?}"
    );
    assert!(
        names.contains(&"custom-proj"),
        "missing custom target project: {names:?}"
    );
    assert!(
        names.contains(&"deleted-project"),
        "missing orphan: {names:?}"
    );
    assert!(
        names.contains(&"broken-manifest"),
        "missing broken manifest project: {names:?}"
    );
    assert!(
        names.contains(&"intl-app"),
        "missing unicode project: {names:?}"
    );
    assert!(
        names.contains(&"long-crate"),
        "missing long-path project: {names:?}"
    );

    // Maven must NOT appear
    assert!(
        !names.contains(&"java-service"),
        "Maven target must be ignored: {names:?}"
    );

    // Shared target listed ONCE with BOTH owners
    let shared_entries: Vec<_> = discovered
        .iter()
        .filter(|d| d.target_path.ends_with("shared-target"))
        .collect();
    assert_eq!(
        shared_entries.len(),
        1,
        "shared target must be deduplicated"
    );
    assert_eq!(
        shared_entries[0].shared_projects.len(),
        2,
        "shared target must list both projects"
    );

    // Tauri detected
    let tauri_entry = discovered.iter().find(|d| d.name == "desktop-app").unwrap();
    assert!(tauri_entry.is_tauri);

    // Workspace detected
    let ws_entry = discovered
        .iter()
        .find(|d| d.name == "my-workspace")
        .unwrap();
    assert!(ws_entry.is_workspace);

    // Orphan detected
    let orphan_entry = discovered
        .iter()
        .find(|d| d.name == "deleted-project")
        .unwrap();
    assert!(orphan_entry.is_orphan);

    // Linked target pointing outside must NOT be discovered
    if link_created {
        assert!(is_reparse_or_symlink(&link_path));
        assert!(
            !names.contains(&"linked-proj"),
            "linked target must be ignored"
        );
    }
}

#[test]
fn cache_ratings_and_protected_files_cannot_be_deleted() {
    let tmp = TempDir::new().unwrap();
    let cargo_home = make_fake_cargo_home(tmp.path());
    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, cargo_home.clone(), tmp.path().join("rustup"));

    let scan_root = tmp.path().join("empty-root");
    fs::create_dir_all(&scan_root).unwrap();
    engine.add_scan_root(&scan_root).unwrap();
    engine.run_scan(None, |_| {}, |_| {}).unwrap();

    let cache = engine.list_cache_items().unwrap();
    let find_kind = |k: ItemKind| cache.iter().find(|i| i.kind == k).unwrap();

    assert_eq!(find_kind(ItemKind::RegistrySrc).safety, Safety::Safe);
    assert_eq!(find_kind(ItemKind::GitCheckout).safety, Safety::Safe);
    assert_eq!(
        find_kind(ItemKind::RegistryCache).safety,
        Safety::NeedsInternet
    );
    assert_eq!(
        find_kind(ItemKind::RegistryIndex).safety,
        Safety::NeedsInternet
    );
    assert_eq!(find_kind(ItemKind::GitDb).safety, Safety::NeedsInternet);

    let protected: Vec<_> = cache
        .iter()
        .filter(|i| i.kind == ItemKind::Protected || i.kind == ItemKind::Unknown)
        .collect();
    assert!(!protected.is_empty());
    for item in &protected {
        assert_eq!(item.safety, Safety::Keep);
    }

    // Attempt to build & run a plan containing protected items -> blocked, files untouched
    let prot_ids: Vec<u64> = protected.iter().map(|i| i.id).collect();
    let plan = engine.build_plan(&prot_ids).unwrap();
    assert_eq!(plan.deletable_bytes, 0);
    let summary = engine.run_plan(plan.id, |_| {}).unwrap();
    assert_eq!(summary.deleted_count, 0);
    assert_eq!(summary.skipped_count, prot_ids.len());

    assert!(cargo_home.join("bin").join("cargo.exe").is_file());
    assert!(cargo_home.join("config.toml").is_file());
    assert!(cargo_home.join("credentials.toml").is_file());
    assert!(cargo_home.join("mystery-dir").join("data.bin").is_file());
}

#[test]
fn safe_deletion_preserves_outside_files_and_handles_races() {
    let tmp = TempDir::new().unwrap();
    let scan_root = tmp.path().join("ws");
    let cargo_home = make_fake_cargo_home(tmp.path());
    let proj = scan_root.join("alpha");
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let keep_outside = tmp.path().join("must-survive.txt");
    write_bytes(&keep_outside, 123);
    make_cargo_target(&proj.join("target"), 1000, 400, 500);

    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, cargo_home.clone(), tmp.path().join("rustup"));
    engine.add_scan_root(&scan_root).unwrap();
    engine.run_scan(None, |_| {}, |_| {}).unwrap();

    let projects = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(projects.len(), 1);
    let inc_item = projects[0]
        .items
        .iter()
        .find(|i| i.kind == ItemKind::Incremental)
        .unwrap();
    assert_eq!(inc_item.safety, Safety::Safe);

    // Delete only incremental
    let plan = engine.build_plan(&[inc_item.id]).unwrap();
    let summary = engine.run_plan(plan.id, |_| {}).unwrap();
    assert_eq!(summary.deleted_count, 1);
    assert!(!proj
        .join("target")
        .join("debug")
        .join("incremental")
        .exists());
    // Surrounding files and debug deps MUST survive
    assert!(proj
        .join("target")
        .join("debug")
        .join("deps")
        .join("liba.rlib")
        .is_file());
    assert!(proj.join("Cargo.toml").is_file());
    assert!(keep_outside.is_file());

    // Race test: lock `.cargo-lock` AFTER previewing, BEFORE executing
    let debug_item = projects[0]
        .items
        .iter()
        .find(|i| i.kind == ItemKind::Profile && i.profile.as_deref() == Some("debug"))
        .unwrap();
    let lock_path = proj.join("target").join(".cargo-lock");
    fs::write(&lock_path, "").unwrap();
    let plan2 = engine.build_plan(&[debug_item.id]).unwrap();

    {
        use fs4::fs_std::FileExt;
        let lock_file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        lock_file.lock_exclusive().unwrap();

        let summary2 = engine.run_plan(plan2.id, |_| {}).unwrap();
        assert_eq!(summary2.deleted_count, 0, "busy target must be skipped");
        assert_eq!(summary2.entries[0].status, CleanEntryStatus::Skipped);
        assert!(proj.join("target").join("debug").exists());
        lock_file.unlock().unwrap();
    }

    // Race test: remove Cargo evidence AFTER previewing, BEFORE executing
    let release_item = projects[0]
        .items
        .iter()
        .find(|i| i.kind == ItemKind::Profile && i.profile.as_deref() == Some("release"))
        .unwrap();
    let plan3 = engine.build_plan(&[release_item.id]).unwrap();
    fs::remove_file(proj.join("target").join(".rustc_info.json")).unwrap();
    fs::remove_file(proj.join("target").join("CACHEDIR.TAG")).unwrap();
    fs::remove_file(proj.join("Cargo.toml")).unwrap();
    fs::remove_dir_all(proj.join("target").join("release").join(".fingerprint")).unwrap();
    fs::remove_dir_all(proj.join("target").join("debug").join(".fingerprint")).unwrap();

    let summary3 = engine.run_plan(plan3.id, |_| {}).unwrap();
    assert_eq!(
        summary3.deleted_count, 0,
        "target without Cargo evidence must be skipped"
    );
    assert!(proj.join("target").join("release").exists());
    assert!(keep_outside.is_file());

    // Direct refusal unit checks
    assert!(validate_deletion_target(
        &scan_root,
        None,
        ItemKind::Profile,
        Safety::SlowRebuild,
        std::slice::from_ref(&scan_root),
        &cargo_home
    )
    .is_err());

    assert!(validate_deletion_target(
        Path::new(if cfg!(windows) { r"C:\" } else { "/" }),
        None,
        ItemKind::Profile,
        Safety::SlowRebuild,
        std::slice::from_ref(&scan_root),
        &cargo_home
    )
    .is_err());

    // History logged
    let history = engine.list_cleanup_history().unwrap();
    assert_eq!(history.len(), 3);
}

#[test]
fn artifact_rescue_copies_installers_without_clobbering() {
    let tmp = TempDir::new().unwrap();
    let scan_root = tmp.path().join("apps");
    let rescue_dest = tmp.path().join("rescued");
    let proj = scan_root.join("my-tauri");
    fs::create_dir_all(proj.join("src-tauri")).unwrap();
    fs::write(
        proj.join("src-tauri").join("Cargo.toml"),
        "[package]\nname=\"my-tauri\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    fs::write(proj.join("src-tauri").join("tauri.conf.json"), "{}").unwrap();
    make_cargo_target(&proj.join("src-tauri").join("target"), 0, 0, 100);
    write_bytes(
        &proj
            .join("src-tauri")
            .join("target")
            .join("release")
            .join("my-tauri.exe"),
        512,
    );
    write_bytes(
        &proj
            .join("src-tauri")
            .join("target")
            .join("release")
            .join("bundle")
            .join("appimage")
            .join("my-tauri.AppImage"),
        1024,
    );

    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, tmp.path().join("ch"), tmp.path().join("ru"));
    engine.add_scan_root(&scan_root).unwrap();
    engine.run_scan(None, |_| {}, |_| {}).unwrap();

    let projs = engine.list_projects(&ProjectFilter::default()).unwrap();
    assert_eq!(projs[0].artifacts.len(), 2);

    // Pre-existing file with same name inside preserved profile subdir must not be overwritten.
    let release_dest = rescue_dest.join("release");
    fs::create_dir_all(&release_dest).unwrap();
    fs::write(release_dest.join("my-tauri.exe"), b"old").unwrap();

    let res = engine.rescue_artifacts(projs[0].id, &rescue_dest).unwrap();
    assert_eq!(res.copied.len(), 2);
    assert_eq!(fs::read(release_dest.join("my-tauri.exe")).unwrap(), b"old");
    assert!(release_dest.join("my-tauri-1.exe").is_file());
    assert!(release_dest
        .join("bundle")
        .join("appimage")
        .join("my-tauri.AppImage")
        .is_file());
}

#[test]
fn scan_cancellation_returns_cleanly() {
    let tmp = TempDir::new().unwrap();
    let scan_root = tmp.path().join("root");
    fs::create_dir_all(&scan_root).unwrap();
    let db = Database::open_in_memory().unwrap();
    let engine = Engine::open_with_homes(db, tmp.path().join("ch"), tmp.path().join("ru"));
    engine.add_scan_root(&scan_root).unwrap();

    let cancel = engine.cancel_handle();
    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    // Run discovery directly with pre-cancelled token
    let res = discover_targets(&[scan_root], &[], &cancel, |_| {});
    assert!(matches!(res, Err(ocm_core::CoreError::Cancelled)));
}

#[test]
fn running_exe_detection_matches_only_inside_target() {
    use ocm_core::safety::{find_running_exe_under, RunningExe};

    let sep = std::path::MAIN_SEPARATOR_STR;
    let target = if cfg!(windows) {
        r"d:\dev\my-app\target".to_string()
    } else {
        "/dev/my-app/target".to_string()
    };
    let inside = format!("{target}{sep}debug{sep}my-app.exe");
    let sibling = format!("{target}2{sep}debug{sep}other.exe");

    let exes_sibling = vec![RunningExe {
        name: "other.exe".into(),
        exe_norm: sibling,
    }];
    assert_eq!(find_running_exe_under(&exes_sibling, &target), None);

    let exes_inside = vec![RunningExe {
        name: "my-app.exe".into(),
        exe_norm: inside,
    }];
    assert_eq!(
        find_running_exe_under(&exes_inside, &target),
        Some("my-app.exe")
    );
}

#[test]
fn watcher_event_paths_collapse_to_same_project_root() {
    use ocm_core::engine::resolve_project_root_from_event;

    let tmp = TempDir::new().unwrap();
    let proj = tmp.path().join("my-crate");
    fs::create_dir_all(proj.join("src")).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname=\"my-crate\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    make_cargo_target(&proj.join("target"), 128, 64, 0);

    let r1 = resolve_project_root_from_event(&proj.join("Cargo.toml")).unwrap();
    let r2 = resolve_project_root_from_event(&proj.join("src").join("main.rs")).unwrap();
    let r3 = resolve_project_root_from_event(
        &proj
            .join("target")
            .join("debug")
            .join("deps")
            .join("liba.rlib"),
    )
    .unwrap();
    let r4 =
        resolve_project_root_from_event(&proj.join("target").join("debug").join("incremental"))
            .unwrap();

    assert_eq!(r1, proj);
    assert_eq!(r2, proj);
    assert_eq!(r3, proj);
    assert_eq!(r4, proj);
}

#[test]
fn recycle_bin_reports_zero_freed_bytes() {
    use ocm_core::cleaner::reported_freed_bytes;
    use ocm_core::DeleteMode;

    assert_eq!(reported_freed_bytes(DeleteMode::Permanent, 4096), 4096);
    assert_eq!(reported_freed_bytes(DeleteMode::RecycleBin, 4096), 0);
}

#[test]
fn global_cargo_config_and_env_target_dir_are_respected_outside_home() {
    use ocm_core::discovery::{discover_targets_with_config, find_custom_target_dir};

    let tmp = TempDir::new().unwrap();
    let cargo_home = tmp.path().join("custom-cargo-home");
    let external_projects = tmp.path().join("outside-home-projects");
    let proj = external_projects.join("ext-app");
    let global_target = tmp.path().join("global-shared-target");
    let env_target = tmp.path().join("env-override-target");
    let keep_outside = tmp.path().join("keep.txt");

    fs::create_dir_all(&cargo_home).unwrap();
    fs::create_dir_all(&proj).unwrap();
    fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname=\"ext-app\"\nversion=\"0.1.0\"\n",
    )
    .unwrap();
    write_bytes(&keep_outside, 32);

    fs::write(
        cargo_home.join("config.toml"),
        format!("[build]\ntarget-dir = '{}'\n", global_target.display()),
    )
    .unwrap();
    make_cargo_target(&global_target, 512, 128, 0);
    make_cargo_target(&env_target, 256, 0, 0);

    // Global CARGO_HOME config applies even when project is outside CARGO_HOME
    let resolved_global = find_custom_target_dir(&proj, Some(&cargo_home), None).unwrap();
    assert_eq!(resolved_global, global_target);

    // CARGO_TARGET_DIR takes precedence over global config
    let resolved_env = find_custom_target_dir(&proj, Some(&cargo_home), Some(&env_target)).unwrap();
    assert_eq!(resolved_env, env_target);

    // Local project `.cargo/config.toml` beats global config
    fs::create_dir_all(proj.join(".cargo")).unwrap();
    let local_target = proj.join("local-out");
    fs::write(
        proj.join(".cargo").join("config.toml"),
        "[build]\ntarget-dir = \"local-out\"\n",
    )
    .unwrap();
    let resolved_local = find_custom_target_dir(&proj, Some(&cargo_home), None).unwrap();
    assert_eq!(resolved_local, local_target);

    // Full discovery picks up the local/global target and preserves outside files
    fs::remove_file(proj.join(".cargo").join("config.toml")).unwrap();
    let cancel = AtomicBool::new(false);
    let (discovered, _) = discover_targets_with_config(
        &[external_projects],
        &[],
        Some(&cargo_home),
        None,
        &cancel,
        |_| {},
    )
    .unwrap();
    let ext = discovered.iter().find(|d| d.name == "ext-app").unwrap();
    assert!(ext.has_target);
    assert_eq!(
        ocm_core::safety::canonical_clean(&ext.target_path).unwrap(),
        ocm_core::safety::canonical_clean(&global_target).unwrap()
    );
    assert!(keep_outside.is_file());
}
