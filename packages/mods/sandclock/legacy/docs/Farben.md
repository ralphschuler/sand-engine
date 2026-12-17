# Abendlicht als JSON-Erweiterung

Dieses Beispiel ändert Himmel und Wolken, nicht Gelände, Tiere oder den Simulationsschritt.

Starte den Sand Host mit `--home /pfad/zum/sandclock-mod --profile abendlicht --offline`. Die zwei JSON-Dateien unter `profiles/abendlicht/modules/` sind das vollständige Beispiel. Für ein eigenes Profil kopiere diesen Profilordner und passe nur die Farbwerte an.

Das Manifest hilft der Engine, das Paket zu finden. Falls dein Weltmanifest nicht `sandclock.world` heißt, passe dessen ID unter `requires` an. Die Ressource beschreibt ausschließlich die geänderten Farben. Alle übrigen Werte kommen aus `core/world.json` unter `palette`. Dort stehen auch alle erlaubten Namen. Farben sind ganzzahlige RGB-Werte: Schwarz = 0, Weiß = 16777215, z. B. #8050A0 = 8409248. Doppelte und unbekannte Namen, Werte außerhalb des Bereichs und unbekannte Felder führen zu einem verständlichen Startfehler. Ein Modul pro Fähigkeit ist erlaubt. Kein Script, keine URL und kein Schreibzugriff auf die Weltdatei.

Zum Vergleichen starte ohne `--profile abendlicht`. Das Modul wird dennoch auf gültige Daten geprüft. Auf alten Spielständen nicht ausprobieren: 0.10 nutzt SC10; für eine geänderte Palette eine frische Welt oder eine getrennte Spielstandsdatei verwenden.
