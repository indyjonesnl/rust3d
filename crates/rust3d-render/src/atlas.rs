//! Which part of which page of an atlas holds what. Knows nothing of graphics memory.

use std::{collections::HashMap, hash::Hash};

/// After this many frames without use, something may make room for something new, rather than
/// adding a page.
const STALE: u64 = 300;

/// Many small images on pages of one size. `T` is whatever belongs to an image.
#[derive(Debug)]
pub(crate) struct Atlas<K, T> {
    size: u32,
    max_pages: usize,
    pages: Vec<Page>,
    entries: HashMap<K, Entry<T>>,
    frame: u64,
}

#[derive(Debug)]
struct Entry<T> {
    /// `None` if it is empty, which is worth remembering too.
    slot: Option<Slot>,
    value: T,
    used: u64,
}

/// A place on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub page: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl<K: Eq + Hash, T> Atlas<K, T> {
    pub fn new(size: u32, max_pages: usize) -> Self {
        Self { size, max_pages, pages: Vec::new(), entries: HashMap::new(), frame: 0 }
    }

    /// How many pages there are.
    pub fn pages(&self) -> u32 {
        self.pages.len() as u32
    }

    /// What was used up to now may be replaced from now on.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// Finds an image, and keeps it for this frame.
    pub fn get(&mut self, key: &K) -> Option<(Option<Slot>, &T)> {
        let entry = self.entries.get_mut(key)?;
        entry.used = self.frame;
        Some((entry.slot, &entry.value))
    }

    /// Remembers that an image is empty.
    pub fn insert_empty(&mut self, key: K, value: T) {
        self.entries.insert(key, Entry { slot: None, value, used: self.frame });
    }

    /// Finds room for an image, if need be instead of others that this frame did not use.
    /// `None` if there is none.
    pub fn insert(&mut self, key: K, value: T, width: u32, height: u32) -> Option<Slot> {
        if width > self.size || height > self.size {
            return None;
        }
        let slot = self.find(width, height).or_else(|| {
            let stale = self.frame.saturating_sub(STALE);
            if self.remove(|entry| entry.used < stale) {
                let slot = self.find(width, height);
                if slot.is_some() {
                    return slot;
                }
            }
            if self.pages.len() < self.max_pages {
                self.pages.push(Page::new(self.size));
            } else {
                let frame = self.frame;
                self.remove(|entry| entry.used < frame);
            }
            self.find(width, height)
        })?;
        self.entries.insert(key, Entry { slot: Some(slot), value, used: self.frame });
        Some(slot)
    }

    fn find(&mut self, width: u32, height: u32) -> Option<Slot> {
        (0..).zip(&mut self.pages).find_map(|(page, shelves)| {
            let (x, y) = shelves.insert(width, height)?;
            Some(Slot { page, x, y, width, height })
        })
    }

    /// Frees everything whose value is not wanted any more.
    pub fn retain(&mut self, wanted: impl Fn(&T) -> bool) {
        self.remove(|entry| !wanted(&entry.value));
    }

    /// Whether anything was removed.
    fn remove(&mut self, unwanted: impl Fn(&Entry<T>) -> bool) -> bool {
        let before = self.entries.len();
        let pages = &mut self.pages;
        self.entries.retain(|_, entry| {
            let remove = unwanted(entry);
            if let (true, Some(slot)) = (remove, entry.slot) {
                pages[slot.page as usize].remove(slot);
            }
            !remove
        });
        self.entries.len() < before
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// A square divided into shelves, each as high as the highest thing on it.
#[derive(Debug)]
struct Page {
    size: u32,
    /// From top to bottom, without gaps.
    shelves: Vec<Shelf>,
}

#[derive(Debug)]
struct Shelf {
    y: u32,
    height: u32,
    /// Free parts from left to right, as start and end. They never touch.
    free: Vec<(u32, u32)>,
}

impl Page {
    fn new(size: u32) -> Self {
        // One empty shelf, which is divided when something is put on it.
        Self { size, shelves: vec![Shelf { y: 0, height: size, free: vec![(0, size)] }] }
    }

    fn insert(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        // Shelves of a few heights are easier to use again.
        let height = height.max(1).next_multiple_of(4).min(self.size);
        let size = self.size;
        let fits = |shelf: &(usize, &Shelf)| {
            shelf.1.height >= height && shelf.1.free.iter().any(|(a, b)| b - a >= width)
        };
        // A shelf that is hardly higher, or else an empty one, or else any.
        let cost = |shelf: &Shelf| {
            let waste = shelf.height - height;
            match (shelf.is_empty(size), waste <= height / 4) {
                (false, true) => (0, waste),
                (true, _) => (1, waste),
                (false, false) => (2, waste),
            }
        };
        let shelves = self.shelves.iter().enumerate();
        let (index, _) = shelves.filter(fits).min_by_key(|(_, shelf)| cost(shelf))?;
        let shelf = &mut self.shelves[index];
        if shelf.is_empty(size) && shelf.height > height {
            let rest =
                Shelf { y: shelf.y + height, height: shelf.height - height, free: vec![(0, size)] };
            shelf.height = height;
            self.shelves.insert(index + 1, rest);
        }
        let shelf = &mut self.shelves[index];
        let gap = shelf.free.iter().position(|(a, b)| b - a >= width)?;
        let (start, end) = &mut shelf.free[gap];
        let x = *start;
        *start += width;
        if start == end {
            shelf.free.remove(gap);
        }
        Some((x, shelf.y))
    }

    fn remove(&mut self, slot: Slot) {
        let Some(index) = self.shelves.iter().position(|shelf| shelf.y == slot.y) else { return };
        let free = &mut self.shelves[index].free;
        let at = free.partition_point(|(start, _)| *start < slot.x);
        free.insert(at, (slot.x, slot.x + slot.width));
        free.dedup_by(|next, previous| {
            let touch = previous.1 == next.0;
            if touch {
                previous.1 = next.1;
            }
            touch
        });
        // Empty shelves next to each other become one.
        let size = self.size;
        self.shelves.dedup_by(|next, previous| {
            let both = next.is_empty(size) && previous.is_empty(size);
            if both {
                previous.height += next.height;
            }
            both
        });
    }
}

impl Shelf {
    fn is_empty(&self, size: u32) -> bool {
        self.free == [(0, size)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: &Slot, b: &Slot) -> bool {
        a.page == b.page
            && a.x < b.x + b.width
            && b.x < a.x + a.width
            && a.y < b.y + b.height
            && b.y < a.y + a.height
    }

    #[test]
    fn nothing_overlaps_and_removing_makes_room() {
        let mut atlas: Atlas<u32, u32> = Atlas::new(256, 3);
        let mut state = 7u32;
        let mut random = |below: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) % below
        };
        let mut slots: HashMap<u32, Slot> = HashMap::new();
        for key in 0..3000 {
            let (width, height) = (1 + random(60), 1 + random(60));
            if let Some(slot) = atlas.insert(key, key, width, height) {
                assert!(slot.x + width <= 256 && slot.y + height <= 256);
                assert!(slots.values().all(|other| !overlap(&slot, other)), "{slot:?}");
                slots.insert(key, slot);
            }
            if key % 40 == 39 {
                let divisor = 2 + random(4);
                atlas.retain(|value| value % divisor == 0);
                slots.retain(|key, _| key % divisor == 0);
                assert_eq!(atlas.len(), slots.len());
            }
        }
        atlas.retain(|_| false);
        // All of it is free again, in one piece.
        for page in 0..3 {
            let slot = atlas.insert(page, page, 256, 256).unwrap();
            assert_eq!((slot.page, slot.x, slot.y), (page, 0, 0));
        }
    }

    #[test]
    fn pages_are_well_filled() {
        // Icons of 128 with a margin of 8: 14 x 14 fit on a page of 2048.
        let mut atlas: Atlas<u32, ()> = Atlas::new(2048, 2);
        for key in 0..14 * 14 {
            assert_eq!(atlas.insert(key, (), 144, 144).unwrap().page, 0);
        }
        assert_eq!(atlas.insert(999, (), 144, 144).unwrap().page, 1);
    }

    #[test]
    fn a_full_atlas_replaces_what_this_frame_does_not_use() {
        let mut atlas: Atlas<u32, ()> = Atlas::new(64, 1);
        for key in 0..4 {
            assert!(atlas.insert(key, (), 32, 32).is_some());
        }
        // Everything is in use.
        assert_eq!(atlas.insert(4, (), 32, 32), None);
        atlas.next_frame();
        assert!(atlas.get(&2).is_some());
        assert!(atlas.insert(4, (), 32, 32).is_some());
        assert!(atlas.get(&2).is_some() && atlas.get(&0).is_none());
        assert_eq!(atlas.pages(), 1);
        // Too large for any page.
        assert_eq!(atlas.insert(5, (), 65, 1), None);
    }

    #[test]
    fn old_images_go_before_a_page_is_added() {
        let mut atlas: Atlas<u32, ()> = Atlas::new(64, 2);
        atlas.insert(0, (), 64, 64);
        for _ in 0..=STALE {
            atlas.next_frame();
        }
        atlas.insert(1, (), 64, 64);
        assert_eq!(atlas.pages(), 1);
        atlas.next_frame();
        atlas.insert(2, (), 64, 64);
        assert_eq!(atlas.pages(), 2);
    }
}
