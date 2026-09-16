//! Hegel-style LRU capacity property using openchaos PBT.

use openchaos::generators;
use openchaos::{check_with, CheckConfig, Seed};
use std::collections::HashMap;
use std::collections::VecDeque;

struct LruCache {
    capacity: usize,
    map: HashMap<String, i64>,
    order: VecDeque<String>,
}

impl LruCache {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn put(&mut self, key: String, value: i64) {
        if self.capacity == 0 {
            return;
        }
        if self.map.contains_key(&key) {
            self.order.retain(|k| k != &key);
        } else if self.map.len() >= self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value);
    }

    fn size(&self) -> usize {
        self.map.len()
    }
}

fn main() {
    let result = check_with(
        CheckConfig {
            examples: 200,
            seed: Seed::new(7),
            max_rejects: 20,
        },
        |tc| {
            let capacity = tc.draw(generators::integers().min_value(0).max_value(32)) as usize;
            let mut cache = LruCache::new(capacity);
            let entries = tc.draw(generators::vecs(generators::tuples(
                generators::text().max_size(8),
                generators::integers().max_value(10_000),
            )));
            for (key, value) in entries {
                cache.put(key, value as i64);
            }
            assert!(
                cache.size() <= capacity,
                "cache size {} exceeds capacity {}",
                cache.size(),
                capacity
            );
        },
    );

    match result {
        Ok(ok) => println!("lru capacity property passed ({} examples)", ok.passed),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}
