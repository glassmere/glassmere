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
        // Built when criterion runs it, so that a filter builds only what it matches.
        criterion.bench_function(scenario.name, |bencher| {
            let mut built = (scenario.build)();
            bencher.iter(|| built.step());
        });
    }
}

criterion_group!(benches, frames);
criterion_main!(benches);
