use ast::Visibility;
use utils::collections::array::Arr;

use super::{owners, span};
use crate::{
    Body, BodyBuilder, BodyId, BodyKind, ExpressionKind, Function, FunctionKind, Generics, Hir,
    Item, ItemKind, Type, TypeKind,
};

fn body(id: BodyId, kind: BodyKind) -> Body {
    let mut builder = BodyBuilder::new(id, kind, span());
    let unit = builder.expression(ExpressionKind::Unit, span());
    builder.finish(unit)
}

#[test]
fn two_bodies_of_one_owner_differ_by_index_and_two_owners_differ_by_def() {
    let owners = owners();
    let default = BodyId::new(owners.first, 1);

    assert_ne!(BodyId::new(owners.first, 0), default);
    assert_ne!(BodyId::new(owners.first, 0), BodyId::new(owners.second, 0));
    assert_eq!(default.owner(), owners.first);
    assert_eq!(default.index(), 1);
}

#[test]
fn the_store_finds_items_and_bodies_by_their_ids() {
    let owners = owners();
    let function_body = BodyId::new(owners.first, 0);
    let closure_body = BodyId::new(owners.first, 1);

    let mut hir = Hir::new(owners.krate);
    hir.insert_body(body(function_body, BodyKind::Function));
    hir.insert_body(body(closure_body, BodyKind::Closure));
    hir.insert_item(Item {
        def: owners.first,
        span: span(),
        attributes: Arr::new(),
        visibility: Visibility::Private,
        kind: ItemKind::Function(Box::new(Function {
            foreign: None,
            name: super::ident("first"),
            kind: FunctionKind::Normal,
            asyncness: ast::Asyncness::Sync,
            safety: ast::Safety::Safe,
            constness: ast::Constness::Runtime,
            generics: Generics::none(),
            parameters: Arr::new(),
            return_type: Type::new(TypeKind::Tuple(Arr::new()), span()),
            this_bounds: Arr::new(),
            constant: false,
            contracts: Arr::new(),
            body: Some(function_body),
        })),
    });

    assert_eq!(hir.krate(), owners.krate);
    assert_eq!(hir.bodies().count(), 2);
    assert_eq!(
        hir.body(closure_body).map(Body::kind),
        Some(BodyKind::Closure)
    );
    assert!(hir.body(BodyId::new(owners.second, 0)).is_none());
    assert!(hir.item(owners.second).is_none());
    let item = hir.item(owners.first).expect("the function was inserted");
    let ItemKind::Function(function) = &item.kind else {
        panic!("a function item");
    };
    assert_eq!(function.body, Some(function_body));
}
