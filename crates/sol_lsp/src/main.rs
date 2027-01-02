//! `sol-lsp`, which an editor starts and talks to over standard input and output.

use std::io::{self, BufReader, Write};
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;

use serde_json::Value;
use sol_lsp::{Server, transport};

fn main() -> ExitCode {
    match serve(&mut io::stdout().lock()) {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("sol-lsp: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Answers messages until `exit` or the end of the input. A check starts only when no message is waiting, so that
/// what is typed while one runs is checked once and not a key at a time.
fn serve(output: &mut impl Write) -> io::Result<u8> {
    let messages = read_messages();
    let mut server = Server::new();
    while let Ok(first) = messages.recv() {
        let mut next = Some(first);
        while let Some(message) = next {
            send(output, &server.handle(&message?))?;
            if let Some(status) = server.exit_status() {
                return Ok(status);
            }
            next = messages.try_recv().ok();
        }
        send(output, &server.check())?;
    }
    // the editor went away without saying `exit`
    Ok(1)
}

fn send(output: &mut impl Write, messages: &[Value]) -> io::Result<()> {
    for message in messages {
        transport::write(output, message)?;
    }
    Ok(())
}

fn read_messages() -> mpsc::Receiver<io::Result<Value>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut input = BufReader::new(io::stdin().lock());
        while let Some(message) = transport::read(&mut input).transpose() {
            let failed = message.is_err();
            if sender.send(message).is_err() || failed {
                break;
            }
        }
    });
    receiver
}
