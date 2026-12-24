//! A text form of what the imports of a crate resolved to, for reading what resolve made of them. It is written
//! with the shared writer of `utils::visualize`, like the printers of the other stages: the imports are code, what
//! they resolved to is the comment at the end of the line.
//!
//! ```text
//! // crate app (2 imports)
//!
//! // package src (root)
//!
//! // file src/main.sol
//! import crate.net                            // net = package app.net
//! import crate.shapes.{Point, area as size}   // Point = type app.shapes.Point, value app.shapes.Point; size = value app.shapes.area
//! ```

use ast::{CrateId, visualize::write_import};
use collect::DefMap;
use utils::{span::FileId, visualize::Writer};

use crate::{BindingResolution, Crates, ImportResolution, Res, ResolvedImport, Resolver, Slot};

/// Every import of `krate` with what it resolved to: grouped by package and file like the text form of collect,
/// in the order of the imports. `file_name` says how a file is written; a snapshot wants a name that does not
/// depend on the machine.
pub fn imports_to_code(
    crates: &Crates,
    krate: CrateId,
    file_name: impl Fn(FileId) -> String,
) -> String {
    let mut writer = Writer::new();
    let Some(map) = crates.get(krate) else {
        return String::new();
    };
    let resolutions = Resolver::new(crates).import_resolutions(krate);

    writer.write(&format!(
        "// crate {} ({} imports)",
        &**map.crate_name(),
        resolutions.len()
    ));
    writer.newline();

    for package in map.packages() {
        let in_package: Vec<&ImportResolution> = resolutions
            .iter()
            .filter(|resolution| resolution.record.record(map).package() == package.index())
            .collect();
        if in_package.is_empty() {
            continue;
        }

        let names: Vec<&str> = package.names().iter().map(|name| &**name).collect();
        let shown = if names.is_empty() {
            "(root)".to_string()
        } else {
            format!("({})", names.join("."))
        };
        writer.newline();
        writer.write(&format!(
            "// package {} {}",
            package.folder().display(),
            shown
        ));
        writer.newline();

        for file in files_of(map, &in_package) {
            writer.newline();
            writer.write(&format!("// file {}", file_name(file)));
            writer.newline();

            for resolution in &in_package {
                let record = &resolution.record.record(map);
                if record.file() != file {
                    continue;
                }
                write_import(&mut writer, record.import());
                writer.comment(&resolved_text(crates, &resolution.resolved));
                writer.newline();
            }
        }
    }

    writer.finish()
}

/// The files of the imports, in the order they were parsed.
fn files_of(map: &DefMap, resolutions: &[&ImportResolution]) -> Vec<FileId> {
    let mut files: Vec<FileId> = resolutions
        .iter()
        .map(|resolution| resolution.record.record(map).file())
        .collect();
    files.sort();
    files.dedup();
    files
}

fn resolved_text(crates: &Crates, resolved: &ResolvedImport) -> String {
    match resolved {
        ResolvedImport::Glob(Ok(res)) => format!("* = {}", res_text(crates, Slot::Package, *res)),
        ResolvedImport::Glob(Err(fault)) => format!("* = error: {}", fault.kind),
        ResolvedImport::Bindings(bindings) => bindings
            .iter()
            .map(|binding| binding_text(crates, binding))
            .collect::<Vec<_>>()
            .join("; "),
    }
}

/// `name = type a.B, value a.B`, or `name = error: ...` when no slot has it.
fn binding_text(crates: &Crates, binding: &BindingResolution) -> String {
    let found: Vec<String> = binding
        .slots
        .iter()
        .filter_map(|slot| match &slot.outcome {
            Ok(Some(res)) => Some(res_text(crates, slot.slot, *res)),
            _ => None,
        })
        .collect();
    if !found.is_empty() {
        return format!("{} = {}", binding.name, found.join(", "));
    }

    let fault = binding
        .slots
        .iter()
        .find_map(|slot| slot.outcome.as_ref().err());
    match fault {
        Some(fault) => format!("{} = error: {}", binding.name, fault.kind),
        None => format!("{} = nothing", binding.name),
    }
}

/// What a name means, with the slot it was found in for an item: `type app.shapes.Point`, `package app.net`.
fn res_text(crates: &Crates, slot: Slot, res: Res) -> String {
    match res {
        Res::Crate(krate) => format!("crate {}", crate_name(crates, krate)),
        Res::Package { krate, package } => {
            let crate_name = crate_name(crates, krate);
            let names = crates
                .get(krate)
                .map(|map| map.package(package).names().join("."))
                .unwrap_or_default();
            match names.is_empty() {
                true => format!("package {crate_name}"),
                false => format!("package {crate_name}.{names}"),
            }
        }
        Res::Definition(id) => match crates.definition(id) {
            Some(definition) => format!("{} {}", slot_word(slot), definition.path()),
            None => format!("{} {id:?}", slot_word(slot)),
        },
    }
}

fn crate_name(crates: &Crates, krate: CrateId) -> String {
    crates.get(krate).map_or_else(
        || format!("{krate:?}"),
        |map| (**map.crate_name()).to_string(),
    )
}

fn slot_word(slot: Slot) -> &'static str {
    match slot {
        Slot::Type => "type",
        Slot::Value => "value",
        Slot::Package => "package",
    }
}
