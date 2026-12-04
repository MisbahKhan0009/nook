//! Token burn graph data: tokens per time bucket.

/// Sum `points` (unix s, tokens) into `n` buckets of `bucket_secs` ending at `end`.
/// Index 0 is the oldest bucket; the newest ends at `end` (exclusive). Points
/// outside the span are ignored.
pub fn buckets(points: &[(i64, u64)], end: i64, bucket_secs: i64, n: usize) -> Vec<u64> {
    let mut out = vec![0u64; n];
    if n == 0 || bucket_secs <= 0 {
        return out;
    }
    let start = end - bucket_secs * n as i64;
    for &(ts, tokens) in points {
        if ts < start || ts >= end {
            continue;
        }
        let i = ((ts - start) / bucket_secs) as usize;
        out[i.min(n - 1)] += tokens;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_into_buckets_oldest_first() {
        // 4 buckets of 100 s ending at 1000: [600,700) [700,800) [800,900) [900,1000)
        let pts = [(599, 5), (600, 1), (699, 2), (700, 4), (950, 8), (1000, 9)];
        assert_eq!(buckets(&pts, 1000, 100, 4), vec![3, 4, 0, 8]);
    }

    #[test]
    fn degenerate_inputs() {
        assert_eq!(buckets(&[(1, 1)], 10, 5, 0), Vec::<u64>::new());
        assert_eq!(buckets(&[(1, 1)], 10, 0, 3), vec![0, 0, 0]);
        assert_eq!(buckets(&[], 10, 5, 2), vec![0, 0]);
    }
}
