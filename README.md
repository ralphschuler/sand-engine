# Sand Engine

Deterministische Sandphysik und ein gemeinsamer Host für eigenständige Mods. [Download und Installation](INSTALL.md).

| Paket | Aufgabe |
| --- | --- |
| [`packages/engine`](packages/engine/README.md) | Rust-Bibliothek: Zellphysik, Materialdaten, Reaktionen und Wärme, ganz ohne Fenster oder Systemuhr. |
| [`packages/app`](packages/app/README.md) | Generischer Host: Fenster, Headless-Ausführung, Eingaben, Rendering und modulare Rhai-Schnittstelle. |
| [`packages/mods/sandclock`](packages/mods/sandclock/README.md) | Sandclock-Inhalte, mit separater V1-Kompatibilität und V2-Himmel. |
| [`packages/mods/roguelite`](packages/mods/roguelite/README.md) | Platz für das geplante Spiel. Noch kein spielbares Mod. |
| [`packages/mods/example`](packages/mods/example/README.md) | Startbares Fall-Sand-Beispiel mit eigenem JSON-Materialkatalog und eigener Szene. |

Vom Repo-Hauptordner aus:

```sh
cargo test --locked --workspace --all-targets
cargo run --locked -p sand-engine --example headless
cargo run --locked -p sand-host --bin sand-host -- --mod-window packages/mods/example/scene --core packages/mods/example/core
```

Der gemeinsame Cargo-Workspace besitzt `Cargo.lock` und `target/`. Release-Artefakte werden separat unter `release-out/` gebaut. Die Manifeste der Mods sind keine Cargo-Pakete; Änderungen an einem Mod erfordern keine Spielregeln im Rust-Host.

Ältere Versions-Tags behalten ihr ursprüngliches Layout. Bestehende Downloads, Mod-Verzeichnisse, Spielstände und Update-Vertrauensschlüssel bleiben unverändert. Die Legacy-Testdaten der App bleiben unter `packages/app/testdata`; sie sind keine zweite Distribution von Sandclock.

[Architekturprüfung, Elementereignisse und Ausbauplan](ARCHITECTURE.md)
