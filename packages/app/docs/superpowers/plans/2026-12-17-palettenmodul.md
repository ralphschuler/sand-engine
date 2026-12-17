# Sandclock: JSON-Farbmodule
Die Engine behält die physikalischen Regeln. Ein optionales, versioniertes Farbmodul überschreibt nur benannte RGB-Farben einer bestehenden Welt. Es gehört neben Pflanzen und Wetter in modules/, verändert world.json nicht und führt keinen Code aus.
1. tests/home.rs: Headless-Vergleich für gleiche Welt mit und ohne Modul, deterministische Wiederholung und ungültige Pakete.
2. src/packages.rs: Eine deklarative Palette-Capability; strikt validierte partielle Farbwerte, danach Anwendung auf das bereits geladene Weltpaket. Quelldatei in Fehlermeldungen.
3. Beispiel, Anleitung und frische vollständige Tests. Separater Mac-Build, kein Austausch laufender Versionen oder vorhandener Spielstände.
