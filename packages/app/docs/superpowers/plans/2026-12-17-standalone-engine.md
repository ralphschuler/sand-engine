# Sandengine und Sandclock
- Physikkern: Zellen, Materialien, Bewegung, Kontakt, Wärme, Wachkacheln und deterministische Zufallsquelle. Er erhält Eingaben als Daten, besitzt keine Uhr, keinen Wetterdienst und kein Fenster.
- Sandclock: Weltgenerierung, Ökosystem, Eingaben, Rendering und Zeit. Die App reicht ihr bestehendes Zellraster an dieselbe Bibliothek; es gibt keinen zweiten Algorithmus.
- Eine eingebettete Anwendung kann nur `sand-engine` installieren und ein Raster aus JSON-Materialdaten schrittweise fortschreiben. Das standalone Raster prüft Grenzen beim Einfügen.
- Abnahme: Engine allein testen und Dependency-Tree prüfen. In der App dieselben neun Abläufe gegen 0.12 vergleichen. Alte SC10-Struktur nicht verändern; keine neue Kompatibilitätszusage ohne Originaltests.
- Zweiter Schnitt: unabhängige Pakete über qualifizierte Materialnamen und feste, geprüfte Slotabbildungen. Die bestehende numerische JSON-Schnittstelle dafür nicht still umdeuten.
