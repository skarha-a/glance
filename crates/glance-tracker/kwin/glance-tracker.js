// Script KWin caricato da glance-tracker: invia la finestra attiva (e i cambi di titolo)
// al tracker via D-Bus. Non salva niente da sé.
var current = null;

function send() {
    var w = workspace.activeWindow;
    var app = "";
    var title = "";
    if (w) {
        app = String(w.desktopFileName || w.resourceClass || "");
        title = String(w.caption || "");
    }
    callDBus("org.glance.Tracker", "/org/glance/Tracker", "org.glance.Tracker", "ActiveWindow", app, title);
}

function onActivated(w) {
    if (current) {
        try { current.captionChanged.disconnect(send); } catch (e) {}
    }
    current = w;
    if (w) {
        w.captionChanged.connect(send);
    }
    send();
}

workspace.windowActivated.connect(onActivated);
onActivated(workspace.activeWindow);
