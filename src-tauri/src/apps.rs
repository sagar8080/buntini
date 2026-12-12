//! Apps on this Mac that Buntini can work with, each only after the user allows it in
//! Settings → Apps. No accounts and nothing online: Buntini talks to the apps already
//! here, through AppleScript (values always passed as arguments, never as script text)
//! and, for Calendar, Reminders and Contacts, the `buntini-fm` helper (EventKit, so
//! repeating events are included, and CNContactStore). macOS still asks once per app
//! before the first use.
//!
//! Reading (email, the day's events, open reminders, notes, people in Contacts, what's
//! playing, open browser tabs and the Safari page) plus playback controls and switching
//! tabs run straight away
//! for an allowed app; anything that adds or writes goes through the approval sheet in
//! `actions.rs`. Private and incognito browser windows are skipped wherever the browser
//! says which they are.
use crate::{privacy::Share, types::Settings};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    /// What Buntini can do with it, in plain words for Settings.
    pub can: &'static [&'static str],
    /// The model tools this app unlocks (reads here, writes in `actions.rs`).
    pub tools: &'static [&'static str],
    /// The kind of data it reads, for what external models may see.
    pub share: Option<Share>,
    /// Something the user should know before allowing it.
    pub note: Option<&'static str>,
}

pub const APPS: [App; 24] = [
    App { id: "mail", name: "Mail", can: &["Read", "draft replies"], tools: &["read_mail", "draft_email", "reply_email"], share: Some(Share::Mail), note: None },
    App { id: "calendar", name: "Calendar", can: &["Read", "add and move events"], tools: &["read_calendar", "add_calendar_event", "update_calendar_event"], share: Some(Share::Calendar), note: None },
    App { id: "reminders", name: "Reminders", can: &["Read", "add", "complete"], tools: &["read_reminders", "add_reminder", "complete_reminder", "reschedule_reminder"], share: Some(Share::Calendar), note: None },
    App { id: "notes", name: "Notes", can: &["Find", "write notes"], tools: &["find_notes", "create_note", "append_to_note"], share: Some(Share::Notes), note: None },
    App { id: "contacts", name: "Contacts", can: &["Find people"], tools: &["find_contact"], share: Some(Share::Contacts), note: None },
    App { id: "messages", name: "Messages", can: &["Send texts", "unread count"], tools: &["send_message"], share: None, note: None },
    // Chat apps: only the unread count their Dock icon shows, in the island (island/unread.rs).
    App { id: "whatsapp", name: "WhatsApp", can: &["Unread count"], tools: &[], share: None, note: None },
    App { id: "telegram", name: "Telegram", can: &["Unread count"], tools: &[], share: None, note: None },
    App { id: "signal", name: "Signal", can: &["Unread count"], tools: &[], share: None, note: None },
    App { id: "discord", name: "Discord", can: &["Unread count"], tools: &[], share: None, note: None },
    App { id: "slack", name: "Slack", can: &["Unread count"], tools: &[], share: None, note: None },
    App { id: "facetime", name: "FaceTime", can: &["Start calls"], tools: &["start_call"], share: None, note: None },
    App { id: "music", name: "Music", can: &["Now playing", "playback"], tools: &["control_music"], share: Some(Share::Music), note: None },
    App { id: "spotify", name: "Spotify", can: &["Now playing", "playback"], tools: &["control_music"], share: Some(Share::Music), note: None },
    App { id: "tv", name: "TV", can: &["Now playing", "playback"], tools: &["control_music"], share: Some(Share::Music), note: None },
    // Not an app: whatever else macOS says plays (media/system.rs). Its name is translated in
    // Settings.
    App { id: OTHER_PLAYERS, name: "Other players", can: &["Now playing", "playback"], tools: &[], share: Some(Share::Music), note: None },
    App { id: "photos", name: "Photos", can: &["Find and show photos"], tools: &[], share: Some(Share::Photos), note: None },
    App { id: "shortcuts", name: "Shortcuts", can: &["Find", "run"], tools: &["list_shortcuts", "run_shortcut"], share: Some(Share::Shortcuts), note: None },
    App { id: "safari", name: "Safari", can: &["Tabs", "read pages", "Now playing"], tools: &["browser_tabs", "switch_tab", "read_page"], share: Some(Share::Browser), note: Some("Sees private windows too") },
    App { id: "chrome", name: "Google Chrome", can: &["Open tabs", "Now playing"], tools: &["browser_tabs", "switch_tab"], share: Some(Share::Browser), note: None },
    App { id: "brave", name: "Brave Browser", can: &["Open tabs", "Now playing"], tools: &["browser_tabs", "switch_tab"], share: Some(Share::Browser), note: None },
    App { id: "edge", name: "Microsoft Edge", can: &["Open tabs", "Now playing"], tools: &["browser_tabs", "switch_tab"], share: Some(Share::Browser), note: None },
    App { id: "arc", name: "Arc", can: &["Open tabs", "Now playing"], tools: &["browser_tabs", "switch_tab"], share: Some(Share::Browser), note: None },
    App { id: "mac_settings", name: "System Settings", can: &["Wallpaper", "Dock", "appearance", "Wi-Fi", "Finder"], tools: &["change_mac_setting"], share: None, note: None },
];

pub const BROWSERS: [&str; 5] = ["safari", "chrome", "brave", "edge", "arc"];

/// Chat apps Buntini only counts unread messages for; there's nothing a model can do with them.
pub const COUNTED_ONLY: [&str; 5] = ["whatsapp", "telegram", "signal", "discord", "slack"];

/// Podcasts, VLC, IINA, Books and anything else that tells macOS what it plays, in the island.
pub const OTHER_PLAYERS: &str = "other_players";

/// Apps whose playback `control_music` reads and changes.
pub const PLAYERS: [&str; 3] = ["music", "spotify", "tv"];

/// A player's name, and the script that reads and changes it.
fn player_script(app: &str) -> (&'static str, &'static str) {
    match app {
        "spotify" => ("Spotify", SPOTIFY),
        "tv" => ("TV", TV),
        _ => ("Music", MUSIC),
    }
}

/// "from Severance, Season 1, Episode 2" for a show; nothing for a film.
fn from_show(show: &str, episode: &str) -> String {
    match (show.trim(), episode.trim()) {
        ("", _) => String::new(),
        (show, "") => format!(" from {show}"),
        (show, episode) => format!(" from {show}, {episode}"),
    }
}

/// App read/control schemas. The workflow controller requires durable approval
/// for playback mutations and tab switching; now_playing remains a read.
pub const READ_TOOLS: [&str; 10] = [
    "read_mail",
    "read_calendar",
    "read_reminders",
    "find_notes",
    "find_contact",
    "list_shortcuts",
    "control_music",
    "browser_tabs",
    "switch_tab",
    "read_page",
];

pub fn app(id: &str) -> Option<&'static App> {
    APPS.iter().find(|app| app.id == id)
}

pub fn installed(app: &App) -> bool {
    app.id == OTHER_PLAYERS || crate::actions::find_app(app.name).is_some()
}

pub fn allowed(settings: &Settings, id: &str) -> bool {
    settings.apps.iter().any(|allowed| allowed == id)
}

/// The app a call uses: music and browser calls may name theirs; every other tool
/// belongs to one app. Tab calls that name no browser use every allowed browser.
pub fn for_call(tool: &str, args: &Map<String, Value>) -> Option<&'static App> {
    match tool {
        "control_music" => app(args.get("app").and_then(Value::as_str).unwrap_or("music")),
        "browser_tabs" | "switch_tab" => app(args
            .get("browser")
            .and_then(Value::as_str)
            .unwrap_or("safari")),
        _ => APPS.iter().find(|app| app.tools.contains(&tool)),
    }
}

/// Which player a playback call means. Saying "Spotify", "Apple Music" or the TV, a
/// show, an episode or a film decides it; otherwise the model's choice if it made one;
/// otherwise the allowed app that's open, preferring Spotify, then TV when it alone is
/// open. Small models often leave the app out or pick the wrong one.
pub fn player(settings: &Settings, prompt: &str, chosen: Option<&str>) -> &'static str {
    let said = prompt.to_lowercase();
    if said.contains("spotify") {
        return "spotify";
    }
    if said.contains("apple music") || said.contains("music app") || said.contains("itunes") {
        return "music";
    }
    let usable = |id: &str| app(id).is_some_and(|app| allowed(settings, id) && installed(app));
    let words: Vec<&str> = said.split(|c: char| !c.is_alphanumeric()).collect();
    let watching = ["tv", "show", "episode", "episodes", "movie", "film", "series", "watching"];
    if usable("tv") && words.iter().any(|word| watching.contains(word)) {
        return "tv";
    }
    match chosen {
        Some("spotify") if usable("spotify") => return "spotify",
        Some("tv") if usable("tv") => return "tv",
        Some("music") if usable("music") && !usable("spotify") => return "music",
        _ => {}
    }
    let running = |bundle: &str| {
        std::process::Command::new("/usr/bin/pgrep")
            .args(["-xq", bundle])
            .status()
            .is_ok_and(|status| status.success())
    };
    if usable("tv") && running("TV") && !running("Music") && !running("Spotify") {
        return "tv";
    }
    match (usable("spotify"), usable("music")) {
        (true, true) if running("Music") && !running("Spotify") => "music",
        (false, true) => "music",
        _ => "spotify",
    }
}

/// Allowed, installed browsers a tab call may look in.
fn browsers_for(settings: &Settings, args: &Map<String, Value>) -> Vec<&'static App> {
    let named = args.get("browser").and_then(Value::as_str);
    usable(settings)
        .into_iter()
        .filter(|app| BROWSERS.contains(&app.id) && named.is_none_or(|id| id == app.id))
        .collect()
}

/// Whether the user allowed the app behind this call, and it is on this Mac.
pub fn permits(settings: &Settings, tool: &str, args: &Map<String, Value>) -> bool {
    match tool {
        "open_app" | "open_link" => true,
        "browser_tabs" | "switch_tab" => !browsers_for(settings, args).is_empty(),
        _ => for_call(tool, args).is_some_and(|app| allowed(settings, app.id) && installed(app)),
    }
}

/// Allowed, installed apps whose tools a model may be offered, with the data each reads.
pub fn usable(settings: &Settings) -> Vec<&'static App> {
    APPS.iter()
        .filter(|app| allowed(settings, app.id) && installed(app))
        .collect()
}

/// One line for the model: which apps it can use, and which the user could still allow.
pub fn prompt_line(settings: &Settings) -> String {
    // Unread-only chat apps and "Other players" only show in the island; there's nothing a model
    // can do with them.
    let (here, missing): (Vec<&App>, Vec<&App>) =
        APPS.iter().filter(|app| !COUNTED_ONLY.contains(&app.id) && app.id != OTHER_PLAYERS).partition(|app| installed(app));
    let (yes, no): (Vec<&App>, Vec<&App>) =
        here.into_iter().partition(|app| allowed(settings, app.id));
    let mut line = String::new();
    if !yes.is_empty() {
        line += &format!(
            " Apps you may use for the user: {}.",
            yes.iter()
                .map(|app| app.name)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !no.is_empty() {
        line += &format!(" Not allowed yet: {}. If they ask for one of those, say they can allow it in Settings → Apps.", no.iter().map(|app| app.name).collect::<Vec<_>>().join(", "));
    }
    if !missing.is_empty() {
        line += &format!(
            " Not installed on this Mac: {}. If they ask for one of those, say it isn’t installed.",
            missing
                .iter()
                .map(|app| app.name)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    line
}

fn text(args: &Map<String, Value>, key: &str, max: usize) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if value.trim().is_empty() => Ok(None),
        Some(Value::String(value))
            if value.trim().chars().count() <= max && !value.chars().any(char::is_control) =>
        {
            Ok(Some(value.trim().to_string()))
        }
        _ => Err(format!("{key} must be text of up to {max} characters.")),
    }
}

/// Checks and normalises a read or playback call. Unknown keys are refused.
pub fn validate(tool: &str, args: &Value) -> Result<Map<String, Value>, String> {
    let args = args.as_object().ok_or("Arguments must be an object.")?;
    let allowed: &[&str] = match tool {
        "read_mail" => &["query", "unread", "limit"],
        "read_calendar" => &["day", "until"],
        "read_reminders" => &[],
        "find_notes" => &["query"],
        "find_contact" => &["name"],
        "list_shortcuts" => &["query"],
        "control_music" => &["app", "action", "query"],
        "browser_tabs" => &["browser", "query"],
        "switch_tab" => &["browser", "query"],
        "read_page" => &[],
        _ => return Err(format!("“{tool}” isn’t an app Buntini can use.")),
    };
    if let Some(extra) = args.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("{tool} doesn’t take “{extra}”."));
    }
    let mut out = Map::new();
    match tool {
        "read_mail" => {
            if let Some(query) = text(args, "query", 100)? {
                out.insert("query".into(), query.into());
            }
            let unread = match args.get("unread") {
                None => false,
                Some(Value::Bool(unread)) => *unread,
                _ => return Err("unread must be true or false.".into()),
            };
            out.insert("unread".into(), json!(unread));
            let limit = match args.get("limit") {
                None => 5,
                Some(limit) => limit
                    .as_u64()
                    .ok_or("limit must be a positive whole number.")?
                    .clamp(1, 20),
            };
            out.insert("limit".into(), json!(limit));
        }
        "read_calendar" => {
            let today = chrono::Local::now().date_naive();
            let day = match text(args, "day", 10)? {
                Some(day) => chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                    .map_err(|_| "Use a day like 2026-10-23.")?,
                None => today,
            };
            if (day - today).num_days().abs() > 366 {
                return Err("Pick a day within a year of today.".into());
            }
            out.insert("day".into(), day.format("%Y-%m-%d").to_string().into());
            if let Some(until) = text(args, "until", 10)? {
                let until = chrono::NaiveDate::parse_from_str(&until, "%Y-%m-%d").map_err(|_| "Use a day like 2026-10-23.")?;
                if until < day || (until - today).num_days() > 366 {
                    return Err("Pick days within a year of today.".into());
                }
                out.insert("until".into(), until.format("%Y-%m-%d").to_string().into());
            }
        }
        "find_notes" => {
            out.insert(
                "query".into(),
                text(args, "query", 100)?
                    .ok_or("Say what to look for in your notes.")?
                    .into(),
            );
        }
        "find_contact" => {
            let name = text(args, "name", 100)?.ok_or("Say whose contact to find.")?;
            // The helper takes the name as its last argument; it is never an option.
            if name.starts_with('-') {
                return Err("Say whose contact to find, by name or email address.".into());
            }
            out.insert("name".into(), name.into());
        }
        "list_shortcuts" => {
            if let Some(query) = text(args, "query", 100)? {
                out.insert("query".into(), query.into());
            }
        }
        "control_music" => {
            let selected = text(args, "app", 10)?;
            let app = selected.as_deref().unwrap_or("music");
            if !PLAYERS.contains(&app) {
                return Err("Playback works with Music, Spotify or TV.".into());
            }
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .ok_or("Say what to do: now_playing, play, pause, next or previous.")?;
            if !["now_playing", "play", "pause", "next", "previous"].contains(&action) {
                return Err(
                    "Music controls are now_playing, play, pause, next and previous.".into(),
                );
            }
            out.insert("app".into(), app.into());
            out.insert("action".into(), action.into());
            if action == "play" {
                if let Some(query) = text(args, "query", 100)? {
                    out.insert("query".into(), query.into());
                }
            }
        }
        "browser_tabs" | "switch_tab" => {
            if let Some(browser) = text(args, "browser", 10)? {
                if !BROWSERS.contains(&browser.as_str()) {
                    return Err("Tabs work with Safari, Chrome, Brave, Edge and Arc.".into());
                }
                out.insert("browser".into(), browser.into());
            }
            match text(args, "query", 100)? {
                Some(query) => {
                    out.insert("query".into(), query.into());
                }
                None if tool == "switch_tab" => {
                    return Err(
                        "Say which tab to switch to, by words from its title or address.".into(),
                    )
                }
                None => {}
            }
        }
        _ => {}
    }
    Ok(out)
}

// Shared AppleScript helpers: a sortable timestamp, and text with tabs and line breaks
// flattened so each result stays on one tab-separated line.
const HELPERS: &str = r#"on pad(n)
  return text -2 thru -1 of ("0" & n)
end pad
on stamp(d)
  return (year of d as text) & "-" & my pad((month of d) as integer) & "-" & my pad(day of d) & " " & my pad(hours of d) & ":" & my pad(minutes of d)
end stamp
on clean(t)
  if t is missing value then return ""
  set AppleScript's text item delimiters to {tab, return, linefeed}
  set parts to text items of (t as text)
  set AppleScript's text item delimiters to " "
  set t to parts as text
  set AppleScript's text item delimiters to ""
  return t
end clean
"#;
// Inbox messages from the last N days (optionally unread, or matching sender/subject):
// time, message ID, read, sender, subject, Mail-local numeric ID. Mail filters natively, so this stays quick.
const MAIL_LIST: &str = r#"on run argv
  set q to item 1 of argv
  set cutoff to (current date) - ((item 3 of argv) as integer) * days
  set out to {}
  tell application "Mail"
    if q is not "" and item 2 of argv is "1" then
      set found to (messages of inbox whose date received > cutoff and read status is false and (subject contains q or sender contains q))
    else if q is not "" then
      set found to (messages of inbox whose date received > cutoff and (subject contains q or sender contains q))
    else if item 2 of argv is "1" then
      set found to (messages of inbox whose date received > cutoff and read status is false)
    else
      set found to (messages of inbox whose date received > cutoff)
    end if
    repeat with m in found
      set end of out to my stamp(date received of m) & tab & my clean(message id of m) & tab & (read status of m as text) & tab & my clean(sender of m) & tab & my clean(subject of m) & tab & my clean(id of m)
      if (count of out) ≥ 300 then exit repeat
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (count of found as text) & tab & (count of out as text) & tab & "true"
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
// The opening of each message, by its Mail-local numeric ID (message headers can duplicate).
const MAIL_TEXT: &str = r#"on run argv
  set out to {}
  tell application "Mail"
    repeat with mid in argv
      try
        set c to content of (first message of inbox whose id is (mid as integer))
        set originalLength to length of c
        if originalLength > 500 then set c to text 1 thru 500 of c
        set end of out to my clean(mid) & tab & my clean(c) & tab & (originalLength as text)
      end try
    end repeat
  end tell
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
const NOTES_FIND: &str = r#"on run argv
  set q to item 1 of argv
  set out to {}
  tell application "Notes"
    -- Notes titled with the words first, then notes that only mention them.
    set found to (notes whose name contains q) & (notes whose name does not contain q and plaintext contains q)
    -- Notes can refuse `container of` a note, so deleted notes are known by the
    -- Recently Deleted folders' own lists instead.
    set deletedIDs to {}
    repeat with f in (folders whose name is "Recently Deleted")
      set deletedIDs to deletedIDs & (id of notes of f)
    end repeat
    repeat with n in found
      -- A deleted note is not one to read or add to. It still counts as found, so the
      -- result says it is partial rather than that nothing else matched.
      if deletedIDs does not contain (id of n) then
        set t to plaintext of n
        set originalLength to length of t
        if originalLength > 400 then set t to text 1 thru 400 of t
        set end of out to my stamp(modification date of n) & tab & my clean(id of n) & tab & my clean(name of n) & tab & my clean(t) & tab & (originalLength as text)
      end if
      if (count of out) ≥ 6 then exit repeat
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (count of found as text) & tab & (count of out as text) & tab & "true"
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
// Notes changed in the last N days, for the memory index: modified time, ID, title and
// the first 1,500 characters of plain text (at most 300 notes).
const NOTES_RECENT: &str = r#"on run argv
  set cutoff to (current date) - ((item 1 of argv) as integer) * days
  set out to {}
  tell application "Notes"
    set found to (notes whose modification date > cutoff)
    repeat with n in found
      set t to plaintext of n
      if t is missing value then set t to ""
      if length of t > 1500 then set t to text 1 thru 1500 of t
      set end of out to my stamp(modification date of n) & tab & my clean(id of n) & tab & my clean(name of n) & tab & my clean(t)
      if (count of out) ≥ 300 then exit repeat
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (count of found as text) & tab & (count of out as text) & tab & "true"
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
// argv: action, query. Asking what's playing never launches the app.
const MUSIC: &str = r#"on run argv
  set act to item 1 of argv
  set q to item 2 of argv
  if (act is "now_playing" or act is "read_evidence") and application "Music" is not running then return "closed"
  tell application "Music"
    if act is "now_playing" or act is "read_evidence" then
      if player state is stopped then return "stopped"
      set trackId to ""
      if act is "read_evidence" then
        try
          set trackId to persistent ID of current track
        end try
      end if
      set result to (player state as text) & tab & my clean(name of current track) & tab & my clean(artist of current track) & tab & my clean(album of current track)
      if act is "read_evidence" then return result & tab & my clean(trackId) & tab & "__buntini_end__"
      return result
    else if act is "pause" then
      pause
    else if act is "next" then
      next track
    else if act is "previous" then
      previous track
    else if q is "" then
      play
    else
      try
        play playlist q
        return "playlist" & tab & q
      end try
      set found to (search library playlist 1 for q)
      if found is {} then return "notfound"
      play item 1 of found
      return "track" & tab & my clean(name of item 1 of found) & tab & my clean(artist of item 1 of found)
    end if
  end tell
  return "ok"
