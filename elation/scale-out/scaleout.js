// Scale Out: sends Live's current root and scale to the mididash Scale node.
// Max for Live MIDI Effect. Patch: [live.thisdevice] -> [js scaleout.js] -> [midiout]
//
// Message (control change; the channel does not matter, Live sets it from the track's MIDI To):
//   CC 102 = root (0 = C ... 11 = B)
//   CC 103 = intervals 0-5 above the root, bit i = interval i
//   CC 104 = intervals 6-11 above the root, bit i = interval i + 6 (the receiver applies on this one)
// Sent when the device loads, whenever the root or scale changes, and on "bang" or "resend".
// Every update prints the raw values from Live to the Max Console.

autowatch = 1;
inlets = 1;
outlets = 1;

var STATUS = 0xBF; // control change, channel 16 (Live may rewrite the channel)
var CC_ROOT = 102;
var CC_LO = 103;
var CC_HI = 104;

var root = 0;
var intervals = [0, 2, 3, 5, 7, 8, 10];
var rootApi = null;
var scaleApi = null;

// All whole numbers in a value from the Live API, whatever its shape (number, list, string).
function numbers(v) {
    var s = (v instanceof Array) ? v.join(" ") : String(v);
    var parts = s.split(/[\s,]+/);
    var out = [];
    for (var i = 0; i < parts.length; i++) {
        if (/^-?\d+$/.test(parts[i])) out.push(parseInt(parts[i], 10));
    }
    return out;
}

function readRoot(v) {
    var n = numbers(v);
    if (n.length > 0) root = n[n.length - 1];
}

function readIntervals(v) {
    var n = numbers(v);
    if (n.length > 0) intervals = n;
}

// The Live API is only usable once the device is ready (live.thisdevice bangs then). An API object
// created too early has id 0: it reads as 0 and never calls back. So check the id, recreate dead
// objects, and retry every half second until Live answers.
var retryTask = new Task(bang, this);
var retries = 0;
var MAX_RETRIES = 20;

function apiReady(api) {
    return api !== null && Number(api.id) !== 0;
}

function connect() {
    if (!apiReady(rootApi)) {
        rootApi = new LiveAPI(onRoot, "live_set");
        rootApi.property = "root_note";
    }
    if (!apiReady(scaleApi)) {
        scaleApi = new LiveAPI(onScale, "live_set");
        scaleApi.property = "scale_intervals";
    }
    return apiReady(rootApi) && apiReady(scaleApi);
}

function bang() {
    if (!connect()) {
        if (retries < MAX_RETRIES) {
            retries++;
            post("Scale Out: Live API not ready, retry " + retries + "\n");
            retryTask.schedule(500);
        } else {
            post("Scale Out: Live API never became ready; send a bang to try again\n");
            retries = 0;
        }
        return;
    }
    retries = 0;
    var r = rootApi.get("root_note");
    var iv = scaleApi.get("scale_intervals");
    post("Scale Out: raw get root_note = [" + r + "], scale_intervals = [" + iv + "]\n");
    readRoot(r);
    readIntervals(iv);
    send();
}

function resend() {
    bang();
}

function onRoot(args) {
    post("Scale Out: raw root callback = [" + args + "]\n");
    if (String(args[0]) !== "root_note") return; // the first callback carries the object id
    readRoot(args.slice(1));
    send();
}

function onScale(args) {
    post("Scale Out: raw scale callback = [" + args + "]\n");
    if (String(args[0]) !== "scale_intervals") return;
    readIntervals(args.slice(1));
    send();
}

function send() {
    var mask = 0;
    for (var i = 0; i < intervals.length; i++) {
        var iv = ((intervals[i] % 12) + 12) % 12;
        mask |= (1 << iv);
    }
    var r = ((root % 12) + 12) % 12;
    cc(CC_ROOT, r);
    cc(CC_LO, mask & 0x3F);
    cc(CC_HI, (mask >> 6) & 0x3F);
    post("Scale Out: sent root " + r + " intervals " + intervals.join(" ") + "\n");
}

function cc(num, value) {
    outlet(0, STATUS);
    outlet(0, num);
    outlet(0, value);
}
