//! AC-M1-15, D-63.
#[test]
fn ac_m1_15_test_settings_vector() {
    for _ in 0..2 {
        assert_eq!(
            sporo_core::hash::test_settings_hash(10000, 500, 0.05, 20, 60, 1)
                .0
                .to_string(),
            include_str!("vectors/test-settings.txt").trim()
        );
    }
}
