// Run the installed interface without windows, user configuration or internet.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
struct CopyHome(PathBuf);
impl Drop for CopyHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl CopyHome {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sandclock-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let temp = Self(path);
        for d in ["core", "modules"] {
            fs::create_dir(temp.0.join(d)).unwrap();
            for f in fs::read_dir(Path::new("testdata/reference-home").join(d)).unwrap() {
                let f = f.unwrap();
                fs::copy(f.path(), temp.0.join(d).join(f.file_name())).unwrap();
            }
        }
        temp
    }
    fn write(&self, file: &str, bytes: &[u8]) {
        fs::write(self.0.join(file), bytes).unwrap()
    }
    fn call(&self, args: &[&str], keys: &str) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sand-host"));
        for key in std::env::vars_os()
            .map(|(k, _)| k)
            .filter(|k| k.to_string_lossy().starts_with("SANDCLOCK_"))
        {
            c.env_remove(key);
        }
        if !keys.is_empty() {
            c.env("SANDCLOCK_KEYS", keys);
        }
        c.arg("--home")
            .arg(&self.0)
            .args(["--offline", "--cpu"])
            .args(args)
            .output()
            .unwrap()
    }
}
#[test]
fn copy_and_toggle() {
    let h = CopyHome::new("toggle");
    let render = |key| {
        let data = h.call(&["--still", "--frames"], key);
        assert!(
            data.status.success(),
            "{}",
            String::from_utf8_lossy(&data.stderr)
        );
        assert_eq!(data.stdout.len(), 1280 * 400 * 4);
        data.stdout
    };
    let first = render("");
    assert!(first == render(""));
    for key in ["m", "j", "h", "p"] {
        assert!(first != render(key));
    }
    fs::remove_file(h.0.join("modules/plants.plugin.json")).unwrap();
    assert!(first != render(""));
    h.write(
        "modules/plants.plugin.json",
        include_bytes!("../testdata/reference-home/modules/plants.plugin.json"),
    );
    assert!(first == render(""));
    h.write(
        "core/session.json",
        include_bytes!("../testdata/examples/replay.json"),
    );
    assert!(render("") != first);
    assert!(!h
        .call(&["--still", "--headless"], "unmapped")
        .status
        .success());
}
#[test]
fn reject_invalid_home() {
    let h = CopyHome::new("fail");
    assert!(h.call(&["--check"], "").status.success());
    for (file, bad) in [
        ("core/session.json", "{}"),
        (
            "modules/plants.plugin.json",
            r#"{"version":1,"id":"garden.trees","capability":"plants","enabled":true,"data":"../core/world.json"}"#,
        ),
        (
            "core/inputs.json",
            r#"{"version":1,"bindings":[{"key":"x","action":"shell"}]}"#,
        ),
    ] {
        let original = fs::read(h.0.join(file)).unwrap();
        h.write(file, bad.as_bytes());
        assert!(!h.call(&["--check"], "").status.success());
        h.write(file, &original);
    }
    for n in ["trail.json", "trail.plugin.json"] {
        fs::copy(
            Path::new("testdata/optional").join(n),
            h.0.join("modules").join(n),
        )
        .unwrap();
    }
    assert!(h.call(&["--check"], "").status.success());
    assert!(h.call(&["--still", "--headless"], "").status.success());
}

#[test]
fn no_json_black() {
    let h = CopyHome::new("black");
    for d in ["core", "modules"] {
        for e in fs::read_dir(h.0.join(d)).unwrap() {
            fs::remove_file(e.unwrap().path()).unwrap()
        }
    }
    let out = h.call(&["--frames", "--still"], "");
    assert!(out.status.success());
    assert_eq!(out.stdout.len(), 1280 * 400 * 4);
    assert!(out.stdout.iter().all(|v| *v == 0));
    h.write("core/world.json", b"{}");
    assert!(!h.call(&["--check"], "").status.success());
}

#[test]
fn json_palette_module_is_independent_and_reversible() {
    let h = CopyHome::new("palette");
    let frame = || {
        let out = h.call(&["--still", "--frames"], "");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout.len(), 1280 * 400 * 4);
        out.stdout
    };
    let original = fs::read(h.0.join("core/world.json")).unwrap();
    let before = frame();
    let manifest = |on| {
        format!(
            r#"{{"version":1,"id":"sandbox.twilight","capability":"palette","enabled":{on},"data":"twilight.json","requires":["sandclock.world"]}}"#
        )
    };
    let path = "modules/twilight.json";
    let good = br#"{"version":1,"colors":{"sky":8947848,"rain_sky":7829367,"night":6710886,"dusk":5592405}}"#;
    h.write(path, good);
    h.write("modules/twilight.plugin.json", manifest(true).as_bytes());
    let after = frame();
    assert!(after != before, "the rendered scene should use JSON colors");
    assert!(
        after == frame(),
        "the same JSON should render deterministically"
    );
    assert_eq!(fs::read(h.0.join("core/world.json")).unwrap(), original);
    for invalid in [
        r#"{"version":2,"colors":{"sky":17}}"#,
        r#"{"version":1,"colors":{"unknown_sky":17}}"#,
        r#"{"version":1,"colors":{"sky":16777216}}"#,
        r#"{"version":1,"colors":{}}"#,
        r#"{"version":1,"colors":{"sky":17,"sky":18}}"#,
        r#"{"version":1,"colors":{"sky":17},"script":"launch"}"#,
    ] {
        h.write(path, invalid.as_bytes());
        let bad = h.call(&["--check"], "");
        assert!(!bad.status.success(), "unexpectedly valid: {invalid}");
        assert!(String::from_utf8_lossy(&bad.stderr).contains("twilight.json"));
    }
    h.write(path, good);
    h.write("modules/twilight.plugin.json", manifest(false).as_bytes());
    assert!(
        before == frame(),
        "disabling the module should restore the baseline exactly"
    );
}

