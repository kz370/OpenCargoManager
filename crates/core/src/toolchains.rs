use crate::model::ToolchainInfo;
use crate::sizing::dir_size;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

fn hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Lists installed `rustup` toolchains, their installed targets, and disk usage.
/// Gracefully returns an empty list if `rustup` is not installed.
pub fn list_toolchains(rustup_home: &Path, cancel: &AtomicBool) -> Vec<ToolchainInfo> {
    let Ok(output) = hidden_command("rustup")
        .args(["toolchain", "list"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();
    let toolchains_dir = rustup_home.join("toolchains");

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        let rest = parts.collect::<Vec<_>>().join(" ");
        let is_default = rest.contains("default");
        let is_active = rest.contains("active");

        let tc_path = toolchains_dir.join(name);
        let (path_opt, bytes_opt) = if tc_path.is_dir() {
            let bytes = dir_size(&tc_path, cancel).ok().map(|r| r.bytes);
            (Some(tc_path), bytes)
        } else {
            (None, None)
        };

        let targets = list_targets_for_toolchain(name);

        results.push(ToolchainInfo {
            name: name.to_string(),
            is_default,
            is_active,
            bytes: bytes_opt,
            targets,
            path: path_opt,
        });
    }

    results
}

fn list_targets_for_toolchain(toolchain: &str) -> Vec<String> {
    let Ok(output) = hidden_command("rustup")
        .args(["target", "list", "--installed", "--toolchain", toolchain])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}
