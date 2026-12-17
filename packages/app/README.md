# Sand Host

`sand-host` ist ein generischer Runner für JSON-Mods; nicht Teil der Physikbibliothek. Er bindet das bereits vorhandene Raster ohne Kopie an `sand-engine` an. App-Tests benutzen eingefrorene Daten unter `testdata/`; im laufenden Host wird kein Spielinhalt daraus geladen.

Alle folgenden Befehle laufen vom Repo-Hauptordner aus.

```sh
cargo build --locked --release -p sand-host --bin sand-host
./target/release/sand-host --home /path/to/sandclock-mod --offline --check
./target/release/sand-host --home /path/to/sandclock-mod --profile materialwerkstatt --material-lab --offline
```

Ohne JSON startet ein leerer schwarzer Bildschirm. Standalone-Engine und Offline-Beispiel: [Engine-API](../engine/README.md). Downloads für macOS, Windows, Linux und Raspberry Pi: [Installation](../../INSTALL.md). Der Mac-Host nutzt optional Metal. Linux-Fenster benötigen X11/XWayland, GPU-Beschleunigung braucht EGL/GLES2. Windows verwendet die CPU-Darstellung.

## Mod-Struktur

- `mod.json`: versionierte Metadaten und Fenstertitel. Optional für lose Experimente.
- `core/`: Weltmanifest, JSON-Touchmenü, optional Inputs und Zeitsimulation.
- `modules/`: optionale Inhalte und ihre `*.plugin.json`-Manifeste.
- `profiles/<name>/{core,modules}/`: JSON-Ergänzungen oder gleichnamige Überschreibungen. Die Basis wird nicht geschrieben. Fehlende Dateien fallen auf die Basis zurück. Ungültige Dateien werden nicht übersprungen.
- Mod-Daten sind ausschließlich deklarativ. Kein Modul lädt Programme, dynamische Bibliotheken oder beliebige URLs. Ein Wetterprovider gehört zum Host und braucht ausdrückliche Laufzeitkonfiguration. `--offline` funktioniert ohne Netzwerk.

`--headless --cpu` ist reproduzierbar und startet kein Fenster. `--frames` schreibt BGR0-Frames, `--still` beschränkt auf ein Bild. Die Materialwerkstatt ist ein expliziter Modus und speichert nicht. Ein normaler Start schreibt nur dann einen SC10-Spielstand, wenn der Nutzer `SANDCLOCK_WORLD` ausdrücklich setzt. Nach Änderungen an Materialzuordnung oder Profilen frische Spielstände verwenden.

Die Bibliothek unterstützt namensbasierte Paketverlinkung und die Prüfung einer Slot-Tabelle. Der Host verwendet für sein bisheriges Weltformat weiterhin die vorhandenen numerischen IDs; dieser Vertrag wird nicht still umgedeutet.

[Architektur](ARCHITEKTUR.md) · [Testdaten](testdata/README.md)

## Automatic mod reload

In an ordinary window with an installed mod, the host watches the active `core/`, `modules/`, `mod.json` and selected profile. Save JSON as usual. Two unchanged scans are required (normally about one second in total); the host validates the complete change on a worker thread and applies it at a tick boundary. A partial write or invalid rule logs an error and leaves the previous working mod active. No scripts, assets outside those directories, saved state or other profiles are watched.

Color, menu and compatible material additions keep the active grid. Changes to existing material physics, terrain/seed, or the active material-lab setup rebuild the temporary world. Changed compatible reaction rules reset accumulated contact time. Existing model time is preserved unless the session's configured time changes. The watcher is off for startup without a mod, headless/benchmark/legacy modes and any run configured with a persistent world snapshot. Use `--no-reload` to opt out of reloading. An offline run never enables live weather on reload.

## Script mods v2: headless preview

A mod can map event names to its own Rhai handlers in [`mod.json`](examples/script-mod-v2/mod.json).
The host only reads declared scripts under `scripts/`, rejects symlinks,
and supplies an event name and JSON input. A handler returns a map of
proposed changes in its own namespace. It cannot change engine state or
call OS functions directly. The preview prints these proposals without
writing state, rendering a window or doing network I/O.

```sh
cargo run --locked -p sand-host --bin sand-host -- \
  --mod-event packages/app/examples/script-mod-v2 menu.action '{"label":"Sand"}'
```

