# Öffentliche Mods und die Grenzen der Pakete

Stand der Architekturprüfung auf c579b5a (next). main bei d851a41 enthält noch native/.
Die Ordner sind ein guter Anfang. Für eine öffentliche API fehlen vor allem folgende Grenzen.

| Priorität | Befund | Auswirkung und nächster Nachweis |
|---|---|---|
| Hoch | engine/src/material_v2.rs erlaubt neben result auch scriptEvent, outcomes und pixelEdits. app/src/core_scene.rs ruft dafür Rhai während der Kontaktauswertung auf. | Budgets und Skriptfehler können eine Reaktion ändern. Für ein neues Manifestprofil ausschließlich native Regeln zulassen und alte Pakete explizit im Kompatibilitätsmodus öffnen. Identische Material- und Energietraces mit abgeschalteten und fehlerhaften Beobachtern testen. |
| Hoch | app/src/lib.rs startet neben dem generischen Pfad eine eigene Welt mit sand, calendar, weather, art und snapshot. growth.rs importiert Basin und Cell direkt. | Eine neue Mod erbt diese Funktionen nicht automatisch. Zuerst den alten Einstieg hinter einem Legacy-Adapter kapseln. V1-Spielstände und Referenzbilder vor jeder Extraktion vergleichen. |
| Mittel | engine/src/thermal.rs verwaltet Wärme separat vom Materialzustand. Bewegung, Tausch und Ersetzung müssen beide Speicher synchron halten. | Vor weiteren Feldern gemeinsame Tests für Identität, Masse, Energie und Randflüsse ergänzen. |
| Mittel | mods/example platziert feste Partikel. mods/roguelite ist ein Platzhalter. workspace_layout prüft Start und Bildwechsel. | Für interaktive Mods fehlen im Beispiel Werkzeugleiste und Malen. Ein kompletter Eingabetest gehört zur öffentlichen Vorlage. |

## Erste Änderung in diesem Branch

In core/materials.json direkt am Element eintragen.

```json
"observe": {"moved":"grain.move","temperatureChanged":"grain.heat"}
```

In core/mod.json die Funktionen registrieren.

```json
{"version":2,"id":"demo","events":{
  "grain.move":{"file":"scripts/grain.rhai","function":"paint"},
  "grain.heat":{"file":"scripts/grain.rhai","function":"paint"}
}}
```

In core/scripts/grain.rhai steht der Handler.

```rhai
fn paint(e) {
    if e.input.cell.temperatureC > e.input.previousC {
        return #{ "demo:pixel": #{ color: [255, 104, 35] } };
    }
    #{ "demo:pixel": #{ color: [225, 180, 90] } }
}
```

Der Host bindet die Skripte beim Laden und prüft beim Reload erneut alle Namen.
Die Rust-Engine vergleicht Anfang und Ende eines Physikticks derselben Zelle.
Nach Bewegung, Wärme und Kontakt kommt zuerst moved, dann temperatureChanged
(bei jeder numerischen Änderung). Ein Materialwechsel verwirft den alten Vergleich.
input enthält trigger, from als [x,y], previousC und cell mit position, element,
temperatureC, massKg, phase, friction, velocityYMetresPerSecond und fields.
Nur ein einzelner eigener pixel-Eintrag mit drei RGB-Bytes ist gültig.
Die letzte gültige Farbe bleibt bis zur nächsten Änderung oder Ersetzung erhalten.

Die Engine kennt keine Rhai-Laufzeit. Eigene Hosts verwenden step_with_events.
Die Beobachtung kostet bei aktiven Bindungen zwei zusätzliche Durchläufe über
belegte Zellen und einen gespeicherten Vergleich pro abonnierter Zelle.
Maximal 16 Aufrufe je Tick, zusätzlich zum alten Kontaktbudget. Die Auswahl
rotiert nach Position und verwirft Überlast. Daher nur für optionale Effekte
verwenden. Vor einer breiten Freigabe Aufrufzahlen, Ausfälle und Tickzeiten
bei 1 000 und 100 000 Körnern messen und aggregierte Ereignisse anbieten.

## Reihenfolge für die nächsten unabhängigen Änderungen

1. Das native Regelprofil und den Legacy-Adapter einführen. In CI die Abhängigkeitsrichtung App → Engine prüfen und die Engine ohne Fenster, Uhr, Netzwerk oder Rhai bauen. Eine neue Mod muss ausschließlich unter packages/mods hinzufügbar sein.
2. Einen Mod-Einstieg mit API-Version, relativen Pfaden, Abhängigkeiten und minimalen Rechten definieren. Aus denselben Rust-Typen Schema und Editorhilfe erzeugen. Einen Offline-Prüfbefehl mit Dateipfad, Feld und Reparaturhinweis liefern. Beim Reload das ganze Paket vor dem Austausch validieren.
3. Im Beispiel eine aus dem Katalog erzeugte Palette, Pinsel und Radierer bauen. Die App übersetzt Maus und Touch in begrenzte Befehle. Die Engine prüft Rastergrenzen und führt sie am Tickanfang in stabiler Reihenfolge aus. Ein aufgezeichneter Pinselstrich muss headless dasselbe Raster erzeugen.
4. Generische Generatoren extrahieren. Das bisherige interpolierte 1D-Rauschen aus chunks und die Kombination mehrerer Skalen in geology und dunes als Referenz behalten. Gesätes 2D-Rauschen für Höhe und Höhlen, Masken für Temperatur und Feuchte sowie eine begrenzte L-System-Turtle aus growth getrennt testen. Die Mod liefert Biome, Grammatik und Arten. Erst nach Energieprüfungen Feuchte als Masse mit konservativen Flüssen und expliziter Randbilanz ergänzen.
5. Sandclock liefert Ort, Kalender, Himmelsdarstellung und Jahreszeiten. Der Host vermittelt freigegebene Zeit. Roguelite liefert Räume, Waffen und Gegner. Gemeinsame Rust-Bausteine für Sichtlinien, Kollision, Impuls und zerstörbares Terrain erst anhand konkreter Szenen ergänzen. Für jeden Generator feste Seeds und Rasterprüfsummen sichern.

Die Schritte 1–5 sind Folgearbeiten. Der aktuelle Branch führt nur die Beobachter ein.
