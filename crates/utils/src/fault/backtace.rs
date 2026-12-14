use backtrace::Backtrace as BtBacktrace;
use std::{fmt::Display, path::Path};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Backtrace {
    pub symbols: Box<[Symbol]>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Symbol {
    pub colno: Option<u32>,
    pub lineno: Option<u32>,
    pub name: Option<Vec<u8>>,
    pub filename: Option<Box<Path>>,
}

impl Backtrace {
    pub fn try_capture() -> Option<Self> {
        Self::try_from_raw(BtBacktrace::new())
    }

    pub fn capture_or_empty() -> Self {
        Self::try_from_raw(BtBacktrace::new()).unwrap_or(Self {
            symbols: Box::from([]),
        })
    }

    pub fn get(&self, n: usize) -> Option<&Symbol> {
        self.symbols.get(n)
    }

    fn try_from_raw(std: BtBacktrace) -> Option<Self> {
        let symbols: Box<[Symbol]> = std
            .frames()
            .iter()
            .flat_map(|frame| frame.symbols().iter())
            .map(|sym| Symbol {
                colno: sym.colno(),
                lineno: sym.lineno(),
                name: sym.name().map(|n| n.as_bytes().to_vec()),
                filename: sym.filename().map(|p| p.into()),
            })
            .collect();

        if symbols.is_empty() {
            None
        } else {
            Some(Self { symbols })
        }
    }
}

impl Display for Symbol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.colno, self.lineno, &self.filename) {
            (None, None, Some(file)) => display_path(file).fmt(f),
            (Some(col), None, Some(file)) => format_args!("{}:?:{col}", display_path(file)).fmt(f),
            (None, Some(line), Some(file)) => format_args!("{}:{line}", display_path(file)).fmt(f),
            (Some(col), Some(line), Some(file)) => {
                format_args!("{}:{line}:{col}", display_path(file)).fmt(f)
            }

            _ => Ok(()),
        }
    }
}

struct DisplayPath<'a>(&'a Path);

fn display_path<'a>(path: &'a Path) -> DisplayPath<'a> {
    DisplayPath(path)
}
impl<'a> Display for DisplayPath<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.to_string_lossy().fmt(f)
    }
}
