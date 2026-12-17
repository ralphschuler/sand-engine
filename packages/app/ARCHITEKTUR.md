# Sandclock: wo Änderungen hingehören

| Verantwortung | Ort |
| --- | --- |
| Verzeichnisse, feste Dateigrenzen, JSON lesen | `src/package_source.rs` |
| Manifest, Abhängigkeiten und Aktivierung | `src/packages.rs` |
| Material-/Reaktions-Paket und Vorschau-Daten | `src/materials.rs` |
| Partielle RGB-Palette | `src/palette.rs` |
| Lokaler Kalender und jährlicher Pixeleffekt | `src/calendar.rs` |
| Weltformat, IDs und gemeinsame Inhaltsvalidierung | `src/content.rs` |
| Festes Zeitraster und Zellsimulation | `src/sand.rs` |
| Eingaben und Menüs | `src/tools.rs` |

Neue Inhalte, Menüs oder Reaktionen gehören in das passende JSON, nicht ins Startprogramm. Die Engine enthält die generischen Operationen. Die JSON-Verträge sind versioniert und werden beim Laden geprüft. `packages.rs` koordiniert; es zeichnet keine Bilder und berechnet keine Physik. Die Versuchsbühne ist ein expliziter Modus, kein Teil des normalen Spielstarts.

Noch nicht monolithfrei: `lib.rs` bündelt weiterhin Start, Laufzeit und Diagnose; `sand.rs` enthält mehrere Simulationsphasen. Sinnvolle nächste Schritte sind ein gemeinsamer Runtime-Tick für Fenster und Headless und die Trennung von Partikelbewegung, Reaktion und Szenario. Tests müssen vorher dieselben Replays und Bild-Digests schützen; kein pauschales Umschreiben.

## Schnitt 0.12
`runtime.rs` ist der gemeinsame Simulationsschritt für Fenster und Headless. Er entscheidet über Wetter (interaktive Wahl vor JSON-Replay vor automatischer Quelle), Licht, Szenarien und Start der Physik. Die Oberflächen liefern Zeit und Wetterdaten, messen und zeichnen danach. Die Kamera verwendet wie bisher entweder Präsentationszeit (Fenster) oder feste Simulationszeit (Headless). Das verhindert, dass ein Frame-Ruckler die Simulation schneller macht. Speicher- und Renderpfade wurden für diesen Schnitt nicht neu geschrieben.

Die Headless-Ausführung (Sampling, Datei-/Pipe-Ausgabe und Benchmark-Bericht) liegt außerdem in `headless.rs`. Sie nutzt dasselbe `runtime.rs` wie das Fenster. `lib.rs` setzt Optionen und Host-Dienste zusammen und enthält die verbleibende Fensteranbindung.

## Produktgrenze 0.13
`packages/engine/` ist eine eigenständig testbare Rust-Bibliothek. Physik, Materialschema, Datenverlinkung und Kachel-Updates liegen dort. `sandclock` bindet das bereits vorhandene Raster ohne Kopie ein. Uhr, Wetter, Flora/Fauna, generierte Welt, Menüs, Rendering und UI bleiben auf Anwendungsseite. Es gibt keinen zweiten, abweichenden Zellalgorithmus. Siehe [Engine-API und unabhängiges JSON-Beispiel](../engine/README.md).

## Live reload
`package_source.rs` beschränkt die Revision auf den aktiven Mod und das eine Profil. `reload.rs` prüft Kandidaten auf einem Worker und liefert sie über eine kleine Queue. Das Fenster übernimmt erst eine validierte Konfiguration zwischen zwei Ticks; der Physikkern kennt keine Dateisystem- oder Reload-Logik.
