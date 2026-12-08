#![forbid(unsafe_code)]
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("inspect") if args.len() > 2 => match jfs::inspect(&args[2]) {
            Ok(Some(sb)) => println!(
                "JFS superblock @{}: ver={} blocks={} bsize={} state={:#x} agg={:.1} GiB",
                sb.offset,
                sb.version,
                sb.size_blocks,
                sb.block_size,
                sb.state,
                sb.aggregate_bytes() as f64 / (1u64 << 30) as f64
            ),
            Ok(None) => println!("no JFS superblock found"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        },
        Some("mounts") => {
            for (mp, src) in jfs::mounted_jfs() {
                println!("{mp} <- {src}");
            }
        }
        Some("tools") => {
            for (t, ok) in jfs::tools() {
                println!("{t}: {}", if ok { "found" } else { "missing" });
            }
        }
        _ => println!("usage: {} [inspect <img>|mounts|tools]", args[0]),
    }
}
