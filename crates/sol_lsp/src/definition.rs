//! Where what is at a place is declared.

use std::path::Path;

use ast::CrateId;
use collect::{DefId, DefKind, DefMap};
use compiler::{Compiler, STANDARD_NAME};
use utils::span::{FileId, Span, SpanLine};

use crate::position;
use crate::search::{self, Target};

/// The file and the span of the name that a definition at `line` and `character` of the file `path` leads to.
pub(crate) fn definition<'a>(
    compiler: &'a Compiler,
    krate: CrateId,
    path: &Path,
    line: usize,
    character: usize,
) -> Option<(&'a Path, &'a str, Span)> {
    let sources = compiler.ast_context().sources();
    let (file, _) = sources.iter().find(|(_, known)| &***known == path)?;
    let text = sources.text(file)?;
    let place = Place {
        compiler,
        krate,
        file,
        text,
        at: position::to_span(text, line, character),
    };
    let target = place.target()?;
    let path = sources.get(target.path).ok()?;
    Some((path, sources.text(target.path)?, target))
}

struct Place<'a> {
    compiler: &'a Compiler,
    krate: CrateId,
    file: FileId,
    text: &'a str,
    at: SpanLine,
}

impl Place<'_> {
    /// The span of the name that is declared.
    fn target(&self) -> Option<Span> {
        let (_, word) = position::word_at(self.text, self.at)?;
        let found = search::at(self.compiler, self.krate, self.file, self.text, self.at);
        let named = match found.and_then(|found| found.target) {
            Some(Target::Local(span)) => Some(span),
            Some(Target::Capture(name)) if name == word => self.captured(&name),
            Some(Target::Call(def) | Target::Definition(def)) => self.declared(def, &word),
            Some(Target::Member(owner, name)) if name == word => self.member(owner, &word),
            _ => None,
        };
        // a type that is written where no value is, such as that of a parameter
        named.or_else(|| self.item(&word))
    }

    /// The name of `def`, when it is `word`.
    fn declared(&self, def: DefId, word: &str) -> Option<Span> {
        let definition = self.compiler.crates().definition(def)?;
        if &**definition.name() != word {
            return None;
        }
        let span = definition.span();
        let text = self.compiler.ast_context().sources().text(span.path)?;
        position::name_in(text, span, word)
    }

    fn member(&self, owner: DefId, name: &str) -> Option<Span> {
        let map = self.compiler.crates().get(owner.krate())?;
        let member = map.members_of(owner).iter().find(|&&member| {
            map.definition(member)
                .is_some_and(|definition| &**definition.name() == name)
        })?;
        self.declared(*member, name)
    }

    /// The only item called `word`, of the crate or else of `std`, unless the word is a member, a comment or
    /// text.
    fn item(&self, word: &str) -> Option<Span> {
        if !position::is_code_item(self.text, self.at) {
            return None;
        }
        let crates = self.compiler.crates();
        let own = crates.get(self.krate)?;
        let standard = crates.by_name(STANDARD_NAME);
        let items = |map: &DefMap| {
            let named = map.definitions().iter().filter(|definition| {
                matches!(
                    definition.kind(),
                    DefKind::Struct
                        | DefKind::Enum
                        | DefKind::Trait
                        | DefKind::TypeAlias
                        | DefKind::Function
                        | DefKind::Constant
                ) && &**definition.name() == word
            });
            named.map(|definition| definition.id()).collect::<Vec<_>>()
        };
        let mut found = items(own);
        if found.is_empty() {
            found = standard.map(items).unwrap_or_default();
        }
        match found[..] {
            [only] => self.declared(only, word),
            _ => None,
        }
    }

    /// The declaration of the variable `name` that a closure at this place captured: the last one before it.
    fn captured(&self, name: &str) -> Option<Span> {
        let thir = self.compiler.crate_data(self.krate)?.thir();
        let before = (self.at.line, self.at.offset);
        search::bodies(thir)
            .flat_map(|body| body.locals())
            .filter(|local| local.name.as_str() == name && local.span.path == self.file)
            .map(|local| local.span)
            .filter(|span| (span.start.line, span.start.offset) < before)
            .max_by_key(|span| (span.start.line, span.start.offset))
    }
}
