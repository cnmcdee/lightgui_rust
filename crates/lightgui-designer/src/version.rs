//! Build-time version info for Help -> About (baked in by build.rs).

/// Short git commit hash baked in at build time, or "unknown".
pub const GIT_HASH: &str = env!("LIGHTGUI_GIT_HASH");
/// UTC build date (YYYY-MM-DD) baked in at build time, or "unknown".
pub const BUILD_DATE: &str = env!("LIGHTGUI_BUILD_DATE");
/// Crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One-line version string, e.g. "0.1.0 (commit 71ee85d, built 2026-11-29)".
pub fn version_string() -> String {
    format!("{VERSION} (commit {GIT_HASH}, built {BUILD_DATE})")
}
