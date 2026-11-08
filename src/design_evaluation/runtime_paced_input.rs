//! Four printable keys for the owned launcher's cadence experiment. No arbitrary
//! text, modifiers, coordinate events, native input or operator session target.
use super::runtime::{Evaluator, Mounted, RootOwner};
use crate::platform::gpui_event_simulator as simulator;
use crate::protocol::{
    AutomationTargetIdentitySnapshot, AutomationWindowTarget, Message, SimulatedGpuiEvent,
};
use anyhow::{ensure, Context as _, Result};
use gpui::Focusable;
use serde_json::{json, Value};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

impl Evaluator {
    pub(super) fn paced_chat_keys(
        &mut self,
        request_id: &str,
        target: &AutomationWindowTarget,
        original: &AutomationTargetIdentitySnapshot,
        mounted: &Mounted,
        interval_ms: u16,
    ) -> Result<Value> {
        ensure!(
            crate::runtime_policy::owned_evaluation().is_some(),
            "owned_policy_missing"
        );
        ensure!(
            mounted.fixture_id == "main.launcher-cold",
            "cold_launcher_fixture_required"
        );
        ensure!(
            matches!(interval_ms, 30 | 60 | 120),
            "invalid_paced_chat_interval"
        );
        ensure!(
            matches!(target, AutomationWindowTarget::Instance { id, generation }
            if id == &mounted.info.id && Some(*generation) == mounted.info.generation),
            "exact_instance_required"
        );
        let RootOwner::Main(main) = &mounted.owner else {
            anyhow::bail!("main_owner_required")
        };
        const WORD: &str = "chat";
        let epoch = Instant::now();
        let deadline = epoch + Duration::from_secs(3);
        let period = Duration::from_millis(interval_ms.into());
        let mut first_submission: Option<Instant> = None;
        let mut deliveries = Vec::with_capacity(WORD.len());
        for (i, ch) in WORD.char_indices() {
            // A person typing at a fixed cadence doesn't wait for the previous
            // key to finish rendering before starting the next interval. Anchor
            // the producer to its first accepted send, not to callback latency.
            // Both the actual sends and actual GPUI deliveries are graded.
            let scheduled = first_submission.map(|start| start + period * i as u32);
            if let Some(due) = scheduled {
                while Instant::now() < due {
                    self.tick(true)?; // timers, providers and production painting continue
                    ensure!(Instant::now() < deadline, "paced_chat_deadline");
                    std::thread::sleep(
                        due.saturating_duration_since(Instant::now())
                            .min(Duration::from_millis(2)),
                    );
                }
            }
            let mut refusals = 0;
            loop {
                ensure!(Instant::now() < deadline, "paced_chat_deadline");
                let expected = self.identity(target)?;
                ensure!(
                    original.window_id == expected.window_id
                        && original.window_generation == expected.window_generation
                        && original.target_generation == expected.target_generation
                        && original.surface_generation == expected.surface_generation
                        && original.app_view_variant == expected.app_view_variant
                        && original.theme_revision == expected.theme_revision,
                    "paced_chat_owner_changed"
                );
                let key_id = format!("owned-cadence:{request_id}:{i}:{refusals}");
                let event = SimulatedGpuiEvent::KeyDown {
                    key: ch.to_string(),
                    modifiers: Vec::new(),
                    text: Some(ch.to_string()),
                };
                let mut message = Message::SimulateGpuiEvent {
                    request_id: key_id.clone(),
                    target: Some(target.clone()),
                    event: event.clone(),
                    deadline_unix_ms: None,
                    expected: Some(expected),
                    expected_frame: None,
                };
                let ordinary = crate::gpui_dispatch_precondition(&mut message, main.downgrade())
                    .context("paced_chat_missing_validator")?;
                let delivered = Rc::new(Cell::new(None));
                let at_event = Rc::clone(&delivered);
                let owner = main.clone();
                let handle = mounted.handle;
                let guard_reason = Rc::new(Cell::new("not_delivered"));
                let reason_at_delivery = Rc::clone(&guard_reason);
                let completed_catalogue_marker = self.bootstrap.root.join("superwhisper.app");
                let guard: simulator::GpuiDispatchPrecondition =
                    Box::new(move |info, window, cx| {
                        // The dispatcher maps several validator refusals to one public code.
                        // Preserve the actual distinction before deciding if re-observation is safe.
                        if let Err(error) = ordinary(info, window, cx) {
                            reason_at_delivery.set(if error == "stale_target_identity" {
                                "stale_target_identity"
                            } else {
                                "ordinary_refusal"
                            });
                            return Err(error);
                        }
                        reason_at_delivery.set("window_identity");
                        if !window.is_owned_hidden()
                            || window.window_handle() != handle
                            || Instant::now() >= deadline
                        {
                            return Err("paced_chat_window_unavailable".into());
                        }
                        let app = owner.read(cx);
                        let field = app.gpui_input_state.read(cx);
                        let launcher = &app.one_window;
                        reason_at_delivery.set("inactive_cold_fixture");
                        if !matches!(app.current_view, crate::AppView::ScriptList)
                            || app.show_actions_popup
                            || launcher.in_view()
                            || launcher.is_away()
                            || launcher.staged().is_some()
                            || launcher.agent_owns()
                            || launcher.list().owned
                            || launcher.holds().live().next().is_some()
                            || app.main_services.owned_sources().is_none()
                            || app
                                .apps
                                .iter()
                                .any(|app| app.path == completed_catalogue_marker)
                        {
                            return Err("paced_chat_view_changed".into());
                        }
                        reason_at_delivery.set("input_focus_changed");
                        if !field.focus_handle(cx).is_focused(window) {
                            return Err("paced_chat_input_focus_changed".into());
                        }
                        reason_at_delivery.set("prefix_changed");
                        if field.value().as_ref() != &WORD[..i]
                            || app.filter_text != WORD[..i]
                            || launcher.text() != &WORD[..i]
                            || field.cursor() != i
                            || field.selected_range() != (i..i)
                        {
                            return Err("paced_chat_prefix_changed".into());
                        }
                        reason_at_delivery.set("validated");
                        // No yield between this sample and apply_simulated_event on that same window.
                        at_event.set(Some(Instant::now()));
                        Ok(())
                    });
                let sent = Instant::now();
                let ticket = simulator::dispatch_gpui_event(
                    &key_id,
                    Some(target),
                    event,
                    None,
                    Some(guard),
                    &mut self.cx.app.borrow_mut(),
                )
                .context("paced_chat_request_refused")?;
                let result = loop {
                    self.tick(true)?;
                    if let Some(result) = ticket.try_completed() {
                        break result;
                    }
                    // Dropping the ticket cancels pending work on every early return.
                    ensure!(Instant::now() < deadline, "paced_chat_deadline");
                    std::thread::sleep(Duration::from_millis(1));
                };
                if !result.success
                    && result.error_code.as_deref() == Some("stale_target_identity")
                    && guard_reason.get() == "stale_target_identity" // a changed view, focus or prefix is terminal
                    && delivered.get().is_none()
                    && refusals < 2
                {
                    refusals += 1;
                    continue; // pre-effect refusal only; final scope/prefix are checked afresh
                }
                ensure!(
                    result.success
                        && result.dispatch_completed
                        && !result.dispatch_scheduled
                        && result.resolved_window_id.as_deref() == Some(mounted.info.id.as_str()),
                    "paced_chat_dispatch_failed:{i}:{refusals}:{}:{}",
                    result.error_code.as_deref().unwrap_or("unacknowledged"),
                    guard_reason.get()
                );
                let at = delivered
                    .get()
                    .context("paced_chat_missing_dispatch_clock")?;
                let cx = self.cx.app.borrow();
                let app = main.read(&cx);
                ensure!(
                    app.filter_text == WORD[..=i]
                        && app.gpui_input_state.read(&cx).value().as_ref() == &WORD[..=i],
                    "paced_chat_prefix_not_delivered"
                );
                deliveries.push(json!({"index":i,"length":i+1,"refusedBeforeDelivery":refusals,
                    "scheduledUs":(scheduled.unwrap_or(sent)-epoch).as_micros() as u64,
                    "sentUs":(sent-epoch).as_micros() as u64,"deliveredUs":(at-epoch).as_micros() as u64,
                    "confirmedUs":epoch.elapsed().as_micros() as u64}));
                first_submission.get_or_insert(sent);
                break;
            }
        }
        Ok(
            json!({"kind":"ownedPacedChat","intervalMs":interval_ms,"clock":"monotonic-before-gpui-delivery","deliveries":deliveries}),
        )
    }
}
