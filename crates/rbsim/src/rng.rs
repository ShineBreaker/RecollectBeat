//! The game's xorshift128, its load-time destination-area maker, and the process-global
//! cosmetic stream.
//!
//! `Rng::new(seed)` is the chart-seeded load-time source (ledger K63, `scout/random-lanes`);
//! the objects only read the stored lanes during play. `Rng::canonical()` is the separate
//! process-global stream used by Just Reflec particles and other cosmetics, which is never
//! reseeded (K200).

/// xorshift128 as the game's `CRandom` (init `FUN_10065d20`, step `FUN_1014ad20`/`FUN_100078d0`).
#[derive(Debug, Clone)]
pub struct Rng {
    state: [u32; 4],
}

impl Rng {
    /// Seed the generator exactly like `FUN_10065d20`.
    pub fn new(seed: u32) -> Rng {
        let mut x = seed;
        let mut state = [0u32; 4];
        for (i, slot) in state.iter_mut().enumerate() {
            x = ((x >> 30) ^ x)
                .wrapping_mul(0x6C07_8965)
                .wrapping_add(i as u32);
            *slot = x;
        }
        Rng { state }
    }

    /// The process-global cosmetic stream at startup: the four words stored at
    /// `0x10371fd0` in `reflecbeat.dll`'s `.data`. The game never reseeds this
    /// stream (K200), so a fresh session starts here and every menu or effect
    /// draw advances the same state.
    pub fn canonical() -> Rng {
        Rng {
            state: [0x075b_cd15, 0x159a_55e5, 0x1f12_3bb5, 0x0549_1333],
        }
    }

    pub fn next_u32(&mut self) -> u32 {
        let [x, y, z, w] = self.state;
        let t = x ^ (x << 11);
        let out = w ^ (w >> 19) ^ t ^ (t >> 8);
        self.state = [y, z, w, out];
        out
    }

    /// `CRandom::operator() & 0x7fffffff` modulo `n`: what `std::random_shuffle` uses.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0);
        (self.next_u32() & 0x7FFF_FFFF) % n
    }

    /// `std::random_shuffle` as compiled into `FUN_100078d0`: for i in 1..n, swap i with
    /// `below(i + 1)`. The whole bucket is shuffled even when only part of it is usable.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in 1..items.len() {
            let j = self.below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn canonical_stream_matches_the_global_xorshift() {
        let mut rng = Rng::canonical();
        let mut draws = Vec::new();
        for _ in 0..6 {
            let variant = rng.below(3);
            let x = rng.below(37) as i32 - 18;
            let y = rng.below(37) as i32 - 18;
            draws.push((variant, x, y));
        }
        assert_eq!(
            draws,
            [
                (0, -2, -9),
                (0, 1, -2),
                (1, -17, 15),
                (1, 4, -8),
                (2, -8, 4),
                (2, 8, 13),
            ]
        );
    }
}

const EMPTY: i32 = -99_999;

/// One lane region of one side: two `[start, end]` interval pairs (cool-down + neighbour
/// reservation in pair 1, the lane's own last use in pair 2). See `FUN_100a37e0`.
#[derive(Debug, Clone)]
struct Area {
    start: [i32; 3],
    end: [i32; 3],
}

impl Area {
    fn new() -> Area {
        Area {
            start: [EMPTY; 3],
            end: [EMPTY; 3],
        }
    }

    /// Union of `[start, end]` into pair `pair` when they intersect, otherwise replace it
    /// (`FUN_100a37e0`'s helper).
    fn update(&mut self, pair: usize, start: i32, end: i32) {
        if start < self.end[pair] {
            if self.end[pair] < end {
                self.end[pair] = end;
            }
        } else {
            self.start[pair] = start;
            self.end[pair] = end;
        }
    }
}

/// The seven-lane (or three-lane) destination-area maker, one state per side
/// (`CRandomDestAreaMaker`).
#[derive(Debug, Clone)]
pub struct AreaMaker {
    rng: Rng,
    areas: usize,
    /// `sides[side][lane]`
    sides: [[Area; 7]; 2],
}

impl AreaMaker {
    pub fn new(seed: u32, areas: usize) -> AreaMaker {
        assert!(areas <= 7);
        AreaMaker {
            rng: Rng::new(seed),
            areas,
            sides: std::array::from_fn(|_| std::array::from_fn(|_| Area::new())),
        }
    }

    /// `FUN_100a38d0`: pick a lane in `mask` for an object that occupies `[arrival, arrival+dur]`.
    /// Returns 0..=6, or -1 when `dur <= 0`.
    ///
    /// The lane classes are tried in order free / adjacent-protected / recently-used; the first
    /// class that has at least one lane allowed by the mask is shuffled as a whole and its first
    /// allowed entry wins.
    pub fn select(
        &mut self,
        dur: i32,
        arrival: i32,
        side: usize,
        top: bool,
        mask: &[bool; 10],
    ) -> i32 {
        if dur <= 0 {
            return -1;
        }
        let end = arrival + dur;
        let areas = self.areas;
        {
            let side_areas = &mut self.sides[side];
            for a in side_areas.iter_mut().take(areas) {
                for k in 0..3 {
                    if a.end[k] < arrival {
                        a.start[k] = EMPTY;
                        a.end[k] = EMPTY;
                    }
                }
            }
        }
        // Bucket the lanes: class 0 free, 1 neighbour/cool-down, 2 this lane itself recently used.
        let mut buckets: [Vec<usize>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        {
            let side_areas = &self.sides[side];
            for (i, a) in side_areas.iter().enumerate().take(areas) {
                let mut class = 0;
                if arrival <= a.end[1] && a.start[1] <= end {
                    class = 1;
                }
                if arrival <= a.end[2] && a.start[2] <= end {
                    class = 2;
                }
                buckets[class].push(i);
            }
        }
        for bucket in buckets.iter_mut() {
            if bucket.is_empty() {
                continue;
            }
            if !bucket.iter().any(|&lane| mask[lane.min(9)]) {
                continue;
            }
            self.rng.shuffle(bucket);
            let chosen = bucket
                .iter()
                .copied()
                .find(|&lane| mask[lane.min(9)])
                .unwrap_or(bucket[0]);
            let a = &mut self.sides[side][chosen];
            a.update(2, arrival, end);
            if chosen > 0 {
                self.sides[side][chosen - 1].update(1, arrival, end);
            }
            if chosen + 1 < areas {
                self.sides[side][chosen + 1].update(1, arrival, end);
            }
            let cooldown = end + if top { 10 } else { 30 };
            self.sides[side][chosen].update(1, end, cooldown);
            return chosen as i32;
        }
        0
    }

    /// `FUN_100a3720`: reserve the areas touched by a top object at position `pos` (0..=2 maps to
    /// lane 0/3/6) for `[start, start+dur]`.
    pub fn reserve(&mut self, pos: i32, start: i32, dur: i32, side: usize, propagate: bool) {
        if !(0..3).contains(&pos) {
            return;
        }
        let area_index = (pos * 3) as usize;
        if area_index >= self.areas {
            return;
        }
        let end = start + dur;
        self.sides[side][area_index].update(1, start, end);
        if propagate {
            if area_index > 0 {
                self.sides[side][area_index - 1].update(1, start, end);
            }
            if area_index + 1 < self.areas {
                self.sides[side][area_index + 1].update(1, start, end);
            }
        }
    }
}
