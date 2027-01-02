mod array_lengths;
mod array_methods;
mod arrays;
mod associated;
mod auto_clone;
mod borrows;
mod bounds;
mod capabilities;
mod casts;
mod cells;
mod clone;
mod closures;
mod compile;
mod conditional;
mod const_eval;
mod const_statements;
mod constants;
mod consumers;
mod counts;
mod deref;
mod differential;
mod discover;
mod drops;
mod dynamic_arrays;
mod enums;
mod fault_counts;
mod fault_explain;
mod fault_fixes;
mod fault_text;
mod field_mut;
mod file_system;
mod for_loops;
mod format_strings;
mod generators;
mod generic_traits;
mod hash;
mod heap;
mod implicit;
mod indexing;
mod integers;
mod into_iter;
mod memory;
mod moves;
mod opaque;
mod operators;
mod outlives;
mod output;
mod parse;
mod pointers;
mod primitives;
mod printing;
mod reborrow;
mod reflection;
mod representation;
mod resolve;
mod slices;
mod snapshot;
mod sorted;
mod standard;
mod std_methods;
mod templates;
mod temporary;
mod test_files;

pub(crate) use temporary::TemporaryCrate;
mod const_generics;
mod conversions;
mod interpreter;
mod lang_items;
mod layout;
mod lifetimes;
mod limited_types;
mod limits;
mod local_types;
mod lower;
mod lower_items;
mod lower_nested;
mod lower_printout;
mod member_types;
mod mir_lower;
mod mir_print;
mod mono;
mod nested;
mod qualified_types;
mod trait_objects;
mod traits;
mod tuples;
mod type_spans;
mod typeck_bodies;
mod typeck_calls;
mod typeck_driver;
mod typeck_flow;
mod typeck_generics;
mod typeck_items;
mod typeck_target;
mod unsafe_blocks;
mod unwinding;
mod variant_blocks;

/// Whether `fault` only says that typeck cannot type something yet. The tests of the earlier stages use what it
/// does not do yet; any other fault of its still fails them.
pub(crate) fn is_not_yet_supported(fault: &crate::CompileFault) -> bool {
    use faults::Faultable;

    matches!(
        fault,
        crate::CompileFault::Type(fault) if fault.kind().tag() == typeck::TypeFaultTag::NotYetSupported
    )
}

/// The root file of a test crate of one file: `source` is a binary when it has a `main`, else a library
/// (GRAMMAR 5.19).
pub(crate) fn root_file(source: &str) -> &'static str {
    match source.contains("main(") {
        true => "<crate>/src/main.sol",
        false => "<crate>/src/lib.sol",
    }
}
#[cfg(feature = "llvm")]
mod llvm;
#[cfg(feature = "llvm")]
mod native_samples;
mod strings;
