//! Fixed-range price ladder with multi-word u64 occupied-level bitmaps.
//! `leading_zeros` finds the highest occupied bid in O(1); `trailing_zeros` finds the lowest occupied ask.

use crate::arena::{OrderArena, NULL_HANDLE};
use crate::types::Qty;

#[derive(Debug, Clone, Copy)]
pub struct PriceLevel {
    pub head: u32,
    pub tail: u32,
    pub total_qty: u64,
    pub count: u32,
}

impl Default for PriceLevel {
    fn default() -> Self {
        Self {
            head: NULL_HANDLE,
            tail: NULL_HANDLE,
            total_qty: 0,
            count: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SideLadder {
    pub levels: Vec<PriceLevel>,
    pub bitmap: Vec<u64>,
    pub is_bid: bool,
    pub best_idx: Option<usize>,
}

impl SideLadder {
    #[must_use]
    pub fn new(num_ticks: usize, is_bid: bool) -> Self {
        let words = num_ticks.div_ceil(64).max(1);
        Self {
            levels: vec![PriceLevel::default(); num_ticks],
            bitmap: vec![0u64; words],
            is_bid,
            best_idx: None,
        }
    }

    #[inline]
    fn set_bit(&mut self, idx: usize) {
        self.bitmap[idx >> 6] |= 1u64 << (idx & 63);
    }

    #[inline]
    fn clear_bit(&mut self, idx: usize) {
        self.bitmap[idx >> 6] &= !(1u64 << (idx & 63));
    }

    /// Recompute `best_idx` using `leading_zeros` (bids) or `trailing_zeros` (asks).
    pub fn refresh_best(&mut self) {
        if self.is_bid {
            for (w_idx, &word) in self.bitmap.iter().enumerate().rev() {
                if word != 0 {
                    let bit = 63 - word.leading_zeros() as usize;
                    self.best_idx = Some((w_idx << 6) | bit);
                    return;
                }
            }
            self.best_idx = None;
        } else {
            for (w_idx, &word) in self.bitmap.iter().enumerate() {
                if word != 0 {
                    let bit = word.trailing_zeros() as usize;
                    self.best_idx = Some((w_idx << 6) | bit);
                    return;
                }
            }
            self.best_idx = None;
        }
    }

    /// Push a newly allocated order handle onto the tail of `level_idx` (FIFO).
    pub fn push_back(&mut self, arena: &mut OrderArena, level_idx: usize, handle: u32, qty: Qty) {
        let lvl = &mut self.levels[level_idx];
        let old_tail = lvl.tail;
        if old_tail == NULL_HANDLE {
            lvl.head = handle;
            lvl.tail = handle;
            arena.get_mut(handle).prev = NULL_HANDLE;
            arena.get_mut(handle).next = NULL_HANDLE;
            self.set_bit(level_idx);
            match self.best_idx {
                None => self.best_idx = Some(level_idx),
                Some(b) => {
                    if (self.is_bid && level_idx > b) || (!self.is_bid && level_idx < b) {
                        self.best_idx = Some(level_idx);
                    }
                }
            }
        } else {
            arena.get_mut(old_tail).next = handle;
            let node = arena.get_mut(handle);
            node.prev = old_tail;
            node.next = NULL_HANDLE;
            self.levels[level_idx].tail = handle;
        }
        let lvl = &mut self.levels[level_idx];
        lvl.total_qty = lvl.total_qty.saturating_add(qty.0);
        lvl.count += 1;
    }

    /// Unlink an arbitrary order handle from `level_idx` in O(1).
    pub fn unlink(&mut self, arena: &mut OrderArena, level_idx: usize, handle: u32, qty: Qty) {
        let (prev, next) = {
            let n = arena.get(handle);
            (n.prev, n.next)
        };

        if prev == NULL_HANDLE {
            self.levels[level_idx].head = next;
        } else {
            arena.get_mut(prev).next = next;
        }

        if next == NULL_HANDLE {
            self.levels[level_idx].tail = prev;
        } else {
            arena.get_mut(next).prev = prev;
        }

        let lvl = &mut self.levels[level_idx];
        lvl.total_qty = lvl.total_qty.saturating_sub(qty.0);
        lvl.count -= 1;

        if lvl.count == 0 {
            self.clear_bit(level_idx);
            if self.best_idx == Some(level_idx) {
                self.refresh_best();
            }
        }
    }
}
