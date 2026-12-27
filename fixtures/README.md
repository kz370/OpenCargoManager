# Test Fixtures

All fixture scenarios described in `CargoKeeperPlan.md` (Section 7) are constructed
dynamically inside isolated temp directories by `crates/core/tests/safety_tests.rs`
so tests never risk deleting checked-in files and run cleanly on Windows, Linux, and macOS:

- Plain crate (`Cargo.toml` + `target/`)
- Workspace (`[workspace]` + member crate)
- Tauri app (`src-tauri/tauri.conf.json` + `.exe` and `.msi` / `.AppImage` bundle artifacts)
- Custom `target-dir` (`.cargo/config.toml`)
- Shared `target-dir` referenced by two separate projects
- Orphaned `target/` (Cargo evidence without sibling `Cargo.toml`)
- Maven `target/` (`pom.xml` + `target/classes`, must be ignored)
- Broken `Cargo.toml`
- Non-English UTF-8 paths (`プロジェクト-München-مشروع`)
- Deeply nested long paths
- Junction / symlink pointing outside the scan root
