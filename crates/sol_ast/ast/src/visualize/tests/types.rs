use super::*;

#[test]
fn references_print_their_lifetime() {
    let mut b = Builder::new();
    let int = b.internal(InternalType::Int);
    let (a, anonymous) = (b.lifetime("a"), b.lifetime("_"));
    let reference = |lifetime, mutable| {
        TypeNodeKind::Ref {
            lifetime,
            mutable,
            inner: Box::new(TypeNodeKind::Internal(InternalType::Int).at(Span::new_error())),
        }
        .at(Span::new_error())
    };

    assert_eq!(b.type_text(&reference(None, Mutable::Immut)), "&int");
    assert_eq!(
        b.type_text(&reference(Some(a.clone()), Mutable::Immut)),
        "&'a int"
    );
    assert_eq!(
        b.type_text(&reference(Some(a), Mutable::Mut)),
        "&'a mut int"
    );
    assert_eq!(
        b.type_text(&reference(Some(anonymous), Mutable::Immut)),
        "&'_ int"
    );
    assert_eq!(b.type_text(&int), "int");
}

#[test]
fn slices_print_their_lifetime() {
    let mut b = Builder::new();
    let a = b.lifetime("a");
    let slice = |kind, lifetime| {
        TypeNodeKind::Array {
            kind,
            lifetime,
            element: Box::new(TypeNodeKind::Internal(InternalType::U8).at(Span::new_error())),
        }
        .at(Span::new_error())
    };

    use crate::ArrayKind::{MutRefSlice, RefSlice};
    assert_eq!(b.type_text(&slice(RefSlice, None)), "[&]u8");
    assert_eq!(b.type_text(&slice(MutRefSlice, None)), "[&mut]u8");
    assert_eq!(b.type_text(&slice(RefSlice, Some(a.clone()))), "[&'a]u8");
    assert_eq!(b.type_text(&slice(MutRefSlice, Some(a))), "[&'a mut]u8");
}

#[test]
fn generic_type_prints_lifetime_arguments_first() {
    let mut b = Builder::new();
    let (a, anonymous) = (b.lifetime("a"), b.lifetime("_"));
    let generic = |lifetimes: Vec<Lifetime>, args: Vec<TypeNode>| {
        TypeNodeKind::Generic {
            name: SharedStr::new("Entry"),
            args: lifetimes
                .into_iter()
                .map(GenericTypeKind::Lifetime)
                .chain(args.into_iter().map(GenericTypeKind::Type))
                .collect(),
        }
        .at(Span::new_error())
    };
    let int = TypeNodeKind::Internal(InternalType::Int).at(Span::new_error());

    assert_eq!(
        b.type_text(&generic(vec![], vec![int.clone()])),
        "Entry<int>"
    );
    assert_eq!(b.type_text(&generic(vec![a.clone()], vec![])), "Entry<'a>");
    assert_eq!(
        b.type_text(&generic(vec![a, anonymous], vec![int])),
        "Entry<'a, '_, int>"
    );
}

#[test]
fn a_type_parameter_with_only_a_lifetime_bound_prints_it() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |b, signature| {
        signature.generics = Arr::from_vec(vec![Generic::Type(GenericType {
            name: b.ident("T"),
            bounds: Arr::new(),
            lifetime_bounds: Arr::from_vec(vec![b.lifetime("static")]),
            default: None,
        })]);
    });

    assert_eq!(b.print(vec![stmt]), "add<T: 'static>() none {}");
}

#[test]
fn lifetime_helpers_know_static_and_anonymous() {
    let mut b = Builder::new();
    let (named, fixed, anonymous) = (b.lifetime("a"), b.lifetime("static"), b.lifetime("_"));

    assert!(!named.is_static() && !named.is_anonymous());
    assert!(fixed.is_static() && !fixed.is_anonymous());
    assert!(anonymous.is_anonymous() && !anonymous.is_static());
}

#[test]
fn a_struct_prints_lifetime_parameters_and_reference_fields() {
    let mut b = Builder::new();
    let (declared, used) = (b.lifetime("a"), b.lifetime("a"));
    let field = StructField {
        attributes: Arr::new(),
        visibility: Visibility::Private,
        write_visibility: Visibility::Private,
        name: b.ident("data"),
        ty: TypeNodeKind::Array {
            kind: crate::ArrayKind::RefSlice,
            lifetime: Some(used),
            element: Box::new(TypeNodeKind::Internal(InternalType::U8).at(Span::new_error())),
        }
        .at(Span::new_error()),
        default: None,
    };
    let declaration = StructDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("View"),
        lifetimes: Arr::from_vec(vec![LifetimeParameter::new(declared)]),
        generics: Arr::new(),
        view: ViewKind::View,
        fields: Arr::from_vec(vec![field]),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let stmt = b.stmt(StatementKind::Struct(declaration));

    assert_eq!(
        b.print(vec![stmt]),
        "struct View&['a](\n    data [&'a]u8,\n)"
    );
}

#[test]
fn an_enum_with_a_representation_keeps_the_space_before_the_variants() {
    let mut b = Builder::new();
    let representation = b.internal(InternalType::U8);
    let with = crate::EnumDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("Color"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: ViewKind::Plain,
        representation: Some(representation),
        variants: Arr::new(),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let without = crate::EnumDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("Mode"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: ViewKind::Plain,
        representation: None,
        variants: Arr::new(),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let with = b.stmt(StatementKind::Enum(with));
    let without = b.stmt(StatementKind::Enum(without));

    assert_eq!(
        b.print(vec![with, without]),
        "enum Color as u8 ()\nenum Mode()"
    );
}
