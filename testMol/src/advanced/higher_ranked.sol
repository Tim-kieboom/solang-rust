//! Higher-ranked bounds and iterators (GRAMMAR 5.27, 5.41).

mapRef<T, U, F: Fn(&'a T) &'a U>(items &[]T, function F) [dyn]&U => [for i in items => function(i)]
firstWhere<'a, T>(items &'a []T, predicate impl Fn(&T) bool) ?&'a T => todo()

iterators() {
    one := fromFn(Fn{=> next()})
    doubling := successors(.Some(1), Fn{ .Some(it * 2) })
    repeated := repeat(x)
    zipped := zip(a, b)
    chained := chain(a, b)
    unfolded := unfold(state, Fn{s => step(s)})
}
