use crate::look::{ADVANCED, PERSONALIZE};
use crate::win::*;
use crate::{kind, on_off_text, one, switch, Control, Kind};
use std::ffi::c_void;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const PUSH: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";
pub const TOASTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";
const SEARCHING: &str = r"Software\Microsoft\Windows\CurrentVersion\SearchSettings";
const START: &str = r"Software\Microsoft\Windows\CurrentVersion\Start";
const CONTENT: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const STORAGE: &str = r"Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy";
const CLIPBOARD: &str = r"Software\Microsoft\Clipboard";
const LIGHTING: &str = r"Software\Microsoft\Lighting";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const DESKTOP: &str = r"Control Panel\Desktop";
const AUTOPLAY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers";
const TYPING: &str = r"Software\Microsoft\Input\Settings";
const GAMEBAR: &str = r"Software\Microsoft\GameBar";
const CAPTURE: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";
const ACCESS: &str = r"Control Panel\Accessibility";
const KEYBOARD: &str = r"Control Panel\Keyboard";
const LANGUAGES: &str = r"Control Panel\International\User Profile";
const SPEECH: &str = r"Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy";
const ENGAGE: &str = r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement";
const ADS: &str = r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo";
const PRIVACY: &str = r"Software\Microsoft\Windows\CurrentVersion\Privacy";
const PRINTING: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Windows";

pub const KEYS: [&str; 22] = [
    PUSH, TOASTS, SEARCH, SEARCHING, START, CONTENT, STORAGE, CLIPBOARD, LIGHTING, DWM, AUTOPLAY, TYPING, GAMEBAR, CAPTURE, ACCESS, LANGUAGES, SPEECH, PRINTING, DEVELOPER, ENGAGE,
    ADS, PRIVACY,
];
const MOBILE: &str = r"Software\Microsoft\Windows\CurrentVersion\Mobility";
const DEVELOPER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings";

fn quiet() {}

fn taskbar() {
    broadcast("TraySettings");
}

fn colours() {
    broadcast("ImmersiveColorSet");
}

macro_rules! toggle {
    ($id:literal, $name:literal, $words:literal, $link:literal, $path:expr, $value:literal, $on:literal, $off:literal, $default:literal, $after:expr) => {
        kind!(
            $id,
            $name,
            $words,
            $link,
            || one(on_off(reg_dword_or($path, $value, if $default { $on } else { $off })? != $off)),
            |_, v| {
                reg_set_dword($path, $value, if v == "on" { $on } else { $off })?;
                $after();
                Ok(())
            },
            on_off_text,
            switch
        )
    };
}

macro_rules! pick {
    ($id:literal, $name:literal, $words:literal, $link:literal, $path:expr, $value:literal, $default:literal, [$($v:literal $text:literal),*], $after:expr) => {
        kind!(
            $id,
            $name,
            $words,
            $link,
            || one(reg_dword_or($path, $value, $default)?.to_string()),
            |_, v| {
                reg_set_dword($path, $value, num(v)?)?;
                $after();
                Ok(())
            },
            |v| match v { $($v => $text,)* _ => "Custom" }.into(),
            |_, _| Control::Pick(vec![$(($v.into(), $text.into())),*])
        )
    };
}

macro_rules! keys {
    ($id:literal, $name:literal, $words:literal, $link:literal, $type:ident, $get:ident, $set:ident, $flag:ident) => {
        kind!(
            $id,
            $name,
            $words,
            $link,
            || {
                let mut s = $type { cbSize: size_of::<$type>() as u32, ..Default::default() };
                unsafe { SystemParametersInfoW($get, s.cbSize, Some((&raw mut s).cast()), Default::default()) }.map_err(wes($name))?;
                one(on_off(s.dwFlags & $flag as u32 != 0))
            },
            |_, v| {
                let mut s = $type { cbSize: size_of::<$type>() as u32, ..Default::default() };
                unsafe { SystemParametersInfoW($get, s.cbSize, Some((&raw mut s).cast()), Default::default()) }.map_err(wes($name))?;
                s.dwFlags = if v == "on" { s.dwFlags | $flag as u32 } else { s.dwFlags & !($flag as u32) };
                spi_set($set, s.cbSize, Some((&raw mut s).cast()))
            },
            on_off_text,
            switch
        )
    };
}