end run
"#;
// argv: action, query. Shows answer their name, the show and "Season 1, Episode 2" where
// Music answers a track, its artist and album; playing by name searches the TV library.
const TV: &str = r#"on run argv
  set act to item 1 of argv
  set q to item 2 of argv
  if (act is "now_playing" or act is "read_evidence") and application "TV" is not running then return "closed"
  tell application "TV"
    if act is "now_playing" or act is "read_evidence" then
      if player state is stopped then return "stopped"
      set trackId to ""
      set showName to ""
      set episodeName to ""
      if act is "read_evidence" then
        try
          set trackId to persistent ID of current track
        end try
      end if
      try
        set showName to show of current track
        set seasonNumber to season number of current track
        set episodeNumber to episode number of current track
        if seasonNumber > 0 and episodeNumber > 0 then set episodeName to "Season " & seasonNumber & ", Episode " & episodeNumber
      end try
      -- Something streaming may not be a track TV can describe; its stream title is.
      set trackName to ""
      try
        set trackName to name of current track
      on error
        try
          set trackName to current stream title
        end try
      end try
      set result to (player state as text) & tab & my clean(trackName) & tab & my clean(showName) & tab & my clean(episodeName)
      if act is "read_evidence" then return result & tab & my clean(trackId) & tab & "__buntini_end__"
      return result
    else if act is "pause" then
      pause
    else if act is "next" then
      next track
    else if act is "previous" then
      previous track
    else if q is "" then
      play
    else
      set found to (search library playlist 1 for q)
      if found is {} then return "notfound"
      play item 1 of found
      set showName to ""
      try
        set showName to show of item 1 of found
      end try
      return "track" & tab & my clean(name of item 1 of found) & tab & my clean(showName)
    end if
  end tell
  return "ok"
end run
"#;
// argv: action, query (already a spotify:search: address). Spotify can't search from
// AppleScript, so a request to play something opens its search; `skills::music::press_play`
// then presses play on the best match.
const SPOTIFY: &str = r#"on run argv
  set act to item 1 of argv
  set q to item 2 of argv
  if (act is "now_playing" or act is "read_evidence") and application "Spotify" is not running then return "closed"
  tell application "Spotify"
    if act is "now_playing" or act is "read_evidence" then
      if player state is stopped then return "stopped"
      set trackId to ""
      if act is "read_evidence" then
        try
          set trackId to id of current track
        end try
      end if
      set result to (player state as text) & tab & my clean(name of current track) & tab & my clean(artist of current track) & tab & my clean(album of current track)
      if act is "read_evidence" then return result & tab & my clean(trackId) & tab & "__buntini_end__"
      return result
    else if act is "pause" then
      pause
    else if act is "next" then
      next track
    else if act is "previous" then
      previous track
    else if q is "" then
      play
    else
      open location q
      activate
      return "search"
    end if
  end tell
  return "ok"
end run
"#;

// Browser tabs. "APP" is replaced with the browser's name from `APPS`, never user text;
// the search words arrive in argv. Nothing launches a browser that isn't open. Each line:
// window number, whether the tab is the one showing, title, address.
const CHROMIUM_TABS: &str = r#"on run argv
  set q to item 1 of argv
  set out to {}
  set total to 0
  set completeRead to true
  if application "APP" is not running then return "__buntini_summary__" & tab & "0" & tab & "0" & tab & "true"
  tell application "APP"
    set wi to 0
    repeat with w in windows
      set wi to wi + 1
      if mode of w is not "incognito" then
        set showing to active tab index of w
        set ti to 0
        repeat with t in tabs of w
          set ti to ti + 1
          set n to my clean(title of t)
          set u to my clean(URL of t)
          if q is "" or n contains q or u contains q then
            set total to total + 1
            if (count of out) < 80 then
              set windowId to ""
              set tabId to ""
              try
              set windowId to my clean(id of w)
              set tabId to my clean(id of t)
              end try
              set end of out to (wi as text) & tab & (ti as text) & tab & ((ti = showing) as text) & tab & n & tab & u & tab & windowId & tab & tabId
            end if
          end if
        end repeat
      end if
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (total as text) & tab & (count of out as text) & tab & (completeRead as text)
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
const CHROMIUM_SWITCH: &str = r#"on run argv
  set q to item 1 of argv
  if application "APP" is not running then return ""
  tell application "APP"
    repeat with w in windows
      if mode of w is not "incognito" then
        set ti to 0
        repeat with t in tabs of w
          set ti to ti + 1
          if (title of t contains q) or (URL of t contains q) then
            set active tab index of w to ti
            set index of w to 1
            activate
            return my clean(title of t)
          end if
        end repeat
      end if
    end repeat
  end tell
  return ""
end run
"#;
const ARC_TABS: &str = r#"on run argv
  set q to item 1 of argv
  set out to {}
  set total to 0
  set completeRead to true
  if application "Arc" is not running then return "__buntini_summary__" & tab & "0" & tab & "0" & tab & "true"
  tell application "Arc"
    set wi to 0
    repeat with w in windows
      set wi to wi + 1
      if not (incognito of w) then
        set ti to 0
        repeat with t in tabs of w
          set ti to ti + 1
          set n to my clean(title of t)
          set u to my clean(URL of t)
          if q is "" or n contains q or u contains q then
            set total to total + 1
            if (count of out) < 80 then
              set windowId to ""
              set tabId to ""
              try
                set tabId to ""
              end try
              set end of out to (wi as text) & tab & (ti as text) & tab & "unknown" & tab & n & tab & u & tab & windowId & tab & tabId
            end if
          end if
        end repeat
      end if
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (total as text) & tab & (count of out as text) & tab & (completeRead as text)
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
const ARC_SWITCH: &str = r#"on run argv
  set q to item 1 of argv
  if application "Arc" is not running then return ""
  tell application "Arc"
    repeat with w in windows
      if not (incognito of w) then
        repeat with t in tabs of w
          if (title of t contains q) or (URL of t contains q) then
            tell t to select
            activate
            return my clean(title of t)
          end if
        end repeat
      end if
    end repeat
  end tell
  return ""
end run
"#;
// Safari can't say which windows are private (Settings says so before it's allowed).
const SAFARI_TABS: &str = r#"on run argv
  set q to item 1 of argv
  set out to {}
  set total to 0
  set completeRead to true
  if application "Safari" is not running then return "__buntini_summary__" & tab & "0" & tab & "0" & tab & "true"
  tell application "Safari"
    set wi to 0
    repeat with w in windows
      set wi to wi + 1
      try
        set showing to index of current tab of w
        set ti to 0
        repeat with t in tabs of w
          set ti to ti + 1
          set n to my clean(name of t)
          set u to my clean(URL of t)
          if q is "" or n contains q or u contains q then
            set total to total + 1
            if (count of out) < 80 then
              set windowId to ""
              set tabId to ""
              try
              set windowId to my clean(id of w)
              end try
              set end of out to (wi as text) & tab & (ti as text) & tab & ((ti = showing) as text) & tab & n & tab & u & tab & windowId & tab & tabId
            end if
          end if
        end repeat
      on error
        set completeRead to false
      end try
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (total as text) & tab & (count of out as text) & tab & (completeRead as text)
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
const SAFARI_SWITCH: &str = r#"on run argv
  set q to item 1 of argv
  if application "Safari" is not running then return ""
  tell application "Safari"
    repeat with w in windows
      try
        repeat with t in tabs of w
          if (name of t contains q) or (URL of t contains q) then
            set current tab of w to t
            set index of w to 1
            activate
            return my clean(name of t)
          end if
        end repeat
      end try
    end repeat
  end tell
  return ""
end run
"#;
// The page showing in Safari's front window: title and address, then its text.
const SAFARI_PAGE: &str = r#"on run argv
  if application "Safari" is not running then return "closed"
  tell application "Safari"
    if (count of documents) is 0 then return "none"
    set d to front document
    set n to my clean(name of d)
    set u to my clean(URL of d)
    set t to text of d
  end tell
  if t is missing value then set t to ""
  set originalLength to length of t
  if originalLength > 8000 then set t to text 1 thru 8000 of t
  return n & tab & u & tab & (originalLength as text) & linefeed & t
end run
"#;

// Unreplied inbox messages from the last N days, newest 60 first by Mail's order: time,
// Mail-local numeric ID, read, flagged, whether a To recipient is one of the user's own
// account addresses, how many To recipients, sender, subject, Message-ID (so a reply to
// one of them can be checked against the same email later). Then a count summary.
const MAIL_TRIAGE: &str = r#"on run argv
  set cutoff to (current date) - ((item 1 of argv) as integer) * days
  set out to {}
  tell application "Mail"
    set mine to {}
    repeat with a in accounts
      try
        set mine to mine & (email addresses of a)
      end try
    end repeat
    set found to (messages of inbox whose date received > cutoff and was replied to is false)
    set total to count of found
    repeat with m in found
      set toMe to "unknown"
      set toCount to 0
      try
        set recipientsTo to to recipients of m
        set toCount to count of recipientsTo
        if (count of mine) > 0 then
          set toMe to "false"
          repeat with r in recipientsTo
            if (address of r) is in mine then set toMe to "true"
          end repeat
        end if
      end try
      set end of out to my stamp(date received of m) & tab & my clean(id of m) & tab & (read status of m as text) & tab & (flagged status of m as text) & tab & toMe & tab & (toCount as text) & tab & my clean(sender of m) & tab & my clean(subject of m) & tab & my clean(message id of m)
      if (count of out) ≥ 60 then exit repeat
    end repeat
  end tell
  set end of out to "__buntini_summary__" & tab & (total as text) & tab & (count of out as text) & tab & "true"
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;
// The message selected in Mail's front viewer: time, message ID, sender, subject, Mail-local
// numeric ID, body length and how many are selected, then the opening of its body.
const MAIL_SELECTED: &str = r#"on run argv
  if application "Mail" is not running then return "closed"
  tell application "Mail"
    set picked to selection
    if (count of picked) is 0 then return "none"
    set m to item 1 of picked
    set c to content of m
    if c is missing value then set c to ""
    set originalLength to length of c
    if originalLength > 4000 then set c to text 1 thru 4000 of c
    return my stamp(date received of m) & tab & my clean(message id of m) & tab & my clean(sender of m) & tab & my clean(subject of m) & tab & my clean(id of m) & tab & (originalLength as text) & tab & ((count of picked) as text) & linefeed & c
  end tell
end run
"#;
// The items selected in Finder's front window, as POSIX paths, one per line (at most 20).
const FINDER_SELECTED: &str = r#"on run argv
  if application "Finder" is not running then return ""
  tell application "Finder" to set picked to selection
  set out to {}
  repeat with f in picked
    set end of out to POSIX path of (f as alias)
    if (count of out) ≥ 20 then exit repeat
  end repeat
  set AppleScript's text item delimiters to linefeed
  return out as text
end run
"#;

/// Whether a read may open its app. Background work (the memory index, the automatic
/// morning brief) uses `IfRunning`, so Mail and Notes never open or start syncing unless
/// the user asked for something that needs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    IfRunning,
    Allow,
}

impl Launch {
    /// What a read for the request under way may do. A routine's run (nobody at the
    /// window, `controller::headless`) leaves a closed Mail or Notes closed; a request the
    /// user just made may open the app it asked about.
    pub fn for_request() -> Self {
        if crate::controller::headless() {
            Launch::IfRunning
        } else {
            Launch::Allow
        }
    }
}

/// What a guarded script returns when its app is closed.
const NOT_RUNNING_SENTINEL: &str = "__buntini_not_running__";
/// The end of the error a guarded read gives when its app is closed.
pub const NOT_RUNNING: &str = "isn’t open, so I left it closed.";

/// Whether a read failed only because its app was closed and was left that way.
/// A background read that stopped short of an app without trying: closed, or not allowed yet.
pub fn left_alone(error: &str) -> bool {
    is_not_running(error) || error.ends_with(NOT_ALLOWED_YET)
}

pub fn is_not_running(error: &str) -> bool {
    error.ends_with(NOT_RUNNING)
}

/// The script as `launch` allows: `IfRunning` returns the sentinel before any `tell`
/// could open a closed app.
fn guarded(source: &'static str, app: &str, launch: Launch) -> std::borrow::Cow<'static, str> {
    match launch {
        Launch::Allow => source.into(),
        Launch::IfRunning => source
            .replacen(
                "on run argv\n",
                &format!("on run argv\n  if application \"{app}\" is not running then return \"{NOT_RUNNING_SENTINEL}\"\n"),
                1,
            )
            .into(),
    }
}

/// Runs a script that `guarded` may stop early, as an `Err` naming the closed app.
const NOT_ALLOWED_YET: &str = "hasn’t been allowed to answer Buntini yet.";

/// Whether macOS already lets Buntini script an app, asked without showing anything.
mod automation {
    /// macOS's own answer: allowed, not allowed, or it would have to ask.
    #[derive(Debug, PartialEq, Clone, Copy)]
    pub enum Consent {
        Allowed,
        WouldAsk,
        Denied,
        NotRunning,
    }

    pub(super) fn consent_from(status: i32) -> Consent {
        match status {
            0 => Consent::Allowed,
            -1744 => Consent::WouldAsk,
            -1743 => Consent::Denied,
            -600 => Consent::NotRunning,
            // Anything unexpected might mean a prompt, so it counts as one.
            _ => Consent::WouldAsk,
        }
    }

    fn bundle(app: &str) -> Option<&'static str> {
        match app {
            "Mail" => Some("com.apple.mail"),
            "Notes" => Some("com.apple.Notes"),
            "Calendar" => Some("com.apple.iCal"),
            "Reminders" => Some("com.apple.reminders"),
            "Contacts" => Some("com.apple.AddressBook"),
            "Music" => Some("com.apple.Music"),
            "TV" => Some("com.apple.TV"),
            "Spotify" => Some("com.spotify.client"),
            "Google Chrome" | "Chrome" => Some("com.google.Chrome"),
            "Brave Browser" | "Brave" => Some("com.brave.Browser"),
            "Microsoft Edge" | "Edge" => Some("com.microsoft.edgemac"),
            "Arc" => Some("company.thebrowser.Browser"),
            "Safari" => Some("com.apple.Safari"),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    pub fn consent(bundle: &str) -> Consent {
        use std::ffi::c_void;
        // Carbon's own layout: two-byte packing, so the handle sits right after the type.
        #[repr(C, packed(2))]
        struct AEDesc {
            descriptor_type: u32,
            data_handle: *mut c_void,
        }
        #[link(name = "CoreServices", kind = "framework")]
        extern "C" {
            fn AECreateDesc(kind: u32, data: *const c_void, size: isize, result: *mut AEDesc) -> i16;
            fn AEDisposeDesc(desc: *mut AEDesc) -> i16;
            fn AEDeterminePermissionToAutomateTarget(target: *const AEDesc, class: u32, id: u32, ask: u8) -> i32;
        }
        const BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
        const ANY: u32 = u32::from_be_bytes(*b"****");
        let mut target = AEDesc { descriptor_type: 0, data_handle: std::ptr::null_mut() };
        unsafe {
            if AECreateDesc(BUNDLE_ID, bundle.as_ptr().cast(), bundle.len() as isize, &mut target) != 0 {
                return Consent::WouldAsk;
            }
            let status = AEDeterminePermissionToAutomateTarget(&target, ANY, ANY, 0);
            AEDisposeDesc(&mut target);
            consent_from(status)
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn consent(_: &str) -> Consent {
        Consent::NotRunning
    }

    /// True when scripting this app can't raise a prompt. A closed app is the script's own
    /// guard to handle. An app it can't name might prompt, so it doesn't pass.
    pub fn may_ask_silently(app: &str) -> bool {
        bundle(app).is_some_and(|bundle| matches!(consent(bundle), Consent::Allowed | Consent::NotRunning))
    }
}

/// Stops a read nobody is here for that macOS would have to ask about. Its answer can be
/// slow, and that mustn't hold up the app.
async fn no_prompt_unasked(app: &str) -> Result<(), String> {
    let name = app.to_string();
    let asked = tokio::task::spawn_blocking(move || automation::may_ask_silently(&name));
    match tokio::time::timeout(std::time::Duration::from_secs(5), asked).await {
        Ok(Ok(true)) => Ok(()),
        _ => Err(format!("{app} {NOT_ALLOWED_YET}")),
    }
}

/// Whether a script for `app` can run now without macOS asking: for reads nobody asked for.
pub(crate) async fn may_script_silently(app: &str) -> bool {
    no_prompt_unasked(app).await.is_ok()
}

async fn osascript_if(
    source: &'static str,
    app: &str,
    launch: Launch,
    argv: &[String],
    seconds: u64,
) -> Result<String, String> {
    // A read nobody asked for never puts "Buntini wants to control Mail" on screen. The
    // first request that needs it asks instead.
    if matches!(launch, Launch::IfRunning) {
        no_prompt_unasked(app).await?;
    }
    let output = osascript(&guarded(source, app, launch), argv, seconds).await?;
    if output.trim() == NOT_RUNNING_SENTINEL {
        return Err(format!("{app} {NOT_RUNNING}"));
    }
    Ok(output)
}

async fn osascript(source: &str, argv: &[String], seconds: u64) -> Result<String, String> {
    let mut command =
        crate::actions::osascript_command("AppleScript", &format!("{HELPERS}{source}"));
    command.args(argv);
    crate::actions::output(command, seconds).await
}

fn rows(output: &str) -> Vec<Vec<String>> {
    output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split('\t')
                .map(|part| part.trim().to_string())
                .collect()
        })
        .collect()
}

pub(crate) fn percent(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// "2026-10-22 09:15" as "Thu 22 Oct 09:15".
fn when(stamp: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M")
        .map(|at| at.format("%a %-d %b %H:%M").to_string())
        .unwrap_or_else(|_| stamp.to_string())
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Event {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, rename = "calendarId")]
    pub calendar_id: Option<String>,
    #[serde(default)]
    pub calendar: String,
    #[serde(default, rename = "modifiedAt")]
    pub modified_at: Option<String>,
    #[serde(default, rename = "startAt")]
    pub start_at: Option<String>,
    #[serde(default, rename = "endAt")]
    pub end_at: Option<String>,
    pub start: String,
    pub end: String,
    #[serde(rename = "allDay")]
    pub all_day: bool,
    pub title: String,
    pub location: String,
    /// Whether it repeats, so a change can say it touches one occurrence. Older helpers
    /// leave it out.
    #[serde(default)]
    pub recurring: Option<bool>,
    /// Who else is invited, by name. Older helpers leave it out.
    #[serde(default)]
    pub attendees: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Reminder {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, rename = "calendarId")]
    pub calendar_id: Option<String>,
    #[serde(default, rename = "modifiedAt")]
    pub modified_at: Option<String>,
    #[serde(default, rename = "dueAt")]
    pub due_at: Option<String>,
    #[serde(default, rename = "dueDateOnly")]
    pub due_date_only: Option<bool>,
    pub title: String,
    pub due: String,
    pub list: String,
}

/// A bounded agenda read, with the original result count retained through display.
#[derive(Debug, Clone, PartialEq)]
pub struct Agenda<T> {
    pub items: Vec<T>,
    pub total: usize,
}

impl<T> Agenda<T> {
    pub fn complete(&self) -> bool {
        self.items.len() == self.total
    }
}

async fn helper<T: DeserializeOwned>(helper: &Path, args: &[&str]) -> Result<Agenda<T>, String> {
    parse_helper_rows(&helper_output(helper, args).await?)
}

tokio::task_local! {
    /// Set for what a person just asked for. Anything else that reads Calendar, Reminders or
    /// Contacts never raises macOS's prompt: it gets "not authorized" until they've answered.
    static MAY_ASK: ();
}

/// Runs what someone is here for and asked for, which may ask macOS for access.
pub async fn asked_for<T>(work: impl std::future::Future<Output = T>) -> T {
    MAY_ASK.scope((), work).await
}

/// Tells the helper whether it may ask macOS for access.
fn set_asking(command: &mut Command) {
    if MAY_ASK.try_with(|_| ()).is_ok() && !crate::controller::headless() {
        command.env("BUNTINI_MAY_ASK", "1");
    }
}

async fn helper_output(helper: &Path, args: &[&str]) -> Result<String, String> {
    if !helper.is_file() {
        return Err(
            "Reading Calendar and Reminders needs Buntini’s Apple helper, which isn’t on this Mac."
                .into(),
        );
    }
    let mut command = Command::new(helper);
    set_asking(&mut command);
    command.args(args);
    // The first use waits for the macOS permission prompt, so allow time to answer it.
    let output = crate::actions::output(command, 90).await.map_err(|error| {
        if error.contains("not-authorized") {
            "macOS hasn’t allowed Buntini to read that. Allow it in System Settings → Privacy & Security → Calendars or Reminders.".to_string()
        } else if error.starts_with("That took too long") {
            // A read changes nothing, so the write-oriented "check before repeating" doesn't apply.
            "Calendar or Reminders didn’t answer in time. If macOS asked whether Buntini may use them, answer that first.".to_string()
        } else {
            error
        }
    })?;
    Ok(output)
}

fn parse_helper_rows<T: DeserializeOwned>(output: &str) -> Result<Agenda<T>, String> {
    parse_helper_range(output, None)
}

/// Rows and their summary. A ranged read's summary echoes its first and last day, so an
/// older helper that read only the first day is refused rather than taken as the range.
fn parse_helper_range<T: DeserializeOwned>(
    output: &str,
    range: Option<(&str, &str)>,
) -> Result<Agenda<T>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Summary {
        #[serde(rename = "type")]
        kind: String,
        total: usize,
        returned: usize,
        complete: bool,
        #[serde(default)]
        from: Option<String>,
        #[serde(default)]
        to: Option<String>,
    }
    let invalid = || {
        "Calendar or Reminders returned incomplete data. Please try again with the current Apple helper.".to_string()
    };
    let mut items = Vec::new();
    let mut summary: Option<Summary> = None;
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        if summary.is_some() {
            return Err(invalid());
        }
        let value: Value = serde_json::from_str(line).map_err(|_| invalid())?;
        if value.get("type").is_some() {
            let counts: Summary = serde_json::from_value(value).map_err(|_| invalid())?;
            if counts.kind != "agenda_summary"
                || counts.returned != items.len()
                || counts.total < counts.returned
                || counts.complete != (counts.total == counts.returned)
                || (counts.from.as_deref(), counts.to.as_deref()) != range.unzip()
            {
                return Err(invalid());
            }
            summary = Some(counts);
        } else {
            items.push(serde_json::from_value(value).map_err(|_| invalid())?);
        }
    }
    let summary = summary.ok_or_else(invalid)?;
    Ok(Agenda {
        items,
        total: summary.total,
    })
}

