use faults::{Backtrace, Details, FaultMode, Faultable};
use thiserror::Error;
use utils::{define_tagged_enum, span::Span};

define_tagged_enum! {
    #[derive(Debug, Clone, PartialEq, Eq, Error)]
    pub enum TypeFaultKind => TypeFaultTag {
        #[error("`{what}` is not supported by the type checker yet")]
        NotYetSupported { what: Box<str> },
        #[error("a value of the wrong type")]
        MismatchedTypes,
        #[error("there is no parameter for this argument")]
        UnexpectedArgument,
        #[error("there is no parameter `{name}`")]
        UnknownArgument { name: Box<str> },
        #[error("`{name}` is given twice")]
        DuplicateArgument { name: Box<str> },
        #[error("this is not `mut`, so it cannot be changed")]
        AssignToImmutable,
        #[error("nothing here decides this type: write it")]
        CannotInfer,
        #[error("this type takes {expected} type arguments, not {found}")]
        TypeArgumentCount { expected: usize, found: usize },
        #[error("the type does not implement `{name}`")]
        BoundNotMet { name: Box<str> },
        #[error("the trait requires the type `{name}`, which this impl does not have")]
        MissingTraitItem { name: Box<str> },
        #[error("the trait has no `{name}`")]
        UnknownTraitItem { name: Box<str> },
        #[error("`{name}` is declared unlike in its trait")]
        TraitItemMismatch { name: Box<str> },
        #[error("a part of this type does not implement the trait")]
        CannotDerive,
        #[error("the pattern leaves out `{name}`: write it, or end with `..`")]
        MissingPatternField { name: Box<str> },
        #[error("an `unsafe` function is called in an `unsafe` block")]
        UnsafeCall,
        #[error("the type names itself")]
        TypeCycle,
        #[error("the trait requires `{name}`, which this impl does not have")]
        MissingTraitMethod { name: Box<str> },
        #[error("a trait with an associated constant has no objects")]
        NotObjectSafe,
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
        #[error("an associated type has no default")]
        AssocTypeDefault,
        #[error("a name cannot be bound by `is not`")]
        BindingInNegatedPattern,
        #[error("this variant names its fields")]
        PositionalNamedField,
        #[error("`?` on a type without a `#[pass]` variant")]
        NotTryType,
        #[error("only `std` binds an operator")]
        OperatorOutsideStd,
        #[error("an operator is bound to a method of a trait")]
        OperatorNotOnTraitMethod,
        #[error("this is no operator")]
        UnknownOperator,
        #[error("this operator has a method already")]
        DuplicateOperator,
        #[error("the function does not return an enum with the exits of this `?`")]
        QuestionMismatch,
        #[error("a type is `Drop` or `AutoCopy`, not both")]
        DropAutoCopy,
        #[error("`drop` runs on its own when the value goes away: `drop(value)` ends it early")]
        ExplicitDrop,
        #[error("a type used with `?` has one variant without `#[pass]`")]
        NoValueVariant,
        #[error("a type used with `?` has one variant without `#[pass]`, not more")]
        ManyValueVariants,
        #[error("more than one trait in scope has a method `{name}` for this type")]
        AmbiguousMethod { name: Box<str> },
        #[error("`{name}` is a field of this type already")]
        FieldMethodClash { name: Box<str> },
        #[error("neither the trait nor `{receiver}` is of this crate")]
        OrphanMethod { receiver: Box<str> },
        #[error("the operands have different types")]
        MismatchedOperands,
        #[error("the number does not fit in `{type}`")]
        LiteralOutOfRange { r#type: Box<str> },
        #[error("this type has no C layout, so it cannot be in the signature of a foreign function")]
        NotFfiSafe,
        #[error("a `{from}` does not fit a `{to}` on every target: use `tryFrom` or `lossy`")]
        LossyCast { from: Box<str>, to: Box<str> },
        #[error("`{type}` is not a C type: `std.ffi.{suggested}` may be meant")]
        NotCType { r#type: &'static str, suggested: &'static str },
        #[error("a float is never an integer")]
        FloatToInt,
        #[error("`std` does not define the language item `{item}`")]
        MissingLangItem { item: &'static str },
        #[error("there is no `{name}` here")]
        UnknownItem { name: Box<str> },
        #[error("`{name}` is private here")]
        PrivateItem { name: Box<str> },
        #[error("no value is given for `{name}`")]
        MissingArgument { name: Box<str> },
        #[error("a struct takes named arguments only")]
        StructPositionalArg,
        #[error("the field `{name}` cannot be assigned from this package")]
        AssignToPrivateField { name: Box<str> },
        #[error("`..` comes last")]
        UpdateNotLast,
        #[error("a struct cannot be updated from a reference")]
        UpdateFromReference,
        #[error("the update would set the field `{name}`, which this package cannot assign")]
        PrivateFieldUpdate { name: Box<str> },
        #[error("the `match` does not cover every value")]
        NonExhaustiveMatch,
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
