//! На Android системних вікон `rfd` немає: файли відкриває й зберігає `droid`. Тут лише такі самі назви, щоб спільний код збирався.
use std::path::{Path, PathBuf};
pub struct FileDialog;
impl FileDialog {
    pub fn new() -> Self { Self }
    pub fn add_filter<S: AsRef<str>>(self, _: impl Into<String>, _: &[S]) -> Self { self }
    pub fn set_title(self, _: impl Into<String>) -> Self { self }
    pub fn set_directory(self, _: impl AsRef<Path>) -> Self { self }
    pub fn set_file_name(self, _: impl Into<String>) -> Self { self }
    pub fn pick_file(self) -> Option<PathBuf> { None }
    pub fn save_file(self) -> Option<PathBuf> { None }
}