With a stateful host integration, only the caller may decide which proposals
to apply. `ScriptMod::try_reload` builds an entire candidate before swapping
and rejects mod identity changes. A syntax or path error retains the active
package. A runtime error creates no proposals. Compilation/execution,
collection and input/output limits bound this interface; module imports and unrestricted access to system time are not available. The narrow opt-in `time.read` capability is described below. The v1 graphical host still uses its own data format.

For the opt-in v2 preview window:
```sh
cargo run --locked -p sand-host --bin sand-host -- \
  --mod-window packages/app/examples/script-mod-v2
```
`scene.json` maps mod keys to typed scene parameters. Mouse and touch activate
JSON-defined buttons. The window delivers `runtime.update` on startup and then
once per second to subscribed mods, with an empty `event.input` object.
Missed intervals are not replayed. A mod that subscribes only to the legacy
`clock.changed` continues to receive `event.input.unixSeconds` for compatibility;
that legacy event is not sent to a mod with a `runtime.update` handler.
The preview also checks the active manifest, scene and declared scripts in the background. Two stable observations are required before trying a reload. R forces a reload; invalid candidates leave the prior scene active. This preview does not load
the previous v1 world, saves, climate or menus.

A v2 manifest can opt in with `"capabilities": ["time.read"]`. Only opted-in
packages can call Rhai's `unix_seconds()`, which returns a signed UTC integer
representing seconds since 1970-01-01. Every call within one dispatch sees the
same instant. Unknown capability names are rejected. The host does not provide
time zones, location, a calendar or astronomy; interpretation belongs in mods.
For reproducible headless fixtures, append `--at-unix SECONDS` after the event
or its optional JSON object. The override supplies just the read-only capability
and never adds a timestamp to `event.input`. Core contact packages cannot
request `time.read`; contact outcomes remain reproducible from simulation inputs.

A mod can point to a separate relative JSON `settings` file from `mod.json`. Its values arrive as `event.settings` and are reloaded with the package. Rhai does not open that file itself.

### Combine a UI-free Core with a lighting mod

```sh
cargo run --locked -p sand-host --bin sand-host -- \
  --mod-window packages/app/examples/script-mod-v2 --core packages/app/examples/core-materials-v2
```

The Core folder contains only `materials.json`: density, friction, heat,
optics, custom cell fields and contact rules. The scene mod owns `world.json`
(initial cells), the camera-sized scene, settings and Rhai handlers. Its UI
knows no material rules. Rust determines gravity, buoyancy, lateral slip,
heat, contact reactions, emissive lighting and line-of-sight shadows. In the
example, EVENING changes the ambient lighting through a mod-owned binding;
the lantern continues to light adjacent cells and the wall still casts a
shadow. The example's clock animation is only a demonstration, not ephemeris.

The v2 cellular solver is bounded and deterministic at a fixed timestep.
Effective density and a uniform cell volume determine mass; buoyancy uses
the configured ambient density. Granules can displace lighter fluids and
friction reduces lateral slip. This is not a continuous gas/rigid-body
solver; there is no pressure, spectral reflection, or full fluid turbulence.
The v1 window and existing save files are unaffected. Hot reload in this
preview applies to the scene mod and its scripts/settings, not the live core
material grid.


### Core contact scripts (v2)

Most reactions need only JSON: give a contact rule a `result`, optionally
conditioned on a cell field. If the choice itself needs code, use
`scriptEvent` and named `outcomes` **instead of** `result`:

```json
{
  "id": "core:change",
  "on": "contact",
  "target": "core:raw",
  "neighbor": "core:activator",
  "afterSeconds": 0.1,
  "scriptEvent": "contact.change",
  "outcomes": {
    "warm": {"replaceTargetWith": "core:warm"},
    "hot": {"replaceTargetWith": "core:hot"}
  }
}
```

The **Core** folder, not the scene, binds this event in its own optional
`mod.json` (version 2, ID `material-demo` in this example; `core` is reserved):

```json
{"version":2,"id":"material-demo","events":{
  "contact.change":{"file":"scripts/contact.rhai","function":"choose"}
}}
```

```rhai
fn choose(event) {
    let temperature = event.input.neighbor.temperatureC;
    if temperature >= 50.0 { #{ "material-demo:outcome": "hot" } }
    else if temperature >= 30.0 { #{ "material-demo:outcome": "warm" } }
    else { #{} }
}
```

