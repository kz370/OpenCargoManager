//! Safe, comment-preserving Cargo debug profile editor ("Reduce debug size").
//!
//! This is the ONLY module in OpenCargoManager allowed to write `Cargo.toml` or `config.toml`.
//! Guarantees:
//! - Edits ONLY 3 keys:
//!     1. `profile.dev.debug`
//!     2. `profile.dev.package."*".debug`
//!     3. `profile.dev.build-override.debug`
//! - Uses `toml_edit` so all comments, formatting, key order, and per-crate overrides survive.
//! - Always computes a preview diff first; writes only when explicitly confirmed.
//! - Backs up original values of those 3 keys in SQLite for selective Restore (undo).
//! - Warns on restore if any managed key was edited externally since apply.

use crate::error::{CoreError, Result};
use crate::model::{
    DebugProfilePreset, DebugProfilePreview, ProfileBackupRecord, ProfileKeyBackup, ProfileKeyValue,
};
use crate::safety::is_reparse_or_symlink;
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table, Value};

pub const KEY_DEV_DEBUG: &str = "profile.dev.debug";
pub const KEY_PKG_ALL_DEBUG: &str = "profile.dev.package.\"*\".debug";
pub const KEY_BUILD_OVERRIDE_DEBUG: &str = "profile.dev.build-override.debug";

pub const MANAGED_KEYS: [&str; 3] = [KEY_DEV_DEBUG, KEY_PKG_ALL_DEBUG, KEY_BUILD_OVERRIDE_DEBUG];

/// Returns the target TOML file for a project (workspace root `Cargo.toml` when inside a workspace).
pub fn resolve_project_manifest_path(project_root: &Path) -> Result<PathBuf> {
    let mut best_manifest = project_root.join("Cargo.toml");
    if !best_manifest.is_file() {
        return Err(CoreError::External(format!(
            "No Cargo.toml found at {}.",
            project_root.display()
        )));
    }
    if is_reparse_or_symlink(&best_manifest) {
        return Err(CoreError::SafetyRefused {
            path: best_manifest,
            reason: "Refusing to edit a symlinked Cargo.toml.".into(),
        });
    }

    // Walk up to find an enclosing workspace root Cargo.toml containing `[workspace]`.
    let mut current = project_root.parent();
    while let Some(dir) = current {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() && !is_reparse_or_symlink(&candidate) {
            if let Ok(text) = fs::read_to_string(&candidate) {
                if let Ok(doc) = text.parse::<DocumentMut>() {
                    if doc.contains_key("workspace") {
                        best_manifest = candidate;
                        break;
                    }
                }
            }
        }
        current = dir.parent();
    }

    Ok(best_manifest)
}

/// Returns the global Cargo config file path (`$CARGO_HOME/config.toml`).
pub fn resolve_global_config_path(cargo_home: &Path) -> PathBuf {
    cargo_home.join("config.toml")
}

/// Desired TOML value string for each managed key under a preset.
pub fn preset_entries(preset: DebugProfilePreset) -> [(&'static str, &'static str); 3] {
    match preset {
        DebugProfilePreset::Balanced => [
            (KEY_DEV_DEBUG, "true"),
            (KEY_PKG_ALL_DEBUG, "false"),
            (KEY_BUILD_OVERRIDE_DEBUG, "false"),
        ],
        DebugProfilePreset::Smallest => [
            (KEY_DEV_DEBUG, "\"line-tables-only\""),
            (KEY_PKG_ALL_DEBUG, "false"),
            (KEY_BUILD_OVERRIDE_DEBUG, "false"),
        ],
    }
}

/// Reads the raw TOML value representation for one of our 3 managed keys.
pub fn read_key_raw(doc: &DocumentMut, key: &str) -> Option<String> {
    let dev = doc.get("profile")?.as_table()?.get("dev")?.as_table()?;
    let item = match key {
        KEY_DEV_DEBUG => dev.get("debug"),
        KEY_PKG_ALL_DEBUG => dev
            .get("package")?
            .as_table()?
            .get("*")?
            .as_table()?
            .get("debug"),
        KEY_BUILD_OVERRIDE_DEBUG => dev.get("build-override")?.as_table()?.get("debug"),
        _ => None,
    }?;
    Some(item.to_string().trim().to_string())
}

