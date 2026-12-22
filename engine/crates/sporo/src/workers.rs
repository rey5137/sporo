//! The default of `--workers`, from the committed measurements (AC-M1-23, D-40, D-85).
use std::num::NonZeroUsize;

const MEASUREMENTS: &str = include_str!("../../../measurements.toml");

/// A chosen trade-off (D-85): the first count at which a child's share of the worker time is below the serial driver
/// time (D-75). More workers still help, by less each time, at the cost of cores and memory.
fn derive(measurements: &str, parallelism: NonZeroUsize) -> Option<NonZeroUsize> {
    let table: toml::Table = toml::from_str(measurements).ok()?;
    let time = |name: &str| table.get("measured")?.get(name)?.as_integer();
    let (worker, driver) = (time("child_worker_us")?, time("child_driver_us")?);
    let count = usize::try_from(worker.checked_div(driver)?.checked_add(1)?).ok()?;
    NonZeroUsize::new(count.min(parallelism.get()))
}

/// Worker count never changes a result, only the time it takes.
pub fn default_count() -> NonZeroUsize {
    let parallelism = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    derive(MEASUREMENTS, parallelism).expect("committed measurements")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 10] = [
        "sandbox_compile_us",
        "sandbox_start_us",
        "simulator_start_us",
        "batch_round_trip_us",
        "first_check_20_cases_us",
        "train_cases_us",
        "child_worker_us",
        "child_driver_us",
        "train_cases",
        "cases_per_second",
    ];

    #[test]
    fn ac_m1_23_measurements_are_complete_and_name_no_machine() {
        let table: toml::Table = toml::from_str(MEASUREMENTS).unwrap();
        let top: Vec<_> = table.keys().map(String::as_str).collect();
        assert_eq!(top, ["arch", "cores", "measured", "os"]);
        assert!(table["cores"].as_integer().unwrap() > 0);
        let measured = table["measured"].as_table().unwrap();
        let mut expected = KEYS.to_vec();
        expected.sort_unstable();
        assert_eq!(
            measured.keys().map(String::as_str).collect::<Vec<_>>(),
            expected
        );
        for (name, value) in measured {
            assert!(value.as_integer().unwrap() > 0, "{name}");
        }
        assert_eq!(measured["train_cases"].as_integer(), Some(3480));
        for leak in ["/Users/", "/home/", ":\\", ".local", ".internal", "@"] {
            assert!(!MEASUREMENTS.contains(leak), "{leak}");
        }
    }

    /// R-SCL-04. One child is one job: its start costs are small against its work.
    #[test]
    fn ac_m1_23_one_child_is_one_job() {
        let table: toml::Table = toml::from_str(MEASUREMENTS).unwrap();
        let time = |name: &str| table["measured"][name].as_integer().unwrap();
        let start = time("sandbox_start_us") + time("simulator_start_us");
        assert!(start * 4 < time("child_worker_us"), "{start}");
    }

    #[test]
    fn ac_m1_23_default_workers_follow_the_measurements() {
        let n = |n| NonZeroUsize::new(n).unwrap();
        let text = |worker, driver| {
            format!("[measured]\nchild_worker_us = {worker}\nchild_driver_us = {driver}")
        };
        assert_eq!(derive(&text(900, 100), n(64)), Some(n(10)));
        assert_eq!(derive(&text(999, 100), n(64)), Some(n(10)));
        assert_eq!(derive(&text(900, 100), n(4)), Some(n(4)));
        assert_eq!(derive(&text(10, 100), n(8)), Some(n(1)));
        assert_eq!(derive(&text(900, 0), n(8)), None);
        assert_eq!(derive("", n(8)), None);
        // The committed file gives the ceiling the binary uses.
        let ceiling = derive(MEASUREMENTS, n(usize::MAX)).unwrap();
        let table: toml::Table = toml::from_str(MEASUREMENTS).unwrap();
        let time = |name: &str| table["measured"][name].as_integer().unwrap();
        let count = 1 + time("child_worker_us") / time("child_driver_us");
        assert_eq!(ceiling.get(), usize::try_from(count).unwrap());
        assert_eq!(
            default_count(),
            derive(MEASUREMENTS, std::thread::available_parallelism().unwrap()).unwrap()
        );
    }
}
