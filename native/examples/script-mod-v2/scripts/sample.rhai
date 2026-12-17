fn clock(event) {
    #{ "sample:clock_minute": event.input.minute }
}

fn clicked(event) {
    #{ "sample:last_action": "Selected: " + event.input.label }
}
