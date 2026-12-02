//! Preallocated order arena (u32 handles) and preallocated open-addressing OrderId map.
//! Zero heap allocations occur after initialization.

use crate::types::{OrderId, Price, Qty, Side, TraderId};

pub const NULL_HANDLE: u32 = u32::MAX;

/// A single order slot in the preallocated arena.
#[derive(Debug, Clone, Copy)]
pub struct OrderNode {
    pub id: OrderId,
    pub trader: TraderId,
    pub side: Side,
    pub price: Price,
    pub original_qty: Qty,
    pub leaves_qty: Qty,
    pub prev: u32,
    pub next: u32,
    pub level_idx: u32,
    pub active: bool,
}

impl Default for OrderNode {
    fn default() -> Self {
        Self {
            id: OrderId(0),
            trader: TraderId(0),
            side: Side::Bid,
            price: Price(0),
            original_qty: Qty::ZERO,
            leaves_qty: Qty::ZERO,
            prev: NULL_HANDLE,
            next: NULL_HANDLE,
            level_idx: NULL_HANDLE,
            active: false,
        }
    }
}

/// Preallocated arena of `OrderNode`s addressed by `u32` handles.
#[derive(Debug, Clone)]
pub struct OrderArena {
    slots: Vec<OrderNode>,
    free_list: Vec<u32>,
}

impl OrderArena {
    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        let slots = vec![OrderNode::default(); cap];
        let mut free_list = Vec::with_capacity(cap);
        for i in (0..cap).rev() {
            free_list.push(i as u32);
        }
        Self { slots, free_list }
    }

    pub fn alloc(&mut self, node: OrderNode) -> Option<u32> {
        let handle = self.free_list.pop()?;
        self.slots[handle as usize] = node;
        self.slots[handle as usize].active = true;
        Some(handle)
    }

    pub fn free(&mut self, handle: u32) {
        let slot = &mut self.slots[handle as usize];
        slot.active = false;
        slot.prev = NULL_HANDLE;
        slot.next = NULL_HANDLE;
        self.free_list.push(handle);
    }

    #[inline]
    #[must_use]
    pub fn get(&self, handle: u32) -> &OrderNode {
        &self.slots[handle as usize]
    }

    #[inline]
    pub fn get_mut(&mut self, handle: u32) -> &mut OrderNode {
        &mut self.slots[handle as usize]
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.slots.len() - self.free_list.len()
    }
}

/// Open-addressing hash map (`OrderId -> u32` arena handle) with linear probing.
/// Preallocated to 2x `max_orders` power-of-two so it never resizes on the hot path.
#[derive(Debug, Clone)]
pub struct OrderIdMap {
    keys: Vec<u64>,
    vals: Vec<u32>,
    mask: usize,
}

const EMPTY_KEY: u64 = u64::MAX;
const TOMBSTONE_KEY: u64 = u64::MAX - 1;

impl OrderIdMap {
    #[must_use]
    pub fn with_capacity(max_orders: usize) -> Self {
        let cap = (max_orders.saturating_mul(2)).max(16).next_power_of_two();
        Self {
            keys: vec![EMPTY_KEY; cap],
            vals: vec![NULL_HANDLE; cap],
            mask: cap - 1,
        }
    }

    #[inline]
    const fn hash_id(id: u64) -> usize {
        // SplitMix64 finalizer
        let mut z = id.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as usize
    }

    #[must_use]
    pub fn get(&self, id: OrderId) -> Option<u32> {
        let k = id.0;
        if k >= TOMBSTONE_KEY {
            return None;
        }
        let mut idx = Self::hash_id(k) & self.mask;
        loop {
            let slot_k = self.keys[idx];
            if slot_k == k {
                return Some(self.vals[idx]);
            }
            if slot_k == EMPTY_KEY {
                return None;
            }
            idx = (idx + 1) & self.mask;
        }
    }

    pub fn insert(&mut self, id: OrderId, handle: u32) -> bool {
        let k = id.0;
        if k >= TOMBSTONE_KEY {
            return false;
        }
        let mut idx = Self::hash_id(k) & self.mask;
        let mut first_tomb: Option<usize> = None;
        loop {
            let slot_k = self.keys[idx];
            if slot_k == k {
                return false; // Duplicate OrderId
            }
            if slot_k == TOMBSTONE_KEY && first_tomb.is_none() {
                first_tomb = Some(idx);
            } else if slot_k == EMPTY_KEY {
                let target = first_tomb.unwrap_or(idx);
                self.keys[target] = k;
                self.vals[target] = handle;
                return true;
            }
            idx = (idx + 1) & self.mask;
        }
    }

    pub fn remove(&mut self, id: OrderId) -> Option<u32> {
        let k = id.0;
        if k >= TOMBSTONE_KEY {
            return None;
        }
        let mut idx = Self::hash_id(k) & self.mask;
        loop {
            let slot_k = self.keys[idx];
            if slot_k == k {
                let val = self.vals[idx];
                self.keys[idx] = TOMBSTONE_KEY;
                self.vals[idx] = NULL_HANDLE;
                return Some(val);
            }
            if slot_k == EMPTY_KEY {
                return None;
            }
            idx = (idx + 1) & self.mask;
        }
    }
}
