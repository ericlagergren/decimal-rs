//! Shared median throughput measurement for batch benchmarks.
use std::time::Instant;

/// Include only the operation and observation of its output in each sample.
pub fn run(
    label: &str,
    n: usize,
    mut f: impl FnMut() -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    f()?;
    let mut samples = [0.0; 9];
    for sample in &mut samples {
        let mut count = 0usize;
        let start = Instant::now();
        loop {
            f()?;
            count += n;
            let elapsed = start.elapsed();
            if elapsed.as_millis() >= 10 {
                *sample = elapsed.as_secs_f64() * 1e9 / count as f64;
                break;
            }
        }
    }
    samples.sort_unstable_by(f64::total_cmp);
    println!("{label},{n},{:.3}", samples[4]);
    Ok(())
}
