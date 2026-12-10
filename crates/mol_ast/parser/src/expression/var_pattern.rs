use ast::{TypeModifier, VariablePattern};
use tokenizer::token::TokenKind;

use crate::{
    parser::FileParser,
    utils::{CURLY_OPEN, MUT, ROUND_OPEN},
};

impl<'ctx, 'src> FileParser<'ctx, 'src> {
    pub(super) fn parse_var_pattern(
        &mut self,
        default_modifier: TypeModifier,
    ) -> ast::Result<VariablePattern> {
        let is_mut = self.current_is(&MUT);
        let mut modifier = None;
        if is_mut {
            self.bump();
            modifier = Some(TypeModifier::Mut);
        }

        if self.current_is_ident("_") {
            self.bump();
            return Ok(VariablePattern::Discard);
        }

        match &self.token().kind {
            TokenKind::Ident(_) => {
                let name = self.try_bump_consume_ident()?;
                if self.current_is(&CURLY_OPEN) {
                    if modifier.is_some() {
                        return Err(ast::Fault::new_error(
                            ast::FaultKind::MutOnConstructorPattern,
                            name.span,
                        ));
                    }

                    return self.parse_constructor_pattern();
                }
                let modifier = modifier.unwrap_or(default_modifier);
                Ok(VariablePattern::Variable { name, modifier })
            }
            &ROUND_OPEN => todo!("tuple"),
            &CURLY_OPEN => todo!("named tuple"),
            _ => Err(ast::Fault::new_error(
                ast::FaultKind::ExpectedPatternStart(
                    self.token().kind.to_string().into_boxed_str(),
                ),
                self.token().span,
            )),
        }
    }

    fn parse_constructor_pattern(&mut self) -> ast::Result<VariablePattern> {
        todo!()
    }
}
