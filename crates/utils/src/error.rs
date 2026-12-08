use std::path::{Path, PathBuf};

/// Converts an absolute file path to be relative to the project root.
pub fn relative_to_project(file_path: &str) -> String {
    inner_relative_to_project(file_path).unwrap_or(file_path.to_string())
}

fn inner_relative_to_project(file_path: &str) -> Option<String> {
    let mut root = PathBuf::from(file_path);
    while root.parent().is_some() {
        let cargo_toml = root.join("Cargo.toml");
        if cargo_toml.exists() {
            let parent_root = root.parent().unwrap();
            return Path::new(file_path)
                .strip_prefix(parent_root)
                .ok()
                .map(|p| p.to_string_lossy().to_string());
        }
        root.pop();
    }
    None
}

#[macro_export]
macro_rules! mol_error_internal {
    ($msg:expr) => {
        format!(
            "!!internal_error!! {} at {}:{}",
            $msg,
            $crate::error::relative_to_project(file!()),
            line!()
        )
        .into_boxed_str()
    };
}
