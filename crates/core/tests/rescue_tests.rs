use ocm_core::cleaner::{
    compute_default_rescue_dest, default_data_dir, dir_size_bytes, effective_rescue_base_dir,
    format_rescue_timestamp, project_rescue_slug, rescue_artifacts_structured,
};
use ocm_core::{ArtifactInfo, ProjectRecord, Safety};
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn dummy_project(name: &str, root: PathBuf, target: PathBuf, is_orphan: bool) -> ProjectRecord {
    ProjectRecord {
        id: 1,
        root_path: root,
        name: name.into(),
        target_path: target,
        shared_projects: vec![],
        is_tauri: false,
        is_workspace: false,
        is_orphan,
        has_target: true,
        total_bytes: 0,
        last_modified: 0,
        last_seen: 0,
        in_use: false,
        in_use_reason: None,
        safety: Safety::SlowRebuild,
        items: vec![],
        artifacts: vec![],
    }
}

#[test]
fn default_data_dir_uses_user_home_and_drives_rescue_base() {
    let def = default_data_dir();
    assert_eq!(
        def.file_name().and_then(|n| n.to_str()),
        Some("OpenCargoManager")
    );
    if let Some(home) = dirs::home_dir() {
        assert_eq!(def, home.join("OpenCargoManager"));
    }

    assert_eq!(
        effective_rescue_base_dir(r"D:\MyOCM", ""),
        PathBuf::from(r"D:\MyOCM").join("Rescued")
    );
    assert_eq!(
        effective_rescue_base_dir(r"D:\MyOCM", r"E:\Backups\Rust"),
        PathBuf::from(r"E:\Backups\Rust")
    );
}

#[test]
fn default_rescue_dest_keeps_same_names_apart_and_handles_orphans() {
    let ts = 1_766_810_400; // deterministic UTC stamp
    let expected_stamp = format_rescue_timestamp(ts);
    assert_eq!(expected_stamp.len(), 15);
    assert!(expected_stamp.contains('_'));

    let p1 = dummy_project(
        "demo",
        PathBuf::from(r"D:\work\team-a\demo"),
        PathBuf::from(r"D:\work\team-a\demo\target"),
        false,
    );
    let p2 = dummy_project(
        "demo",
        PathBuf::from(r"D:\work\team-b\demo"),
        PathBuf::from(r"D:\work\team-b\demo\target"),
        false,
    );
    let slug1 = project_rescue_slug(&p1.name, &p1.root_path);
    let slug2 = project_rescue_slug(&p2.name, &p2.root_path);
    assert_ne!(slug1, slug2);

    let d1 = compute_default_rescue_dest(&p1, r"D:\OCMData", "", "base", ts);
    let d2 = compute_default_rescue_dest(&p2, r"D:\OCMData", "", "base", ts);
    assert_eq!(
        d1,
        PathBuf::from(r"D:\OCMData")
            .join("Rescued")
            .join(&slug1)
            .join(&expected_stamp)
    );
    assert_ne!(d1, d2);

    // inProject uses <project root>/rescue-artifacts for normal projects
    let in_proj = compute_default_rescue_dest(&p1, r"D:\OCMData", "", "inProject", ts);
    assert_eq!(in_proj, p1.root_path.join("rescue-artifacts"));

    // Orphaned projects ALWAYS use base folder even when mode is inProject
    let orphan = dummy_project(
        "demo",
        PathBuf::from(r"D:\old\target"),
        PathBuf::from(r"D:\old\target"),
        true,
    );
    let orphan_dest = compute_default_rescue_dest(&orphan, r"D:\OCMData", "", "inProject", ts);
    assert!(orphan_dest.starts_with(PathBuf::from(r"D:\OCMData").join("Rescued")));
}

#[test]
fn rescue_preserves_profiles_triples_and_refuses_target_dest() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("proj").join("target");
    let rel_dir = target.join("release");
    let triple_dir = target.join("x86_64-pc-windows-msvc").join("release");
    fs::create_dir_all(&rel_dir).unwrap();
    fs::create_dir_all(&triple_dir).unwrap();
    // Mark as Cargo target evidence
    fs::write(target.join(".rustc_info.json"), "{}").unwrap();

    let a1 = rel_dir.join("app.exe");
    let a2 = triple_dir.join("app.exe");
    fs::write(&a1, b"host-release").unwrap();
    fs::write(&a2, b"triple-release").unwrap();

    let artifacts = vec![
        ArtifactInfo {
            path: a1,
            name: "app.exe".into(),
            bytes: 12,
            extension: "exe".into(),
            profile: Some("release".into()),
        },
        ArtifactInfo {
            path: a2,
            name: "app.exe".into(),
            bytes: 14,
            extension: "exe".into(),
            profile: Some("release".into()),
        },
    ];

    // Refuse destination inside known target directory
    let inside_known = target.join("rescue-here");
    let err = rescue_artifacts_structured(
        &artifacts,
        Some(&target),
        &inside_known,
        std::slice::from_ref(&target),
    );
    assert!(err.is_err());
    assert!(!inside_known.exists());

    // Refuse destination inside Cargo-evidenced target/ even if not listed
    let err2 = rescue_artifacts_structured(&artifacts, Some(&target), &inside_known, &[]);
    assert!(err2.is_err());

    // Valid rescue outside target preserves profile & target triple subdirs
    let safe_dest = dir
        .path()
        .join("Rescued")
        .join("proj")
        .join("2026-12-27_0600");
    let res = rescue_artifacts_structured(
        &artifacts,
        Some(&target),
        &safe_dest,
        std::slice::from_ref(&target),
    )
    .unwrap();
    assert_eq!(res.copied.len(), 2);
    assert_eq!(
        fs::read(safe_dest.join("release").join("app.exe")).unwrap(),
        b"host-release"
    );
    assert_eq!(
        fs::read(
            safe_dest
                .join("x86_64-pc-windows-msvc")
                .join("release")
                .join("app.exe")
        )
        .unwrap(),
        b"triple-release"
    );
    assert_eq!(dir_size_bytes(&dir.path().join("Rescued")), 26);
}
