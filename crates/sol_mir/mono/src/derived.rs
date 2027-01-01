//! The `eq` of `PartialEq` and the `debug` of `Debug` of an enum (GRAMMAR 5.14). Reflection does not reach the
//! payload of a variant, so they are written here, in MIR, and not by the default bodies of `std`.

use ast::Mutable;
use collect::DefId;
use mir::{
    BlockId, Body, Callee, Constant, ConstantKind, FunctionRef, Local, LocalId, Operand, Owner,
    Place, Projection, Rvalue, Statement, StatementKind, SwitchCase, Terminator, TerminatorKind,
    Unwind,
};
use thir::{Forward, Item, Type, TypeId};
use utils::{
    collections::{array::Arr, shared_str::SharedStrFactory},
    span::Span,
};
use vocab::{Ident, InternalType, Literal, LiteralString};

use crate::{Builder, drops::Parts};

/// The body that is being written, and the block that is filled.
pub(crate) struct Writing {
    pub(crate) body: Body,
    pub(crate) block: BlockId,
    pub(crate) exit: BlockId,
    pub(crate) span: Span,
}

impl Writing {
    pub(crate) fn new(return_type: TypeId, span: Span) -> Self {
        let mut body = Body::new(return_type, span);
        let (block, exit) = (body.alloc_block(), body.alloc_block());
        let kind = TerminatorKind::Return;
        body.block_mut(exit).terminator = Some(Terminator { kind, span });
        Self {
            body,
            block,
            exit,
            span,
        }
    }

    fn declaration(&self, r#type: TypeId) -> Local {
        Local {
            name: None,
            mutable: Mutable::Immut,
            r#type,
            span: self.span,
        }
    }