fn ensure_table<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table> {
    if !parent.contains_key(key) {
        let mut t = Table::new();
        t.set_implicit(false);
        parent.insert(key, Item::Table(t));
    }
    parent
        .get_mut(key)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| {
            CoreError::External(format!(
                "Cannot edit `{key}` because it is not a TOML table."
            ))
        })
}

fn ensure_implicit_table<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table> {
    if !parent.contains_key(key) {
        let mut t = Table::new();
        t.set_implicit(true);
        parent.insert(key, Item::Table(t));
    }
    parent
        .get_mut(key)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| {
            CoreError::External(format!(
                "Cannot edit `{key}` because it is not a TOML table."
            ))
        })
}

fn parse_toml_scalar(raw: &str) -> Result<Value> {
    let trimmed = raw.trim();
    if trimmed == "true" {
        return Ok(Value::from(true));
    }
    if trimmed == "false" {
        return Ok(Value::from(false));
    }
    if let Ok(n) = trimmed.parse::<i64>() {
        return Ok(Value::from(n));
    }
    let tmp = format!("v = {trimmed}\n");
    let doc: DocumentMut = tmp
        .parse()
        .map_err(|e| CoreError::External(format!("Invalid TOML value `{trimmed}`: {e}")))?;
    doc.get("v")
        .and_then(Item::as_value)
        .cloned()
        .ok_or_else(|| CoreError::External(format!("Unsupported TOML value `{trimmed}`.")))
}

/// Sets one of our 3 managed keys while preserving comments, formatting, and sibling overrides.
pub fn write_key_raw(doc: &mut DocumentMut, key: &str, raw_value: &str) -> Result<()> {
    let val = parse_toml_scalar(raw_value)?;
    let profile = ensure_implicit_table(doc.as_table_mut(), "profile")?;
    let dev = ensure_table(profile, "dev")?;

    match key {
        KEY_DEV_DEBUG => {
            dev.insert("debug", value(val));
        }
        KEY_PKG_ALL_DEBUG => {
            let pkg = ensure_implicit_table(dev, "package")?;
            let star = ensure_table(pkg, "*")?;
            star.insert("debug", value(val));
        }
        KEY_BUILD_OVERRIDE_DEBUG => {
            let bo = ensure_table(dev, "build-override")?;
            bo.insert("debug", value(val));
        }
        _ => {
            return Err(CoreError::External(format!(
                "Refusing to modify unmanaged TOML key: {key}"
            )));
        }
    }
    Ok(())
}

/// Removes one of our 3 managed keys and prunes empty intermediate tables we created.
pub fn remove_key(doc: &mut DocumentMut, key: &str) {
    let Some(profile) = doc.get_mut("profile").and_then(Item::as_table_mut) else {
        return;
    };
    if let Some(dev) = profile.get_mut("dev").and_then(Item::as_table_mut) {
        match key {
            KEY_DEV_DEBUG => {
                dev.remove("debug");
            }
            KEY_PKG_ALL_DEBUG => {
                if let Some(pkg) = dev.get_mut("package").and_then(Item::as_table_mut) {
                    if let Some(star) = pkg.get_mut("*").and_then(Item::as_table_mut) {
                        star.remove("debug");
                        if star.is_empty() {
                            pkg.remove("*");
                        }
                    }
                    if pkg.is_empty() {
                        dev.remove("package");
                    }
                }
            }
            KEY_BUILD_OVERRIDE_DEBUG => {
                if let Some(bo) = dev.get_mut("build-override").and_then(Item::as_table_mut) {
                    bo.remove("debug");
                    if bo.is_empty() {
                        dev.remove("build-override");
                    }
                }
            }
            _ => {}
        }
        if dev.is_empty() {
            profile.remove("dev");
        }
    }
    if profile.is_empty() {
        doc.remove("profile");
    }
}

