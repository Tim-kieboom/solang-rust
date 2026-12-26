// Summaries of parsed lines: counts, latency percentiles, a latency histogram and the busiest paths.
//
// Sorting every latency of an upload is the expensive step, so it happens here, in place, on a sol
// array. Counting paths uses the views as map keys: no path is copied until it makes the top list.

pub(crate) const TOP_PATHS := 5

// Bucket `i` counts latencies below `BOUNDS[i]` milliseconds; the last bucket takes the rest.
pub(crate) const BOUNDS [7]u32 := [10, 25, 50, 100, 250, 1000, u32.MAX]

// A plain value: gol copies it, compares it and sends it to dashboards without ever sharing it.
pub(crate) struct Summary(
    pub requests u64,
    pub errors u64,                                // status 500 and up
    pub bytes u64,
    pub p50Ms u32,
    pub p99Ms u32,
    pub topPaths [dyn]PathCount,                   // owned: a summary outlives the uploaded text
)

pub(crate) struct PathCount(pub path str, pub hits u64)

// What an upload worker hands back: the summary and the histogram of this upload.
pub(crate) struct Analysis(pub summary Summary, pub buckets [dyn]u64)

// Parse, summarise and bucket one upload. Called from a `spawn.parallel` in gol: everything here is sol.
pub(crate) analyse(text &str) Res<Analysis, LineFault> {
    
    lines := parseLines(text)?
    mut buckets [dyn]u64 := [for _ in BOUNDS => 0]
    
    // `&[dyn]Line&` and `&mut [dyn]u64` reborrow to slices (O139)
    histogram(&lines, &mut buckets)                
    Ok(Analysis(summary: summarize(&lines), buckets:))
}

pub(crate) summarize(lines [&]Line&) Summary {
    mut latencies [dyn]u32 := [for line in lines => line.latencyMs]
    latencies.sortUnstable()
    
    // keys are views into the text
    mut hits Map<&str, u64> := Map.()             
    mut errors := 0u64
    mut bytes := 0u64
    for line in lines {
        if line.status >= 500 { errors += 1 }
        bytes += line.bytes
        seen := hits.get(&line.path)->Some{*it}.None{0}
        hits.insert(line.path, seen + 1)
    }

    Summary(
        bytes:,
        errors:,
        requests: u64.(lines.len()),
        p50Ms: percentile(&latencies, 50),
        p99Ms: percentile(&latencies, 99),
        topPaths: topPaths(&hits, TOP_PATHS),
    )
}

// Adds every line's latency to its bucket. `buckets` may be a gol array: `&mut` makes it unique first (GOL.md 7).
pub(crate) histogram(lines [&]Line&, buckets [&mut]u64) {
    
    for line in lines {
        i := BOUNDS.iter()
            .position(Fn{bound => line.latencyMs < *bound})
            .None{ BOUNDS.len() - 1 }
        
        buckets[i] += 1
    }
}

// Nearest rank: the smallest value that at least `percent` of the sorted values are at or below.
percentile(sorted [&]u32, percent uint) u32 {
    if sorted.isEmpty() { 
        return 0 
    }
    
    rank := (sorted.len() * percent + 99) / 100
    sorted[rank.max(1) - 1]
}

topPaths(hits &Map<&str, u64>, n uint) [dyn]PathCount {
    mut all := [dyn]_.[for (path, count) in hits.iter() => (path: *path, hits: *count)]
    
    all.sortBy(Fn{a, b => b.hits.cmp(&a.hits).then(a.path.cmp(&b.path))})     // most hits first, ties by path
    [for e in all.iter().take(n) => PathCount(path: e.path.copy, hits: e.hits)]   // `.copy`: owned, outlives the text
}
