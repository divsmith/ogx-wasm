//! Read-ahead cache between the DVD drive and slow host storage.
//!
//! The owner passes guest reads to [`ReadAhead::read`], carries out what
//! [`ReadAhead::take_fetches`] asks for, in any order, reports each with
//! [`ReadAhead::fetched`], and collects finished reads from
//! [`ReadAhead::take_ready`]. It does no I/O and knows nothing about time.

use std::collections::{BTreeMap, VecDeque};

pub const CHUNK: u32 = 128 * 1024;
/// Chunks kept: 16 MiB.
const CAPACITY: usize = 128;
/// Most chunks fetched ahead of a sequential reader: 2 MiB.
const MAX_WINDOW: u64 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fetch {
    pub offset: u64,
    pub len: u32,
}

struct Chunk {
    /// `None` while the fetch is under way.
    data: Option<Vec<u8>>,
    used: u64,
}

struct Read {
    id: u32,
    offset: u64,
    len: u32,
}

pub struct ReadAhead {
    size: u64,
    chunks: BTreeMap<u64, Chunk>,
    reads: VecDeque<Read>,
    ready: Vec<(u32, Result<Vec<u8>, ()>)>,
    fetches: Vec<Fetch>,
    clock: u64,
    /// Where the next read starts if the guest is reading sequentially.
    expected: u64,
    window: u64,
    hits: u64,
    misses: u64,
}

impl ReadAhead {
    /// A cache for an image of `size` bytes.
    pub fn new(size: u64) -> Self {
        ReadAhead {
            size,
            chunks: BTreeMap::new(),
            reads: VecDeque::new(),
            ready: Vec::new(),
            fetches: Vec::new(),
            clock: 0,
            expected: 0,
            window: 1,
            hits: 0,
            misses: 0,
        }
    }

