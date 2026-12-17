# Sandclock

Ein reiner JSON-Datenmod für den [Sand Engine Host](https://github.com/ralphschuler/sand-engine). Keine Rust-Dateien, kein eigener Simulationsalgorithmus und keine ausführbaren Mod-Skripte.

```sh
git clone --branch next https://github.com/ralphschuler/sand-engine.git
git clone --branch next https://github.com/ralphschuler/sandclock-mod.git
cargo build --manifest-path sand-engine/native/Cargo.toml --release --locked --bin sand-host
sand-engine/native/target/release/sand-host --home "$PWD/sandclock-mod" --offline --check
sand-engine/native/target/release/sand-host --home "$PWD/sandclock-mod" --offline --drift
```

| Profil | Was es ändert |
| --- | --- |
| `materialwerkstatt` | 16 weitere Materialien, zehn Reaktionen und MIX-Menü. Mit `--material-lab` kommen sechs vorbereitete Wannen hinzu. |
| `abendlicht` | Austauschbare Farben für Himmel und Wolken. |
| `karst`, `schiefer` | Unterschiedliche prozedurale Felsformen und Höhlen. |
| `wanderung`, `regen` | Reproduzierbare Wetterabfolge, bei Regen kombiniert mit Karst. |

Für ein Profil ergänze `--profile materialwerkstatt` (bzw. den gewünschten Namen) am Startbefehl. Beispiel für die Materialwerkstatt:

```sh
sand-engine/native/target/release/sand-host --home "$PWD/sandclock-mod" \
  --profile materialwerkstatt --material-lab --offline
```

`core/` und `modules/` sind die Basis. Profile überschreiben nur die JSON-Dateien, die sie mitbringen. Die restliche Welt bleibt gleich. Keine Profile teilen Spielstände automatisch. Das Modul lädt keine Daten aus dem Internet. Wetter über eine externe API setzt eine separate Host-Konfiguration voraus. Teststand: Sand Host 0.14.

[Eigene Materialien und Reaktionen](docs/Materialien.md) · [Eigene Farbprofile](docs/Farben.md)

Verifizierter Host-Stand: [`90ffb9c`](https://github.com/ralphschuler/sand-engine/commit/90ffb9c725d91adc0fc4b48e6c146194adbf547c).
