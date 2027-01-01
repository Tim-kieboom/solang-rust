//! Calls of functions, associated functions and methods, and how their arguments go to the parameters.

use ast::{ArrayKind, Mutable, Safety};
use collect::DefId;
use hir::{ItemKind, LanguageItem, Resolution};
use thir::{Argument, ExpressionKind, Type, TypeId};
use utils::{collections::array::Arr, similar::closest, span::Span};
use vocab::{Ident, InternalType};

use super::{Asker, BodyChecker, Typed};
use crate::{TypeFaultKind, infer::Variable, items::opaque, traits::Container};

/// What an argument can go to.
pub(super) struct Parameter {
    pub(super) name: Ident,
    pub(super) r#type: Variable,
    pub(super) has_default: bool,
}

/// A function the compiler does the work of.
#[derive(Debug, Clone, Copy)]
pub(super) enum Builtin {
    SizeOf,
    Forget,
    Read,
    Write,
    From,
    AsRefIn,
    AsMutIn,
    AsStatic,
}

/// The function that is called and what stands for its type parameters.
struct Instance<'s> {
    function: DefId,
    signature: &'s thir::Signature,
    parameters: Vec<Variable>,
}

impl<'a, F> BodyChecker<'_, 'a, F>
where
    F: Fn(ast::CrateId) -> Option<&'a hir::Hir>,
{
    /// The function of `std` that lowering names by `item`.
    fn format_function(&self, item: LanguageItem) -> Option<DefId> {
        let format = self.checker.language.format?;
        match item {
            LanguageItem::FormatStart => Some(format.start),
            LanguageItem::FormatText => Some(format.text),
            LanguageItem::FormatDisplay => Some(format.display),
            LanguageItem::FormatDebug => Some(format.debug),
            LanguageItem::FormatDisplaySpec => Some(format.display_spec),
            LanguageItem::FormatDebugSpec => Some(format.debug_spec),
            LanguageItem::FormatDone => Some(format.done),
            _ => None,
        }
    }

    pub(super) fn call(
        &mut self,
        callee: hir::ExpressionId,
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let source = self.source;
        let hir::ExpressionKind::Path(path) = &source.expression(callee).kind else {
            return self.not_yet("calling a value", span);
        };
        if path.resolution == Resolution::Error {
            return self.unchecked_call(arguments, span);
        }
        if let Resolution::Local(_) | Resolution::Capture(_) = path.resolution
            && path.tail.is_empty()
        {
            return self.value_call(callee, arguments, span);
        }
        if let Resolution::Definition(def) = path.resolution
            && let [name] = &*path.tail
            && name.name.as_str() == "tryFrom"
            && let Some(made) = self.try_from_value(def, arguments, span)
        {
            return made;
        }
        if let Resolution::Definition(def) = path.resolution
            && let [name] = &*path.tail
            && name.name.as_str() == "tryFrom"
            && let Some(made) = self.try_from_limited(def, arguments, span)
        {
            return made;
        }
        if let Some(variant) = self.checker.variant_named(path)
            && !self.names_function_of_enum(path, span)
        {
            return self.variant(variant, arguments, span);
        }
        // `Coin.Head.worth()`: a method of the value
        if let Resolution::Definition(def) = path.resolution
            && let [method] = &*path.tail
            && let Some(variant) = self.checker.variant_of(def)
        {
            let receiver = self.variant(variant, &[], span);
            return self.method_on(receiver, &method.name, &method.generics, arguments, span);
        }
        let named = path
            .tail
            .last()
            .map_or_else(|| source.expression(callee).span, |last| last.name.span);
        self.callee_names
            .insert((span.path, span.start.line, span.start.offset), named);
        // those after the name; the parser reads none after a type head yet (`List<int>.make()`)
        let written = match &*path.tail {
            [] => &path.generics,
            [name, ..] => &name.generics,
        };
        match (path.resolution, &*path.tail) {
            (Resolution::Language(LanguageItem::FormatSpec), []) => {
                self.values(arguments);
                self.not_yet(
                    "`#`, or a format spec for another trait than `Display` and `Debug`",
                    span,
                )
            }
            (Resolution::Language(LanguageItem::IntoIteratorIntoIter), []) => {
                self.loop_iterator(arguments, span)
            }
            (Resolution::Language(LanguageItem::IteratorEnumerate), []) => {
                self.enumerated(arguments, span)
            }
            (Resolution::Language(LanguageItem::IteratorNext), []) => {
                self.next_item(arguments, span)
            }
            (Resolution::Language(item), []) => match self.format_function(item) {
                Some(function) => self.definition_call(function, written, arguments, span),
                None => self.not_yet("a variant", span),
            },
            (Resolution::Language(_), _) => self.not_yet("a variant", span),
            (Resolution::Nested(body), []) => {
                let function = DefId::nested(body.owner(), body.index());
                self.function_call(function, None, written, arguments, span)
            }
            (Resolution::Definition(def), []) => {
                self.definition_call(def, written, arguments, span)
            }
            (Resolution::Definition(def), [name]) => {
                let receiver = self.checker.named(def, span);
                self.associated_call(receiver, &name.name, written, arguments, span)
            }
            (Resolution::Primitive(primitive), [name]) => {
                let receiver = self.primitive(primitive);
                self.associated_call(receiver, &name.name, written, arguments, span)
            }
            (Resolution::ThisType, []) => match self.receiver_named() {
                Some(def) => self.definition_call(def, written, arguments, span),
                None => self.not_yet("this call", span),
            },
            (Resolution::ThisType, [name]) => match self.receiver {
                Some(receiver) => {
                    self.associated_call(receiver, &name.name, written, arguments, span)
                }
                None => self.not_yet("this call", span),
            },
            _ => self.not_yet("this call", span),
        }
    }

    /// The definition behind `This`, when it has a name.
    fn receiver_named(&self) -> Option<DefId> {
        match self.checker.thir.types().get(self.receiver?) {
            Type::Named { def, .. } => Some(*def),
            _ => None,
        }
    }

    /// `name(..)`: a function or a struct literal.
    fn definition_call(
        &mut self,
        def: DefId,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        match self.checker.item_of(def).map(|item| &item.kind) {
            Some(ItemKind::Function(_)) => self.function_call(def, None, written, arguments, span),
            Some(ItemKind::Struct(_)) => self.struct_literal(def, written, arguments, span),
            _ => self.not_yet("this call", span),
        }
    }

    /// `Type.name(..)`
    fn associated_call(
        &mut self,
        receiver: TypeId,
        name: &Ident,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        if receiver == TypeId::ERROR {
            return self.unchecked_call(arguments, span);
        }
        if let [value] = arguments
            && let Some(converted) = self.conversion(receiver, name, value.value, span)
        {
            return converted;
        }
        match self.find_method(receiver, name, span) {
            Some(method) if self.checker.is_constant(method) => {
                self.unsupported("calling a constant", span);
                self.unchecked_call(arguments, span)
            }
            Some(method) => self.function_call(method, Some(receiver), written, arguments, span),
            None => self.unchecked_call(arguments, span),
        }
    }

    /// `Type.NAME`, an associated constant (GRAMMAR 5.13): it is read by running the function that gives it.
    pub(super) fn constant(&mut self, path: &hir::Path, name: &Ident, span: Span) -> Typed {
        let receiver = match path.resolution {
            Resolution::Definition(def) => self.checker.named(def, span),
            Resolution::Primitive(primitive) => self.primitive(primitive),
            Resolution::ThisType | Resolution::Generic { .. } => {
                let head = hir::Path {
                    tail: Default::default(),
                    ..path.clone()
                };
                let written = hir::Type::new(hir::TypeKind::Path(head), span);
                self.lowered(&written)
            }
            _ => return self.not_yet("the use of an item", span),
        };
        if receiver == TypeId::ERROR {
            return self.error_node(span);
        }
        match self.find_method(receiver, name, span) {
            Some(method) if self.checker.is_constant(method) => {
                self.function_call(method, Some(receiver), &[], &[], span)
            }
            Some(method) => self.function_value(method, Some(receiver), span),
            None => self.error_node(span),
        }
    }

    /// The method `name` of `receiver`, after the fault when there is none to use.
    fn find_method(&mut self, receiver: TypeId, name: &Ident, span: Span) -> Option<DefId> {
        let at = name.span;
        if let Type::Dyn { r#trait, .. } = self.checker.thir.types().get(receiver) {
            let r#trait = *r#trait;
            return self.object_method(r#trait, name, span);
        }
        if let Type::Parameter { index, .. } = self.checker.thir.types().get(receiver) {
            let index = *index;
            return self.parameter_method(index, receiver, name);
        }
        if let Type::Opaque { function, .. } = self.checker.thir.types().get(receiver) {
            let found = self.checker.opaque_methods(*function, name.as_str());
            return self.bound_method(found, receiver, name);
        }
        let found = self.checker.method(receiver, name.as_str());
        if !matches!(found, Some(Some(_))) {
            // a method of the type comes before one of a trait (GRAMMAR 5.26)
            match *self
                .checker
                .trait_methods(self.def, span, receiver, name.as_str())
            {
                [] => (),
                [method] => return Some(method),
                _ => {
                    let name = name.as_str().into();
                    self.fault(TypeFaultKind::AmbiguousMethod { name }, at);
                    return None;
                }
            }
        }
        let Some(found) = found else {
            self.unsupported("a method of this type", span);
            return None;
        };
        let written = name.as_str();
        let name = written.into();
        let Some(method) = found else {
            if self.has_field(receiver, written) {
                self.fault(TypeFaultKind::FieldNotMethod { name }, at);
                return None;
            }
            let on = self.type_name(receiver).into();
            let meant = closest(written, self.checker.method_names(receiver));
            self.fault(TypeFaultKind::UnknownItem { name, on }, at);
            self.offer_name(meant, at);
            return None;
        };
        let visibility = self.checker.definition(method).map(|it| it.visibility());
        if let Some(visibility) = visibility
            && !self.checker.sees(self.def, method, visibility)
        {
            self.fault(TypeFaultKind::PrivateItem { name }, at);
        }
        Some(method)
    }

    /// The method `name` of an object of `r#trait`, which the trait or a supertrait has.
    fn object_method(&mut self, r#trait: DefId, name: &Ident, span: Span) -> Option<DefId> {
        let at = name.span;
        let found = self.checker.trait_members(r#trait, name.as_str());
        let name: Box<str> = name.as_str().into();
        let method = match *found {
            [method] => method,
            [] => {
                let on = self.checker.name_of(r#trait);
                self.fault(TypeFaultKind::UnknownItem { name, on }, at);
                return None;
            }
            _ => {
                self.fault(TypeFaultKind::AmbiguousMethod { name }, at);
                return None;
            }
        };
        if !self.checker.in_object(method) {
            self.fault(TypeFaultKind::NotCallableOnDyn { name }, at);
            return None;
        }
        let signature = self.signature(method, span)?;
        if self.checker.names_this(&signature) {
            self.fault(TypeFaultKind::NotCallableOnDyn { name }, at);
            return None;
        }
        Some(method)
    }

    /// The method `name` of a type parameter, which only its bounds give.
    fn parameter_method(&mut self, index: u32, parameter: TypeId, name: &Ident) -> Option<DefId> {
        let found = self.checker.bound_methods(index, name.as_str());
        self.bound_method(found, parameter, name)
    }

    /// The one of `found`, the methods that the bounds of `of` give.
    fn bound_method(&mut self, found: Vec<DefId>, of: TypeId, name: &Ident) -> Option<DefId> {
        let at = name.span;
        let name = name.as_str().into();
        match *found {
            [method] => return Some(method),
            [] => {
                let on = self.type_name(of).into();
                self.fault(TypeFaultKind::UnknownItem { name, on }, at);
            }
            _ => self.fault(TypeFaultKind::AmbiguousMethod { name }, at),
        }
        None
    }

    /// The type parameters that written type arguments are for: the last of those the function declares, which
    /// the ones without a name come after.
    fn written_parameters<'p>(
        &self,
        function: DefId,
        parameters: &'p [Variable],
        written: usize,
    ) -> &'p [Variable] {
        if written == 0 {
            return &[];
        }
        let mut after = match self.checker.container(function) {
            Some(Container::Trait(_)) => 1,
            _ => 0,
        };
        if let Some(ItemKind::Function(declared)) =
            self.checker.item_of(function).map(|item| &item.kind)
        {
            after += declared
                .parameters
                .iter()
                .filter(|parameter| opaque(&parameter.r#type))
                .count();
        }
        let end = parameters.len().saturating_sub(after);
        &parameters[end.saturating_sub(written)..end]
    }

    pub(super) fn function_call(
        &mut self,
        function: DefId,
        receiver: Option<TypeId>,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let Some(signature) = self.signature(function, span) else {
            return self.unchecked_call(arguments, span);
        };
        if signature.this.is_some() {
            self.unsupported("calling a method on its type", span);
            return self.unchecked_call(arguments, span);
        }
        let parameters = self.type_variables(signature.generics.len());
        // `Pair.make(..)`: the type the function is called on says what its head takes
        if let (Some(receiver), Some(declared)) = (receiver, signature.receiver)
            && !parameters.is_empty()
        {
            self.head(receiver, declared, &parameters, span);
        }
        let own = self.written_parameters(function, &parameters, written.len());
        self.type_arguments(written, own, span);
        let call = Instance {
            function,
            signature: &signature,
            parameters,
        };
        let values = self.values_for(call.signature, &call.parameters, arguments);
        self.finish_call(call, None, (arguments, &values), span)
    }

    /// `T.(value)` or `T.()` as the call of the cast `function` that is written for `target`.
    pub(super) fn cast_call(
        &mut self,
        function: DefId,
        target: TypeId,
        value: Option<(hir::ExpressionId, Typed)>,
        span: Span,
    ) -> Typed {
        let arguments: Vec<_> = value
            .map(|(value, _)| hir::Argument { name: None, value })
            .into_iter()
            .collect();
        let values: Vec<_> = value.map(|(_, typed)| typed).into_iter().collect();
        let Some(signature) = self.signature(function, span) else {
            return self.error_node(span);
        };
        self.may_call_cast(function, target, span);
        let parameters = self.type_variables(signature.generics.len());
        if let Some(declared) = signature.receiver
            && !parameters.is_empty()
        {
            self.head(target, declared, &parameters, span);
        }
        let call = Instance {
            function,
            signature: &signature,
            parameters,
        };
        self.finish_call(call, None, (&arguments, &values), span)
    }

    /// Unifies the type a function is written on with the one it is called on.
    pub(super) fn head(
        &mut self,
        receiver: TypeId,
        declared: TypeId,
        parameters: &[Variable],
        span: Span,
    ) {
        // a generic type that is only named says nothing of its arguments
        let only_named = matches!(
            self.checker.thir.types().get(receiver),
            Type::Named { arguments, .. } if arguments.is_empty()
        );
        // `This` of a trait's member is whatever it is called on
        let this = matches!(
            self.checker.thir.types().get(declared),
            Type::Parameter { .. }
        );
        if !only_named || this {
            let declared = self.instantiate(declared, parameters);
            let on = self.inference.known(receiver);
            self.coerce(on, declared, Asker::Nothing, span);
        }
    }

    /// The signature of the callee. A function of this crate that cannot be typed has its fault at its
    /// declaration; one of another crate has it here.
    pub(super) fn signature(&mut self, function: DefId, span: Span) -> Option<thir::Signature> {
        let signature = self.checker.signature_of(function);
        let foreign = function.krate() != self.checker.thir.krate();
        // the MIR builder needs to know the parameters of what it calls
        if let Some(signature) = &signature
            && foreign
        {
            let item = thir::Item::Function(signature.clone());
            self.checker.thir.insert_foreign(function, item);
        }
        if signature.is_none() && foreign {
            let name = self
                .checker
                .definition(function)
                .map_or_else(String::new, |definition| definition.name().to_string());
            self.unsupported(
                &format!("calling `{name}`, a function of another crate with such a signature,"),
                span,
            );
        }
        signature
    }

    pub(super) fn method_call(
        &mut self,
        receiver: hir::ExpressionId,
        name: &Ident,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let typed = self.expression(receiver);
        self.callee_names
            .insert((span.path, span.start.line, span.start.offset), name.span);
        if let Some(consumed) = self.consumer(typed, receiver, name, arguments, span) {
            return consumed;
        }
        self.method_on(typed, name, written, arguments, span)
    }

    fn method_on(
        &mut self,
        (receiver, variable): Typed,
        name: &Ident,
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        // every array type has a builtin `len()` (GRAMMAR 2.4), and a slice is the one that is typed
        if name.as_str() == "len"
            && arguments.is_empty()
            && let Some(slice) = self.slice_to_measure(receiver, variable)
        {
            let uint = self.primitive(InternalType::Uint);
            return self.typed(ExpressionKind::Length(slice), span, uint);
        }
        let (mut receiver, mut base) = self.auto_dereferenced(receiver, variable);
        // a method that the type has not may be one of what it dereferences to
        while base != TypeId::ERROR && !self.has_method(base, name.as_str(), span) {
            let Some((place, variable)) = self.user_deref(receiver, base, span) else {
                break;
            };
            (receiver, base) = self.auto_dereferenced(place, variable);
        }
        if base == TypeId::ERROR {
            return self.unchecked_call(arguments, span);
        }
        if let Some(sliced) = self.slice_method(base, name, span) {
            return self.call_slice_method(sliced, (receiver, base), written, arguments, span);
        }
        let Some(method) = self.find_method(base, name, span) else {
            return self.unchecked_call(arguments, span);
        };
        if name.as_str() == "drop" && self.checker.has_drop(base) {
            self.fault(TypeFaultKind::ExplicitDrop, span);
            return self.unchecked_call(arguments, span);
        }
        self.call_method(method, (receiver, base), written, (arguments, None), span)
    }

    /// Whether `path` is `Enum.name` with a function of the enum for `name`, which is then no variant.
    fn names_function_of_enum(&mut self, path: &hir::Path, span: Span) -> bool {
        let (Resolution::Definition(def), [name]) = (path.resolution, &*path.tail) else {
            return false;
        };
        if !self.checker.is_enum(def) {
            return false;
        }
        let receiver = self.checker.named(def, span);
        self.has_method(receiver, name.name.as_str(), span)
    }

    pub(super) fn has_field(&mut self, receiver: TypeId, name: &str) -> bool {
        let Type::Named { def, .. } = self.checker.thir.types().get(receiver) else {
            return false;
        };
        self.checker
            .declared_struct(*def)
            .is_some_and(|it| it.fields.iter().any(|field| field.name.as_str() == name))
    }

    /// Whether `base` or a trait it has gives it a method `name`.
    pub(super) fn has_method(&mut self, base: TypeId, name: &str, span: Span) -> bool {
        matches!(self.checker.method(base, name), Some(Some(_)))
            || !self
                .checker
                .trait_methods(self.def, span, base, name)
                .is_empty()
    }

    /// The method of `[..]T` that `name` means on an array of the type `base`, whose own methods and those
    /// of the traits it has come first (GRAMMAR 5.26).
    fn slice_method(&mut self, base: TypeId, name: &Ident, span: Span) -> Option<(DefId, TypeId)> {
        let element = match self.checker.thir.types().get(base) {
            Type::Named { def, arguments } if Some(*def) == self.checker.language.dyn_array => {
                arguments.first().copied()?
            }
            Type::Array {
                kind: ArrayKind::Fixed(_) | ArrayKind::NoLen,
                element,
            } => *element,
            _ => return None,
        };
        let name = name.as_str();
        if self.has_method(base, name, span) {
            return None;
        }
        let slice = self.checker.thir.intern(Type::Array {
            kind: ArrayKind::Unsized,
            element,
        });
        let method = self.checker.method(slice, name).flatten()?;
        Some((method, slice))
    }

    fn call_slice_method(
        &mut self,
        (method, slice): (DefId, TypeId),
        (receiver, base): (thir::ExpressionId, TypeId),
        written: &[hir::Type],
        arguments: &[hir::Argument],
        span: Span,
    ) -> Typed {
        let Some(signature) = self.signature(method, span) else {
            return self.unchecked_call(arguments, span);
        };
        let mutable = match signature
            .this
            .map(|this| self.checker.thir.types().get(this.r#type))
        {
            Some(Type::Reference { mutable, .. }) => *mutable,
            _ => Mutable::Immut,
        };
        let variable = self.inference.known(base);
        let sliced = match self.as_fixed_array(receiver, variable) {
            Some((array, element)) => Some(self.slice_of_fixed(array, element, mutable, span)),
            None => self.slice_of_array(receiver, variable, mutable, span),
        };
        let Some((sliced, _)) = sliced else {
            return self.unchecked_call(arguments, span);
        };
        let variable = self.inference.known(slice);
        let receiver = self
            .node(ExpressionKind::Dereference(sliced), span, variable)
            .0;
        self.call_method(method, (receiver, slice), written, (arguments, None), span)
    }

    /// A call of `method` on `receiver`, which is no reference and of the type `base`. `values` is `None`
    /// while the arguments are not typed yet.
    pub(super) fn call_method(
        &mut self,
        method: DefId,
        (receiver, base): (thir::ExpressionId, TypeId),
        written: &[hir::Type],
        (arguments, values): (&[hir::Argument], Option<&[Typed]>),
        span: Span,
    ) -> Typed {
        let Some(signature) = self.signature(method, span) else {
            return self.unchecked_call(arguments, span);
        };
        let Some(this) = &signature.this else {
            self.unsupported("calling an associated function on a value", span);
            return self.unchecked_call(arguments, span);
        };
        if self.checker.is_left_to_impls(signature.return_type) {
            self.unsupported("a method of a trait that returns `impl`", span);
            return self.unchecked_call(arguments, span);
        }
        let parameters = self.type_variables(signature.generics.len());
        if let Some(declared) = signature.receiver
            && !parameters.is_empty()
        {
            let declared = self.instantiate(declared, &parameters);
            let found = self.inference.known(base);
            self.coerce(found, declared, Asker::Nothing, span);
        }
        let own = self.written_parameters(method, &parameters, written.len());
        self.type_arguments(written, own, span);
        let values = match values {
            Some(values) => values.to_vec(),
            None => self.values_for(&signature, &parameters, arguments),
        };
        let by_reference = match self.checker.thir.types().get(this.r#type) {
            Type::Reference { mutable, .. } => Some(*mutable),
            _ => None,
        };
        let receiver = self.receiver_as(receiver, by_reference, base);
        let call = Instance {
            function: method,
            signature: &signature,
            parameters,
        };
        self.finish_call(call, Some(receiver), (arguments, &values), span)
    }

    /// `receiver`, which is no reference, as the method takes it: itself, or a reference to it.
    fn receiver_as(
        &mut self,
        receiver: thir::ExpressionId,
        by_reference: Option<Mutable>,
        base: TypeId,
    ) -> thir::ExpressionId {
        let Some(mutable) = by_reference else {
            return receiver;
        };
        if mutable.is_mut() {
            self.make_mutable(receiver);
        }
        if mutable.is_mut() && !self.is_mutable_place(receiver) {
            self.immutable(receiver);
        }
        let span = self.body.expression(receiver).span;
        let kind = ExpressionKind::Reference {
            mutable,
            operand: receiver,
        };
        let r#type = self.checker.thir.intern(Type::Reference {
            mutable,
            inner: base,
        });
        self.typed(kind, span, r#type).0
    }

    fn finish_call(
        &mut self,
        call: Instance,
        receiver: Option<thir::ExpressionId>,
        (arguments, values): (&[hir::Argument], &[Typed]),
        span: Span,
    ) -> Typed {
        let Instance {
            function,
            signature,
            parameters: types,
        } = call;
        if signature.safety == Safety::Unsafe && self.safety == Safety::Safe {
            let name = signature.name.as_str().into();
            let at = self.named(span);
            self.fault(TypeFaultKind::UnsafeCall { name }, at);
        }
        self.trait_parameters(function, &types, span);
        let declared = match self.checker.item_of(function).map(|item| &item.kind) {
            Some(ItemKind::Function(declared)) => Some(declared),
            _ => None,
        };
        let parameters: Vec<_> = signature
            .parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| Parameter {
                name: parameter.name.clone(),
                r#type: self.instantiate(parameter.r#type, &types),
                has_default: declared
                    .and_then(|declared| declared.parameters.get(index))
                    .is_some_and(|parameter| parameter.default.is_some()),
            })
            .collect();
        let arguments = self.match_arguments(Some(function), &parameters, arguments, values, span);
        self.match_callables(signature, &types, &parameters, &arguments);
        // after the arguments, which decide what an associated type of the result is one of
        let result = self.instantiate(signature.return_type, &types);
        if let Some(builtin) = self.builtin(function, signature) {
            return self.builtin_call(builtin, receiver, &arguments, &types, result, span);
        }
        self.defaults_decide(declared.map(|it| &**it), signature, &parameters, &arguments);
        let omitted = parameters
            .iter()
            .enumerate()
            .filter(|(index, _)| !arguments.iter().any(|given| given.index == *index))
            .map(|(_, parameter)| parameter.r#type)
            .collect();
        let kind = ExpressionKind::Call {
            function,
            generics: Default::default(),
            receiver,
            arguments,
        };
        let typed = self.node(kind, span, result);
        self.generic_call(typed.0, function, types, signature.bounds.to_vec(), omitted);
        typed
    }

    /// For a method of a generic trait, the last of whose type parameters are those of the trait: what the
    /// bound on the type it is called on says they are.
    fn trait_parameters(&mut self, function: DefId, types: &[Variable], span: Span) {
        let Some(Container::Trait(r#trait)) = self.checker.container(function) else {
            return;
        };
        if !self.checker.is_generic_trait(r#trait) {
            return;
        }
        let Some(ItemKind::Trait(declaration)) =
            self.checker.item_of(r#trait).map(|item| &item.kind)
        else {
            return;
        };
        let count = declaration.generics.parameters.len();
        let Some(first) = types.len().checked_sub(count) else {
            return;
        };
        let this = first
            .checked_sub(1)
            .and_then(|at| self.inference.known_type(types[at]));
        let Some(Type::Parameter { index, .. }) =
            this.map(|this| self.checker.thir.types().get(this))
        else {
            return;
        };
        let Some(bounds) = self.checker.bounds.get(*index as usize) else {
            return;
        };
        let arguments = bounds.arguments_of(r#trait).to_vec();
        for (argument, &variable) in arguments.into_iter().zip(&types[first..]) {
            let argument = self.inference.known(argument);
            self.coerce(argument, variable, Asker::Nothing, span);
        }
    }

    /// Gives a type parameter that is the type of a parameter that was left out the type of its default.
    fn defaults_decide(
        &mut self,
        declared: Option<&hir::Function>,
        signature: &thir::Signature,
        parameters: &[Parameter],
        arguments: &[thir::Argument],
    ) {
        let Some(declared) = declared else {
            return;
        };
        for (index, written) in signature.parameters.iter().enumerate() {
            let given = arguments.iter().any(|argument| argument.index == index);
            let generic = matches!(
                self.checker.thir.types().get(written.r#type),
                Type::Parameter { .. }
            );
            let default = declared.parameters.get(index).and_then(|it| it.default);
            if given || !generic {
                continue;
            }
            if let Some(found) = default.and_then(|default| self.checker.literal_default(default)) {
                let found = self.inference.known(found);
                let span = written.name.span;
                self.coerce(found, parameters[index].r#type, Asker::Nothing, span);
            }
        }
    }

    /// Which of the functions that are built into the compiler `function` is: `sizeOf`, and `read`, `write`,
    /// `from`, `asRefIn`, `asMutIn` and
    /// `asStatic` of the pointers of `std` (GRAMMAR 5.31). Their bodies in `std` are placeholders.
    pub(super) fn builtin(&self, function: DefId, signature: &thir::Signature) -> Option<Builtin> {
        let language = &self.checker.language;
        if Some(function) == language.size_of {
            return Some(Builtin::SizeOf);
        }
        if Some(function) == language.forget {
            return Some(Builtin::Forget);
        }
        let Type::Named { def, .. } = self.checker.thir.types().get(signature.receiver?) else {
            return None;
        };
        let pointer = Some(*def);
        if pointer != language.ptr && pointer != language.ptr_mut {
            return None;
        }
        match signature.name.as_str() {
            "read" => Some(Builtin::Read),
            "write" => Some(Builtin::Write),
            "from" => Some(Builtin::From),
            "asRefIn" => Some(Builtin::AsRefIn),
            "asMutIn" | "asMutOnce" => Some(Builtin::AsMutIn),
            "asStatic" => Some(Builtin::AsStatic),
            _ => None,
        }
    }

    /// A call of a built in function, as the node that does its work.
    fn builtin_call(
        &mut self,
        builtin: Builtin,
        receiver: Option<thir::ExpressionId>,
        arguments: &[Argument],
        types: &[Variable],
        result: Variable,
        span: Span,
    ) -> Typed {
        let argument = arguments.first().map(|argument| argument.value);
        let kind = match (builtin, receiver, argument) {
            (Builtin::SizeOf, ..) => {
                let Some(&of) = types.first() else {
                    return self.error_node(span);
                };
                let of = self.inference.decide(of, &mut self.checker.thir);
                ExpressionKind::SizeOf(of)
            }
            (Builtin::Forget, None, Some(value)) => ExpressionKind::Forget(value),
            (Builtin::Read, Some(pointer), _) => ExpressionKind::Dereference(pointer),
            (Builtin::Write, Some(pointer), Some(value)) => {
                // the pointee is the `T` of the `PtrMut<T>`
                let Some(&pointee) = types.first() else {
                    return self.error_node(span);
                };
                let (left, _) = self.node(ExpressionKind::Dereference(pointer), span, pointee);
                ExpressionKind::Assign { left, right: value }
            }
            (Builtin::From, None, Some(reference)) => ExpressionKind::Cast(reference),
            (Builtin::AsRefIn | Builtin::AsMutIn | Builtin::AsStatic, Some(pointer), anchor) => {
                // the reference is to the `T` of the pointer
                let Some(&pointee) = types.first() else {
                    return self.error_node(span);
                };
                let (operand, _) = self.node(ExpressionKind::Dereference(pointer), span, pointee);
                let mutable = match builtin {
                    Builtin::AsMutIn => Mutable::Mut,
                    _ => Mutable::Immut,
                };
                let reference = ExpressionKind::Reference { mutable, operand };
                match anchor {
                    Some(anchor) => {
                        let (value, _) = self.node(reference, span, result);
                        ExpressionKind::Anchored { value, anchor }
                    }
                    // without the anchor that it asks for, a fault has been reported
                    None => reference,
                }
            }
            // a fault has been reported for what is missing
            _ => return self.error_node(span),
        };
        self.node(kind, span, result)
    }

    /// Gives each of the typed `values` of `arguments` to its parameter: by position, then by name
    /// (GRAMMAR 5.2, 5.38).
    pub(super) fn match_arguments(
        &mut self,
        callee: Option<DefId>,
        parameters: &[Parameter],
        arguments: &[hir::Argument],
        values: &[Typed],
        span: Span,
    ) -> Arr<Argument> {
        let mut given = vec![false; parameters.len()];
        // an argument with a wrong name was meant for some parameter, which is then not missing as well
        let mut misnamed = false;
        let mut matched = Vec::with_capacity(arguments.len());
        for (position, (argument, &(value, variable))) in arguments.iter().zip(values).enumerate() {
            let value_span = self.body.expression(value).span;
            let index = match &argument.name {
                Some(name) => parameters
                    .iter()
                    .position(|parameter| parameter.name.as_str() == name.as_str()),
                None => Some(position).filter(|position| *position < parameters.len()),
            };
            let Some(index) = index else {
                let kind = match &argument.name {
                    Some(name) => TypeFaultKind::UnknownArgument {
                        name: name.as_str().into(),
                    },
                    None => TypeFaultKind::UnexpectedArgument {
                        takes: parameters.len(),
                    },
                };
                let at = argument.name.as_ref().map_or(value_span, |name| name.span);
                let meant = argument.name.as_ref().and_then(|name| {
                    let others = parameters.iter().map(|it| it.name.as_str());
                    closest(name.as_str(), others)
                });
                self.fault(kind, at);
                self.offer_name(meant, at);
                misnamed |= argument.name.is_some();
                continue;
            };
            if std::mem::replace(&mut given[index], true) {
                let name = parameters[index].name.as_str().into();
                let at = argument.name.as_ref().map_or(value_span, |name| name.span);
                self.fault(TypeFaultKind::DuplicateArgument { name }, at);
                continue;
            }
            let parameter = &parameters[index];
            let asker = Asker::Parameter {
                name: parameter.name.as_str(),
                span: self.parameter_span(callee, index),
            };
            let value = self.coerce_value(value, variable, parameter.r#type, asker, value_span);
            matched.push(Argument {
                index,
                name: parameter.name.clone(),
                value,
            });
        }
        for (parameter, given) in parameters.iter().zip(given) {
            if !misnamed && !given && !parameter.has_default {
                let name = parameter.name.as_str().into();
                let at = self.named(span);
                self.fault(TypeFaultKind::MissingArgument { name }, at);
            }
        }
        Arr::from_vec(matched)
    }

    /// A call of something unknown: the arguments are still checked.
    pub(super) fn unchecked_call(&mut self, arguments: &[hir::Argument], span: Span) -> Typed {
        for argument in arguments {
            self.expression(argument.value);
        }
        self.error_node(span)
    }
}
