//! The memory of `malloc`, `realloc` and `free`. Memory that is freed is never given out again, and `realloc`
//! always moves, so that a pointer that was kept from before is found when it is used.

use std::collections::BTreeMap;

use crate::{Leftover, RunError};

/// Where the heap is: above the literals, and within what a word of 32 bits reaches.
pub(crate) const HEAP: u64 = 1 << 29;
/// The bytes of all allocations of a run, those that were freed too.
const MAX_HEAP: u64 = 1 << 26;
/// What C's `malloc` aligns to.
const ALIGN: u64 = 16;

#[derive(Debug, Default)]
pub(crate) struct Heap {
    bytes: Vec<u8>,
    /// by the address of the first byte
    allocations: BTreeMap<u64, Allocation>,
}

#[derive(Debug, Clone, Copy)]
struct Allocation {
    length: u64,
    state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Alive,
    Freed,
}

impl Heap {
    /// The address of `length` new bytes, all zero; the null pointer when there are not that many.
    pub(crate) fn allocate(&mut self, length: u64) -> u64 {
        // the gap in front keeps two allocations apart, also empty ones
        let start = (self.bytes.len() as u64 + 1).next_multiple_of(ALIGN);
        let Some(end) = start.checked_add(length).filter(|end| *end <= MAX_HEAP) else {
            return 0;
        };
        // at most `MAX_HEAP`
        self.bytes.resize(end as usize, 0);
        let allocation = Allocation {
            length,
            state: State::Alive,
        };
        self.allocations.insert(HEAP + start, allocation);
        HEAP + start
    }

    /// Moves the allocation at `address` to one of `length` bytes. The old one stays when there are not that
    /// many, as in C. The null pointer is allocated anew.
    pub(crate) fn reallocate(&mut self, address: u64, length: u64) -> Result<u64, RunError> {
        if address == 0 {
            return Ok(self.allocate(length));
        }
        let old = self.live(address)?;
        let moved = self.allocate(length);
        if moved != 0 {
            let from = (address - HEAP) as usize;
            let kept = old.min(length) as usize;
            self.bytes
                .copy_within(from..from + kept, (moved - HEAP) as usize);
            self.free(address)?;
        }
        Ok(moved)
    }

    /// Frees the allocation that starts at `address`; the null pointer is nothing to free.
    pub(crate) fn free(&mut self, address: u64) -> Result<(), RunError> {
        if address == 0 {
            return Ok(());
        }
        self.live(address)?;
        if let Some(allocation) = self.allocations.get_mut(&address) {
            allocation.state = State::Freed;
        }
        Ok(())
    }

    /// What was allocated and not freed.
    pub(crate) fn leftover(&self) -> Leftover {
        let alive = self
            .allocations
            .values()
            .filter(|allocation| allocation.state == State::Alive);
        alive.fold(Leftover::default(), |left, allocation| Leftover {
            allocations: left.allocations + 1,
            bytes: left.bytes + allocation.length,
        })
    }

    /// The length of the live allocation that starts at `address`.
    fn live(&self, address: u64) -> Result<u64, RunError> {
        match self.allocations.get(&address) {
            Some(allocation) if allocation.state == State::Alive => Ok(allocation.length),
            _ => Err(RunError::BadFree),
        }
    }

    /// Where in `bytes` the `length` bytes at `address` are, which one live allocation has to hold.
    fn range(&self, address: u64, length: u64) -> Result<std::ops::Range<usize>, RunError> {
        let Some((&start, allocation)) = self.allocations.range(..=address).next_back() else {
            return Err(RunError::OutOfBounds);
        };
        let end = address.checked_add(length).ok_or(RunError::OutOfBounds)?;
        if end > start + allocation.length {
            return Err(RunError::OutOfBounds);
        }
        if allocation.state == State::Freed {
            return Err(RunError::UseAfterFree);
        }
        Ok((address - HEAP) as usize..(end - HEAP) as usize)
    }

    pub(crate) fn bytes(&self, address: u64, length: u64) -> Result<&[u8], RunError> {
        let range = self.range(address, length)?;
        Ok(&self.bytes[range])
    }

    pub(crate) fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), RunError> {
        let range = self.range(address, bytes.len() as u64)?;
        self.bytes[range].copy_from_slice(bytes);
        Ok(())
    }
}
