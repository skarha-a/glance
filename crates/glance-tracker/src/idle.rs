//! Segnali dal compositor Wayland:
//! - inattività (`ext_idle_notifier_v1`). `get_idle_notification` rispetta le inibizioni:
//!   un video a schermo che blocca lo screensaver conta come attività, ed è quello che vogliamo;
//! - schermi spenti (`org_kde_kwin_dpms`, KWin): con tutti gli schermi spenti si è AFK subito.

use anyhow::{Context, Result};
use std::time::Duration;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_output::WlOutput, wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{self, ExtIdleNotificationV1};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols_plasma::dpms::client::org_kde_kwin_dpms::{self, OrgKdeKwinDpms};
use wayland_protocols_plasma::dpms::client::org_kde_kwin_dpms_manager::OrgKdeKwinDpmsManager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// `true` = nessun input da `timeout`, `false` = di nuovo attivo.
    Idle(bool),
    /// `true` = tutti gli schermi spenti.
    ScreenOff(bool),
}

pub type Callback = Box<dyn Fn(Signal) + Send>;

struct St {
    cb: Callback,
    /// Stato acceso/spento per uscita (indice = user data dell'oggetto dpms).
    on: Vec<bool>,
    screen_off: bool,
}

impl St {
    fn update_screen(&mut self) {
        let off = !self.on.is_empty() && self.on.iter().all(|o| !o);
        if off != self.screen_off {
            self.screen_off = off;
            (self.cb)(Signal::ScreenOff(off));
        }
    }
}

/// Avvia un thread che resta in ascolto; se il compositor si riavvia riprova.
pub fn spawn(timeout: Duration, cb: Callback) {
    std::thread::Builder::new()
        .name("wayland".into())
        .spawn(move || {
            let mut st = St { cb, on: Vec::new(), screen_off: false };
            loop {
                if let Err(e) = run(timeout, &mut st) {
                    eprintln!("wayland: {e:#}; riprovo tra 10 s");
                }
                // Senza notifiche non sappiamo nulla: meglio considerare attivo che perdere ore.
                (st.cb)(Signal::Idle(false));
                st.on.clear();
                st.update_screen();
                if st.screen_off {
                    st.screen_off = false;
                    (st.cb)(Signal::ScreenOff(false));
                }
                std::thread::sleep(Duration::from_secs(10));
            }
        })
        .expect("thread wayland");
}

fn run(timeout: Duration, st: &mut St) -> Result<()> {
    let conn = Connection::connect_to_env().context("connessione a Wayland")?;
    let (globals, mut queue) = registry_queue_init::<St>(&conn)?;
    let qh = queue.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=1, ()).context("wl_seat")?;
    let notifier: ExtIdleNotifierV1 =
        globals.bind(&qh, 1..=1, ()).context("il compositor non supporta ext_idle_notifier_v1")?;
    let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    let _n = notifier.get_idle_notification(ms, &seat, &qh, ());

    // Schermi: facoltativo (solo KWin). Le uscite collegate dopo l'avvio non si seguono:
    // il servizio si riavvia comunque con la sessione.
    let mut _dpms = Vec::new();
    match globals.bind::<OrgKdeKwinDpmsManager, _, _>(&qh, 1..=1, ()) {
        Ok(mgr) => {
            let outputs: Vec<(u32, u32)> = globals.contents().with_list(|l| {
                l.iter().filter(|g| g.interface == "wl_output").map(|g| (g.name, g.version.min(4))).collect()
            });
            st.on = vec![true; outputs.len()];
            for (i, (name, ver)) in outputs.into_iter().enumerate() {
                let out: WlOutput = globals.registry().bind(name, ver, &qh, ());
                _dpms.push(mgr.get(&out, &qh, i));
            }
        }
        Err(e) => eprintln!("schermi: stato non disponibile ({e})"),
    }
    loop {
        queue.blocking_dispatch(st)?;
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for St {
    fn event(st: &mut Self, _: &ExtIdleNotificationV1, ev: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            ext_idle_notification_v1::Event::Idled => (st.cb)(Signal::Idle(true)),
            ext_idle_notification_v1::Event::Resumed => (st.cb)(Signal::Idle(false)),
            _ => {}
        }
    }
}

impl Dispatch<OrgKdeKwinDpms, usize> for St {
    fn event(st: &mut Self, _: &OrgKdeKwinDpms, ev: org_kde_kwin_dpms::Event, i: &usize, _: &Connection, _: &QueueHandle<Self>) {
        match ev {
            org_kde_kwin_dpms::Event::Mode { mode } => {
                if let Some(slot) = st.on.get_mut(*i) {
                    *slot = mode == org_kde_kwin_dpms::Mode::On as u32;
                }
            }
            org_kde_kwin_dpms::Event::Done => st.update_screen(),
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for St {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

wayland_client::delegate_noop!(St: ignore WlSeat);
wayland_client::delegate_noop!(St: ignore WlOutput);
wayland_client::delegate_noop!(St: ExtIdleNotifierV1);
wayland_client::delegate_noop!(St: OrgKdeKwinDpmsManager);
