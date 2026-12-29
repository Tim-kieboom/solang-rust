use super::*;

#[test]
fn function_with_params_return_type_and_body() {
    let mut b = Builder::new();
    let (x, y) = (b.var("a"), b.var("b"));
    let sum = b.binary(x, Add, y);
    let ret = b.expr(ExpressionKind::Return(Some(sum)));
    let body = vec![b.expr_stmt(ret, false)];
    let stmt = function(
        &mut b,
        FunctionKind::Normal,
        vec![
            (false, "a", InternalType::I32),
            (true, "b", InternalType::I32),
        ],
        Some(InternalType::I32),
        body,
    );

    assert_eq!(
        b.print(vec![stmt]),
        "add(a i32, mut b i32) i32 {\n    return a + b\n}"
    );
}

#[test]
fn function_without_return_type_or_params() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);

    assert_eq!(b.print(vec![stmt]), "add() none {}");
}

#[test]
fn method_prints_receiver_type_and_this_flags() {
    let cases = [
        (ThisType::NONE, "i32::add(a u8) none {}"),
        (ThisType::HAS_THIS, "i32::add(this, a u8) none {}"),
        (
            ThisType::HAS_THIS | ThisType::HAS_MUT,
            "i32::add(mut this, a u8) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF,
            "i32::add(&this, a u8) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF | ThisType::HAS_MUT,
            "i32::add(&mut this, a u8) none {}",
        ),
    ];

    for (this, expected) in cases {
        let mut b = Builder::new();
        let ty = b.internal(InternalType::I32);
        let stmt = function(
            &mut b,
            FunctionKind::Method {
                ty,
                this: this.to_parameter_this(None),
            },
            vec![(false, "a", InternalType::U8)],
            None,
            vec![],
        );

        assert_eq!(b.print(vec![stmt]), expected);
    }
}

#[test]
fn what_a_lifetime_outlives_prints_in_a_where_clause() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |b, signature| {
        let (a, outlived) = (b.lifetime("a"), b.lifetime("a"));
        let second = b.lifetime("b");
        signature.lifetimes = Arr::from_vec(vec![
            LifetimeParameter::new(a),
            LifetimeParameter {
                lifetime: second,
                outlives: Arr::from_vec(vec![outlived]),
            },
        ]);
        signature.generics = Arr::from_vec(vec![GenericType {
            constant: None,
            name: b.ident("T"),
            bounds: Arr::from_vec(vec![
                TypeNodeKind::Custom(SharedStr::new("Display")).at(Span::new_error()),
            ]),
            lifetime_bounds: Arr::from_vec(vec![b.lifetime("a")]),
            default: None,
        }]);
    });

    assert_eq!(
        b.print(vec![stmt]),
        "add<T: Display + 'a>() none where 'b: 'a {}"
    );
}

#[test]
fn this_parameter_prints_its_lifetime() {
    let cases = [
        (
            ThisType::HAS_THIS | ThisType::HAS_REF,
            "i32::add(&'a this) none {}",
        ),
        (
            ThisType::HAS_THIS | ThisType::HAS_REF | ThisType::HAS_MUT,
            "i32::add(&'a mut this) none {}",
        ),
    ];

    for (this, expected) in cases {
        let mut b = Builder::new();
        let ty = b.internal(InternalType::I32);
        let this_lifetime = Some(b.lifetime("a"));
        let this = this.to_parameter_this(this_lifetime);
        let kind = FunctionKind::Method { ty, this };
        let stmt = function(&mut b, kind, vec![], None, vec![]);

        assert_eq!(b.print(vec![stmt]), expected);
    }
}

#[test]
fn a_function_prints_its_visibility() {
    let cases = [
        (Visibility::Private, "main() none {}"),
        (Visibility::Pub, "pub main() none {}"),
        (Visibility::PubCrate, "pub(crate) main() none {}"),
        (Visibility::PubThis, "pub(this) main() none {}"),
    ];

    for (visibility, expected) in cases {
        let mut b = Builder::new();
        let stmt = function_with_visibility(
            &mut b,
            FunctionKind::Normal,
            vec![],
            None,
            vec![],
            visibility,
        );
        let printed = b.print(vec![stmt]).replace("add", "main");
        assert_eq!(printed, expected);
    }
}

#[test]
fn a_public_method_and_cast_print_pub_in_front() {
    let mut b = Builder::new();
    let ty = b.internal(InternalType::I32);
    let method = function_with_visibility(
        &mut b,
        FunctionKind::Method {
            ty,
            this: ThisType::HAS_THIS.to_parameter_this(None),
        },
        vec![],
        None,
        vec![],
        Visibility::Pub,
    );
    let ty = b.internal(InternalType::I32);
    let cast = function_with_visibility(
        &mut b,
        FunctionKind::Cast { ty },
        vec![(false, "a", InternalType::U8)],
        None,
        vec![],
        Visibility::PubCrate,
    );

    let printed = b.print(vec![method, cast]);
    assert!(
        printed.starts_with("pub i32::add(this) none {}"),
        "{printed}"
    );
    assert!(printed.contains("\npub(crate) i32.(a u8)"), "{printed}");
}
