//! The concrete parser for one file: owns the arenas and implements the host traits the productions need, so
//! they (expressions, statements, items) run on it unchanged. `parse_file` is the driver.

use ast::{
    AstContext, Body, BodyId, CrateId, Expression, ExpressionId, ExpressionKind, File, Function,
    FunctionId, Language, Statement, StatementId,
};
use tokenizer::Cursor;
use utils::{
    collections::{array::Arr, id_arena::IdArena, shared_str::SharedStrFactory},
    span::{FileId, Span},
};

use crate::{
    AbortResult, Depth, ExpressionHost, Fault, FaultCursor, HasCursor, Place, StatementHost,
    item_list,
};

/// What [`parse_file`] hands back: the items that did parse and every fault found on the way.
#[derive(Debug, Clone)]
pub struct ParseOutcome {
    pub file: File,
    pub faults: Vec<Fault>,
}

/// Parses one file into the arenas of crate `crate_id` and returns its items.
///
/// Parsing never stops at the first fault: every fault (lexer and parser) is returned with the file, and
/// the items that did parse are in it. `Err` only when `crate_id` does not exist.
pub fn parse_file(
    source: &[u8],
    file: FileId,
    crate_id: CrateId,
    context: &mut AstContext,
    factory: &mut SharedStrFactory,
) -> ast::Result<ParseOutcome> {
    parse_file_as(Language::Sol, source, file, crate_id, context, factory)
}

/// [`parse_file`] for a file of `language`: gol adds `shared`, `weak` and `sol { }` to sol's syntax (GOL.md).
pub fn parse_file_as(
    language: Language,
    source: &[u8],
    file: FileId,
    crate_id: CrateId,
    context: &mut AstContext,
    factory: &mut SharedStrFactory,
) -> ast::Result<ParseOutcome> {
    let mut faults = Vec::new();
    // the arenas are borrowed separately from the faults, which the cursor writes while the parser fills them
    let ast::CrateParts {
        expressions,
        statements,
        functions,
        bodies,
    } = context.get_crate_mut(crate_id)?.parts_mut();

    let mut parser = FileParser {
        cursor: Cursor::new(source, file, factory, &mut faults),
        depth: Depth::new(),
        language,
        place: Place::Body,
        expressions,
        statements,
        functions,
        bodies,
    };

    let items = item_list(&mut parser);
    let file = File {
        id: file,
        attributes: Arr::from_vec(items.attributes),
        imports: Arr::from_vec(items.imports),
        items: Arr::from_vec(items.statements),
    };
    Ok(ParseOutcome { file, faults })
}

/// The parser of one file. Its own productions are in `expression/primary.rs`; the rest are free functions in the modules.
pub struct FileParser<'source, 'sinks> {
    pub(crate) cursor: FaultCursor<'source, 'sinks>,
    pub(crate) depth: Depth,
    language: Language,
    place: Place,
    pub(crate) expressions: &'sinks mut IdArena<ExpressionId, Expression>,
    pub(crate) statements: &'sinks mut IdArena<StatementId, Statement>,
    pub(crate) functions: &'sinks mut IdArena<FunctionId, Function>,
    pub(crate) bodies: &'sinks mut IdArena<BodyId, Body>,
}

/// The arenas a parser fills.
pub(crate) struct Parts<'sinks> {
    pub(crate) expressions: &'sinks mut IdArena<ExpressionId, Expression>,
    pub(crate) statements: &'sinks mut IdArena<StatementId, Statement>,
    pub(crate) functions: &'sinks mut IdArena<FunctionId, Function>,
    pub(crate) bodies: &'sinks mut IdArena<BodyId, Body>,
}

impl<'source, 'sinks> FileParser<'source, 'sinks> {
    pub(crate) fn new(
        cursor: FaultCursor<'source, 'sinks>,
        depth: Depth,
        language: Language,
        parts: Parts<'sinks>,
    ) -> Self {
        Self {
            cursor,
            depth,
            language,
            place: Place::Body,
            expressions: parts.expressions,
            statements: parts.statements,
            functions: parts.functions,
            bodies: parts.bodies,
        }
    }

    /// The span from `start` to the end of the last consumed token.
    pub(crate) fn span_from(&self, start: Span) -> Span {
        match self.cursor.prev_span() {
            Some(end) => start.combine(end),
            None => start,
        }
    }

    pub(crate) fn alloc_kind(&mut self, kind: ExpressionKind, span: Span) -> ExpressionId {
        self.expressions.alloc(Expression::new(kind, span))
    }
}

impl<'source, 'sinks> HasCursor<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn cursor(&mut self) -> &mut FaultCursor<'source, 'sinks> {
        &mut self.cursor
    }

    fn depth(&mut self) -> &mut Depth {
        &mut self.depth
    }

    fn language(&self) -> Language {
        self.language
    }

    fn array_length(&mut self) -> AbortResult<ExpressionId> {
        crate::expression(self)
    }
}

impl<'source, 'sinks> ExpressionHost<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn alloc_expression(&mut self, expression: Expression) -> ExpressionId {
        self.expressions.alloc(expression)
    }

    fn span_of(&mut self, id: ExpressionId) -> Span {
        self.expressions.force_get(id).span
    }

    fn primary(&mut self) -> AbortResult<ExpressionId> {
        self.primary_expression()
    }

    fn variant_block(&mut self) -> AbortResult<(Option<tokenizer::token::Ident>, BodyId)> {
        crate::statement::variant_block(self)
    }

    fn closure_block(&mut self) -> AbortResult<crate::ClosureParts> {
        crate::statement::closure_block(self)
    }

    fn in_body(&self) -> bool {
        self.place != Place::Head
    }

    fn with_place<T>(&mut self, place: Place, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.place, place);
        let result = f(self);
        self.place = before;
        result
    }
}

impl<'source, 'sinks> StatementHost<'source, 'sinks> for FileParser<'source, 'sinks> {
    fn alloc_statement(&mut self, statement: Statement) -> StatementId {
        self.statements.alloc(statement)
    }

    fn alloc_body(&mut self, statements: Vec<StatementId>, span: Span) -> BodyId {
        self.bodies.alloc_new(|id| Body {
            id,
            span,
            statements: Arr::from_vec(statements),
        })
    }

    fn alloc_function(&mut self, function: Function) -> FunctionId {
        self.functions.alloc(function)
    }

    fn expression_kind(&mut self, id: ExpressionId) -> ExpressionKind {
        self.expressions.force_get(id).kind.clone()
    }

    fn statement_of(&mut self, id: StatementId) -> Statement {
        self.statements.force_get(id).clone()
    }

    fn function_of(&mut self, id: FunctionId) -> Function {
        self.functions.force_get(id).clone()
    }

    fn declare_generics(&mut self, id: StatementId, generics: &[ast::GenericType]) -> bool {
        crate::declare_generics_of(self.statements, self.functions, id, generics)
    }

    fn bound_head(&mut self, id: StatementId, bounds: &[ast::GenericType]) {
        crate::bound_head_of(self.statements, self.functions, id, bounds)
    }

    fn add_attributes(&mut self, id: StatementId, attributes: Vec<ast::Attribute>) -> bool {
        crate::add_attributes_to(self.statements, self.functions, id, attributes)
    }
}
