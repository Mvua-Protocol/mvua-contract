#![no_std]
//! Shared building blocks for the Mvua Protocol contracts.
//!
//! This crate is a plain library (no contract of its own). It holds the
//! conventions that every contract must follow so they stay consistent:
//! the shared error code range, common value types, and the storage
//! time to live (TTL) helpers. See `docs/ARCHITECTURE.md` sections 5 and 6.

use soroban_sdk::{Env, IntoVal, Val};

/// Shared error codes, reserved in the 900 to 999 range for cross cutting
/// concerns (`docs/ARCHITECTURE.md` section 6). Each contract defines its own
/// `#[contracterror]` enum and includes these variants with these exact
/// numeric values so a code reads the same from any contract.
pub mod error_codes {
    /// Caller lacks the required authorization.
    pub const UNAUTHORIZED: u32 = 900;
    /// A timelocked change has been proposed but its delay has not elapsed.
    pub const TIMELOCK_PENDING: u32 = 901;
    /// The contract has not been initialized.
    pub const NOT_INITIALIZED: u32 = 902;
    /// A checked arithmetic operation overflowed.
    pub const OVERFLOW: u32 = 903;
}

/// Basis points, one hundredth of a percent. 10000 bps == 100 percent.
/// Used for premium curves, fee caps, and severity fractions.
///
/// WARNING: never use this alias as a field or variant type inside a
/// `#[contracttype]` or `#[contractevent]`. The spec generator records the
/// alias name as a user-defined type reference rather than resolving it to
/// `u32`, which produces a dangling `Bps` entry in the contract spec and makes
/// the Stellar CLI fail to parse that argument ("Missing Entry Bps"). Write
/// `u32` literally in every externally exposed struct, enum, or event; this
/// alias is only safe in internal function signatures. See DR-0032.
pub type Bps = u32;

/// Denominator for basis point math: `value * bps / BPS_DENOMINATOR`.
pub const BPS_DENOMINATOR: i128 = 10_000;

/// Approximate number of ledgers in a day at a five second close time.
pub const DAY_IN_LEDGERS: u32 = 17_280;

// Renewal policy (DR-0046). Extending a TTL pays rent, and the network's rent
// price can jump by orders of magnitude when its state passes a target size. A
// threshold just below the bump makes a contract in daily use pay rent every
// day, whatever it costs. A wide gap means most calls pay none, and leaves
// weeks to renew separately while rent is cheap (`scripts/testnet/renew-ttl.sh`).
// Both bumps stay under the network's maximum entry TTL (180 days).

/// How far to extend the instance and contract code when renewed (about 120 days).
pub const INSTANCE_BUMP_AMOUNT: u32 = 120 * DAY_IN_LEDGERS;
/// Renew the instance and code once their remaining life drops below this (about 30 days).
pub const INSTANCE_LIFETIME_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;

/// How far to extend a persistent entry when renewed (about 120 days).
pub const PERSISTENT_BUMP_AMOUNT: u32 = 120 * DAY_IN_LEDGERS;
/// Renew a persistent entry once its remaining life drops below this (about 60 days).
pub const PERSISTENT_LIFETIME_THRESHOLD: u32 = 60 * DAY_IN_LEDGERS;

/// Extend the TTL of the contract instance and its code, if below the
/// threshold. The code is by far the larger rent cost, so do not call this on
/// a path that must succeed whatever rent costs (see `oracle-adapter.submit`,
/// DR-0046).
pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
}

/// Extend the TTL of a single persistent entry. Call this after reading or
/// writing a persistent key that must outlive the default archival window.
pub fn extend_persistent_ttl<K>(env: &Env, key: &K)
where
    K: IntoVal<Env, Val>,
{
    env.storage().persistent().extend_ttl(
        key,
        PERSISTENT_LIFETIME_THRESHOLD,
        PERSISTENT_BUMP_AMOUNT,
    );
}

/// Multiply an amount by a basis point fraction with checked arithmetic.
/// Returns `None` on overflow so the caller can map it to its own
/// `Overflow` error (903) rather than panicking (NFR-SEC-1).
pub fn apply_bps(amount: i128, bps: Bps) -> Option<i128> {
    amount
        .checked_mul(i128::from(bps))
        .and_then(|scaled| scaled.checked_div(BPS_DENOMINATOR))
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn bps_denominator_is_one_hundred_percent() {
        assert_eq!(apply_bps(1_000, 10_000), Some(1_000));
    }

    #[test]
    fn bps_half_of_amount() {
        assert_eq!(apply_bps(1_000, 5_000), Some(500));
    }

    #[test]
    fn bps_overflow_is_none() {
        assert_eq!(apply_bps(i128::MAX, 10_000), None);
    }

    #[test]
    fn renewals_leave_weeks_between_them() {
        // DR-0046: a contract in daily use must not pay rent every day.
        let month = 30 * DAY_IN_LEDGERS;
        assert!(INSTANCE_BUMP_AMOUNT - INSTANCE_LIFETIME_THRESHOLD >= month);
        assert!(PERSISTENT_BUMP_AMOUNT - PERSISTENT_LIFETIME_THRESHOLD >= month);
        assert!(INSTANCE_LIFETIME_THRESHOLD >= month);
        assert!(PERSISTENT_LIFETIME_THRESHOLD >= month);
    }

    #[test]
    fn shared_error_codes_are_stable() {
        assert_eq!(error_codes::UNAUTHORIZED, 900);
        assert_eq!(error_codes::OVERFLOW, 903);
    }
}
