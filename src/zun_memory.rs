//! Safe translation of the `ZunMemory` allocation/registry wrapper
//! (`ZunMemory.cpp`). The original calls `malloc`/`free` and its
//! `AddToRegistry` helper returns the allocation unchanged; the `unsafe`
//! pointer API is replaced by owned byte buffers addressed through handles.

#[derive(Clone, Debug, PartialEq, Eq)]
struct Allocation {
    bytes: Vec<u8>,
    debug_text: String,
}

/// Allocator/registry facade. Handle `0` is the null pointer equivalent and
/// valid allocations start at `1`.
#[derive(Clone, Debug)]
pub struct ZunMemory {
    slots: Vec<Option<Allocation>>,
    free: Vec<usize>,
    registry_in_use: bool,
}

impl Default for ZunMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl ZunMemory {
    /// `ZunMemory::ZunMemory`: `bRegistryInUse = 0`.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            registry_in_use: false,
        }
    }

    /// `ZunMemory::Alloc(size, debugText)`: returns a fresh zeroed allocation.
    /// `debug_text` is retained for registry/diagnostic parity.
    pub fn alloc(&mut self, size: usize, debug_text: &str) -> usize {
        let allocation = Allocation {
            bytes: vec![0; size],
            debug_text: debug_text.to_owned(),
        };
        if let Some(slot) = self.free.pop() {
            self.slots[slot] = Some(allocation);
            slot + 1
        } else {
            self.slots.push(Some(allocation));
            self.slots.len()
        }
    }

    /// `ZunMemory::Free(ptr)`: releases an allocation. Returns `false` for a
    /// null or already-freed handle (the reference would pass it to `free`).
    pub fn free(&mut self, handle: usize) -> bool {
        let Some(index) = handle.checked_sub(1) else {
            return false;
        };
        let Some(slot) = self.slots.get_mut(index) else {
            return false;
        };
        if slot.take().is_some() {
            self.free.push(index);
            true
        } else {
            false
        }
    }

    /// `ZunMemory::AddToRegistry(ptr, size, name)`: the native helper only
    /// returns `ptr`, so the handle is returned unchanged.
    pub fn add_to_registry(&mut self, handle: usize, _size: usize, _name: &str) -> usize {
        handle
    }

    pub fn registry_in_use(&self) -> bool {
        self.registry_in_use
    }

    pub fn bytes(&self, handle: usize) -> Option<&[u8]> {
        let index = handle.checked_sub(1)?;
        self.slots
            .get(index)
            .and_then(Option::as_ref)
            .map(|a| a.bytes.as_slice())
    }

    pub fn bytes_mut(&mut self, handle: usize) -> Option<&mut [u8]> {
        let index = handle.checked_sub(1)?;
        self.slots
            .get_mut(index)
            .and_then(Option::as_mut)
            .map(|a| a.bytes.as_mut_slice())
    }

    pub fn debug_text(&self, handle: usize) -> Option<&str> {
        let index = handle.checked_sub(1)?;
        self.slots
            .get(index)
            .and_then(Option::as_ref)
            .map(|a| a.debug_text.as_str())
    }

    pub fn allocated_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn slot_capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_free_reuses_slots_and_tracks_registry_flags() {
        let mut memory = ZunMemory::new();
        assert!(!memory.registry_in_use());
        let a = memory.alloc(8, "./system\\global.h");
        let b = memory.alloc(4, "bgscroll");
        assert_eq!((a, b), (1, 2));
        assert_eq!(memory.allocated_count(), 2);
        assert_eq!(memory.slot_capacity(), 2);
        assert_eq!(memory.bytes(a).map(|s| s.len()), Some(8));
        assert_eq!(memory.bytes(a), Some([0u8; 8].as_slice()));
        assert_eq!(memory.debug_text(b), Some("bgscroll"));
        memory.bytes_mut(a).unwrap()[0] = 0x5A;
        assert_eq!(memory.bytes(a).unwrap()[0], 0x5A);

        // AddToRegistry returns the original pointer/handle unchanged.
        assert_eq!(memory.add_to_registry(a, 8, "SprtCtrlInf"), a);
        assert_eq!(memory.allocated_count(), 2);

        // Reuse the freed slot and reject double-free / null handles.
        assert!(memory.free(a));
        assert!(!memory.free(a));
        assert!(!memory.free(0));
        assert!(memory.bytes(a).is_none());
        assert_eq!(memory.allocated_count(), 1);
        let c = memory.alloc(2, "CardAttackInf");
        assert_eq!(c, a);
        assert_eq!(memory.slot_capacity(), 2);
        assert_eq!(memory.bytes(c).map(|s| s.len()), Some(2));
    }
}
