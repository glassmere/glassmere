//! The float functions `core` lacks, so that scene math reads the same with and without `std`.

#[allow(
    dead_code,
    reason = "unused on compilers whose `core` has these float methods; the MSRV needs it"
)]
pub(crate) trait FloatExt {
    fn floor(self) -> Self;
    fn ceil(self) -> Self;
    fn powf(self, exponent: Self) -> Self;
    fn sin_cos(self) -> (Self, Self)
    where
        Self: Sized;
}

impl FloatExt for f32 {
    fn floor(self) -> Self {
        libm::floorf(self)
    }

    fn ceil(self) -> Self {
        libm::ceilf(self)
    }

    fn powf(self, exponent: Self) -> Self {
        libm::powf(self, exponent)
    }

    fn sin_cos(self) -> (Self, Self) {
        libm::sincosf(self)
    }
}
