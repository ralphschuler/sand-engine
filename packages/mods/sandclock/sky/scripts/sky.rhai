// Low-precision orbital sky, using UTC throughout.
// Method and references: ../README.md in the v2 package.
fn sd(v) { sin(to_radians(v)) }
fn cd(v) { cos(to_radians(v)) }
fn angle(y, x) { to_degrees(atan(y, x)) }
fn wrap(v) { v - 360.0 * floor(v / 360.0) }
fn clamp01(v) { min(1.0, max(0.0, v)) }

fn anomaly(mean, eccentricity) {
    let m = to_radians(wrap(mean));
    let e = m;
    for i in 0..5 {
        e = e - (e - eccentricity * sin(e) - m) / (1.0 - eccentricity * cos(e));
    }
    angle(sqrt(1.0 - eccentricity * eccentricity) * sin(e), cos(e) - eccentricity)
}

fn lunar_orbit(d, sun_mean_anomaly, sun_perihelion) {
    let node = wrap(125.1228 - 0.0529538083 * d);
    let peri = wrap(318.0634 + 0.1643573223 * d);
    let mean = wrap(115.3654 + 13.0649929509 * d);
    let true_anomaly = anomaly(mean, 0.0549);
    let argument = true_anomaly + peri;
    let elong = mean + peri + node - sun_mean_anomaly - sun_perihelion;
    let f = mean + peri;
    let ms = sun_mean_anomaly;
    let longitude = node + angle(sd(argument) * cd(5.1454), cd(argument));
    longitude += -1.274 * sd(mean - 2.0 * elong) + 0.658 * sd(2.0 * elong) - 0.186 * sd(ms);
    longitude += -0.059 * sd(2.0 * mean - 2.0 * elong) - 0.057 * sd(mean - 2.0 * elong + ms);
    longitude += 0.053 * sd(mean + 2.0 * elong) + 0.046 * sd(2.0 * elong - ms);
    longitude += 0.041 * sd(mean - ms) - 0.035 * sd(elong) - 0.031 * sd(mean + ms);
    longitude += -0.015 * sd(2.0 * f - 2.0 * elong) + 0.011 * sd(mean - 4.0 * elong);
    let latitude = to_degrees(asin(sd(argument) * sd(5.1454)));
    latitude += -0.173 * sd(f - 2.0 * elong) - 0.055 * sd(mean - f - 2.0 * elong);
    latitude += -0.046 * sd(mean + f - 2.0 * elong) + 0.033 * sd(f + 2.0 * elong);
    latitude += 0.017 * sd(2.0 * mean + f);
    let distance = 60.2666 * (1.0 - 0.0549 * 0.0549) / (1.0 + 0.0549 * cd(true_anomaly));
    distance += -0.58 * cd(mean - 2.0 * elong) - 0.46 * cd(2.0 * elong);
    #{ longitude: wrap(longitude), latitude: latitude, distance: distance }
}

// Convert ecliptic to equatorial and then to a local east/north/up frame.
// Subtract the observer's geocentric radius from the lunar up component.
fn horizontal(lon, lat, obliquity, sidereal, observer_lat, parallax) {
    let px = cd(lat) * cd(lon);
    let py = cd(lat) * sd(lon);
    let pz = sd(lat);
    let eq_y = py * cd(obliquity) - pz * sd(obliquity);
    let eq_z = py * sd(obliquity) + pz * cd(obliquity);
    let meridian = cd(sidereal) * px + sd(sidereal) * eq_y;
    let east = -sd(sidereal) * px + cd(sidereal) * eq_y;
    let north = -sd(observer_lat) * meridian + cd(observer_lat) * eq_z;
    let up = cd(observer_lat) * meridian + sd(observer_lat) * eq_z - parallax;
    #{ azimuth: wrap(angle(east, north)), elevation: angle(up, hypot(east, north)) }
}

