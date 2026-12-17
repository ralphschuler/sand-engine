# Materialwerkstatt (JSON)
Das Modul ergänzt 16 Materialien und zehn Reaktionsregeln. Es definiert außerdem sechs kleine Versuchswannen als JSON-Rechtecke. Sand und Wasser verhalten sich wie im normalen Spiel. Das ist Pixelphysik, keine chemische Simulation.

- `materials.plugin.json`: Manifest mit Abhängigkeit von `sandclock.world`.
- `materials.json`: IDs, RGB-Paletten, Gewichtsklassen, Verhalten, Kontakt und Wärmeschwellen.
- `menu.json`: Beispielmenü mit MIX für Touch und Maus. Wasser und Feuer findest du weiterhin unter TOOLS.

Für ein eigenes Profil kopiere zunächst SandclockHome. Kopiere Manifest und materials.json in `modules/`. Für die Touch-Auswahl ersetze `core/main.json` in dieser Kopie mit menu.json. Prüfe mit `./Sandclock --home MeinProfil --offline --check`. `--material-lab --offline` füllt die sechs Wannen im separaten, nicht speichernden Demo-Modus. Bei normalem Start erscheint keine Wanne.

**Wannen, von links:** Salz mit Wasser, Kupfer mit Wasser, Gips mit Wasser, Silika mit Wärme, Holzspäne mit Wärme, Schnee mit Wärme. Dazu gibt es Zellstoff → nasser Zellstoff → Papier → Asche und Ton → Keramik. Niedrige und hohe Wärme sind Spielwerte, keine Temperaturen. Das Dampfmaterial ist rein visuell und wird nicht zu Wasser zurückgerechnet.

Die Engine akzeptiert derzeit maximal 32 Materialien und 64 Reaktionen pro Welt. IDs des Core bleiben stabil, Erweiterungen hängen ihre IDs an. Reaktionsfelder sind entweder Kontakt oder Wärme; Kontakte können eine Dauer und einen Rückgang bei Trockenheit haben. Doppelte Trigger, ungültige IDs und außerhalb der Szene liegende Objekte werden abgewiesen. Bitte nur mit frischem Testspielstand ausprobieren.
