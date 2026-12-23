use tokenizer::token::{TokenKind, symbol::Symbol};

use crate::{
    Attribute, Lifetime,
    visualize::{Visualize, Visualizer},
};

impl Visualize<Visualizer<'_>> for Lifetime {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write("'");
        v.write(self.name.as_str());
    }
}

impl Visualize<Visualizer<'_>> for Attribute {
    /// `#[name]`, `#[name(args)]` or `#![name(args)]`; the arguments are printed token by token.
    fn visualize(&self, v: &mut Visualizer<'_>) {
        v.write(if self.kind.is_node() { "#[" } else { "#![" });
        v.write(&self.name);
        if let Some(arguments) = &self.arguments {
            v.write("(");
            let mut previous: Option<&TokenKind> = None;
            for token in arguments.iter() {
                if let Some(previous) = previous
                    && space_between(previous, &token.kind)
                {
                    v.write(" ");
                }
                v.write(&token.kind.to_string());
                previous = Some(&token.kind);
            }
            v.write(")");
        }
        v.write("]");
    }
}

impl Visualizer<'_> {
    /// Every attribute on a line of its own, in front of the node that follows.
    pub(super) fn attributes(&mut self, attributes: &[Attribute]) {
        for attribute in attributes {
            attribute.visualize(self);
            self.newline();
        }
    }

    /// Every attribute on the same line, each followed by a space: `#[from] `.
    pub(super) fn inline_attributes(&mut self, attributes: &[Attribute]) {
        for attribute in attributes {
            attribute.visualize(self);
            self.write(" ");
        }
    }

    /// `'a ` when there is a lifetime, nothing otherwise.
    pub(super) fn lifetime_prefix(&mut self, lifetime: &Option<Lifetime>) {
        if let Some(lifetime) = lifetime {
            lifetime.visualize(self);
            self.write(" ");
        }
    }
}

/// `Debug, Clone` and `if(debug)`: no space before `,` `)` `]` `.` or a `(` after a name, none after `(` `[` `.`.
fn space_between(previous: &TokenKind, next: &TokenKind) -> bool {
    let no_space_after = matches!(
        previous,
        TokenKind::Symbol(Symbol::RoundOpen | Symbol::SquareOpen | Symbol::Dot)
    );
    let no_space_before = matches!(
        next,
        TokenKind::Symbol(Symbol::Comma | Symbol::RoundClose | Symbol::SquareClose | Symbol::Dot)
    );
    // `if(debug)` is a call shape, `a, (b)` is a group after a comma
    let call_shape = matches!(previous, TokenKind::Ident(_))
        && matches!(next, TokenKind::Symbol(Symbol::RoundOpen));
    !(no_space_after || no_space_before || call_shape)
}
