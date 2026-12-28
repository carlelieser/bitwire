//! A sorted list in blocks: finding an entry's index, inserting, removing,
//! and reading a range by index each pass at most every block's count and
//! one block's entries, O(√n) for the lists a view holds.

use std::cell::Cell;
use std::cmp::Ordering;

pub const SPLIT: usize = 512;
pub const MERGE: usize = 128;

/// Entries kept in the order a comparison gives; no two compare equal.
#[derive(Debug)]
pub struct Order<E> {
    blocks: Vec<Vec<E>>,
    len: usize,
    work: Cell<u64>,
}

struct Spot {
    block: usize,
    slot: usize,
    index: usize,
}

impl<E> Default for Order<E> {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            len: 0,
            work: Cell::new(0),
        }
    }
}

impl<E> Order<E> {
    /// The list of `entries`, which are already in order.
    pub fn from_sorted(entries: Vec<E>) -> Self {
        let len = entries.len();
        let mut blocks = Vec::with_capacity(len.div_ceil(SPLIT / 2));
        let mut rest = entries.into_iter().peekable();
        while rest.peek().is_some() {
            blocks.push(rest.by_ref().take(SPLIT / 2).collect());
        }
        Self {
            blocks,
            len,
            work: Cell::new(0),
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn work(&self) -> u64 {
        self.work.get()
    }

    pub fn range(&self, offset: usize, count: usize) -> Vec<&E> {
        let Some((first, slot)) = self.block_at(offset) else {
            return Vec::new();
        };
        let entries = self.blocks[first..].iter().flatten().skip(slot).take(count);
        entries.collect()
    }

    pub fn index_of<P>(&self, probe: &P, compare: impl Fn(&E, &P) -> Ordering) -> Option<usize> {
        let spot = self.locate(probe, &compare);
        let found = self.blocks.get(spot.block)?.get(spot.slot)?;
        self.counted(&compare, found, probe).is_eq().then_some(spot.index)
    }

    pub fn insert<P>(&mut self, entry: E, probe: &P, compare: impl Fn(&E, &P) -> Ordering) -> usize {
        let spot = self.locate(probe, &compare);
        if self.blocks.is_empty() {
            self.blocks.push(Vec::new());
        }
        let block = spot.block.min(self.blocks.len() - 1);
        let slot = if block == spot.block {
            spot.slot
        } else {
            self.blocks[block].len()
        };
        self.blocks[block].insert(slot, entry);
        self.len += 1;
        if self.blocks[block].len() > SPLIT {
            let upper = self.blocks[block].split_off(SPLIT / 2);
            self.blocks.insert(block + 1, upper);
        }
        spot.index
    }

    pub fn remove<P>(&mut self, probe: &P, compare: impl Fn(&E, &P) -> Ordering) -> Option<usize> {
        let spot = self.locate(probe, &compare);
        let found = self.blocks.get(spot.block)?.get(spot.slot)?;
        if !self.counted(&compare, found, probe).is_eq() {
            return None;
        }
        self.blocks[spot.block].remove(spot.slot);
        self.len -= 1;
        self.rebalance(spot.block);
        Some(spot.index)
    }

    fn rebalance(&mut self, block: usize) {
        if self.blocks[block].is_empty() {
            self.blocks.remove(block);
            return;
        }
        let is_small = self.blocks[block].len() < MERGE;
        if !is_small || self.blocks.len() < 2 {
            return;
        }
        let left = block.saturating_sub(usize::from(block + 1 == self.blocks.len()));
        let right = self.blocks.remove(left + 1);
        self.blocks[left].extend(right);
        if self.blocks[left].len() > SPLIT {
            let half = self.blocks[left].len() / 2;
            let upper = self.blocks[left].split_off(half);
            self.blocks.insert(left + 1, upper);
        }
    }

    /// The first place not before `probe`.
    fn locate<P>(&self, probe: &P, compare: &impl Fn(&E, &P) -> Ordering) -> Spot {
        let block = self.blocks.partition_point(|entries| {
            let last = entries.last().expect("no empty block");
            self.counted(compare, last, probe).is_lt()
        });
        let before: usize = self.blocks[..block].iter().map(Vec::len).sum();
        self.tick(block);
        let slot = self.blocks.get(block).map_or(0, |entries| {
            entries.partition_point(|entry| self.counted(compare, entry, probe).is_lt())
        });
        Spot {
            block,
            slot,
            index: before + slot,
        }
    }

    fn block_at(&self, index: usize) -> Option<(usize, usize)> {
        let mut rest = index;
        for (block, entries) in self.blocks.iter().enumerate() {
            self.tick(1);
            if rest < entries.len() {
                return Some((block, rest));
            }
            rest -= entries.len();
        }
        None
    }

    fn counted<P>(&self, compare: &impl Fn(&E, &P) -> Ordering, left: &E, right: &P) -> Ordering {
        self.tick(1);
        compare(left, right)
    }

    fn tick(&self, steps: usize) {
        let steps = u64::try_from(steps).expect("steps fit u64");
        self.work.set(self.work.get() + steps);
    }
}
