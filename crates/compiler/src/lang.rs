//! Which items of `std` the compiler needs: `std` marks each with `#[lang(kind)]`, so nothing is found by its
//! folder or name.

use std::collections::HashMap;

use collect::DefId;
use vocab::CType;

/// The attribute that marks an item.
const ATTRIBUTE: &str = "lang";

macro_rules! lang {
    ($($kind:ident = $name:literal,)*) => {
        /// An item the compiler needs, apart from the C types, which are marked with their own names.
        #[derive(Debug, Clone, Copy)]
        pub(crate) enum Lang {
            $($kind,)*
        }

        impl Lang {
            /// What is written in `#[lang(..)]`.
            fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => $name,)*
                }
            }

            /// Every kind that `std` has to mark.
            #[cfg(test)]
            pub(crate) fn names() -> impl Iterator<Item = &'static str> {
                [$($name,)*].into_iter().chain(CType::ALL.iter().map(|c_type| c_type.name()))
            }
        }
    };
}

lang! {
    Str = "str",
    Ptr = "Ptr",
    PtrMut = "PtrMut",
    SizeOf = "sizeOf",
    DynArray = "DynArray",
    FixedArray = "FixedArray",
    Option = "Option",
    Result = "Res",
    Cell = "cell",
    Deref = "Deref",
    DerefMut = "DerefMut",
    Sized = "Sized",
    AutoClone = "AutoClone",
    Clone = "Clone",
    Debug = "Debug",
    Display = "Display",
    PartialEq = "PartialEq",
    Hash = "Hash",
    PartialOrd = "PartialOrd",
    Drop = "Drop",
    Forget = "forget",
    CopyStr = "copyStr",
    Fs = "Fs",
    Env = "Env",
    Process = "Process",
    System = "System",
    CopyValue = "copyValue",
    CopyItems = "copyItems",
    ConstPanic = "constPanic",
    FormatStart = "formatStart",
    FormatText = "formatText",
    FormatDisplay = "formatDisplay",
    FormatDebug = "formatDebug",
    FormatDisplaySpec = "formatDisplaySpec",
    FormatDebugSpec = "formatDebugSpec",
    WriteText = "writeText",
    FormatDone = "formatDone",
    ReportMain = "reportMain",
    Range = "range",
    RangeInclusive = "rangeInclusive",
    RangeFull = "rangeFull",
    Iterator = "iterator",
    IntoIterator = "into_iterator",
    SliceIndex = "sliceIndex",
    SliceIndexMut = "sliceIndexMut",
    SliceRange = "sliceRange",
    SliceRangeMut = "sliceRangeMut",
    StrRange = "strRange",
    DropSlice = "dropSlice",
    FreeBox = "freeBox",
    SliceIter = "sliceIter",
    SliceIterMut = "sliceIterMut",
    Enumerate = "enumerate",
    Map = "map",
    SortedMap = "sortedMap",
    Gather = "gather",
    GatherEach = "gatherEach",
    GatherCounted = "gatherCounted",
    JoinTexts = "joinTexts",
    JoinRefs = "joinRefs",
    JoinRefRefs = "joinRefRefs",
    SumValues = "sumValues",
    SumRefs = "sumRefs",
}

/// The kind `item` is marked as.
pub(crate) fn kind_of(item: &hir::Item) -> Option<&str> {
    let attribute = item
        .attributes
        .iter()
        .find(|attribute| &*attribute.name == ATTRIBUTE)?;
    match attribute.arguments.as_deref()? {
        [kind] => Some(&kind.text),
        _ => None,
    }
}

/// The marked items of `std`; empty until it is lowered.
#[derive(Debug, Default)]
pub(crate) struct LangItems(HashMap<String, DefId>);

impl LangItems {
    pub(crate) fn of(standard: &hir::Hir) -> Self {
        let mut items: Vec<_> = standard.items().collect();
        // the order of the items must not depend on a hash map
        items.sort_by_key(|item| item.def);
        let mut marked = HashMap::new();
        for item in items {
            if let Some(kind) = kind_of(item) {
                marked.entry(kind.to_string()).or_insert(item.def);
            }
        }
        Self(marked)
    }

    pub(crate) fn get(&self, lang: Lang) -> Option<DefId> {
        self.0.get(lang.name()).copied()
    }

    pub(crate) fn c_types(&self) -> impl Iterator<Item = (DefId, CType)> {
        CType::ALL
            .into_iter()
            .filter_map(|c_type| Some((*self.0.get(c_type.name())?, c_type)))
    }
}
