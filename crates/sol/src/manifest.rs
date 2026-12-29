//! `Sol.toml` (PROJECT.md 1): what it says, and its faults with their line.

use std::ops::Range;

#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use tokenizer::error::TokenFault;
use tokenizer::token::TokenKind;
use toml::Spanned;
use toml::de::{DeTable, DeValue};
use utils::collections::shared_str::SharedStrFactory;
use utils::define_tagged_enum;
use utils::similar::closest;
use utils::span::{FileId, Span, SpanLine};

pub(crate) const FILE_NAME: &str = "Sol.toml";
pub(crate) const EDITION: &str = "2026";

const TABLES: [&str; 7] = [
    "info",
    "dependencies",
    "profile",
    "runtime",
    "strict",
    "capabilities",
    "grants",
];
const INFO_KEYS: [&str; 5] = ["name", "kind", "version", "edition", "level"];
const PROFILE_KEYS: [&str; 10] = [
    "release",
    "overflow",
    "panic",
    "lto",
    "strip",
    "codegenUnits",
    "debugInfo",
    "incremental",
    "constFuel",
    "instantiationDepth",
];

define_tagged_enum! {
    /// What is wrong with a project's `Sol.toml`.
    #[derive(Debug, Clone, Error)]
    pub(crate) enum ManifestFaultKind => ManifestFaultTag {
        #[error("there is no `Sol.toml` in `{0}` or a folder above it: `sol init` makes a project")]
        MissingManifest(Box<str>),

        #[error("{0}")]
        InvalidManifest(Box<str>),

        #[error("{0}")]
        UnknownManifestKey(Box<str>),

        #[error("{0} is not built yet")]
        UnsupportedManifestKey(Box<str>),

        #[error("`{0}` is not a name a crate can have")]
        BadCrateName(Box<str>),

        #[error("a `{kind}` needs `src/{file}.sol`")]
        KindMismatch { kind: &'static str, file: &'static str },

        #[error("the edition `{0}` is not one of this `sol`, which has `2026`")]
        UnsupportedEdition(Box<str>),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ManifestFault {
    span: Span,
    kind: ManifestFaultKind,
    mode: FaultMode,
    details: Details,
    #[cfg(debug_assertions)]
    backtrace: Backtrace,
}

impl Faultable<ManifestFaultKind> for ManifestFault {
    fn kind(&self) -> &ManifestFaultKind {
        &self.kind
    }

    fn span(&self) -> &Span {
        &self.span
    }

    fn mode(&self) -> &FaultMode {
        &self.mode
    }

    fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn details(&self) -> &Details {
        &self.details
    }

    fn details_mut(&mut self) -> &mut Details {
        &mut self.details
    }

    #[cfg(debug_assertions)]
    fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn new_fault(kind: ManifestFaultKind, span: Span, mode: FaultMode) -> Self {
        Self {
            details: Details::default(),
            span,
            kind,
            mode,
            #[cfg(debug_assertions)]
            backtrace: Backtrace::capture_or_empty(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Bin,
    Lib,
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Bin => "bin",
            Self::Lib => "lib",
        }
    }

    /// The file in `src/` that the kind needs, without its extension.
    pub(crate) fn root_file(self) -> &'static str {
        match self {
            Self::Bin => "main",
            Self::Lib => "lib",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    /// Where `kind` is written, for what the folder says against it.
    pub(crate) kind_span: Span,
}

/// `true` for a name another crate can import: an identifier that is not `std`.
pub(crate) fn is_crate_name(name: &str) -> bool {
    let mut faults: Vec<TokenFault> = vec![];
    let tokens = tokenizer::tokens(
        name.as_bytes(),
        FileId::ERROR,
        &mut SharedStrFactory::new(),
        &mut faults,
    );
    let [token] = &*tokens else {
        return false;
    };
    let TokenKind::Ident(ident) = &token.kind else {
        return false;
    };
    faults.is_empty() && ident.to_string() == name && name != "std"
}

/// The fault of a name that no crate can have, with one that fits.
pub(crate) fn bad_crate_name(name: &str, span: Span) -> ManifestFault {
    let fault = ManifestFault::new_error(ManifestFaultKind::BadCrateName(name.into()), span);
    match suggested_name(name) {
        Some(other) => fault.with_note(format!("a name that fits: `{other}`")),
        None => fault,
    }
}

/// `my-app` is `myApp`.
fn suggested_name(name: &str) -> Option<String> {
    let mut suggested = String::new();
    for word in name.split(|ch: char| !ch.is_alphanumeric() && ch != '_') {
        let mut chars = word.chars();
        let Some(first) = chars.next() else {
            continue;
        };
        if suggested.is_empty() {
            suggested.push(first);
        } else {
            suggested.extend(first.to_uppercase());
        }
        suggested.push_str(chars.as_str());
    }
    if suggested.starts_with(|ch: char| ch.is_numeric()) {
        suggested.insert_str(0, "app");
    } else if !suggested.is_empty() && !is_crate_name(&suggested) {
        suggested.push_str("App");
    }
    is_crate_name(&suggested).then_some(suggested)
}

/// Reads the text of a `Sol.toml`, which is `file` in the sources its faults are shown from.
pub(crate) fn parse(text: &str, file: FileId) -> Result<Manifest, Vec<ManifestFault>> {
    let mut reader = Reader {
        text,
        file,
        faults: vec![],
    };
    let table = match DeTable::parse(text) {
        Ok(table) => table,
        Err(error) => {
            let span = error.span().unwrap_or_default();
            reader.invalid(format!("not TOML: {}", error.message()), span);
            return Err(reader.faults);
        }
    };
    let manifest = reader.manifest(table.get_ref());
    match manifest {
        Some(manifest) if reader.faults.is_empty() => Ok(manifest),
        _ => {
            reader
                .faults
                .sort_by_key(|fault| (fault.span.start.line, fault.span.start.offset));
            Err(reader.faults)
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    file: FileId,
    faults: Vec<ManifestFault>,
}

type Key<'a> = Spanned<std::borrow::Cow<'a, str>>;
type Value<'a> = Spanned<DeValue<'a>>;

impl Reader<'_> {
    fn manifest(&mut self, table: &DeTable<'_>) -> Option<Manifest> {
        let mut info = None;
        for (key, value) in table {
            match key.get_ref().as_ref() {
                "info" => info = Some(value),
                "dependencies" => self.dependencies(value),
                "profile" => self.profile(value),
                "runtime" => self.runtime(value),
                "strict" | "capabilities" | "grants" => {
                    self.unsupported(format!("`[{}]`", key.get_ref()), key.span());
                }
                _ => self.unknown(key, "`Sol.toml`", &TABLES),
            }
        }
        let Some(info) = info else {
            self.invalid("there is no `[info]`".into(), 0..0);
            return None;
        };
        self.info(info)
    }

    fn info(&mut self, value: &Value<'_>) -> Option<Manifest> {
        let table = self.table(value, "info")?;
        for (key, _) in table {
            match key.get_ref().as_ref() {
                "name" | "kind" | "version" | "edition" => {}
                "level" => self.unsupported("`level`".into(), key.span()),
                _ => self.unknown(key, "`[info]`", &INFO_KEYS),
            }
        }

        let name = self.required(table, "name", value.span());
        let kind = self.required(table, "kind", value.span());
        let version = self.required(table, "version", value.span());
        let edition = self.required(table, "edition", value.span());

        if let Some((version, span)) = version
            && !is_version(version)
        {
            let message = format!("`version` is `major.minor.patch`, not `{version}`");
            self.invalid(message, span);
        }
        if let Some((edition, span)) = edition
            && edition != EDITION
        {
            let kind = ManifestFaultKind::UnsupportedEdition(edition.into());
            self.push(kind, span);
        }
        if let Some((name, span)) = &name
            && !is_crate_name(name)
        {
            let span = self.span(span.clone());
            self.faults.push(bad_crate_name(name, span));
        }

        let (kind, kind_span) = kind?;
        let kind = match kind {
            "bin" => Kind::Bin,
            "lib" => Kind::Lib,
            other => {
                let message = format!("`kind` is \"bin\" or \"lib\", not \"{other}\"");
                self.invalid(message, kind_span);
                return None;
            }
        };
        Some(Manifest {
            name: name?.0.to_owned(),
            kind,
            kind_span: self.span(kind_span),
        })
    }

    /// The text of the key `name` of `[info]`, which every project has.
    fn required<'t>(
        &mut self,
        table: &'t DeTable<'_>,
        name: &str,
        info: Range<usize>,
    ) -> Option<(&'t str, Range<usize>)> {
        let Some((_, value)) = table.iter().find(|(key, _)| key.get_ref() == name) else {
            self.invalid(format!("`[info]` has no `{name}`"), info);
            return None;
        };
        let DeValue::String(text) = value.get_ref() else {
            self.invalid(format!("`{name}` is a string"), value.span());
            return None;
        };
        Some((text.as_ref(), value.span()))
    }

    /// An empty `[dependencies]` asks for what `sol` does anyway.
    fn dependencies(&mut self, value: &Value<'_>) {
        let Some(table) = self.table(value, "dependencies") else {
            return;
        };
        for (key, _) in table {
            self.unsupported("a dependency".into(), key.span());
        }
    }

    fn profile(&mut self, value: &Value<'_>) {
        let Some(table) = self.table(value, "profile") else {
            return;
        };
        for (key, value) in table {
            if key.get_ref() != "release" {
                self.setting(key, value, "`[profile]`");
                continue;
            }
            let Some(release) = self.table(value, "profile.release") else {
                continue;
            };
            for (key, value) in release {
                self.setting(key, value, "`[profile.release]`");
            }
        }
    }

    /// One setting of a profile: `overflow = "panic"` is what every build does.
    fn setting(&mut self, key: &Key<'_>, value: &Value<'_>, table: &str) {
        let name = key.get_ref().as_ref();
        let panics = matches!(value.get_ref(), DeValue::String(text) if text == "panic");
        if name == "overflow" && panics {
            return;
        }
        if name != "release" && PROFILE_KEYS.contains(&name) {
            self.unsupported(format!("`{name}`"), key.span());
        } else {
            self.unknown(key, table, &PROFILE_KEYS);
        }
    }

    fn runtime(&mut self, value: &Value<'_>) {
        let Some(table) = self.table(value, "runtime") else {
            return;
        };
        for (key, _) in table {
            if key.get_ref() == "threads" {
                self.unsupported("`threads`".into(), key.span());
            } else {
                self.unknown(key, "`[runtime]`", &["threads"]);
            }
        }
    }

    fn table<'t, 'i>(&mut self, value: &'t Value<'i>, name: &str) -> Option<&'t DeTable<'i>> {
        let DeValue::Table(table) = value.get_ref() else {
            self.invalid(format!("`{name}` is a table"), value.span());
            return None;
        };
        Some(table)
    }

    fn unknown(&mut self, key: &Key<'_>, table: &str, known: &[&str]) {
        let name = key.get_ref();
        let meant = closest(name, known.iter().copied())
            .map_or_else(String::new, |other| format!(": did you mean `{other}`?"));
        let message = format!("`{name}` is no key of {table}{meant}");
        self.push(
            ManifestFaultKind::UnknownManifestKey(message.into()),
            key.span(),
        );
    }

    fn unsupported(&mut self, what: String, span: Range<usize>) {
        self.push(ManifestFaultKind::UnsupportedManifestKey(what.into()), span);
    }

    fn invalid(&mut self, message: String, span: Range<usize>) {
        self.push(ManifestFaultKind::InvalidManifest(message.into()), span);
    }

    fn push(&mut self, kind: ManifestFaultKind, span: Range<usize>) {
        let span = self.span(span);
        self.faults.push(ManifestFault::new_error(kind, span));
    }

    /// The bytes `range` of the text as lines and columns.
    fn span(&self, range: Range<usize>) -> Span {
        Span {
            path: self.file,
            start: position(self.text, range.start),
            end: position(self.text, range.end),
        }
    }
}

/// Lines count from 1, columns are characters counted from 0.
fn position(text: &str, offset: usize) -> SpanLine {
    let before = text.get(..offset).unwrap_or(text);
    let start_of_line = before.rfind('\n').map_or(0, |newline| newline + 1);
    SpanLine {
        line: before.matches('\n').count() + 1,
        offset: before[start_of_line..].chars().count(),
    }
}

/// `major.minor.patch`.
fn is_version(text: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.split('.').count() == 3 && text.split('.').all(is_number)
}

#[cfg(test)]
mod tests {
    use super::ManifestFaultTag;

    #[test]
    fn every_fault_of_the_manifest_is_explained() {
        for tag in ManifestFaultTag::ALL {
            assert!(compiler::explain(&tag.to_string()).is_some(), "{tag}");
        }
    }
}
