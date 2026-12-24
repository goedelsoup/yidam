//! THROWAWAY — phase 0 of RFC-0098 (#2638). Not for merging.
//! `phase0_rows <root> [k]`, questions one per line on stdin, JSON on stdout.
use std::io::Read;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("usage: phase0_rows <root> [k]"));
    let k: usize = args.next().map_or(Ok(5), |k| k.parse())?;
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    let questions: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    println!("{}", yidam::phase0_rows(&root, &questions, k)?);
    Ok(())
}
