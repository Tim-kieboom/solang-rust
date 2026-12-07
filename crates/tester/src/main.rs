mod error;

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use ast::{CrateId, PackageId};

use crate::error::MolResult;

const SOURCE: &[u8] = include_bytes!("../../../testMol/main.sol");
const PATH: LazyLock<PathBuf> = LazyLock::new(|| {
    let mut this_folder = Path::new(file!()).parent().unwrap().to_path_buf();
    this_folder.push("../../../testMol/main.sol");
    this_folder
});

fn main() {
    let mut krate = ast::Crate::new(CrateId::ERROR, PackageId::ERROR);
    if let Err(err) = run(SOURCE, &mut krate) {
        eprintln!("{}", err.to_display(&krate.files))
    }
}

fn run(source: &[u8], krate: &mut ast::Crate) -> MolResult {
    let file_id = krate.insert_file(&*PATH)?;
    let mut tokens = tokenizer::tokens(source, file_id)?;
    for token in tokens.to_list()? {
        println!("{:<10} {}", token.span.to_string(), token.kind);
    }
    Ok(())
}
