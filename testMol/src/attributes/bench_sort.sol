//! Benchmark files (GRAMMAR 5.11): `#[bench]` functions run only under `sol bench`.

#[bench]
sortSmall(b &mut Bencher) {
    b.iter(Fn{=> sort([3, 1, 2])})
}
