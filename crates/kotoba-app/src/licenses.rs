//! The notices of what Kotoba is made with (`scripts/licenses.R` gathers
//! them), carried in the app and shown from About.

static NOTICES: &[u8] = include_bytes!("../assets/licenses.txt");

/// Written down where nothing of the person's is, and opened. A product that
/// shows files itself opens them in a tab of its own.
pub fn show() {
    let path = kotoba_core::paths::cache_dir().join("licenses.txt");
    let _ = kotoba_core::paths::ensure_dirs();
    if std::fs::read(&path).ok().as_deref() == Some(NOTICES) || std::fs::write(&path, NOTICES).is_ok() {
        crate::sys::open_path(&path);
    }
}
