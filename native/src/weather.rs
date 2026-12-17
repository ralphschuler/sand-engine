use std::{
    fs,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
fn weather(data: &[u8]) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let c = &v["current"];
    Some(match c["weather_code"].as_u64()? {
        45 | 48 => 5,
        71..=77 | 85 | 86 => 3,
        51..=67 | 80..=82 => 1,
        95 | 96 | 99 => 4,
        0..=3 if c["wind_speed_10m"].as_f64()? > 25. => 2,
        0..=3 => 0,
        _ => return None,
    })
}
// One atomic sample keeps sky, wind and precipitation in the same observation.
fn sample(data: &[u8]) -> Option<usize> {
    let mode = weather(data)?;
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let c = &v["current"];
    let pct = |name: &str| c[name].as_u64().unwrap_or(0).min(100) as usize;
    Some(
        mode | (pct("cloud_cover") << 8)
            | (pct("relative_humidity_2m") << 16)
            | (usize::from(c["wind_speed_10m"].as_f64().unwrap_or(0.) > 25.) << 24),
    )
}
pub(crate) fn fixture(bytes: &[u8]) -> Option<usize> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if v["version"] != 1 {
        return None;
    }
    sample(bytes)
}
fn read_fixture(path: &str) -> Option<usize> {
    use std::io::Read;
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65537)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > 65536 {
        return None;
    }
    fixture(&data)
}
pub fn offline() -> usize {
    std::env::var("SANDCLOCK_FIXTURE")
        .ok()
        .and_then(|path| read_fixture(&path))
        .unwrap_or(0)
}
fn endpoint(coords: &str) -> Option<String> {
    let (a, b) = coords.split_once(',')?;
    let lat = a.parse::<f64>().ok()?;
    let lon = b.parse::<f64>().ok()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some(format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=weather_code,wind_speed_10m,cloud_cover,relative_humidity_2m"))
}
pub fn validate_coords() -> std::io::Result<()> {
    if std::env::var("SANDCLOCK_COORDS").is_ok_and(|s| endpoint(&s).is_none()) {
        return Err(std::io::Error::other(
            "SANDCLOCK_COORDS – use decimal latitude,longitude within ±90 and ±180",
        ));
    }
    Ok(())
}
const UNAVAILABLE: usize = usize::MAX;
pub fn resolved(sample: usize, seed: u32, tick: u64) -> usize {
    if sample == UNAVAILABLE {
        crate::sand::climate(seed, tick)
    } else {
        sample
    }
}
pub fn provider(enabled: Arc<std::sync::atomic::AtomicBool>) -> Arc<AtomicUsize> {
    let mode = Arc::new(AtomicUsize::new(UNAVAILABLE));
    if let Ok(path) = std::env::var("SANDCLOCK_FIXTURE") {
        mode.store(read_fixture(&path).unwrap_or(0), Ordering::Relaxed);
        return mode;
    }
    if let Some(url) = std::env::var("SANDCLOCK_COORDS")
        .ok()
        .and_then(|v| endpoint(&v))
    {
        eprintln!("Weather via Open-Meteo https://open-meteo.com/ CC BY 4.0");
        let m = mode.clone();
        std::thread::spawn(move || {
            let mut failures = 0u32;
            let mut cached = std::time::Instant::now();
            loop {
                if !enabled.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
                let out = std::process::Command::new("curl")
                    .args([
                        "-q",
                        "-fs",
                        "--proto",
                        "=https",
                        "--max-filesize",
                        "65536",
                        "--max-time",
                        "75",
                        "--",
                        &url,
                    ])
                    .output();
                let delay = if let Some(value) = out
                    .ok()
                    .filter(|o| o.status.success())
                    .and_then(|o| sample(&o.stdout))
                {
                    m.store(value, Ordering::Relaxed);
                    failures = 0;
                    cached = std::time::Instant::now();
                    900
                } else {
                    if cached.elapsed().as_secs() >= 3600 {
                        m.store(UNAVAILABLE, Ordering::Relaxed)
                    }
                    failures = (failures + 1).min(5);
                    (30u64 << failures).min(900)
                };
                std::thread::sleep(Duration::from_secs(delay))
            }
        });
    }
    mode
}
#[test]
fn fixtures() {
    assert_eq!(fixture(br#"{"version":2}"#), None);
    assert_eq!(fixture(include_bytes!("../testdata/fixtures/snow.json")), Some(3));
    assert_eq!(weather(b"broken").unwrap_or(0), 0);
    for (code, mode) in [(0, 2), (61, 1), (95, 4), (45, 5)] {
        assert_eq!(
            weather(
                serde_json::json!({"current":{"weather_code":code,"wind_speed_10m":30}})
                    .to_string()
                    .as_bytes()
            ),
            Some(mode)
        )
    }
}
#[test]
fn public_input() {
    assert!(endpoint("0,0").unwrap().contains("latitude=0&longitude=0"));
    for bad in ["NaN,0", "0,181", "0,0&key=x", "91,0"] {
        assert_eq!(endpoint(bad), None)
    }
    assert_eq!(fixture(include_bytes!("../testdata/fixtures/rain.json")), Some(1))
}

#[test]
fn offline_fallback() {
    for tick in [0, 1100, 1670, 2200, 4000] {
        assert_eq!(
            resolved(UNAVAILABLE, 42, tick),
            crate::sand::climate(42, tick)
        );
        assert_eq!(resolved(0, 42, tick), 0)
    }
}