fn sky_at(seconds, latitude, longitude) {
    let days = to_float(seconds) / 86400.0 - 10956.0;
    let j2000 = days - 1.5;
    let t = j2000 / 36525.0;
    let sidereal = wrap(280.46061837 + 360.98564736629 * j2000 + 0.000387933 * t * t + longitude);
    let obliquity = 23.4393 - 0.0000003563 * days;
    let sun_mean = wrap(356.047 + 0.9856002585 * days);
    let sun_peri = 282.9404 + 0.0000470935 * days;
    let sun_lon = wrap(anomaly(sun_mean, 0.016709 - 0.000000001151 * days) + sun_peri);
    let lunar = lunar_orbit(days, sun_mean, sun_peri);
    let phase = wrap(lunar.longitude - sun_lon);
    let illuminated = clamp01((1.0 - cd(lunar.latitude) * cd(phase)) * 0.5);
    #{
        sun: horizontal(sun_lon, 0.0, obliquity, sidereal, latitude, 0.0),
        moon: horizontal(lunar.longitude, lunar.latitude, obliquity, sidereal, latitude, 1.0 / lunar.distance),
        illuminated: illuminated,
        moon_distance_km: lunar.distance * 6378.14,
        phase_angle: phase,
        waxing: phase < 180.0
    }
}

fn smooth(edge_min, edge_max, n) {
    let x = clamp01((n - edge_min) / (edge_max - edge_min));
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a, b, weight) { a * 1.0 + (b * 1.0 - a * 1.0) * weight }

fn hex_byte(n) {
    let v = to_int(round(min(255.0, max(0.0, n))));
    let digits = ["0","1","2","3","4","5","6","7","8","9","A","B","C","D","E","F"];
    digits[v / 16] + digits[v % 16]
}

fn sky_color(palette, solar_elevation) {
    let a = smooth(-18.0, -3.0, solar_elevation);
    let b = smooth(-5.0, 18.0, solar_elevation);
    let color = "#";
    for i in 0..3 {
        let evening = lerp(palette.nightRgb[i], palette.twilightRgb[i], a);
        color += hex_byte(lerp(evening, palette.dayRgb[i], b));
    }
    color
}

fn scene_position(body, settings, visible) {
    if !visible { return #{ x: -256, y: -256 }; }
    #{
        x: to_int(round(body.azimuth * to_float(settings.width) / 360.0)),
        y: to_int(round(to_float(settings.horizon) - to_float(settings.verticalPixels) * body.elevation / 90.0))
    }
}

// The legacy renderer uses a warm circle with a circular cutout.
// Retain that silhouette, but solve the cutout overlap against the actual
// illuminated fraction instead of always drawing the same crescent.
fn segment_area(radius, x) {
    let squared = radius * radius;
    let cosine = min(1.0, max(-1.0, x / radius));
    squared * acos(cosine) - x * sqrt(max(0.0, squared - x * x))
}

fn lit_area_fraction(radius, shadow, offset) {
    if offset >= radius + shadow { return 1.0; }
    if offset <= radius - shadow { return 1.0 - shadow * shadow / (radius * radius); }
    let cut = (offset * offset + radius * radius - shadow * shadow) / (2.0 * offset);
    let dark_area = segment_area(radius, cut) + segment_area(shadow, offset - cut);
    clamp01(1.0 - dark_area / (PI() * radius * radius))
}

