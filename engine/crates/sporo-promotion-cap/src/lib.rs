//! The key to promotion rows and the vault (INV-2, L-9, D-79).
//!
//! Only `sporo-judge-runner` and the two store crates may depend on this crate, and only the runner
//! calls [`PromotionCap::grant`]. The layering tests check both.

/// Every function that reads promotion row bytes, a vault file or the listing of a set takes `&PromotionCap`.
///
/// The first example shows that the name exists. The search's crates refuse the same import.
///
/// ```
/// use sporo_promotion_cap::PromotionCap;
/// let cap = PromotionCap::grant();
/// ```
/// ```compile_fail,E0423
/// use sporo_promotion_cap::PromotionCap;
/// let cap = PromotionCap(());
/// ```
pub struct PromotionCap(());

impl PromotionCap {
    pub fn grant() -> Self {
        Self(())
    }
}
