use tauri::Window;

#[cfg(any(windows, test))]
pub(super) fn select_reward_layout(evidence: &[(usize, usize, bool)]) -> Option<usize> {
    let mut ranked = evidence.iter().enumerate().filter_map(
        |(index, &(count, matched, all_slots_read))| {
            // Three exact matches already distinguish this layout from the usual
            // two middle cards of a four-card screen, even if a title is blank.
            (matched > 0 && (matched == count || all_slots_read || matched >= 3))
                .then_some((matched, index))
        },
    ).collect::<Vec<_>>();
    ranked.sort_unstable_by_key(|&(rank, _)| std::cmp::Reverse(rank));
    let &(rank, index) = ranked.first()?;
    if ranked.get(1).is_some_and(|(other, _)| *other == rank) {
        return None;
    }
    Some(index)
}

#[cfg(test)]
#[test]
fn partial_reward_layout_requires_enough_evidence_and_no_tie() {
    assert_eq!(select_reward_layout(&[(4, 2, true), (3, 0, true), (2, 1, true)]), Some(0));
    assert_eq!(select_reward_layout(&[(4, 2, false), (3, 0, true)]), None);
    assert_eq!(select_reward_layout(&[(4, 2, true), (3, 2, true)]), None);
    assert_eq!(select_reward_layout(&[(4, 2, true), (1, 1, true)]), Some(0));
    assert_eq!(select_reward_layout(&[(4, 4, true), (2, 2, true)]), Some(0));
    assert_eq!(select_reward_layout(&[(4, 3, true), (2, 2, true)]), Some(0));
    assert_eq!(select_reward_layout(&[(4, 3, false), (2, 2, true)]), Some(0));
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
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
    const SHORTCUT_DISPLAY_WINDOW: Duration = Duration::from_secs(20);
    const SETTLE: Duration = Duration::from_millis(650);
    const RETRY: Duration = Duration::from_millis(375);
    pub(super) const FOCUS_WINDOW: Duration = Duration::from_secs(15);
    const RETRY_WINDOW: Duration = Duration::from_secs(2);

    #[derive(Clone, Copy)]
    pub(super) struct Scan {
        pub(super) trigger: &'static str,
        pub(super) detected: Instant,
        pub(super) next: Instant,
        pub(super) waiting: bool,
        first_attempt: Option<Instant>,
    }

    impl Scan {
        pub(super) fn journal(now: Instant) -> Self {
            Self {
                trigger: "journal",
                detected: now,
                waiting: false,
                first_attempt: None,
                next: now + SETTLE,
            }
        }

        pub(super) fn shortcut(now: Instant) -> Self {
            Self {
                trigger: "shortcut",
                detected: now,
                waiting: false,
                first_attempt: None,
                next: now,
            }
        }

        pub(super) fn display_deadline(self) -> Option<Instant> {
            // Journal-driven rewards remain visible until the screen closes.
            (self.trigger == "shortcut").then_some(self.detected + SHORTCUT_DISPLAY_WINDOW)
        }

        pub(super) fn ready(&mut self, now: Instant) {
            if self.trigger == "journal" {
                self.next = self.next.min(now);
            }
        }

        // A temporary focus loss must not consume the OCR retry budget.
        // Closed and PickerOpened cancel the pending scan in the journal loop.
        pub(super) fn wait_for_game(self, now: Instant) -> Option<Self> {
            (self.trigger == "journal" && now < self.detected + FOCUS_WINDOW)
                .then_some(Self { waiting: true, ..self })
        }

        pub(super) fn started(mut self, now: Instant) -> Self {
            self.first_attempt.get_or_insert(now);
            self.waiting = false;
            self
        }

        pub(super) fn retry(self, now: Instant) -> Option<Self> {
            let next = now + RETRY;
            (self.trigger == "journal" && next <= self.first_attempt.unwrap_or(self.detected) + RETRY_WINDOW)
                .then_some(Self { next, ..self })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn journal_display_uses_the_close_signal_instead_of_the_capture_deadline() {
            let start = Instant::now();
            let journal = Scan::journal(start);
            assert_eq!(journal.display_deadline(), None);
            assert!(Scan::shortcut(start).display_deadline().unwrap() > start + WINDOW);
        }

        #[test]
        fn focus_can_return_after_the_last_normal_retry() {
            let now = Instant::now();
            let scan = Scan::journal(now);
            let delayed = now + Duration::from_secs(3);
            assert!(scan.retry(delayed).is_none());
            let resumed = scan.wait_for_game(delayed).unwrap().started(delayed);
            assert!(resumed.next <= delayed);
            assert!(resumed.retry(delayed).is_some());
            assert!(scan.wait_for_game(now + WINDOW).is_some());
            assert!(scan.wait_for_game(now + FOCUS_WINDOW).is_none());
            assert!(Scan::shortcut(now).wait_for_game(now).is_none());
        }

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
    use super::scan_schedule::{Scan, FOCUS_WINDOW, WINDOW};
    use super::*;
    use crate::{
        overlay_view::{self, PanelContent},
        relic_picker, reward_capture, reward_ocr,
        reward_signals::{RewardSignal, RewardTail},
    };
    use std::{
        cell::RefCell,
        fs::File,
        io::Write,
        path::PathBuf,
        sync::{
            atomic::{AtomicBool, AtomicU8, Ordering},
            Arc, Mutex,
        },
        time::{Duration, Instant, SystemTime},
    };
    use tauri::Manager;
    use wfhelper_rust::{
        overlay::{foreground_game, Overlay, RewardCards},
        reward_frame::{capture_foreground_game, CaptureShortcut},
    };

    #[derive(Default)]
    pub(crate) struct Session(
        Mutex<Option<Arc<AtomicBool>>>,
        Mutex<Option<ScanStatus>>,
        AtomicU8,
        Mutex<Option<relic_picker::PickerFilters>>,
        Mutex<Option<File>>,
    );

    fn trace(window: &Window, event: &str, data: serde_json::Value) {
        let state = window.state::<Session>();
        if let Ok(mut log) = state.4.lock() {
            if let Some(log) = log.as_mut() {
                let entry = serde_json::json!({
                    "time": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    "event": event,
                    "data": data,
                });
                let _ = writeln!(log, "{entry}");
            }
        };
    }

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
        trace(window, "outcome", serde_json::json!({
            "outcome": outcome,
            "trigger": attempt.map(|(trigger, _)| trigger),
            "elapsed_ms": attempt.map(|(_, start)| start.elapsed().as_millis() as u64),
        }));
    }

    thread_local! {
        static PANEL: RefCell<Vec<Overlay>> = const { RefCell::new(Vec::new()) };
    }

    struct RewardAlignment {
        frame_size: (i32, i32),
        centers: Vec<i32>,
        top: i32,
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
                panel.borrow_mut().clear();
            })
        });
    }

    fn show(
        window: &Window,
        flag: &Arc<AtomicBool>,
        anchor: usize,
        cards: RewardCards,
        alignment: Option<RewardAlignment>,
        expires: Instant,
        attempt: (&'static str, Instant),
    ) {
        let layout = overlay_view::relic_panel_layout(window.app_handle());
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
                let Ok(hwnd) = owner.hwnd() else {
                    return false;
                };
                let overlays = if let Some(alignment) = alignment {
                    Overlay::show_rewards_under_slots(
                        hwnd.0,
                        anchor as _,
                        layout,
                        cards,
                        alignment.frame_size,
                        &alignment.centers,
                        alignment.top,
                    )
                } else {
                    Overlay::new(hwnd.0).and_then(|mut overlay| {
                        overlay.set_layout(layout)?;
                        overlay.show_rewards_in_game(anchor as _, cards)?;
                        Ok(vec![overlay])
                    })
                };
                if let Ok(overlays) = overlays {
                    *panel = overlays;
                    return true;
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
        let log_file = std::env::var_os("WFHELPER_REWARD_TRACE")
            .map(PathBuf::from)
            .or_else(|| app.path().app_log_dir().ok().map(|dir| dir.join("reward-live.jsonl")));
        if let Ok(mut log) = state.4.lock() {
            *log = log_file.and_then(|path| {
                std::fs::create_dir_all(path.parent()?).ok()?;
                File::create(path).ok()
            });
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
                    watch(window, worker, tail, shortcut);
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

    fn scan(
        window: &Window,
        scheduled: Scan,
        deadline: Instant,
    ) -> Result<(usize, RewardCards, RewardAlignment), Outcome> {
        trace(window, "capture-start", serde_json::json!({
            "trigger": scheduled.trigger,
            "elapsed_ms": scheduled.detected.elapsed().as_millis() as u64,
        }));
        let frame = capture_foreground_game().map_err(|error| {
            trace(window, "capture-error", serde_json::json!({ "error": error.to_string() }));
            Outcome::CaptureUnavailable
        })?;
        trace(window, "capture-ok", serde_json::Value::Null);
        if let Some(dir) = std::env::var_os("WFHELPER_REWARD_FRAME_DIR") {
            let path = PathBuf::from(dir).join(format!(
                "reward-{}.bmp",
                chrono::Utc::now().timestamp_millis()
            ));
            let saved = std::fs::write(&path, &frame.bmp);
            trace(window, "capture-file", serde_json::json!({
                "path": path,
                "bytes": frame.bmp.len(),
                "error": saved.err().map(|error| error.to_string()),
            }));
        }
        let (mut candidates, mut borders) =
            reward_ocr::recognize_live_layouts(&frame.bmp, deadline).map_err(|error| {
                trace(window, "ocr-error", serde_json::json!({ "error": error }));
                if Instant::now() >= deadline {
                    Outcome::Expired
                } else {
                    Outcome::Unrecognized
                }
            })?;
        let project = |candidates: &Vec<Vec<Vec<String>>>| {
            reward_capture::project_layouts(window.app_handle(), candidates.clone())
                .map_err(|error| {
                    trace(window, "catalog-error", serde_json::json!({ "error": error }));
                    Outcome::Unrecognized
                })
        };
        let mut layouts = project(&candidates)?;
        let detected_borders = borders;
        // A scenery edge can resemble a card bar. If no title corroborates it,
        // perform the usual conservative OCR layout search.
        if borders.is_some() && layouts[0].iter().all(|slot| !slot.identified()) {
            (candidates, borders) = reward_ocr::recognize_layouts(&frame.bmp, deadline, false)
                .map_err(|error| {
                    trace(window, "ocr-error", serde_json::json!({ "error": error }));
                    Outcome::Unrecognized
                })?;
            layouts = project(&candidates)?;
        }
        let candidate_counts: Vec<Vec<usize>> = candidates.iter()
            .map(|layout| layout.iter().map(Vec::len).collect())
            .collect();
        trace(window, "ocr-complete", serde_json::json!({
            "candidates_per_slot": candidate_counts,
            "border_count": detected_borders.map(|cards| cards.count),
            "used_border_count": borders.map(|cards| cards.count),
            "card_geometry": borders,
        }));
        let recognized: Vec<Vec<Option<&str>>> = layouts.iter()
            .map(|layout| layout.iter().map(reward_capture::Slot::recognized_name).collect())
            .collect();
        trace(window, "ocr-rewards", serde_json::json!({ "layouts": recognized }));
        let evidence: Vec<_> = layouts
            .iter()
            .zip(&candidate_counts)
            .map(|(slots, counts)| {
                (
                    slots.len(),
                    slots.iter().filter(|slot| slot.identified()).count(),
                    counts.iter().all(|&count| count > 0),
                )
            })
            .collect();
        let chosen = borders.map(|_| 0).or_else(|| select_reward_layout(&evidence))
            .ok_or(Outcome::Unrecognized)?;
        let mut selected = layouts.swap_remove(chosen);
        let missing: Vec<_> = selected.iter().enumerate()
            .filter_map(|(column, slot)| (!slot.identified()).then_some(column))
            .collect();
        if !missing.is_empty() {
            let readings = &mut candidates[chosen];
            let retry_error = reward_ocr::retry_reward_titles(&frame.bmp, readings, &missing, borders, deadline).err();
            let changed: Vec<_> = missing.iter().copied()
                .filter(|&column| readings[column].len() > candidate_counts[chosen][column])
                .collect();
            let mut recovered = Vec::new();
            if !changed.is_empty() {
                let retry = changed.iter().map(|&column| std::mem::take(&mut readings[column])).collect();
                if let Ok(mut retried) = reward_capture::project_layouts(window.app_handle(), vec![retry]) {
                    for (column, slot) in changed.into_iter().zip(retried.pop().unwrap_or_default()) {
                        if slot.identified() {
                            selected[column] = slot;
                            recovered.push(column + 1);
                        }
                    }
                }
            }
            trace(window, "ocr-targeted-retry", serde_json::json!({
                "columns": missing.iter().map(|column| column + 1).collect::<Vec<_>>(),
                "recovered": recovered,
                "error": retry_error,
            }));
        }
        let recognized: Vec<_> = selected.iter().map(reward_capture::Slot::recognized_name).collect();
        trace(window, "ocr-selected-layout", serde_json::json!({
            "slots": selected.len(),
            "recognized": recognized,
            "card_scale": borders.map(|cards| cards.scale),
            "card_rectangles": borders.and_then(|cards| cards.rectangles.as_ref().map(|rects| rects[..cards.count].to_vec())),
        }));
        let (centers, top) = reward_ocr::reward_slot_alignment(frame.size, selected.len(), borders);
        let alignment = RewardAlignment { frame_size: frame.size, centers, top };
        reward_capture::overlay_cards(selected)
            .map(|cards| (frame.anchor, cards, alignment))
            .map_err(|_| Outcome::Unrecognized)
    }

    fn watch(
        window: Window,
        flag: Arc<AtomicBool>,
        mut log: RewardTail,
        shortcut: Option<CaptureShortcut>,
    ) {
        let mut candidate: Option<Scan> = None;
        let mut visible: Option<(usize, Option<Instant>)> = None;
        let mut picker_visible = false;
        let mut picker_era = None;
        let mut picker_cards = None;
        let mut picker_check = Instant::now();
        let mut picker_opening = None;
        let mut pending = Vec::new();
        let mut last_poll = Instant::now();
        while flag.load(Ordering::Acquire) {
            let now = Instant::now();
            let gap = now.duration_since(last_poll);
            last_poll = now;
            if gap >= Duration::from_secs(2) {
                trace(&window, "journal-poll-gap", serde_json::json!({
                    "elapsed_ms": gap.as_millis() as u64,
                }));
            }
            let signals = match log.poll(SystemTime::now()) {
                Ok(signals) => signals,
                Err(_) => {
                    record(&window, &flag, Outcome::JournalUnavailable, None);
                    flag.store(false, Ordering::Release);
                    break;
                }
            };
            pending.extend(signals);
            if picker_opening.is_some_and(|(_, expires)| Instant::now() >= expires) {
                trace(&window, "picker-foreground-timeout", serde_json::Value::Null);
                picker_opening = None;
            }
            if picker_opening.is_some() && foreground_game().is_some() {
                if let Some((era, _)) = picker_opening.take() {
                    if !pending.iter().any(|signal| matches!(
                        signal,
                        RewardSignal::PickerClosed | RewardSignal::PickerOpened(_) | RewardSignal::Candidate
                    )) {
                        pending.push(RewardSignal::PickerOpened(era));
                    }
                }
            }
            for signal in std::mem::take(&mut pending) {
                trace(&window, "journal-signal", serde_json::json!({ "signal": format!("{signal:?}") }));
                match signal {
                    RewardSignal::Candidate => {
                        picker_opening = None;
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
                        candidate = None;
                        let Some(anchor) = foreground_game().map(|anchor| anchor as usize) else {
                            trace(&window, "picker-waiting-for-foreground", serde_json::Value::Null);
                            picker_opening = Some((log_era, Instant::now() + Duration::from_secs(8)));
                            continue;
                        };
                        let now = Instant::now();
                        let attempt = ("relic-picker", now);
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
                            trace(&window, "picker-closed-before-display", serde_json::Value::Null);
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
                                    cards,
                                    None,
                                    expires,
                                    attempt,
                                );
                                picker_visible = true;
                                visible = Some((anchor, Some(expires)));
                            }
                            _ => record(&window, &flag, Outcome::PickerUnavailable, Some(attempt)),
                        }
                    }
                    RewardSignal::PickerClosed => {
                        picker_opening = None;
                        if picker_visible {
                            picker_visible = false;
                            visible = None;
                            hide(&window);
                        }
                    }
                    RewardSignal::LoggedIn | RewardSignal::MissionEnded => {}
                }
            }
            if let Some((anchor, expires)) = visible {
                if expires.is_some_and(|deadline| Instant::now() >= deadline)
                    || foreground_game().map(|value| value as usize) != Some(anchor)
                {
                    visible = None;
                    picker_visible = false;
                    hide(&window);
                }
            }
            if picker_visible && Instant::now() >= picker_check {
                picker_check = Instant::now() + Duration::from_secs(2);
                if let Some((anchor, Some(expires))) = visible {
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
                                cards,
                                None,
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
                let expires = scheduled.detected + if scheduled.trigger == "journal" { FOCUS_WINDOW } else { WINDOW };
                let attempt = (scheduled.trigger, scheduled.detected);
                if Instant::now() >= expires {
                    record(&window, &flag, Outcome::Expired, Some(attempt));
                } else if foreground_game().is_none() {
                    if !scheduled.waiting {
                        trace(&window, "reward-waiting-for-foreground", serde_json::Value::Null);
                    }
                    candidate = scheduled.wait_for_game(Instant::now());
                    if candidate.is_none() {
                        record(&window, &flag, Outcome::CaptureUnavailable, Some(attempt));
                    }
                } else {
                    if scheduled.waiting {
                        trace(&window, "reward-foreground-restored", serde_json::Value::Null);
                    }
                    let scheduled = scheduled.started(Instant::now());
                    match scan(&window, scheduled, expires) {
                        Ok((anchor, cards, alignment)) => {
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
                                    cards,
                                    Some(alignment),
                                    expires,
                                    attempt,
                                );
                                visible = Some((anchor, scheduled.display_deadline()));
                            } else {
                                record(&window, &flag, Outcome::Expired, Some(attempt));
                            }
                        }
                        Err(outcome) => {
                            trace(&window, "capture-outcome", serde_json::json!({
                                "outcome": outcome,
                                "trigger": scheduled.trigger,
                                "elapsed_ms": scheduled.detected.elapsed().as_millis() as u64,
                            }));
                            if matches!(outcome, Outcome::CaptureUnavailable) && foreground_game().is_none() {
                                candidate = scheduled.wait_for_game(Instant::now());
                            } else if matches!(outcome, Outcome::Unrecognized | Outcome::CaptureUnavailable) {
                                candidate = scheduled.retry(Instant::now());
                            }
                            if candidate.is_none() {
                                record(&window, &flag, outcome, Some(attempt));
                            }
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
