# Gemeinsamer Runtime-Tick
1. Sieben 0.11-Referenzläufe erfassen: Welt, Kameradrift, JSON-Replay, Regenbecken, Schauprobe, Materialwerkstatt, Jahreswechsel. Hash und Simulationssummen vergleichen; Zeitmessung ist kein Vergleichskriterium.
2. Wetterauswahl, atmosphärische Providerdaten, saisonale Beleuchtung, Figuren-/Menüstatus und Physikschritt in runtime.rs bündeln. Apps liefern lokale Zeit bzw. feste Referenzzeit; die Kamera bleibt entweder Präsentationszeit (Fenster) oder 20 ms pro Simulationsschritt (Headless).
3. Szenarioregeln als explizite Enum; echte UI-Interaktion und Benchmark-/Testplatzierungen bleiben getrennt. Keine Änderungen an Material-, Landschafts-, Menü- oder Speicherformaten in diesem Schnitt.
4. Wetterpriorität und gemeinsamen Zustand testen, dann alle sieben Baselines und die Testsuite erneut prüfen. Separates Paket ohne Änderung am laufenden 0.11-Fenster.
