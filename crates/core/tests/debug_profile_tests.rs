use ocm_core::db::Database;
use ocm_core::debug_profile::{
    build_apply_preview, build_restore_preview, read_key_raw, resolve_project_manifest_path,
    KEY_BUILD_OVERRIDE_DEBUG, KEY_DEV_DEBUG, KEY_PKG_ALL_DEBUG,
};
use ocm_core::{DebugProfilePreset, Engine, ProfileBackupRecord};
use std::fs;
use tempfile::tempdir;
use toml_edit::DocumentMut;

#[test]
fn preserves_comments_formatting_and_per_crate_overrides() {
    let dir = tempdir().unwrap();
    let manifest = dir.path().join("Cargo.toml");
    let original = r#"# Top comment that must stay
[package]
name = "demo"
version = "0.1.0"

# Existing dev profile settings
[profile.dev]
opt-level = 1 # inline comment

# Keep per-crate override untouched
[profile.dev.package.serde]
opt-level = 3
debug = true
"#;
    fs::write(&manifest, original).unwrap();

    let (preview, after, backup_keys, orig_existed) =
        build_apply_preview(&manifest, false, DebugProfilePreset::Smallest, None, vec![]).unwrap();
    assert!(preview.has_changes);
    assert!(orig_existed);
    assert!(preview.diff.contains("line-tables-only"));

    // Verify comments, formatting, existing opt-level, and per-crate override survive
    assert!(after.contains("# Top comment that must stay"));
    assert!(after.contains("# Existing dev profile settings"));
    assert!(after.contains("opt-level = 1 # inline comment"));
    assert!(after.contains("# Keep per-crate override untouched"));
    assert!(after.contains("[profile.dev.package.serde]"));

    let doc: DocumentMut = after.parse().unwrap();
    assert_eq!(
        read_key_raw(&doc, KEY_DEV_DEBUG).as_deref(),
        Some("\"line-tables-only\"")
    );
    assert_eq!(
        read_key_raw(&doc, KEY_PKG_ALL_DEBUG).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_key_raw(&doc, KEY_BUILD_OVERRIDE_DEBUG).as_deref(),
        Some("false")
    );
    assert_eq!(
        doc["profile"]["dev"]["package"]["serde"]["opt-level"].as_integer(),
        Some(3)
    );
    assert_eq!(
        doc["profile"]["dev"]["package"]["serde"]["debug"].as_bool(),
        Some(true)
    );

    // Verify restore brings back original unset keys cleanly
    fs::write(&manifest, &after).unwrap();
    let backup = ProfileBackupRecord {
        file_path: manifest.to_string_lossy().to_string(),
        is_global: false,
        preset: "smallest".into(),
        file_existed: true,
        keys: backup_keys,
        applied_at: 100,
    };
    let (rpreview, restored) = build_restore_preview(&manifest, &backup, vec![]).unwrap();
    assert!(rpreview.modified_since_apply.is_empty());
    let rdoc: DocumentMut = restored.parse().unwrap();
    assert_eq!(read_key_raw(&rdoc, KEY_DEV_DEBUG), None);
    assert_eq!(read_key_raw(&rdoc, KEY_PKG_ALL_DEBUG), None);
    assert_eq!(read_key_raw(&rdoc, KEY_BUILD_OVERRIDE_DEBUG), None);
    assert_eq!(rdoc["profile"]["dev"]["opt-level"].as_integer(), Some(1));
    assert!(restored.contains("# Top comment that must stay"));
    assert!(restored.contains("[profile.dev.package.serde]"));
}

#[test]
fn workspace_member_resolves_to_workspace_root_manifest() {
    let dir = tempdir().unwrap();
    let ws_root = dir.path().join("ws");
    let member = ws_root.join("crates").join("app");
    fs::create_dir_all(&member).unwrap();
    fs::write(
        ws_root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/app\"]\n",
    )
    .unwrap();
    fs::write(
        member.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let resolved = resolve_project_manifest_path(&member).unwrap();
    assert_eq!(resolved, ws_root.join("Cargo.toml"));
}

#[test]
fn missing_global_config_is_created_and_restored_cleanly() {
    let dir = tempdir().unwrap();
    let cargo_home = dir.path().join("cargo-home");
    let rustup_home = dir.path().join("rustup-home");
    let db = Database::open(&dir.path().join("ocm.db")).unwrap();
    let engine = Engine::open_with_homes(db, cargo_home.clone(), rustup_home);
    let config_path = cargo_home.join("config.toml");

    // Preview does not create the file
    let preview = engine
        .preview_debug_profile(None, DebugProfilePreset::Balanced)
        .unwrap();
    assert!(!preview.file_exists);
    assert!(!config_path.exists());
    assert!(preview.warnings.iter().any(|w| w.contains("override")));

    // Apply creates config.toml with Balanced preset
    engine
        .apply_debug_profile(None, DebugProfilePreset::Balanced)
        .unwrap();
    assert!(config_path.exists());
    let content = fs::read_to_string(&config_path).unwrap();
    let doc: DocumentMut = content.parse().unwrap();
    assert_eq!(read_key_raw(&doc, KEY_DEV_DEBUG).as_deref(), Some("true"));
    assert_eq!(
        read_key_raw(&doc, KEY_PKG_ALL_DEBUG).as_deref(),
        Some("false")
    );
    assert_eq!(
        read_key_raw(&doc, KEY_BUILD_OVERRIDE_DEBUG).as_deref(),
        Some("false")
    );

    // Restore removes the newly created empty config.toml
    engine.restore_debug_profile(None).unwrap();
    assert!(!config_path.exists());
}

#[test]
fn restore_warns_when_managed_key_was_edited_since_apply() {
    let dir = tempdir().unwrap();
    let manifest = dir.path().join("Cargo.toml");
    fs::write(
        &manifest,
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let (_, after, backup_keys, _) =
        build_apply_preview(&manifest, false, DebugProfilePreset::Balanced, None, vec![]).unwrap();
    // Simulate user editing profile.dev.debug manually after apply
    let edited = after.replace("debug = true", "debug = 1");
    fs::write(&manifest, &edited).unwrap();

    let backup = ProfileBackupRecord {
        file_path: manifest.to_string_lossy().to_string(),
        is_global: false,
        preset: "balanced".into(),
        file_existed: true,
        keys: backup_keys,
        applied_at: 200,
    };
    let (rpreview, _) = build_restore_preview(&manifest, &backup, vec![]).unwrap();
    assert!(rpreview
        .modified_since_apply
        .contains(&KEY_DEV_DEBUG.to_string()));
    assert!(rpreview.warnings.iter().any(|w| w.contains("edited since")));
}