fn suggestions(on: Option<bool>) -> R<bool> {
    const ALL: [&str; 3] = ["SubscribedContent-338393Enabled", "SubscribedContent-353694Enabled", "SubscribedContent-353696Enabled"];
    if let Some(on) = on {
        for name in ALL {
            reg_set_dword(CONTENT, name, on as u32)?;
        }
    }
    let mut any = false;
    for name in ALL {
        any |= reg_dword_or(CONTENT, name, 1)? != 0;
    }
    Ok(any)
}

const TIMES: [(u32, &str); 6] = [(5, "5 seconds"), (7, "7 seconds"), (15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes")];

pub const KINDS: &[Kind] = &[
    pick!("taskbar_align", "Taskbar alignment", "taskbar left center centre middle start button", "ms-settings:taskbar", ADVANCED, "TaskbarAl", 1, ["0" "Left", "1" "Center"], taskbar),
    pick!("taskbar_search", "Search on the taskbar", "search box icon hide", "ms-settings:taskbar", SEARCH, "SearchboxTaskbarMode", 2, ["0" "Hide", "1" "Icon only", "3" "Icon and label", "2" "Search box"], taskbar),
    toggle!("task_view", "Task View button", "taskbar virtual desktops", "ms-settings:taskbar", ADVANCED, "ShowTaskViewButton", 1, 0, true, taskbar),
    toggle!("taskbar_badges", "Badges on taskbar apps", "unread count messages", "ms-settings:taskbar", ADVANCED, "TaskbarBadges", 1, 0, true, taskbar),
    toggle!("taskbar_flash", "Flashing on taskbar apps", "blink orange attention", "ms-settings:taskbar", ADVANCED, "TaskbarFlashing", 1, 0, true, taskbar),
    toggle!("taskbar_all", "Taskbar on all screens", "monitors second multiple displays", "ms-settings:taskbar", ADVANCED, "MMTaskbarEnabled", 1, 0, false, taskbar),
    pick!("taskbar_where", "Show apps on", "taskbar multiple screens monitors", "ms-settings:taskbar", ADVANCED, "MMTaskbarMode", 0, ["0" "All taskbars", "1" "Main and where it is open", "2" "Where it is open"], taskbar),
    pick!("taskbar_group", "Combine buttons and hide labels", "taskbar group names ungroup", "ms-settings:taskbar", ADVANCED, "TaskbarGlomLevel", 0, ["0" "Always", "1" "When it is full", "2" "Never"], taskbar),
    toggle!("taskbar_corner", "Far corner shows the desktop", "show desktop peek", "ms-settings:taskbar", ADVANCED, "TaskbarSd", 1, 0, true, taskbar),
    toggle!("clock_seconds", "Seconds in the taskbar clock", "time clock tray", "ms-settings:taskbar", ADVANCED, "ShowSecondsInSystemClock", 1, 0, false, taskbar),
    toggle!("end_task", "End task from the taskbar", "kill close force developer", "ms-settings:developers", DEVELOPER, "TaskbarEndTask", 1, 0, false, taskbar),
    toggle!("phone", "Use your phone with this PC", "android iphone phone link mobile", "ms-settings:mobile-devices", MOBILE, "CrossDeviceEnabled", 1, 0, false, quiet),
    toggle!("start_recent", "Recently added apps in Start", "menu new", "ms-settings:personalization-start", START, "ShowRecentList", 1, 0, true, quiet),
    toggle!("start_most", "Most used apps in Start", "menu frequent", "ms-settings:personalization-start", START, "ShowFrequentList", 1, 0, false, quiet),
    toggle!(
        "start_files",
        "Recent files in Start and Explorer",
        "menu recommended jump list documents",
        "ms-settings:personalization-start",
        ADVANCED,
        "Start_TrackDocs",
        1,
        0,
        true,
        quiet
    ),
    toggle!(
        "start_tips",
        "Tips and app suggestions in Start",
        "menu ads recommended",
        "ms-settings:personalization-start",
        ADVANCED,
        "Start_IrisRecommendations",
        1,
        0,
        true,
        quiet
    ),
    toggle!(
        "start_account",
        "Account notifications in Start",
        "menu microsoft onedrive nag",
        "ms-settings:personalization-start",
        ADVANCED,
        "Start_AccountNotifications",
        1,
        0,
        true,
        quiet
    ),
    toggle!("snap_assist", "Suggest what to snap next", "snap assist windows", "ms-settings:multitasking", ADVANCED, "SnapAssist", 1, 0, true, quiet),
    toggle!("snap_button", "Snap layouts on the maximize button", "hover flyout", "ms-settings:multitasking", ADVANCED, "EnableSnapAssistFlyout", 1, 0, true, quiet),
    toggle!("snap_bar", "Snap layouts at the top of the screen", "drag bar", "ms-settings:multitasking", ADVANCED, "EnableSnapBar", 1, 0, true, quiet),
    toggle!("snap_groups", "Snap groups on the taskbar", "alt tab task view", "ms-settings:multitasking", ADVANCED, "EnableTaskGroups", 1, 0, true, quiet),
    toggle!("shake", "Shake a window to minimize the others", "title bar aero", "ms-settings:multitasking", ADVANCED, "DisallowShaking", 0, 1, false, quiet),
    pick!("alt_tab", "Browser tabs in Alt+Tab", "edge tabs switch", "ms-settings:multitasking", ADVANCED, "MultiTaskingAltTabFilter", 3, ["0" "All tabs", "1" "5 latest tabs", "2" "3 latest tabs", "3" "None"], quiet),
    pick!("desktops_taskbar", "Taskbar shows windows from", "virtual desktops", "ms-settings:multitasking", ADVANCED, "VirtualDesktopTaskbarFilter", 1, ["0" "All desktops", "1" "This desktop only"], quiet),
    pick!("desktops_alt_tab", "Alt+Tab shows windows from", "virtual desktops", "ms-settings:multitasking", ADVANCED, "VirtualDesktopAltTabFilter", 1, ["0" "All desktops", "1" "This desktop only"], quiet),
    toggle!("notify", "Notifications", "alerts banners toast popups", "ms-settings:notifications", PUSH, "ToastEnabled", 1, 0, true, quiet),
    toggle!("notify_sound", "Notification sounds", "ding alert", "ms-settings:notifications", TOASTS, "NOC_GLOBAL_SETTING_ALLOW_NOTIFICATION_SOUND", 1, 0, true, quiet),
    toggle!(
        "notify_lock",
        "Notifications on the lock screen",
        "private alerts",
        "ms-settings:notifications",
        TOASTS,
        "NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK",
        1,
        0,
        true,
        quiet
    ),
    toggle!(
        "notify_calls",
        "Calls and reminders on the lock screen",
        "alarms voip",
        "ms-settings:notifications",
        TOASTS,
        "NOC_GLOBAL_SETTING_ALLOW_CRITICAL_TOASTS_ABOVE_LOCK",
        1,
        0,
        true,
        quiet
    ),
    toggle!("welcome", "Welcome screen after updates", "whats new experience", "ms-settings:notifications", CONTENT, "SubscribedContent-310093Enabled", 1, 0, true, quiet),
    toggle!("tips", "Tips about Windows", "suggestions help", "ms-settings:notifications", CONTENT, "SubscribedContent-338389Enabled", 1, 0, true, quiet),
    toggle!("finish_setup", "Reminders to finish setting up", "scoobe nag account", "ms-settings:notifications", ENGAGE, "ScoobeSystemSettingEnabled", 1, 0, true, quiet),
    toggle!("storage_sense", "Storage Sense", "clean disk space automatic", "ms-settings:storagesense", STORAGE, "01", 1, 0, false, quiet),
    pick!("storage_when", "Run Storage Sense", "clean schedule", "ms-settings:storagesense", STORAGE, "2048", 0, ["0" "When space is low", "1" "Every day", "7" "Every week", "30" "Every month"], quiet),
    toggle!("storage_temp", "Clean up temporary files", "temp cache", "ms-settings:storagesense", STORAGE, "04", 1, 0, true, quiet),
    toggle!("clipboard", "Clipboard history", "copy paste win v", "ms-settings:clipboard", CLIPBOARD, "EnableClipboardHistory", 1, 0, false, quiet),
    toggle!("lighting", "Dynamic Lighting", "rgb led keyboard mouse", "ms-settings:personalization-lighting", LIGHTING, "AmbientLightingEnabled", 1, 0, true, quiet),
    toggle!(
        "lighting_accent",
        "Match lighting to the accent color",
        "rgb led colour",
        "ms-settings:personalization-lighting",
        LIGHTING,
        "UseSystemAccentColor",
        1,
        0,
        false,
        quiet
    ),
    toggle!("accent_start", "Accent color on Start and the taskbar", "colour", "ms-settings:colors", PERSONALIZE, "ColorPrevalence", 1, 0, false, colours),
    toggle!("accent_title", "Accent color on title bars", "colour window borders", "ms-settings:colors", DWM, "ColorPrevalence", 1, 0, false, colours),
    toggle!("accent_auto", "Pick the accent color from the background", "colour automatic wallpaper", "ms-settings:colors", DESKTOP, "AutoColorization", 1, 0, false, colours),
    toggle!("autoplay", "AutoPlay", "usb stick drive card", "ms-settings:autoplay", AUTOPLAY, "DisableAutoplay", 0, 1, true, quiet),
    toggle!("printer_auto", "Let Windows pick the default printer", "last used print", "ms-settings:printers", PRINTING, "LegacyDefaultPrinterMode", 0, 1, true, quiet),
    toggle!("type_suggest", "Suggestions while typing", "text prediction keyboard", "ms-settings:typing", TYPING, "EnableHwkbTextPrediction", 1, 0, false, quiet),
    toggle!("type_correct", "Autocorrect", "spelling keyboard", "ms-settings:typing", TYPING, "EnableHwkbAutocorrection", 1, 0, false, quiet),
    toggle!("type_languages", "Suggestions in several languages", "multilingual keyboard", "ms-settings:typing", TYPING, "MultilingualEnabled", 1, 0, false, quiet),
    toggle!("game_button", "Controller button opens Game Bar", "xbox guide", "ms-settings:gaming-gamebar", GAMEBAR, "UseNexusForGameBarEnabled", 1, 0, true, quiet),
    toggle!("game_mode", "Game Mode", "gaming fps performance", "ms-settings:gaming-gamemode", GAMEBAR, "AutoGameModeEnabled", 1, 0, true, quiet),
    toggle!("capture_past", "Record what happened", "clip replay background gaming", "ms-settings:gaming-gamedvr", CAPTURE, "HistoricalCaptureEnabled", 1, 0, false, quiet),
    toggle!("capture_sound", "Record sound with clips", "audio capture gaming", "ms-settings:gaming-gamedvr", CAPTURE, "AudioCaptureEnabled", 1, 0, true, quiet),
    toggle!("capture_mouse", "Show the pointer in clips", "cursor capture gaming", "ms-settings:gaming-gamedvr", CAPTURE, "CursorCaptureEnabled", 1, 0, true, quiet),
    toggle!("scrollbars", "Always show scrollbars", "scroll bar hide", "ms-settings:easeofaccess-visualeffects", ACCESS, "DynamicScrollbars", 0, 1, false, quiet),
    toggle!(
        "print_screen",
        "Print Screen opens Snipping Tool",
        "screenshot capture key",
        "ms-settings:easeofaccess-keyboard",
        KEYBOARD,
        "PrintScreenKeyForSnippingEnabled",
        1,
        0,
        true,
        quiet
    ),
    toggle!("ad_id", "Personal ads in apps", "advertising id tracking", "ms-settings:privacy-general", ADS, "Enabled", 1, 0, true, quiet),
    toggle!(
        "ad_language",
        "Let websites see your languages",
        "language list locally relevant",
        "ms-settings:privacy-general",
        LANGUAGES,
        "HttpAcceptLanguageOptOut",
        0,
        1,
        true,
        quiet
    ),
    toggle!("track_apps", "Let Windows track app launches", "start search results improve", "ms-settings:privacy-general", ADVANCED, "Start_TrackProgs", 1, 0, true, quiet),
    toggle!(
        "tailored",
        "Tailored experiences",
        "diagnostic data ads tips",
        "ms-settings:privacy-feedback",
        PRIVACY,
        "TailoredExperiencesWithDiagnosticDataEnabled",
        1,
        0,
        true,
        quiet
    ),
    toggle!("online_speech", "Online speech recognition", "voice microsoft cloud", "ms-settings:privacy-speech", SPEECH, "HasAccepted", 1, 0, false, quiet),
    toggle!("search_history", "Search history on this PC", "searches device", "ms-settings:search-permissions", SEARCHING, "IsDeviceSearchHistoryEnabled", 1, 0, true, quiet),
    toggle!(
        "search_cloud",
        "Search your Microsoft account",
        "cloud onedrive outlook bing",
        "ms-settings:search-permissions",
        SEARCHING,
        "IsMSACloudSearchEnabled",
        1,
        0,
        true,
        quiet
    ),
    toggle!("search_highlights", "Search highlights", "bing pictures news", "ms-settings:search-permissions", SEARCHING, "IsDynamicSearchBoxEnabled", 1, 0, true, quiet),
    pick!("safe_search", "SafeSearch", "adult filter web", "ms-settings:search-permissions", SEARCHING, "SafeSearchMode", 1, ["0" "Off", "1" "Moderate", "2" "Strict"], quiet),
    kind!(
        "settings_ads",
        "Suggested content in Settings",
        "ads tips recommendations",
        "ms-settings:privacy-general",
        || one(on_off(suggestions(None)?)),
        |_, v| suggestions(Some(v == "on")).map(drop),
        on_off_text,
        switch
    ),
    kind!(
        "notify_time",
        "Notifications stay for",
        "duration seconds dismiss longer",
        "ms-settings:easeofaccess-visualeffects",
        || one(spi_get::<u32>(SPI_GETMESSAGEDURATION)?.to_string()),
        |_, v| spi_set(SPI_SETMESSAGEDURATION, 0, Some(num(v)? as usize as *mut c_void)),
        |v| TIMES.iter().find(|t| t.0.to_string() == v).map_or(format!("{v} seconds"), |t| t.1.into()),
        |_, _| Control::Pick(TIMES.iter().map(|t| (t.0.to_string(), t.1.into())).collect())
    ),
    kind!(
        "caret",
        "Text cursor thickness",
        "caret blinking line typing",
        "ms-settings:easeofaccess-cursor",
        || one(spi_get::<u32>(SPI_GETCARETWIDTH)?.to_string()),
        |_, v| spi_set(SPI_SETCARETWIDTH, 0, Some(num(v)?.clamp(1, 20) as usize as *mut c_void)),
        |v| v.into(),
        crate::slide::<1, 20>
    ),
    kind!(
        "key_hints",
        "Underline access keys",
        "keyboard alt shortcut letters",
        "ms-settings:easeofaccess-keyboard",
        || one(on_off(spi_get::<windows::core::BOOL>(SPI_GETKEYBOARDCUES)?.as_bool())),
        |_, v| spi_set(SPI_SETKEYBOARDCUES, 0, Some((v == "on") as usize as *mut c_void)),
        on_off_text,
        switch
    ),
    keys!("filter_keys", "Filter Keys", "slow keys ignore short repeated", "ms-settings:easeofaccess-keyboard", FILTERKEYS, SPI_GETFILTERKEYS, SPI_SETFILTERKEYS, FKF_FILTERKEYSON),
    keys!("toggle_keys", "Toggle Keys", "caps lock num lock sound beep", "ms-settings:easeofaccess-keyboard", TOGGLEKEYS, SPI_GETTOGGLEKEYS, SPI_SETTOGGLEKEYS, TKF_TOGGLEKEYSON),
    keys!("mouse_keys", "Mouse Keys", "number pad move pointer", "ms-settings:easeofaccess-mouse", MOUSEKEYS, SPI_GETMOUSEKEYS, SPI_SETMOUSEKEYS, MKF_MOUSEKEYSON),
];
