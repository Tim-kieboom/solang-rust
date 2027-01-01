// std.time (docs/PRELUDE.md 8): durations and clocks. A stub: the signatures are the contract, the bodies are placeholders.

const NANOS_PER_MICRO u32 := 1_000
const NANOS_PER_MILLI u32 := 1_000_000
const NANOS_PER_SECOND u32 := 1_000_000_000

const MILLIS_PER_SECOND u64 := 1_000
const MICROS_PER_SECOND u64 := 1_000_000

pub type Nanoseconds := u32 //u32 limit 0..=999_999_999
pub struct Duration(
    secs u64,
    nanos Nanoseconds,
)::{
    impl AutoClone {}
    
    // until a method block may declare constants (O166, docs/TODO.md):
    // pub const ZERO := This.fromNanos(0)
    // pub const MAX := This.make(u64.MAX, NANOS_PER_SECOND - 1)
    
    pub const make(seconds u64, nanos u32) This {
        if nanos < NANOS_PER_SECOND {
            return This(
                secs: seconds,
                nanos: Nanoseconds.(nanos),
            )
        }
        
        nanoAsSec := u64.( u32.(nanos) / NANOS_PER_SECOND )
        secs := (seconds +? nanoAsSec).None{seconds}
        nanos := nanos % NANOS_PER_SECOND
        This(
            secs: seconds,
            nanos: Nanoseconds.(nanos),
        )
    }
    
    pub const fromSeconds(secs u64) This => This(
        secs:, 
        nanos: Nanoseconds.(0),
    )
    
    pub const fromMillis(millis u64) This {
        secs := millis / MILLIS_PER_SECOND
        subsecondMillis := u32.lossy(millis % MILLIS_PER_SECOND)
        
        // SAFETY: (x % 1_000) * 1_000_000 < 1_000_000_000
        //         => x % 1_000 < 1_000
        nanos := Nanoseconds.(subsecondMillis * NANOS_PER_MILLI)
        This(secs:, nanos:)
    }
    
    pub const fromMicros(micros u64) This {
        secs := micros / MICROS_PER_SECOND
        subsecondMicros := u32.lossy(micros % MICROS_PER_SECOND)
        
        // SAFETY: (x % 1_000_000) * 1_000 < 1_000_000_000
        //         => x % 1_000_000 < 1_000_000
        nanos := Nanoseconds.(subsecondMicros * NANOS_PER_MICRO)
        This(secs:, nanos:)
    }
    
    pub const fromNanos(nanos u64) This {
        const NANOS_PER_SECOND_U64 := u64.(NANOS_PER_SECOND)
        
        secs := nanos / NANOS_PER_SECOND_U64
        
        // SAFETY: x % 1_000_000_000 < 1_000_000_000
        subsecondNanos := Nanoseconds.(
            u32.lossy(nanos % NANOS_PER_SECOND_U64)
        )
        
        This(secs:, nanos: subsecondNanos)
    }
    
    pub const asMillis(&this) u128 {
        secMillis := u128.(this.secs) * u128.(MILLIS_PER_SECOND)
        nanoMillis := u128.( u32.(this.nanos) / NANOS_PER_MILLI )
        secMillis + nanoMillis
    }
    
    pub const asMicros(&this) u128 {
        secMicro := u128.(this.secs) * u128.(MICROS_PER_SECOND)
        nanoMicro := u128.( u32.(this.nanos) / NANOS_PER_MICRO )
        secMicro + nanoMicro
    }
    
    pub const asNanos(&this) u128 {
        secNanos := u128.(this.secs) * u128.(NANOS_PER_SECOND)
        nanoNanos := u128.( u32.(this.nanos) )
        secNanos + nanoNanos
    }
    
    // pub const checkedAdd(this, right This) ?This {
    //     mut secs := (this.secs +? right.secs)? 
    //     mut nanos := u32.(this.nanos) + u32.(right.nanos)
    //     if nanos > NANOS_PER_SECOND {
    //         nanos -= NANOS_PER_SECOND
    //         secs := (secs +? 1)?
    //     }
        
    //     debugAssert(nanos < NANOS_PER_SECOND)
    //     Some(This.make(secs, nanos))
    // }
    
    // pub const checkedSub(this, right This) ?This {
    //     mut secs := (this.secs -? right.secs)?
    //     nanos := if u32.(this.nanos) >= u32.(right.nanos) {
    //         u32.(this.nanos) - u32.(right.nanos)
    //     } else if (secs -? 1) is .Some(subSecs) {
    //         secs = subSecs
    //         u32.(this.nanos) + NANOS_PER_SECOND - u32.(right.nanos)
    //     } else {
    //         return None
    //     }
        
    //     debugAssert(nanos < NANOS_PER_SECOND)
    //     Some(This.make(secs, nanos))
    // }
    
    // pub const checkedMul(this, right u32) ?This {
    //     totalNanos := u64.(u32.(this.nanos)) * u64.(right)
    //     extraSecs := totalNanos / u64.(NANOS_PER_SECOND)
    //     nanos := u32.lossy( totalNanos % u64.(NANOS_PER_SECOND) )
        
    //     secs := (this.secs *? u64.(right))
    //         ->Some{secs => secs +? extraSecs}
    //         .flatten()?

    //     debugAssert(nanos < NANOS_PER_SECOND)            
    //     Some(secs)
    // }
    
    // pub const checkedDiv(this, right u32) ?This {
    //     if right == 0 {
    //         return None
    //     }
        
    //     secs := this.secs / u64.(right)
    //     extraSecs := this.secs % u64.(right)
    //     mut nanos := u32.(this.nanos) / right
    //     extraNanos := u32.(this.nanos) % right
        
    //     secNanos = (extraSecs * u64.(NANOS_PER_SECOND))
    //     nanos = u32.lossy(
    //         (secNanos + u64.(extraNanos)) / u64.(right)
    //     )
        
    //     debugAssert(nanos < NANOS_PER_SECOND)
    //     Some(This.make(secs, nanos))
    // }
} 

pub struct Instant(nanos u64)::{
    pub now() This => todo()
}

pub struct SystemTime(nanos u64)::{
    pub now() This => todo()
}
