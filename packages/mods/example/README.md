# Fallender Sand

Vom Repo-Hauptordner aus:

```sh
cargo run --locked -p sand-host --bin sand-host -- --mod-window packages/mods/example/scene --core packages/mods/example/core
```

Eine Handvoll Sandkörner fällt auf Steinstufen. `core/materials.json` definiert Dichte, Reibung, Wärme und Farbe der beiden Materialien. `scene/world.json` platziert die Pixel. `scene/scene.json` beschreibt den Hintergrund; das kurze Rhai-Skript setzt einen Präsentationswert, bewegt aber keinen Pixel. Masse, Bewegung und Kontakt bleiben bei der Engine. Der Test `workspace_layout` prüft den Fall eines Sandkorns und die Ausgabe des Renderers auch ohne Fenster.
