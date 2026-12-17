use tokenizer::token::{Literal, NumberValue, SuffixedNumber};

use crate::visualize::{Visualize, Visualizer};

impl Visualize for Literal {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        match self {
            Literal::Int(value) => v.write(&value.to_string()),
            Literal::Uint(value) => v.write(&value.to_string()),
            // `{:?}` keeps the `.0` so a float does not read back as an integer
            Literal::Float(value) => v.write(&format!("{value:?}")),
            Literal::Suffixed(SuffixedNumber { value, suffix }) => {
                match value {
                    NumberValue::Uint(value) => v.write(&value.to_string()),
                    NumberValue::Float(value) => v.write(&format!("{value:?}")),
                }
                v.write(suffix.as_str());
            }
            Literal::Bool(value) => v.write(if *value { "true" } else { "false" }),
            Literal::Char(value) => {
                v.write("'");
                escape(*value, '\'', v);
                v.write("'");
            }
            Literal::String(value) => {
                if value.fstr {
                    v.write("f");
                }
                v.write("\"");
                for ch in value.str.chars() {
                    escape(ch, '"', v);
                }
                v.write("\"");
            }
        }
    }
}

/// Uses the escapes the tokenizer understands.
fn escape(ch: char, quote: char, v: &mut Visualizer<'_>) {
    match ch {
        '\n' => v.write("\\n"),
        '\r' => v.write("\\r"),
        '\t' => v.write("\\t"),
        '\\' => v.write("\\\\"),
        ch if ch == quote => {
            v.write("\\");
            v.write(&ch.to_string());
        }
        ch if ch.is_control() => v.write(&format!("\\x{:02x}", ch as u32)),
        ch => v.write(&ch.to_string()),
    }
}
