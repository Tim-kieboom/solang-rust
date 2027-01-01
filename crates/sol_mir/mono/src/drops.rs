//! What a drop runs, now that every type is one type (GRAMMAR 5.16): the `drop` of the type when it has one,
//! and then the same for each of its parts, in declaration order. Each type that needs any of this gets a
//! function that does it, named by `Drop` and the type; a drop of a type that needs none goes straight on.

use std::collections::HashSet;
use thir::Closure;

use ast::{ArrayKind, Mutable};
use mir::{
    BlockId, Body, Constant, ConstantKind, FunctionRef, Local, MovedPart, MovedWhen, Operand,
    Owner, Place, Projection, Rvalue, Statement, StatementKind, Step, SwitchCase, Terminator,
    TerminatorKind, Unwind,
};
use thir::{Item, Type, TypeId};
use utils::{collections::array::Arr, collections::shared_str::SharedStrFactory, span::Span};
use vocab::{Ident, InternalType, Literal};

use crate::Builder;

/// What a value is made of.
pub(crate) enum Parts {
    Struct(Vec<TypeId>),
    Enum(Vec<Vec<TypeId>>),
    Distinct(TypeId),
    None,
}

/// Where the code that drops is being written.
struct Cursor<'b> {
    body: &'b mut Body,
    block: BlockId,
    span: Span,
    /// the instance the body is of
    index: usize,
    /// where a panic of a `drop` goes
    unwind: Unwind,
}

impl Cursor<'_> {
    fn local(&mut self, r#type: TypeId) -> Place {
        Place::local(self.body.alloc_local(Local {
            name: None,
            mutable: Mutable::Immut,
            r#type,
            span: self.span,
        }))
    }

    fn assign(&mut self, place: Place, value: Rvalue) {
        let statement = Statement {
            kind: StatementKind::Assign { place, value },
            span: self.span,
            written: self.span,
        };
        self.body.block_mut(self.block).statements.push(statement);
    }

    fn terminate(&mut self, kind: TerminatorKind) {
        let terminator = Terminator {
            kind,
            span: self.span,
        };
        self.body.block_mut(self.block).terminator = Some(terminator);
    }

    /// `switch value { case => its block, _ => otherwise }`
    fn switch(
        &mut self,
        value: Operand,
        r#type: TypeId,
        case: Literal,
        target: BlockId,
        otherwise: BlockId,
    ) {
        let cases = Arr::from_vec(vec![SwitchCase {
            value: case,
            target,
        }]);
        self.terminate(TerminatorKind::Switch {
            value,
            r#type,
            cases,
            otherwise,
        });
    }
}

