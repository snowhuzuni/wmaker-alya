//! Name of a monitor from its EDID, the 128 bytes every monitor sends about itself.

/// Maker, model and serial number
pub fn names(e: &[u8]) -> Option<(String, String, String)> {
    let e = e.get(..128).filter(|e| e[..8] == [0, 255, 255, 255, 255, 255, 255, 0])?;
    let id = u16::from_be_bytes([e[8], e[9]]);
    let pnp: String = [10, 5, 0].iter().map(|s| (b'@' + (id >> s & 31) as u8) as char).collect();
    // Four descriptions of 18 bytes; text ends with a line feed.
    let text = |tag: u8| {
        e[54..126]
            .chunks_exact(18)
            .find(|d| d[..3] == [0, 0, 0] && d[3] == tag)
            .map(|d| d[5..].iter().take_while(|c| **c != b'\n').filter(|c| (32..127).contains(*c)).map(|c| *c as char).collect::<String>().trim().to_string())
            .filter(|t| !t.is_empty())
    };
    let model = text(0xfc).unwrap_or_else(|| format!("0x{:04X}", u16::from_le_bytes([e[10], e[11]])));
    let serial = text(0xff).unwrap_or_else(|| format!("0x{:08X}", u32::from_le_bytes([e[12], e[13], e[14], e[15]])));
    Some((maker(&pnp).unwrap_or(pnp), model, serial))
}

fn maker(pnp: &str) -> Option<String> {
    let s = ["/usr/share/hwdata/pnp.ids", "/usr/share/misc/pnp.ids"].iter().find_map(|f| std::fs::read(f).ok())?;
    String::from_utf8_lossy(&s).lines().find_map(|l| l.strip_prefix(pnp)?.strip_prefix('\t').map(|n| n.trim().to_string()))
}

#[test]
fn edid() {
    let mut e = vec![0u8; 128];
    e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
    // "AZ@" is nobody: not a letter
    e[8..16].copy_from_slice(&[0x07, 0x40, 0x34, 0x12, 1, 0, 0, 0]);
    e[72..90].copy_from_slice(b"\0\0\0\xfc\0ProLite 27\n  ");
    assert_eq!(names(&e), Some(("AZ@".into(), "ProLite 27".into(), "0x00000001".into())));
    assert_eq!(names(&e[..100]), None);
    // The real monitors of this computer, if there are any
    for d in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        if let Some(n) = std::fs::read(d.path().join("edid")).ok().filter(|e| !e.is_empty()) {
            let n = names(&n).expect("readable");
            println!("{} / {}", n.0, n.1);
            assert!(!n.0.is_empty() && !n.1.is_empty());
        }
    }
}
