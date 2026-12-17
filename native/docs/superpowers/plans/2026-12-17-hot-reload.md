# Automatisches Nachladen installierter JSON-Mods
Watcher im Host, nicht in der Physikbibliothek. Er beobachtet ausschließlich das aktive Mod-Verzeichnis und den ausgewählten Profil-Overlay. Ein Kandidat muss zwei Messungen unverändert bleiben, wird im Hintergrund vollständig geprüft und erst dann im Simulationsfenster aktiviert. Bei fehlerhafter oder noch nicht fertig geschriebener JSON bleibt der letzte Stand aktiv.

Kompatible Änderungen lassen bestehende Zellen stehen. Unveränderte Basis-Slots und Materialeigenschaften bleiben Voraussetzung; neu angehängte Stoffe und Reaktionen können im bestehenden Raster aktiviert werden. Inkompatible Gelände-/Slot-Änderungen erzeugen eine neue Welt derselben Seed-Vorgabe. Auf der Disc gespeicherte Spielstände, Benchmark-/Sondermodi und --no-reload sind vom Watcher ausgenommen. JSON ändert keine Netzwerkberechtigung.

Test: Test-Mod editieren, unvollständiges JSON ablehnen, Palette im bestehenden Raster laden, Geometrie-Änderung getrennt prüfen, stateless Headless-Baseline unverändert. Bereitstellung im privaten Repo ohne Merge.