/// Reads file text if it exists (returns empty string if missing). Refuses symlinks.
fn read_target_file(path: &Path) -> Result<(bool, String)> {
    if !path.exists() {
        return Ok((false, String::new()));
    }
    if is_reparse_or_symlink(path) {
        return Err(CoreError::SafetyRefused {
            path: path.to_path_buf(),
            reason: "Refusing to modify a symlinked Cargo TOML file.".into(),
        });
    }
    let text = fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
    Ok((true, text))
}

/// Produces a simple readable unified-style line diff between `before` and `after`.
pub fn unified_diff(label: &str, before: &str, after: &str) -> String {
    if before == after {
        return String::new();
    }
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();

    // Trim matching prefix and suffix so the diff focuses tightly on changed lines.
    let mut prefix = 0;
    while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < a.len().saturating_sub(prefix)
        && suffix < b.len().saturating_sub(prefix)
        && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let ctx_start = prefix.saturating_sub(2);
    let a_end = a.len() - suffix;
    let b_end = b.len() - suffix;
    let ctx_after_end = (a_end + 2).min(a.len());

    let mut out = String::new();
    out.push_str(&format!("--- {label} (current)\n"));
    out.push_str(&format!("+++ {label} (after)\n"));

    for line in &a[ctx_start..prefix] {
        out.push_str(&format!(" {line}\n"));
    }
    for line in &a[prefix..a_end] {
        out.push_str(&format!("-{line}\n"));
    }
    for line in &b[prefix..b_end] {
        out.push_str(&format!("+{line}\n"));
    }
    for line in &a[a_end..ctx_after_end] {
        out.push_str(&format!(" {line}\n"));
    }
    out
}

/// Computes an apply preview (no writes).
pub fn build_apply_preview(
    file_path: &Path,
    is_global: bool,
    preset: DebugProfilePreset,
    existing_backup: Option<&ProfileBackupRecord>,
    cleanup_item_ids: Vec<u64>,
) -> Result<(DebugProfilePreview, String, Vec<ProfileKeyBackup>, bool)> {
    let (file_existed, before_text) = read_target_file(file_path)?;
    let mut doc: DocumentMut = if before_text.trim().is_empty() {
        DocumentMut::new()
    } else {
        before_text.parse().map_err(|e| {
            CoreError::External(format!("Failed to parse {}: {e}", file_path.display()))
        })?
    };

    let entries = preset_entries(preset);
    let mut keys = Vec::with_capacity(3);
    let mut backup_keys = Vec::with_capacity(3);

    for (key, desired) in entries {
        let current = read_key_raw(&doc, key);
        let changed = current.as_deref() != Some(desired);
        keys.push(ProfileKeyValue {
            key: key.to_string(),
            current: current.clone(),
            next: Some(desired.to_string()),
            changed,
        });

        // Keep the very first pre-OCM original value when switching presets.
        let original_value = existing_backup
            .and_then(|b| b.keys.iter().find(|k| k.key == key))
            .map(|k| k.original_value.clone())
            .unwrap_or(current);

        backup_keys.push(ProfileKeyBackup {
            key: key.to_string(),
            original_value,
            applied_value: desired.to_string(),
        });

        write_key_raw(&mut doc, key, desired)?;
    }

    let after_text = doc.to_string();
    let has_changes = keys.iter().any(|k| k.changed);
    let label = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Cargo.toml");
    let diff = unified_diff(label, &before_text, &after_text);

    let mut warnings = vec![
        "Your next debug build will be a full rebuild because profile settings changed."
            .to_string(),
        "Old debug build files stay on disk until you clean them using the normal preview flow."
            .to_string(),
    ];
    if is_global {
        warnings.push(
            "Settings in CARGO_HOME/config.toml override Cargo.toml across all Rust projects."
                .to_string(),
        );
    }
    if !file_existed {
        warnings.push(format!(
            "{} does not exist yet and will be created when you apply.",
            file_path.display()
        ));
    }

    let preview = DebugProfilePreview {
        file_path: file_path.to_string_lossy().to_string(),
        file_exists: file_existed,
        is_global,
        action: "apply".into(),
        preset: Some(preset),
        keys,
        diff,
        has_changes,
        has_backup: existing_backup.is_some(),
        backup_preset: existing_backup.map(|b| b.preset.clone()),
        warnings,
        modified_since_apply: vec![],
        cleanup_item_ids,
    };

    let orig_file_existed = existing_backup
        .map(|b| b.file_existed)
        .unwrap_or(file_existed);
    Ok((preview, after_text, backup_keys, orig_file_existed))
}

