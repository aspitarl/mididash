// Scale Out: sends Live's current root and scale to the mididash Scale node.
// Max for Live MIDI Effect. Patch: [live.thisdevice] -> [js scaleout.js] -> [midiout]
//
// Message (MIDI channel 16, sent as raw bytes to midiout):
//   CC 118 = root (0 = C ... 11 = B)
//   CC 119 = intervals 0-5 above the root, bit i = interval i
//   CC 120 = intervals 6-11 above the root, bit i = interval i + 6 (the receiver applies on this one)
// Sent when the device loads, whenever the root or scale changes, and on a "bang" or "resend".

autowatch = 1;
inlets = 1;
outlets = 1;

var STATUS = 0xBF; // control change, channel 16
var root = 0;
var intervals = [0, 2, 3, 5, 7, 8, 10];
var rootApi = null;
var scaleApi = null;

// live.thisdevice bangs when the device is ready; the Live API can only be used after that
function bang() {
    if (rootApi === null) {
        rootApi = new LiveAPI(onRoot, "live_set");
        rootApi.property = "root_note";
        scaleApi = new LiveAPI(onScale, "live_set");
        scaleApi.property = "scale_intervals";
        root = Number(rootApi.get("root_note"));
        intervals = toList(scaleApi.get("scale_intervals"));
    }
    send();
}

function resend() {
    send();
}

function onRoot(args) {
    if (args[0] !== "root_note") return; // first callback is the object id
    root = Number(args[1]);
    send();
}

function onScale(args) {
    if (args[0] !== "scale_intervals") return;
    intervals = toList(args.slice(1));
    send();
}

function toList(v) {
    var out = [];
    if (v === null || v === undefined) return out;
    if (typeof v === "number") return [v];
    for (var i = 0; i < v.length; i++) {
        var n = Number(v[i]);
        if (!isNaN(n)) out.push(n);
    }
    return out;
}

function send() {
    var mask = 0;
    for (var i = 0; i < intervals.length; i++) {
        var iv = ((intervals[i] % 12) + 12) % 12;
        mask |= (1 << iv);
    }
    var r = ((root % 12) + 12) % 12;
    cc(118, r);
    cc(119, mask & 0x3F);
    cc(120, (mask >> 6) & 0x3F);
    post("Scale Out: root " + r + " intervals " + intervals.join(" ") + "\n");
}

function cc(num, value) {
    outlet(0, STATUS);
    outlet(0, num);
    outlet(0, value);
}
