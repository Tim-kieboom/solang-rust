//! Concurrency (GRAMMAR 5.20, 5.25): threads, channels, shared state and `move` closures.

useThreads() {
    handle := thread.start(Fn{=> heavy(input) })
    counter := Arc.make(Mutex.(0))
    other := counter.copy
    thread.start(Fn{=> *other.lock() += 1 })
    (tx, rx) := channel<int>()
    thread.start(Fn{=> tx.send(1)? })
    owned := thread.start(move Fn{=> consume(data) })
}

const HITS Atomic<uint> := Atomic.(0)
const LIMIT uint := 10
