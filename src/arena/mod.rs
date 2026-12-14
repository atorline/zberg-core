//! Generational arena. Every handle carries an index and a generation.
//!
//! A slot is never reused with the same generation, so a stale handle always
//! fails instead of silently pointing at a new value.

use std::fmt;

/// A stable, `Copy` reference into an [`Arena`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[allow(dead_code)]
pub struct Handle {
    index: u32,
    generation: u32,
}

#[allow(dead_code)]
impl Handle {
    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({}v{})", self.index, self.generation)
    }
}

/// Why a handle no longer points at a live slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeadHandle {
    pub index: u32,
    pub generation: u32,
    pub live_generation: Option<u32>,
}

impl fmt::Display for DeadHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.live_generation {
            Some(g) => write!(
                f,
                "handle {}v{} is stale (slot is at generation {})",
                self.index, self.generation, g
            ),
            None => write!(
                f,
                "handle {}v{} is out of range",
                self.index, self.generation
            ),
        }
    }
}

impl std::error::Error for DeadHandle {}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: usize,
}

impl<T> Arena<T> {
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
        }
    }

    pub fn insert(&mut self, value: T) -> Handle {
        self.len += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.value.is_none(), "free slot still holds a value");
            slot.value = Some(value);
            Handle {
                index,
                generation: slot.generation,
            }
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(Slot {
                generation: 1,
                value: Some(value),
            });
            Handle {
                index,
                generation: 1,
            }
        }
    }

    pub fn get(&self, handle: Handle) -> Result<&T, DeadHandle> {
        match self.slots.get(handle.index as usize) {
            Some(slot) if slot.generation == handle.generation => {
                slot.value.as_ref().ok_or(DeadHandle {
                    index: handle.index,
                    generation: handle.generation,
                    live_generation: Some(slot.generation),
                })
            }
            Some(slot) => Err(DeadHandle {
                index: handle.index,
                generation: handle.generation,
                live_generation: Some(slot.generation),
            }),
            None => Err(DeadHandle {
                index: handle.index,
                generation: handle.generation,
                live_generation: None,
            }),
        }
    }

    pub fn get_mut(&mut self, handle: Handle) -> Result<&mut T, DeadHandle> {
        match self.slots.get_mut(handle.index as usize) {
            Some(slot) if slot.generation == handle.generation => {
                slot.value.as_mut().ok_or(DeadHandle {
                    index: handle.index,
                    generation: handle.generation,
                    live_generation: Some(slot.generation),
                })
            }
            Some(slot) => Err(DeadHandle {
                index: handle.index,
                generation: handle.generation,
                live_generation: Some(slot.generation),
            }),
            None => Err(DeadHandle {
                index: handle.index,
                generation: handle.generation,
                live_generation: None,
            }),
        }
    }

    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take()?;
        slot.generation = slot.generation.wrapping_add(1).max(1);
        self.free.push(handle.index);
        self.len -= 1;
        Some(value)
    }

    pub fn len(&self) -> usize {
        self.len
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_get_remove() {
        let mut arena = Arena::new();
        let a = arena.insert("a");
        let b = arena.insert("b");
        assert_eq!(arena.get(a).unwrap(), &"a");
        assert_eq!(arena.get(b).unwrap(), &"b");
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.remove(a), Some("a"));
        assert_eq!(arena.len(), 1);
        assert!(arena.get(a).is_err());
        assert_eq!(arena.get(b).unwrap(), &"b");
    }

    #[test]
    fn stale_generation_is_rejected() {
        let mut arena = Arena::new();
        let a = arena.insert(1);
        arena.remove(a).unwrap();
        let b = arena.insert(2);
        assert_eq!(a.index(), b.index());
        assert_ne!(a.generation(), b.generation());
        assert!(arena.get(a).is_err());
        assert_eq!(arena.get(b).unwrap(), &2);
    }

    #[test]
    fn generations_advance_on_reuse() {
        let mut arena = Arena::new();
        let mut previous: Option<Handle> = None;
        for i in 0..1_000 {
            let h = arena.insert(i);
            if let Some(p) = previous {
                assert_eq!(p.index(), h.index());
                assert!(h.generation() > p.generation());
            }
            previous = Some(h);
            arena.remove(h).unwrap();
        }
    }

    #[test]
    fn handle_is_eight_bytes() {
        assert_eq!(std::mem::size_of::<Handle>(), 8);
    }

    #[test]
    fn remove_with_wrong_generation_is_noop() {
        let mut arena = Arena::new();
        let a = arena.insert(1);
        arena.remove(a);
        let b = arena.insert(2);
        assert_eq!(arena.remove(a), None);
        assert_eq!(arena.get(b).unwrap(), &2);
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn random_operations_keep_len_consistent() {
        let mut arena = Arena::new();
        let mut live = Vec::new();
        for i in 0..10_000u32 {
            if i % 3 == 0 && !live.is_empty() {
                let idx = (i as usize * 7) % live.len();
                let h = live.swap_remove(idx);
                assert!(arena.remove(h).is_some());
            } else {
                live.push(arena.insert(i));
            }
            assert_eq!(arena.len(), live.len());
        }
    }
}
