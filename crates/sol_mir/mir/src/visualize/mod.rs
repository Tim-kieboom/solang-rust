//! Dev tool: prints the MIR, on the shared writer of `utils::visualize`. A body is written as its locals and
//! then its blocks; `_0` is the return value. What the source calls a local is in its comment.

use ast::visualize::write_literal;
use resolve::Crates;
use thir::{
    Type, TypeId, TypeTable,
    visualize::{write_name, write_type},
};
use utils::{collections::vec_map::VecMapIndex, visualize::Writer};
use vocab::Literal;

use crate::Callee;
use crate::{
    BasicBlock, BlockId, Body, Constant, ConstantKind, FunctionRef, LocalId, Mir, MovedPart,
    MovedWhen, Operand, Place, Projection, Rvalue, StatementKind, Step, Terminator, TerminatorKind,
    Unwind,
};

/// Prints every body of the crate in definition order. `crates` names the definitions.
pub fn mir_to_code(mir: &Mir, crates: &Crates) -> String {
    let mut printer = Printer {
        crates,
        types: mir.types(),
        writer: Writer::new(),
    };
    for (def, body) in mir.bodies() {
        printer.body(&FunctionRef::plain(def), body);
        printer.writer.newline();
    }
    printer.writer.finish()
}

/// Prints bodies that have their type arguments filled in, such as those of a monomorphized program, each named
/// as a call of it is written.
pub fn instances_to_code<'a>(
    bodies: impl Iterator<Item = (&'a FunctionRef, &'a Body)>,
    types: &'a TypeTable,
    crates: &'a Crates,
) -> String {
    let mut printer = Printer {
        crates,
        types,
        writer: Writer::new(),
    };
    for (function, body) in bodies {
        printer.body(function, body);
        printer.writer.newline();
    }
    printer.writer.finish()
}

struct Printer<'a> {
    crates: &'a Crates,
    types: &'a TypeTable,
    writer: Writer,
}

/// Ids are given out from 1, the printed numbers start at 0.
fn number(id: impl VecMapIndex) -> usize {
    id.index() - 1
}

