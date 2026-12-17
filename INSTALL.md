# Sand Engine installieren

Die Sand Engine besteht aus der Rust-Bibliothek und dem generischen Runner `sand-host`. Die fertigen Downloads enthalten den Runner, keine Sandclock-Mod und keine Spielstände. Zum Starten ist kein Rust, Node.js oder Python nötig.

## 1. Passenden Download auswählen

Die Downloads findest du ohne Anmeldung unter [GitHub Releases](https://github.com/ralphschuler/sand-engine/releases).

| System | Datei endet auf |
| --- | --- |
| macOS, Apple Silicon (M-Serie) | `macos-arm64.dmg` (App) oder `macos-arm64.tar.gz` (Terminal) |
| macOS, Intel | `macos-x64.dmg` (App) oder `macos-x64.tar.gz` (Terminal) |
| Windows 10/11, x64 | `windows-x64.zip` |
| Linux, x86-64 | `linux-x64.tar.gz` |
| Raspberry Pi OS / Linux, 64-Bit-ARM | `linux-arm64.tar.gz` |
| Raspberry Pi OS, 32-Bit auf ARMv7 oder neuer | `linux-armv7.tar.gz` |

Linux-Builds nutzen glibc (Ubuntu 22.04 als Build-Basis; für Raspberry Pi OS Bookworm oder neuer), nicht Alpine/musl. Für ein Fenster braucht man X11 oder XWayland und die X11/XKB-Laufzeitbibliotheken. EGL/GLES2 auf Linux bzw. Metal auf macOS sind für Beschleunigung optional; Windows nutzt die CPU-Darstellung. Der 32-Bit-Download benötigt einen ARMv7-fähigen Pi mit Hard-Float-Userspace; er ist nicht für Pi 1 oder den ursprünglichen Pi Zero (ARMv6). Windows ARM ist nicht enthalten.

Auf Linux hilft `uname -m`. Auf dem Pi zuerst `dpkg --print-architecture` prüfen: `arm64` oder `armhf`.

Neben jedem Archiv liegt `<Dateiname>.sha256`. Zum Prüfen unter Linux `sha256sum -c <Dateiname>.sha256`, unter macOS `shasum -a 256 -c <Dateiname>.sha256`. Unter Windows `Get-FileHash -LiteralPath ".\DATEINAME.zip" -Algorithm SHA256` ausführen und den Wert mit der heruntergeladenen Datei vergleichen.

## 2. macOS-App im Finder installieren

1. Die passende DMG für Apple Silicon oder Intel öffnen.
2. **Sand Engine** auf die Verknüpfung **Applications** ziehen, dann aus **Programme** öffnen.
3. **Open Demo** startet eine mitgelieferte Sandbox. **Choose Mod Folder…** öffnet einen separat entpackten Mod-Ordner, zum Beispiel Sandclock. Beides läuft offline; Mods und Spielstände bleiben außerhalb des App-Pakets.

Die App trägt eine Ad-hoc-Signatur, aber keine Apple-Notarisierung. macOS kann daher den Start eines aus dem Internet geladenen Exemplars blockieren. Für neue Versionen der App-Oberfläche eine neue DMG installieren, statt einzelne Dateien in `Sand Engine.app` auszutauschen.

**Optionale Host-Updates in der App:** `Check for verified host updates before launch` einmal aktivieren. Vor dem Öffnen einer Mod sucht die App nach einer neueren stabilen Host-Version. Sie prüft die Ed25519-Signatur des Release-Manifests, die Mac-Architektur und die Prüfsumme. Der Cache in `~/Library/Application Support/Sand Engine Verified Host` enthält nur signierte Daten, keinen dauerhaft ausführbaren Host. Bei einer späteren Nutzung prüft die App den Cache erneut. Ist kein passender verifizierter Host verfügbar, läuft der mitgelieferte Host weiter. Ohne Häkchen gibt es keine Update-Anfragen und die App verwendet immer den mitgelieferten Offline-Host. Mod-Ordner, Spielstände und das versiegelte App-Paket werden vom Updater nicht geändert.

## Portable Archive entpacken und im Terminal starten

Archiv entpacken und im entpackten Ordner ein Terminal öffnen. Die [Sandclock-Mod](packages/mods/sandclock/README.md) separat beziehen: Die v1-Daten liegen im Ordner `packages/mods/sandclock/legacy`. Für ältere Versionen gilt weiterhin der [bisherige Mod-Download](https://github.com/ralphschuler/sandclock-mod). Als Mod-Pfad den Ordner angeben, der `mod.json` und `core/` enthält. Eine Mod, die ein Update des Hosts benötigt, kann mit einem älteren Release inkompatibel sein.

macOS / Linux:

```sh
./sand-host --version
./sand-host --home "/Pfad/zur/sandclock-mod" --offline --check
./sand-host --home "/Pfad/zur/sandclock-mod" --offline
```

Windows (PowerShell):

```powershell
.\sand-host.exe --version
.\sand-host.exe --home "C:\Pfad\sandclock-mod" --offline --check
.\sand-host.exe --home "C:\Pfad\sandclock-mod" --offline
```

Der Host ohne Mod zeigt ein leeres Fenster. `--offline` benötigt keinen Internetzugriff. Wenn die Grafikbeschleunigung Probleme macht, zusätzlich `--cpu` verwenden. Die tar.gz- und ZIP-Downloads sind portable Archive. Falls das Betriebssystem einen Unbekannt-Hinweis zeigt, zuerst Herkunft und Prüfsumme prüfen.

## Optionale automatische Host-Updates für portable Archive

Der normale Start mit `sand-host` bleibt offline und ändert die Installation nicht. Wenn du automatisch vor jedem Start auf eine neue stabile Version prüfen möchtest, starte stattdessen so:

```sh
./sand-update --auto -- --home "/Pfad/zur/sandclock-mod" --offline
```

Unter Windows (PowerShell):

```powershell
.\sand-update.exe --auto -- --home "C:\Pfad\sandclock-mod" --offline
```

Das `--offline` nach dem Trenner gilt für den Host und seine Mod. Der Updater selbst braucht GitHub-Zugriff und `curl`. `sand-update --check` prüft nur; `sand-update` ohne Parameter aktualisiert einmal ohne den Host zu starten. Ohne gültig signierten Download oder bei einem Netzwerkfehler startet `--auto` die vorhandene Version. Der Updater braucht Schreibrecht im entpackten Ordner und ändert weder JSON-Mods noch Spielstände. Unter Windows muss der alte Host vor dem Update geschlossen sein.

Nach einem erfolgreichen Update bleibt `sand-host.previous` (Windows: `sand-host.previous.exe`) erhalten. Bei einem Fehler in der neuen Version Host schließen, die Sicherung zurück zu `sand-host` bzw. `sand-host.exe` kopieren und den normalen Start ohne `sand-update` verwenden. Der Updater selbst stammt aus dem installierten Release-Archiv; bei einem Vertrauensschlüsselwechsel das neue Archiv manuell beziehen.

## Engine als Rust-Bibliothek verwenden

Die Bibliothek wird nicht auf crates.io veröffentlicht. Ein Rust-Projekt kann sie direkt an einen veröffentlichten Git-Tag binden:

```toml
[dependencies]
sand-engine = { git = "https://github.com/ralphschuler/sand-engine.git", tag = "vX.Y.Z" }
```

`vX.Y.Z` durch den gewünschten Release-Tag ersetzen. [API-Übersicht und Beispiel](packages/engine/README.md).

## Releases für Maintainer

1. Version von `sand-host` in `packages/app/Cargo.toml` und `Cargo.lock` per PR aktualisieren und nach `main` mergen.
2. Unter **Actions → Sand Engine packages → Run workflow** lässt sich die komplette Matrix vorab bauen und aus den Run-Artifacts laden. Dieser Lauf veröffentlicht nichts. PRs prüfen Linux x64, Windows x64 und die Apple-Silicon-DMG. Die Vollmatrix baut auch die Intel-DMG.
3. Ein Tag wie `v0.14.0` auf dem freigegebenen `main`-Commit stößt den Release an. Der Tag muss exakt zur Host-Version passen. GitHub veröffentlicht erst, wenn alle Ziele gebaut, paketiert und die Checksummen geprüft wurden.

Die Paketprüfung startet den entpackten Host, validiert eine JSON-Testmod und rendert offline ein Bild. ARMv7 läuft dabei in QEMU; eine echte Raspberry-Pi-GPU oder Touch-Hardware wird in der CI nicht getestet.

### Signierte Updates für Maintainer

Das normale Release funktioniert auch ohne Update-Schlüssel. Damit installierte Updater neue Hosts akzeptieren, benötigt der Workflow die Repository-Variable `SAND_ENGINE_UPDATE_PUBKEY_HEX` (32 Byte roher Ed25519-Public-Key, 64 kleingeschriebene Hexzeichen) und das GitHub-Environment `sand-engine-release` mit `SAND_ENGINE_UPDATE_PRIVATE_KEY_PEM` als geschütztem Secret (PKCS#8-PEM, Ed25519). Das Environment für Release-Tags beschränken. Die öffentliche Hälfte wird beim Bauen fest eingebettet; der private Schlüssel ist nur im Signaturschritt des Release-Jobs verfügbar. Bei einer gesetzten Variable, aber fehlendem oder falschem Secret, scheitert der Release vor Veröffentlichung.

Die CI signiert ein Manifest mit Version, Produktkennung, Zielplattform, Größe und SHA-256 für jedes Update-Programm. Der Updater akzeptiert nur neuere stabile Releases aus diesem Repository, prüft die Signatur vor dem Download und die Binärdatei vor dem Austausch. Normale Downloads und die Rust-Bibliothek benötigen keinen Schlüssel. Bei einem Schlüsselwechsel müssen Nutzer aus dem neuen Archiv starten; alte Updater vertrauen dem neuen Schlüssel nicht automatisch.
