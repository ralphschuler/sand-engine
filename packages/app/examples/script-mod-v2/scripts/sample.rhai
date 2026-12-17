fn clock(event) {
    if "minute" in event.input {
        return #{ "sample:clock_minute": event.input.minute };
    }
    // A compact animation to prove the wiring; not astronomical positions.
    let phase = event.input.unixSeconds % 60;
    let y = if phase < 30 { 170 - phase * 3 } else { 80 + (phase - 30) * 3 };
    #{ "sample:light_x": 80 + phase * 18, "sample:light_y": y }
}

fn clicked(event) {
    #{
        "sample:last_action": "Selected: " + event.input.label,
        "sample:sky": event.settings.eveningColor,
        "sample:ambient": 36
    }
}
