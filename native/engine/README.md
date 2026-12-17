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

## Thermische Felder (v2, opt-in)

`ThermalCatalog::from_named_json(path, json)` lädt einen eigenständigen
versionierten Katalog. Siehe [Testmod](tests/fixtures/thermal-v2.json) für
Namensräume, Dichte, Wärmekapazität, Leitfähigkeit und eine Strahlungsquelle.
Es sind keine Materialnamen im Solver hinterlegt. `ThermalWorld` legt Zustand
nur für belegte Koordinaten an; leere Bereiche belegen keinen Zellspeicher.
`move_cell` bewegt den Temperaturzustand mit dem Material. `step` verwendet
das feste `tickSeconds` aus dem Katalog.

Wärmeleitung nutzt gemeinsame Zellkanten; Strahlung nutzt einen begrenzten
Zellradius, eine quadratische Abschwächung und eine konservative Sichtlinie.
Eine undurchsichtige Zelle kann selbst Energie aufnehmen und blockiert die
direkte Strahlung dahinter. Abgegebene Joule werden vom Sender abgezogen.
Die Bewegung durch den leeren Raum ist keine Luftsimulation und es gibt
noch keinen offenen Wärmefluss an der Weltgrenze. Nicht eingefangene
Leistung wird in diesem geschlossenen Modell nicht abgegeben. Das ist
eine Spielnäherung, kein Thermodynamik-Simulator.

```sh
cargo test --manifest-path native/Cargo.toml -p sand-engine --test thermal_v2 --locked
cargo run --manifest-path native/Cargo.toml -p sand-engine --example thermal_v2 --locked
```

Der thermische v2-Solver ist zunächst über die Engine-Bibliothek und das
Headless-Beispiel nutzbar. Er ist nicht in den v1-Fensterhost oder dessen
Spielstände eingeschaltet.

## Materialdefinitionen und Kontaktregeln (v2, opt-in)

[Beispielpaket](tests/fixtures/material-v2.json): `MaterialCatalogV2::from_json`
verknüpft namensbasierte Elementdefinitionen, thermische Parameter, typisierte
Zellfelder und Kontaktregeln. Farben, Reibung, Dichte und Verhalten sind
Materialdaten; Temperatur und eigene Felder tragen die Zellen. Zahlenfelder
haben Einheit, Standard und Grenzen; Boolean-Felder einen Standard. Es wird
nur vom Standard abweichender Zustand pro Zelle gespeichert. Reibung,
Porosität, Farbe und Verhalten sind beschriebene Parameter; dieser Scope
bindet sie noch nicht an Bewegung, Darstellung oder Flüssigkeitstransport.

`MaterialWorld` wendet erst Wärme, dann Kontaktreaktionen an. Eine Regel
nennt Zielmaterial, kardinal angrenzendes Material, optionale Feldbedingungen,
Wartezeit und Ergebnis. Die Wartezeit zählt nur unterbrechungsfreien Kontakt,
bei gleicher Position und erfüllten Bedingungen. Pro Ziel gewinnt die
höchste Priorität; bei Gleichstand die lexikalisch kleinere Regel-ID. Felder
werden gegen die Definition des resultierenden Materials geprüft. Ein
Materialersatz erhält die Temperatur und kompatible Feldwerte, nicht
zwangsläufig Masse oder chemische Energie; dafür bräuchte es ein separates
Reaktionsmodell.

```sh
cargo test --manifest-path native/Cargo.toml -p sand-engine --test material_v2 --locked
```

Der v2-Katalog ist ein opt-in Bibliotheksvertrag. Der alte Fenster-Host nutzt
ihn noch nicht. Rhai, frei komponierbare Eingabeereignisse und
Feuchtigkeitsdiffusion sind nicht Teil dieses PRs.
