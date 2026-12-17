# Sand Engine
Eine Bibliothek für deterministische Sandphysik, nicht die Sandclock-App.
Die Engine bekommt Zellen, Materialien und Regeln. Sie bewegt Körner, Flüssigkeit und Gas, verarbeitet Kontakt, Wärme und Materialumwandlungen und reaktiviert nur betroffene Kacheln. Sie öffnet kein Fenster, liest keine Systemuhr oder Wetterdaten, kennt keine Menüs und führt keine Pflanzen- oder Tierlogik aus. Der Zelltyp `Seed` ist für die Physik lediglich ein schwimmender Marker; erst die App entscheidet, was er bedeutet.

## Ohne Sandclock ausführen
Aus `native/`:
```sh
cargo test --offline --locked -p sand-engine
cargo run --offline --locked -p sand-engine --example headless
```

Der zweite Befehl lädt die drei JSON-Beispiele unter `examples/data/` in die Bibliothek. Zwei Pakete heißen ihre lokale Zelle jeweils `ore`; `river:ore` und `hill:ore` sind unterschiedliche Materialien. Die Definition aus `river` reagiert mit `hill:ore`. Die Reihenfolge der gefundenen Pakete ändert die internen Slots nicht.

Für eine eigene Anwendung: `Catalog::from_json`, optional `link_packages`, dann `Grid::new`, `place`, `step`, `cells`. Der optionale Linker arbeitet mit Namen; der Simulationsschritt arbeitet nur mit kompakten numerischen Slots. Speichert eine Anwendung Slots, muss sie die vollständige Tabelle `slot_names()` separat sichern und mit `verify_slots` abgleichen. Eine andere Paketmenge kann Slots verschieben. Die Bibliothek führt keine Save-Migration durch.

Sandclock verwendet denselben Zellalgorithmus per `ParticleField` ohne Kopie ihres vorhandenen Rasters. Deren vorhandenes numerisches JSON-Format bleibt zunächst unverändert; die namensbasierte Paketauflösung ist schon über die Bibliothek verfügbar, aber noch nicht Standard beim Öffnen einer Sandclock-Welt.
