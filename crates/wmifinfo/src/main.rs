//! wmifinfo: address, netmask, gateway and MAC of a network interface. Port of wmifinfo 0.11.
use dockapp::{App, Event, Image};
use std::{collections::BTreeMap, ffi::CStr, fs, net::Ipv4Addr, time::Duration};

#[derive(Default, Clone, PartialEq)]
struct If {
    up: bool,
    hw: Vec<u8>,
    ip: Option<Ipv4Addr>,
    nm: Option<Ipv4Addr>,
    gw: Option<Ipv4Addr>,
    /// 0..=100 as reported in /proc/net/wireless
    signal: i32,
    bytes: u64,
}

struct App_ {
    master: Image,
    mask: &'static str,
    cur: String,
    last: (String, u64),
    up: String,
    down: String,
    busy: Option<std::process::Child>,
}

fn interfaces() -> BTreeMap<String, If> {
    let mut m: BTreeMap<String, If> = BTreeMap::new();
    let mut p: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: the list is only read until freeifaddrs, and every pointer is checked.
    unsafe {
        if libc::getifaddrs(&mut p) == 0 {
            let mut c = p;
            while let Some(a) = c.as_ref() {
                c = a.ifa_next;
                let e = m.entry(CStr::from_ptr(a.ifa_name).to_string_lossy().into_owned()).or_default();
                e.up = a.ifa_flags & libc::IFF_UP as u32 != 0;
                let v4 = |s: *mut libc::sockaddr| {
                    (!s.is_null() && (*s).sa_family == libc::AF_INET as u16).then(|| Ipv4Addr::from(u32::from_be((*(s as *const libc::sockaddr_in)).sin_addr.s_addr)))
                };
                if let (Some(ip), None) = (v4(a.ifa_addr), e.ip) {
                    e.ip = Some(ip);
                    e.nm = v4(a.ifa_netmask);
                }
            }
            libc::freeifaddrs(p);
        }
    }
    let rd = |f: String| fs::read_to_string(f).unwrap_or_default();
    let (route, wifi) = (rd("/proc/net/route".into()), rd("/proc/net/wireless".into()));
    for (n, e) in m.iter_mut() {
        let d = format!("/sys/class/net/{n}");
        e.hw = rd(format!("{d}/address")).trim().split(':').filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
        let num = |f: &str| rd(format!("{d}/statistics/{f}")).trim().parse::<u64>().unwrap_or(0);
        e.bytes = num("rx_bytes").wrapping_add(num("tx_bytes"));
        e.gw = gateway(&route, n);
        e.signal = wifi.lines().find_map(|l| l.trim().strip_prefix(&format!("{n}:"))?.split_whitespace().nth(1)?.trim_end_matches('.').parse().ok()).unwrap_or(0);
    }
    m
}

fn gateway(route: &str, ifname: &str) -> Option<Ipv4Addr> {
    route.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        (f.len() > 2 && f[0] == ifname && f[1] == "00000000").then(|| u32::from_str_radix(f[2], 16).ok().map(|v| Ipv4Addr::from(v.to_ne_bytes()))).flatten()
    })
}

impl App_ {
    fn text(&self, o: &mut Image, s: &str, big: bool, x: i32, y: i32) {
        let (set, sx, sy, dx, dy, line) = if big { ("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789: ", 1, 65, 5, 7, 26) } else { (" 0123456789ABCDEF", 64, 74, 4, 5, 17) };
        for (i, c) in s.chars().enumerate() {
            let k = set.find(c).unwrap_or(0) as i32;
            o.copy(&self.master, sx + k % line * dx, sy + k / line * dy, dx, dy, x + dx * i as i32, y);
        }
    }
    fn pick(&mut self, all: &BTreeMap<String, If>) -> Option<If> {
        if !all.contains_key(&self.cur) {
            // Prefer an interface that is actually configured over loopback.
            let best = all.iter().find(|(n, i)| *n != "lo" && i.ip.is_some()).or_else(|| all.iter().next())?;
            self.cur = best.0.clone();
        }
        all.get(&self.cur).cloned()
    }
}