/// Computes a selective restore preview (no writes).
/// Warns if any managed key was edited externally since apply.
pub fn build_restore_preview(
    file_path: &Path,
    backup: &ProfileBackupRecord,
    cleanup_item_ids: Vec<u64>,
) -> Result<(DebugProfilePreview, String)> {
    let (file_exists, before_text) = read_target_file(file_path)?;
    let mut doc: DocumentMut = if before_text.trim().is_empty() {
        DocumentMut::new()
    } else {
        before_text.parse().map_err(|e| {
            CoreError::External(format!("Failed to parse {}: {e}", file_path.display()))
        })?
    };

    let mut keys = Vec::with_capacity(backup.keys.len());
    let mut modified_since_apply = Vec::new();

    for bk in &backup.keys {
        let current = read_key_raw(&doc, &bk.key);
        if current.as_deref() != Some(bk.applied_value.as_str()) {
            modified_since_apply.push(bk.key.clone());
        }
        let changed = current != bk.original_value;
        keys.push(ProfileKeyValue {
            key: bk.key.clone(),
            current,
            next: bk.original_value.clone(),
            changed,
        });

        match &bk.original_value {
            Some(orig) => write_key_raw(&mut doc, &bk.key, orig)?,
            None => remove_key(&mut doc, &bk.key),
        }
    }

    let after_text = doc.to_string();
    let has_changes = keys.iter().any(|k| k.changed);
    let label = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Cargo.toml");
    let diff = unified_diff(label, &before_text, &after_text);

    let mut warnings = vec![
        "Only the 3 debug profile keys changed by OpenCargoManager will be restored.".to_string(),
        "Your next debug build will be a full rebuild after restoring.".to_string(),
    ];
    if !modified_since_apply.is_empty() {
        warnings.push(format!(
            "These keys were edited since you applied the preset and will be overwritten: {}.",
            modified_since_apply.join(", ")
        ));
    }

    let preview = DebugProfilePreview {
        file_path: file_path.to_string_lossy().to_string(),
        file_exists,
        is_global: backup.is_global,
        action: "restore".into(),
        preset: None,
        keys,
        diff,
        has_changes,
        has_backup: true,
        backup_preset: Some(backup.preset.clone()),
        warnings,
        modified_since_apply,
        cleanup_item_ids,
    };

    Ok((preview, after_text))
}

/// Writes `content` to `file_path` atomically (temp file in same folder + rename).
pub fn write_toml_atomic(file_path: &Path, content: &str) -> Result<()> {
    if is_reparse_or_symlink(file_path) {
        return Err(CoreError::SafetyRefused {
            path: file_path.to_path_buf(),
            reason: "Refusing to write to a symlinked TOML file.".into(),
        });
    }
    if let Some(parent) = file_path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    let tmp_name = format!(
        ".{}.ocm-tmp",
        file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("cargo")
    );
    let tmp_path = file_path.with_file_name(tmp_name);
    fs::write(&tmp_path, content).map_err(|e| CoreError::io(&tmp_path, e))?;
    if let Err(e) = fs::rename(&tmp_path, file_path) {
        // On Windows rename fails if destination exists; fall back to direct copy+remove.
        if let Err(e2) = fs::copy(&tmp_path, file_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(CoreError::External(format!(
                "Failed to update {}: {e} / {e2}",
                file_path.display()
            )));
        }
        let _ = fs::remove_file(&tmp_path);
    }
    Ok(())
}
