# Sand Engine

Deterministische Sandphysik als Rust-Bibliothek, mit einem separat startbaren Host für JSON-Mods.

**Ohne Kompilieren:** [Download und Startanleitung](INSTALL.md).

- [`native/engine`](native/engine/README.md): Zellphysik, Materialien, Kontakt, Wärme, Wachkacheln und JSON-Kataloge. Kein Fenster, keine Systemuhr, keine Tier- oder Pflanzenlogik.
- [`native`](native/README.md): generischer Host für Datenpakete. Er stellt Fenster, Headless-Export, Eingaben, Rendering und optionale Fähigkeiten bereit.
- [Sandclock-Mod](https://github.com/ralphschuler/sandclock-mod): Welt, Materialwerkstatt, Farbprofile, Wetter, Kalender, Pflanzen und Menüs als JSON. Diese Daten werden nicht für den Bibliotheksbuild benötigt.

```sh
cd native
cargo test --locked -p sand-engine
cargo run --locked -p sand-engine --example headless
cargo test --locked --workspace --all-targets
```

Der Mini-Demo nutzt zwei unabhängige JSON-Pakete und eine paketübergreifende Reaktion. Für den Fenster-Host siehe [Startanleitung](native/README.md).
