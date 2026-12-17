# Sand Host

`sand-host` ist ein generischer Runner für JSON-Mods; nicht Teil der Physikbibliothek. Er bindet das bereits vorhandene Raster ohne Kopie an `sand-engine` an. App-Tests benutzen eingefrorene Daten unter `testdata/`; im laufenden Host wird kein Spielinhalt daraus geladen.

```sh
cargo build --locked --release --bin sand-host
./target/release/sand-host --home /path/to/sandclock-mod --offline --check
./target/release/sand-host --home /path/to/sandclock-mod --profile materialwerkstatt --material-lab --offline
```

Ohne JSON startet ein leerer schwarzer Bildschirm. Standalone-Engine und Offline-Beispiel: [engine/README.md](engine/README.md). Downloads für macOS, Windows, Linux und Raspberry Pi: [Installation](../INSTALL.md). Der Mac-Host nutzt optional Metal. Linux-Fenster benötigen X11/XWayland, GPU-Beschleunigung braucht EGL/GLES2. Windows verwendet die CPU-Darstellung.

## Mod-Struktur

- `mod.json`: versionierte Metadaten und Fenstertitel. Optional für lose Experimente.
- `core/`: Weltmanifest, JSON-Touchmenü, optional Inputs und Zeitsimulation.
- `modules/`: optionale Inhalte und ihre `*.plugin.json`-Manifeste.
- `profiles/<name>/{core,modules}/`: JSON-Ergänzungen oder gleichnamige Überschreibungen. Die Basis wird nicht geschrieben. Fehlende Dateien fallen auf die Basis zurück. Ungültige Dateien werden nicht übersprungen.
- Mod-Daten sind ausschließlich deklarativ. Kein Modul lädt Programme, dynamische Bibliotheken oder beliebige URLs. Ein Wetterprovider gehört zum Host und braucht ausdrückliche Laufzeitkonfiguration. `--offline` funktioniert ohne Netzwerk.

`--headless --cpu` ist reproduzierbar und startet kein Fenster. `--frames` schreibt BGR0-Frames, `--still` beschränkt auf ein Bild. Die Materialwerkstatt ist ein expliziter Modus und speichert nicht. Ein normaler Start schreibt nur dann einen SC10-Spielstand, wenn der Nutzer `SANDCLOCK_WORLD` ausdrücklich setzt. Nach Änderungen an Materialzuordnung oder Profilen frische Spielstände verwenden.

Die Bibliothek unterstützt namensbasierte Paketverlinkung und die Prüfung einer Slot-Tabelle. Der Host verwendet für sein bisheriges Weltformat weiterhin die vorhandenen numerischen IDs; dieser Vertrag wird nicht still umgedeutet.

[Architektur](ARCHITEKTUR.md) · [Testdaten](testdata/README.md)

## Automatic mod reload

In an ordinary window with an installed mod, the host watches the active `core/`, `modules/`, `mod.json` and selected profile. Save JSON as usual. Two unchanged scans are required (normally about one second in total); the host validates the complete change on a worker thread and applies it at a tick boundary. A partial write or invalid rule logs an error and leaves the previous working mod active. No scripts, assets outside those directories, saved state or other profiles are watched.

Color, menu and compatible material additions keep the active grid. Changes to existing material physics, terrain/seed, or the active material-lab setup rebuild the temporary world. Changed compatible reaction rules reset accumulated contact time. Existing model time is preserved unless the session's configured time changes. The watcher is off for startup without a mod, headless/benchmark/legacy modes and any run configured with a persistent world snapshot. Use `--no-reload` to opt out of reloading. An offline run never enables live weather on reload.