fn moon_mask(sun, moon, location, lit, visible, waxing, settings) {
    if !visible || lit >= 0.995 { return #{ x: -256, y: -256, radius: 0 }; }
    let radius = to_float(settings.discRadius);
    let legacy_ratio = settings.moonCutoutAreaRatio * 1.0;
    let shadow_px = to_int(round(radius * sqrt(max(legacy_ratio, 1.0 - lit * 0.5))));
    let shadow = to_float(shadow_px);
    let lo = 0.0;
    let hi = radius + shadow;
    for i in 0..12 {
        let middle = (lo + hi) * 0.5;
        if lit_area_fraction(radius, shadow, middle) < lit { lo = middle; }
        else { hi = middle; }
    }
    let offset = (hi + lo) * 0.5;
    let az = sun.azimuth - moon.azimuth;
    let x = cd(sun.elevation) * sd(az);
    let y = sd(sun.elevation) * cd(moon.elevation) - cd(sun.elevation) * sd(moon.elevation) * cd(az);
    let magnitude = hypot(x, y);
    let direction = if waxing { 1.0 } else { -1.0 };
    if magnitude < 0.0001 {
        return #{ x: location.x - to_int(round(offset * direction)), y: location.y, radius: shadow_px };
    }
    #{
        x: location.x - to_int(round(offset * x / magnitude)),
        y: location.y + to_int(round(offset * y / magnitude)),
        radius: shadow_px
    }
}

fn phase_name(phase_angle) {
    let names = ["new-moon", "waxing-crescent", "first-quarter", "waxing-gibbous",
        "full-moon", "waning-gibbous", "last-quarter", "waning-crescent"];
    names[to_int(floor(wrap(phase_angle + 22.5) / 45.0))]
}

fn update(event) {
    let settings = event.settings;
    let seconds = unix_seconds();
    let latitude = settings.latitude * 1.0;
    let longitude = settings.longitude * 1.0;
    if seconds < 946684800 || seconds >= 4102444800 || latitude < -90.0 || latitude > 90.0
        || longitude < -180.0 || longitude > 180.0
        || settings.discRadius < 1 || settings.discRadius > 96
        || settings.moonCutoutAreaRatio <= 0.0 || settings.moonCutoutAreaRatio > 1.0 {
        throw "Sky needs valid UTC time, observer coordinates and disk settings";
    }
    let now = sky_at(seconds, latitude, longitude);
    let sun_visible = now.sun.elevation > -0.833;
    let moon_visible = now.moon.elevation > -0.85;
    let day = smooth(-12.0, 20.0, now.sun.elevation);
    let moon_light = 0.12 * now.illuminated * smooth(0.0, 35.0, now.moon.elevation) * (1.0 - day);
    let sun = scene_position(now.sun, settings, sun_visible);
    let draw_moon = moon_visible && now.illuminated > 0.003;
    let moon = scene_position(now.moon, settings, draw_moon);
    let mask = moon_mask(now.sun, now.moon, moon, now.illuminated, draw_moon, now.waxing, settings);
    #{
        "sandclock-sky:sky": sky_color(settings, now.sun.elevation),
        "sandclock-sky:ambient": to_int(round(lerp(settings.nightAmbient, settings.dayAmbient, clamp01(day + moon_light)))),
        "sandclock-sky:sun_azimuth": now.sun.azimuth,
        "sandclock-sky:sun_elevation": now.sun.elevation,
        "sandclock-sky:sun_visible": sun_visible,
        "sandclock-sky:moon_azimuth": now.moon.azimuth,
        "sandclock-sky:moon_elevation": now.moon.elevation,
        "sandclock-sky:moon_visible": moon_visible,
        "sandclock-sky:moon_illuminated": now.illuminated,
        "sandclock-sky:moon_distance_km": now.moon_distance_km,
        "sandclock-sky:moon_phase_name": phase_name(now.phase_angle),
        "sandclock-sky:disc_color": settings.discColor,
        "sandclock-sky:disc_radius": settings.discRadius,
        "sandclock-sky:mask_radius": mask.radius,
        "sandclock-sky:moon_waxing": now.waxing,
        "sandclock-sky:sun_x": sun.x, "sandclock-sky:sun_y": sun.y,
        "sandclock-sky:moon_x": moon.x, "sandclock-sky:moon_y": moon.y,
        "sandclock-sky:mask_x": mask.x, "sandclock-sky:mask_y": mask.y
    }
}