/// The day's events (YYYY-MM-DD), repeating ones included, in start order.
pub async fn events(helper_path: &Path, day: &str) -> Result<Agenda<Event>, String> {
    helper(helper_path, &["--events", day]).await
}

/// Every event from the start of `from` to the end of `to` (YYYY-MM-DD, at most 400 days
/// apart), repeating ones included, in start order, read with one helper call.
pub async fn events_between(helper_path: &Path, from: &str, to: &str) -> Result<Agenda<Event>, String> {
    parse_helper_range(&helper_output(helper_path, &["--events", from, to]).await?, Some((from, to)))
}

/// Open reminders, soonest due first; undated ones last.
pub async fn reminders(helper_path: &Path) -> Result<Agenda<Reminder>, String> {
    helper(helper_path, &["--reminders"]).await
}

/// At most this many people per lookup, each with at most this many addresses and numbers.
const CONTACT_LIMIT: usize = 5;
const CONTACT_DETAILS: usize = 5;

const CONTACTS_DENIED: &str = "macOS hasn’t allowed Buntini to read Contacts. Allow it in System Settings → Privacy & Security → Contacts.";
const CONTACTS_HELPER: &str =
    "Finding people in Contacts needs Buntini’s Apple helper, which isn’t on this Mac.";

/// One person from Contacts, as the helper read them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub id: Option<String>,
    pub name: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}

/// One plain address a draft could go to: no display name, list or placeholder.
pub fn plain_address(address: &str) -> bool {
    address.split_once('@').is_some_and(|(user, domain)| {
        !user.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    }) && address.chars().count() <= 254
        && !address.contains(char::is_whitespace)
        && !address.contains([',', ';', '<', '>', '[', ']', '"'])
}

/// The helper's answer, checked for a dropped or inconsistent count. Addresses that
/// could not address a draft are dropped here, so records and display text agree.
fn parse_contacts(output: &str) -> Result<Agenda<Contact>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Found {
        contacts: Vec<Contact>,
        total: usize,
        returned: usize,
        complete: bool,
    }
    let invalid = || {
        "Contacts returned incomplete data. Please try again with the current Apple helper."
            .to_string()
    };
    let value: Value = serde_json::from_str(output.trim()).map_err(|_| invalid())?;
    if value == json!({"error":"denied"}) {
        return Err(CONTACTS_DENIED.into());
    }
    let found: Found = serde_json::from_value(value).map_err(|_| invalid())?;
    if found.returned != found.contacts.len()
        || found.returned > CONTACT_LIMIT
        || found.total < found.returned
        || found.complete != (found.total == found.returned)
        || found.contacts.iter().any(|contact| {
            contact.emails.len() > CONTACT_DETAILS || contact.phones.len() > CONTACT_DETAILS
        })
    {
        return Err(invalid());
    }
    let items = found
        .contacts
        .into_iter()
        .map(|mut contact| {
            contact.emails.retain(|address| plain_address(address));
            contact.phones.retain(|phone| !phone.trim().is_empty());
            contact
        })
        .collect();
    Ok(Agenda {
        items,
        total: found.total,
    })
}

pub fn describe_contacts(name: &str, found: &Agenda<Contact>) -> String {
    if found.total == 0 {
        return format!("No one in Contacts matches “{name}”.");
    }
    let lines = found.items.iter().map(|contact| {
        let who = if contact.name.is_empty() {
            "(no name)"
        } else {
            &contact.name
        };
        let details: Vec<&str> = contact
            .emails
            .iter()
            .chain(&contact.phones)
            .map(String::as_str)
            .collect();
        if details.is_empty() {
            format!("- {who}: no email address or phone number")
        } else {
            format!("- {who}: {}", details.join(", "))
        }
    });
    let coverage = if found.complete() {
        String::new()
    } else {
        format!(
            "\nShowing the first {} of {} people who match. A fuller name narrows it down.",
            found.items.len(),
            found.total
        )
    };
    format!(
        "People in Contacts matching “{name}”:\n{}{coverage}",
        lines.collect::<Vec<_>>().join("\n")
    )
}

/// Contacts' own identifiers and details beside the display text. Several matches or a
/// partial list stay as they are: choosing one is the user's call, never the model's.
pub fn contact_evidence(name: &str, found: &Agenda<Contact>) -> Value {
    let records = found
        .items
        .iter()
        .enumerate()
        .map(|(index, contact)| {
            json!({"id":contact.id.as_deref().and_then(nonempty),
                "reference":source_reference("contacts", contact.id.as_deref(), index),
                "name":contact.name, "emails":contact.emails, "phones":contact.phones})
        })
        .collect();
    evidence(
        "contacts",
        json!({"app":"contacts","name":name,"matches":"name_or_email","limit":CONTACT_LIMIT}),
        records,
        Some(found.total),
        found.complete(),
        describe_contacts(name, found),
    )
}

/// People in Contacts matching a name or address, read with the Apple helper.
pub async fn find_contact(helper_path: &Path, name: &str) -> Result<Value, String> {
    if !helper_path.is_file() {
        return Err(CONTACTS_HELPER.into());
    }
    let mut command = Command::new(helper_path);
    set_asking(&mut command);
    command.args(["--find-contact", name]);
    // The first use waits for the macOS permission prompt, so allow time to answer it.
    let output = crate::actions::output(command, 90).await?;
    Ok(contact_evidence(name, &parse_contacts(&output)?))
}

/// At most this many shortcuts per read; a request rarely fits more than a few.
const SHORTCUT_LIMIT: usize = 32;
/// The list is read again after this long, so a shortcut made a moment ago shows up.
const SHORTCUTS_FRESH: std::time::Duration = std::time::Duration::from_secs(30);
static SHORTCUTS: std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>> =
    std::sync::Mutex::new(None);

/// The names of the user's shortcuts, as `shortcuts list` prints them (one per line),
/// kept briefly so a request and its follow-up don't each run the command.
pub async fn shortcut_names() -> Result<Vec<String>, String> {
    if let Some((at, names)) = SHORTCUTS.lock().unwrap().as_ref() {
        if at.elapsed() < SHORTCUTS_FRESH {
            return Ok(names.clone());
        }
    }
    let mut command = Command::new("/usr/bin/shortcuts");
    command.arg("list");
    let names = parse_shortcuts(&crate::actions::output(command, 15).await?);
    *SHORTCUTS.lock().unwrap() = Some((std::time::Instant::now(), names.clone()));
    Ok(names)
}

fn parse_shortcuts(output: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in output.lines().map(str::trim) {
        if !name.is_empty() && name.chars().count() <= 100 && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Words that only frame a request ("please run my … shortcut", "turn on the …"), so a
/// shortcut name needs none of them and a request's own words don't count them.
const SHORTCUT_FILLER: [&str; 30] = [
    "a", "all", "an", "and", "buntini", "can", "could", "for", "hey", "hi", "i", "in", "it",
    "just", "like", "me", "my", "now", "of", "please", "run", "shortcut", "shortcuts", "switch",
    "the", "to", "turn", "want", "will", "would",
];

/// Lowercase words, with a plural "s" dropped so "lights" and "Light" compare equal.
fn shortcut_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| match word.strip_suffix('s') {
            Some(stem) if stem.chars().count() >= 3 && !stem.ends_with('s') => stem.to_string(),
            _ => word.to_string(),
        })
        .collect()
}

/// The user's shortcuts whose every word is in `words`, most specific first: for
/// "turn on the living room lights", "Living Room Lights On" before "Lights On", and
/// never "Lights Off". A name made only of framing words never fits.
pub fn matching_shortcuts(words: &str, names: &[String]) -> Vec<String> {
    let said = shortcut_words(words);
    let mut found: Vec<(usize, &String)> = names
        .iter()
        .filter_map(|name| {
            let have = shortcut_words(name);
            (have.iter().any(|word| !SHORTCUT_FILLER.contains(&word.as_str()))
                && have.iter().all(|word| said.contains(word)))
            .then_some((have.len(), name))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, name)| name.clone()).collect()
}

/// Whether a shortcut's name covers everything `words` asks for beyond framing words, so
/// it is plainly the one meant: "Living Room Lights On" for "turn on the living room
/// lights", but not "Lights On", which leaves out the room.
pub fn shortcut_covers(words: &str, name: &str) -> bool {
    let have = shortcut_words(name);
    shortcut_words(words)
        .iter()
        .filter(|word| !SHORTCUT_FILLER.contains(&word.as_str()))
        .all(|word| have.contains(word))
}

/// The user's shortcuts that fit `query` (all of them without one), as source records:
/// a name here is one the user really has, so a run can be bound to it.
/// The words shortcuts are matched by. "Which shortcuts do I have?" asks for all of
/// them, not for ones named like the question.
fn shortcut_filter(query: &str) -> &str {
    let lower = query.to_lowercase();
    let asks_for_all = lower.contains("shortcuts")
        && lower.split_whitespace().next().is_some_and(|word| ["what", "which", "list", "show"].contains(&word));
    if asks_for_all { "" } else { query }
}

pub fn shortcut_evidence(query: &str, names: &[String]) -> Value {
    let asked = query;
    let query = shortcut_filter(query);
    let found = if query.is_empty() {
        names.to_vec()
    } else {
        matching_shortcuts(query, names)
    };
    let shown = &found[..found.len().min(SHORTCUT_LIMIT)];
    let records = shown
        .iter()
        .enumerate()
        .map(|(index, name)| {
            json!({"id":name, "reference":source_reference("shortcuts", Some(name), index), "name":name})
        })
        .collect();
    let display = if found.is_empty() && query.is_empty() {
        "You don’t have any shortcuts yet.".to_string()
    } else if found.is_empty() {
        format!("None of your shortcuts fits “{query}”.")
    } else {
        let listed = shown
            .iter()
            .map(|name| format!("“{name}”"))
            .collect::<Vec<_>>()
            .join(", ");
        let more = if shown.len() < found.len() {
            format!(" and {} more", found.len() - shown.len())
        } else {
            String::new()
        };
        if query.is_empty() {
            format!("Your shortcuts: {listed}{more}.")
        } else {
            format!("Your shortcuts that fit “{query}”: {listed}{more}.")
        }
    };
    evidence(
        "shortcuts",
        json!({"app":"shortcuts","query":asked,"matches":"name_words","limit":SHORTCUT_LIMIT}),
        records,
        Some(found.len()),
        found.len() <= SHORTCUT_LIMIT,
        display,
    )
}

/// Asks macOS for Contacts right after the user allows it, so the prompt shows in Settings.
async fn contacts_access(helper_path: &Path) -> Result<String, String> {
    if !helper_path.is_file() {
        return Err(CONTACTS_HELPER.into());
    }
    let mut command = Command::new(helper_path);
    set_asking(&mut command);
    command.arg("--contacts-access");
    let output = crate::actions::output(command, 90).await?;
    match serde_json::from_str::<Value>(output.trim())
        .ok()
        .and_then(|value| value["granted"].as_bool())
    {
        Some(true) => Ok("Ready".into()),
        Some(false) => Err(CONTACTS_DENIED.into()),
        None => Err(
            "Contacts returned incomplete data. Please try again with the current Apple helper."
                .into(),
        ),
    }
}

pub fn describe_events(day: &str, events: &Agenda<Event>) -> String {
    let label = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map(|date| date.format("%A %-d %B").to_string())
        .unwrap_or_else(|_| day.to_string());
    if events.total == 0 {
        return format!("Nothing on the calendar for {label}.");
    }
    let lines = events.items.iter().map(|event| {
        let time = if event.all_day {
            "all day".to_string()
        } else {
            format!(
                "{}–{}",
                event.start.get(11..).unwrap_or(""),
                event.end.get(11..).unwrap_or("")
            )
        };
        let place = if event.location.is_empty() {
            String::new()
        } else {
            format!(" at {}", event.location)
        };
        format!("- {time}: {}{place}", event.title)
    });
    let coverage = if events.complete() {
        String::new()
    } else {
        format!("\nPartial calendar: showing the first {} of {} events. Later events are not included; do not treat unlisted time as free.", events.items.len(), events.total)
    };
    format!(
        "Calendar for {label}:\n{}{coverage}",
        lines.collect::<Vec<_>>().join("\n")
    )
}

/// Offset-bearing source timestamps survive a restart or a change of local zone.
fn source_timestamp(exact: Option<&str>, wall: &str) -> Option<String> {
    use chrono::TimeZone;
    if let Some(exact) = exact {
        return chrono::DateTime::parse_from_rfc3339(exact)
            .ok()
            .map(|date| date.to_rfc3339());
    }
    chrono::NaiveDateTime::parse_from_str(wall, "%Y-%m-%d %H:%M")
        .ok()
        .and_then(|at| chrono::Local.from_local_datetime(&at).single())
        .map(|at| at.to_rfc3339())
}

fn nonempty(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}

/// Identifiers belong to a source app. Even a source ID must be re-read before a
/// later mutation: EventKit/Notes IDs can change after synchronization or deletion.
fn source_reference(app: &str, id: Option<&str>, index: usize) -> Value {
    match id.filter(|id| !id.is_empty()) {
        Some(id) => json!({"kind":"app_local", "app":app, "id":id, "mustRevalidate":true}),
        None => json!({"kind":"snapshot", "app":app, "index":index, "mustRevalidate":true}),
    }
}

fn evidence(
    kind: &str,
    scope: Value,
    records: Vec<Value>,
    total: Option<usize>,
    complete: bool,
    display: String,
) -> Value {
    json!({"kind":kind, "schemaVersion":1, "observedAt":chrono::Utc::now().to_rfc3339(),
        "scope":scope, "count":records.len(), "total":total, "complete":complete,
        "records":records, "text":display})
}

/// Keep source fields alongside display text. A partial read never establishes
/// that absent records do not exist, and missing IDs/timestamps remain null.
pub fn calendar_evidence(day: &str, events: &Agenda<Event>) -> Value {
    let records: Vec<_> = events.items.iter().enumerate().map(|(index, event)| json!({
        "id":event.id.as_deref().and_then(nonempty),
        "reference":source_reference("calendar", event.id.as_deref(), index),
        "calendarId":event.calendar_id, "calendar":nonempty(&event.calendar),
        "modifiedAt":event.modified_at.as_deref().and_then(|at| source_timestamp(Some(at), "")),
        "start":source_timestamp(event.start_at.as_deref(), &event.start),
        "end":source_timestamp(event.end_at.as_deref(), &event.end), "all_day":event.all_day,
        // The wall-clock times as read, which is how a change names its occurrence.
        "startLocal":nonempty(&event.start), "endLocal":nonempty(&event.end),
        "recurring":event.recurring, "title":event.title, "location":event.location,
        // Names only, as the helper reads them. Without them a brain asked who's going said
        // "the calendar entry doesn't list attendees".
        "attendees":event.attendees
    })).collect();
    let mut result = evidence(
        "calendar",
        json!({"app":"calendar","day":day,"calendars":"all_accessible","limit":40}),
        records.clone(),
        Some(events.total),
        events.complete(),
        describe_events(day, events),
    );
    // Retain the established calendar planning protocol while all reads share records.
    result["day"] = json!(day);
    result["events"] = json!(records);
    result
}

/// Several days at once, for a question that names none ("when's my dentist appointment").
/// The soonest events, at most as many as a day's read holds.
pub fn calendar_range_evidence(from: &str, until: &str, mut events: Agenda<Event>) -> Value {
    events.items.truncate(40);
    let mut result = calendar_evidence(from, &events);
    result["scope"]["until"] = json!(until);
    result
}

pub fn reminder_evidence(reminders: &Agenda<Reminder>) -> Value {
    let records = reminders.items.iter().enumerate().map(|(index, reminder)| {
        let date_only = reminder.due_date_only.or_else(|| (!reminder.due.is_empty()).then_some(reminder.due.len() == 10));
        json!({"id":reminder.id.as_deref().and_then(nonempty),
            "reference":source_reference("reminders", reminder.id.as_deref(), index),
            "title":reminder.title, "list":reminder.list, "listId":reminder.calendar_id,
            "modifiedAt":reminder.modified_at.as_deref().and_then(|at| source_timestamp(Some(at), "")),
            "completed":false, "dueLocal":nonempty(&reminder.due), "dueDateOnly":date_only,
            "due":if date_only == Some(true) { None } else { source_timestamp(reminder.due_at.as_deref(), &reminder.due) }})
    }).collect();
    evidence(
        "reminders",
        json!({"app":"reminders","completed":false,"lists":"all_accessible","limit":50}),
        records,
        Some(reminders.total),
        reminders.complete(),
        describe_reminders(reminders),
    )
}

/// A model's or recipe's read, as typed evidence. `launch` says whether Mail and Notes
/// may be opened for it. Calendar, Reminders and Contacts are read through EventKit and
/// the Contacts framework, which never open their apps, and browser and music reads
/// already leave a closed app closed.
pub async fn run_evidence(
    tool: &str,
    args: &Map<String, Value>,
    helper_path: &Path,
    settings: &Settings,
    launch: Launch,
) -> Result<Value, String> {
    let get = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("");
    match tool {
        "read_calendar" => {
            let day = args
                .get("day")
                .and_then(Value::as_str)
                .ok_or("A calendar read needs a date.")?;
            if let Some(until) = args.get("until").and_then(Value::as_str) {
                return Ok(calendar_range_evidence(day, until, events_between(helper_path, day, until).await?));
            }
            Ok(calendar_evidence(day, &events(helper_path, day).await?))
        }
        "read_reminders" => Ok(reminder_evidence(&reminders(helper_path).await?)),
        "read_mail" => {
            read_mail_evidence(
                get("query"),
                args.get("unread").and_then(Value::as_bool).unwrap_or(false),
                args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize,
                launch,
            )
            .await
        }
        "find_notes" => find_notes_evidence(get("query"), launch).await,
        "find_contact" => find_contact(helper_path, get("name")).await,
        "list_shortcuts" => Ok(shortcut_evidence(get("query"), &shortcut_names().await?)),
        "control_music" if get("action") == "now_playing" => {
            let selected = if get("app").is_empty() {
                "music"
            } else {
                get("app")
            };
            if crate::controller::headless() {
                no_prompt_unasked(player_script(selected).0).await?;
            }
            let output = osascript(player_script(selected).1, &["read_evidence".into(), String::new()], 20).await?;
            music_evidence(selected, &output)
        }
        "browser_tabs" => browser_tabs_evidence(&browsers_for(settings, args), get("query")).await,
        "read_page" => {
            if crate::controller::headless() {
                no_prompt_unasked("Safari").await?;
            }
            page_evidence(&osascript(SAFARI_PAGE, &[], 20).await?)
        }
        // Mutating controls retain their action receipt flow. They are not reads.
        _ => run(tool, args, helper_path, settings).await.map(|text| {
            evidence(
                "app_control",
                json!({"tool":tool,"arguments":args}),
                vec![],
                None,
                false,
                text,
            )
        }),
    }
}

