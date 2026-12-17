# Sandclock

Diese Inhalte laufen im gemeinsamen Sand Host. Zwei unveränderte Mod-Formate, keine automatische Konvertierung:

- [`legacy/`](legacy/README.md): die bisherige V1-Welt mit Wetter, Pflanzen und Menüs. Importiert aus `ralphschuler/sandclock-mod@0b0a221ca2270f6ecdab1fc82264cf983e1ce889`. Den alten Ordner und bestehende Spielstände nicht überschreiben.
- `sky/`: der eigenständige V2-Himmel (1280 × 400) aus `ralphschuler/sandclock-mod@beff1ce58a8e711fac141d8741a864c2b9ce5a14`. Der Host und der Mod werden innerhalb desselben Workspaces getestet; kein externer Engine-Pin oder zweiter Checkout nötig. Bestehende V1-Spielstände werden hier nicht geladen.

## Starten

Vom Repo-Hauptordner aus:

```sh
cargo build --locked -p sand-host --bin sand-host
./target/debug/sand-host --home packages/mods/sandclock/legacy --offline --check
./target/debug/sand-host --home packages/mods/sandclock/legacy --offline
./target/debug/sand-host --mod-window packages/mods/sandclock/sky
./target/debug/sand-host --mod-event packages/mods/sandclock/sky runtime.update '{}' --at-unix 1797649200
```

## Aufbau und Grenzen

- In `sky/settings.json` kannst du Standort (geografischer Breitengrad und östlicher Längengrad), Farbpalette, Horizont und Umgebungslicht ändern. Der Standard ist ungefähr Erkner, keine genaue Adresse. `scene.json` beschreibt die Anzeige; `scripts/sky.rhai` berechnet die Positionen. Der Mod benutzt den allgemeinen Lebenszyklus-Hook `runtime.update` ohne Uhrzeit-Payload und liest bei Bedarf mit `unix_seconds()` UTC-Sekunden. In `mod.json` deklariert er dafür nur `time.read`. Datum, Koordinaten und sämtliche Himmelslogik bleiben im Mod; eine lokale Zeitumstellung ändert die Simulation nicht. Eine Uhrenanzeige ist noch nicht enthalten.
- Sonnen- und Mondposition entstehen aus Umlaufbahnen statt aus einem Tages-Timer. Dämmerung wird aus der Sonnenhöhe abgeleitet. Sichtbarkeit und beleuchteter Mondanteil werden getrennt berechnet; der Mond kann zeitweise tagsüber sichtbar sein.
- Der Mond wird topozentrisch angenähert (Beobachter auf kugelförmiger Erde). Die Scheiben verwenden das goldene V1-Pigment `#FFEFA8`, den V1-Radius von 42 Pixeln und dessen Zwei-Kreis-Silhouette. Der Ausschnitt wird dem berechneten beleuchteten Flächenanteil angepasst und an der Richtung zur Sonne ausgerichtet. Das ist Pixelgrafik, keine präzise Darstellung des Mondreliefs. Die Zustandswerte sind davon unabhängig. Kein Ersatz für eine Ephemeride, keine Vorhersage von Finsternissen und noch kein lokaler Geländehorizont. Der Script-Zeitraum ist 2000–2099.
- Kein Netzwerk, Wetter oder Spielstand erforderlich. Wetter bleibt der nächste unabhängige Mod-Baustein. Für die spätere Welt kann das Umgebungslicht über die gleiche Szenenbindung mit einem separaten Material-Core verwendet werden.

## Prüfen

`python3 packages/mods/sandclock/checks/sky.py <sand-host> packages/mods/sandclock/sky` testet die Eckpunkte über den gleichen `runtime.update`-Hook wie das Fenster. `--at-unix` kontrolliert nur den Host-Zeitgeber für reproduzierbare Tests, nicht die Ereignisdaten. CI führt zusätzlich den alten Daten-Mod im Offline-Check aus und vergleicht feste 1280 × 400-Frames mit dem echten Host.

Grundlagen und Referenzen: [Schlyters niedrig aufgelöste Orbitalberechnung](https://www.stjarnhimlen.se/comp/ppcomp.html), [NOAA-Konvention zum Sonnenaufgang](https://gml.noaa.gov/grad/solcalc/calcdetails.html), [US Naval Observatory: Mondphasen 2026](https://aa.usno.navy.mil/api/moon/phases/year?year=2026) und [Erkner: saisonale Tageslicht-Referenzen](https://weatherspark.com/s/75971/3/Average-Winter-Weather-in-Erkner-Brandenburg-Germany). Die Tests am Horizont prüfen Zeitfenster statt einzelner Minuten.


### Woher kommen die aktuellen Daten?

Die aus Rhai gelesene UTC-Systemzeit plus die ungefähren Ortskoordinaten reichen für
den laufenden Himmel. Beleuchteter Anteil, Phasenname und Entfernung in km sind
geozentrische Näherungen und nicht vom Beobachterstandort abhängig. Azimut,
Höhe und Horizontsichtbarkeit variieren mit Standort und Zeit. Der
Phasenname ist eine Klassifizierung, kein exakter Zeitpunkt für einen
Phasenwechsel. Der Mod kann nicht auf das Netzwerk zugreifen.

Zum unabhängigen Nachschlagen gibt es [USNO Sun and Moon Data for One Day](https://aa.usno.navy.mil/data/api)
(Tageswerte, Auf-/Untergang und Beleuchtung am Ortsmittag) und
[JPL Horizons](https://ssd.jpl.nasa.gov/horizons/manual.html)
(Beobachter-Ephemeriden für konkrete Zeitpunkte). Diese sind keine Laufzeitabhängigkeiten.
Die V1-Form entstammt dem vorhandenen [Renderer](https://github.com/ralphschuler/sand-engine/blob/90ffb9c725d91adc0fc4b48e6c146194adbf547c/native/src/dunes.rs)
und der Palette des bestehenden Mods. Die Form und Berechnung sind Mod-Code, keine Logik der Engine.
