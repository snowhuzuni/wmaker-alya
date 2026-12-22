//! What computers with an NVIDIA card, or with two graphics chips, need.
use std::path::{Path, PathBuf};

/// The kernel driver behind /dev/dri/cardN, for example "nvidia", "nouveau" or "amdgpu".
pub fn driver(sys: &Path, card: &Path) -> Option<String> {
    let d = std::fs::read_link(sys.join("class/drm").join(card.file_name()?).join("device/driver")).ok()?;
    Some(d.file_name()?.to_string_lossy().into_owned())
}

/// Is a monitor plugged into this card?
fn connected(sys: &Path, card: &Path) -> bool {
    let Some(n) = card.file_name().map(|n| format!("{}-", n.to_string_lossy())) else { return false };
    let dir = std::fs::read_dir(sys.join("class/drm")).into_iter().flatten().flatten();
    dir.filter(|e| e.file_name().to_string_lossy().starts_with(&n)).any(|e| std::fs::read_to_string(e.path().join("status")).is_ok_and(|s| s.trim() == "connected"))
}

/// The firmware's card, unless all monitors hang on another one (a desktop with graphics in the processor, too).
pub fn pick(sys: &Path, first: Option<PathBuf>, all: Vec<PathBuf>) -> Option<PathBuf> {
    let used = |p: &PathBuf| connected(sys, p);
    first.clone().filter(used).or_else(|| all.iter().find(|p| used(p)).cloned()).or(first).or_else(|| all.into_iter().next())
}

/// Says in the log what will not work with these cards.
pub fn report(sys: &Path, card: Option<&Path>, all: &[PathBuf]) {
    let pci = std::fs::read_dir(sys.join("bus/pci/devices")).into_iter().flatten().flatten().map(|e| e.path());
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let there = pci.into_iter().any(|p| read(p.join("vendor")).trim() == "0x10de" && read(p.join("class")).starts_with("0x03"));
    if there && !all.iter().any(|p| matches!(driver(sys, p).as_deref(), Some("nvidia" | "nouveau"))) {
        eprintln!("wmaker: the NVIDIA card cannot show pictures: its driver is missing or runs without nvidia_drm.modeset=1. As root: alya-wmaker-nvidia-setup");
    }
    for p in all.iter().filter(|p| Some(p.as_path()) != card && connected(sys, p)) {
        eprintln!("wmaker: monitors on {} stay dark, only one graphics card is used. WMAKER_DRM_DEVICE={} takes that one.", p.display(), p.display());
    }
}

/// NVIDIA's driver is loaded, but another chip draws the desktop.
pub fn second(proc: &Path, ours: Option<&str>) -> bool {
    ours.is_some_and(|d| d != "nvidia") && proc.join("driver/nvidia/version").exists()
}

/// The command, run on the NVIDIA card.
pub fn offload(cmd: &str) -> String {
    const ENV: &str = "env __NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only ";
    // A folder to start in comes first.
    let at = if cmd.starts_with("cd '") { cmd.find("' && ").map_or(0, |i| i + 5) } else { 0 };
    format!("{}{ENV}{}", &cmd[..at], &cmd[at..])
}

/// Does the driver lose what is in the card's memory while the computer sleeps?
pub fn forgets(proc: &Path) -> bool {
    let p = std::fs::read_to_string(proc.join("driver/nvidia/params")).unwrap_or_default();
    !p.lines().any(|l| matches!(l.trim(), "PreserveVideoMemoryAllocations: 1" | "UseKernelSuspendNotifiers: 1"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    #[test]
    fn cards() {
        let t = std::env::temp_dir().join(format!("alya-nvidia-{}", std::process::id()));
        let drm = t.join("class/drm");
        for (c, d, s) in [("card0", "amdgpu", "disconnected"), ("card1", "nvidia", "connected"), ("card10", "xe", "disconnected")] {
            create_dir_all(drm.join(c).join("device")).unwrap();
            std::os::unix::fs::symlink(format!("/x/drivers/{d}"), drm.join(c).join("device/driver")).unwrap();
            create_dir_all(drm.join(format!("{c}-DP-1"))).unwrap();
            write(drm.join(format!("{c}-DP-1/status")), format!("{s}\n")).unwrap();
        }
        let p = |n: &str| PathBuf::from(format!("/dev/dri/{n}"));
        let all = || vec![p("card0"), p("card1"), p("card10")];
        assert_eq!(driver(&t, &p("card1")).as_deref(), Some("nvidia"));
        assert_eq!(pick(&t, Some(p("card0")), all()), Some(p("card1")));
        // With a monitor on both the firmware's choice counts, and also with none.
        write(drm.join("card0-DP-1/status"), "connected\n").unwrap();
        assert_eq!(pick(&t, Some(p("card0")), all()), Some(p("card0")));
        for c in ["card0", "card1"] {
            write(drm.join(format!("{c}-DP-1/status")), "disconnected\n").unwrap();
        }
        assert_eq!(pick(&t, Some(p("card10")), all()), Some(p("card10")));
        assert_eq!(pick(&t, None, all()), Some(p("card0")));
        assert_eq!(pick(&t, None, vec![]), None);
        create_dir_all(t.join("driver/nvidia")).unwrap();
        assert!(!second(&t, Some("amdgpu")));
        write(t.join("driver/nvidia/version"), "").unwrap();
        assert!(second(&t, Some("amdgpu")) && !second(&t, Some("nvidia")) && !second(&t, None));
        assert!(forgets(&t));
        write(t.join("driver/nvidia/params"), "EnableMSI: 1\nPreserveVideoMemoryAllocations: 1\n").unwrap();
        assert!(!forgets(&t));
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn commands() {
        assert!(offload("steam").starts_with("env __NV_PRIME") && offload("steam").ends_with(" steam"));
        let c = offload("cd '/a b' && ./x");
        assert!(c.starts_with("cd '/a b' && env ") && c.ends_with(" ./x"));
    }
}
