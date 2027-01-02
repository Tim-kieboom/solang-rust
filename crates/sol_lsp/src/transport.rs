//! The framing of the protocol: headers, an empty line and that many bytes of JSON.

use std::io::{self, BufRead, Read, Write};

use serde_json::Value;

const LENGTH: &str = "Content-Length:";

/// The next message, `None` at the end of the input.
pub fn read(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix(LENGTH) {
            length = value.trim().parse::<u64>().ok();
        }
    }
    let length = length.ok_or_else(|| invalid("a message without a Content-Length"))?;
    // read through `take`, so that a wrong length allocates nothing ahead of the bytes
    let mut body = vec![];
    input.take(length).read_to_end(&mut body)?;
    if body.len() as u64 != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| invalid(&error.to_string()))
}

pub fn write(output: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    write!(output, "{LENGTH} {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