#[test]
fn separate_materials_module_validates_merged_world() {
    let h = CopyHome::new("materials");
    let path = "modules/materials.json";
    let good = include_bytes!("../testdata/examples/materials/materials.json");
    h.write(path, good);
    h.write(
        "modules/materials.plugin.json",
        include_bytes!("../testdata/examples/materials/materials.plugin.json"),
    );
    let check = h.call(&["--check"], "");
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    for (field, value) in [("output", 32), ("input", 9)] {
        let mut bad: serde_json::Value = serde_json::from_slice(good).unwrap();
        bad["reactions"][0][field] = value.into();
        h.write(path, serde_json::to_string(&bad).unwrap().as_bytes());
        let check = h.call(&["--check"], "");
        assert!(!check.status.success());
        assert!(String::from_utf8_lossy(&check.stderr).contains("materials.json"));
    }
    let mut bad: serde_json::Value = serde_json::from_slice(good).unwrap();
    bad["materials"][0]["id"] = 0.into();
    h.write(path, serde_json::to_string(&bad).unwrap().as_bytes());
    assert!(!h.call(&["--check"], "").status.success());
}

#[test]
fn material_stage_is_explicit_and_bounded() {
    let h = CopyHome::new("stage");
    let read = || h.call(&["--material-lab", "--still", "--frames"], "");
    assert!(!read().status.success());
    h.write(
        "modules/materials.plugin.json",
        include_bytes!("../testdata/examples/materials/materials.plugin.json"),
    );
    let path = "modules/materials.json";
    let good = include_bytes!("../testdata/examples/materials/materials.json");
    h.write(path, good);
    let frame = read();
    assert!(
        frame.status.success(),
        "{}",
        String::from_utf8_lossy(&frame.stderr)
    );
    assert_eq!(frame.stdout.len(), 1280 * 400 * 4);
    let normal = h.call(&["--still", "--frames"], "");
    assert!(normal.status.success());
    assert!(normal.stdout != frame.stdout);
    let mut bad: serde_json::Value = serde_json::from_slice(good).unwrap();
    bad["stage"]["stamps"][0]["rect"][0] = 1280.into();
    h.write(path, serde_json::to_string(&bad).unwrap().as_bytes());
    assert!(!h.call(&["--check"], "").status.success());
}

#[test]
fn profiles_are_bounded_data_overlays() {
    let h = CopyHome::new("overlay");
    h.write(
        "mod.json",
        br#"{"schema_version":1,"id":"example","title":"Test mod","mod_version":"1.0.0"}"#,
    );
    let p = h.0.join("profiles/materialwerkstatt/modules");
    fs::create_dir_all(&p).unwrap();
    fs::write(
        p.join("materials.plugin.json"),
        include_bytes!("../testdata/examples/materials/materials.plugin.json"),
    )
    .unwrap();
    fs::write(
        p.join("materials.json"),
        include_bytes!("../testdata/examples/materials/materials.json"),
    )
    .unwrap();
    let core = fs::read(h.0.join("core/world.json")).unwrap();
    assert!(!h.call(&["--material-lab", "--check"], "").status.success());
    let with = h.call(
        &[
            "--profile",
            "materialwerkstatt",
            "--material-lab",
            "--check",
        ],
        "",
    );
    assert!(
        with.status.success(),
        "{}",
        String::from_utf8_lossy(&with.stderr)
    );
    assert!(String::from_utf8_lossy(&with.stderr).contains("Test mod"));
    assert_eq!(fs::read(h.0.join("core/world.json")).unwrap(), core);
    for invalid in ["../", "absent", "/tmp"] {
        assert!(!h
            .call(&["--profile", invalid, "--check"], "")
            .status
            .success());
    }
    let overlay_core = h.0.join("profiles/materialwerkstatt/core");
    fs::create_dir(&overlay_core).unwrap();
    fs::write(overlay_core.join("main.json"), b"{}").unwrap();
    assert!(!h
        .call(&["--profile", "materialwerkstatt", "--check"], "")
        .status
        .success());
    assert!(h.call(&["--check"], "").status.success());
}
