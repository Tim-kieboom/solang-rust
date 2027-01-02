#[cfg(debug_assertions)]
use faults::Backtrace;
use faults::{Details, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum TypeFaultKind => TypeFaultTag {
        #[error("`{what}` is not supported by the type checker yet")]
        NotYetSupported { what: Box<str> },
        /// a written cast from the base of a `distinct` type, which is built in
        #[error("`{name}` already casts its base: give what checks the value a name")]
        DuplicateItem { name: Box<str> },
        #[error("only `std` marks a trait implicit: ask for it on each type")]
        ImplicitOutsideStd,
        #[error("`implicit` does not take `{name}`")]
        UnknownImplicitArgument { name: Box<str> },
        #[error("there is no trait `{name}`")]
        UnknownTrait { name: Box<str> },
        #[error("this changes nothing: there is no generated `Debug` here")]
        UnusedDebugAttribute,
        /// `expected` and `found` are written as they are read: `` `int` ``, or "an integer".
        #[error("expected {expected}, found {found}")]
        MismatchedTypes { expected: Box<str>, found: Box<str> },
        /// `takes` is how many there are.
        #[error("there is no parameter for this argument: there are {takes}")]
        UnexpectedArgument { takes: usize },
        #[error("there is no parameter `{name}`")]
        UnknownArgument { name: Box<str> },
        #[error("`{name}` is given twice")]
        DuplicateArgument { name: Box<str> },
        /// `name` is that of the local, when it is one.
        #[error("{} is not `mut`, so it cannot be changed", named(name.as_deref()))]
        AssignToImmutable { name: Option<Box<str>> },
        #[error("nothing here decides this type: write it")]
        CannotInfer,
        #[error("this type takes {expected} type arguments, not {found}")]
        TypeArgumentCount { expected: usize, found: usize },
        #[error("`{type}` does not implement `{name}`")]
        BoundNotMet { name: Box<str>, r#type: Box<str> },
        #[error("the trait requires the type `{name}`, which this impl does not have")]
        MissingTraitItem { name: Box<str> },
        #[error("the trait has no `{name}`")]
        UnknownTraitItem { name: Box<str> },
        #[error("`{name}` is declared unlike in its trait")]
        TraitItemMismatch { name: Box<str> },
        #[error("`{type}` cannot be `AutoClone`: its part of type `{part}` is not")]
        CannotDerive { r#type: Box<str>, part: Box<str> },
        #[error("the pattern leaves out `{name}`: write it, or end with `..`")]
        MissingPatternField { name: Box<str> },
        #[error("`{name}` is `unsafe`: it is called in an `unsafe` block")]
        UnsafeCall { name: Box<str> },
        #[error("the type `{name}` names itself")]
        TypeCycle { name: Box<str> },
        #[error("the trait requires `{name}`, which this impl does not have")]
        MissingTraitMethod { name: Box<str> },
        #[error("`{name}` has an associated constant, so it has no objects")]
        NotObjectSafe { name: Box<str> },
        #[error("another impl of the trait is for this type too")]
        OverlappingImpl,
        #[error("`{name}` cannot be called through a trait object")]
        NotCallableOnDyn { name: Box<str> },
        #[error("`This` may be unsized here: a method that takes or gives it by value says `where This: Sized`")]
        UnsizedByValue,
        #[error("the `dyn` type does not say what `{name}` is")]
        UnspecifiedAssocType { name: Box<str> },
        #[error("a value of an unsized type, which lives only behind a pointer")]
        UnsizedValue,
        #[error("nothing says what an empty array holds")]
        UntypedEmptyArray,
        #[error("nothing says which array a generator makes")]
        UntypedGenerator,
        #[error("an associated type has no default")]
        AssocTypeDefault,
        #[error("a name cannot be bound by `is not`")]
        BindingInNegatedPattern,
        #[error("`{on}` has no variant `{name}`: to go on with what a chain gives, end it first")]
        UnknownChainVariant { name: Box<str>, on: Box<str> },
        #[error("`{name}` is named twice in this chain")]
        DuplicateChainVariant { name: Box<str> },
        #[error("the function does not take the payload of the variant")]
        WrongShorthandArity,
        #[error("this variant names its fields")]
        PositionalNamedField,
        #[error("`{type}` has no `#[pass]` variant, so `?` does not work on it")]
        NotTryType { r#type: Box<str> },
        #[error("only `std` marks a type a capability")]
        CapabilityAttribute,
        #[error("a test has no process of its own: write `#[real(process)]` for the real one")]
        NoTestBackend,
        #[error("only `std` marks an item for the compiler")]
        LangItemOutsideStd,
        #[error("`{variant}` has no value: an enum `as` text, `char` or `bool` gives each variant one")]
        MissingEnumValue { variant: Box<str> },
        #[error("another variant has the value of `{variant}` already")]
        DuplicateEnumValue { variant: Box<str> },
        #[error("a variant of `{name}` has a payload, which no value gives, so it has no `tryFrom`")]
        TryFromPayloadEnum { name: Box<str> },
        #[error("only `std` binds an operator")]
        OperatorOutsideStd,
        #[error("an operator is bound to a method of a trait")]
        OperatorNotOnTraitMethod,
        #[error("`{token}` is no operator")]
        UnknownOperator { token: Box<str> },
        #[error("the operator `{token}` has a method already")]
        DuplicateOperator { token: Box<str> },
        #[error("the function does not return an enum with the exit `{variant}` of this `?`")]
        QuestionMismatch { variant: Box<str> },
        #[error("`{type}` is `Drop`, so it cannot be `AutoClone` too")]
        DropAutoClone { r#type: Box<str> },
        #[error("`drop` runs on its own when the value goes away: `drop(value)` ends it early")]
        ExplicitDrop,
        #[error("a type used with `?` has one variant without `#[pass]`")]
        NoValueVariant,
        #[error("a type used with `?` has one variant without `#[pass]`, not more")]
        ManyValueVariants,
        #[error("more than one trait in scope has a method `{name}` for this type")]
        AmbiguousMethod { name: Box<str> },
        #[error("the block gives a value, so this is a map: write `->{name}{{..}}`, or handle the rest with `.else{{..}}`")]
        UseMapForm { name: Box<str> },
        #[error("`{name}` is a field and not a method: call a closure in a field as `(value.{name})()`")]
        FieldNotMethod { name: Box<str> },
        #[error("neither the trait nor `{receiver}` is of this crate")]
        OrphanMethod { receiver: Box<str> },
        #[error("the operands have different types: {left} and {right}")]
        MismatchedOperands { left: Box<str>, right: Box<str> },
        #[error("the number does not fit in `{type}`")]
        LiteralOutOfRange { r#type: Box<str> },
        #[error("a limit is a range of an integer type or `char`")]
        LimitNeedsInteger,
        #[error("the range of this limit holds no value")]
        EmptyLimit,
        #[error("a limited type has no arithmetic: compute on its base, `T.(value)`, and come back with `tryFrom`")]
        LimitOperator,
        #[error("`{type}` has no C layout, so it cannot be in the signature of a foreign function")]
        NotFfiSafe { r#type: Box<str> },
        #[error(
            "a `{from}` does not fit a `{to}` on every target: use {}",
            // there is no `char.lossy`
            if &**to == "char" { "`char.tryFrom`" } else { "`tryFrom` or `lossy`" }
        )]
        LossyCast { from: Box<str>, to: Box<str> },
        #[error("`{type}` is not a C type: `std.ffi.{suggested}` may be meant")]
        NotCType { r#type: &'static str, suggested: &'static str },
        #[error("a float is never an integer")]
        FloatToInt,
        #[error("`std` does not define the language item `{item}`")]
        MissingLangItem { item: &'static str },
        /// `on` is what was searched.
        #[error("`{on}` has no `{name}`")]
        UnknownItem { name: Box<str>, on: Box<str> },
        #[error("`{name}` is private here")]
        PrivateItem { name: Box<str> },
        #[error("no value is given for `{name}`")]
        MissingArgument { name: Box<str> },
        #[error("the struct `{name}` takes named arguments only")]
        StructPositionalArg { name: Box<str> },
        #[error("the field `{name}` cannot be assigned from this package")]
        AssignToPrivateField { name: Box<str> },
        #[error("`{name}` is a constant, which cannot be assigned")]
        AssignToConst { name: Box<str> },
        #[error("this constant needs its own value")]
        ConstCycle,
        #[error("`..` comes last")]
        UpdateNotLast,
        #[error("a struct cannot be updated from a reference")]
        UpdateFromReference,
        #[error("the update would set the field `{name}`, which this package cannot assign")]
        PrivateFieldUpdate { name: Box<str> },
        #[error("the `match` does not cover every value of `{type}`")]
        NonExhaustiveMatch { r#type: Box<str> },
        #[error("what `.type` gives exists only when compiling: it cannot be kept or passed at run time")]
        RuntimeTypeInfo,
        #[error("`{name}` is not a type that is known when compiling")]
        NotATypeValue { name: Box<str> },
        #[error("a binding through a reference cannot be `mut`")]
        MutBindingInRefMode,
        #[error("a lifetime is left out that nothing decides")]
        MissingLifetime,
        #[error("the lifetime `'{name}` is not declared here")]
        UndeclaredLifetime { name: Box<str> },
        #[error("`'{name}` is used once: write the reference without it")]
        SingleUseLifetime { name: Box<str> },
        #[error("the lifetime `'{name}` is declared and not used")]
        UnusedLifetime { name: Box<str> },
        #[error("this type has {expected} lifetimes, not {found}")]
        LifetimeCount { expected: usize, found: usize },
        #[error("a view type is written with its `&`")]
        MissingViewMarker,
        #[error("this is no view type, so it has no `&`")]
        NotAView,
        #[error("a name has no `&`")]
        ViewMarkerOnName,
        #[error("a `&mut` cannot hold the view's own lifetime again")]
        MutBorrowsView,
    }
}

fn named(name: Option<&str>) -> String {
    name.map_or_else(|| "this".into(), |name| format!("`{name}`"))
}

#[derive(Debug, Clone)]
pub struct TypeFault {
    pub span: Span,
    pub kind: TypeFaultKind,
    pub mode: FaultMode,
    pub details: Details,
    #[cfg(debug_assertions)]
    pub backtrace: Backtrace,
}

impl Faultable<TypeFaultKind> for TypeFault {
    fn kind(&self) -> &TypeFaultKind {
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

    fn new_fault(kind: TypeFaultKind, span: Span, mode: FaultMode) -> Self {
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
