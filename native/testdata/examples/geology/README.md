# Geologie 1 · eine Welt aus Regeln

Kopiere genau ein Dateipaar aus Karst oder Schiefer nach SandclockHome/modules. Das Manifest aktiviert die Geologie zusätzlich zum vorhandenen Weltpaket. Zum Wechsel beide Dateien gemeinsam ersetzen. Ohne das Paar arbeitet die 0.7-Landschaft weiter. Für eine andere Geologie einen eigenen Spielstand verwenden.

Die Einheiten sind Weltpixel in der 1280 × 400 großen Ansicht. y wächst nach unten. Die Zahlen sind Größen und Abstände. Es gibt keine Liste von Gipfelpositionen, Höhlen oder fertigen Zellen.

| Gruppe | Bedeutung |
|---|---|
| relief | valley_y ist die mittlere Talhöhe, ridge_spacing der mittlere Gipfelabstand, peak_height die Reliefhöhe, altitude_gain der Anteil der großräumigen Höhe. pass_width lässt zwischen Hängen Platz. roughness formt Nebengrate. transition mischt lineare und abgerundete Flanken in Prozent. |
| strata | Die Abfolge aus Dicke und RGB-Farbe wiederholt sich in gefaltetem, festem Fels. |
| caves | spacing, radius und height bestimmen Abstände, Halbausdehnung und Höhe der Kammern. tunnel_height öffnet Verbindungen. entrance_width und entrance_every steuern Oberflächenzugänge je Gruppe von Gipfelabständen. connector_every verbindet beide Ebenen in Gruppen von Kammerabständen. lower_offset ist der Abstand zur tieferen Ebene. wet_bonus vergrößert Hohlräume in feuchten Regionen. |
| sediment | surface_depth und floor_depth begrenzen die Mächtigkeit loser Schichten. material muss ein körniges Material aus der geladenen Welt sein. |
| water | spring_depth und pool_depth bestimmen endliche Startwasservorräte am Einlass und in Senken. erosion_percent bezeichnet die Chance, dass fallendes Wasser ein freiliegendes, seitlich angrenzendes Uferkorn mitnimmt. Null deaktiviert diesen Transport. |

Das Schema beschreibt den zulässigen JSON-Aufbau. Zusätzlich prüft die Engine die Materialreferenz und die Geometrie im Zusammenhang. Der Seed, globale Koordinaten und die kontinuierlichen Klimafelder bestimmen die konkrete Landschaft bei der Erzeugung.

## Start aus dem Quellordner native

    cp -R SandclockHome MeineWelt
    cp examples/geology/Karst/*.json MeineWelt/modules/
    cargo run --release --locked -- --offline --home MeineWelt --check
    cargo run --release --locked -- --offline --home MeineWelt --drift

Die fertigen Pakete enthalten Karst schon in SandclockHome und Schiefer als zweites Home. Ohne Geologiemodul bleibt der bisherige Generator verfügbar. Die neue Version erkennt nur SC8-Spielstände. SC7-Dateien bitte mit 0.7 öffnen.

Die Kamera fährt bei --frames --survey ohne --drift für eine Vergleichsstrecke jeden Frame einen Pixel weiter. Der normale Start bleibt langsam. Gezählt werden im Diagnoseprotokoll alle Wasserzellen ab Zeile 320 einschließlich des beweglichen Randpuffers, die kumulierten Uferbewegungen und die momentan aktiven Kacheln. Bei der Fahrt kommen neue Zellen hinzu und alte verlassen das Fenster. Für eine geschlossene Massenbilanz dient der Test landslide bei fester Kamera.

## Sickerwasser ab 0.9

water.seep_percent (0 bis 100, Standard 0) leitet einen Anteil des aufgenommenen Wassers in den Untergrund ab. water.delay_ticks (5 bis 600, Standard 50) legt die Wartezeit in Simulationsschritten zu 20 ms fest, auf den nächsten Fünferschritt aufgerundet. Pro Spalte kann ein Tropfen unterwegs sein. Ist die Spalte belegt oder fehlt eine freie Höhlendecke, bleibt die Feuchtigkeit im Boden. Die Modellierung fasst den Weg durch Poren als Verzögerung zusammen.
