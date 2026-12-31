// std.io (docs/PRELUDE.md 8): the console and the errors of input and output. A stub: `Read`, `Write` and the
// standard streams come when a mock needs them.

import crate.ffi.{CInt, CSize, CSSize}
import crate.mem.sizeOf
import crate.ptr.{Ptr, PtrMut}
import crate.fmt.{Display, FmtError, Formatter, Sink, FmtRes}
import crate.str.Utf8

/// POSIX `write`. GRAMMAR 5.21 would have it `unsafe`, for its raw pointer; `unsafe` calls are not typed yet.
extern "C" (
    write(fd CInt, buffer Ptr<u8>, length CSize) CSSize
)

pub enum IoError(
    NotFound,
    PermissionDenied,
    Other(str),
)

IoError::impl Display {
    fmt(&this, f &mut Formatter&) FmtRes => match this {
        .NotFound => f.write("no such file"),
        .PermissionDenied => f.write("permission denied"),
        .Other(text) => f.write(text),
    }
}

/// Writes to standard output. A failed write (a closed pipe) is dropped.
pub print(value impl Display) {
    emit(1, value, "")
}

/// `print`, followed by a line break.
pub println(value impl Display) {
    emit(1, value, "\n")
}

/// `println` to the error stream.
pub eprintln(value impl Display) {
    emit(2, value, "\n")
}

/// The end of a `main` that returns a `Res` (GRAMMAR 5.19): an `Err` is printed, and `true` says so.
#[lang(reportMain)]
pub reportMain<E: Display>(result Res<none, E>) bool => match result {
    .Ok(..) => false,
    .Err(error) => {
        eprintln(error)
        true
    },
}

/// Memory for text on the stack: a `[256]u8`, once a fixed array can be made (docs/TODO.md). Not on the heap, as
/// "out of memory" is printed too.
struct Room(a Quarter, b Quarter, c Quarter, d Quarter)::{
    make() This => This(a: Quarter.make(), b: Quarter.make(), c: Quarter.make(), d: Quarter.make())
}

struct Quarter(a u128, b u128, c u128, d u128)::{
    make() This => This(a: 0, b: 0, c: 0, d: 0)
}

/// A standard stream, by its number, for one call of a printing function. What is written to it is kept until
/// the call ends or `room` is full, so that a line is one `write` to the system. A panic of a `fmt` writes what
/// there is.
struct Console(file CInt, room Room, used uint)::{
    make(file CInt) This => This(file:, room: Room.make(), used: 0)

    impl Sink {
        writeChar(&mut this, ch char) FmtRes {
            encoded := Utf8.of(ch)
            this.write(encoded.text())
        }
        
        write(&mut this, text &str) FmtRes {
            
            start := Ptr<u8>.(text)
            length := [..]u8.(text).len()
            if length > this.usedSize() {
                this.flush()?
            }
            
            if length > sizeOf<Room>() {
                return writeAll(this.file, start, length)
            }
            
            into := PtrMut.from(&mut this.room).cast<u8>().add(this.used)
            mut index := 0uint
            for index < length {
                unsafe { into.add(index).write(start.add(index).read()) }
                index += 1
            }
            
            this.used += length
            Ok(())
        }
    }
    
    usedSize(&this) uint => sizeOf<Room>() - this.used

    flush(&mut this) FmtRes {
        length := this.used
        this.used = 0
        writeAll(this.file, Ptr.from(&this.room).cast<u8>(), length)
    }

    impl Drop drop(&mut this) {
        _ := this.flush()
    }
}

/// The system may take only a part of what it is given: the rest is given again, until it takes nothing.
writeAll(file CInt, start Ptr<u8>, length uint) Res<none, FmtError> {
    mut done := 0uint
    for done < length {
        written := int.(write(file, start.add(done), CSize.(length - done)))
        if written <= 0 {
            return .Err(FmtError.())
        }
        done += uint.lossy(written)
    }
    return .Ok
}

emit(file CInt, value impl Display, end &str) {
    mut console := Console.make(file)
    mut into := Formatter.make(&mut console)
    _ := value.fmt(&mut into)
    _ := into.write(end)
}