impl Builder<'_> {
    pub(crate) fn is_glue(&self, function: &FunctionRef) -> bool {
        function.default.is_none() && Some(function.function) == self.drop_trait
    }

    /// Replaces each drop of `body`, whose types are those of the program already.
    pub(crate) fn drops(&mut self, body: &mut Body, index: usize) {
        let drops: Vec<_> = body
            .blocks()
            .filter_map(|(id, block)| {
                let terminator = block.terminator.as_ref()?;
                let TerminatorKind::Drop {
                    place,
                    r#type,
                    moved,
                    target,
                    unwind,
                } = &terminator.kind
                else {
                    return None;
                };
                Some((
                    id,
                    place.clone(),
                    *r#type,
                    moved.clone(),
                    *target,
                    *unwind,
                    terminator.span,
                ))
            })
            .collect();
        for (block, place, r#type, moved, target, unwind, span) in drops {
            let mut at = Cursor {
                body: &mut *body,
                block,
                span,
                index,
                unwind,
            };
            self.drop_value(&mut at, place, r#type, &moved);
            at.terminate(TerminatorKind::Goto(target));
        }
    }

    /// The body of the function that drops a value of the type that `function` names, through a `&mut`.
    pub(crate) fn glue(&mut self, index: usize, function: &FunctionRef) -> Body {
        let r#type = function.generics.first().copied().unwrap_or(TypeId::ERROR);
        let span = self.instances[index].span;
        let none = self.primitive(InternalType::None);
        let reference = self.program.types.intern(Type::Reference {
            mutable: Mutable::Mut,
            inner: r#type,
        });
        let mut body = Body::new(none, span);
        let this = body.alloc_parameter(Local {
            name: Some(Ident::new(&mut SharedStrFactory::default(), "this", span)),
            mutable: Mutable::Immut,
            r#type: reference,
            span,
        });
        let entry = body.alloc_block();
        let mut at = Cursor {
            body: &mut body,
            block: entry,
            span,
            index,
            unwind: Unwind::Continue,
        };
        let mut value = Place::local(this);
        value.projections.push(Projection::Dereference);
        if let Some(drop) = self.drop_method(r#type) {
            // the parts are dropped also when `drop` panics
            let cleanup = at.body.alloc_block();
            at.block = cleanup;
            self.drop_parts(&mut at, value.clone(), r#type, &[]);
            at.terminate(TerminatorKind::Resume);
            at.block = entry;
            at.unwind = Unwind::Cleanup(cleanup);
            let this = Operand::Copy(Place::local(this));
            self.call(&mut at, drop, this);
            at.unwind = Unwind::Continue;
        }
        self.drop_parts(&mut at, value, r#type, &[]);
        let result = Place::local(at.body.return_local());
        at.assign(
            result,
            Rvalue::Use(Operand::Constant(Constant {
                kind: ConstantKind::Unit,
                r#type: none,
            })),
        );
        at.terminate(TerminatorKind::Return);
        body
    }

    /// Drops what `place` holds, but for the parts in `moved`.
    fn drop_value(&mut self, at: &mut Cursor, place: Place, r#type: TypeId, moved: &[MovedPart]) {
        if !self.needs_drop(at.index, r#type) {
            return;
        }
        let (whole, parts): (Vec<_>, Vec<_>) =
            moved.iter().cloned().partition(|part| part.path.is_empty());
        if whole.iter().any(|part| part.when == MovedWhen::Always) {
            return;
        }
        // where to go on when a flag says that nothing is there
        let mut skip = None;
        for part in whole {
            let MovedWhen::Unless(flag) = part.when else {
                continue;
            };
            let gone = *skip.get_or_insert_with(|| at.body.alloc_block());
            let there = at.body.alloc_block();
            let bool = self.primitive(InternalType::Bool);
            let flag = Operand::Copy(Place::local(flag));
            at.switch(flag, bool, Literal::Bool(false), gone, there);
            at.block = there;
        }
        if parts.is_empty()
            && self.drop_method(r#type).is_none()
            && let Some(element) = self.fixed_element(at.index, r#type)
            && let Some(holder) = self.fixed_array
        {
            // what it holds has the same bytes, and drops as the struct of `std` does
            let arguments: Box<[TypeId]> = Box::new([element]);
            self.nominal(holder, arguments.clone(), Some(at.index));
            let held = self.program.types.intern(Type::Named {
                def: holder,
                arguments: Arr::from_vec(arguments.into_vec()),
            });
            let whole = at.local(held);
            let value = Rvalue::Cast {
                operand: Operand::Move(place),
                r#type: held,
            };
            at.assign(whole.clone(), value);
            self.drop_value(at, whole, held, &[]);
        } else if parts.is_empty() {
            let reference = self.program.types.intern(Type::Reference {
                mutable: Mutable::Mut,
                inner: r#type,
            });
            let borrowed = at.local(reference);
            at.assign(
                borrowed.clone(),
                Rvalue::Reference {
                    mutable: Mutable::Mut,
                    place,
                },
            );
            if let Some(glue) = self.glue_of(r#type) {
                self.call(at, glue, Operand::Copy(borrowed));
            }
        } else {
            // only a type without a `Drop` of its own is taken apart
            self.drop_parts(at, place, r#type, &parts);
        }
        if let Some(skip) = skip {
            at.terminate(TerminatorKind::Goto(skip));
            at.block = skip;
        }
    }

    fn drop_parts(&mut self, at: &mut Cursor, place: Place, r#type: TypeId, moved: &[MovedPart]) {
        let inside = |step: Step| -> Vec<MovedPart> {
            moved
                .iter()
                .filter(|part| part.path.first() == Some(&step))
                .map(|part| MovedPart {
                    path: part.path.iter().skip(1).copied().collect(),
                    when: part.when,
                })
                .collect()
        };
        let projected = |projection: Projection| {
            let mut place = place.clone();
            place.projections.push(projection);
            place
        };
        if let Type::Array {
            kind: ArrayKind::Fixed(length),
            element,
        } = *self.program.types.get(r#type)
        {
            return self.drop_items(at, place, element, length);
        }
        if let Type::Pointer(inner) = *self.program.types.get(r#type) {
            return self.drop_box(at, place, inner);
        }
        let name = Ident::new(&mut SharedStrFactory::default(), "part", at.span);
        match self.parts_of(at.index, r#type) {
            Parts::Struct(fields) => {
                let fields = fields.into_iter().enumerate().map(|(index, field)| {
                    let place = projected(Projection::Field {
                        index,
                        name: name.clone(),
                        owner: Owner::Plain,
                    });
                    (place, field, inside(Step::Field(index)))
                });
                self.drop_in_order(at, fields.collect());
            }
            Parts::Enum(variants) => {
                let u32 = self.primitive(InternalType::U32);
                let done = at.body.alloc_block();
                let tag = at.local(u32);
                at.assign(tag.clone(), Rvalue::Tag(place.clone()));
                for (variant, fields) in variants.into_iter().enumerate() {
                    if !fields.iter().any(|&field| self.needs_drop(at.index, field)) {
                        continue;
                    }
                    let taken = at.body.alloc_block();
                    let next = at.body.alloc_block();
                    let case = Literal::Uint(variant as u128);
                    at.switch(Operand::Copy(tag.clone()), u32, case, taken, next);
                    at.block = taken;
                    let fields = fields.into_iter().enumerate().map(|(index, field)| {
                        let place = projected(Projection::Variant {
                            variant,
                            name: name.clone(),
                            index,
                            owner: Owner::Plain,
                        });
                        (place, field, inside(Step::Variant(variant, index)))
                    });
                    self.drop_in_order(at, fields.collect());
                    at.terminate(TerminatorKind::Goto(done));
                    at.block = next;
                }
                at.terminate(TerminatorKind::Goto(done));
                at.block = done;
            }
            // it is at the address of what it is made of
            Parts::Distinct(inner) => {
                if self.needs_drop(at.index, inner) {
                    let reference = self.program.types.intern(Type::Reference {
                        mutable: Mutable::Mut,
                        inner,
                    });
                    let borrowed = at.local(reference);
                    let value = Rvalue::Reference {
                        mutable: Mutable::Mut,
                        place,
                    };
                    at.assign(borrowed.clone(), value);
                    if let Some(glue) = self.glue_of(inner) {
                        self.call(at, glue, Operand::Copy(borrowed));
                    }
                }
            }
            Parts::None => {}
        }
    }

    /// Drops what the `*T` at `place` points at, and gives the memory back.
    fn drop_box(&mut self, at: &mut Cursor, place: Place, inner: TypeId) {
        let Some(free_box) = self.free_box else {
            return;
        };
        // the box of a value without a size is two words, and is leaked for now
        if matches!(
            self.program.types.get(inner),
            Type::Dyn { .. }
                | Type::Array {
                    kind: ArrayKind::Unsized,
                    ..
                }
        ) {
            return;
        }
        if self.needs_drop(at.index, inner) {
            let reference = self.program.types.intern(Type::Reference {
                mutable: Mutable::Mut,
                inner,
            });
            let borrowed = at.local(reference);
            let mut owned = place.clone();
            owned.projections.push(Projection::Owned);
            let value = Rvalue::Reference {
                mutable: Mutable::Mut,
                place: owned,
            };
            at.assign(borrowed.clone(), value);
            if let Some(glue) = self.glue_of(inner) {
                self.call(at, glue, Operand::Copy(borrowed));
            }
        }
        let uint = self.primitive(InternalType::Uint);
        let address = at.local(uint);
        let value = Rvalue::Cast {
            operand: Operand::Copy(place),
            r#type: uint,
        };
        at.assign(address.clone(), value);
        let function = FunctionRef {
            function: free_box,
            generics: Default::default(),
            default: None,
            callee: Default::default(),
        };
        self.call(at, function, Operand::Copy(address));
    }

    /// Drops the parts one after the other. When one of them panics, those after it are still dropped.
    fn drop_in_order(&mut self, at: &mut Cursor, mut parts: Vec<(Place, TypeId, Vec<MovedPart>)>) {
        parts.retain(|part| self.needs_drop(at.index, part.1));
        let (outer, start) = (at.unwind, at.block);
        // where a panic goes from each part, built from the last one: the chains share their ends
        let mut after = vec![outer; parts.len()];
        let mut next = outer;
        for position in (1..parts.len()).rev() {
            let block = at.body.alloc_block();
            at.block = block;
            // a panic while unwinding ends the run
            at.unwind = Unwind::Continue;
            let (place, r#type, moved) = parts[position].clone();
            self.drop_value(at, place, r#type, &moved);
            at.terminate(match next {
                Unwind::Cleanup(next) => TerminatorKind::Goto(next),
                Unwind::Continue => TerminatorKind::Resume,
            });
            next = Unwind::Cleanup(block);
            after[position - 1] = next;
        }
        at.block = start;
        for ((place, r#type, moved), unwind) in parts.into_iter().zip(after) {
            at.unwind = unwind;
            self.drop_value(at, place, r#type, &moved);
        }
        at.unwind = outer;
    }

    /// Drops the `length` values of the type `element` in the `[N]T` at `place`, as a slice of them.
    fn drop_items(&mut self, at: &mut Cursor, place: Place, element: TypeId, length: u64) {
        let Some(drop_slice) = self.drop_slice else {
            return;
        };
        let array = self.program.types.intern(Type::Array {
            kind: ArrayKind::Fixed(length),
            element,
        });
        let reference = self.program.types.intern(Type::Reference {
            mutable: Mutable::Mut,
            inner: array,
        });
        let borrowed = at.local(reference);
        let value = Rvalue::Reference {
            mutable: Mutable::Mut,
            place,
        };
        at.assign(borrowed.clone(), value);
        let items = self.program.types.intern(Type::Array {
            kind: ArrayKind::Unsized,
            element,
        });
        let slice = self.program.types.intern(Type::Reference {
            mutable: Mutable::Mut,
            inner: items,
        });
        let whole = at.local(slice);
        let value = Rvalue::ArraySlice {
            operand: Operand::Move(borrowed),
            array,
        };
        at.assign(whole.clone(), value);
        let function = FunctionRef {
            function: drop_slice,
            generics: Box::new([element]),
            default: None,
            callee: Default::default(),
        };
        self.call(at, function, Operand::Move(whole));
    }

    /// The element of the `[]T` that `r#type` is, or is `distinct` over.
    fn fixed_element(&mut self, index: usize, r#type: TypeId) -> Option<TypeId> {
        match *self.program.types.get(r#type) {
            Type::Array {
                kind: ArrayKind::NoLen,
                element,
            } => Some(element),
            _ => match self.parts_of(index, r#type) {
                Parts::Distinct(inner) => self.fixed_element(index, inner),
                _ => None,
            },
        }
    }

    fn glue_of(&self, r#type: TypeId) -> Option<FunctionRef> {
        // without `Drop` in `std` nothing needs dropping, so none is asked for
        self.drop_trait.map(|drop_trait| FunctionRef {
            function: drop_trait,
            generics: Box::new([r#type]),
            default: None,
            callee: Default::default(),
        })
    }

    /// Calls `function` with `argument`, and goes on after it.
    fn call(&mut self, at: &mut Cursor, function: FunctionRef, argument: Operand) {
        self.function(function.clone(), Some(at.index), at.span);
        let none = self.primitive(InternalType::None);
        let destination = at.local(none);
        let next = at.body.alloc_block();
        at.terminate(TerminatorKind::Call {
            function,
            arguments: Arr::from_vec(vec![argument]),
            destination,
            target: Some(next),
            unwind: at.unwind,
        });
        at.block = next;
    }

    fn primitive(&mut self, primitive: InternalType) -> TypeId {
        self.program.types.intern(Type::Primitive(primitive))
    }

    /// The `drop` that an impl writes for `r#type`, worked out once for each type (N4).
    fn drop_method(&mut self, r#type: TypeId) -> Option<FunctionRef> {
        if let Some(known) = self.drop_methods.get(&r#type) {
            return known.clone();
        }
        let found = self.drop_method_anew(r#type);
        self.drop_methods.insert(r#type, found.clone());
        found
    }

    fn drop_method_anew(&mut self, r#type: TypeId) -> Option<FunctionRef> {
        let drop_trait = self.drop_trait?;
        let sources = self.sources;
        for source in sources {
            for implementation in source.thir.implementations() {
                self.program.drop_lookups += 1;
                let written = implementation.methods.iter().find(|(method, _)| {
                    let parent = self
                        .crates
                        .definition(*method)
                        .and_then(|method| method.parent());
                    parent == Some(drop_trait)
                });
                let Some(&(_, written)) = written else {
                    continue;
                };
                let mut found = vec![None; implementation.parameters];
                let table = source.thir.types();
                if self.matches(table, implementation.receiver, r#type, &mut found) {
                    let generics = found
                        .into_iter()
                        .map(|argument| argument.unwrap_or(TypeId::ERROR))
                        .collect();
                    return Some(FunctionRef {
                        function: written,
                        generics,
                        default: None,
                        callee: Default::default(),
                    });
                }
            }
        }
        None
    }

    /// Whether dropping a value of `r#type` runs something; `index` is the instance that asks.
    pub(crate) fn needs_drop(&mut self, index: usize, r#type: TypeId) -> bool {
        self.needs_drop_in(index, r#type, &mut HashSet::new(), &mut false)
    }

    /// [`Builder::needs_drop`], where `seen` were looked at on the way here; `cut` is set where a type is met
    /// again. An answer is kept where it does not depend on that: `true`, or one that cut nothing short (N4).
    fn needs_drop_in(
        &mut self,
        index: usize,
        r#type: TypeId,
        seen: &mut HashSet<TypeId>,
        cut: &mut bool,
    ) -> bool {
        if let Some(&known) = self.drop_needed.get(&r#type) {
            return known;
        }
        let before = std::mem::replace(cut, false);
        let answer = self.needs_drop_anew(index, r#type, seen, cut);
        if answer || !*cut {
            self.drop_needed.insert(r#type, answer);
        }
        *cut |= before;
        answer
    }

    fn needs_drop_anew(
        &mut self,
        index: usize,
        r#type: TypeId,
        seen: &mut HashSet<TypeId>,
        cut: &mut bool,
    ) -> bool {
        if !seen.insert(r#type) {
            *cut = true;
            return false;
        }
        self.program.drop_lookups += 1;
        if self.drop_method(r#type).is_some() || self.fixed_element(index, r#type).is_some() {
            return true;
        }
        // a `*T` owns the memory it points at
        if matches!(self.program.types.get(r#type), Type::Pointer(_)) {
            return true;
        }
        if let Type::Array {
            kind: ArrayKind::Fixed(length),
            element,
        } = *self.program.types.get(r#type)
        {
            return length > 0 && self.needs_drop_in(index, element, seen, cut);
        }
        let parts: Vec<_> = match self.parts_of(index, r#type) {
            Parts::Struct(fields) => fields,
            Parts::Enum(variants) => variants.into_iter().flatten().collect(),
            Parts::Distinct(inner) => vec![inner],
            Parts::None => Vec::new(),
        };
        parts
            .into_iter()
            .any(|part| self.needs_drop_in(index, part, seen, cut))
    }

    pub(crate) fn parts_of(&mut self, index: usize, r#type: TypeId) -> Parts {
        let (def, arguments) = match self.program.types.get(r#type) {
            Type::Named { def, arguments } => (*def, arguments.iter().copied().collect::<Vec<_>>()),
            // the parts of a tuple are dropped as fields
            Type::Tuple(parts) => return Parts::Struct(parts.iter().copied().collect()),
            _ => return Parts::None,
        };
        // a pointer holds an address, whatever it points at
        if self.program.pointers.contains(&def) {
            return Parts::None;
        }
        let Some(source) = self.source(def.krate()) else {
            return Parts::None;
        };
        let table = source.thir.types();
        let mut translate = |part: TypeId| self.translate(table, part, &arguments, Some(index));
        match source.thir.shape(def) {
            Some(Item::Struct(structure) | Item::Closure(Closure { structure, .. })) => {
                Parts::Struct(
                    structure
                        .fields
                        .iter()
                        .map(|field| translate(field.r#type))
                        .collect(),
                )
            }
            Some(Item::Enum(enumeration)) => Parts::Enum(
                enumeration
                    .variants
                    .iter()
                    .map(|variant| {
                        variant
                            .fields
                            .iter()
                            .map(|field| translate(field.r#type))
                            .collect()
                    })
                    .collect(),
            ),
            Some(Item::Alias(alias)) => Parts::Distinct(translate(alias.r#type)),
            _ => Parts::None,
        }
    }
}
