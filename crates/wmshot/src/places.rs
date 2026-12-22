//! The places beside the folders: the user's own ones first, then the drives.
use std::path::{Path, PathBuf};
use wings::widgets::Glyph;
use wmcommon::desktop::{default_shots, home, shots, user_dir};
use wmcommon::tr;

pub const FOLDER: Glyph = &["", " ####", "#....#######", "#..........#", "#..........#", "#..........#", "#..........#", "#..........#", "############"];
const HOME: Glyph = &["     ##", "    #..#", "   #....#", "  #......#", " #........#", "###......###", "  #..##..#", "  #..##..#", "  #..##..#", "  ########"];
const DESKTOP: Glyph = &["############", "#..........#", "#..........#", "#..........#", "#..........#", "#----------#", "############", "    ####", "  ########"];
const PAPER: Glyph = &["  ######", "  #....##", "  #....###", "  #......#", "  #.----.#", "  #......#", "  #.----.#", "  #......#", "  ########"];
const DOWN: Glyph = &["    ####", "    #..#", "    #..#", " ####..####", "  #......#", "   #....#", "    #..#", "     ##", "############"];
const NOTE: Glyph = &["    #######", "    #######", "    #     #", "    #     #", "    #     #", "  ###   ###", " ####  ####", " ####  ####", "  ##    ##"];
const PICTURE: Glyph = &["############", "#..........#", "#.##.......#", "#.##....#..#", "#......###.#", "#.##.#######", "############"];
const FILM: Glyph = &["############", "#.#......#.#", "###......###", "#.#......#.#", "###......###", "#.#......#.#", "############"];
const CAMERA: Glyph = &["   #####", "###########", "#....##...#", "#...#--#..#", "#...#--#..#", "#....##...#", "###########"];
const DRIVE: Glyph = &["", " ##########", "#..........#", "#..........#", "############", "#.......-#.#", "############"];

pub struct Place {
    pub name: String,
    pub glyph: Option<Glyph>,
    /// None: a heading
    pub dir: Option<PathBuf>,
}

/// A drive that is there now
#[derive(Debug, PartialEq)]
pub struct Mount {
    pub dir: PathBuf,
    source: String,
}

/// Spaces and the like are written as `\040` by the kernel and as `\x20` by udev.
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let code = |from: usize, n: usize, base| s.get(from..from + n).and_then(|t| u8::from_str_radix(t, base).ok());
        let hit = match (b[i], b.get(i + 1)) {
            (b'\\', Some(b'x')) => code(i + 2, 2, 16),
            (b'\\', Some(_)) => code(i + 1, 3, 8),
            _ => None,
        };
        out.push(hit.unwrap_or(b[i]));
        i += if hit.is_some() { 4 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where drives are put: /mnt, /media and /run/media
fn drive_place(p: &Path) -> bool {
    ["/mnt", "/media", "/run/media"].iter().any(|r| p.starts_with(r))
}

fn parse(info: &str) -> Vec<Mount> {
    let mut v: Vec<Mount> = vec![];
    for l in info.lines() {
        let Some((a, b)) = l.split_once(" - ") else { continue };
        let (Some(dir), Some(source)) = (a.split(' ').nth(4), b.split(' ').nth(1)) else { continue };
        let dir = PathBuf::from(unescape(dir));
        if drive_place(&dir) {
            // What was mounted last covers what was there before.
            v.retain(|m| m.dir != dir);
            v.push(Mount { dir, source: unescape(source) });
        }
    }
    v
}
pub fn mounts() -> Vec<Mount> {
    parse(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default())
}

/// A name that only a machine can read: the number of a file system (ext4, btrfs, FAT, NTFS)
fn number(n: &str) -> bool {
    let parts: Vec<&str> = n.split('-').collect();
    let len: Vec<usize> = parts.iter().map(|p| p.len()).collect();
    matches!(len[..], [8, 4, 4, 4, 12] | [4, 4] | [16] | [32]) && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_hexdigit()))
}
/// The folder of a drive that is gone. Such names are left alone everywhere else.
pub fn leftover(dir: &Path, mounts: &[Mount]) -> bool {
    drive_place(dir) && dir.file_name().is_some_and(|n| number(&n.to_string_lossy())) && !mounts.iter().any(|m| m.dir.starts_with(dir))
}

