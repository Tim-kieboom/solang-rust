use super::*;

#[test]
fn attributes_print_in_front_of_a_function_on_their_own_lines() {
    let mut b = Builder::new();
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    let inline = plain_attribute(&mut b, "inline", None);
    let conditional = plain_attribute(&mut b, "if", Some(vec!["test"]));
    let doc = Attribute::doc(SharedStr::new("adds"), DocKind::Node, Span::new_error());
    b.edit_signature(stmt, |_, signature| {
        signature.attributes = Arr::from_vec(vec![inline, conditional, doc]);
    });

    assert_eq!(
        b.print(vec![stmt]),
        "#[inline]\n#[if(test)]\n#[doc(\"adds\")]\nadd() none {}"
    );
}

#[test]
fn a_file_prints_its_inner_attributes_first() {
    let mut b = Builder::new();
    let one = b.uint(1);
    let stmt = b.expr_stmt(one, false);
    let mut file = b.file(vec![], vec![stmt]);
    let conditional = plain_attribute(&mut b, "if", Some(vec!["test"]));
    let mut inner = Attribute::doc(SharedStr::new("module"), DocKind::Inner, Span::new_error());
    inner.kind = DocKind::Inner;
    let mut gated = conditional;
    gated.kind = DocKind::Inner;
    file.attributes = Arr::from_vec(vec![gated, inner]);

    assert_eq!(
        file_to_code(&b.krate, &file),
        "#![if(test)]\n#![doc(\"module\")]\n1"
    );
}

#[test]
fn struct_fields_print_their_attributes() {
    let mut b = Builder::new();
    let display = plain_attribute(&mut b, "display", None);
    let field = StructField {
        attributes: Arr::from_vec(vec![display]),
        visibility: Visibility::Private,
        write_visibility: Visibility::Private,
        name: b.ident("a"),
        ty: TypeNode::Internal(InternalType::Int),
        default: None,
    };
    let declaration = StructDeclaration {
        semantics: crate::Semantics::Value,
        attributes: Arr::new(),
        visibility: Visibility::Private,
        name: b.ident("S"),
        lifetimes: Arr::new(),
        generics: Arr::new(),
        view: ViewKind::Plain,
        fields: Arr::from_vec(vec![field]),
        holds: Arr::new(),
        invariants: Arr::new(),
    };
    let stmt = b.stmt(StatementKind::Struct(declaration));

    assert_eq!(
        b.print(vec![stmt]),
        "struct S(\n    #[display]\n    a int,\n)"
    );
}

#[test]
fn a_doc_attribute_is_a_doc_attribute_with_one_string_argument() {
    let doc = Attribute::doc(SharedStr::new("hello"), DocKind::Inner, Span::new_error());
    assert!(doc.is_doc());
    assert_eq!(doc.doc_text(), Some("hello"));
    assert!(!doc.kind.is_node());

    let inner = Attribute::doc(SharedStr::new("top"), DocKind::Node, Span::new_error());
    assert!(inner.kind.is_node());
    assert_eq!(inner.doc_text(), Some("top"));

    let mut b = Builder::new();
    let other = plain_attribute(&mut b, "inline", None);
    assert!(!other.is_doc());
    assert_eq!(other.doc_text(), None);

    // `#[doc]` without an argument is not a usable doc
    let bare = plain_attribute(&mut b, "doc", None);
    assert!(bare.is_doc());
    assert_eq!(bare.doc_text(), None);
}

#[test]
fn the_question_mark_attribute_has_no_arguments() {
    let mut b = Builder::new();
    let attribute = plain_attribute(&mut b, "?", None);
    let stmt = function(&mut b, FunctionKind::Normal, vec![], None, vec![]);
    b.edit_signature(stmt, |_, signature| {
        signature.attributes = Arr::from_vec(vec![attribute])
    });

    assert_eq!(b.print(vec![stmt]), "#[?]\nadd() none {}");
}

#[test]
fn attribute_arguments_print_without_a_space_before_a_comma() {
    use tokenizer::token::{TokenKind, symbol::Symbol};

    let mut b = Builder::new();
    let debug = TokenKind::Ident(b.ident("Debug"));
    let clone = TokenKind::Ident(b.ident("Clone"));
    let inner = TokenKind::Ident(b.ident("debug"));
    let name = TokenKind::Ident(b.ident("if"));

    let mut list = Attribute::new(SharedStr::new("derive"), Span::new_error());
    list.arguments = Some(tokens_of(
        &mut b,
        vec![debug, TokenKind::Symbol(Symbol::Comma), clone],
    ));

    let mut nested = Attribute::new(SharedStr::new("when"), Span::new_error());
    nested.arguments = Some(tokens_of(
        &mut b,
        vec![
            name,
            TokenKind::Symbol(Symbol::RoundOpen),
            inner,
            TokenKind::Symbol(Symbol::RoundClose),
        ],
    ));

    let mut buffer = Visualizer::new(&b.krate);
    list.visualize(&mut buffer);
    buffer.newline();
    nested.visualize(&mut buffer);
    assert_eq!(
        buffer.finish(),
        "#[derive(Debug, Clone)]\n#[when(if(debug))]"
    );
}
