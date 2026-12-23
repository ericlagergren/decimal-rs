//! Input handling for the two batch reports.
use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Print only after the whole batch has validated and the report is complete.
pub fn run(sample: &str, report: fn(&str) -> Result<String>) -> Result<()> {
    let mut args = env::args_os().skip(1);
    let path = args.next();
    if args.next().is_some() {
        return Err("expected a single file path or - for stdin".into());
    }
    let output = match path {
        None => report(sample)?,
        Some(p) if p == "-" => report(&io::read_to_string(io::stdin().lock())?)?,
        Some(p) => report(&fs::read_to_string(p)?)?,
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}

/// Keep source line numbers for error messages, including comments and blank lines.
pub fn rows(input: &str) -> impl Iterator<Item = (usize, &str)> {
    input.lines().enumerate().filter_map(|(i, line)| {
        let line = line.trim();
        (!line.is_empty() && !line.starts_with('#')).then_some((i + 1, line))
    })
}