/// The label of a drive, else its folder, else its size
fn title(m: &Mount) -> String {
    let dev = std::fs::canonicalize(&m.source).ok().filter(|_| m.source.starts_with("/dev/"));
    if let Some(d) = &dev {
        let label = std::fs::read_dir("/dev/disk/by-label").into_iter().flatten().flatten().find(|e| std::fs::canonicalize(e.path()).is_ok_and(|p| p == *d));
        if let Some(l) = label {
            return unescape(&l.file_name().to_string_lossy());
        }
    }
    let n = m.dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if !number(&n) {
        return n;
    }
    let size = dev.and_then(|d| std::fs::read_to_string(Path::new("/sys/class/block").join(d.file_name()?).join("size")).ok()?.trim().parse::<u64>().ok());
    let drive = tr("Laufwerk", "Drive");
    size.map_or(drive.to_string(), |s| format!("{drive} {}", big(s * 512)))
}
fn big(bytes: u64) -> String {
    match bytes as f64 / 1e9 {
        g if g >= 1000.0 => format!("{:.1} TB", g / 1000.0).replace('.', tr(",", ".")),
        g => format!("{:.0} GB", g.max(1.0)),
    }
}

pub fn places(mounts: &[Mount]) -> Vec<Place> {
    let head = |t: &str| Place { name: t.into(), glyph: None, dir: None };
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut v = vec![head(tr("Orte", "Places")), Place { name: tr("Persönlicher Ordner", "Home").into(), glyph: Some(HOME), dir: Some(home()) }];
    let own = [("DESKTOP", DESKTOP), ("DOCUMENTS", PAPER), ("DOWNLOAD", DOWN), ("MUSIC", NOTE), ("PICTURES", PICTURE), ("SHOTS", CAMERA), ("VIDEOS", FILM), ("CHOSEN", CAMERA)];
    for (k, g) in own {
        let d = match k {
            "SHOTS" => Some(default_shots()),
            "CHOSEN" => Some(shots()),
            k => user_dir(k),
        };
        if let Some(d) = d.filter(|d| d.is_dir() && d.parent().is_some() && !v.iter().any(|o| o.dir.as_ref() == Some(d)) && !mounts.iter().any(|m| m.dir == *d)) {
            v.push(Place { name: name(&d), glyph: Some(g), dir: Some(d) });
        }
    }
    v.push(head(tr("Geräte", "Devices")));
    let user = std::env::var("USER").unwrap_or_default();
    // The sticks of somebody else cannot be opened anyway.
    let mut drives: Vec<(String, PathBuf)> = mounts.iter().filter(|m| !m.dir.starts_with("/run/media") || m.dir.starts_with(Path::new("/run/media").join(&user))).map(|m| (title(m), m.dir.clone())).collect();
    drives.sort_by_key(|d| d.0.to_lowercase());
    drives.push((tr("Dateisystem", "File system").into(), "/".into()));
    v.extend(drives.into_iter().map(|(name, d)| Place { name, glyph: Some(DRIVE), dir: Some(d) }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drives() {
        let m = parse(
            "29 1 0:26 /@ / rw - btrfs /dev/nvme0n1p2 rw\n\
             40 29 8:1 / /mnt/daten rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
             41 29 0:50 / /mnt/nas rw - autofs systemd-1 rw\n\
             42 41 0:51 / /mnt/nas rw - cifs //nas/mein\\040Ordner rw\n\
             43 29 8:33 / /run/media/ich/Mein\\040Stick rw - vfat /dev/sdc1 rw\n\
             44 29 8:49 / /mnt/0f37c5fe-3fff-4225-84ba-281f39374d6f rw - ext4 /dev/sdd1 rw\n",
        );
        let dirs: Vec<_> = m.iter().map(|m| m.dir.to_str().unwrap()).collect();
        assert_eq!(dirs, ["/mnt/daten", "/mnt/nas", "/run/media/ich/Mein Stick", "/mnt/0f37c5fe-3fff-4225-84ba-281f39374d6f"]);
        assert_eq!(m[1].source, "//nas/mein Ordner");
        // Old folders are left out, a drive that is there is not.
        assert!(leftover(Path::new("/mnt/6692e110-25e0-4fed-a619-1647a5c7bf3d"), &m));
        assert!(leftover(Path::new("/run/media/ich/1A2B-3C4D"), &m));
        assert!(!leftover(Path::new("/mnt/0f37c5fe-3fff-4225-84ba-281f39374d6f"), &m));
        assert!(!leftover(Path::new("/mnt/daten"), &m) && !leftover(Path::new("/mnt/games-alt"), &m));
        assert!(!leftover(Path::new("/home/ich/6692e110-25e0-4fed-a619-1647a5c7bf3d"), &m));
    }

    #[test]
    fn names() {
        assert_eq!(unescape("Daten\\x201"), "Daten 1");
        assert_eq!(unescape("f\\303\\274r\\134"), "für\\");
        assert_eq!(unescape("a\\"), "a\\");
        assert_eq!(big(64_000_000_000), "64 GB");
    }
}
