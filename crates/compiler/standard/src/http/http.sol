// std.http: a small HTTP server, as the beacon sample uses it (testMol/gol). Not in docs/PRELUDE.md yet. A stub: the
// signatures are the contract, the bodies are placeholders.

import crate.io.IoError

pub struct Request(target str, text str)

pub struct Response(code u16, text str)

pub struct Server(address str)

Request::{
    pub param(this, name &str) ?str => None

    pub body(this) str => this.text
}

Response::{
    pub text(code u16, body str) This => This(code:, text: body)

    pub json(code u16, body str) This => This(code:, text: body)

    pub status(code u16) This => This(code:, text: "")
}

Server::{
    pub async bind(address str) Res<This, IoError> => Ok(This(address:))

    pub post(&mut this, path &str, handler async Fn(Request) Response) {}

    pub get(&mut this, path &str, handler Fn(Request) Response) {}

    pub async run(&mut this) Res<none, IoError> => Ok
}