impl App for App_ {
    fn tick(&mut self, o: &mut Image) -> Duration {
        *o = self.master.crop(64, 0, 64, 64);
        let all = interfaces();
        if let Some(c) = &mut self.busy {
            if !matches!(c.try_wait(), Ok(None)) {
                self.busy = None;
            }
        }
        if let Some(i) = self.pick(&all) {
            let name: String = self.cur.to_uppercase().chars().take(8).collect();
            self.text(o, &format!("{name:<7}"), true, 6, 4);
            if i.hw.iter().any(|b| *b != 0) {
                for (k, b) in i.hw.iter().take(6).enumerate() {
                    self.text(o, &format!("{b:02X}"), false, 6 + k as i32 * 9, 46);
                }
            }
            for (l, a) in [i.ip, i.nm, i.gw].iter().enumerate() {
                for (k, b) in a.iter().flat_map(|a| a.octets()).enumerate() {
                    self.text(o, &format!("{b:3}"), false, 5 + k as i32 * 14, 19 + l as i32 * 9);
                }
            }
            o.copy(&self.master, 4, 82, (i.signal / 4).clamp(0, 13) * 4, 4, 6, 53);
            let quiet = self.last == (self.cur.clone(), i.bytes);
            let x = if self.busy.is_some() { 0 } else { i32::from(i.up) * 8 + i32::from(quiet) * 16 };
            o.copy(&self.master, 64 + x, 81, 8, 8, 50, 4);
            self.last = (self.cur.clone(), i.bytes);
        }
        o.mask_xbm(self.mask);
        Duration::from_secs(1)
    }
    fn event(&mut self, e: Event) -> bool {
        let Event::Press(b, ..) = e else { return false };
        let all = interfaces();
        if b == 1 {
            let next = all.keys().skip_while(|k| **k != self.cur).nth(1).or_else(|| all.keys().next());
            self.cur = next.cloned().unwrap_or_default();
        } else if self.busy.is_none() {
            let up = all.get(&self.cur).is_some_and(|i| i.up);
            let cmd = if up { &self.down } else { &self.up };
            if cmd.is_empty() {
                eprintln!("wmifinfo: use -u and -d to set the ifup/ifdown commands");
            } else {
                self.busy = std::process::Command::new("sh").arg("-c").arg(cmd.replace("%s", &self.cur)).spawn().ok();
            }
        }
        true
    }
}

fn main() {
    let usage = "wmifinfo [-l] [-i interface] [-u command] [-d command]\n  -l  LCD look\n  -u  command for ifup (%s is the interface)\n  -d  command for ifdown";
    let (mut lcd, mut cur, mut up, mut down) = (false, String::new(), String::new(), String::new());
    for (k, v) in dockapp::args(usage, &["-l"], &["-i", "-u", "-d"]) {
        match k.as_str() {
            "-l" => lcd = true,
            "-i" => cur = v,
            "-u" => up = v,
            _ => down = v,
        }
    }
    let (xpm, mask) = if lcd {
        (include_str!("../data/wmifinfo_lcd.xpm"), include_str!("../data/wmifinfo_lcd.xbm"))
    } else {
        (include_str!("../data/wmifinfo_led.xpm"), include_str!("../data/wmifinfo_led.xbm"))
    };
    let master = Image::from_xpm(xpm).expect("built-in pixmap");
    dockapp::main("wmifinfo", App_ { master, mask, cur, last: Default::default(), up, down, busy: None });
}

#[test]
fn default_route() {
    let r = "Iface\tDestination\tGateway\nwg0\t00000000\t0100000A\neth0\t0000A8C0\t00000000\neth0\t00000000\t0101A8C0\n";
    assert_eq!(gateway(r, "eth0"), Some(Ipv4Addr::new(192, 168, 1, 1)));
    assert_eq!(gateway(r, "lo"), None);
}
