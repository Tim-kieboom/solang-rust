// std.http: a small HTTP server, as the beacon sample uses it (testSolang/gol). Not in docs/PRELUDE.md yet. A stub: the
// signatures are the contract, the bodies are placeholders.

import crate.io.IoError

pub struct Server(address str)::{
    
    // pub async bind(address str) Res<This, IoError> => todo()
    pub post(&mut this, path &str, handler async Fn(Request) Response) => todo()
    pub get(&mut this, path &str, handler Fn(Request) Response) => todo()
    // pub async run(&mut this) Res<none, IoError> => todo()
}

pub struct Response(code u16, text str)::{
    
    pub status(code u16) This => todo()
    pub text(code u16, body str) This => todo()
    pub json(code u16, body str) This => todo()
}

pub struct Request(target str, text str)::{
    
    pub param(this, name &str) ?str => todo()
    pub body(this) str => this.text
}