    /// Reads served at once, and reads that had to wait for the host.
    pub fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }

    pub fn read(&mut self, id: u32, offset: u64, len: u32) {
        let end = offset + u64::from(len);
        if len == 0 || end > self.size {
            let result = if len == 0 { Ok(Vec::new()) } else { Err(()) };
            return self.ready.push((id, result));
        }
        let (first, last) = (offset / u64::from(CHUNK), (end - 1) / u64::from(CHUNK));
        // Reads that go on from the last one, or skip a little, widen the window.
        let gap = offset.checked_sub(self.expected);
        self.window = match gap {
            Some(gap) if gap < u64::from(CHUNK) => (self.window * 2).min(MAX_WINDOW),
            _ => 1,
        };
        self.expected = end;
        self.reads.push_back(Read { id, offset, len });
        if self.finish_reads(Some(id)) {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        let end_of_disc = self.size.div_ceil(u64::from(CHUNK));
        self.fetch(first, last + 1);
        self.fetch(last + 1, (last + 1 + self.window).min(end_of_disc));
        self.evict();
    }

    /// Ask for the chunks in a range that are neither here nor on their way,
    /// joining neighbours into one fetch.
    fn fetch(&mut self, from: u64, to: u64) {
        for n in from..to {
            if self.chunks.contains_key(&n) {
                continue;
            }
            let chunk = Chunk {
                data: None,
                used: self.clock,
            };
            self.chunks.insert(n, chunk);
            let offset = n * u64::from(CHUNK);
            let len = (self.size - offset).min(CHUNK.into()) as u32;
            match self.fetches.last_mut() {
                // Keep what the guest waits for apart from what is fetched ahead.
                Some(f) if f.offset + u64::from(f.len) == offset && n != from => f.len += len,
                _ => self.fetches.push(Fetch { offset, len }),
            }
        }
    }

    /// Work for the host since the last call, most urgent first.
    pub fn take_fetches(&mut self) -> Vec<Fetch> {
        std::mem::take(&mut self.fetches)
    }

    pub fn fetched(&mut self, fetch: Fetch, result: Result<Vec<u8>, ()>) {
        let first = fetch.offset / u64::from(CHUNK);
        let count = u64::from(fetch.len.div_ceil(CHUNK));
        match result {
            Ok(data) if data.len() == fetch.len as usize => {
                for (n, part) in (first..).zip(data.chunks(CHUNK as usize)) {
                    if let Some(c) = self.chunks.get_mut(&n) {
                        c.data = Some(part.to_vec());
                    }
                }
            }
            _ => {
                // Forget the chunks so that a retry asks the host again.
                for n in first..first + count {
                    self.chunks.remove(&n);
                }
                let (from, to) = (fetch.offset, fetch.offset + u64::from(fetch.len));
                let ready = &mut self.ready;
                self.reads.retain(|r| {
                    let failed = r.offset < to && r.offset + u64::from(r.len) > from;
                    if failed {
                        ready.push((r.id, Err(())));
                    }
                    !failed
                });
            }
        }
        self.finish_reads(None);
        self.evict();
    }

    /// Finished reads since the last call.
    pub fn take_ready(&mut self) -> Vec<(u32, Result<Vec<u8>, ()>)> {
        std::mem::take(&mut self.ready)
    }

    /// Complete the reads whose chunks are all here; says whether `id` was one.
    fn finish_reads(&mut self, id: Option<u32>) -> bool {
        let mut found = false;
        for _ in 0..self.reads.len() {
            let Some(r) = self.reads.pop_front() else {
                break;
            };
            match self.assemble(&r) {
                Some(data) => {
                    found |= id == Some(r.id);
                    self.ready.push((r.id, Ok(data)));
                }
                None => self.reads.push_back(r),
            }
        }
        found
    }

    fn assemble(&mut self, r: &Read) -> Option<Vec<u8>> {
        let size = u64::from(CHUNK);
        let end = r.offset + u64::from(r.len);
        let range = r.offset / size..=(end - 1) / size;
        if !range
            .clone()
            .all(|n| self.chunks.get(&n).is_some_and(|c| c.data.is_some()))
        {
            return None;
        }
        self.clock += 1;
        let mut out = Vec::with_capacity(r.len as usize);
        for n in range {
            let c = self.chunks.get_mut(&n)?;
            c.used = self.clock;
            let base = n * size;
            let from = r.offset.max(base) - base;
            let to = end.min(base + size) - base;
            out.extend_from_slice(&c.data.as_ref()?[from as usize..to as usize]);
        }
        Some(out)
    }

    /// Drop the least recently used chunks no waiting read needs.
    fn evict(&mut self) {
        while self.chunks.len() > CAPACITY {
            let size = u64::from(CHUNK);
            let needed = |n: u64| {
                self.reads
                    .iter()
                    .any(|r| r.offset / size <= n && n <= (r.offset + u64::from(r.len) - 1) / size)
            };
            let oldest = self
                .chunks
                .iter()
                .filter(|(n, c)| c.data.is_some() && !needed(**n))
                .min_by_key(|(_, c)| c.used)
                .map(|(n, _)| *n);
            let Some(n) = oldest else { break };
            self.chunks.remove(&n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u64 = 40 * CHUNK as u64 + 2048;

    fn byte(at: u64) -> u8 {
        (at / 512 % 251) as u8
    }

    fn host(f: Fetch) -> Result<Vec<u8>, ()> {
        Ok((f.offset..f.offset + u64::from(f.len)).map(byte).collect())
    }

    fn serve(c: &mut ReadAhead) -> usize {
        let fetches = c.take_fetches();
        for &f in &fetches {
            c.fetched(f, host(f));
        }
        fetches.len()
    }

    #[test]
    fn sequential_reads_hit_after_the_first() {
        let mut c = ReadAhead::new(SIZE);
        let len = 65536;
        for i in 0..40u32 {
            let at = u64::from(i * len);
            c.read(i, at, len);
            serve(&mut c);
            let ready = c.take_ready();
            assert_eq!(ready.len(), 1);
            let data = ready[0].1.as_ref().unwrap();
            assert_eq!(data.len(), len as usize);
            assert!((at..).zip(data).all(|(at, &b)| b == byte(at)));
        }
        assert_eq!(c.stats(), (39, 1));
    }

    #[test]
    fn a_read_waits_for_every_chunk_and_fetches_once() {
        let mut c = ReadAhead::new(SIZE);
        let at = u64::from(CHUNK) * 9 - 2048;
        c.read(1, at, 4096);
        let fetches = c.take_fetches();
        // What the guest needs first, then the chunk after it.
        assert_eq!(fetches[0].offset, u64::from(CHUNK) * 8);
        assert_eq!(fetches[0].len, 2 * CHUNK);
        assert_eq!(fetches.len(), 2);
        c.read(2, at, 4096);
        assert!(
            c.take_fetches()
                .iter()
                .all(|f| f.offset >= u64::from(CHUNK) * 11),
            "chunks under way are not fetched again"
        );
        assert!(c.take_ready().is_empty());
        c.fetched(fetches[0], host(fetches[0]));
        assert_eq!(c.take_ready().len(), 2);
    }

    #[test]
    fn the_end_of_the_disc_and_bad_ranges() {
        let mut c = ReadAhead::new(SIZE);
        c.read(1, SIZE - 2048, 2048);
        serve(&mut c);
        assert_eq!(c.take_ready()[0].1.as_ref().unwrap().len(), 2048);
        c.read(2, SIZE - 2048, 4096);
        assert_eq!(c.take_ready(), [(2, Err(()))]);
    }

    #[test]
    fn a_failed_fetch_fails_the_read_and_can_be_retried() {
        let mut c = ReadAhead::new(SIZE);
        c.read(1, 0, 2048);
        for f in c.take_fetches() {
            c.fetched(f, Err(()));
        }
        assert_eq!(c.take_ready(), [(1, Err(()))]);
        c.read(2, 0, 2048);
        assert!(serve(&mut c) > 0);
        assert!(c.take_ready()[0].1.is_ok());
    }

    #[test]
    fn memory_is_bounded() {
        let mut c = ReadAhead::new(u64::from(CHUNK) * 1000);
        for i in 0..900 {
            c.read(i, u64::from(i) * u64::from(CHUNK), 2048);
            serve(&mut c);
        }
        assert!(c.chunks.len() <= CAPACITY);
        assert_eq!(c.take_ready().len(), 900);
    }
}