    pub(crate) fn parameter(&mut self, r#type: TypeId) -> Place {
        let local = self.declaration(r#type);
        Place::local(self.body.alloc_parameter(local))
    }

    pub(crate) fn local(&mut self, r#type: TypeId) -> Place {
        let local = self.declaration(r#type);
        let local: LocalId = self.body.alloc_local(local);
        Place::local(local)
    }

    pub(crate) fn result(&self) -> Place {
        Place::local(self.body.return_local())
    }

    pub(crate) fn assign(&mut self, place: Place, value: Rvalue) {
        let statement = Statement {
            kind: StatementKind::Assign { place, value },
            span: self.span,
            written: self.span,
        };
        self.body.block_mut(self.block).statements.push(statement);
    }

    pub(crate) fn terminate(&mut self, kind: TerminatorKind) {
        let span = self.span;
        self.body.block_mut(self.block).terminator = Some(Terminator { kind, span });
    }

    /// Goes on in a new block when `value` is `case`, and to `otherwise` when not.
    pub(crate) fn expect(
        &mut self,
        value: Place,
        r#type: TypeId,
        case: Literal,
        otherwise: BlockId,
    ) {
        let target = self.body.alloc_block();
        let cases = Arr::from_vec(vec![SwitchCase {
            value: case,
            target,
        }]);
        self.terminate(TerminatorKind::Switch {
            value: Operand::Copy(value),
            r#type,
            cases,
            otherwise,
        });
        self.block = target;
    }

    /// Calls `function`, which leaves its result as that of the body, and goes on after it.
    pub(crate) fn call(&mut self, function: FunctionRef, arguments: Vec<Operand>) {
        self.call_into(self.result(), function, arguments);
    }

    /// [`Writing::call`] that leaves its result at `destination`.
    pub(crate) fn call_into(
        &mut self,
        destination: Place,
        function: FunctionRef,
        arguments: Vec<Operand>,
    ) {
        let target = self.body.alloc_block();
        self.terminate(TerminatorKind::Call {
            function,
            arguments: Arr::from_vec(arguments),
            destination,
            target: Some(target),
            unwind: Unwind::Continue,
        });
        self.block = target;
    }

    fn give(&mut self, value: Literal, r#type: TypeId) {
        let value = Operand::Constant(Constant {
            kind: ConstantKind::Literal(value),
            r#type,
        });
        let result = self.result();
        self.assign(result, Rvalue::Use(value));
        self.terminate(TerminatorKind::Goto(self.exit));
    }
}

/// The name of a variant and those of its fields.
type VariantNames = (Box<str>, Vec<Box<str>>);

/// An enum whose method is written here.
struct Derived {
    this: TypeId,
    /// the types of the payload of each variant
    variants: Vec<Vec<TypeId>>,
    /// the names of each variant and of its fields
    names: Vec<VariantNames>,
}

/// The types that the body of a derived method names; `this` is not among the parameters.
pub(crate) struct Signature {
    parameters: Vec<TypeId>,
    pub(crate) return_type: TypeId,
}

pub(crate) fn field_of(value: &Place, variant: usize, index: usize, span: Span) -> Place {
    let mut place = value.clone();
    place.projections.push(Projection::Dereference);
    place.projections.push(Projection::Variant {
        variant,
        name: Ident::new(&mut SharedStrFactory::default(), "part", span),
        index,
        owner: Owner::Plain,
    });
    place
}

pub(crate) fn behind(value: &Place) -> Place {
    let mut place = value.clone();
    place.projections.push(Projection::Dereference);
    place
}

impl Builder<'_> {
    /// The body of a function that is used as a value: it calls the function with what it is given.
    pub(crate) fn forwarding(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        if function.callee != Callee::Named {
            return None;
        }
        let def = function.function;
        let source = self.source(def.krate())?;
        let Some(Item::Closure(closure)) = source.thir.item(def) else {
            return None;
        };
        let forwards = closure.forwards.as_ref()?;
        let signature = &closure.signature;
        let table = source.thir.types();
        let arguments = function.generics.to_vec();
        let mut translate = |r#type| self.translate(table, r#type, &arguments, Some(index));
        let this = translate(signature.this.as_ref()?.r#type);
        let parameters: Vec<_> = signature
            .parameters
            .iter()
            .map(|it| translate(it.r#type))
            .collect();
        let return_type = translate(signature.return_type);
        let target = match forwards {
            Forward::Function { function, generics } => Some(FunctionRef {
                function: *function,
                generics: generics.iter().map(|&it| translate(it)).collect(),
                default: None,
                callee: Callee::Named,
            }),
            Forward::Cast => None,
        };

        let mut at = Writing::new(return_type, self.instances[index].span);
        at.parameter(this);
        let given: Vec<_> = parameters.into_iter().map(|it| at.parameter(it)).collect();
        let mut given = given.into_iter().map(Operand::Move);
        match target {
            Some(target) => at.call(target, given.collect()),
            None => {
                let cast = Rvalue::Cast {
                    operand: given.next()?,
                    r#type: return_type,
                };
                at.assign(at.result(), cast);
            }
        }
        at.terminate(TerminatorKind::Goto(at.exit));
        Some(at.body)
    }

    /// The function that a caller which hands a closure over by value runs, when the body of the closure
    /// takes it by reference: it lends the closure to the body and drops it.
    pub(crate) fn shim(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        if function.callee != Callee::Shim {
            return None;
        }
        let def = function.function;
        let source = self.source(def.krate())?;
        let Some(Item::Closure(closure)) = source.thir.item(def) else {
            return None;
        };
        let signature = &closure.signature;
        let table = source.thir.types();
        let arguments = function.generics.to_vec();
        let this = signature.this.as_ref()?.r#type;
        let Type::Reference { mutable, inner } = *table.get(this) else {
            return None;
        };
        let owned = self.translate(table, inner, &arguments, Some(index));
        let parameters: Vec<_> = signature
            .parameters
            .iter()
            .map(|it| self.translate(table, it.r#type, &arguments, Some(index)))
            .collect();
        let return_type = self.translate(table, signature.return_type, &arguments, Some(index));
        let reference = self.program.types.intern(Type::Reference {
            mutable,
            inner: owned,
        });

        let mut at = Writing::new(return_type, self.instances[index].span);
        let this = at.parameter(owned);
        let given: Vec<_> = parameters.into_iter().map(|it| at.parameter(it)).collect();
        let lent = at.local(reference);
        let borrow = Rvalue::Reference {
            mutable,
            place: this.clone(),
        };
        at.assign(lent.clone(), borrow);
        let passed = [lent].into_iter().chain(given).map(Operand::Move).collect();
        let body = FunctionRef {
            callee: Callee::Named,
            ..function.clone()
        };
        at.call(body, passed);
        let target = at.body.alloc_block();
        at.terminate(TerminatorKind::Drop {
            place: this,
            r#type: owned,
            moved: Default::default(),
            target,
            unwind: Unwind::Continue,
        });
        at.block = target;
        at.terminate(TerminatorKind::Goto(at.exit));
        Some(at.body)
    }

    /// The `eq`, `hash` or `debug` of an enum or a tuple, and the `eq`, `hash` or `partialCmp` of a `distinct`
    /// type, which no impl writes. `None` for any other function.
    pub(crate) fn derived(&mut self, index: usize, function: &FunctionRef) -> Option<Body> {
        if function.default.is_some() {
            return None;
        }
        let &this = function.generics.last()?;
        let method = self.crates.definition(function.function)?;
        let (name, parent) = (method.name().to_string(), method.parent()?);
        let equals = Some(parent) == self.partial_eq && name == "eq";
        let orders = Some(parent) == self.partial_ord && name == "partialCmp";
        let hashes = Some(parent) == self.hash && name == "hash";
        if !(equals || orders || hashes || Some(parent) == self.debug && name == "debug") {
            return None;
        }
        let tuple = matches!(self.program.types.get(this), Type::Tuple(_));
        let variants = match self.parts_of(index, this) {
            Parts::Distinct(base) if equals || orders || hashes => {
                let signature = self.signature_of(index, function.function, &function.generics)?;
                let span = self.instances[index].span;
                return Some(self.of_base(function, (this, base), &signature, span));
            }
            // the `partialCmp` of anything else is the default body of the trait
            _ if orders => return None,
            Parts::Enum(variants) => variants,
            Parts::Struct(parts) if tuple => {
                let signature = self.signature_of(index, function.function, &function.generics)?;
                let span = self.instances[index].span;
                if hashes {
                    return Some(self.parts_hashed(function, this, &[parts], &signature, span));
                }
                let tuple = (this, parts);
                return match equals {
                    true => Some(self.parts_equal(function, tuple, &signature, span)),
                    false => self.parts_debugged(index, function, tuple, &signature, span),
                };
            }
            _ => return None,
        };
        if hashes {
            let signature = self.signature_of(index, function.function, &function.generics)?;
            let span = self.instances[index].span;
            return Some(self.parts_hashed(function, this, &variants, &signature, span));
        }
        let derived = Derived {
            this,
            variants,
            names: self.names_of_variants(this)?,
        };
        let signature = self.signature_of(index, function.function, &function.generics)?;
        let span = self.instances[index].span;
        match equals {
            true => Some(self.equals(function, &derived, &signature, span)),
            false => self.debugged(index, function, &derived, &signature, span),
        }
    }

    pub(crate) fn names_of_variants(&self, this: TypeId) -> Option<Vec<VariantNames>> {
        let Type::Named { def, .. } = *self.program.types.get(this) else {
            return None;
        };
        let Some(Item::Enum(enumeration)) = self.source(def.krate())?.thir.item(def) else {
            return None;
        };
        let names = enumeration.variants.iter().map(|variant| {
            let fields = variant.fields.iter().map(|it| it.name.as_str().into());
            (variant.name.as_str().into(), fields.collect())
        });
        Some(names.collect())
    }

    /// The types of `function` for `generics`, `this` being the first parameter.
    pub(crate) fn signature_of(
        &mut self,
        index: usize,
        function: DefId,
        generics: &[TypeId],
    ) -> Option<Signature> {
        let source = self.source(function.krate())?;
        let Some(Item::Function(signature)) = source.thir.item(function) else {
            return None;
        };
        let table = source.thir.types();
        let parameters = signature
            .parameters
            .iter()
            .map(|parameter| self.translate(table, parameter.r#type, generics, Some(index)))
            .collect();
        let return_type = self.translate(table, signature.return_type, generics, Some(index));
        Some(Signature {
            parameters,
            return_type,
        })
    }

    pub(crate) fn reference(&mut self, inner: TypeId) -> TypeId {
        self.program.types.intern(Type::Reference {
            mutable: Mutable::Immut,
            inner,
        })
    }

    /// The same variant, and then the fields one by one.
    fn equals(
        &mut self,
        function: &FunctionRef,
        derived: &Derived,
        signature: &Signature,
        span: Span,
    ) -> Body {
        let bool = self
            .program
            .types
            .intern(Type::Primitive(InternalType::Bool));
        let u32 = self
            .program
            .types
            .intern(Type::Primitive(InternalType::U32));
        let receiver = self.reference(derived.this);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        let other = at.parameter(receiver);
        let differ = at.body.alloc_block();
        let (tag, other_tag) = (at.local(u32), at.local(u32));
        at.assign(tag.clone(), Rvalue::Tag(behind(&this)));
        at.assign(other_tag.clone(), Rvalue::Tag(behind(&other)));

        for (variant, fields) in derived.variants.iter().enumerate() {
            let case = Literal::Uint(variant as u128);
            let next = at.body.alloc_block();
            at.expect(tag.clone(), u32, case.clone(), next);
            at.expect(other_tag.clone(), u32, case, differ);
            for (index, &field) in fields.iter().enumerate() {
                let reference = self.reference(field);
                let (left, right) = (at.local(reference), at.local(reference));
                for (borrowed, value) in [(&left, &this), (&right, &other)] {
                    let place = field_of(value, variant, index, span);
                    let value = Rvalue::Reference {
                        mutable: Mutable::Immut,
                        place,
                    };
                    at.assign(borrowed.clone(), value);
                }
                let target = FunctionRef {
                    function: function.function,
                    generics: function.generics.iter().map(|_| field).collect(),
                    default: None,
                    callee: Default::default(),
                };
                at.call(target, vec![Operand::Copy(left), Operand::Copy(right)]);
                // `false` is the result already
                let exit = at.exit;
                at.expect(at.result(), bool, Literal::Bool(true), exit);
            }
            at.give(Literal::Bool(true), bool);
            at.block = next;
        }
        // there is no other tag
        at.give(Literal::Bool(true), bool);
        at.block = differ;
        at.give(Literal::Bool(false), bool);
        at.body
    }

    /// `Name`, `Name(1, 2)` or `Name(w: 1, h: 2)`.
    fn debugged(
        &mut self,
        index: usize,
        function: &FunctionRef,
        derived: &Derived,
        signature: &Signature,
        span: Span,
    ) -> Option<Body> {
        let write = self.write_text?;
        let written = self.signature_of(index, write, &[])?;
        let &text = written.parameters.get(1)?;
        let &formatter = signature.parameters.first()?;
        let u32 = self
            .program
            .types
            .intern(Type::Primitive(InternalType::U32));
        let receiver = self.reference(derived.this);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        let formatter = at.parameter(formatter);
        let tag = at.local(u32);
        let checked = at.local(u32);
        at.assign(tag.clone(), Rvalue::Tag(behind(&this)));

        let writer = Writer {
            write,
            text,
            formatter: formatter.clone(),
            checked,
            u32,
        };

        for (variant, (fields, (name, field_names))) in
            derived.variants.iter().zip(&derived.names).enumerate()
        {
            let next = at.body.alloc_block();
            at.expect(tag.clone(), u32, Literal::Uint(variant as u128), next);
            writer.say(&mut at, name);
            for (position, (&field, field_name)) in fields.iter().zip(field_names).enumerate() {
                writer.say(&mut at, if position == 0 { "(" } else { ", " });
                // those of a tuple-like variant are called by their position
                if !field_name.starts_with(|it: char| it.is_ascii_digit()) {
                    writer.say(&mut at, field_name);
                    writer.say(&mut at, ": ");
                }
                let reference = self.reference(field);
                let borrowed = at.local(reference);
                let value = Rvalue::Reference {
                    mutable: Mutable::Immut,
                    place: field_of(&this, variant, position, span),
                };
                at.assign(borrowed.clone(), value);
                let target = FunctionRef {
                    function: function.function,
                    generics: function.generics.iter().map(|_| field).collect(),
                    default: None,
                    callee: Default::default(),
                };
                let arguments = vec![Operand::Copy(borrowed), Operand::Copy(formatter.clone())];
                at.call(target, arguments);
                writer.check(&mut at);
            }
            if !fields.is_empty() {
                writer.say(&mut at, ")");
            }
            at.terminate(TerminatorKind::Goto(at.exit));
            at.block = next;
        }
        // there is no other tag
        at.terminate(TerminatorKind::Goto(at.exit));
        Some(at.body)
    }

    /// The same function of what a `distinct` type is made of, which is at the same address.
    fn of_base(
        &mut self,
        function: &FunctionRef,
        (this_type, base): (TypeId, TypeId),
        signature: &Signature,
        span: Span,
    ) -> Body {
        let receiver = self.reference(this_type);
        let reference = self.reference(base);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        // another `&This` is borrowed like `this`, the `&mut Hasher` of `hash` is passed on as it is
        let second = signature.parameters.first().copied().unwrap_or(receiver);
        let other = at.parameter(second);
        let left = at.local(reference);
        let right = match second == receiver {
            true => at.local(reference),
            false => other.clone(),
        };
        let borrowed = [(&left, &this), (&right, &other)];
        let passed_on = usize::from(second != receiver);
        for (borrowed, value) in borrowed.into_iter().take(2 - passed_on) {
            let value = Rvalue::Reference {
                mutable: Mutable::Immut,
                place: behind(value),
            };
            at.assign(borrowed.clone(), value);
        }
        let target = FunctionRef {
            function: function.function,
            generics: function.generics.iter().map(|_| base).collect(),
            default: None,
            callee: Default::default(),
        };
        at.call(target, vec![Operand::Copy(left), Operand::Copy(right)]);
        at.terminate(TerminatorKind::Goto(at.exit));
        at.body
    }

    /// The parts one by one.
    fn parts_equal(
        &mut self,
        function: &FunctionRef,
        (this_type, parts): (TypeId, Vec<TypeId>),
        signature: &Signature,
        span: Span,
    ) -> Body {
        let bool = self
            .program
            .types
            .intern(Type::Primitive(InternalType::Bool));
        let receiver = self.reference(this_type);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        let other = at.parameter(receiver);
        for (index, part) in parts.into_iter().enumerate() {
            let reference = self.reference(part);
            let (left, right) = (at.local(reference), at.local(reference));
            for (borrowed, value) in [(&left, &this), (&right, &other)] {
                let value = Rvalue::Reference {
                    mutable: Mutable::Immut,
                    place: part_of(value, index, span),
                };
                at.assign(borrowed.clone(), value);
            }
            let target = FunctionRef {
                function: function.function,
                generics: function.generics.iter().map(|_| part).collect(),
                default: None,
                callee: Default::default(),
            };
            at.call(target, vec![Operand::Copy(left), Operand::Copy(right)]);
            // `false` is the result already
            let exit = at.exit;
            at.expect(at.result(), bool, Literal::Bool(true), exit);
        }
        at.give(Literal::Bool(true), bool);
        at.body
    }

    /// The number of the variant, when there is more than one, and then its parts one by one, all into one
    /// `Hasher`.
    fn parts_hashed(
        &mut self,
        function: &FunctionRef,
        this_type: TypeId,
        variants: &[Vec<TypeId>],
        signature: &Signature,
        span: Span,
    ) -> Body {
        let tagged = matches!(self.program.types.get(this_type), Type::Named { .. });
        let u32 = self
            .program
            .types
            .intern(Type::Primitive(InternalType::U32));
        let receiver = self.reference(this_type);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        let hasher = at.parameter(signature.parameters.first().copied().unwrap_or(receiver));
        let tag = tagged.then(|| {
            let tag = at.local(u32);
            at.assign(tag.clone(), Rvalue::Tag(behind(&this)));
            tag
        });

        let hash = |at: &mut Writing, builder: &mut Self, place: Place, r#type: TypeId| {
            let reference = builder.reference(r#type);
            let borrowed = at.local(reference);
            let value = Rvalue::Reference {
                mutable: Mutable::Immut,
                place,
            };
            at.assign(borrowed.clone(), value);
            let target = FunctionRef {
                function: function.function,
                generics: function.generics.iter().map(|_| r#type).collect(),
                default: None,
                callee: Default::default(),
            };
            let arguments = vec![Operand::Copy(borrowed), Operand::Copy(hasher.clone())];
            at.call(target, arguments);
        };

        for (variant, fields) in variants.iter().enumerate() {
            let next = tag.as_ref().map(|tag| {
                let next = at.body.alloc_block();
                at.expect(tag.clone(), u32, Literal::Uint(variant as u128), next);
                hash(&mut at, self, tag.clone(), u32);
                next
            });
            for (index, &field) in fields.iter().enumerate() {
                let place = match tagged {
                    true => field_of(&this, variant, index, span),
                    false => part_of(&this, index, span),
                };
                hash(&mut at, self, place, field);
            }
            at.terminate(TerminatorKind::Goto(at.exit));
            let Some(next) = next else {
                return at.body;
            };
            at.block = next;
        }
        // there is no other tag
        at.terminate(TerminatorKind::Goto(at.exit));
        at.body
    }

    /// `(1, 2)`, and `(1,)` for one part.
    fn parts_debugged(
        &mut self,
        index: usize,
        function: &FunctionRef,
        (this_type, parts): (TypeId, Vec<TypeId>),
        signature: &Signature,
        span: Span,
    ) -> Option<Body> {
        let write = self.write_text?;
        let written = self.signature_of(index, write, &[])?;
        let &text = written.parameters.get(1)?;
        let &formatter = signature.parameters.first()?;
        let u32 = self
            .program
            .types
            .intern(Type::Primitive(InternalType::U32));
        let receiver = self.reference(this_type);
        let mut at = Writing::new(signature.return_type, span);
        let this = at.parameter(receiver);
        let formatter = at.parameter(formatter);
        let writer = Writer {
            write,
            text,
            formatter: formatter.clone(),
            checked: at.local(u32),
            u32,
        };
        let count = parts.len();
        for (position, part) in parts.into_iter().enumerate() {
            writer.say(&mut at, if position == 0 { "(" } else { ", " });
            let reference = self.reference(part);
            let borrowed = at.local(reference);
            let value = Rvalue::Reference {
                mutable: Mutable::Immut,
                place: part_of(&this, position, span),
            };
            at.assign(borrowed.clone(), value);
            let target = FunctionRef {
                function: function.function,
                generics: Box::new([part]),
                default: None,
                callee: Default::default(),
            };
            let arguments = vec![Operand::Copy(borrowed), Operand::Copy(formatter.clone())];
            at.call(target, arguments);
            writer.check(&mut at);
        }
        writer.say(&mut at, if count == 1 { ",)" } else { ")" });
        at.terminate(TerminatorKind::Goto(at.exit));
        Some(at.body)
    }
}

/// What a generated `debug` writes its text with.
struct Writer {
    write: DefId,
    /// the type of the text
    text: TypeId,
    formatter: Place,
    checked: Place,
    u32: TypeId,
}

impl Writer {
    /// A write that fails ends the body with its error.
    fn check(&self, at: &mut Writing) {
        at.assign(self.checked.clone(), Rvalue::Tag(at.result()));
        let exit = at.exit;
        at.expect(self.checked.clone(), self.u32, Literal::Uint(0), exit);
    }

    fn say(&self, at: &mut Writing, said: &str) {
        let said = SharedStrFactory::default().get_shared_str(said);
        let constant = Constant {
            kind: ConstantKind::Literal(Literal::String(LiteralString::new(said))),
            r#type: self.text,
        };
        let target = FunctionRef {
            function: self.write,
            generics: Box::new([]),
            default: None,
            callee: Default::default(),
        };
        let arguments = vec![
            Operand::Copy(self.formatter.clone()),
            Operand::Constant(constant),
        ];
        at.call(target, arguments);
        self.check(at);
    }
}

/// The part at `index` of the tuple that `value` refers to.
pub(crate) fn part_of(value: &Place, index: usize, span: Span) -> Place {
    let mut place = behind(value);
    place.projections.push(Projection::Field {
        index,
        name: Ident::new(&mut SharedStrFactory::default(), "part", span),
        owner: Owner::Plain,
    });
    place
}
