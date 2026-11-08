//! Inspect the production AppKit menu *without* installing a status item or showing a menu on
//! the desktop. A selection must match the previously observed native rows and produce exactly
//! the corresponding muda event. Only in-app destinations are selectable here.
use super::{MenuEvent, TrayManager, TrayMenuAction, TrayShortcuts, UpdateState};
use anyhow::{ensure, Context, Result};
use cocoa::base::{id, nil};
use objc::runtime::{BOOL, YES};
use objc::{class, msg_send, sel, sel_impl};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::CStr,
    os::raw::c_char,
    sync::{Arc, RwLock},
};

fn text(string: id) -> Result<String> {
    ensure!(string != nil, "missing_menu_string");
    // The retained menu owns its item and its NSString throughout this call.
    let bytes: *const c_char = unsafe { msg_send![string, UTF8String] };
    ensure!(!bytes.is_null(), "missing_menu_utf8");
    Ok(unsafe { CStr::from_ptr(bytes) }.to_str()?.to_owned())
}

pub fn observe(
    config: &crate::config::Config,
    title: Option<&str>,
    expected: Option<&str>,
) -> Result<(Value, Option<TrayMenuAction>)> {
    ensure!(
        crate::runtime_policy::is_owned_evaluation(),
        "owned_menu_runtime_required"
    );
    let main: BOOL = unsafe { msg_send![class!(NSThread), isMainThread] };
    ensure!(main == YES, "main_thread_required_for_appkit_menu");
    ensure!(
        title.is_some() == expected.is_some(),
        "menu_digest_and_title_required_together"
    );
    let update = Arc::new(RwLock::new(UpdateState::Idle));
    let (menu, _, _) = TrayManager::create_menu(&update, &TrayShortcuts::from_config(config))?;
    let native = menu.ns_menu() as id;
    ensure!(native != nil, "missing_native_tray_menu");
    let count: isize = unsafe { msg_send![native, numberOfItems] };
    ensure!((1..=48).contains(&count), "unexpected_native_menu_size");
    let mut rows = Vec::new();
    for index in 0..count {
        let item: id = unsafe { msg_send![native, itemAtIndex: index] };
        ensure!(item != nil, "missing_native_menu_item");
        let separator: BOOL = unsafe { msg_send![item, isSeparatorItem] };
        if separator == YES {
            rows.push(json!({"index":index,"separator":true}));
            continue;
        }
        let label: id = unsafe { msg_send![item, title] };
        let key: id = unsafe { msg_send![item, keyEquivalent] };
        let enabled: BOOL = unsafe { msg_send![item, isEnabled] };
        let mask: usize = unsafe { msg_send![item, keyEquivalentModifierMask] };
        let key = text(key)?;
        let modifiers: Vec<_> = [
            (17, "shift"),
            (18, "control"),
            (19, "option"),
            (20, "command"),
        ]
        .into_iter()
        .filter(|(bit, _)| !key.is_empty() && mask & (1usize << bit) != 0)
        .map(|(_, label)| label)
        .collect();
        rows.push(json!({"index":index,"title":text(label)?,"enabled":enabled==YES,"key":key,"modifiers":modifiers}));
    }
    let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&rows)?));
    let mut report = json!({"source":"detachedProductionNSMenu","menuDigest":digest,"rows":rows,"statusItemInstalled":false,"desktopInput":false,"nativeEvent":false});
    let Some(title) = title else {
        return Ok((report, None));
    };
    ensure!(expected == Some(digest.as_str()), "native_menu_changed");
    let mut found = rows.iter().filter(|r| r["title"].as_str() == Some(title));
    let row = found.next().context("menu_title_not_present")?;
    ensure!(found.next().is_none(), "ambiguous_menu_title");
    ensure!(row["enabled"] == true, "menu_item_disabled");
    let allowed = match title {
        "Open Today" => TrayMenuAction::OpenNotes,
        "Open AI" => TrayMenuAction::OpenAgentChat,
        "About Script Kit" => TrayMenuAction::OpenAbout,
        "Reload Scripts" => TrayMenuAction::ReloadScripts,
        "Open Script Kit" => TrayMenuAction::OpenScriptKit,
        "Current App Commands…" => TrayMenuAction::OpenCurrentAppCommands,
        _ => anyhow::bail!("menu_destination_outside_owned_scope"),
    };
    let index = row["index"].as_i64().context("missing_native_menu_index")? as isize;
    let receiver = MenuEvent::receiver();
    ensure!(receiver.is_empty(), "unexpected_prior_menu_event");
    // Sends to the retained menu item's own target. Never pops up the menu, installs it in
    // NSStatusBar, looks up a foreground application, or sends a host keyboard/mouse event.
    let _: () = unsafe { msg_send![native, performActionForItemAtIndex: index] };
    let event = receiver.try_recv().context("no_native_menu_event")?;
    ensure!(
        TrayManager::action_from_event(&event) == Some(allowed) && receiver.is_empty(),
        "native_menu_event_mismatch"
    );
    report["nativeEvent"] = json!(true);
    report["title"] = json!(title);
    Ok((report, Some(allowed)))
}
