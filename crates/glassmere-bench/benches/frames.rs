//! Every scenario of the library, timed.
//!
//! ```sh
//! cargo bench -p glassmere-bench                      # all of them
//! cargo bench -p glassmere-bench -- form/             # the ones that match
//! cargo bench -p glassmere-bench -- --save-baseline before
//! cargo bench -p glassmere-bench -- --baseline before # compare with it
//! ```
use criterion::{Criterion, criterion_group, criterion_main};

fn frames(criterion: &mut Criterion) {
    for scenario in glassmere_bench::scenarios() {
        // Built once, when criterion first runs it (it calls the closure for
        // every warm-up round and sample), so that a filter builds only what
        // it matches and the steps are timed on a warm tree.
        let mut built = None;
        criterion.bench_function(scenario.name, |bencher| {
            let step = built.get_or_insert_with(scenario.build);
            bencher.iter(|| step.step());
        });
    }
}

criterion_group!(benches, frames);
criterion_main!(benches);
