use crate::{
    sand::{Basin, Cell},
    Layout,
};
use serde::Deserialize;
use std::io::{self, Read};
use winit::event::TouchPhase;
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Brush {
    Sand,
    Water,
    Seed,
    Erase,
    Material(u8),
}
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Menu,
    Local,
    Cycle,
    Dawn,
    Noon,
    Dusk,
    Night,
    Nextday,
    Time,
    Plugins,
    Live,
    Annual,
    Speed,
    Tools,
    Weather,
    Pause,
    Clock,
    Drift,
    Watch,
    Sand,
    Water,
    Seed,
    Erase,
    Auto,
    Clear,
    Rain,
    Wind,
    Snow,
    Storm,
    Fog,
    Plant,
    Spring,
    Material(u8),
    #[serde(skip)]
    Page(usize),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Button {
    label: String,
    action: Action,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    version: u8,
    title: String,
    buttons: Vec<Button>,
}
fn valid(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase())
}
impl Page {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || !valid(&self.title)
            || !(1..=8).contains(&self.buttons.len())
            || self.buttons.iter().enumerate().any(|(i, b)| {
                !valid(&b.label) || self.buttons[..i].iter().any(|a| a.label == b.label)
            })
        {
            return Err(io::Error::other(
                "Invalid menu version, title, size or button labels",
            ));
        }
        Ok(())
    }
}
type Point = (usize, usize);
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Menu,
    Outside,
    World,
    Key(usize),
}
const COLORS: [u32; 4] = [0xffc464, 0x6fdcff, 0xa4db65, 0xff9a87];
pub struct Controls {
    pages: Vec<Page>,
    page: Option<usize>,
    brush: Option<Brush>,
    pub weather: Option<usize>,
    pub paused: bool,
    rate: u16,
    pub clock: bool,
    pub live: bool,
    pub show: crate::calendar::Show,
    pub speed: u8,
    has_clock: bool,
    has_weather: bool,
    pub drift: bool,
    pub subpixel: (usize, usize),
    active: Option<(u64, Hit)>,
    path: Vec<Point>,
}
impl Default for Controls {
    fn default() -> Self {
        #[cfg(not(test))]
        let pages = Vec::new();
        #[cfg(test)]
        let pages: Vec<Page> = serde_json::from_str(include_str!("../testdata/menus/main.json"))
            .expect("built-in menu");
        Self {
            pages,
            page: None,
            brush: None,
            weather: None,
            paused: false,
            rate: 0,
            clock: true,
            live: true,
            speed: 3,
            has_clock: true,
            has_weather: true,
            show: Default::default(),
            drift: false,
            subpixel: (0, 0),
            active: None,
            path: Vec::new(),
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Camera {
    version: u8,
    pixels_per_second: f64,
}
fn profile(bytes: &[u8]) -> io::Result<u8> {
    let c: Camera = serde_json::from_slice(bytes)?;
    match (c.version, c.pixels_per_second) {
        (1, 1.5) => Ok(crate::sand::SLOW),
        (1, 1.0 | 2.0 | 3.0 | 4.0) => Ok(c.pixels_per_second as u8),
        _ => Err(io::Error::other(
            "Camera v1 supports 1, 1.5, 2, 3 or 4 px/s",
        )),
    }
}
impl Controls {
    pub fn configure(
        &mut self,
        c: Option<bool>,
        w: Option<bool>,
        f: Option<crate::calendar::Festival>,
        enabled: bool,
    ) {
        self.has_clock = c.is_some();
        self.has_weather = w.is_some();
        self.clock = c.unwrap_or(false);
        self.live = w.unwrap_or(false);
        self.show.preset = f;
        self.show.enabled = enabled;
        let mut buttons = vec![Button {
            label: "SPEED".into(),
            action: Action::Speed,
        }];
        for (ok, label, action) in [
            (self.has_clock, "CLOCK", Action::Clock),
            (self.has_weather, "WEATHER", Action::Live),
            (self.show.preset.is_some(), "NEWYEAR", Action::Annual),
        ] {
            if ok {
                buttons.push(Button {
                    label: label.into(),
                    action,
                })
            }
        }
        if !self.has_clock {
            self.pages[0].buttons.retain(|b| b.action != Action::Clock)
        }
        self.pages.push(Page {
            version: 1,
            title: "PLUGINS".into(),
            buttons,
        })
    }

    pub fn from_menu(pack: &crate::content::Pack, menu: Option<&[u8]>) -> io::Result<Self> {
        let mut ui = Self::default();
        let bytes = menu.ok_or_else(|| {
            io::Error::other("no touch menu configured; add a JSON touch_menu manifest")
        })?;
        {
            if bytes.len() > 8192 {
                return Err(io::Error::other("menu too large"));
            }
            ui.pages = serde_json::from_slice(bytes)?;
            if !(3..=5).contains(&ui.pages.len())
                || ui.pages[0].title != "HOME"
                || ui.pages[1].title != "TOOLS"
                || ui.pages[2].title != "WEATHER"
            {
                return Err(io::Error::other("Expected HOME, TOOLS, WEATHER"));
            }
            for i in 3..ui.pages.len() {
                let label = ui.pages[i].title.clone();
                ui.pages[0].buttons.push(Button {
                    label,
                    action: Action::Page(i),
                })
            }
        }
        ui.speed = if let Some(path) = std::env::var_os("SANDCLOCK_CAMERA") {
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(1025)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 1024 {
                return Err(io::Error::other("Camera profile too large"));
            }
            profile(&bytes)?
        } else {
            crate::sand::SLOW
        };
        for page in &ui.pages {
            page.validate()?
        }
        if let Some(paths) = std::env::var_os("SANDCLOCK_MENUS") {
            for path in std::env::split_paths(&paths) {
                let mut bytes = Vec::new();
                std::fs::File::open(path)?
                    .take(8193)
                    .read_to_end(&mut bytes)?;
                ui.register(&bytes)?
            }
        }
        for page in &ui.pages {
            for button in &page.buttons {
                if let Action::Material(id) = button.action {
                    if id as usize >= pack.materials.len() {
                        return Err(io::Error::other("Menu references unknown material ID"));
                    }
                }
            }
        }
        Ok(ui)
    }
    fn register(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > 8192 || self.pages[0].buttons.len() >= 8 {
            return Err(io::Error::other("Menu capacity exceeded"));
        }
        let page: Page = serde_json::from_slice(bytes)?;
        page.validate()?;
        if self.pages.iter().any(|p| p.title == page.title)
            || self.pages[0].buttons.iter().any(|b| b.label == page.title)
        {
            return Err(io::Error::other("Duplicate menu title"));
        }
        let index = self.pages.len();
        self.pages[0].buttons.push(Button {
            label: page.title.clone(),
            action: Action::Page(index),
        });
        self.pages.push(page);
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.active = None;
        self.path.clear()
    }
    pub fn dismiss(&mut self) {
        self.cancel();
        self.page = None;
        self.brush = None
    }
    pub fn escape(&mut self) -> bool {
        if self.page.is_none() && self.brush.is_none() {
            return false;
        }
        self.dismiss();
        true
    }
    pub fn sync_time(&mut self, b: &Basin) {
        self.rate = b.time.rate
    }
    pub fn water(&mut self) {
        self.brush = Some(Brush::Water);
        self.page = None
    }
    fn activate(&mut self, action: Action, b: &mut Basin) {
        use Action::*;
        self.page = None;
        match action {
            Menu => self.page = Some(0),
            Time => self.page = self.pages.iter().position(|p| p.title == "TIME"),
            Local => b.time.rate = 0,
            Cycle => {
                b.time.rate = match b.time.rate {
                    60 => 720,
                    720 => 4320,
                    _ => 60,
                }
            }
            Nextday => b.time.jump(1440),
            Dawn | Noon | Dusk | Night => {
                let hour = match action {
                    Dawn => 6,
                    Noon => 12,
                    Dusk => 18,
                    _ => 23,
                };
                b.time.millis = b.time.millis / 86400000 * 86400000;
                b.time.jump(hour * 60)
            }
            Material(id) => self.brush = Some(Brush::Material(id)),
            Tools => self.page = Some(1),
            Weather => self.page = Some(2),
            Page(i) => self.page = Some(i),
            Pause => self.paused = !self.paused,
            Clock => self.clock = self.has_clock && !self.clock,
            Plugins => self.page = Some(self.pages.len() - 1),
            Live => self.live = self.has_weather && !self.live,
            Annual => self.show.enabled = self.show.preset.is_some() && !self.show.enabled,
            Speed => {
                self.speed = match self.speed {
                    1 => crate::sand::SLOW,
                    crate::sand::SLOW => 2,
                    n => n % 4 + 1,
                }
            }
            Drift => self.drift = !self.drift,
            Watch => self.brush = None,
            Sand => self.brush = Some(Brush::Sand),
            Water => self.water(),
            Seed => self.brush = Some(Brush::Seed),
            Erase => self.brush = Some(Brush::Erase),
            Auto => self.weather = None,
            Clear => self.weather = Some(0),
            Rain => self.weather = Some(1),
            Wind => self.weather = Some(2),
            Snow => self.weather = Some(3),
            Storm => self.weather = Some(4),
            Fog => self.weather = Some(5),
            Plant => {
                for x in (b.camera + 4..b.camera + b.view).step_by(19) {
                    b.insert(x, b.h / 3, Cell::Seed)
                }
            }
            Spring => b.brush(b.camera + b.view / 2, b.h / 3, Brush::Water),
        }
    }
    fn rect(l: Layout, i: usize) -> (usize, usize, usize) {
        let width = if l.width == 100 { 44 } else { 68 };
        (l.width - 4 - (2 - i % 2) * width, 24 + i / 2 * 18, width)
    }
    fn hit(&self, l: Layout, (x, y): Point) -> Hit {
        if x >= l.width - 24 && y < 23 {
            return Hit::Menu;
        }
        if let Some(p) = self.page {
            for i in 0..self.pages[p].buttons.len() {
                let (left, top, width) = Self::rect(l, i);
                if (left..left + width).contains(&x) && (top..top + 18).contains(&y) {
                    return Hit::Key(i);
                }
            }
            return Hit::Outside;
        }
        if self.clock && x < 62 && y < 24 {
            Hit::Outside
        } else {
            Hit::World
        }
    }
    pub fn input(
        &mut self,
        l: Layout,
        b: &mut Basin,
        id: u64,
        phase: TouchPhase,
        point: Option<Point>,
    ) {
        use TouchPhase::*;
        if phase == Started {
            if self.active.is_some() {
                self.cancel();
                return;
            }
            if let Some(p) = point {
                self.active = Some((id, self.hit(l, p)))
            }
        }
        let Some((owner, key)) = self.active else {
            return;
        };
        if id != owner {
            return;
        }
        let Some(p) = point else {
            self.cancel();
            return;
        };
        if phase == Cancelled || key != self.hit(l, p) {
            self.cancel();
            return;
        }
        if key == Hit::World {
            if let Some(brush) = self.brush {
                let (mut x, mut y) = self.path.last().copied().unwrap_or(p);
                loop {
                    if self.path.len() >= 1024 || self.hit(l, (x, y)) != Hit::World {
                        self.cancel();
                        return;
                    }
                    if self.path.last() != Some(&(x, y)) {
                        self.path.push((x, y))
                    }
                    if (x, y) == p {
                        break;
                    }
                    x = (x as i32 + (p.0 as i32 - x as i32).signum()) as usize;
                    y = (y as i32 + (p.1 as i32 - y as i32).signum()) as usize;
                }
                if phase == Ended {
                    for &(x, y) in &self.path {
                        if b.view == b.w {
                            b.brush(x, y, brush)
                        } else {
                            b.brush(
                                b.camera + x * 4 + self.subpixel.0,
                                y * 4 + self.subpixel.1,
                                brush,
                            )
                        }
                    }
                    b.refresh()
                }
            }
        } else if phase == Ended {
            match key {
                Hit::Menu => {
                    self.page = match self.page {
                        None => Some(0),
                        Some(0) => None,
                        _ => Some(0),
                    }
                }
                Hit::Outside => self.page = None,
                Hit::Key(i) => {
                    if let Some(p) = self.page {
                        self.activate(self.pages[p].buttons[i].action, b)
                    }
                }
                Hit::World => {}
            }
        }
        if phase == Ended {
            self.cancel()
        }
    }
    pub fn overlay(&self, l: Layout, img: &mut [u32], time: usize, mode: usize) {
        let w = l.width;
        if self.clock {
            crate::dunes::clock(img, w, time)
        }
        let accent = match self.brush {
            Some(Brush::Sand) => COLORS[0],
            Some(Brush::Water) => COLORS[1],
            Some(Brush::Seed) => COLORS[2],
            Some(Brush::Erase) => COLORS[3],
            Some(Brush::Material(_)) => 0xff995d,
            None => 0xffefd6,
        };
        for &(x, y) in &self.path {
            img[y * w + x] = accent
        }
        let mut fill = |x: usize, y: usize, a: usize, b: usize, c: u32| {
            for row in y..y + b {
                img[row * w + x..row * w + x + a].fill(c)
            }
        };
        fill(w - 22, 4, 18, 18, 0x132339);
        let icon = if self.page == Some(0) {
            [17, 10, 4, 10, 17]
        } else if self.page.is_some() {
            [4, 8, 31, 8, 4]
        } else if self.paused {
            [16, 28, 31, 28, 16]
        } else {
            [31, 0, 31, 0, 31]
        };
        for (y, row) in icon.into_iter().enumerate() {
            for x in 0..5 {
                if row & (16 >> x) != 0 {
                    fill(w - 18 + 2 * x, 8 + 2 * y, 2, 2, accent)
                }
            }
        }
        if let Some(index) = self.page {
            let page = &self.pages[index];
            let width = Self::rect(l, 0).2;
            let left = w - 4 - 2 * width;
            let height = page.buttons.len().div_ceil(2) * 18;
            fill(left - 2, 22, 2 * width + 4, height + 4, 0x112139);
            for (i, button) in page.buttons.iter().enumerate() {
                let (x, y, a) = Self::rect(l, i);
                let name = if button.action == Action::Cycle {
                    match self.rate {
                        60 => "MINUTE",
                        720 => "FAST",
                        4320 => "RAPID",
                        _ => "CYCLE",
                    }
                } else if button.action == Action::Speed {
                    ["", "ONE", "TWO", "THREE", "FOUR", "SLOW"][self.speed as usize]
                } else if self.paused && button.action == Action::Pause {
                    "PLAY"
                } else {
                    button.label.as_str()
                };
                use Action::*;
                let on = match button.action {
                    Local => self.rate == 0,
                    Cycle => self.rate != 0,
                    Pause => self.paused,
                    Clock => self.clock,
                    Live => self.live,
                    Annual => self.show.enabled,
                    Drift => self.drift,
                    Material(id) => self.brush == Some(Brush::Material(id)),
                    Watch => self.brush.is_none(),
                    Sand => self.brush == Some(Brush::Sand),
                    Water => self.brush == Some(Brush::Water),
                    Seed => self.brush == Some(Brush::Seed),
                    Erase => self.brush == Some(Brush::Erase),
                    Auto => self.weather.is_none(),
                    Clear | Rain | Wind | Snow | Storm | Fog => {
                        self.weather.is_some()
                            && [Clear, Rain, Wind, Snow, Storm, Fog][self.weather.unwrap_or(mode)]
                                == button.action
                    }
                    _ => false,
                };
                let bg = if self.active.is_some_and(|(_, h)| h == Hit::Key(i)) {
                    0xffcb71
                } else if on {
                    0x85e2cc
                } else {
                    0x233d55
                };
                for r in y + 1..y + 17 {
                    img[r * w + x + 1..r * w + x + a - 1].fill(bg)
                }
                let scale = if name.len() * 8 <= a - 4 { 2 } else { 1 };
                label(
                    img,
                    w,
                    x + (a - (4 * name.len() - 1) * scale) / 2,
                    y + (18 - 5 * scale) / 2,
                    name,
                    if bg == 0x233d55 { 0xffefd6 } else { 0x10263a },
                    scale,
                )
            }
        }
    }
}
pub(crate) fn label(img: &mut [u32], w: usize, left: usize, top: usize, text: &str, color: u32, scale: usize) {
    const FONT: [u16; 26] = [
        0o25755, 0o65656, 0o34443, 0o65556, 0o74647, 0o74644, 0o34553, 0o55755, 0o72227, 0o11152,
        0o55655, 0o44447, 0o57755, 0o57555, 0o25552, 0o65644, 0o25573, 0o65655, 0o34216, 0o72222,
        0o55557, 0o55552, 0o55775, 0o55255, 0o55222, 0o71247,
    ];
    for (j, c) in text.bytes().enumerate() {
        for y in 0..5 * scale {
            for x in 0..3 * scale {
                if FONT[(c - b'A') as usize] & (1 << (14 - y / scale * 3 - x / scale)) != 0 {
                    img[(top + y) * w + left + j * 4 * scale + x] = color
                }
            }
        }
    }
}
impl Basin {
    fn brush(&mut self, x: usize, y: usize, brush: Brush) {
        let radius = if brush == Brush::Seed {
            0
        } else if self.view != self.w {
            14
        } else {
            4
        };
        for b in y.saturating_sub(radius)..=(y + radius).min(self.h - 1) {
            for a in x.saturating_sub(radius)..=(x + radius).min(self.w - 1) {
                let cell = match brush {
                    Brush::Material(id) => self.element(id),
                    Brush::Sand => Cell::Sand(0),
                    Brush::Water => Cell::Water,
                    Brush::Seed => Cell::Seed,
                    Brush::Erase => {
                        self.erase(a, b);
                        continue;
                    }
                };
                self.insert(a, b, cell)
            }
        }
    }
}

fn center(l: Layout, i: usize) -> Point {
    let (x, y, w) = Controls::rect(l, i);
    (x + w / 2, y + 9)
}
fn tap(ui: &mut Controls, l: Layout, b: &mut Basin, p: Point) {
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        ui.input(l, b, 7, phase, Some(p))
    }
}
pub fn trace(ui: &mut Controls, l: Layout, b: &mut Basin) {
    let t = b.tick;
    let menu = (l.width - 12, 12);
    let show_garden = ui
        .pages
        .get(3)
        .is_some_and(|p| p.title == "GARDEN" && p.buttons[0].action == Action::Plant);
    match t {
        150 | 490 | 700 => tap(ui, l, b, menu),
        220 | 770 => tap(ui, l, b, center(l, 0)),
        290 => tap(ui, l, b, center(l, 2)),
        320..=355 => {
            let x = l.width / 2 + (t - 320) as usize;
            let phase = if t == 320 {
                TouchPhase::Started
            } else if t == 355 {
                TouchPhase::Ended
            } else {
                TouchPhase::Moved
            };
            ui.input(l, b, 7, phase, Some((x, l.height / 3)))
        }
        545 if show_garden => tap(ui, l, b, center(l, 6)),
        615 if show_garden => tap(ui, l, b, center(l, 0)),
        615 => tap(ui, l, b, menu),
        825 => tap(ui, l, b, center(l, 0)),
        _ => (),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;
    #[test]
    fn menu_and_gestures() {
        for l in [Layout::WIDE, Layout::TALL] {
            let mut ui = Controls::default();
            let mut b = Basin::new(l, 42);
            let initial = b.cells.clone();
            let menu = (l.width - 12, 12);
            let world = (40, 36);
            let (w, h) = l.panel();
            let mapped = l.map(w * 2, h * 2, (menu.0 * 8 + 2) as f64, 98.).unwrap();
            tap(&mut ui, l, &mut b, world);
            assert_eq!(initial, b.cells);
            tap(&mut ui, l, &mut b, mapped);
            assert_eq!(ui.page, Some(0));
            tap(&mut ui, l, &mut b, center(l, 0));
            tap(&mut ui, l, &mut b, center(l, 2));
            assert_eq!(ui.brush, Some(Brush::Water));
            for end in [None, Some(menu)] {
                ui.input(l, &mut b, 1, Started, Some(world));
                ui.input(l, &mut b, 1, Moved, end);
                ui.input(l, &mut b, 1, Ended, Some(world))
            }
            ui.input(l, &mut b, 1, Started, Some(world));
            ui.input(l, &mut b, 1, Cancelled, Some(world));
            tap(&mut ui, l, &mut b, menu);
            tap(&mut ui, l, &mut b, (0, 65));
            assert_eq!(initial, b.cells);
            ui.input(l, &mut b, 1, Started, Some(world));
            ui.input(l, &mut b, 1, Ended, Some((64, 36)));
            assert!((40..65).all(|x| b.cells[36 * l.width + x] == Cell::Water));
            for k in [2, 3] {
                tap(&mut ui, l, &mut b, menu);
                tap(&mut ui, l, &mut b, center(l, k))
            }
            assert!(ui.paused && !ui.clock);
            let mut panel = crate::dunes::draw(&b, 720, 0);
            let last = panel[99 * l.width];
            ui.overlay(l, &mut panel, 720, 0);
            assert_eq!(panel[99 * l.width], last)
        }
    }
    #[test]
    fn extension() {
        let mut ui = Controls::default();
        for page in &ui.pages {
            page.validate().unwrap()
        }
        let garden = include_bytes!("../testdata/menus/garden.json");
        ui.register(garden).unwrap();
        assert!(ui.register(garden).is_err());
        assert!(ui
            .register(br#"{"version":1,"title":"NEW","buttons":[{"label":"X","action":"shell"}]}"#)
            .is_err());
        assert!(ui.register(&[32; 8193]).is_err());
        assert!(ui
            .register(
                br#"{"version":1,"title":"NEW","buttons":[{"label":"BAD!","action":"rain"}]}"#
            )
            .is_err());
        let l = Layout::WIDE;
        let mut b = Basin::new(l, 42);
        for p in [(308, 12), center(l, 6), center(l, 0)] {
            tap(&mut ui, l, &mut b, p)
        }
        assert!(b.cells.contains(&Cell::Seed));
    }
}
impl Controls {
    pub fn drawing(&self) -> bool {
        !self.path.is_empty()
    }
    pub fn native_overlay(&self, l: Layout, pixels: &mut [u32], time: usize, mode: usize) {
        let mut mask = vec![u32::MAX; l.width * l.height];
        self.overlay(l, &mut mask, time, mode);
        for (i, &p) in mask.iter().enumerate() {
            if p == u32::MAX {
                continue;
            }
            let base = (i / l.width) * 4 * l.width * 4 + i % l.width * 4;
            for j in 0..4 {
                let a = base + j * l.width * 4;
                pixels[a..a + 4].fill(p)
            }
        }
    }
}
#[test]
fn native_touch_after_rebase() {
    let l = Layout::WIDE;
    let mut b = Basin::native(l, 42, crate::content::Pack::embedded());
    for _ in 0..93 {
        b.scroll()
    }
    let mut ui = Controls::default();
    ui.brush = Some(Brush::Seed);
    ui.subpixel = (3, 1);
    tap(&mut ui, l, &mut b, (88, 25));
    let i = b.w * 101 + b.camera + 355;
    assert_eq!(b.cells[i], Cell::Seed);
    assert_ne!(b.cells[i - 1], Cell::Seed);
    tap(&mut ui, l, &mut b, (310, 9));
    tap(&mut ui, l, &mut b, center(l, 4));
    assert!(ui.drift)
}
#[test]
fn plugin_taps() {
    let l = Layout::WIDE;
    let mut b = Basin::native(l, 42, crate::content::Pack::embedded());
    let mut ui = Controls::default();
    ui.configure(
        Some(true),
        Some(true),
        Some(serde_json::from_slice(include_bytes!("../testdata/packages/festival.json")).unwrap()),
        false,
    );
    for i in [3, 2, 1, 0] {
        for p in [(308, 12), center(l, 5), center(l, i)] {
            tap(&mut ui, l, &mut b, p)
        }
    }
    assert!(ui.show.enabled && !ui.live && !ui.clock && ui.speed == 4);
}

#[test]
fn camera_profile() {
    assert_eq!(
        profile(include_bytes!("../testdata/menus/camera.json")).unwrap(),
        crate::sand::SLOW
    );
    for bad in [
        r#"{"version":2,"pixels_per_second":1.5}"#,
        r#"{"version":1,"pixels_per_second":5}"#,
    ] {
        assert!(profile(bad.as_bytes()).is_err())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    key: String,
    action: Action,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    version: u8,
    bindings: Vec<Binding>,
}
impl Inputs {
    pub fn load(
        root: Option<&crate::package_source::Home>,
        pack: &crate::content::Pack,
    ) -> io::Result<Self> {
        if let Some(bytes) = root
            .map(|h| h.optional("core", "inputs.json"))
            .transpose()?
            .flatten()
        {
            Self::parse(&bytes, pack)
        } else {
            Ok(Self {
                version: 1,
                bindings: Vec::new(),
            })
        }
    }
    fn parse(bytes: &[u8], pack: &crate::content::Pack) -> io::Result<Self> {
        let m: Self = serde_json::from_slice(bytes)
            .map_err(|e| io::Error::other(format!("core/inputs.json – {e}")))?;
        if m.version != 1
            || m.bindings.len() > 32
            || m.bindings.iter().enumerate().any(|(i, b)| {
                let k = b.key.as_bytes();
                !(b.key == "space"
                    || k.len() == 1 && (k[0].is_ascii_lowercase() || k[0].is_ascii_digit()))
                    || m.bindings[..i].iter().any(|a| a.key == b.key)
                    || matches!(b.action,Action::Material(id) if id as usize>=pack.materials.len())
            })
        {
            return Err(io::Error::other("core/inputs.json – use 0–32 unique keys a-z, 0-9 or space and registered materials"));
        }
        Ok(m)
    }
    pub fn send(&self, key: &str, ui: &mut Controls, b: &mut Basin) -> bool {
        if let Some(binding) = self.bindings.iter().find(|k| k.key == key) {
            ui.cancel();
            ui.activate(binding.action, b);
            ui.sync_time(b);
            true
        } else {
            false
        }
    }
}
#[test]
fn simulated_keys() {
    let mut b = Basin::native(Layout::WIDE, 42, crate::content::Pack::embedded());
    let m = Inputs::parse(
        include_bytes!("../testdata/reference-home/core/inputs.json"),
        &b.pack,
    )
    .unwrap();
    let mut ui = Controls::default();
    for k in ["t", "n", "1", "d", "space"] {
        assert!(m.send(k, &mut ui, &mut b))
    }
    assert!(
        ui.paused && ui.drift && ui.weather == Some(1) && b.time.rate == 60 && b.time.day(3) == 2
    );
    assert!(!m.send("unregistered", &mut ui, &mut b));
    assert!(Inputs::parse(
        br#"{"version":1,"bindings":[{"key":"d","action":"rain"},{"key":"d","action":"watch"}]}"#,
        &b.pack
    )
    .is_err())
}

#[test]
fn menu_actions_match_bindings() {
    let l = Layout::WIDE;
    let h = crate::packages::Host::home(std::path::Path::new("testdata/reference-home")).unwrap();
    let mut ui = Controls::from_menu(&h.world, h.menu.as_deref()).unwrap();
    let mut b = Basin::native(l, 30, h.world);
    let before = b.cells.clone();
    let inputs = Inputs::parse(
        include_bytes!("../testdata/reference-home/core/inputs.json"),
        &b.pack,
    )
    .unwrap();
    for i in [0, 1, 7] {
        tap(
            &mut ui,
            l,
            &mut b,
            if i == 0 {
                (310, 12)
            } else if i == 1 {
                center(l, 7)
            } else {
                center(l, 1)
            },
        )
    }
    assert_eq!(b.time.rate, 60);
    assert!(b.cells == before);
    inputs.send("t", &mut ui, &mut b);
    assert_eq!(b.time.rate, 720);
    assert!(inputs.send("h", &mut ui, &mut b));
    assert_eq!(ui.page, Some(4));
}
