use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

use error::MolResult;
use tokenizer::declare_store::DeclareStore;

const SOURCE: &[u8] = include_bytes!("../molSrc/main.sol");
const PATH: LazyLock<PathBuf> = LazyLock::new(|| {
    let mut this_folder = Path::new(file!()).parent().unwrap().to_path_buf();
    this_folder.push("../molSrc/main.sol");
    this_folder
});

fn main() {
    let mut store = DeclareStore::default();
    if let Err(err) = run(SOURCE, &mut store) {
        eprintln!("{}", err.to_display(&store))
    }
}

fn run(source: &[u8], store: &mut DeclareStore) -> MolResult {
    let file_id = store.insert_file(&*PATH);
    let mut tokens = tokenizer::parse(source, file_id)?;
    for token in tokens.to_list()? {
        println!("{:<10} {}", token.span.to_string(), token.kind);
    }
    Ok(())
}
// crates/tester/src/main.rs:6:21 cannot call
// conditionally-const associated function `Path::new::<str>` in constants
