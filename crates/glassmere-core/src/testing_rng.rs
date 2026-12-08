//! The random numbers of the unit tests that edit at random: a fixed seed, so that a
//! failure comes again.

/// The next number of a xorshift sequence. The state must not be zero.
pub(crate) fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
