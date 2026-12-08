#![forbid(unsafe_code)]
//! SigmaOS-jfs — JFS filesystem inspection.
//!
//! Parses the JFS aggregate superblock (magic 0x482B at byte
//! offset 32768), reports geometry/state, and detects JFS
//! tooling and mounts.

/// JFS superblock magic.
pub const JFS_MAGIC: u32 = 0x482b;

/// Candidate superblock offsets (primary + known alternates).
pub const SB_OFFSETS: &[u64] = &[32768, 32768 + 64, 4096, 8192];

/// Parsed JFS superblock fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Superblock {
    pub version: u32,
    pub size_blocks: u64,
    pub block_size: u32,
    pub log2_block_size: u32,
    pub physical_block_size: u32,
    pub log2_phys_block_size: u32,
    pub aim2: i32,
    pub flag: u32,
    pub state: u32,
    pub comlog: u8,
    pub vfslog: u8,
    pub offset: u64,
}

impl Superblock {
    pub fn aggregate_bytes(&self) -> u64 {
        self.size_blocks * self.block_size as u64
    }
    pub fn is_clean(&self) -> bool {
        self.state & 0x0001 != 0
    } // s_state CLEAN bit per JFS docs varies; report raw too
    pub fn needs_repair(&self) -> bool {
        self.state != 0 && !self.is_clean()
    }
}

fn ru32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn ru64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Parse superblock at a given offset.
pub fn parse_at(img: &[u8], off: u64) -> Option<Superblock> {
    let o = off as usize;
    if o + 64 > img.len() {
        return None;
    }
    if ru32(img, o) != JFS_MAGIC {
        return None;
    }
    Some(Superblock {
        version: ru32(img, o + 4),
        size_blocks: ru64(img, o + 8),
        block_size: ru32(img, o + 16),
        log2_block_size: ru32(img, o + 20),
        physical_block_size: ru32(img, o + 28),
        log2_phys_block_size: ru32(img, o + 32),
        aim2: ru32(img, o + 36) as i32,
        flag: ru32(img, o + 40),
        state: ru32(img, o + 44),
        comlog: img[o + 48],
        vfslog: img[o + 49],
        offset: off,
    })
}

/// Scan candidate offsets for a valid superblock.
pub fn parse_image(img: &[u8]) -> Option<Superblock> {
    SB_OFFSETS.iter().find_map(|&o| parse_at(img, o))
}

/// Read a file and parse as JFS image (or device).
pub fn inspect(path: &str) -> Result<Option<Superblock>, String> {
    use std::io::Read;
    // Read enough to cover max offset + superblock (~40KB)
    let mut f = std::fs::File::open(path).map_err(|e| format!("open {path}: {e}"))?;
    let mut buf = vec![0u8; 40000];
    let n = f.read(&mut buf).map_err(|e| format!("read {path}: {e}"))?;
    buf.truncate(n);
    Ok(parse_image(&buf))
}

/// JFS mount entries from /proc/mounts.
pub fn mounted_jfs() -> Vec<(String, String)> {
    std::fs::read_to_string("/proc/mounts")
        .map(|t| {
            t.lines()
                .filter_map(|l| {
                    let p: Vec<&str> = l.split_whitespace().collect();
                    if p.len() >= 3 && p[2].starts_with("jfs") {
                        Some((p[1].to_string(), p[0].to_string()))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Available JFS tools.
pub fn tools() -> Vec<(&'static str, bool)> {
    [
        "mkfs.jfs",
        "fsck.jfs",
        "jfs_debugfs",
        "jfs_fscklog",
        "jfs_mkfs",
    ]
    .iter()
    .map(|t| (*t, which(t)))
    .collect()
}

fn which(name: &str) -> bool {
    let paths = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
    paths
        .split(':')
        .any(|d| std::path::Path::new(d).join(name).exists())
}

/// LVM/device mapper JFS? Check if a mounted fs is JFS.
pub fn is_jfs_mount(source: &str) -> bool {
    mounted_jfs().iter().any(|(_, s)| s == source)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sb() -> Vec<u8> {
        let mut img = vec![0u8; 40000];
        let o = 32768usize;
        img[o..o + 4].copy_from_slice(&JFS_MAGIC.to_le_bytes());
        img[o + 4..o + 8].copy_from_slice(&1u32.to_le_bytes()); // version
        img[o + 8..o + 16].copy_from_slice(&1024u64.to_le_bytes()); // size blocks
        img[o + 16..o + 20].copy_from_slice(&4096u32.to_le_bytes()); // block size
        img[o + 20..o + 24].copy_from_slice(&12u32.to_le_bytes()); // l2bsize
        img[o + 28..o + 32].copy_from_slice(&512u32.to_le_bytes()); // phys block
        img[o + 32..o + 36].copy_from_slice(&9u32.to_le_bytes());
        img[o + 44..o + 48].copy_from_slice(&1u32.to_le_bytes()); // state clean
        img
    }

    #[test]
    fn parse_fixture() {
        let img = make_sb();
        let sb = parse_image(&img).unwrap();
        assert_eq!(sb.block_size, 4096);
        assert_eq!(sb.aggregate_bytes(), 1024 * 4096);
        assert!(sb.is_clean());
    }

    #[test]
    fn wrong_magic_none() {
        let img = vec![0u8; 40000];
        assert!(parse_image(&img).is_none());
    }

    #[test]
    fn parse_at_offset() {
        let img = make_sb();
        assert!(parse_at(&img, 32768).is_some());
        assert!(parse_at(&img, 999999).is_none());
    }
}
