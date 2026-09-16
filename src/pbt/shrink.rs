//! Simple deterministic shrinking over the choice tape.

/// Attempt to shrink a failing choice tape.
///
/// Strategy: zero choices, then binary-reduce each choice toward zero, then
/// delete trailing choices — re-validating with `still_fails` after each edit.
pub fn shrink_tape<F>(seed_choices: &[u64], mut still_fails: F) -> Vec<u64>
where
    F: FnMut(&[u64]) -> bool,
{
    let mut best = seed_choices.to_vec();

    // Zero each choice individually when possible.
    for i in 0..best.len() {
        if best[i] == 0 {
            continue;
        }
        let mut candidate = best.clone();
        candidate[i] = 0;
        if still_fails(&candidate) {
            best = candidate;
        }
    }

    // Binary descent on each choice.
    for i in 0..best.len() {
        let mut hi = best[i];
        while hi > 0 {
            let mid = hi / 2;
            let mut candidate = best.clone();
            candidate[i] = mid;
            if still_fails(&candidate) {
                best = candidate;
                hi = mid;
            } else {
                // Try mid+1 .. hi-1 style step: reduce hi toward known good.
                if mid == 0 {
                    break;
                }
                // If mid doesn't fail, search upper half less aggressively.
                let mut candidate = best.clone();
                let next = mid + (hi - mid) / 2;
                if next >= hi {
                    break;
                }
                candidate[i] = next;
                if still_fails(&candidate) {
                    best = candidate;
                    hi = next;
                } else {
                    break;
                }
            }
        }
    }

    // Drop trailing choices while the failure remains.
    while !best.is_empty() {
        let mut candidate = best.clone();
        candidate.pop();
        if still_fails(&candidate) {
            best = candidate;
        } else {
            break;
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_toward_smaller_tape() {
        let original = vec![100u64, 50, 25];
        let shrunk = shrink_tape(&original, |tape| tape.first().copied().unwrap_or(0) >= 10);
        assert!(shrunk[0] < 100);
        assert!(shrunk[0] >= 10);
    }
}
