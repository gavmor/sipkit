//! Integer-only core of the sipkit kernel.
//!
//! No dependencies and no floating-point type anywhere in this crate
//! (signatures, bodies, casts, comparisons, or docs). It holds the parts
//! of the kernel that are pure integer arithmetic or byte plumbing:
//!
//! * [`hdr`]: the HDR 2.0 counter-based PRNG up to the raw 32-bit
//!   output, plus seed and window validation.
//! * [`seeds`]: seed-set predicates for HDR streams.
//! * [`bytes`]: canonical coherence-id byte builders and hex codecs.
//!
//! Real-number conversion, hashing, randomness and JSON live in `sipkit`,
//! which depends on this crate and re-exports its public API.

pub mod bytes;
pub mod hdr;
pub mod seeds;
