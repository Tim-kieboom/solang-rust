use vocab::{Literal, NumberValue, StringKind, SuffixedNumber};

use utils::visualize::Writer;

use crate::visualize::{Visualize, Visualizer};

impl Visualize<Visualizer<'_>> for Literal {
    fn visualize(&self, v: &mut Visualizer<'_>) {
        write_literal(v, self);
    }
}

/// Prints a literal the way the tokenizer reads it back. The HIR printer uses it too.
pub fn write_literal(v: &mut Writer, literal: &Literal) {
    {
        match literal {
            Literal::Int(value) => v.write(&value.to_string()),
            Literal::Uint(value) => v.write(&value.to_string()),
            // `{:?}` keeps the `.0` so a float does not read back as an integer
            Literal::Float(value) => v.write(&format!("{value:?}")),
            Literal::Suffixed(SuffixedNumber { value, suffix }) => {
                match value {
                    NumberValue::Uint(value) => v.write(&value.to_string()),
                    NumberValue::Int(value) => v.write(&value.to_string()),
                    NumberValue::Float(value) => v.write(&format!("{value:?}")),
                }
                v.write(suffix.as_str());
            }
            Literal::Bytes(value) => {
                v.write("b\"");
                for byte in value.iter() {
                    match byte {
                        b'"' => v.write("\\\""),
                        b'\\' => v.write("\\\\"),
                        0x20..=0x7E => v.write(&char::from(*byte).to_string()),
                        _ => v.write(&format!("\\x{byte:02X}")),
                    }
                }
                v.write("\"");
            }
            Literal::Bool(value) => v.write(if *value { "true" } else { "false" }),
            Literal::Char(value) => {
                v.write("'");
                escape(*value, '\'', v);
                v.write("'");
            }
            Literal::String(value) => {
                match value.kind {
                    StringKind::Plain => (),
                    StringKind::Format => v.write("f"),
                    StringKind::FormatArgs => v.write("fstr"),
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
fn escape(ch: char, quote: char, v: &mut Writer) {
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
