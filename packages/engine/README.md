# Sand Engine
Eine Bibliothek für deterministische Sandphysik, nicht die Sandclock-App.
Die Engine bekommt Zellen, Materialien und Regeln. Sie bewegt Körner, Flüssigkeit und Gas, verarbeitet Kontakt, Wärme und Materialumwandlungen und reaktiviert nur betroffene Kacheln. Sie öffnet kein Fenster, liest keine Systemuhr oder Wetterdaten, kennt keine Menüs und führt keine Pflanzen- oder Tierlogik aus. Der Zelltyp `Seed` ist für die Physik lediglich ein schwimmender Marker; erst die App entscheidet, was er bedeutet.

## Ohne Sandclock ausführen
Vom Repo-Hauptordner aus:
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
cargo test -p sand-engine --test thermal_v2 --locked
cargo run -p sand-engine --example thermal_v2 --locked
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
nur vom Standard abweichender Farb-, Material- und Feldzustand pro Zelle
gespeichert. Verhalten, Dichte und Reibung wirken auf die native Bewegung;
Porosität wird validiert, aber hier noch nicht für Flüssigkeitstransport
verwendet.

Bei `step_physics` berechnet `MaterialWorld` zuerst Bewegung, dann Wärme
und Kontaktreaktionen. `step` lässt die Bewegung aus. Eine Regel
nennt Zielmaterial, kardinal angrenzendes Material, optionale Feldbedingungen,
Wartezeit und Ergebnis. Die Wartezeit zählt nur unterbrechungsfreien Kontakt,
bei gleicher Position und erfüllten Bedingungen. Pro Ziel gewinnt die
höchste Priorität; bei Gleichstand die lexikalisch kleinere Regel-ID. Felder
werden gegen die Definition des resultierenden Materials geprüft. Ein
Materialersatz erhält die Temperatur und kompatible Feldwerte, nicht
zwangsläufig Masse oder chemische Energie; dafür bräuchte es ein separates
Reaktionsmodell. `MaterialWorld::thermal_energy_j()` misst die fühlbare
Wärme relativ zur Umgebungstemperatur in Joule. Dieser Wert enthält weder
chemische noch latente Energie und Änderungen durch Ersatz oder Masseneingriffe
sind keine bilanzierten Wärmeflüsse.

```sh
cargo test -p sand-engine --test material_v2 --locked
```

Der v2-Katalog ist ein opt-in Bibliotheksvertrag, den der v2-Fensterhost
mit einem separaten Materialmod nutzt. Der alte Host und die alten
Spielstände bleiben unabhängig.

## Native Zellbewegung mit Geschwindigkeit

Ein JSON-Paket kann für `MaterialWorld` ein optionales Bewegungsmodell aktivieren:

```json
{
  "motion": {
    "gravityMPerS2": 9.81,
    "dragPerSecond": 0.6,
    "maxCellsPerTick": 2
  }
}
```

Ohne diesen Abschnitt bleiben die bisherigen Bewegungsregeln aktiv.
Mit ihm integriert die Engine vertikale Geschwindigkeit pro fester
Zeitstufe, übernimmt Restwege unterhalb einer Zellkante und prüft jeden
durchquerten Zellplatz einzeln. Die Zellkante folgt aus
`cellVolumeM3`; `tickSeconds` ist der feste Zeitschritt. Die
Geschwindigkeit in m/s (positiv nach unten) lässt sich optional mit
`vertical_velocity_m_per_s(x, y)` auslesen. Ein blockierter Weg stoppt
den vertikalen Impuls; danach kann die Zelle gemäß der gemeinsamen
Kontaktreibung abrutschen. Die Voreinstellung des Atmosphärenfelds ist
`ambientDensityKgPerM3 = 1.225`. Ein dichteres Gas sinkt, ein leichteres
steigt. Körner und Flüssigkeit fallen unter Schwerkraft; feste Zellen
bleiben liegen.

Ein Kontakt kann ohne Skript nur die Eigenschaften einer Zelle ändern:

```json
{
  "id": "core:breakdown",
  "on": "contact",
  "target": "core:stone",
  "neighbor": "core:hot",
  "when": {"core:temperatureC": {"min": 800}},
  "afterSeconds": 0.5,
  "result": {"setMotion": {"phase": "gas", "densityKgPerM3": 0.6, "friction": 0.05}}
}
```

Das ist eine Beispielregel, keine reale Stoffumwandlung bei 800 °C.
Die Regel verändert zunächst nur Zellwerte, nicht den Rasterplatz oder
die Element-ID. Erst der nächste Bewegungsschritt setzt die neuen Werte
um. Mit `pixelEdits: ["phase", "massKg"]` darf ein Core-Rhai-Handler
dieselben Materialwerte vorschlagen, aber keine Koordinaten setzen. Die
Masse bleibt positiv; Dichte und Masse sind über das feste Zellvolumen
verbunden. Eine deklarierte Änderung von Masse oder Phase bilanziert
keine chemischen Reaktionsprodukte. Für andere Farbe, Licht oder
thermische Leitfähigkeit kann eine Regel weiterhin den Materialtyp
ersetzen.

Die Grenzen sind 0–50 für Schwerkraft in m/s² und Dämpfung in 1/s sowie
1–4 benachbarte Traversal-Schritte pro Zelle und Tick. Die geordnete
Auflösung ist zellbasiert, ohne Druckfeld, vollständige Impulsübertragung
oder GPU-Solver. Der Motion-Pass ruft keine Skripte auf; dessen Kosten
sind dennoch nicht automatisch geringer als beim alten Modell.
Framerate oder Hardwarebeschleunigung sind damit nicht nachgewiesen.

## Experimentelles elektrisches Netzwerk

`ElectricalNetwork` modelliert endliche Kondensatoren und passive Widerstände
mit Ladung in Coulomb, Spannung in Volt und Energie in Joule. `connect_breakdown`
aktiviert eine Verbindung bei ausreichender Spannungsdifferenz für den aktuellen
Tick. Die Energiedifferenz wird als kumulierte Wärme erfasst. Die gemeinsame
Zeitschrittbegrenzung verhindert Überschwingen, verlangsamt aber alle Verbindungen,
wenn ein einzelner Widerstand sehr klein ist. Das ist eine Spielnäherung.

Das Netzwerk ist noch nicht mit Materialzellen, räumlichen elektrischen Feldern,
Plasma, Wolken, Vulkan oder Wetter verbunden. `step_with_heat` liefert
Verbindungswärme, die ein Aufrufer über `add_thermal_energy_j` in Zellen
eintragen kann. `step_into_material` nimmt eine explizite Zuordnung von
Knoten zu Zellen entgegen und bucht die Wärme je zur Hälfte auf die beiden
Endpunkte. Netzwerk und alle betroffenen Zellen werden nur bei Erfolg gemeinsam
geändert. Dazu wird das Netzwerk vorerst pro Tick kopiert. Die Schwellenspannung ist kein räumliches
Durchschlagsfeld. Ohne diese Kopplungen entsteht noch kein Blitz.

```sh
cargo test --locked -p sand-engine --test electricity
```