impl Printer<'_> {
    fn write(&mut self, text: &str) {
        self.writer.write(text);
    }

    fn function(&mut self, function: &FunctionRef) {
        match function.callee {
            Callee::Named => write_name(&mut self.writer, self.crates, function.function),
            Callee::Value(_) => self.write("call"),
            Callee::Shim => {
                write_name(&mut self.writer, self.crates, function.function);
                self.write("::once");
            }
        }
        if let Some(position) = function.default {
            self.write(&format!("::default{position}"));
        }
        if !function.generics.is_empty() {
            self.write("<");
            for (index, argument) in function.generics.iter().enumerate() {
                if index != 0 {
                    self.write(", ");
                }
                self.ty(*argument);
            }
            self.write(">");
        }
    }

    fn body(&mut self, function: &FunctionRef, body: &Body) {
        self.function(function);
        self.write("() {");
        self.writer.enter();
        for (id, _) in body.locals() {
            self.writer.newline();
            self.declaration(body, id);
        }
        for (id, block) in body.blocks() {
            self.writer.newline();
            self.block(id, block);
        }
        self.writer.leave();
        self.writer.newline();
        self.write("}");
    }

    fn declaration(&mut self, body: &Body, id: LocalId) {
        let local = body.local(id);
        if local.mutable.is_mut() {
            self.write("mut ");
        }
        self.local(id);
        self.write(" ");
        self.ty(local.r#type);
        if let Some(name) = &local.name {
            self.writer.comment(name.as_str());
        }
    }

    fn block(&mut self, id: BlockId, block: &BasicBlock) {
        self.write("'");
        self.target(id);
        self.write(": {");
        self.writer.enter();
        for statement in &block.statements {
            self.writer.newline();
            match &statement.kind {
                StatementKind::Assign { place, value } => {
                    self.place(place);
                    self.write(" = ");
                    self.rvalue(value);
                }
                StatementKind::StorageLive(local) => self.storage("StorageLive", *local),
                StatementKind::StorageDead(local) => self.storage("StorageDead", *local),
                StatementKind::Forget(operand) => {
                    self.write("forget(");
                    self.operand(operand);
                    self.write(")");
                }
            }
        }
        self.writer.newline();
        match &block.terminator {
            Some(terminator) => self.terminator(terminator),
            None => self.write("<unterminated>"),
        }
        self.writer.leave();
        self.writer.newline();
        self.write("}");
    }

    fn storage(&mut self, marker: &str, local: LocalId) {
        self.write(marker);
        self.write("(");
        self.local(local);
        self.write(")");
    }

    fn rvalue(&mut self, value: &Rvalue) {
        match value {
            Rvalue::Use(operand) => self.operand(operand),
            Rvalue::SizeOf(r#type) => {
                self.write("sizeOf<");
                self.ty(*r#type);
                self.write(">()");
            }
            Rvalue::Length(slice) => {
                self.operand(slice);
                self.write(".len()");
            }
            Rvalue::Unsize {
                operand, r#type, ..
            } => {
                self.write("<");
                self.ty(*r#type);
                self.write(">.(");
                self.operand(operand);
                self.write(")");
            }
            Rvalue::Anchored { value, anchor } => {
                self.write("anchored(");
                self.operand(value);
                self.write(", ");
                self.operand(anchor);
                self.write(")");
            }
            Rvalue::Cast { operand, r#type } => {
                self.ty(*r#type);
                self.write(".(");
                self.operand(operand);
                self.write(")");
            }
            Rvalue::Unary { operator, operand } => {
                self.write(operator.as_str());
                self.operand(operand);
            }
            Rvalue::Binary {
                operator,
                left,
                right,
            } => {
                self.operand(left);
                self.writer
                    .write_fmt(format_args!(" {} ", operator.as_str()));
                self.operand(right);
            }
            Rvalue::Overflows {
                operator,
                left,
                right,
            } => {
                self.write("overflows(");
                self.operand(left);
                self.writer
                    .write_fmt(format_args!(" {} ", operator.as_str()));
                self.operand(right);
                self.write(")");
            }
            Rvalue::NegationOverflows(operand) => {
                self.write("overflows(-");
                self.operand(operand);
                self.write(")");
            }
            Rvalue::Reference { mutable, place } => {
                self.write(if mutable.is_mut() { "&mut " } else { "&" });
                self.place(place);
            }
            Rvalue::Tag(place) => {
                self.write("tag(");
                self.place(place);
                self.write(")");
            }
            Rvalue::Variant { name, fields, .. } => {
                self.write(".");
                self.write(name.as_str());
                if !fields.is_empty() {
                    self.write("(");
                    for (index, field) in fields.iter().enumerate() {
                        if index != 0 {
                            self.write(", ");
                        }
                        self.operand(field);
                    }
                    self.write(")");
                }
            }
            Rvalue::Tuple(parts) => {
                self.write("(");
                for (position, part) in parts.iter().enumerate() {
                    if position > 0 {
                        self.write(", ");
                    }
                    self.operand(part);
                }
                self.write(if parts.len() == 1 { ",)" } else { ")" });
            }
            Rvalue::Array(elements) => {
                self.write("[");
                for (position, element) in elements.iter().enumerate() {
                    if position > 0 {
                        self.write(", ");
                    }
                    self.operand(element);
                }
                self.write("]");
            }
            Rvalue::ArraySlice { operand, array } => {
                self.write("slice ");
                self.operand(operand);
                self.write(" of ");
                self.ty(*array);
            }
            Rvalue::Aggregate { r#struct, fields } => {
                write_name(&mut self.writer, self.crates, *r#struct);
                self.arguments(fields);
            }
        }
    }

    fn terminator(&mut self, terminator: &Terminator) {
        match &terminator.kind {
            TerminatorKind::Goto(target) => {
                self.write("goto ");
                self.target(*target);
            }
            TerminatorKind::Switch {
                value,
                r#type,
                cases,
                otherwise,
            } => {
                self.write("switch ");
                self.operand(value);
                self.write(" { ");
                for case in cases.iter() {
                    self.literal(&case.value, *r#type);
                    self.write(" => ");
                    self.target(case.target);
                    self.write(", ");
                }
                self.write("_ => ");
                self.target(*otherwise);
                self.write(" }");
            }
            TerminatorKind::Call {
                function,
                arguments,
                destination,
                target,
                unwind,
            } => {
                self.place(destination);
                self.write(" = ");
                self.function(function);
                self.arguments(arguments);
                if let Some(target) = target {
                    self.edges(*target, *unwind);
                } else {
                    self.unwind(*unwind);
                }
            }
            TerminatorKind::Assert {
                condition,
                expected,
                kind,
                target,
                unwind,
            } => {
                self.write("assert(");
                if !expected {
                    self.write("!");
                }
                self.operand(condition);
                self.writer.write_fmt(format_args!(", {kind:?})"));
                self.edges(*target, *unwind);
            }
            TerminatorKind::Drop {
                place,
                moved,
                target,
                unwind,
                ..
            } => {
                self.write("drop(");
                self.place(place);
                for (index, part) in moved.iter().enumerate() {
                    self.write(if index == 0 { " without " } else { ", " });
                    self.moved_part(part);
                }
                self.write(")");
                self.edges(*target, *unwind);
            }
            TerminatorKind::Return => self.write("return"),
            TerminatorKind::Resume => self.write("resume"),
            TerminatorKind::Unreachable => self.write("unreachable"),
        }
    }

    /// `.0 unless _3`; `all` for the whole of what is dropped.
    fn moved_part(&mut self, part: &MovedPart) {
        if part.path.is_empty() {
            self.write("all");
        }
        for step in &part.path {
            match step {
                Step::Field(index) => self.writer.write_fmt(format_args!(".{index}")),
                Step::Owned => self.write(".*"),
                Step::Variant(variant, index) => {
                    self.writer.write_fmt(format_args!(".{variant}:{index}"))
                }
            }
        }
        if let MovedWhen::Unless(flag) = part.when {
            self.write(" unless ");
            self.local(flag);
        }
    }

    /// ` -> bb1`, then where a panic goes.
    fn edges(&mut self, target: BlockId, unwind: Unwind) {
        self.write(" -> ");
        self.target(target);
        self.unwind(unwind);
    }

    fn unwind(&mut self, unwind: Unwind) {
        if let Unwind::Cleanup(block) = unwind {
            self.write(", unwind ");
            self.target(block);
        }
    }

    fn target(&mut self, id: BlockId) {
        self.writer.write_fmt(format_args!("bb{}", number(id)));
    }

    fn local(&mut self, id: LocalId) {
        self.writer.write_fmt(format_args!("_{}", number(id)));
    }

    fn place(&mut self, place: &Place) {
        self.projected(place.local, &place.projections);
    }

    /// The place `projections` lead to from `local`, the last one outermost.
    fn projected(&mut self, local: LocalId, projections: &[Projection]) {
        let Some((last, rest)) = projections.split_last() else {
            return self.local(local);
        };
        match last {
            Projection::Dereference | Projection::Owned => {
                self.write("*");
                self.projected(local, rest);
            }
            Projection::Field { name, .. } => {
                let dereferenced = matches!(
                    rest.last(),
                    Some(Projection::Dereference | Projection::Owned)
                );
                if dereferenced {
                    self.write("(");
                }
                self.projected(local, rest);
                if dereferenced {
                    self.write(")");
                }
                self.write(".");
                self.write(name.as_str());
            }
            Projection::Variant { name, index, .. } => {
                let dereferenced = matches!(
                    rest.last(),
                    Some(Projection::Dereference | Projection::Owned)
                );
                if dereferenced {
                    self.write("(");
                }
                self.projected(local, rest);
                if dereferenced {
                    self.write(")");
                }
                self.writer
                    .write_fmt(format_args!(".{}.{index}", name.as_str()));
            }
        }
    }

    fn operand(&mut self, operand: &Operand) {
        match operand {
            Operand::Copy(place) => self.place(place),
            Operand::Move(place) => {
                self.write("move ");
                self.place(place);
            }
            Operand::Constant(constant) => self.constant(constant),
        }
    }

    fn constant(&mut self, constant: &Constant) {
        match &constant.kind {
            ConstantKind::Unit => self.write("()"),
            ConstantKind::Literal(literal) => self.literal(literal, constant.r#type),
            ConstantKind::Variants(_) => self.write("VARIANTS"),
        }
    }

    /// A number is written with its type as a suffix.
    fn literal(&mut self, literal: &Literal, r#type: TypeId) {
        write_literal(&mut self.writer, literal);
        let unsuffixed = matches!(
            literal,
            Literal::Int(_) | Literal::Uint(_) | Literal::Float(_)
        );
        if unsuffixed && let Type::Primitive(_) = self.types.get(r#type) {
            self.ty(r#type);
        }
    }

    fn arguments(&mut self, arguments: &[Operand]) {
        self.write("(");
        for (index, argument) in arguments.iter().enumerate() {
            if index != 0 {
                self.write(", ");
            }
            self.operand(argument);
        }
        self.write(")");
    }

    fn ty(&mut self, id: TypeId) {
        write_type(&mut self.writer, self.types, self.crates, id);
    }
}
