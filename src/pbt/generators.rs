//! Generators adapted to a Hegel-like fluent surface.

use crate::pbt::testcase::TestCase;

/// Something that can be drawn from a [`TestCase`].
pub trait Generator {
    /// Produced value type.
    type Output;
    /// Generate using the test case's choice tape / RNG.
    fn generate(&self, tc: &mut TestCase) -> Self::Output;
}

/// Unsigned integer generator with optional bounds.
#[derive(Debug, Clone, Copy)]
pub struct Integers {
    min: u64,
    max: u64,
}

impl Integers {
    /// Full `u64` range (practical default: 0..1024 for smaller examples).
    pub fn new() -> Self {
        Self {
            min: 0,
            max: 1024,
        }
    }

    /// Inclusive lower bound.
    pub fn min_value(mut self, min: u64) -> Self {
        self.min = min;
        if self.max < min {
            self.max = min;
        }
        self
    }

    /// Inclusive upper bound.
    pub fn max_value(mut self, max: u64) -> Self {
        self.max = max;
        if self.min > max {
            self.min = max;
        }
        self
    }
}

impl Default for Integers {
    fn default() -> Self {
        Self::new()
    }
}

impl Generator for Integers {
    type Output = u64;

    fn generate(&self, tc: &mut TestCase) -> u64 {
        tc.choice_inclusive(self.min, self.max)
    }
}

/// Boolean generator.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bools;

impl Generator for Bools {
    type Output = bool;

    fn generate(&self, tc: &mut TestCase) -> bool {
        tc.choice(2) == 1
    }
}

/// Vector generator wrapping an element generator.
#[derive(Debug, Clone, Copy)]
pub struct Vecs<G> {
    inner: G,
    min_len: usize,
    max_len: usize,
}

impl<G> Vecs<G> {
    /// Create with default length range `0..=16`.
    pub fn new(inner: G) -> Self {
        Self {
            inner,
            min_len: 0,
            max_len: 16,
        }
    }

    /// Minimum length (inclusive).
    pub fn min_size(mut self, min_len: usize) -> Self {
        self.min_len = min_len;
        if self.max_len < min_len {
            self.max_len = min_len;
        }
        self
    }

    /// Maximum length (inclusive).
    pub fn max_size(mut self, max_len: usize) -> Self {
        self.max_len = max_len;
        if self.min_len > max_len {
            self.min_len = max_len;
        }
        self
    }
}

impl<G: Generator> Generator for Vecs<G> {
    type Output = Vec<G::Output>;

    fn generate(&self, tc: &mut TestCase) -> Vec<G::Output> {
        let len = tc.choice_inclusive(self.min_len as u64, self.max_len as u64) as usize;
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push(self.inner.generate(tc));
        }
        out
    }
}

/// Pair generator.
#[derive(Debug, Clone, Copy)]
pub struct Tuples<A, B> {
    a: A,
    b: B,
}

impl<A, B> Tuples<A, B> {
    /// Construct from two generators.
    pub fn new(a: A, b: B) -> Self {
        Self { a, b }
    }
}

impl<A: Generator, B: Generator> Generator for Tuples<A, B> {
    type Output = (A::Output, B::Output);

    fn generate(&self, tc: &mut TestCase) -> Self::Output {
        (self.a.generate(tc), self.b.generate(tc))
    }
}

/// Short printable ASCII text.
#[derive(Debug, Clone, Copy)]
pub struct Text {
    min_len: usize,
    max_len: usize,
}

impl Text {
    /// Default lengths `0..=12`.
    pub fn new() -> Self {
        Self {
            min_len: 0,
            max_len: 12,
        }
    }

    /// Inclusive maximum length.
    pub fn max_size(mut self, max_len: usize) -> Self {
        self.max_len = max_len;
        if self.min_len > max_len {
            self.min_len = max_len;
        }
        self
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Generator for Text {
    type Output = String;

    fn generate(&self, tc: &mut TestCase) -> String {
        let len = tc.choice_inclusive(self.min_len as u64, self.max_len as u64) as usize;
        let mut s = String::with_capacity(len);
        for _ in 0..len {
            // Printable ASCII excluding space-heavy control: 'a'..='z' bias + digits.
            let alphabet = b"abcdefghijklmnopqrstuvwxyz0123456789";
            let idx = tc.choice(alphabet.len() as u64) as usize;
            s.push(alphabet[idx] as char);
        }
        s
    }
}

/// `integers()` with Hegel-like naming.
pub fn integers() -> Integers {
    Integers::new()
}

/// `bools()`.
pub fn bools() -> Bools {
    Bools
}

/// `vecs(inner)`.
pub fn vecs<G: Generator>(inner: G) -> Vecs<G> {
    Vecs::new(inner)
}

/// `tuples(a, b)`.
pub fn tuples<A: Generator, B: Generator>(a: A, b: B) -> Tuples<A, B> {
    Tuples::new(a, b)
}

/// `text()`.
pub fn text() -> Text {
    Text::new()
}
