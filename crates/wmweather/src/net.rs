//! Weather and places from Open-Meteo: free, without an account or a key. Fetched with curl or wget, so there is nothing to link.
use crate::scene::{self, Kind, Scene};
use dockapp::wmcommon::tr;
use serde_json::Value;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    /// how many live there, 0: nobody knows
    pub people: u64,
    pub name: String,
}

impl Place {
    /// One line for the settings, so that name and position can never disagree
    pub fn write(&self) -> String {
        format!("{} {} {} {}", self.lat, self.lon, self.people, self.name)
    }
    pub fn read(s: &str) -> Option<Place> {
        let mut i = s.splitn(4, ' ');
        place(i.next()?.parse().ok()?, i.next()?.parse().ok()?, i.next()?.parse().ok()?, i.next()?)
    }
    /// The name without region and country
    pub fn short(&self) -> &str {
        self.name.split(", ").next().unwrap_or(&self.name)
    }
}

fn place(lat: f64, lon: f64, people: u64, name: &str) -> Option<Place> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) && !name.is_empty()).then_some(Place { lat, lon, people, name })
}

/// "52.52, 13.41", "52,52 13,41" and the like
pub fn coordinates(s: &str) -> Option<Place> {
    let num = |s: &str| s.trim().trim_end_matches([',', ';', '°']).replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
    let v: Vec<&str> = s.split([' ', ';']).filter(|p| !p.is_empty()).collect();
    let (a, b) = match v[..] {
        [a, b] => (a, b),
        [a] => a.split_once(',')?,
        _ => return None,
    };
    let (lat, lon) = (num(a)?, num(b)?);
    place(lat, lon, 0, &format!("{lat:.2}° {lon:.2}°"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// year, month, day
    pub date: (i32, i32, i32),
    pub kind: Kind,
    pub high: f64,
    pub low: f64,
    /// chance of rain or snow in percent
    pub wet: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub scene: Scene,
    /// Celsius
    pub temp: f64,
    pub felt: f64,
    pub humidity: f64,
    /// when it was measured, clock of that place
    pub time: String,
    pub days: Vec<Day>,
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn get(url: &str) -> Result<Value, String> {
    let run = |cmd: &str, args: &[&str]| Command::new(cmd).args(args).arg(url).stdin(Stdio::null()).stderr(Stdio::piped()).output();
    let r = match run("curl", &["-q", "-fsS", "--max-time", "20", "-A", "wmweather"]) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => run("wget", &["-q", "-O", "-", "-T", "20", "-t", "1", "-U", "wmweather"]),
        r => r,
    };
    let o = r.map_err(|e| format!("curl, wget: {e}"))?;
    if !o.status.success() {
        let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
        return Err(if e.is_empty() { o.status.to_string() } else { e });
    }
    serde_json::from_slice(&o.stdout).map_err(|e| e.to_string())
}

/// Tests put their own server here.
fn base(host: &str) -> String {
    std::env::var("WMWEATHER_SERVER").unwrap_or_else(|_| format!("https://{host}.open-meteo.com"))
}

pub fn weather(p: &Place) -> Result<Weather, String> {
    // Two decimals are about a kilometre: enough for the weather, and nobody learns the house.
    let v = get(&format!(
        "{}/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=5",
        base("api"),
        p.lat,
        p.lon
    ))?;
    read(&v).ok_or_else(|| "unexpected answer".into())
}

fn read(v: &Value) -> Option<Weather> {
    let c = &v["current"];
    let num = |k: &str| c[k].as_f64();
    let wind = num("wind_speed_10m")?;
    let d = &v["daily"];
    let days = d["time"].as_array()?.iter().enumerate().filter_map(|(i, t)| {
        let mut n = t.as_str()?.split('-').map(|n| n.parse().ok());
        Some(Day {
            date: (n.next()??, n.next()??, n.next()??),
            kind: scene::kind(d["weather_code"][i].as_i64()?)?,
            high: d["temperature_2m_max"][i].as_f64()?,
            low: d["temperature_2m_min"][i].as_f64()?,
            wet: d["precipitation_probability_max"][i].as_f64(),
        })
    });
    Some(Weather {
        scene: Scene { kind: scene::kind(c["weather_code"].as_i64()?)?, day: c["is_day"].as_i64() != Some(0), wind },
        temp: num("temperature_2m")?,
        felt: num("apparent_temperature")?,
        humidity: num("relative_humidity_2m")?,
        time: c["time"].as_str()?.split_once('T')?.1.into(),
        days: days.collect(),
    })
}

/// Towns with this name or postal code
pub fn search(text: &str) -> Result<Vec<Place>, String> {
    if let Some(p) = coordinates(text) {
        return Ok(vec![p]);
    }
    let ask = |t: &str| get(&format!("{}/v1/search?name={}&count=20&language={}&format=json", base("geocoding-api"), encode(t.trim()), tr("de", "en"))).map(|v| towns(&v));
    let v = ask(text)?;
    // It does not know "Berlin, Germany".
    match text.split_once(',') {
        Some((town, _)) if v.is_empty() && !town.trim().is_empty() => ask(town),
        _ => Ok(v),
    }
}

fn towns(v: &Value) -> Vec<Place> {
    let one = |r: &Value| {
        let mut name: Vec<&str> = vec![];
        for k in ["name", "admin1", "country"] {
            if let Some(t) = r[k].as_str().filter(|t| !t.is_empty() && !name.contains(t)) {
                name.push(t);
            }
        }
        place(r["latitude"].as_f64()?, r["longitude"].as_f64()?, r["population"].as_u64().unwrap_or(0), &name.join(", "))
    };
    v["results"].as_array().into_iter().flatten().filter_map(one).collect()
}

#[test]
fn places() {
    let p = |s| coordinates(s).map(|p| (p.lat, p.lon));
    for s in ["52.52, 13.41", "52.52,13.41", "52,52 13,41", "52,52; 13,41", "52.52° 13.41°"] {
        assert_eq!(p(s), Some((52.52, 13.41)), "{s}");
    }
    for s in ["Berlin", "10967", "95.0, 13", "New York", "Rom, Italien", "nan nan", ""] {
        assert_eq!(p(s), None, "{s}");
    }
    let b = Place { lat: -33.87, lon: 151.21, people: 4_627_345, name: "Sydney, New South Wales, Australien".into() };
    assert_eq!((Place::read(&b.write()).as_ref(), b.short()), (Some(&b), "Sydney"));
    assert_eq!((Place::read(""), Place::read("1 2 x y")), (None, None));
    assert_eq!(encode("Köln a/b"), "K%C3%B6ln%20a%2Fb");
}

#[test]
fn answers() {
    let v = serde_json::json!({"current": {"time": "2026-12-23T23:45", "temperature_2m": -5.7, "apparent_temperature": -9, "relative_humidity_2m": 86, "is_day": 0, "weather_code": 71, "wind_speed_10m": 13.0},
        "daily": {"time": ["2026-12-23", "2026-12-24"], "weather_code": [61, 80], "temperature_2m_max": [5.7, 9.2], "temperature_2m_min": [-0.1, 5.7], "precipitation_probability_max": [98, null]}});
    let w = read(&v).unwrap();
    assert_eq!((w.scene, w.temp, w.time.as_str()), (Scene { kind: Kind::Snow, day: false, wind: 13.0 }, -5.7, "23:45"));
    assert_eq!((w.days.len(), w.days[1].date, w.days[0].wet, w.days[1].wet), (2, (2026, 12, 24), Some(98.0), None));
    assert_eq!((read(&serde_json::json!({"error": true})), towns(&serde_json::json!({})).len()), (None, 0));
}
