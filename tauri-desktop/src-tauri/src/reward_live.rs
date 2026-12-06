use tauri::Window;

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Outcome {
    Waiting,
    CaptureUnavailable,
    Unrecognized,
    Expired,
    DisplayFailed,
    Displayed,
    JournalUnavailable,
    PickerUnavailable,
}

#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct ScanStatus {
    outcome: Outcome,
    trigger: Option<&'static str>,
    elapsed_ms: Option<u64>,
}

#[tauri::command]
pub(crate) fn reward_live_status(window: Window) -> Option<ScanStatus> {
    #[cfg(windows)]
    return native::status(&window);
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

#[tauri::command]
pub(crate) async fn reward_live_active(window: Window) -> bool {
    #[cfg(windows)]
    return native::active(&window);
    #[cfg(not(windows))]
    {
        let _ = window;
        false
    }
}

#[tauri::command]
pub(crate) async fn set_reward_live(window: Window, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    return native::set(window, enabled).await;
    #[cfg(not(windows))]
    {
        let _ = (window, enabled);
        Err("La capture en mission est disponible sous Windows.".into())
    }
}

#[tauri::command]
pub(crate) fn set_relic_picker_players(window: Window, players: u8) -> Result<(), String> {
    if !(1..=4).contains(&players) {
        return Err("Indique entre un et quatre joueurs.".into());
    }
    #[cfg(windows)]
    native::set_picker_players(&window, players);
    #[cfg(not(windows))]
    let _ = window;
    Ok(())
}

#[tauri::command]
pub(crate) fn set_relic_picker_filters(
    window: Window,
    filters: Option<crate::relic_picker::PickerFilters>,
) -> Result<(), String> {
    if window.label() != "main" || filters.as_ref().is_some_and(|filters| !filters.valid()) {
        return Err("Filtres de sélection des reliques invalides.".into());
    }
    #[cfg(windows)]
    native::set_picker_filters(&window, filters);
    Ok(())
}

#[tauri::command]
pub(crate) async fn preview_live_relic_picker(window: Window, show: bool) -> Result<(), String> {
    #[cfg(windows)]
    return native::preview_picker(window, show).await;
    #[cfg(not(windows))]
    {
        let _ = (window, show);
        Err("L’aperçu natif est disponible sous Windows.".into())
    }
}

#[cfg(any(windows, test))]
mod scan_schedule {
    use std::time::{Duration, Instant};

    pub(super) const WINDOW: Duration = Duration::from_secs(8);
    const SETTLE: Duration = Duration::from_millis(650);
    const RETRY: Duration = Duration::from_millis(375);
    const RETRY_WINDOW: Duration = Duration::from_secs(2);

    #[derive(Clone, Copy)]
    pub(super) struct Scan {
        pub(super) trigger: &'static str,
        pub(super) detected: Instant,
        pub(super) next: Instant,
    }

    impl Scan {
        pub(super) fn journal(now: Instant) -> Self {
            Self {
                trigger: "journal",
                detected: now,
                next: now + SETTLE,
            }
        }

        pub(super) fn shortcut(now: Instant) -> Self {
            Self {
                trigger: "shortcut",
                detected: now,
                next: now,
            }
        }

        pub(super) fn ready(&mut self, now: Instant) {
            if self.trigger == "journal" {
                self.next = self.next.min(now);
            }
        }

        pub(super) fn retry(self, now: Instant) -> Option<Self> {
            let next = now + RETRY;
            (self.trigger == "journal" && next <= self.detected + RETRY_WINDOW)
                .then_some(Self { next, ..self })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn icon_ready_accelerates_only_a_pending_journal_scan_and_retry_is_bounded() {
            let now = Instant::now();
            let mut scan = Scan::journal(now);
            assert_eq!(scan.next, now + SETTLE);
            scan.ready(now + Duration::from_millis(200));
            assert_eq!(scan.next, now + Duration::from_millis(200));
            let retry = scan.retry(scan.next).unwrap();
            assert_eq!(retry.next, scan.next + RETRY);
            assert_eq!(retry.detected, now);
            assert!(retry.retry(now + RETRY_WINDOW).is_none());
            assert!(Scan::shortcut(now).retry(now).is_none());
        }
    }
}

#[cfg(windows)]
pub(crate) mod native {
    use super::scan_schedule::{Scan, WINDOW};
    use super::*;
    use crate::{
        overlay_view::{self, PanelContent},
        relic_picker, reward_capture, reward_ocr,
        reward_signals::{RewardSignal, RewardTail},
    };
    use std::{
        cell::RefCell,
        path::PathBuf,
        sync::{
            atomic::{AtomicBool, AtomicU8, Ordering},
            Arc, Mutex,
        },
        time::{Duration, Instant, SystemTime},
    };
    use tauri::Manager;
    use wfhelper_rust::{
        overlay::{foreground_game, Layout, Overlay, RewardCards},
        reward_frame::{capture_foreground_game, CaptureShortcut},
    };

    #[derive(Default)]
    pub(crate) struct Session(
        Mutex<Option<Arc<AtomicBool>>>,
        Mutex<Option<ScanStatus>>,
        AtomicU8,
        Mutex<Option<relic_picker::PickerFilters>>,
    );

    pub(super) fn set_picker_players(window: &Window, players: u8) {
        window
            .state::<Session>()
            .2
            .store(players, Ordering::Relaxed);
    }

    fn picker_players(window: &Window) -> u8 {
        window.state::<Session>().2.load(Ordering::Relaxed).max(1)
    }

    pub(super) fn set_picker_filters(window: &Window, filters: Option<relic_picker::PickerFilters>) {
        if let Ok(mut current) = window.state::<Session>().3.lock() {
            *current = filters;
        }
    }

    fn picker_filters(window: &Window) -> relic_picker::PickerFilters {
        window.state::<Session>().3.lock().ok()
            .and_then(|current| current.clone()).unwrap_or_default()
    }

    pub(super) async fn preview_picker(window: Window, show: bool) -> Result<(), String> {
        let content = if show {
            let app = window.app_handle().clone();
            let players = picker_players(&window);
            let filters = picker_filters(&window);
            Some(
                tauri::async_runtime::spawn_blocking(move || {
                    reward_capture::prepare_catalog(&app)?;
                    relic_picker::prewarm(app.clone());
                    relic_picker::cards(&app, None, players, &filters).map(PanelContent::Rewards)
                })
                .await
                .map_err(|error| error.to_string())??,
            )
        } else {
            None
        };
        overlay_view::show_native_preview(window, content, overlay_view::OverlayPanel::Relics).await
    }

    pub(super) fn status(window: &Window) -> Option<ScanStatus> {
        *window.state::<Session>().1.lock().ok()?
    }

    fn record(
        window: &Window,
        flag: &Arc<AtomicBool>,
        outcome: Outcome,
        attempt: Option<(&'static str, Instant)>,
    ) {
        let state = window.state::<Session>();
        if !state.0.lock().is_ok_and(|session| {
            session
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, flag))
        }) {
            return;
        }
        if let Ok(mut status) = state.1.lock() {
            *status = Some(ScanStatus {
                outcome,
                trigger: attempt.map(|(trigger, _)| trigger),
                elapsed_ms: attempt.map(|(_, start)| start.elapsed().as_millis() as u64),
            });
        };
    }

    thread_local! {
        static PANEL: RefCell<Option<Overlay>> = const { RefCell::new(None) };
    }

    pub(super) fn active(window: &Window) -> bool {
        window.state::<Session>().0.lock().is_ok_and(|session| {
            session
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
        })
    }

    pub(crate) fn stop(window: &Window) {
        if let Ok(mut session) = window.state::<Session>().0.lock() {
            if let Some(flag) = session.take() {
                flag.store(false, Ordering::Release);
            }
        }
        hide(window);
    }

    fn hide(window: &Window) {
        let _ = window.run_on_main_thread(|| {
            PANEL.with(|panel| {
                panel.borrow_mut().take();
            })
        });
    }

    fn show(
        window: &Window,
        flag: &Arc<AtomicBool>,
        anchor: usize,
        layout: Layout,
        content: PanelContent,
        expires: Instant,
        attempt: (&'static str, Instant),
    ) {
        let owner = window.clone();
        let flag = Arc::clone(flag);
        let _ = window.run_on_main_thread(move || {
            if !flag.load(Ordering::Acquire)
                || Instant::now() >= expires
                || foreground_game().map(|value| value as usize) != Some(anchor)
            {
                record(&owner, &flag, Outcome::Expired, Some(attempt));
                return;
            }
            let displayed = PANEL.with(|panel| {
                let mut panel = panel.borrow_mut();
                if let Ok(hwnd) = owner.hwnd() {
                    if let Ok(mut overlay) = Overlay::new(hwnd.0) {
                        if overlay.set_layout(layout).is_err() {
                            return false;
                        }
                        let result = match content {
                            PanelContent::Text(title, body) => {
                                overlay.show_in_game(anchor as _, &title, &body)
                            }
                            PanelContent::Rewards(cards) => {
                                overlay.show_rewards_in_game(anchor as _, cards)
                            }
                        };
                        if result.is_ok() {
                            *panel = Some(overlay);
                            return true;
                        }
                    }
                }
                false
            });
            record(
                &owner,
                &flag,
                if displayed {
                    Outcome::Displayed
                } else {
                    Outcome::DisplayFailed
                },
                Some(attempt),
            );
        });
    }

    pub(super) async fn set(window: Window, enabled: bool) -> Result<(), String> {
        let app = window.app_handle().clone();
        if !enabled {
            stop(&window);
            return Ok(());
        }
        let layout = overlay_view::overlay_layout(app.clone(), Some(overlay_view::OverlayPanel::Relics)).await?.native();
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or("Dossier local de Warframe indisponible.")?
            .join("Warframe")
            .join("EE.log");
        let state = app.state::<Session>();
        let flag = Arc::new(AtomicBool::new(true));
        {
            let mut session = state.0.lock().map_err(|error| error.to_string())?;
            if session
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
            {
                return Ok(());
            }
            *session = Some(Arc::clone(&flag));
        }
        record(&window, &flag, Outcome::Waiting, None);
        let worker = Arc::clone(&flag);
        let catalog_app = app.clone();
        let prepared = tauri::async_runtime::spawn_blocking(move || {
            reward_capture::prepare_catalog(&catalog_app)?;
            RewardTail::open(path)
                .map_err(|error| format!("Journal Warframe indisponible · {error}"))
        })
        .await
        .map_err(|error| error.to_string())
        .and_then(|result| result);
        let tail = match prepared {
            Ok(tail) => tail,
            Err(error) => {
                worker.store(false, Ordering::Release);
                return Err(error);
            }
        };
        if flag.load(Ordering::Acquire) {
            relic_picker::prewarm(app);
            let (registered, mut status) = tauri::async_runtime::channel(1);
            std::thread::Builder::new()
                .name("wfhelper-reward-watch".into())
                .spawn(move || {
                    // A shortcut already registered by another application does not prevent log watching.
                    let shortcut = CaptureShortcut::register().ok();
                    let _ = registered.try_send(());
                    watch(window, worker, tail, layout, shortcut);
                })
                .map_err(|error| {
                    flag.store(false, Ordering::Release);
                    error.to_string()
                })?;
            status
                .recv()
                .await
                .ok_or("Impossible de démarrer le suivi du journal.")?;
        }
        Ok(())
    }

    fn scan(window: &Window, deadline: Instant) -> Result<(usize, RewardCards), Outcome> {
        let frame = capture_foreground_game().map_err(|_| Outcome::CaptureUnavailable)?;
        let candidates =
            reward_ocr::recognize_frame_layouts(&frame.bmp, deadline).map_err(|_| {
                if Instant::now() >= deadline {
                    Outcome::Expired
                } else {
                    Outcome::Unrecognized
                }
            })?;
        let layouts = reward_capture::project_layouts(window.app_handle(), candidates)
            .map_err(|_| Outcome::Unrecognized)?;
        let mut complete = layouts.into_iter().filter(|slots| {
            !slots.is_empty() && slots.iter().all(reward_capture::Slot::identified)
        });
        let selected = complete.next().ok_or(Outcome::Unrecognized)?;
        if complete.next().is_some() {
            return Err(Outcome::Unrecognized);
        }
        reward_capture::overlay_cards(selected)
            .map(|cards| (frame.anchor, cards))
            .map_err(|_| Outcome::Unrecognized)
    }

    fn watch(
        window: Window,
        flag: Arc<AtomicBool>,
        mut log: RewardTail,
        layout: Layout,
        shortcut: Option<CaptureShortcut>,
    ) {
        let mut candidate: Option<Scan> = None;
        let mut visible: Option<(usize, Instant)> = None;
        let mut picker_visible = false;
        let mut picker_era = None;
        let mut picker_cards = None;
        let mut picker_check = Instant::now();
        let mut pending = Vec::new();
        while flag.load(Ordering::Acquire) {
            let signals = match log.poll(SystemTime::now()) {
                Ok(signals) => signals,
                Err(_) => {
                    record(&window, &flag, Outcome::JournalUnavailable, None);
                    flag.store(false, Ordering::Release);
                    break;
                }
            };
            pending.extend(signals);
            for signal in std::mem::take(&mut pending) {
                match signal {
                    RewardSignal::Candidate => {
                        if picker_visible {
                            picker_visible = false;
                            visible = None;
                            hide(&window);
                        }
                        candidate = Some(Scan::journal(Instant::now()));
                    }
                    RewardSignal::Ready => {
                        if let Some(scan) = &mut candidate {
                            scan.ready(Instant::now());
                        }
                    }
                    RewardSignal::Closed => {
                        candidate = None;
                        if !picker_visible && visible.take().is_some() {
                            hide(&window);
                        }
                    }
                    RewardSignal::PickerOpened(log_era) => {
                        let Some(anchor) = foreground_game().map(|anchor| anchor as usize) else {
                            continue;
                        };
                        let now = Instant::now();
                        let attempt = ("relic-picker", now);
                        candidate = None;
                        relic_picker::prewarm(window.app_handle().clone());
                        picker_era = log_era.or_else(|| {
                            let frame = capture_foreground_game().ok()?;
                            if frame.anchor != anchor {
                                return None;
                            }
                            reward_ocr::recognize_picker_era(
                                &frame.bmp,
                                now + Duration::from_secs(2),
                            )
                            .ok()
                            .flatten()
                        });
                        // OCR may have taken long enough for the selector to close.
                        match log.poll(SystemTime::now()) {
                            Ok(signals) => pending.extend(signals),
                            Err(_) => {
                                record(&window, &flag, Outcome::JournalUnavailable, None);
                                flag.store(false, Ordering::Release);
                                break;
                            }
                        }
                        if pending.contains(&RewardSignal::PickerClosed)
                            || pending.contains(&RewardSignal::Candidate)
                        {
                            continue;
                        }
                        match relic_picker::cards(
                            window.app_handle(),
                            picker_era,
                            picker_players(&window),
                        &picker_filters(&window),
                        ) {
                            Ok(cards) => {
                                let expires = now + Duration::from_secs(90);
                                picker_cards = Some(cards.clone());
                                picker_check = now + Duration::from_secs(2);
                                show(
                                    &window,
                                    &flag,
                                    anchor,
                                    layout,
                                    PanelContent::Rewards(cards),
                                    expires,
                                    attempt,
                                );
                                picker_visible = true;
                                visible = Some((anchor, expires));
                            }
                            _ => record(&window, &flag, Outcome::PickerUnavailable, Some(attempt)),
                        }
                    }
                    RewardSignal::PickerClosed => {
                        if picker_visible {
                            picker_visible = false;
                            visible = None;
                            hide(&window);
                        }
                    }
                }
            }
            if let Some((anchor, expires)) = visible {
                if Instant::now() >= expires
                    || foreground_game().map(|value| value as usize) != Some(anchor)
                {
                    visible = None;
                    picker_visible = false;
                    hide(&window);
                }
            }
            if picker_visible && Instant::now() >= picker_check {
                picker_check = Instant::now() + Duration::from_secs(2);
                if let Some((anchor, expires)) = visible {
                    if let Ok(cards) = relic_picker::cards(
                        window.app_handle(),
                        picker_era,
                        picker_players(&window),
                        &picker_filters(&window),
                    ) {
                        if picker_cards.as_ref() != Some(&cards) {
                            picker_cards = Some(cards.clone());
                            show(
                                &window,
                                &flag,
                                anchor,
                                layout,
                                PanelContent::Rewards(cards),
                                expires,
                                ("relic-picker", Instant::now()),
                            );
                        }
                    }
                }
            }
            if shortcut.as_ref().is_some_and(CaptureShortcut::pressed)
                && foreground_game().is_some()
            {
                if picker_visible {
                    picker_visible = false;
                    visible = None;
                    hide(&window);
                }
                candidate = Some(Scan::shortcut(Instant::now()));
            }
            if let Some(scheduled) = candidate.filter(|scan| scan.next <= Instant::now()) {
                candidate = None;
                let expires = scheduled.detected + WINDOW;
                let attempt = (scheduled.trigger, scheduled.detected);
                match scan(&window, expires) {
                    Ok((anchor, cards)) => {
                        let still_open = log.poll(SystemTime::now()).is_ok_and(|signals| {
                            let open = !signals.iter().any(|signal| {
                                matches!(
                                    signal,
                                    RewardSignal::Closed | RewardSignal::PickerOpened(_)
                                )
                            });
                            pending.extend(signals);
                            open
                        });
                        if still_open && flag.load(Ordering::Acquire) && Instant::now() < expires {
                            show(
                                &window,
                                &flag,
                                anchor,
                                layout,
                                PanelContent::Rewards(cards),
                                expires,
                                attempt,
                            );
                            visible = Some((anchor, expires));
                        } else {
                            record(&window, &flag, Outcome::Expired, Some(attempt));
                        }
                    }
                    Err(outcome) => {
                        if matches!(outcome, Outcome::Unrecognized | Outcome::CaptureUnavailable)
                            && foreground_game().is_some()
                        {
                            candidate = scheduled.retry(Instant::now());
                        }
                        if candidate.is_none() {
                            record(&window, &flag, outcome, Some(attempt));
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        if !active(&window) {
            hide(&window);
        }
    }
}