/// Model context needs one copy of each source record. The durable journal
/// keeps the complete envelope for display, validation and provenance.
pub fn model_evidence(value: &Value) -> Value {
    let mut projected = value.clone();
    if value["schemaVersion"] == 1
        && value["records"]
            .as_array()
            .is_some_and(|records| records.iter().all(Value::is_object))
        && value["kind"].as_str().is_some_and(|kind| {
            [
                "calendar",
                "reminders",
                "mail",
                "notes",
                "browser_tabs",
                "browser_page",
                "music",
                "contacts",
                "shortcuts",
            ]
            .contains(&kind)
        })
    {
        let fields = projected.as_object_mut().unwrap();
        fields.remove("events");
        fields.remove("text");
    }
    projected
}

/// Validate saved observations before they satisfy a task outcome. This checks
/// source identity, scope and coverage; it does not establish semantic truth of
/// source text. Legacy untyped observations must be read again, not promoted.
pub fn validate_evidence(
    tool: &str,
    args: &Value,
    value: &Value,
    require_complete: bool,
) -> Result<(), String> {
    let invalid = || {
        format!("The saved {tool} observation is incomplete or does not match its requested source. Read it again before continuing.")
    };
    let kind = match tool {
        "read_calendar" => "calendar",
        "read_reminders" => "reminders",
        "read_mail" => "mail",
        "find_notes" => "notes",
        "find_contact" => "contacts",
        "list_shortcuts" => "shortcuts",
        "browser_tabs" => "browser_tabs",
        "read_page" => "browser_page",
        "control_music" if args["action"] == "now_playing" => "music",
        _ => return Err(invalid()),
    };
    let valid_stamp = |stamp: &Value| {
        stamp
            .as_str()
            .is_some_and(|s| chrono::DateTime::parse_from_rfc3339(s).is_ok())
    };
    let nullable_text =
        |field: &Value| field.is_null() || field.as_str().is_some_and(|s| !s.is_empty());
    if value["kind"] != kind
        || value["schemaVersion"] != 1
        || !valid_stamp(&value["observedAt"])
        || !value["text"].is_string()
        || !value["scope"].is_object()
    {
        return Err(invalid());
    }
    let records = value["records"].as_array().ok_or_else(invalid)?;
    let count = value["count"].as_u64().ok_or_else(invalid)?;
    let total = value["total"].as_u64();
    let complete = value["complete"].as_bool().ok_or_else(invalid)?;
    if count != records.len() as u64
        || total.is_some_and(|total| total < count)
        || complete && total != Some(count)
        || !value
            .get("total")
            .is_some_and(|v| v.is_null() || v.is_u64())
        || kind != "browser_tabs" && (total.is_none() || complete != (total == Some(count)))
    {
        return Err(invalid());
    }
    if require_complete && !complete {
        return Err(format!("The {tool} observation contains only {count} of {} matching records. Buntini cannot verify this task from partial source coverage.", total.map(|n|n.to_string()).unwrap_or_else(||"an unknown number of".into())));
    }
    let scope = &value["scope"];
    let query = args["query"].as_str().unwrap_or("");
    let app = match kind {
        "calendar" => "calendar",
        "reminders" => "reminders",
        "mail" => "mail",
        "notes" => "notes",
        "contacts" => "contacts",
        "shortcuts" => "shortcuts",
        "browser_page" => "safari",
        "music" => args["app"].as_str().unwrap_or("music"),
        _ => "",
    };
    if kind != "browser_tabs" && scope["app"] != app {
        return Err(invalid());
    }
    match kind {
        "calendar" => {
            let day = args["day"].as_str().ok_or_else(invalid)?;
            if chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_err()
                || value["day"] != day
                || scope["day"] != day
                || scope.get("until") != args.get("until")
                || value["events"] != value["records"]
                || scope["calendars"] != "all_accessible"
                || scope["limit"] != 40
                || count > 40
            {
                return Err(invalid());
            }
        }
        "reminders"
            if scope["completed"] != false
                || scope["lists"] != "all_accessible"
                || scope["limit"] != 50
                || count > 50 =>
        {
            return Err(invalid())
        }
        "mail" => {
            let limit = args["limit"].as_u64().unwrap_or(5).clamp(1, MAIL_SHOWN as u64);
            let scanned = scope["metadataScanned"].as_u64().ok_or_else(invalid)?;
            if scope["query"] != query
                || scope["unreadOnly"] != args["unread"].as_bool().unwrap_or(false)
                || scope["mailbox"] != "inbox"
                || scope["lookbackDays"] != if query.is_empty() { 14 } else { 120 }
                || scope["limit"] != limit
                || scope["metadataScanLimit"] != 300
                || scope["excerptLimit"] != 500
                || count > limit
                || scanned < count
                || scanned > 300
                || total.is_some_and(|t| t < scanned)
            {
                return Err(invalid());
            }
        }
        "notes"
            if scope["query"] != query
                || scope["matches"] != "title_or_plaintext"
                || scope["limit"] != 6
                || scope["excerptLimit"] != 400
                || count > 6 =>
        {
            return Err(invalid())
        }
        "browser_tabs" => {
            let browsers = scope["browsers"].as_array().ok_or_else(invalid)?;
            if scope["query"] != query
                || scope["limit"] != 40
                || scope["perBrowserLimit"] != 80
                || count > 40
                || browsers
                    .iter()
                    .any(|b| b.as_str().is_none_or(|b| !BROWSERS.contains(&b)))
                || args["browser"]
                    .as_str()
                    .is_some_and(|b| browsers != &vec![json!(b)])
            {
                return Err(invalid());
            }
        }
        "browser_page"
            if scope["surface"] != "front_document" || scope["textLimit"] != 2500 || count > 1 =>
        {
            return Err(invalid())
        }
        "contacts"
            if args["name"].as_str().is_none_or(str::is_empty)
                || scope["name"] != args["name"]
                || scope["matches"] != "name_or_email"
                || scope["limit"] != CONTACT_LIMIT as u64
                || count > CONTACT_LIMIT as u64 =>
        {
            return Err(invalid())
        }
        "shortcuts"
            if scope["query"] != query
                || scope["matches"] != "name_words"
                || scope["limit"] != SHORTCUT_LIMIT as u64
                || count > SHORTCUT_LIMIT as u64 =>
        {
            return Err(invalid())
        }
        "music" => {
            let state = value["state"].as_str().ok_or_else(invalid)?;
            if !PLAYERS.contains(&app)
                || scope["action"] != "now_playing"
                || !["playing", "paused", "closed", "stopped"].contains(&state)
                || count != u64::from(["playing", "paused"].contains(&state))
            {
                return Err(invalid());
            }
        }
        _ => {}
    }
    let mut ids = std::collections::HashSet::new();
    for (index, record) in records.iter().enumerate() {
        if !record.is_object() || record.get("id").is_none() || !nullable_text(&record["id"]) {
            return Err(invalid());
        }
        let reference = &record["reference"];
        let record_app = if kind == "browser_tabs" {
            record["browser"].as_str().ok_or_else(invalid)?
        } else {
            app
        };
        if reference["app"] != record_app || reference["mustRevalidate"] != true {
            return Err(invalid());
        }
        match record["id"].as_str() {
            Some(id) => {
                let expected_kind = if kind == "browser_tabs" {
                    "browser_session"
                } else {
                    "app_local"
                };
                if reference["kind"] != expected_kind
                    || reference["id"] != id
                    || !ids.insert((
                        record_app,
                        id,
                        if kind == "calendar" {
                            record["start"].as_str().unwrap_or("")
                        } else {
                            ""
                        },
                    ))
                {
                    return Err(invalid());
                }
            }
            None => {
                if reference["kind"] != "snapshot" {
                    return Err(invalid());
                }
                if !["browser_tabs", "browser_page"].contains(&kind)
                    && reference["index"] != index as u64
                {
                    return Err(invalid());
                }
            }
        }
        match kind {
            "calendar" => {
                if !record["title"].is_string()
                    || !record["location"].is_string()
                    || !record["all_day"].is_boolean()
                    || !valid_stamp(&record["start"])
                    || !valid_stamp(&record["end"])
                {
                    return Err(invalid());
                }
                let start = chrono::DateTime::parse_from_rfc3339(record["start"].as_str().unwrap())
                    .map_err(|_| invalid())?;
                let end = chrono::DateTime::parse_from_rfc3339(record["end"].as_str().unwrap())
                    .map_err(|_| invalid())?;
                if end <= start {
                    return Err(invalid());
                }
            }
            "reminders" => {
                if !record["title"].is_string()
                    || !record["list"].is_string()
                    || record["completed"] != false
                    || !nullable_text(&record["dueLocal"])
                    || !(record["dueDateOnly"].is_null() || record["dueDateOnly"].is_boolean())
                    || !(record["due"].is_null() || valid_stamp(&record["due"]))
                    || record["dueDateOnly"] == true && !record["due"].is_null()
                {
                    return Err(invalid());
                }
            }
            "mail" | "notes" => {
                let limit = if kind == "mail" { 500 } else { 400 };
                let length = record["sourceCharacterCount"].as_u64();
                let excerpt = record["excerpt"].as_str();
                if !(record["excerpt"].is_null() || excerpt.is_some())
                    || excerpt.is_some_and(|s| s.chars().count() > limit)
                    || record["excerptLimit"] != limit as u64
                    || !record["contentComplete"].is_boolean()
                    || excerpt.is_some() != length.is_some()
                    || excerpt.is_some()
                        && (record["contentComplete"] != (length.unwrap() <= limit as u64)
                            || record["excerptTruncated"] != (length.unwrap() > limit as u64))
                    || excerpt.is_none()
                        && (record["contentComplete"] != false
                            || !record["excerptTruncated"].is_null())
                {
                    return Err(invalid());
                }
                if kind == "mail" {
                    if !record["sender"].is_string()
                        || !record["subject"].is_string()
                        || !record["read"].is_boolean()
                        || scope["unreadOnly"] == true && record["read"] != false
                        || record["mailbox"] != "inbox"
                    {
                        return Err(invalid());
                    }
                } else if !record["title"].is_string() || excerpt.is_none() {
                    return Err(invalid());
                }
            }
            "browser_tabs" => {
                if !scope["browsers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|b| b == record_app)
                    || !record["title"].is_string()
                    || !nullable_text(&record["url"])
                    || record["windowIndex"].as_u64().is_none_or(|n| n == 0)
                    || record["tabIndex"].as_u64().is_none_or(|n| n == 0)
                    || !(record["showing"].is_null() || record["showing"].is_boolean())
                    || (record_app == "safari" && !record["private"].is_null())
                    || (record_app != "safari" && record["private"] != false)
                {
                    return Err(invalid());
                }
            }
            "browser_page" => {
                let length = record["sourceCharacterCount"]
                    .as_u64()
                    .ok_or_else(invalid)?;
                if !record["title"].is_string()
                    || !nullable_text(&record["url"])
                    || record["text"]
                        .as_str()
                        .is_none_or(|s| s.chars().count() > 2500)
                    || record["textLimit"] != 2500
                    || record["textTruncated"] != (length > 2500)
                    || record["contentComplete"] != (length <= 2500)
                    || !record["private"].is_null()
                    || reference["surface"] != "front_document"
                {
                    return Err(invalid());
                }
            }
            "contacts" => {
                let listed = |key: &str, valid: fn(&str) -> bool| {
                    record[key].as_array().is_some_and(|items| {
                        items.len() <= CONTACT_DETAILS
                            && items.iter().all(|item| item.as_str().is_some_and(valid))
                    })
                };
                if !record["name"].is_string()
                    || !listed("emails", plain_address)
                    || !listed("phones", |phone| !phone.trim().is_empty())
                {
                    return Err(invalid());
                }
            }
            // A saved name must still fit the words it was listed for.
            "shortcuts"
                if record["name"] != record["id"]
                    || !shortcut_filter(query).is_empty()
                        && matching_shortcuts(shortcut_filter(query), &[record["name"].as_str().unwrap_or_default().to_string()]).is_empty() =>
            {
                return Err(invalid())
            }
            "music"
                if !record["title"].is_string()
                    || !record["artist"].is_string()
                    || !record["album"].is_string()
                    || record["state"] != value["state"] =>
            {
                return Err(invalid())
            }
            _ => {}
        }
    }
    Ok(())
}

/// The summary makes a dropped last line distinguishable from an empty app.
/// Source rows contain flattened tabs/newlines and are treated solely as data.
struct CountedRows {
    rows: Vec<Vec<String>>,
    total: usize,
    source_complete: bool,
}
fn counted_rows(output: &str, columns: usize, source: &str) -> Result<CountedRows, String> {
    let mut parsed = rows(output);
    let invalid = || format!("{source} returned incomplete data. Please try again.");
    let summary = parsed.pop().ok_or_else(invalid)?;
    if summary.len() != 4 || summary[0] != "__buntini_summary__" {
        return Err(invalid());
    }
    let total = summary[1].parse::<usize>().map_err(|_| invalid())?;
    let returned = summary[2].parse::<usize>().map_err(|_| invalid())?;
    let source_complete = match summary[3].as_str() {
        "true" => true,
        "false" => false,
        _ => return Err(invalid()),
    };
    if returned != parsed.len() || returned > total || parsed.iter().any(|row| row.len() != columns)
    {
        return Err(invalid());
    }
    Ok(CountedRows {
        rows: parsed,
        total,
        source_complete,
    })
}

pub fn describe_reminders(reminders: &Agenda<Reminder>) -> String {
    if reminders.total == 0 {
        return "No open reminders.".into();
    }
    let lines = reminders.items.iter().map(|reminder| {
        let due = if reminder.due.is_empty() {
            String::new()
        } else {
            format!(" (due {})", when(&reminder.due))
        };
        format!("- {}{due} [{}]", reminder.title, reminder.list)
    });
    let coverage = if reminders.complete() {
        String::new()
    } else {
        format!("\nPartial reminders: showing the first {} of {} open reminders, soonest due first. Other reminders are not included.", reminders.items.len(), reminders.total)
    };
    format!(
        "Open reminders:\n{}{coverage}",
        lines.collect::<Vec<_>>().join("\n")
    )
}

/// Recent inbox metadata, with explicitly bounded excerpts and search coverage.
async fn read_mail_evidence(query: &str, unread: bool, limit: usize, launch: Launch) -> Result<Value, String> {
    let days = if query.is_empty() { "14" } else { "120" };
    let output = osascript_if(
        MAIL_LIST,
        "Mail",
        launch,
        &[
            query.into(),
            if unread { "1" } else { "0" }.into(),
            days.into(),
        ],
        40,
    )
    .await?;
    let found = counted_rows(&output, 6, "Mail")?;
    // With no account there's no inbox, which isn't the same as an empty one.
    if found.total == 0 {
        if let Ok(counted) = osascript_if(COUNT_MAIL_ACCOUNTS, "Mail", launch, &[], 40).await {
            if matches!(mail_connection(Ok(counted)), Ok(Connection::NoAccount)) {
                return Err("Mail has no account on this Mac yet. Add one in System Settings → Internet Accounts.".into());
            }
        }
    }
    let selected = select_mail_rows(&found, unread, limit)?;
    let ids: Vec<String> = selected
        .iter()
        .filter_map(|row| nonempty(&row[5]).map(str::to_string))
        .collect();
    let openings = if ids.is_empty() {
        Ok(String::new())
    } else {
        osascript_if(MAIL_TEXT, "Mail", launch, &ids, 40).await
    };
    mail_evidence(query, unread, limit, found, openings.as_deref().ok())
}

/// The most emails one read shows with their openings, as `read_mail` offers. Every match is
/// still counted by day beyond these.
pub const MAIL_SHOWN: usize = 20;

fn select_mail_rows(
    found: &CountedRows,
    unread: bool,
    limit: usize,
) -> Result<Vec<Vec<String>>, String> {
    if found
        .rows
        .iter()
        .any(|row| !["true", "false"].contains(&row[2].as_str()) || unread && row[2] != "false")
    {
        return Err("Mail returned an invalid read status. Please try again.".into());
    }
    let mut selected = found.rows.clone();
    selected.sort_by(|a, b| b[0].cmp(&a[0]));
    selected.truncate(limit.clamp(1, MAIL_SHOWN));
    Ok(selected)
}

/// How many of these rows came in on each day, and how many of those are unread, newest
/// day first: (YYYY-MM-DD, messages, unread).
fn mail_counts_by_day(rows: &[Vec<String>]) -> Vec<(String, usize, usize)> {
    let mut days: Vec<(String, usize, usize)> = Vec::new();
    for row in rows {
        let Some(day) = row[0].get(..10).filter(|day| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()) else { continue };
        let unread = usize::from(row[2] == "false");
        match days.iter_mut().find(|(seen, ..)| seen == day) {
            Some(entry) => {
                entry.1 += 1;
                entry.2 += unread;
            }
            None => days.push((day.to_string(), 1, unread)),
        }
    }
    days.sort_by(|a, b| b.0.cmp(&a.0));
    days
}

/// "Tue 17 Nov" for a YYYY-MM-DD day.
fn day_name(day: &str) -> String {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or_else(|_| day.to_string(), |date| date.format("%a %-d %b").to_string())
}

fn mail_evidence(
    query: &str,
    unread: bool,
    limit: usize,
    found: CountedRows,
    openings: Option<&str>,
) -> Result<Value, String> {
    let selected = select_mail_rows(&found, unread, limit)?;
    let bodies: std::collections::HashMap<_, _> = rows(openings.unwrap_or(""))
        .into_iter()
        .filter_map(|row| {
            if row.len() == 3 {
                row[2]
                    .parse::<usize>()
                    .ok()
                    .map(|length| (row[0].clone(), (row[1].clone(), length)))
            } else {
                None
            }
        })
        .collect();
    let records: Vec<_> = selected.iter().enumerate().map(|(index, row)| {
        let body = bodies.get(&row[5]);
        json!({"id":nonempty(&row[5]), "messageId":nonempty(&row[1]),
            "reference":source_reference("mail", nonempty(&row[5]), index), "mailbox":"inbox",
            "receivedAt":source_timestamp(None, &row[0]), "receivedLocal":row[0], "read":row[2] == "true",
            "sender":row[3], "subject":row[4], "excerpt":body.map(|(text, _)| text),
            "excerptLimit":500, "sourceCharacterCount":body.map(|(_, length)| length),
            "contentComplete":body.is_some_and(|(_, length)| *length <= 500),
            "excerptTruncated":body.map(|(_, length)| *length > 500),
            "contentUnavailableReason":if body.is_some() { None } else if openings.is_none() { Some("body_read_failed") } else { Some("body_not_returned") }})
    }).collect();
    let complete = found.source_complete && selected.len() == found.total;
    let days = if query.is_empty() { 14 } else { 120 };
    let mut display = if selected.is_empty() {
        match (query.is_empty(), unread) {
            (false, _) => {
                format!("No email in the inbox from the last four months matches “{query}”.")
            }
            (true, true) => "No unread email in the inbox from the last two weeks.".into(),
            _ => "No email in the inbox from the last two weeks.".into(),
        }
    } else {
        let lines = selected
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let status = if row[2] == "false" { " · unread" } else { "" };
                let opening = bodies
                    .get(&row[5])
                    .map(|(text, _)| format!("\n   {text}"))
                    .unwrap_or_default();
                format!(
                    "{}. From {} · {}{status}\n   Subject: {}{opening}",
                    index + 1,
                    row[3],
                    when(&row[0]),
                    row[4]
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("Email in the inbox, returned messages newest first:\n{lines}")
    };
    // Every matching message is counted by day, so a count doesn't rest on the few shown.
    let by_day = mail_counts_by_day(&found.rows);
    if !complete {
        display += &format!("\nPartial inbox result: showing {} of {} matching messages. Search covers only the last {days} days.", selected.len(), found.total);
        if !by_day.is_empty() {
            let exact = found.rows.len() == found.total;
            let counts: Vec<String> = by_day.iter().map(|(day, all, unread)| format!("{}: {all} ({unread} unread)", day_name(day))).collect();
            let scope = if exact { format!("all {}", found.total) } else { format!("the newest {} scanned", found.rows.len()) };
            display += &format!("\nMatching messages by day received, counting {scope}: {}.", counts.join("; "));
        }
    }
    let counts: Vec<Value> = by_day.iter().map(|(day, all, unread)| json!({"day":day,"messages":all,"unread":unread})).collect();
    Ok(evidence(
        "mail",
        json!({"app":"mail","mailbox":"inbox","query":query,"unreadOnly":unread,"countsByDay":counts,
        "lookbackDays":days,"limit":limit.clamp(1,MAIL_SHOWN),"metadataScanLimit":300,"metadataScanned":found.rows.len(),
        "order":if found.rows.len() == found.total { "newest_first" } else { "newest_in_scanned_prefix" },"excerptLimit":500}),
        records,
        Some(found.total),
        complete,
        display,
    ))
}

/// An inbox search as `read_mail` returns it, for tests of what is bound from one:
/// (received, Message-ID, sender, subject, Mail id) rows, of `total` that matched.
#[cfg(test)]
pub(crate) fn mail_fixture(query: &str, rows: &[[&str; 5]], total: usize) -> Value {
    let mut output: Vec<String> = rows
        .iter()
        .map(|[at, message_id, sender, subject, id]| format!("{at}\t{message_id}\tfalse\t{sender}\t{subject}\t{id}"))
        .collect();
    output.push(format!("__buntini_summary__\t{total}\t{}\ttrue", rows.len()));
    mail_evidence(query, false, 8, counted_rows(&output.join("\n"), 6, "Mail").unwrap(), Some("")).unwrap()
}

async fn read_mail(query: &str, unread: bool, limit: usize) -> Result<String, String> {
    Ok(read_mail_evidence(query, unread, limit, Launch::Allow).await?["text"]
        .as_str()
        .unwrap_or("")
        .to_string())
}

#[cfg(test)]
fn mail_rows(output: &str, unread: bool, limit: usize) -> Vec<Vec<String>> {
    let mut found = rows(output);
    found.retain(|row| row.len() >= 5 && (!unread || row[2] == "false"));
    found.sort_by(|a, b| b[0].cmp(&a[0]));
    found.truncate(limit);
    found
}

async fn find_notes_evidence(query: &str, launch: Launch) -> Result<Value, String> {
    let exact = notes_evidence(query, &osascript_if(NOTES_FIND, "Notes", launch, &[query.into()], 40).await?)?;
    if exact["count"] != 0 {
        return Ok(exact);
    }
    let Some(fallback) = notes_query_fallback(query) else {
        return Ok(exact);
    };
    let output = osascript_if(NOTES_FIND, "Notes", launch, &[fallback.clone()], 40).await?;
    notes_fallback_evidence(query, &fallback, &output)
}

/// Models sometimes include the generic noun in "my Groceries note". Preserve
/// every identifying word and try removing only that trailing noun, and only
/// after the exact phrase produced zero matches. Never shorten arbitrary text.
fn notes_query_fallback(query: &str) -> Option<String> {
    let query = query.trim();
    let lower = query.to_ascii_lowercase();
    for suffix in [" notes", " note"] {
        if lower.ends_with(suffix) {
            let candidate = query[..query.len() - suffix.len()].trim();
            return (candidate.chars().count() >= 3).then(|| candidate.to_string());
        }
    }
    None
}

fn notes_fallback_evidence(query: &str, effective: &str, output: &str) -> Result<Value, String> {
    let mut result = notes_evidence(effective, output)?;
    result["scope"]["query"] = json!(query);
    result["scope"]["effectiveQuery"] = json!(effective);
    result["scope"]["queryStrategy"] = json!("exact_phrase_then_generic_note_suffix");
    result["scope"]["exactPhraseMatches"] = json!(0);
    Ok(result)
}

pub(crate) fn notes_evidence(query: &str, output: &str) -> Result<Value, String> {
    let found = counted_rows(output, 5, "Notes")?;
    let mut records = Vec::new();
    let mut lines = Vec::new();
    for (index, row) in found.rows.iter().enumerate() {
        let length = row[4]
            .parse::<usize>()
            .map_err(|_| "Notes returned an invalid excerpt length.")?;
        records.push(json!({"id":nonempty(&row[1]), "reference":source_reference("notes", nonempty(&row[1]), index),
            "modifiedAt":source_timestamp(None, &row[0]), "modifiedLocal":row[0], "title":row[2], "excerpt":row[3],
            "excerptLimit":400,"sourceCharacterCount":length,"excerptTruncated":length > 400,"contentComplete":length <= 400}));
        lines.push(format!(
            "- {} (edited {})\n  {}",
            row[2],
            when(&row[0]),
            row[3]
        ));
    }
    let complete = found.source_complete && records.len() == found.total;
    let mut display = if lines.is_empty() {
        format!("No notes mention “{query}”.")
    } else {
        format!("Notes mentioning “{query}”:\n{}", lines.join("\n"))
    };
    if !complete {
        display += &format!(
            "\nPartial notes result: showing {} of {} matching notes.",
            records.len(),
            found.total
        );
    }
    Ok(evidence(
        "notes",
        json!({"app":"notes","query":query,"matches":"title_or_plaintext","limit":6,"excerptLimit":400}),
        records,
        Some(found.total),
        complete,
        display,
    ))
}

async fn find_notes(query: &str) -> Result<String, String> {
    Ok(find_notes_evidence(query, Launch::Allow).await?["text"]
        .as_str()
        .unwrap_or("")
        .to_string())
}

fn music_evidence(app: &str, output: &str) -> Result<Value, String> {
    let name = player_script(app).0;
    let parts: Vec<_> = output.trim_end_matches(['\r', '\n']).split('\t').collect();
    let (state, records, display) = match parts.as_slice() {
        ["closed"] => (
            "closed",
            vec![],
            format!("{name} isn’t open, so nothing is playing."),
        ),
        ["stopped"] => ("stopped", vec![], format!("Nothing is playing in {name}.")),
        [state @ ("playing" | "paused"), track, artist, album, id, "__buntini_end__"] => {
            let record = json!({"id":nonempty(id), "reference":source_reference(app, nonempty(id), 0),
                "title":track, "artist":artist, "album":album, "state":state});
            let doing = if *state == "paused" { "paused on" } else { "playing" };
            (
                *state,
                vec![record],
                if app == "tv" {
                    format!("{name} is {doing}: “{track}”{}.", from_show(artist, album))
                } else {
                    format!("{name} is {doing}: “{track}” by {artist}, from {album}.")
                },
            )
        }
        _ => {
            return Err(format!(
                "{name} returned an incomplete playback state. Please try again."
            ))
        }
    };
    let mut result = evidence(
        "music",
        json!({"app":app,"action":"now_playing"}),
        records,
        Some(usize::from(!["closed", "stopped"].contains(&state))),
        true,
        display,
    );
    result["state"] = json!(state);
    Ok(result)
}

pub(crate) async fn control_music(
    app: &str,
    action: &str,
    query: &str,
    retry: bool,
) -> Result<String, String> {
    let (name, script) = player_script(app);
    let words = query.to_string();
    // On a retry, the song playing now is the wrong one.
    let avoid = if retry && app == "spotify" {
        osascript(SPOTIFY, &["now_playing".into(), String::new()], 10)
            .await
            .ok()
            .and_then(|now| {
                let parts: Vec<_> = now.trim().split('\t').collect();
                match parts.as_slice() {
                    [_, title, artist, _] if !title.is_empty() && !artist.is_empty() => {
                        Some(format!("{title} by {artist}"))
                    }
                    _ => None,
                }
            })
    } else {
        None
    };
    let query = if app == "spotify" && !query.is_empty() {
        format!("spotify:search:{}", percent(query))
    } else {
        query.to_string()
    };
    let result = osascript(script, &[action.into(), query.clone()], 20).await?;
    if result.trim() == "search" {
        return Ok(
            match crate::skills::music::press_play(&words, avoid).await {
                // Say what Spotify is actually playing, not what was asked for.
                Ok(pressed) => {
                    // Spotify takes a moment to switch; wait until it reports the new song.
                    let mut now = String::new();
                    let mut confirmed = false;
                    for _ in 0..8 {
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        now = osascript(SPOTIFY, &["now_playing".into(), String::new()], 10)
                            .await
                            .unwrap_or_default();
                        if matches_pressed_track(&pressed, &now) {
                            confirmed = true;
                            break;
                        }
                    }
                    match now.trim().split('\t').collect::<Vec<_>>().as_slice() {
                    ["playing", track, artist, _] if confirmed => format!("Playing “{track}” by {artist} in Spotify."),
                    ["playing", track, artist, _] => format!("Spotify is playing “{track}” by {artist}, but I couldn’t confirm that the requested song started."),
                    _ => format!("Pressed play for {pressed} in Spotify, but it hasn’t confirmed playback yet."),
                }
                }
                Err(why) => format!("Opened Spotify’s search for that, but didn’t start it: {why}"),
            },
        );
    }
    let parts: Vec<&str> = result.trim().split('\t').collect();
    let read = action == "now_playing" || matches!(parts.as_slice(), ["closed"] | ["stopped"] | ["notfound"]);
    if read {
        return Ok(played(app, name, action, &parts, None));
    }
    // The player is asked once, a moment later, what it's doing now: only that is claimed.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let now = osascript(script, &["now_playing".into(), String::new()], 10).await.unwrap_or_default();
    Ok(played(app, name, action, &parts, Some(now.trim())))
}

/// What a playback request did, in words: `result` is the player's answer to the request and
/// `now` its state read back afterwards. A change is claimed only when `now` shows it;
/// otherwise the reply says what was asked.
fn played(app: &str, name: &str, action: &str, result: &[&str], now: Option<&str>) -> String {
    let tv = app == "tv";
    match (action, result) {
        (_, ["closed"]) => return format!("{name} isn’t open, so nothing is playing."),
        (_, ["stopped"]) => return format!("Nothing is playing in {name}."),
        (_, ["notfound"]) => return format!("Nothing in your {name} library matches that."),
        ("now_playing", [state, track, show, episode]) if tv => {
            return format!("{name} is {}: “{track}”{}.", if *state == "paused" { "paused on" } else { "playing" }, from_show(show, episode));
        }
        ("now_playing", [state, track, artist, album]) => {
            return format!("{name} is {}: “{track}” by {artist}, from {album}.", if *state == "paused" { "paused on" } else { "playing" });
        }
        _ => {}
    }
    // The state read back: playing or paused, and on what.
    let parts: Vec<&str> = now.unwrap_or_default().split('\t').collect();
    let (state, on) = match parts.as_slice() {
        [state @ ("playing" | "paused"), track, second, third] if !track.is_empty() => {
            (*state, if tv { format!("“{track}”{}", from_show(second, third)) } else if second.is_empty() { format!("“{track}”") } else { format!("“{track}” by {second}") })
        }
        [state @ ("playing" | "paused" | "stopped"), ..] => (*state, String::new()),
        ["closed"] => ("closed", String::new()),
        _ => ("unknown", String::new()),
    };
    let playing = state == "playing";
    let now_on = |fallback: String| if playing && !on.is_empty() { format!("{name} is now playing {on}.") } else { fallback };
    match (action, result) {
        ("pause", _) if matches!(state, "paused" | "stopped") => format!("Paused {name}."),
        ("pause", _) if playing => format!("Asked {name} to pause, but it’s still playing."),
        ("pause", _) => format!("Asked {name} to pause."),
        ("next", _) => now_on(format!("Asked {name} for the next {}.", if tv { "episode" } else { "track" })),
        ("previous", _) => now_on(format!("Asked {name} to go back.")),
        (_, ["playlist", playlist]) if playing => format!("Playing the “{playlist}” playlist in {name}."),
        (_, ["playlist", playlist]) => format!("Asked {name} to play the “{playlist}” playlist."),
        (_, ["track", title, show]) if tv => {
            if playing && parts.get(1) == Some(title) { format!("Playing “{title}”{} in {name}.", from_show(show, "")) } else { now_on(format!("Asked {name} to play “{title}”.")) }
        }
        (_, ["track", track, artist]) => {
            if playing && parts.get(1) == Some(track) { format!("Playing “{track}” by {artist} in {name}.") } else { now_on(format!("Asked {name} to play “{track}” by {artist}.")) }
        }
        _ if playing && !on.is_empty() => format!("{name} is playing {on}."),
        _ if playing => format!("{name} is playing."),
        _ => format!("Asked {name} to play."),
    }
}

fn matches_pressed_track(label: &str, state: &str) -> bool {
    let parts: Vec<_> = state.trim().split('\t').collect();
    match parts.as_slice() {
        ["playing", track, artist, _] if !track.is_empty() && !artist.is_empty() => {
            let label = label.to_lowercase();
            label.starts_with(&track.to_lowercase()) && label.contains(&artist.to_lowercase())
        }
        _ => false,
    }
}

fn tab_scripts(app: &App) -> (String, String) {
    let (list, switch) = match app.id {
        "safari" => (SAFARI_TABS, SAFARI_SWITCH),
        "arc" => (ARC_TABS, ARC_SWITCH),
        _ => (CHROMIUM_TABS, CHROMIUM_SWITCH),
    };
    (
        list.replace("APP", app.name),
        switch.replace("APP", app.name),
    )
}

fn window_privacy_script(app: &App) -> Option<String> {
    let check = match app.id {
        "arc" => "incognito of front window",
        "chrome" | "brave" | "edge" => "mode of front window is \"incognito\"",
        _ => return None,
    };
    Some(format!(
        r#"on run argv
  if application "{name}" is not running then return "none"
  tell application "{name}"
    if (count of windows) is 0 then return "none"
    if {check} then return "private"
    return "public"
  end tell
end run
"#,
        name = app.name
    ))
}

/// AX exposes private Chromium pages too. Check the browser's own privacy flag
/// before asking AX for content or acting on its current tab.
pub(crate) async fn ensure_public_window(app: &App) -> Result<(), String> {
    let Some(script) = window_privacy_script(app) else {
        return Ok(());
    };
    match osascript(&script, &[], 10).await?.trim() {
        "public" => Ok(()),
        "private" => Err(format!(
            "The front window in {} is private. Switch to a regular window first.",
            app.name
        )),
        "none" => Err(format!("Open a page in {} first.", app.name)),
        _ => Err(format!(
            "I couldn’t check whether the window in {} is private.",
            app.name
        )),
    }
}

/// A tab is a browser-session reference, not a permanent page identifier.
/// Snapshot indices help explain results but must be refreshed before acting.
fn tab_records(app: &App, output: &str) -> Result<(Vec<Value>, CountedRows), String> {
    let found = counted_rows(output, 7, app.name)?;
    let mut records = Vec::new();
    for row in &found.rows {
        let window = row[0]
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("A browser returned an invalid window index.")?;
        let tab = row[1]
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("A browser returned an invalid tab index.")?;
        let showing = match row[2].as_str() {
            "true" => Some(true),
            "false" => Some(false),
            "unknown" => None,
            _ => return Err("A browser returned an invalid selected-tab state.".into()),
        };
        let reference = match nonempty(&row[6]) {
            Some(id) => {
                json!({"kind":"browser_session","app":app.id,"id":id,"windowId":nonempty(&row[5]),"mustRevalidate":true})
            }
            None => {
                json!({"kind":"snapshot","app":app.id,"windowIndex":window,"tabIndex":tab,"mustRevalidate":true})
            }
        };
        records.push(json!({"id":nonempty(&row[6]),"reference":reference,"browser":app.id,"browserName":app.name,
            "windowIndex":window,"tabIndex":tab,"windowId":nonempty(&row[5]),"showing":showing,"title":row[3],"url":nonempty(&row[4]),
            "private":if app.id == "safari" { None } else { Some(false) }}));
    }
    Ok((records, found))
}

async fn browser_tabs_evidence(browsers: &[&App], query: &str) -> Result<Value, String> {
    let mut results = Vec::new();
    for app in browsers {
        // With nobody here, a browser macOS would have to ask about counts as unread.
        let read = if crate::controller::headless() { no_prompt_unasked(app.name).await } else { Ok(()) };
        let tabs = match read {
            Ok(()) => osascript(&tab_scripts(app).0, &[query.into()], 20).await,
            Err(error) => Err(error),
        };
        results.push((*app, tabs));
    }
    tabs_evidence(browsers, query, results)
}

fn tabs_evidence(
    browsers: &[&App],
    query: &str,
    results: Vec<(&App, Result<String, String>)>,
) -> Result<Value, String> {
    let mut records = Vec::new();
    let mut problems = Vec::new();
    let mut total = 0;
    let mut source_complete = true;
    for (app, result) in results {
        match result.and_then(|output| tab_records(app, &output)) {
            Ok((mut tabs, found)) => {
                records.append(&mut tabs);
                total += found.total;
                source_complete &= found.source_complete;
            }
            Err(error) => {
                problems.push(format!("{}: {error}", app.name));
                source_complete = false;
            }
        }
    }
    if records.is_empty() && !problems.is_empty() {
        return Err(problems.join(" "));
    }
    records.truncate(40);
    let complete = source_complete && records.len() == total;
    let names = browsers
        .iter()
        .map(|app| app.name)
        .collect::<Vec<_>>()
        .join(", ");
    let privacy = if browsers.iter().any(|app| app.id == "safari") {
        "private windows are skipped where supported; Safari does not identify private windows"
    } else {
        "private windows are skipped"
    };
    let mut display = if records.is_empty() {
        if source_complete {
            if query.is_empty() {
                format!("No open tabs in {names} ({privacy}, and closed browsers aren’t opened).")
            } else {
                format!("No open tab in {names} mentions “{query}”.")
            }
        } else {
            format!("No matching tabs were returned from the readable windows in {names}; some windows could not be read.")
        }
    } else {
        let lines = records
            .iter()
            .map(|tab| {
                format!(
                    "- {} window {}{}: {} — {}",
                    tab["browserName"].as_str().unwrap_or(""),
                    tab["windowIndex"],
                    if tab["showing"] == true {
                        " (showing)"
                    } else {
                        ""
                    },
                    crate::personal_answer::no_links(tab["title"].as_str().unwrap_or("")),
                    tab["url"].as_str().unwrap_or("")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "Open browser tabs{}, {privacy}:\n{lines}",
            if query.is_empty() {
                String::new()
            } else {
                format!(" mentioning “{query}”")
            }
        )
    };
    if !complete {
        display += &format!("\nPartial tab result: {} tabs returned; other tabs or unreadable windows may be omitted.", records.len());
    }
    if !problems.is_empty() {
        display += &format!("\nCouldn’t read {}", problems.join(" "));
    }
    let mut result = evidence(
        "browser_tabs",
        json!({"browsers":browsers.iter().map(|app|app.id).collect::<Vec<_>>(),
        "query":query,"limit":40,"perBrowserLimit":80,"privacy":privacy}),
        records,
        source_complete.then_some(total),
        complete,
        display,
    );
    result["errors"] = json!(problems);
    Ok(result)
}

/// Compatibility display used by the browser skill; data collection is shared.
pub(crate) async fn browser_tabs(browsers: &[&App], query: &str) -> Result<String, String> {
    Ok(browser_tabs_evidence(browsers, query).await?["text"]
        .as_str()
        .unwrap_or("")
        .to_string())
}

/// Brings the first matching tab to the front, in the first browser that has one.
pub(crate) async fn switch_tab(browsers: &[&App], query: &str) -> Result<String, String> {
    for app in browsers {
        let title = osascript(&tab_scripts(app).1, &[query.into()], 20).await?;
        if !title.trim().is_empty() {
            return Ok(format!("Switched to “{}” in {}.", title.trim(), app.name));
        }
    }
    Ok(format!("No open tab mentions “{query}”."))
}

struct PageSnapshot {
    title: String,
    url: String,
    text: String,
    original_length: usize,
}
fn parse_page(output: &str) -> Result<Option<PageSnapshot>, String> {
    if ["closed", "none"].contains(&output.trim()) {
        return Ok(None);
    }
    let (head, body) = output
        .split_once('\n')
        .ok_or("Safari returned incomplete page data.")?;
    let parts: Vec<_> = head.split('\t').collect();
    if parts.len() != 3 {
        return Err("Safari returned incomplete page data.".into());
    }
    let original_length = parts[2]
        .trim()
        .parse::<usize>()
        .map_err(|_| "Safari returned an invalid page length.")?;
    let text = body
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(8000)
        .collect();
    Ok(Some(PageSnapshot {
        title: parts[0].trim().into(),
        url: parts[1].trim().into(),
        text,
        original_length,
    }))
}

/// The compatibility view retains the larger 8,000-character snapshot used by
/// the browser skill. The model-facing read below advertises its smaller bound.
pub(crate) async fn safari_page() -> Result<Option<(String, String, String)>, String> {
    Ok(parse_page(&osascript(SAFARI_PAGE, &[], 20).await?)?.map(|page| {
        let cut = page.original_length > 8000;
        (page.title, page.url, if cut { format!("{}{PAGE_CUT}", page.text) } else { page.text })
    }))
}

/// Ends the text of a page that was longer than what was read.
/// Ends text of which only the start was read: a page, a window or an email.
pub(crate) const PAGE_CUT: &str = "\n\n[The rest wasn't read.]";

/// The email selected in Mail, for "this". Mail must be allowed in Settings → Apps.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedMail {
    pub id: String,
    pub message_id: String,
    pub received: String,
    pub sender: String,
    pub subject: String,
    pub text: String,
    pub truncated: bool,
    pub selected: usize,
}

pub(crate) async fn selected_mail() -> Result<Option<SelectedMail>, String> {
    parse_selected_mail(&osascript(MAIL_SELECTED, &[], 10).await?)
}

fn parse_selected_mail(output: &str) -> Result<Option<SelectedMail>, String> {
    if ["closed", "none", ""].contains(&output.trim()) {
        return Ok(None);
    }
    let (head, body) = output.split_once('\n').unwrap_or((output, ""));
    let parts: Vec<&str> = head.split('\t').map(str::trim).collect();
    let [received, message_id, sender, subject, id, length, selected] = parts[..] else {
        return Err("Mail returned incomplete message data.".into());
    };
    let length: usize = length
        .parse()
        .map_err(|_| "Mail returned an invalid message length.")?;
    let text: String = body.trim().chars().take(4000).collect();
    Ok(Some(SelectedMail {
        id: id.into(),
        message_id: message_id.into(),
        received: received.into(),
        sender: sender.into(),
        subject: subject.into(),
        truncated: length > text.chars().count(),
        text,
        selected: selected.parse().unwrap_or(1),
    }))
}

/// An unreplied inbox message, for "what needs a reply?".
#[derive(Debug, Clone, PartialEq)]
pub struct MailHeader {
    pub received: String,
    pub id: String,
    pub read: bool,
    pub flagged: bool,
    /// Whether a To recipient is one of the user's account addresses; None if unknown.
    pub to_me: Option<bool>,
    pub to_count: usize,
    pub sender: String,
    pub subject: String,
    /// The Message-ID header, which a reply to this email must answer.
    pub message_id: String,
}

/// Unreplied inbox messages from the last `days` days (at most 60), and how many there were.
pub(crate) async fn unreplied_mail(days: u32, launch: Launch) -> Result<(Vec<MailHeader>, usize), String> {
    parse_unreplied(&osascript_if(MAIL_TRIAGE, "Mail", launch, &[days.to_string()], 60).await?)
}

fn parse_unreplied(output: &str) -> Result<(Vec<MailHeader>, usize), String> {
    let found = counted_rows(output, 9, "Mail")?;
    let flag = |value: &str| match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err("Mail returned an invalid message status. Please try again.".to_string()),
    };
    let mut headers = Vec::new();
    for row in &found.rows {
        headers.push(MailHeader {
            received: row[0].clone(),
            id: nonempty(&row[1]).ok_or("Mail returned a message without an ID.")?.into(),
            read: flag(&row[2])?,
            flagged: flag(&row[3])?,
            to_me: if row[4] == "unknown" { None } else { Some(flag(&row[4])?) },
            to_count: row[5].parse().unwrap_or(0),
            sender: row[6].clone(),
            subject: row[7].clone(),
            message_id: row[8].clone(),
        });
    }
    headers.sort_by(|a, b| b.received.cmp(&a.received));
    Ok((headers, found.total))
}

/// The opening (up to 500 characters) of each message by Mail-local ID.
pub(crate) async fn mail_openings(
    ids: &[String],
    launch: Launch,
) -> Result<std::collections::HashMap<String, String>, String> {
    if ids.is_empty() {
        return Ok(Default::default());
    }
    Ok(rows(&osascript_if(MAIL_TEXT, "Mail", launch, ids, 40).await?)
        .into_iter()
        .filter(|row| row.len() >= 2)
        .map(|row| (row[0].clone(), row[1].clone()))
        .collect())
}

/// Who sent inbox messages from the last `days` days whose sender or subject contains
/// `query`, newest first, as (received, sender, subject). Headers only, never message
/// text: a goal waiting on someone's reply only needs to know one arrived, and that it
/// isn't an automatic one.
pub(crate) async fn inbox_senders(query: &str, days: u32, launch: Launch) -> Result<Vec<(String, String, String)>, String> {
    let output = osascript_if(MAIL_LIST, "Mail", launch, &[query.into(), "0".into(), days.to_string()], 60).await?;
    let mut rows = counted_rows(&output, 6, "Mail")?.rows;
    rows.sort_by(|a, b| b[0].cmp(&a[0]));
    Ok(rows.into_iter().map(|row| (row[0].clone(), row[3].clone(), row[4].clone())).collect())
}

/// A record for the memory index: (time, ID, title, text).
pub type Recent = (String, String, String, String);

/// Notes changed in the last `days` days (at most 300). Notes must be allowed.
pub(crate) async fn recent_notes(days: u32, launch: Launch) -> Result<Vec<Recent>, String> {
    let output = osascript_if(NOTES_RECENT, "Notes", launch, &[days.to_string()], 120).await?;
    let found = counted_rows(&output, 4, "Notes")?;
    Ok(found
        .rows
        .into_iter()
        .map(|row| (row[0].clone(), row[1].clone(), row[2].clone(), row[3].clone()))
        .collect())
}

/// Inbox messages from the last `days` days, newest `limit` with their openings, as
/// (received, Mail ID, "subject — from sender", opening). Mail must be allowed.
///
/// Openings are read 40 at a time. When a batch fails (Mail timed out), its messages are
/// left out and the error comes back beside the rest, so the index keeps what it had for
/// them instead of losing the whole inbox.
pub(crate) async fn recent_mail(
    days: u32,
    limit: usize,
    launch: Launch,
) -> Result<(Vec<Recent>, Option<String>), String> {
    let output = osascript_if(MAIL_LIST, "Mail", launch, &["".into(), "0".into(), days.to_string()], 120).await?;
    let mut rows = counted_rows(&output, 6, "Mail")?.rows;
    rows.sort_by(|a, b| b[0].cmp(&a[0]));
    rows.truncate(limit);
    let ids: Vec<String> = rows.iter().filter_map(|row| nonempty(&row[5]).map(str::to_string)).collect();
    let mut openings = std::collections::HashMap::new();
    let mut missed = std::collections::HashSet::new();
    let mut failed = None;
    for batch in ids.chunks(40) {
        match mail_openings(batch, launch).await {
            Ok(found) => openings.extend(found),
            // Mail was quit part-way through; reading on would open it again.
            Err(error) if left_alone(&error) => return Err(error),
            Err(error) => {
                missed.extend(batch.iter().cloned());
                failed = Some(error);
            }
        }
    }
    let read = rows
        .into_iter()
        .filter(|row| !row[5].is_empty() && !missed.contains(&row[5]))
        .map(|row| {
            let opening = openings.get(&row[5]).cloned().unwrap_or_default();
            (row[0].clone(), row[5].clone(), format!("{} — from {}", row[4], row[3]), opening)
        })
        .collect();
    Ok((read, failed))
}

/// The paths selected in Finder, for "this". macOS asks once before Buntini may see them.
pub(crate) async fn selected_finder_items() -> Result<Vec<String>, String> {
    Ok(osascript(FINDER_SELECTED, &[], 10)
        .await?
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(str::to_string)
        .collect())
}

fn page_evidence(output: &str) -> Result<Value, String> {
    let mut records = Vec::new();
    let display = match parse_page(output)? {
        None => "No page is open in Safari.".into(),
        Some(page) => {
            let text: String = page.text.chars().take(2500).collect();
            let truncated = page.original_length > 2500;
            let display = format!(
                "The page showing in Safari: “{}” ({})\n{}{}",
                page.title,
                page.url,
                if text.is_empty() {
                    "The page has no readable text."
                } else {
                    &text
                },
                if truncated {
                    "\nPage text is a bounded excerpt; remaining content is omitted."
                } else {
                    ""
                }
            );
            records.push(json!({"id":Value::Null,"reference":{"kind":"snapshot","app":"safari","surface":"front_document","mustRevalidate":true},
                "title":page.title,"url":nonempty(&page.url),"text":text,"textLimit":2500,
                "sourceCharacterCount":page.original_length,"textTruncated":truncated,"contentComplete":!truncated,
                "private":Value::Null}));
            display
        }
    };
    let count = records.len();
    Ok(evidence(
        "browser_page",
        json!({"app":"safari","surface":"front_document","textLimit":2500,
        "privacy":"Safari does not identify private windows"}),
        records,
        Some(count),
        true,
        display,
    ))
}

async fn read_page() -> Result<String, String> {
    Ok(
        page_evidence(&osascript(SAFARI_PAGE, &[], 20).await?)?["text"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    )
}

/// Runs a read or playback call (already validated, for an allowed app) and returns
/// plain text for the model.
pub async fn run(
    tool: &str,
    args: &Map<String, Value>,
    helper_path: &Path,
    settings: &Settings,
) -> Result<String, String> {
    let get = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    match tool {
        "read_mail" => {
            read_mail(
                &get("query"),
                args.get("unread").and_then(Value::as_bool).unwrap_or(false),
                args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize,
            )
            .await
        }
        "read_calendar" => Ok(describe_events(
            &get("day"),
            &events(helper_path, &get("day")).await?,
        )),
        "read_reminders" => Ok(describe_reminders(&reminders(helper_path).await?)),
        "find_notes" => find_notes(&get("query")).await,
        "find_contact" => Ok(find_contact(helper_path, &get("name")).await?["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()),
        "list_shortcuts" => Ok(shortcut_evidence(&get("query"), &shortcut_names().await?)["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()),
        "control_music" => control_music(&get("app"), &get("action"), &get("query"), false).await,
        "browser_tabs" => browser_tabs(&browsers_for(settings, args), &get("query")).await,
        "switch_tab" => switch_tab(&browsers_for(settings, args), &get("query")).await,
        "read_page" => read_page().await,
        _ => Err("Unknown app tool.".into()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    id: &'static str,
    name: &'static str,
    can: &'static [&'static str],
    note: Option<&'static str>,
    installed: bool,
    allowed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppList {
    apps: Vec<AppStatus>,
    /// Every other app in the Applications folders, which Buntini can open when asked.
    others: Vec<String>,
}

pub(crate) fn app_names() -> Vec<String> {
    let home = std::env::var("HOME")
        .map(|home| PathBuf::from(home).join("Applications"))
        .ok();
    let mut names: Vec<String> = [
        "/Applications",
        "/Applications/Utilities",
        "/System/Applications",
        "/System/Applications/Utilities",
    ]
    .iter()
    .map(PathBuf::from)
    .chain(home)
    .filter_map(|dir| std::fs::read_dir(dir).ok())
    .flatten()
    .flatten()
    .filter_map(|entry| {
        entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(".app"))
            .map(str::to_string)
    })
    .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// Opens Shortcuts on a new shortcut, from a reply that found none that fits.
#[tauri::command]
pub async fn new_shortcut() -> Result<(), String> {
    let mut command = Command::new("/usr/bin/open");
    command.arg("shortcuts://create-shortcut");
    crate::actions::output(command, 15).await.map(|_| ())
}

/// The apps Buntini can work with and whether each is allowed, plus the rest it can open.
#[tauri::command]
pub fn app_list(state: tauri::State<'_, crate::controller::AppState>) -> Result<AppList, String> {
    let settings = state.store.lock().unwrap().settings()?;
    let apps: Vec<AppStatus> = APPS
        .iter()
        .map(|app| AppStatus {
            id: app.id,
            name: app.name,
            can: app.can,
            note: app.note,
            installed: installed(app),
            allowed: allowed(&settings, app.id),
        })
        .collect();
    let others = app_names()
        .into_iter()
        .filter(|name| !APPS.iter().any(|app| app.name == name))
        .collect();
    Ok(AppList { apps, others })
}

/// Whether Buntini may use Accessibility (pressing play in Spotify, reading pages in
/// Chrome, Brave, Edge and Arc, locking the screen). With `ask`, macOS shows its prompt.
#[tauri::command]
pub async fn accessibility(ask: bool) -> bool {
    tokio::task::spawn_blocking(move || crate::ax::trusted(ask))
        .await
        .unwrap_or(false)
}

/// Asks macOS for permission right after the user allows Calendar or Reminders, so the
/// prompt appears in Settings rather than in the middle of a chat. Other apps are asked
/// the first time Buntini uses them.
#[tauri::command]
pub async fn check_app(
    id: String,
    state: tauri::State<'_, crate::controller::AppState>,
) -> Result<String, String> {
    asked_for(check_app_asked(id, state)).await
}

async fn check_app_asked(
    id: String,
    state: tauri::State<'_, crate::controller::AppState>,
) -> Result<String, String> {
    let helper_path = state.models.apple_helper().to_path_buf();
    match id.as_str() {
        "calendar" => events(
            &helper_path,
            &chrono::Local::now().format("%Y-%m-%d").to_string(),
        )
        .await
        .map(|_| "Ready".into()),
        "reminders" => reminders(&helper_path)
            .await
            .map(|_| "Ready".into()),
        "contacts" => contacts_access(&helper_path).await,
        // A read through System Events, so macOS asks for Automation access now.
        "mac_settings" => crate::mac_settings::read("dock_autohide")
            .await
            .map(|_| "Ready".into())
            .or_else(|_| Ok("Allow Buntini under Privacy & Security → Automation".into())),
        // Pressing play on a song you name uses Accessibility; ask for it now.
        "spotify" => Ok(
            if tokio::task::spawn_blocking(|| crate::ax::trusted(true))
                .await
                .unwrap_or(false)
            {
                "Ready".into()
            } else {
                "Songs by name need Accessibility".into()
            },
        ),
        _ => Ok(String::new()),
    }
}

/// A real read's evidence, for tests: two of the eight emails an inbox holds.
#[cfg(test)]
pub(crate) fn sample_inbox(unread: bool) -> Value {
    let output = "2026-11-04 10:00\tm2\tfalse\tBob\tInvoice\t102\n2026-11-04 09:00\tm1\tfalse\tAna\tLease\t101\n__buntini_summary__\t8\t2\ttrue";
    mail_evidence("", unread, 8, counted_rows(output, 6, "Mail").unwrap(), Some("101\tCan you sign by Friday\t22")).unwrap()
}

/// An inbox as `read_mail` would find it, searched and filtered the way Mail does:
/// (received, read, sender, subject, opening) rows, newest first.
#[cfg(test)]
pub(crate) fn inbox_world(query: &str, unread: bool, limit: usize, inbox: &[(&str, bool, &str, &str, &str)]) -> Value {
    let wanted = query.to_lowercase();
    let found: Vec<(usize, &(&str, bool, &str, &str, &str))> = inbox
        .iter()
        .enumerate()
        .filter(|(_, row)| !unread || !row.1)
        .filter(|(_, row)| wanted.is_empty() || row.2.to_lowercase().contains(&wanted) || row.3.to_lowercase().contains(&wanted))
        .collect();
    let mut output: Vec<String> = found.iter().map(|(at, row)| format!("{}\tm{at}\t{}\t{}\t{}\t{at}", row.0, row.1, row.2, row.3)).collect();
    output.push(format!("__buntini_summary__\t{0}\t{0}\ttrue", found.len()));
    // As `MAIL_TEXT` gives them: the first 500 characters, tabs and line breaks as spaces.
    let opening = |body: &str| body.chars().take(500).map(|c| if matches!(c, '\t' | '\r' | '\n') { ' ' } else { c }).collect::<String>();
    let openings: Vec<String> = found.iter().map(|(at, row)| format!("{at}\t{}\t{}", opening(row.4), row.4.chars().count())).collect();
    mail_evidence(query, unread, limit, counted_rows(&output.join("\n"), 6, "Mail").unwrap(), Some(&openings.join("\n"))).unwrap()
}

/// Where an app stands once the user has asked to connect it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Connection {
    Ready,
    /// Mail is allowed but has no account to read.
    NoAccount,
    /// macOS said no; only System Settings can change that.
    Denied,
}

const COUNT_MAIL_ACCOUNTS: &str = "on run argv\n  tell application \"Mail\" to return count of accounts\nend run\n";

fn mail_connection(counted: Result<String, String>) -> Result<Connection, String> {
    match counted {
        Ok(count) => match count.trim().parse::<u32>() {
            Ok(0) => Ok(Connection::NoAccount),
            Ok(_) => Ok(Connection::Ready),
            Err(_) => Err("Mail didn’t say which accounts it has. Try again.".into()),
        },
        // errAEEventNotPermitted: the Automation switch for Mail is off.
        Err(error) if error.contains("-1743") || error.contains("Not authorized") => Ok(Connection::Denied),
        Err(error) => Err(error),
    }
}

fn calendar_connection(read: Result<(), String>) -> Result<Connection, String> {
    match read {
        Ok(()) => Ok(Connection::Ready),
        Err(error) if error.starts_with("macOS hasn’t allowed") => Ok(Connection::Denied),
        Err(error) => Err(error),
    }
}

/// Connects Mail or Calendar now, so macOS asks while the user is looking at the card
/// rather than in the middle of a later request. Connecting Mail may open it.
#[tauri::command]
pub async fn connect_app(
    id: String,
    state: tauri::State<'_, crate::controller::AppState>,
) -> Result<Connection, String> {
    asked_for(connect_app_asked(id, state)).await
}

async fn connect_app_asked(
    id: String,
    state: tauri::State<'_, crate::controller::AppState>,
) -> Result<Connection, String> {
    match id.as_str() {
        // Long enough to answer the macOS prompt.
        "mail" => mail_connection(osascript(COUNT_MAIL_ACCOUNTS, &[], 90).await),
        "calendar" => {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            calendar_connection(events(state.models.apple_helper(), &today).await.map(|_| ()))
        }
        _ => Err("That app can’t be connected here.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_is_claimed_only_once_the_player_says_so() {
        let ok: &[&str] = &["ok"];
        assert_eq!(played("music", "Music", "pause", ok, Some("paused\tSo What\tMiles Davis\tKind of Blue")), "Paused Music.");
        assert_eq!(played("music", "Music", "pause", ok, Some("playing\tSo What\tMiles Davis\tKind of Blue")), "Asked Music to pause, but it’s still playing.");
        assert_eq!(played("spotify", "Spotify", "pause", ok, Some("")), "Asked Spotify to pause.", "nothing read back, nothing claimed");
        assert_eq!(played("music", "Music", "next", ok, Some("playing\tBlue in Green\tMiles Davis\tKind of Blue")), "Music is now playing “Blue in Green” by Miles Davis.");
        assert_eq!(played("music", "Music", "next", ok, Some("closed")), "Asked Music for the next track.");
        assert_eq!(played("tv", "TV", "next", ok, Some("paused\tEpisode 2\tSeverance\tSeason 1, Episode 2")), "Asked TV for the next episode.");
        assert_eq!(played("music", "Music", "previous", ok, None), "Asked Music to go back.");
        assert_eq!(played("music", "Music", "play", ok, Some("playing\tSo What\tMiles Davis\tKind of Blue")), "Music is playing “So What” by Miles Davis.");
        assert_eq!(played("music", "Music", "play", ok, Some("paused\tSo What\tMiles Davis\tKind of Blue")), "Asked Music to play.");
        assert_eq!(played("music", "Music", "play", &["track", "So What", "Miles Davis"], Some("playing\tSo What\tMiles Davis\tKind of Blue")), "Playing “So What” by Miles Davis in Music.");
        assert_eq!(played("music", "Music", "play", &["track", "So What", "Miles Davis"], Some("stopped")), "Asked Music to play “So What” by Miles Davis.");
        assert_eq!(played("music", "Music", "play", &["playlist", "Focus"], Some("playing\tA\tB\tC")), "Playing the “Focus” playlist in Music.");
        assert_eq!(played("music", "Music", "play", &["playlist", "Focus"], Some("paused\tA\tB\tC")), "Asked Music to play the “Focus” playlist.");
        assert_eq!(played("music", "Music", "now_playing", &["paused", "So What", "Miles Davis", "Kind of Blue"], None), "Music is paused on: “So What” by Miles Davis, from Kind of Blue.");
        assert_eq!(played("music", "Music", "play", &["notfound"], None), "Nothing in your Music library matches that.");
    }

    #[test]
    fn connecting_mail_tells_no_account_and_refusal_apart_from_a_failure() {
        assert_eq!(mail_connection(Ok("2\n".into())), Ok(Connection::Ready));
        assert_eq!(mail_connection(Ok("0".into())), Ok(Connection::NoAccount));
        assert!(mail_connection(Ok("many".into())).is_err(), "never guessed");
        assert_eq!(mail_connection(Err("execution error: Not authorized to send Apple events to Mail. (-1743)".into())), Ok(Connection::Denied));
        assert_eq!(mail_connection(Err("That took too long".into())), Err("That took too long".into()));
    }

    #[test]
    fn connecting_calendar_tells_refusal_apart_from_a_failure() {
        assert_eq!(calendar_connection(Ok(())), Ok(Connection::Ready));
        assert_eq!(calendar_connection(Err("macOS hasn’t allowed Buntini to read that. Allow it in System Settings.".into())), Ok(Connection::Denied));
        assert_eq!(calendar_connection(Err("Calendar didn’t answer in time.".into())), Err("Calendar didn’t answer in time.".into()));
    }

    #[test]
    fn unreplied_mail_rows_are_typed_and_sorted_newest_first() {
        let output = "2026-10-27 08:00\t11\ttrue\tfalse\ttrue\t1\tAna <ana@x.com>\tLease\tl-1@x.com\n2026-10-28 10:00\t12\tfalse\ttrue\tunknown\t3\tnoreply@shop.com\tYour order\t\n__buntini_summary__\t5\t2\ttrue";
        let (headers, total) = parse_unreplied(output).unwrap();
        assert_eq!(total, 5);
        assert_eq!(headers[0].id, "12");
        assert_eq!(headers[0].to_me, None);
        assert!(headers[0].flagged && !headers[0].read);
        assert_eq!(headers[1].to_me, Some(true));
        assert_eq!(headers[1].message_id, "l-1@x.com");
        assert_eq!(headers[0].message_id, "");
        assert!(parse_unreplied("2026-10-27 08:00\t11\tmaybe\tfalse\ttrue\t1\tA\tB\tC\n__buntini_summary__\t1\t1\ttrue").is_err());
        assert!(parse_unreplied("__buntini_summary__\t1\t0\ttrue").unwrap().0.is_empty());
    }

    #[test]
    fn the_selected_email_is_parsed_or_refused_never_guessed() {
        assert_eq!(parse_selected_mail("none").unwrap(), None);
        assert_eq!(parse_selected_mail("closed\n").unwrap(), None);
        let found = parse_selected_mail(
            "2026-10-29 09:15\t<a@b>\tAna Silva <ana@example.com>\tLease renewal\t42\t5000\t2\nCan you sign\nby Friday?",
        )
        .unwrap()
        .unwrap();
        assert_eq!(found.subject, "Lease renewal");
        assert_eq!(found.id, "42");
        assert_eq!(found.selected, 2);
        assert_eq!(found.text, "Can you sign\nby Friday?");
        assert!(found.truncated);
        assert!(parse_selected_mail("2026-10-29 09:15\t<a@b>\tAna").is_err());
        assert!(parse_selected_mail("a\tb\tc\td\te\tlots\t1\nbody").is_err());
    }

    #[test]
    fn notes_suffix_fallback_preserves_identifiers_and_reports_its_actual_query() {
        let literal = "BuntiniQA-01234567-0123-4567-8901-012345678901 Handoff";
        let original = format!("{literal} note");
        assert_eq!(notes_query_fallback(&original).as_deref(), Some(literal));
        assert_eq!(
            notes_query_fallback("Project Notes").as_deref(),
            Some("Project")
        );
        for query in [
            "note",
            "notes",
            "Footnotes",
            "Notebook",
            "Do not shorten other words",
            "x note",
        ] {
            assert_eq!(notes_query_fallback(query), None, "{query}");
        }
        let output = format!("2026-10-29 15:00\towned-note-id\t{literal}\tAlex owns the draft.\t20\n__buntini_summary__\t1\t1\ttrue");
        let found = notes_fallback_evidence(&original, literal, &output).unwrap();
        assert_eq!(found["scope"]["query"], original);
        assert_eq!(found["scope"]["effectiveQuery"], literal);
        assert_eq!(found["records"][0]["id"], "owned-note-id");
        assert!(validate_evidence("find_notes", &json!({"query":original}), &found, true).is_ok());
    }

    #[test]
    fn typed_calendar_preserves_source_ids_and_exact_dst_instants() {
        let agenda: Agenda<Event> = parse_helper_rows(&format!("{}\n{}", json!({
            "id":"event-17","calendarId":"work-4","calendar":"Work","modifiedAt":"2026-10-22T12:00:00Z",
            "start":"2026-11-01 01:30","end":"2026-11-01 01:45","startAt":"2026-11-01T06:30:00Z","endAt":"2026-11-01T06:45:00Z",
            "allDay":false,"title":"Repeated hour","location":"Office"}), json!({"type":"agenda_summary","total":1,"returned":1,"complete":true}))).unwrap();
        let value = calendar_evidence("2026-11-01", &agenda);
        assert_eq!(value["schemaVersion"], 1);
        assert!(
            chrono::DateTime::parse_from_rfc3339(value["observedAt"].as_str().unwrap()).is_ok()
        );
        assert_eq!(value["records"], value["events"]);
        assert_eq!(value["records"][0]["id"], "event-17");
        assert_eq!(value["records"][0]["reference"]["kind"], "app_local");
        assert_eq!(value["records"][0]["start"], "2026-11-01T06:30:00+00:00");
        assert_eq!(
            value["records"][0]["modifiedAt"],
            "2026-10-22T12:00:00+00:00"
        );
        assert!(
            validate_evidence("read_calendar", &json!({"day":"2026-11-01"}), &value, true).is_ok()
        );
    }

    #[test]
    fn typed_reminders_distinguish_date_only_due_times_and_missing_identity() {
        let agenda = Agenda {
            items: vec![
                Reminder {
                    id: Some("reminder-7".into()),
                    calendar_id: Some("home-2".into()),
                    title: "Bins".into(),
                    due: "2026-10-23".into(),
                    due_date_only: Some(true),
                    list: "Home".into(),
                    ..Default::default()
                },
                Reminder {
                    title: "Call".into(),
                    due: "2026-10-23 00:00".into(),
                    due_at: Some("2026-10-23T04:00:00Z".into()),
                    due_date_only: Some(false),
                    ..Default::default()
                },
                Reminder {
                    title: "Someday".into(),
                    ..Default::default()
                },
            ],
            total: 4,
        };
        let value = reminder_evidence(&agenda);
        assert_eq!(value["complete"], false);
        assert_eq!(value["total"], 4);
        assert_eq!(value["records"][0]["dueLocal"], "2026-10-23");
        assert!(
            value["records"][0]["due"].is_null(),
            "date-only reminders must not invent midnight"
        );
        assert_eq!(value["records"][1]["due"], "2026-10-23T04:00:00+00:00");
        assert_eq!(value["records"][1]["reference"]["kind"], "snapshot");
        assert!(value["records"][1]["id"].is_null());
        assert!(value["records"][2]["dueDateOnly"].is_null());
        assert!(validate_evidence("read_reminders", &json!({}), &value, false).is_ok());
    }

    #[test]
    fn counted_app_protocol_rejects_dropped_rows_and_false_empty_results() {
        let valid = "a\tb\n__buntini_summary__\t3\t1\ttrue\n";
        assert_eq!(counted_rows(valid, 2, "Test").unwrap().total, 3);
        for invalid in [
            "",
            "a\tb",
            "__buntini_summary__\t3\t1\ttrue",
            "a\tb\n__buntini_summary__\t0\t1\ttrue",
            "a\n__buntini_summary__\t1\t1\ttrue",
            "a\tb\n__buntini_summary__\t1\t1\tmaybe",
        ] {
            assert!(
                counted_rows(invalid, 2, "Test").is_err(),
                "accepted {invalid:?}"
            );
        }
        assert!(counted_rows("__buntini_summary__\t0\t0\ttrue", 2, "Test")
            .unwrap()
            .rows
            .is_empty());
    }

    #[test]
    fn a_partial_mail_read_still_counts_every_message_by_day() {
        let inbox: Vec<(String, bool, String, String, String)> = (0..12)
            .map(|at| {
                let day = if at < 6 { "2026-11-17" } else { "2026-11-16" };
                (format!("{day} {:02}:00", 20 - at), at % 4 != 0, format!("Sender {at}"), format!("Subject {at}"), "Hi".to_string())
            })
            .collect();
        let rows: Vec<(&str, bool, &str, &str, &str)> = inbox.iter().map(|row| (row.0.as_str(), row.1, row.2.as_str(), row.3.as_str(), row.4.as_str())).collect();
        let value = inbox_world("", false, 8, &rows);
        let text = value["text"].as_str().unwrap();
        assert!(text.contains("counting all 12: Tue 17 Nov: 6 (2 unread); Mon 16 Nov: 6 (1 unread)."), "{text}");
        assert_eq!(value["scope"]["countsByDay"][1], json!({"day":"2026-11-16","messages":6,"unread":1}));
        // Everything shown: nothing more to count.
        let few = inbox_world("", false, 8, &rows[..3]);
        assert!(!few["text"].as_str().unwrap().contains("by day"));
    }

    #[test]
    fn a_made_up_email_body_over_several_lines_comes_through_whole() {
        let rows = [("2026-11-17 09:00", false, "Gus <gus@example.com>", "Rent review", "Hi,\n\nYour rent goes from $1,350 to $1,420.\tThanks")];
        let text = inbox_world("", false, 8, &rows)["text"].as_str().unwrap().to_string();
        assert!(text.contains("Your rent goes from $1,350 to $1,420.") && text.contains("Thanks"), "{text}");
    }

    #[test]
    fn mail_evidence_reports_query_bounds_body_truncation_and_unavailable_content() {
        let output = "2026-10-22 09:00\tm1\tfalse\tAlice\tInvoice\t101\n2026-10-22 10:00\tm2\tfalse\tBob\tLease\t102\n__buntini_summary__\t8\t2\ttrue";
        let value = mail_evidence(
            "lease",
            true,
            2,
            counted_rows(output, 6, "Mail").unwrap(),
            Some("102\tOpening\t701"),
        )
        .unwrap();
        assert_eq!(value["records"][0]["id"], "102");
        assert_eq!(value["records"][0]["messageId"], "m2");
        assert_eq!(value["records"][0]["excerptTruncated"], true);
        assert_eq!(value["records"][0]["contentComplete"], false);
        assert!(value["records"][1]["excerpt"].is_null());
        assert_eq!(
            value["records"][1]["contentUnavailableReason"],
            "body_not_returned"
        );
        assert_eq!(value["total"], 8);
        assert_eq!(value["complete"], false);
        assert_eq!(value["scope"]["lookbackDays"], 120);
        assert_eq!(value["scope"]["order"], "newest_in_scanned_prefix");
        assert!(validate_evidence(
            "read_mail",
            &json!({"query":"lease","unread":true,"limit":2}),
            &value,
            false
        )
        .is_ok());
        assert!(validate_evidence(
            "read_mail",
            &json!({"query":"unrelated","unread":true,"limit":2}),
            &value,
            false
        )
        .is_err());
        assert!(mail_evidence(
            "lease",
            true,
            2,
            counted_rows(&output.replace("\tfalse\t", "\ttrue\t"), 6, "Mail").unwrap(),
            None
        )
        .is_err());
    }

    #[test]
    fn notes_evidence_keeps_real_ids_and_marks_excerpt_coverage() {
        let value = notes_evidence("Packing", "2026-10-22 12:30\tx-coredata://note/7\tPacking\tPassport and adapter\t900\n__buntini_summary__\t2\t1\ttrue").unwrap();
        assert_eq!(value["records"][0]["id"], "x-coredata://note/7");
        assert_eq!(value["records"][0]["excerpt"], "Passport and adapter");
        assert_eq!(value["records"][0]["excerptTruncated"], true);
        assert_eq!(value["complete"], false);
        assert!(
            validate_evidence("find_notes", &json!({"query":"Packing"}), &value, false).is_ok()
        );
        let mut invented_complete = value.clone();
        invented_complete["records"][0]["contentComplete"] = json!(true);
        assert!(validate_evidence(
            "find_notes",
            &json!({"query":"Packing"}),
            &invented_complete,
            false
        )
        .is_err());
        assert!(notes_evidence(
            "x",
            "2026-10-22 12:30\tid\tx\tx\tnot-a-length\n__buntini_summary__\t1\t1\ttrue"
        )
        .is_err());
    }

    #[test]
    fn browser_evidence_distinguishes_session_ids_and_incomplete_private_visibility() {
        let chrome = app("chrome").unwrap();
        let safari = app("safari").unwrap();
        let chrome_rows =
            "1\t2\ttrue\tExample\thttps://example.test\t41\t98\n__buntini_summary__\t1\t1\ttrue";
        let safari_rows = "1\t1\ttrue\tPersonal\thttps://example.test/private\t21\t\n__buntini_summary__\t1\t1\tfalse";
        let value = tabs_evidence(
            &[chrome, safari],
            "",
            vec![
                (chrome, Ok(chrome_rows.into())),
                (safari, Ok(safari_rows.into())),
            ],
        )
        .unwrap();
        assert_eq!(value["records"][0]["reference"]["kind"], "browser_session");
        assert_eq!(value["records"][0]["id"], "98");
        assert_eq!(value["records"][0]["private"], false);
        assert_eq!(value["records"][1]["reference"]["kind"], "snapshot");
        assert!(value["records"][1]["id"].is_null() && value["records"][1]["private"].is_null());
        assert!(value["total"].is_null());
        assert_eq!(value["complete"], false);
        assert!(validate_evidence("browser_tabs", &json!({}), &value, false).is_ok());
        assert!(
            tabs_evidence(&[chrome], "", vec![(chrome, Err("not authorized".into()))]).is_err()
        );
    }

    #[test]
    fn page_evidence_marks_bounded_text_and_never_manufactures_identity() {
        let value = page_evidence(&format!(
            "Long page\thttps://example.test\t9000\n{}",
            "x".repeat(8000)
        ))
        .unwrap();
        assert_eq!(value["records"][0]["text"].as_str().unwrap().len(), 2500);
        assert_eq!(value["records"][0]["contentComplete"], false);
        assert_eq!(value["records"][0]["sourceCharacterCount"], 9000);
        assert!(value["records"][0]["id"].is_null());
        assert!(validate_evidence("read_page", &json!({}), &value, false).is_ok());
        assert_eq!(page_evidence("closed").unwrap()["count"], 0);
        assert!(page_evidence("Title\tURL\ntruncated").is_err());
        assert!(page_evidence("Title\tURL\tunknown\ntext").is_err());
    }

    #[test]
    fn playback_evidence_requires_a_complete_state_and_preserves_track_identity() {
        let value = music_evidence(
            "spotify",
            "paused\tSong\tArtist\tAlbum\tspotify:track:17\t__buntini_end__\n",
        )
        .unwrap();
        assert_eq!(value["state"], "paused");
        assert_eq!(value["records"][0]["id"], "spotify:track:17");
        assert!(validate_evidence(
            "control_music",
            &json!({"action":"now_playing","app":"spotify"}),
            &value,
            false
        )
        .is_ok());
        assert_eq!(music_evidence("music", "closed").unwrap()["count"], 0);
        assert!(music_evidence("music", "playing\tSong\tArtist\tAlbum").is_err());
        let missing =
            music_evidence("music", "playing\tSong\tArtist\tAlbum\t\t__buntini_end__").unwrap();
        assert_eq!(missing["records"][0]["reference"]["kind"], "snapshot");
    }

    #[test]
    fn saved_evidence_cannot_fake_a_complete_calendar_or_an_empty_app() {
        let args = json!({"day":"2026-10-23"});
        let valid = calendar_evidence(
            "2026-10-23",
            &Agenda {
                items: vec![],
                total: 0,
            },
        );
        assert!(validate_evidence("read_calendar", &args, &valid, true).is_ok());
        for bad in [
            Value::Null,
            json!("No events"),
            json!({"kind":"calendar","day":"2026-10-23","events":[],"total":0,"complete":true}),
        ] {
            assert!(validate_evidence("read_calendar", &args, &bad, true).is_err());
        }
        for (field, replacement) in [
            ("day", json!("2026-10-24")),
            ("kind", json!("notes")),
            ("records", json!([{}])),
            ("count", json!(2)),
            ("complete", json!(false)),
            ("observedAt", json!("yesterday")),
        ] {
            let mut bad = valid.clone();
            bad[field] = replacement;
            assert!(
                validate_evidence("read_calendar", &args, &bad, true).is_err(),
                "accepted changed {field}"
            );
        }
        let partial = calendar_evidence(
            "2026-10-23",
            &Agenda {
                items: vec![],
                total: 1,
            },
        );
        assert!(validate_evidence("read_calendar", &args, &partial, true).is_err());
        assert!(validate_evidence("read_calendar", &args, &partial, false).is_ok(), "partial coverage is a valid observation, but cannot satisfy a complete-calendar dependency");
        let notes = notes_evidence("x", "__buntini_summary__\t0\t0\ttrue").unwrap();
        assert!(validate_evidence("find_notes", &json!({"query":"x"}), &notes, false).is_ok());
        let mut fake_empty = notes;
        fake_empty["total"] = json!(1);
        assert!(
            validate_evidence("find_notes", &json!({"query":"x"}), &fake_empty, false).is_err()
        );
    }

    #[test]
    fn model_projection_preserves_source_records_and_never_strips_receipts_or_errors() {
        let source = calendar_evidence(
            "2026-10-23",
            &Agenda {
                items: vec![Event {
                    id: Some("event-7".into()),
                    start: "2026-10-23 09:00".into(),
                    end: "2026-10-23 09:30".into(),
                    title: "Appointment".into(),
                    ..Default::default()
                }],
                total: 1,
            },
        );
        let projected = model_evidence(&source);
        assert!(projected.get("events").is_none() && projected.get("text").is_none());
        for field in [
            "records",
            "count",
            "total",
            "complete",
            "scope",
            "observedAt",
            "day",
            "schemaVersion",
        ] {
            assert_eq!(projected[field], source[field]);
        }
        assert!(
            source.get("events").is_some() && source.get("text").is_some(),
            "stored evidence is unchanged"
        );
        for value in [
            json!({"receipt":{"outcome":"unknown","objectId":"destination-7"},"text":"Preserve receipt text"}),
            json!({"error":"Permission denied","retryAllowed":true,"text":"Preserve error text"}),
            json!({"kind":"calendar","records":[],"text":"unversioned legacy evidence"}),
            json!("Plain source text"),
        ] {
            assert_eq!(model_evidence(&value), value);
        }
    }

    #[test]
    fn calendar_planning_evidence_keeps_offset_and_source_fields() {
        let agenda = Agenda {
            items: vec![Event {
                start: "2026-10-23 09:00".into(),
                end: "2026-10-23 09:30".into(),
                all_day: false,
                title: "Standup".into(),
                location: "Office".into(),
                ..Default::default()
            }],
            total: 1,
        };
        let evidence = calendar_evidence("2026-10-23", &agenda);
        let observed =
            chrono::DateTime::parse_from_rfc3339(evidence["events"][0]["start"].as_str().unwrap())
                .unwrap();
        assert_eq!(
            observed
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            agenda.items[0].start
        );
        assert_eq!(evidence["events"][0]["title"], "Standup");
        assert_eq!(evidence["events"][0]["location"], "Office");
        assert_eq!(evidence["complete"], true);
        assert_eq!(evidence["total"], 1);
    }

    #[test]
    fn calls_are_checked_and_normalised() {
        let mail = validate("read_mail", &json!({"query":" invoice ","limit":40})).unwrap();
        assert_eq!(mail["query"], "invoice");
        assert_eq!(mail["limit"], 20, "at most twenty messages");
        assert!(
            validate("read_mail", &json!({"folder":"Sent"})).is_err(),
            "unknown keys are refused"
        );
        assert!(validate("read_calendar", &json!({"day":"tomorrow"})).is_err());
        assert!(
            validate("read_calendar", &json!({})).unwrap()["day"]
                .as_str()
                .unwrap()
                .len()
                == 10,
            "today by default"
        );
        assert!(validate("find_notes", &json!({})).is_err());
        assert!(validate("control_music", &json!({"app":"vlc","action":"play"})).is_err());
        assert_eq!(validate("control_music", &json!({"app":"tv","action":"pause"})).unwrap()["app"], "tv");
        assert_eq!(from_show("Severance", "Season 1, Episode 2"), " from Severance, Season 1, Episode 2");
        assert_eq!(from_show("", ""), "", "a film is just its name");
        let watching = music_evidence("tv", "playing\tGood News About Hell\tSeverance\tSeason 1, Episode 1\tABC\t__buntini_end__").unwrap();
        assert_eq!(watching["text"], "TV is playing: “Good News About Hell” from Severance, Season 1, Episode 1.");
        assert_eq!(music_evidence("tv", "closed").unwrap()["text"], "TV isn’t open, so nothing is playing.");
        assert!(validate("control_music", &json!({"action":"shuffle"})).is_err());
        let play = validate(
            "control_music",
            &json!({"app":"spotify","action":"pause","query":"jazz"}),
        )
        .unwrap();
        assert!(play.get("query").is_none(), "only play takes a query");
        assert!(validate("send_mail", &json!({})).is_err());
    }

    #[test]
    fn shortcuts_fit_by_the_users_words_and_records_are_checked() {
        let names = parse_shortcuts(
            "Lights On\nLiving Room Lights On\nLiving Room Lights Off\n  \nLock Front Door\nStart work\nLights On\nRun\n",
        );
        assert_eq!(names, ["Lights On", "Living Room Lights On", "Living Room Lights Off", "Lock Front Door", "Start work", "Run"]);
        let request = "Turn on the living room lights";
        // Most specific first, never the opposite switch, never a name of framing words.
        assert_eq!(matching_shortcuts(request, &names), ["Living Room Lights On", "Lights On"]);
        assert!(shortcut_covers(request, "Living Room Lights On"));
        assert!(!shortcut_covers(request, "Lights On"), "leaves out the room");
        assert_eq!(matching_shortcuts("please run my Start Work shortcut", &names), ["Start work"]);
        assert_eq!(matching_shortcuts("lock the front door", &names), ["Lock Front Door"]);
        assert!(matching_shortcuts("turn on the kitchen fan", &names).is_empty());
        assert!(matching_shortcuts("run it", &names).is_empty());

        assert_eq!(validate("list_shortcuts", &json!({})).unwrap(), Map::new());
        assert_eq!(validate("list_shortcuts", &json!({"query":" lights on "})).unwrap()["query"], "lights on");
        for invalid in [json!({"query":"a".repeat(101)}), json!({"name":"Lights On"}), json!({"query":7})] {
            assert!(validate("list_shortcuts", &invalid).is_err(), "{invalid}");
        }
        assert_eq!(for_call("list_shortcuts", &Map::new()).unwrap().id, "shortcuts");
        assert_eq!(for_call("run_shortcut", &Map::new()).unwrap().id, "shortcuts");

        let args = json!({"query":request});
        let evidence = shortcut_evidence(request, &names);
        assert_eq!(evidence["count"], 2);
        assert_eq!(evidence["records"][0]["name"], "Living Room Lights On");
        assert!(evidence["text"].as_str().unwrap().contains("“Living Room Lights On”"));
        assert!(validate_evidence("list_shortcuts", &args, &evidence, true).is_ok());
        // A record that doesn't fit the words, or a read for other words, is refused.
        let mut smuggled = evidence.clone();
        smuggled["records"][1] = json!({"id":"Unlock Front Door","reference":source_reference("shortcuts", Some("Unlock Front Door"), 1),"name":"Unlock Front Door"});
        assert!(validate_evidence("list_shortcuts", &args, &smuggled, false).is_err());
        assert!(validate_evidence("list_shortcuts", &json!({"query":"lock the front door"}), &evidence, false).is_err());
        let none = shortcut_evidence("turn on the kitchen fan", &names);
        assert_eq!(none["count"], 0);
        assert_eq!(none["text"], "None of your shortcuts fits “turn on the kitchen fan”.");
        let asked = shortcut_evidence("which shortcuts do I have?", &names);
        assert_eq!(asked["records"].as_array().map(Vec::len), Some(names.len().min(SHORTCUT_LIMIT)));
        assert!(validate_evidence("list_shortcuts", &json!({"query":"which shortcuts do I have?"}), &asked, false).is_ok());
        let all = shortcut_evidence("", &names);
        assert_eq!(all["count"], names.len());
        assert!(validate_evidence("list_shortcuts", &json!({}), &all, true).is_ok());
        let many: Vec<String> = (0..40).map(|n| format!("Scene {n}")).collect();
        let partial = shortcut_evidence("", &many);
        assert_eq!((partial["count"].as_u64(), partial["complete"].as_bool()), (Some(32), Some(false)));
        assert!(partial["text"].as_str().unwrap().ends_with("and 8 more."));
        assert!(validate_evidence("list_shortcuts", &json!({}), &partial, true).is_err());
        assert!(model_evidence(&evidence).get("text").is_none());
    }

    #[test]
    fn contact_lookups_are_typed_bounded_and_checked() {
        assert_eq!(validate("find_contact", &json!({"name":" Ana Silva "})).unwrap()["name"], "Ana Silva");
        for invalid in [json!({}), json!({"name":""}), json!({"name":"--events"}), json!({"name":"a".repeat(101)}), json!({"name":"Ana","limit":3})] {
            assert!(validate("find_contact", &invalid).is_err(), "{invalid}");
        }
        assert_eq!(for_call("find_contact", &Map::new()).unwrap().id, "contacts");
        assert_eq!(app("contacts").unwrap().share, Some(Share::Contacts));
        // Addresses that could not address a draft are dropped, so records and text agree.
        let output = json!({"contacts":[
            {"id":"c-1","name":"Ana Silva","emails":["ana@example.com","Ana Silva <ana@x.com>","nobody"],"phones":["+1 555 0100",""]},
            {"id":null,"name":"Ana Costa","emails":[],"phones":[]}
        ],"total":2,"returned":2,"complete":true}).to_string();
        let found = parse_contacts(&output).unwrap();
        assert_eq!(found.items[0].emails, ["ana@example.com"]);
        assert_eq!(found.items[0].phones, ["+1 555 0100"]);
        let args = json!({"name":"Ana"});
        let evidence = contact_evidence("Ana", &found);
        assert!(validate_evidence("find_contact", &args, &evidence, true).is_ok());
        assert_eq!(evidence["records"][1]["reference"]["kind"], "snapshot");
        assert!(evidence["text"].as_str().unwrap().contains("Ana Silva: ana@example.com, +1 555 0100"));
        assert!(model_evidence(&evidence).get("text").is_none());
        // A read for another name, a smuggled address or a hidden extra person is refused.
        assert!(validate_evidence("find_contact", &json!({"name":"Eve"}), &evidence, false).is_err());
        let mut smuggled = evidence.clone();
        smuggled["records"][0]["emails"] = json!(["Ana <eve@example.com>"]);
        assert!(validate_evidence("find_contact", &args, &smuggled, false).is_err());
        let mut uncounted = evidence.clone();
        uncounted["count"] = json!(1);
        assert!(validate_evidence("find_contact", &args, &uncounted, false).is_err());
        // More people matched than were read: the read says so and is never complete.
        let five: Vec<Value> = (0..5).map(|i| json!({"id":format!("c-{i}"),"name":"Ana","emails":[],"phones":[]})).collect();
        let partial = parse_contacts(&json!({"contacts":five,"total":6,"returned":5,"complete":false}).to_string()).unwrap();
        assert!(!partial.complete());
        let read = contact_evidence("Ana", &partial);
        assert!(validate_evidence("find_contact", &args, &read, false).is_ok());
        assert!(validate_evidence("find_contact", &args, &read, true).is_err());
        assert!(read["text"].as_str().unwrap().contains("first 5 of 6 people"));
        assert!(parse_contacts(&json!({"contacts":five,"total":6,"returned":5,"complete":true}).to_string()).is_err(), "a missing person cannot be called complete");
        let six: Vec<Value> = (0..6).map(|i| json!({"id":format!("c-{i}"),"name":"Ana","emails":[],"phones":[]})).collect();
        assert!(parse_contacts(&json!({"contacts":six,"total":6,"returned":6,"complete":true}).to_string()).is_err(), "at most five people per read");
        for broken in ["", "[]", "{\"contacts\":[],\"total\":1,\"returned\":0,\"complete\":true}", "{\"contacts\":[],\"total\":0,\"returned\":0,\"complete\":true,\"extra\":1}"] {
            assert!(parse_contacts(broken).is_err(), "{broken}");
        }
        assert_eq!(parse_contacts("{\"error\":\"denied\"}").unwrap_err(), CONTACTS_DENIED);
        let nobody = parse_contacts("{\"contacts\":[],\"total\":0,\"returned\":0,\"complete\":true}").unwrap();
        assert_eq!(describe_contacts("Zed", &nobody), "No one in Contacts matches “Zed”.");
        assert!(validate_evidence("find_contact", &json!({"name":"Zed"}), &contact_evidence("Zed", &nobody), true).is_ok());
    }

    #[test]
    fn only_allowed_apps_are_usable() {
        let mut settings = Settings::default();
        let args = Map::new();
        assert!(
            !permits(&settings, "draft_email", &args),
            "nothing is allowed until the user says so"
        );
        assert!(
            permits(&settings, "open_app", &args),
            "opening an app is asked each time instead"
        );
        settings.apps = vec!["mail".into()];
        let mail = APPS.iter().find(|app| app.id == "mail").unwrap();
        assert_eq!(permits(&settings, "read_mail", &args), installed(mail));
        let spotify = validate("control_music", &json!({"app":"spotify","action":"next"})).unwrap();
        assert!(
            !permits(&settings, "control_music", &spotify),
            "Music being allowed says nothing about Spotify"
        );
        assert_eq!(for_call("add_reminder", &args).unwrap().id, "reminders");
    }

    #[test]
    fn other_players_can_always_be_switched_on_and_is_never_offered_to_a_model() {
        let other = app(OTHER_PLAYERS).unwrap();
        assert!(installed(other) && other.tools.is_empty());
        let mut settings = Settings::default();
        settings.apps = vec![OTHER_PLAYERS.to_string()];
        assert!(allowed(&settings, OTHER_PLAYERS));
        assert!(!prompt_line(&settings).contains("Other players"));
    }

    #[test]
    fn tab_calls_use_only_allowed_browsers() {
        assert!(
            validate("switch_tab", &json!({})).is_err(),
            "switching needs words to look for"
        );
        assert!(validate("browser_tabs", &json!({"browser":"firefox"})).is_err());
        assert!(
            validate("read_page", &json!({"url":"https://example.com"})).is_err(),
            "only the page already showing"
        );
        let mut settings = Settings::default();
        let any = validate("browser_tabs", &json!({})).unwrap();
        assert!(!permits(&settings, "browser_tabs", &any));
        settings.apps = BROWSERS.iter().map(|id| id.to_string()).collect();
        let installed_browsers = APPS
            .iter()
            .filter(|app| BROWSERS.contains(&app.id) && installed(app))
            .count();
        assert_eq!(browsers_for(&settings, &any).len(), installed_browsers);
        let chrome = validate("browser_tabs", &json!({"browser":"chrome"})).unwrap();
        assert!(browsers_for(&settings, &chrome)
            .iter()
            .all(|app| app.id == "chrome"));
        for app in APPS.iter().filter(|app| BROWSERS.contains(&app.id)) {
            let (list, switch) = tab_scripts(app);
            assert!(
                list.contains(&format!("application \"{}\"", app.name))
                    && !list.contains("\"APP\"")
            );
            assert!(
                app.id == "safari" || list.contains("incognito") && switch.contains("incognito"),
                "{} skips private windows",
                app.name
            );
        }
    }

    #[test]
    fn results_read_plainly() {
        let events = Agenda {
            items: vec![
                Event {
                    start: "2026-10-22 09:00".into(),
                    end: "2026-10-22 09:15".into(),
                    all_day: false,
                    title: "Standup".into(),
                    location: String::new(),
                    ..Default::default()
                },
                Event {
                    start: "2026-10-22 00:00".into(),
                    end: "2026-10-23 00:00".into(),
                    all_day: true,
                    title: "Ana’s birthday".into(),
                    location: "Porto".into(),
                    ..Default::default()
                },
            ],
            total: 2,
        };
        assert_eq!(describe_events("2026-10-22", &events), "Calendar for Thursday 22 October:\n- 09:00–09:15: Standup\n- all day: Ana’s birthday at Porto");
        assert_eq!(
            describe_events(
                "2026-10-22",
                &Agenda {
                    items: vec![],
                    total: 0
                }
            ),
            "Nothing on the calendar for Thursday 22 October."
        );
        let reminders = Agenda {
            items: vec![Reminder {
                title: "Bins".into(),
                due: "2026-10-22 19:00".into(),
                list: "Home".into(),
                ..Default::default()
            }],
            total: 1,
        };
        assert_eq!(
            describe_reminders(&reminders),
            "Open reminders:\n- Bins (due Thu 22 Oct 19:00) [Home]"
        );
        assert_eq!(percent("lo-fi beats"), "lo%2Dfi%20beats");
    }

    #[tokio::test]
    async fn a_calendar_range_is_one_helper_call_that_must_echo_its_days() {
        let row = json!({"start":"2026-10-22 09:00", "end":"2026-10-22 10:00", "allDay":false, "title":"Standup", "location":""});
        let ranged = format!("{row}\n{}", json!({"type":"agenda_summary","returned":1,"total":1,"complete":true,"from":"2026-10-01","to":"2026-12-29"}));
        let events: Agenda<Event> = parse_helper_range(&ranged, Some(("2026-10-01", "2026-12-29"))).unwrap();
        assert_eq!(events.items[0].title, "Standup");
        // An older helper answers a range with the first day alone, and no echo.
        let one_day = format!("{row}\n{}", json!({"type":"agenda_summary","returned":1,"total":1,"complete":true}));
        assert!(parse_helper_range::<Event>(&one_day, Some(("2026-10-01", "2026-12-29"))).is_err());
        assert!(parse_helper_range::<Event>(&ranged, Some(("2026-10-02", "2026-12-29"))).is_err());
        assert!(parse_helper_rows::<Event>(&ranged).is_err(), "a day read never takes a ranged answer");
        // The helper is started once, with both days as its last arguments.
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("buntini-fm");
        std::fs::write(&fake, format!("#!/bin/sh\necho \"$@\" >> \"{}\"\necho '{row}'\necho '{{\"type\":\"agenda_summary\",\"returned\":1,\"total\":1,\"complete\":true,\"from\":\"'$2'\",\"to\":\"'$3'\"}}'\n", dir.path().join("calls").display())).unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let read = events_between(&fake, "2026-10-01", "2026-12-29").await.unwrap();
        assert_eq!(read.total, 1);
        assert_eq!(std::fs::read_to_string(dir.path().join("calls")).unwrap(), "--events 2026-10-01 2026-12-29\n");
    }

    #[test]
    fn app_reads_reject_corrupt_or_incomplete_helper_data() {
        let row = json!({"start":"2026-10-22 09:00", "end":"2026-10-22 10:00", "allDay":false, "title":"x".repeat(400), "location":"Room"});
        let rows = std::iter::repeat_n(row.to_string(), 30)
            .collect::<Vec<_>>()
            .join("\n");
        let output = format!(
            "{rows}\n{}",
            json!({"type":"agenda_summary","returned":30,"total":30,"complete":true})
        );
        assert!(output.len() > 4000);
        let events: Agenda<Event> = parse_helper_rows(&output).unwrap();
        assert_eq!(events.items.len(), 30);
        assert!(
            parse_helper_rows::<Event>(&output[..output.len() - 10]).is_err(),
            "truncation must not become missing events"
        );
        assert!(parse_helper_rows::<Event>(r#"{"title":"Meeting"}"#).is_err());
        assert!(
            parse_helper_rows::<Reminder>(r#"{"title":"Bins","due":false,"list":"Home"}"#).is_err()
        );
        assert!(parse_helper_rows::<Reminder>("warning: no access").is_err());
        assert!(
            parse_helper_rows::<Event>("").is_err(),
            "an absent completion record cannot prove an empty calendar"
        );
        assert!(
            parse_helper_rows::<Event>(&rows).is_err(),
            "a dropped final line cannot prove completeness"
        );
        let empty: Agenda<Event> = parse_helper_rows(
            r#"{"type":"agenda_summary","returned":0,"total":0,"complete":true}"#,
        )
        .unwrap();
        assert_eq!(empty.total, 0);
        for summary in [
            json!({"type":"agenda_summary","returned":29,"total":30,"complete":true}),
            json!({"type":"agenda_summary","returned":30,"total":29,"complete":false}),
            json!({"type":"agenda_summary","returned":30,"total":31,"complete":true}),
        ] {
            assert!(parse_helper_rows::<Event>(&format!("{rows}\n{summary}")).is_err());
        }
        let partial: Agenda<Event> = parse_helper_rows(&format!(
            "{rows}\n{}",
            json!({"type":"agenda_summary","returned":30,"total":41,"complete":false})
        ))
        .unwrap();
        assert!(describe_events("2026-10-22", &partial).contains("first 30 of 41 events"));
        assert!(
            parse_helper_rows::<Event>(&format!("{output}\n{row}")).is_err(),
            "a summary must be the final record"
        );
    }

    #[test]
    fn reminder_display_keeps_all_returned_items_and_reports_coverage() {
        let reminders = Agenda {
            items: (1..=50)
                .map(|n| Reminder {
                    title: format!("Task {n}"),
                    due: String::new(),
                    list: "Work".into(),
                    ..Default::default()
                })
                .collect(),
            total: 63,
        };
        let answer = describe_reminders(&reminders);
        assert!(answer.contains("Task 50") && answer.contains("first 50 of 63 open reminders"));
    }

    #[test]
    fn unread_mail_filters_before_sorting_and_limiting() {
        let output = "2026-10-22 11:00\tread\ttrue\tAlice\tInvoice\n2026-10-22 09:00\tearly\tfalse\tBob\tInvoice\n2026-10-22 10:00\tlatest\tfalse\tCleo\tInvoice";
        let unread = mail_rows(output, true, 1);
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0][1], "latest");
        assert_eq!(mail_rows(output, false, 1)[0][1], "read");
        assert!(validate("read_mail", &json!({"unread":"true"})).is_err());
        assert!(validate("read_mail", &json!({"limit":-1})).is_err());
        assert!(validate("control_music", &json!({"app":false,"action":"play"})).is_err());
    }

    #[test]
    fn spotify_confirmation_checks_both_the_track_and_artist() {
        let label = "Hey There Delilah by Plain White T's";
        assert!(matches_pressed_track(
            label,
            "playing\tHey There Delilah\tPlain White T's\tAlbum"
        ));
        assert!(!matches_pressed_track(
            label,
            "playing\tHey There Delilah\tKaraoke Band\tAlbum"
        ));
        assert!(!matches_pressed_track(
            label,
            "playing\tOther Song\tPlain White T's\tAlbum"
        ));
        assert!(!matches_pressed_track(
            label,
            "paused\tHey There Delilah\tPlain White T's\tAlbum"
        ));
        assert!(!matches_pressed_track(label, "playing\t\t\t"));
    }

    #[test]
    fn chromium_reads_check_the_front_windows_privacy_flag() {
        for id in ["chrome", "brave", "edge", "arc"] {
            let script = window_privacy_script(app(id).unwrap()).unwrap();
            assert!(script.contains("front window") && script.contains("incognito"));
            assert!(script.contains("return \"private\"") && script.contains("return \"none\""));
        }
        assert!(
            window_privacy_script(app("safari").unwrap()).is_none(),
            "Safari does not expose private mode"
        );
    }

    #[test]
    fn background_scripts_check_the_app_is_running() {
        for (source, app) in [(NOTES_RECENT, "Notes"), (NOTES_FIND, "Notes"), (MAIL_LIST, "Mail"), (MAIL_TEXT, "Mail"), (MAIL_TRIAGE, "Mail")] {
            let background = guarded(source, app, Launch::IfRunning);
            let check = format!("on run argv\n  if application \"{app}\" is not running then return \"{NOT_RUNNING_SENTINEL}\"\n");
            assert!(background.starts_with(&check), "{app}: the check comes before any tell");
            assert_eq!(background.matches("is not running").count(), 1);
            assert!(background.ends_with(source.split_once('\n').unwrap().1));
            // An explicit request may open the app.
            assert_eq!(guarded(source, app, Launch::Allow), source);
            assert!(!source.contains("is not running"));
        }
        assert!(is_not_running(&format!("Mail {NOT_RUNNING}")));
        assert!(!is_not_running("Mail returned incomplete data. Please try again."));
    }

    #[test]
    fn macoss_answer_about_scripting_an_app_is_read_right() {
        use automation::{consent_from, Consent};
        assert_eq!(consent_from(0), Consent::Allowed);
        assert_eq!(consent_from(-1744), Consent::WouldAsk);
        assert_eq!(consent_from(-1743), Consent::Denied);
        assert_eq!(consent_from(-600), Consent::NotRunning);
        assert_eq!(consent_from(-50), Consent::WouldAsk, "an unexpected answer never lets a read go ahead");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn asking_macos_about_scripting_shows_nothing_and_returns() {
        // Whatever the answer on this Mac, it comes back at once with no dialog.
        let started = std::time::Instant::now();
        let _ = automation::consent("com.apple.mail");
        let _ = automation::consent("com.apple.Notes");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn values_are_arguments_not_script() {
        for source in [
            MAIL_LIST,
            MAIL_TEXT,
            NOTES_FIND,
            MUSIC,
            SPOTIFY,
            CHROMIUM_TABS,
            CHROMIUM_SWITCH,
            ARC_TABS,
            ARC_SWITCH,
            SAFARI_TABS,
            SAFARI_SWITCH,
            SAFARI_PAGE,
        ] {
            assert!(
                source.contains("on run argv"),
                "every script reads its values from argv"
            );
        }
    }
}
