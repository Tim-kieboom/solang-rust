use ast::{ImportItem, ImportRoot, ImportTarget};
use tokenizer::token::{
    Ident,
    TokenKind::{self, EndFile},
};
use utils::{collections::array::Arr, fault::Faultable};

use crate::{
    parser::FileParser,
    utils::{
        AS, COMMA, CRATE, CURLY_CLOSE, CURLY_OPEN, DOT, IMPORT, ROUND_CLOSE, ROUND_OPEN, STAR, THIS,
    },
};

const MULTI_OPEN: TokenKind = ROUND_OPEN;
const MULTI_CLOSE: TokenKind = ROUND_CLOSE;
const SEPARATOR: TokenKind = DOT;

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_import(&mut self) -> ast::Result {
        self.expect(&IMPORT)?;
        if self.current_is(&MULTI_OPEN) {
            self.parse_multi_import()?;
        } else {
            self.parse_single_import()?;
        }

        Ok(())
    }

    fn parse_multi_import(&mut self) -> ast::Result {
        self.bump();
        self.skip_end_lines();

        while !self.current_is_any(&[MULTI_CLOSE, EndFile]) {
            self.parse_single_import()?;
            self.skip_end_lines();
        }

        self.expect(&MULTI_CLOSE)?;
        Ok(())
    }

    fn parse_single_import(&mut self) -> ast::Result {
        let start_span = self.token().span;
        let root = match &self.token().kind {
            &CRATE => ImportRoot::Crate,
            &DOT => ImportRoot::Local { up: 0 },
            TokenKind::Ident(_) | TokenKind::InternalType(_) => {
                let name = self.try_token_as_ident()?;
                ImportRoot::External(name)
            }
            _ => {
                return Err(ast::Fault::new_error(
                    ast::FaultKind::InvalidInImport(self.token().kind.clone()),
                    self.token().span,
                ));
            }
        };
        // for `.name` the leading dot doubles as the segment separator
        if !matches!(root, ImportRoot::Local { .. }) {
            self.bump();
        }

        let segments = self.parse_import_segments()?;
        let target = match &self.token().kind {
            &CURLY_OPEN => {
                self.bump();
                let mut items = vec![];
                let mut this = self.current_is(&THIS);

                if this {
                    this = true;
                    self.bump();
                    self.expect(&COMMA)?;
                    self.skip_end_lines();
                }

                while !self.current_is(&CURLY_CLOSE) {
                    let mut alias = None;
                    let name = self.try_bump_consume_ident()?;
                    if self.current_is(&AS) {
                        self.bump();
                        alias = Some(self.try_bump_consume_ident()?);
                    }

                    items.push(ImportItem { name, alias });
                    if !self.current_is(&COMMA) {
                        break;
                    }

                    self.bump();
                    self.skip_end_lines();
                }

                self.skip_end_lines();
                self.expect(&CURLY_CLOSE)?;
                ImportTarget::Items {
                    items: items.into(),
                    this,
                }
            }
            &STAR => {
                self.bump();
                ImportTarget::Glob
            }
            _ => {
                if let Some(name) = segments.last() {
                    ImportTarget::Package { name: name.clone() }
                } else {
                    return Err(ast::Fault::new_error(
                        ast::FaultKind::InvalidImportPath,
                        self.span_combine(start_span),
                    ));
                }
            }
        };

        let alias = if self.current_is(&AS) {
            self.bump();
            Some(self.try_bump_consume_ident()?)
        } else {
            None
        };

        let import = ast::Import {
            root,
            alias,
            target,
            segments,
            span: self.span_combine(start_span),
        };

        self.imports.push(import);
        Ok(())
    }

    fn parse_import_segments(&mut self) -> ast::Result<Arr<Ident>> {
        let mut segments = vec![];

        if !self.current_is(&DOT) {
            return Ok(Arr::new());
        }

        self.bump();
        loop {
            if self.is_non_path_import_symbool() {
                return Ok(segments.into());
            }

            let ident = self.try_bump_consume_ident()?;
            segments.push(ident);

            if !self.current_is(&SEPARATOR) {
                break;
            }

            self.bump();
        }

        if self.is_non_path_import_symbool() {
            return Ok(segments.into());
        }

        if !self.current_is(&TokenKind::EndFile) {
            self.expect(&TokenKind::EndLine)?;
        }

        Ok(segments.into())
    }

    fn is_non_path_import_symbool(&self) -> bool {
        self.current_is_any(&[CURLY_OPEN, STAR, AS])
    }
}