The input contains the rule ID, completed exposure time in seconds, and a
read-only snapshot of both cells (coordinates, material ID, °C and typed
fields). Return exactly one `<core-mod-id>:outcome` string naming a declared
outcome, or an empty map to decline. The engine validates all outcomes at
load, keeps motion and heat in Rust, and applies at most one reaction per
target with the existing priority/ID order. Invalid output, unknown labels
and runtime script failures do not mutate a cell. A missing handler is a
load error. The scheduler evaluates at most 16 scripted contacts per tick,
rotating through candidates under load; ordinary JSON reactions do not
consume that budget. Core material definitions and reaction rules are loaded at startup. The
separate Core script manifest, its settings and its declared scripts reload
when stable (usually within a second). In the v2 window, R also reloads them.
Invalid edits, removing a handler still used by a rule or changing the active
Core ID keep the previous scripts and the current world. New scripts affect
future contacts; they do not replay old reactions or reset cells. To edit
material definitions or contact rules in JSON, restart the v2 preview.


A scripted rule may also list `"pixelEdits": ["color", "massKg", "friction", "fields"]`
(or any subset). Use the same handler protocol, returning a single
`<core-mod-id>:pixel` map instead of the simple outcome string:

```rhai
#{ "material-demo:pixel": #{
    color: [18, 52, 86],
    massKg: 0.000003,
    friction: 0.2
} }
```

All keys are optional; include `outcome` in the same map to select a
declared material/field outcome and edit the resulting cell. A rule with
only pixel edits does not need named outcomes. RGB components are integers
0–255 and are shaded by normal lighting. Friction must be 0–1. Mass in kg
is divided by the fixed cell volume and the resulting density must be
0.01–100,000 kg/m³; it affects displacement/buoyancy and heat capacity.
Changing mass keeps the current temperature at the instant of the change
(as if material were added or removed at the cell's temperature). The
`fields` map only accepts fields declared on the resulting material, with
their original types and bounds. If any part is undeclared or invalid,
the entire proposal is rejected. Changes affect only the target cell and
travel with it. Changing material type resets its prior RGB and physical
overrides before applying the new proposal. These rules do not change
every other pixel of a material and do not give scripts direct world access.

## Vulkan-Labor

Aus dem Workspace auf macOS mit Homebrew starten. Vulkan läuft über MoltenVK.
Unter Linux mit Vulkan-Treiber die beiden Umgebungsvariablen und brew weglassen.

```sh
brew install molten-vk vulkan-loader
cargo build --locked -p sand-host --features gpu-lab --example heat_gpu
DYLD_LIBRARY_PATH="$(brew --prefix)/lib" \
VK_DRIVER_FILES="$(brew --prefix molten-vk)/etc/vulkan/icd.d/MoltenVK_icd.json" \
target/debug/examples/heat_gpu packages/mods/example/core/materials.json example:sand example:stone
```

Der Versuch kompiliert beim Laden einen WGSL-Kernel mit zwei numerischen
Koeffizienten aus einem validierten Materialpaar. Drei unabhängige Paare
tauschen für einen Tick Wärme aus. Der Vertex-Shader liest denselben Puffer
und zeichnet sechs Punkte in eine RGBA-Textur. Erst danach liest der Test
Temperaturen und Pixel zur Kontrolle zurück. Er verlangt Vulkan und prüft
gegen die CPU mit 0,00001 °C Toleranz und einer Farbstufe Abweichung.

Nur für reine Wärmeleitung ohne Strahlung oder Reaktionen verwenden.
Der normale Fensterpfad bleibt separat. Für ganze Welten erst Materialtabellen
und getrennte Lese- und Schreibpuffer mit Konfliktauflösung testen. Keine
Pipeline pro Materialkombination anlegen. Beim Reload nur geänderte Varianten
neu kompilieren und erst nach erfolgreicher Validierung austauschen.

Der experimentelle Vulkan-Fensterpfad ist mit `--features gpu-lab` für
`--mod-window` aktiv. Ohne das Feature verwendet der Host weiter softbuffer.
Unter macOS werden Vulkan-Loader und MoltenVK benötigt. Die Zellphysik und
die Komposition des Szenenbilds laufen weiterhin auf der CPU. Bei fehlendem
Vulkan-Gerät schlägt das Vulkan-Fenster mit einer Fehlermeldung fehl.
