//! Localisation tables (English / Vietnamese), ported from `src/i18n.ts`.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Vi,
}

impl Lang {
    pub fn key(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Vi => "vi",
        }
    }

    /// Anything unknown maps to English.
    pub fn from_key(key: &str) -> Lang {
        match key {
            "vi" => Lang::Vi,
            _ => Lang::En,
        }
    }

    /// The other language (toggle/cycle helper).
    pub fn other(self) -> Lang {
        match self {
            Lang::En => Lang::Vi,
            Lang::Vi => Lang::En,
        }
    }
}

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn table(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        Lang::En => EN,
        Lang::Vi => VI,
    }
}

/// Raw template for `key`: requested language, then English, then the key itself.
fn template(lang: Lang, key: &str) -> String {
    lookup(table(lang), key)
        .or_else(|| lookup(EN, key))
        .unwrap_or(key)
        .to_string()
}

/// Translate `key` without interpolation (placeholders are left blank like `tf` with no args).
pub fn t(lang: Lang, key: &str) -> String {
    tf(lang, key, &[])
}

/// Translate `key` replacing `{name}` placeholders; unknown names become "".
pub fn tf(lang: Lang, key: &str, args: &[(&str, String)]) -> String {
    let tpl = template(lang, key);
    let mut out = String::with_capacity(tpl.len());
    let mut rest = tpl.as_str();
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end)
                if end > 0
                    && after[..end]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                out.push_str(&rest[..start]);
                let name = &after[..end];
                if let Some((_, v)) = args.iter().find(|(k, _)| *k == name) {
                    out.push_str(v);
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(&rest[..start + 1]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Localise a known backend error message (Vietnamese only); otherwise return it unchanged.
pub fn localized_error(lang: Lang, message: &str) -> String {
    if lang == Lang::Vi
        && let Some(v) = lookup(ERRORS_VI, message)
    {
        return v.to_string();
    }
    message.to_string()
}

static EN: &[(&str, &str)] = &[
    ("browserPreview", "Browser preview"),
    ("keyboardMode", "Keyboard mode"),
    ("controllerMode", "Controller mode"),
    ("openSettings", "Open settings"),
    ("closeSettings", "Close settings"),
    ("settings", "Settings"),
    ("settingsDisplay", "Display"),
    ("settingsAudio", "Audio"),
    ("settingsControlsTab", "Controls"),
    ("settingsLibrary", "Library"),
    ("settingsGeneral", "General"),
    ("switchTab", "Switch tab"),
    ("shelf", "Shelf"),
    ("addGame", "Add a game"),
    ("newGame", "New game"),
    ("add", "Add"),
    (
        "addBlurb",
        "Pick an .exe or a shortcut. It joins the row, ready for the couch.",
    ),
    ("fbEyebrowFolder", "Choose a folder"),
    ("fbEyebrowFile", "Choose a program"),
    ("fbPlacesHint", "Pick a drive or a folder to start."),
    ("fbUp", "Up one level"),
    ("fbEmpty", "Nothing to show here."),
    ("fbTruncated", "Showing the first {count} items."),
    ("fbLoading", "Loading…"),
    ("fbChooseHere", "Choose this folder"),
    ("fbPlaces", "Places"),
    ("fbSystemDialog", "System dialog"),
    ("fbCancel", "Cancel"),
    ("fbCurrent", "Current location: {path}"),
    (
        "fbHintKeys",
        "↑↓ Move · Enter Open · ← or Esc Back · Space Choose folder · P Places · , Cancel",
    ),
    (
        "fbHintKeysFile",
        "↑↓ Move · Enter Open or pick · ← or Esc Back · P Places · , Cancel",
    ),
    (
        "fbHintPad",
        "{open} Open · {back} Back · {choose} Choose folder · {places} Places · {cancel} Cancel",
    ),
    (
        "fbHintPadFile",
        "{open} Open or pick · {back} Back · {places} Places · {cancel} Cancel",
    ),
    ("pickProgram", "Pick an .exe or a shortcut"),
    ("onThisPc", "On this PC"),
    ("programMissing", "Program missing"),
    ("notLinked", "Not linked yet"),
    ("installedDlc", "{count} installed DLC"),
    ("installedDlcs", "{count} installed DLCs"),
    ("starting", "Starting"),
    ("play", "Play"),
    ("linkProgram", "Link a program"),
    ("link", "Link"),
    ("move", "Move"),
    ("choose", "Choose"),
    ("back", "Back"),
    ("coverArt", "Cover art"),
    ("cover", "Cover"),
    ("uninstall", "Uninstall"),
    ("exit", "Exit"),
    ("exitToTray", "Minimize to tray"),
    ("trayOpen", "Open G-Spot"),
    ("trayQuit", "Quit G-Spot"),
    ("homeButton", "Home button"),
    (
        "homeButtonGameBar",
        "Xbox Game Bar opens on the Home button. Turn this on to let G-Spot take it over, so Home brings G-Spot back from the tray.",
    ),
    (
        "homeButtonSteam",
        "Steam uses the Home button for its overlay. G-Spot can still bring itself back with Home from the tray; Steam's overlay is changed only in Steam.",
    ),
    (
        "homeButtonBoth",
        "Xbox Game Bar and Steam both use the Home button. Turn this on to take over Game Bar's shortcut; Steam's overlay is changed only in Steam.",
    ),
    (
        "homeButtonFailed",
        "Couldn't change the Home button setting. {error}",
    ),
    ("controllerInfo", "Controller info"),
    ("fullScreen", "Full screen"),
    ("settingsControls", "Settings controls"),
    ("shelfControls", "Shelf controls"),
    ("inputDevice", "Input device"),
    ("controllerDetails", "Controller details"),
    ("controllerDiagram", "Controller layout: {buttons}"),
    ("psDiagramFaces", "Cross, Circle, Square, Triangle"),
    (
        "sticksPaired",
        "Both sticks sit below the D-pad and face buttons.",
    ),
    (
        "sticksOffset",
        "The left stick sits above the D-pad; the right stick sits below the face buttons.",
    ),
    ("connection", "Connection"),
    ("connected", "Connected"),
    ("mapping", "Mapping"),
    ("battery", "Battery"),
    (
        "batterySystemNote",
        "Battery information is only shown when provided by the system.",
    ),
    ("notAvailable", "Not available"),
    ("charging", "charging"),
    ("standard", "Standard"),
    ("unspecified", "Unspecified"),
    ("unknownController", "Unknown controller"),
    ("close", "Close"),
    ("closeControllerHint", "{confirm} / {cancel}: close"),
    ("closeKeyboardHint", "Enter / Esc: close"),
    ("exitQuestion", "Exit G-Spot?"),
    (
        "exitDescription",
        "Are you sure you want to close the launcher?",
    ),
    ("cancel", "Cancel"),
    (
        "chooseConfirmCancelGamepad",
        "D-pad: choose · {confirm}: confirm · {cancel}: cancel",
    ),
    (
        "chooseConfirmCancelKeyboard",
        "← / →: choose · Enter: confirm · Esc: cancel",
    ),
    ("manageGame", "Manage game"),
    ("manageGameTitle", "Manage {title}"),
    ("removeFromGSpotConfirm", "Remove {title} from G-Spot?"),
    ("removeFromGSpot", "Remove from G-Spot"),
    (
        "removeFromShelfDescription",
        "This only removes the entry from G-Spot. It does not uninstall the game or delete its files.",
    ),
    (
        "removedFromShelfToast",
        "{title} was removed from G-Spot. The game was not uninstalled.",
    ),
    ("removingFromShelf", "Removing from G-Spot…"),
    (
        "waitingRemoval",
        "Removing only the shelf entry and managed artwork.",
    ),
    ("uninstallEyebrow", "Uninstall"),
    ("uninstallQuestion", "Uninstall {title}?"),
    ("uninstallGameQuestion", "Uninstall game?"),
    (
        "uninstalledToast",
        "{title} was uninstalled and removed from your shelf.",
    ),
    (
        "checkingUninstaller",
        "Checking for a real uninstaller on this PC.",
    ),
    (
        "gogUninstallDetail",
        "G-Spot uses GOG's quiet options where supported. Game-specific prompts may still appear; G-Spot leaves the uninstaller's saved-games choice unchanged.",
    ),
    (
        "steamUninstallDetail",
        "Steam will open its uninstall confirmation.",
    ),
    (
        "epicUninstallDetail",
        "Epic's uninstaller will open and may show prompts.",
    ),
    (
        "quietUninstallDetail",
        "Runs without prompts using the program's quiet uninstall settings.",
    ),
    (
        "interactiveUninstallDetail",
        "The program's uninstaller may open with prompts.",
    ),
    ("source", "Source"),
    ("sourceSteam", "Steam"),
    ("sourceEpicGames", "Epic Games"),
    ("sourceGog", "GOG"),
    ("sourceCustom", "Custom executable"),
    ("bgmMutedToast", "Background music muted."),
    ("bgmEnabledToast", "Background music enabled."),
    ("muteBgm", "Mute background music"),
    ("unmuteBgm", "Unmute background music"),
    ("muteBgmHint", "Mute BGM"),
    ("unmuteBgmHint", "Unmute BGM"),
    ("muteButton", "L3"),
    ("rearrange", "Move"),
    ("drop", "Drop"),
    ("reorderStarted", "Rearranging {title}. Choose a position."),
    ("reorderPosition", "Position {position} of {count}"),
    ("reorderSaving", "Saving game order…"),
    ("reorderCancelled", "Rearrangement cancelled."),
    ("reorderUnchanged", "Game kept its original position."),
    ("reorderSaved", "Game order saved."),
    ("reorderSaveFailed", "Could not save the new game order."),
    ("uninstaller", "Uninstaller"),
    ("mode", "Mode"),
    ("silent", "Silent"),
    ("interactive", "Interactive"),
    ("uninstalling", "Uninstalling…"),
    ("uninstallSilently", "Uninstall silently"),
    (
        "waitingUninstaller",
        "Waiting for the uninstaller to finish.",
    ),
    ("searching", "Searching"),
    ("noPreview", "No preview"),
    ("coverArtChoices", "Cover art choices"),
    ("lookingForArt", "Looking for cover art…"),
    ("noCoverArt", "No cover art found for this game."),
    ("useThisArt", "Use this art"),
    ("removeArt", "Remove art"),
    ("removeKey", "Remove key"),
    (
        "addKeyForMoreArt",
        "Add a SteamGridDB key in Settings for more art.",
    ),
    (
        "pickerControllerHint",
        "D-pad / stick browse · {confirm} apply · {remove} remove · {search} search · {cancel} back",
    ),
    (
        "pickerKeyboardHint",
        "Arrows browse · Enter apply · S search · Delete remove · Esc back",
    ),
    ("searchByName", "Search by name"),
    ("searchCoverArt", "Search cover art"),
    ("oskSpace", "Space"),
    ("oskDelete", "Delete"),
    ("oskClear", "Clear"),
    ("oskSearch", "Search"),
    ("oskCancel", "Cancel"),
    (
        "searchControllerHint",
        "D-pad choose · {confirm} type · {remove} delete · {search} search · {cancel} close",
    ),
    (
        "searchKeyboardHint",
        "Type a name · Enter search · Backspace delete · Esc close",
    ),
    ("artBy", "Art by {author} · SteamGridDB"),
    ("artSaved", "Cover art saved."),
    ("artRemoved", "Cover art removed."),
    ("exitDesktopOnly", "Exit is available in the desktop app."),
    (
        "previewLinkLaunch",
        "Browser preview. Run the desktop app to link and launch games.",
    ),
    (
        "previewArtwork",
        "Cover art search runs in the desktop app.",
    ),
    (
        "scanDesktopOnly",
        "Launcher scanning runs in the desktop app.",
    ),
    ("noNewGames", "No new Steam, Epic, or GOG games found."),
    ("addedOneGame", "Added one new game from your launchers."),
    (
        "addedManyGames",
        "Added {count} new games from your launchers.",
    ),
    ("customGamesEyebrow", "Custom games"),
    ("customGamesTitle", "Games found in your Games folders"),
    (
        "customGamesDescription",
        "Review {count} possible games. Nothing is added until you confirm your selection.",
    ),
    ("customGamesCandidates", "Custom game candidates"),
    ("selectAllGames", "Select all"),
    ("notNow", "Not now"),
    ("addSelectedGames", "Add selected ({count})"),
    ("addingGames", "Adding…"),
    ("ignoreSelectedGames", "Ignore selected ({count})"),
    ("ignoredPrograms", "Ignored programs"),
    (
        "ignoredProgramsDescription",
        "Programs you chose to hide from the custom games scan. Restore one to have it suggested again.",
    ),
    ("manageIgnored", "Manage ({count})"),
    ("ignoredEmpty", "Nothing is ignored."),
    (
        "ignoredRestored",
        "Restored {title}. It can be suggested again.",
    ),
    ("restore", "Restore"),
    (
        "ignoredKeyboardHint",
        "Arrows move · Enter restore · Esc back",
    ),
    (
        "ignoredGamepadHint",
        "D-pad / stick move · {confirm} restore · {cancel} back",
    ),
    (
        "customGamesIgnored",
        "Ignored {count}. They won't be suggested again.",
    ),
    (
        "customGamesNoLongerAvailable",
        "Those games are already on your shelf.",
    ),
    ("customGameAddedOne", "Added one custom game."),
    ("customGamesAddedMany", "Added {count} custom games."),
    (
        "customGamesKeyboardHint",
        "Arrows move · Space select · Enter add · Esc cancel",
    ),
    (
        "customGamesGamepadHint",
        "D-pad / stick move · {confirm} select/add · {cancel} cancel",
    ),
    (
        "autoArtworkFailed",
        "Some automatic cover searches failed. You can choose cover art manually.",
    ),
    ("keySaved", "SteamGridDB key saved."),
    ("keyRemoved", "SteamGridDB key removed."),
    ("settingsTitle", "Settings"),
    ("settingsEyebrow", "Device"),
    (
        "settingsIntro",
        "Personalize your shelf and manage installed games.",
    ),
    ("settingCount", "Eleven settings"),
    ("controllerLabelScheme", "Controller labels"),
    (
        "controllerLabelSchemeDescription",
        "Match button names and the controller diagram to your preferred layout.",
    ),
    ("controllerPlayStation", "PlayStation"),
    ("controllerXbox", "Xbox"),
    ("controllerNintendo", "Nintendo"),
    ("appearance", "Appearance"),
    ("night", "Night"),
    ("nightDetail", "Dark and easy on the eyes"),
    ("physical", "Physical"),
    ("physicalDetail", "Wood, metal, and CRT"),
    ("famicom", "Famicom"),
    ("famicomDetail", "Warm plastic and red controls"),
    (
        "themeNightDescription",
        "A dark shelf, designed for relaxed viewing from the couch.",
    ),
    (
        "themePhysicalDescription",
        "A tactile wood-and-metal console with a glowing CRT display.",
    ),
    (
        "themeFamicomDescription",
        "Warm molded plastic, red controls, and cartridge-era details.",
    ),
    ("selected", "Selected"),
    ("language", "Language"),
    (
        "languageDescription",
        "Choose the language used throughout G-Spot.",
    ),
    ("english", "English"),
    ("vietnamese", "Tiếng Việt"),
    ("steamGridDb", "SteamGridDB"),
    (
        "keySavedReady",
        "Your key is saved on this device. Cover search is ready.",
    ),
    (
        "keyOptional",
        "Optional: add your personal API key to search for game cover art.",
    ),
    ("apiKey", "SteamGridDB API key"),
    (
        "replaceSavedKey",
        "Paste a new key to replace the saved key",
    ),
    ("pasteKey", "Paste your key"),
    ("saving", "Saving…"),
    ("replaceKey", "Replace key"),
    ("saveKey", "Save key"),
    (
        "storedLocallyKeyHelp",
        "Stored locally and never returned to the interface. Get a key at steamgriddb.com/profile/preferences; access is opt-in and for personal, non-commercial use.",
    ),
    ("coverLabels", "Cover labels"),
    (
        "coverLabelsDescription",
        "Hide game names and developers on cards that have cover art.",
    ),
    ("labelsHidden", "Labels hidden"),
    ("labelsVisible", "Labels visible"),
    ("alwaysAnimate", "Always animate"),
    (
        "alwaysAnimateDescription",
        "Always show card transitions and shelf rearrangement, even when reduced motion is enabled.",
    ),
    ("padMouse", "Controller cursor while minimized"),
    (
        "padMouseDescription",
        "While G-Spot is minimized and no tracked game is running: right stick moves the cursor, A clicks, B right-clicks, left stick scrolls, and holding Select opens the Alt+Tab switcher.",
    ),
    ("displayAwake", "Keep display awake"),
    (
        "displayAwakeDescription",
        "Keep the screen on while G-Spot is visible. System sleep remains allowed.",
    ),
    ("backgroundMusic", "Background music"),
    (
        "backgroundMusicDescription",
        "Play the current theme's selected tracks while browsing.",
    ),
    ("navigationSound", "Game switching sound"),
    (
        "navigationSoundDescription",
        "Play a theme-matched sound when moving between games.",
    ),
    ("musicTracks", "Music tracks"),
    (
        "musicTracksDescription",
        "Select one or more tracks for the current theme.",
    ),
    ("audioOn", "On"),
    ("audioOff", "Off"),
    ("installedLaunchers", "Installed launchers"),
    (
        "launchersDescription",
        "Check Steam, Epic Games, and GOG for newly installed titles.",
    ),
    ("scanning", "Scanning…"),
    ("scanNow", "Scan now"),
    ("scanningLaunchers", "Scanning installed launchers…"),
    ("scanCompleteAddedOne", "Scan complete. Added one game."),
    (
        "scanCompleteAddedMany",
        "Scan complete. Added {count} games.",
    ),
    ("scanCompleteNone", "Scan complete. No new games found."),
    (
        "scanFinishedNotification",
        "Scan finished. See the notification for details.",
    ),
    ("changesSaved", "Changes are saved on this device."),
    ("done", "Done"),
    (
        "languageSaveFailed",
        "Could not save the language preference.",
    ),
    (
        "labelPreferenceSaveFailed",
        "Could not save the cover-label preference.",
    ),
    ("themeSaveFailed", "Could not save the theme."),
    ("genericError", "Something went wrong."),
    ("settingsSaveSync", "Save sync"),
    ("saveSyncSettingsTitle", "Save sync"),
    (
        "saveSyncDescription",
        "Keep savegames for GOG and custom games in step between PCs through a shared folder. Off until you turn it on.",
    ),
    (
        "saveSyncOnlyDesktop",
        "Save sync is available in the desktop app.",
    ),
    ("saveSyncWindowsOnly", "Save sync is Windows-only for now."),
    ("saveSyncOn", "On"),
    ("saveSyncOff", "Off"),
    ("saveSyncFolderTitle", "Sync folder"),
    (
        "saveSyncFolderDescription",
        "A folder both PCs can reach, such as a NAS share or a cloud-drive folder. G-Spot only reads and writes files there.",
    ),
    ("saveSyncChooseFolder", "Choose folder"),
    ("saveSyncFolderNone", "No folder chosen"),
    ("saveSyncDeviceTitle", "Name of this PC"),
    (
        "saveSyncDeviceDescription",
        "Shown on the other PC when it finds saves from this one.",
    ),
    ("saveSyncDeviceLabel", "Name of this PC"),
    ("saveSyncCapTitle", "Size limit per game"),
    (
        "saveSyncCapDescription",
        "Games with more save data than this are skipped, with a warning. Press to change.",
    ),
    ("saveSyncCapValue", "{count} MB"),
    ("saveSyncManifestTitle", "Save locations"),
    (
        "saveSyncManifestDescription",
        "G-Spot uses the community Ludusavi list to find where games keep saves. It is downloaded after you turn Save sync on, then cached.",
    ),
    ("saveSyncManifestStatus", "{count} games known"),
    ("saveSyncManifestNever", "Not downloaded yet"),
    ("saveSyncManifestUpdate", "Update list"),
    ("saveSyncManifestUpdating", "Updating…"),
    ("saveSyncManifestUpdated", "Save locations updated."),
    ("saveSyncEnableAllTitle", "Enable for detected games"),
    (
        "saveSyncEnableAllDescription",
        "Turn on sync for every GOG or custom game with a known save location.",
    ),
    ("saveSyncEnableAll", "Enable all"),
    (
        "saveSyncEnabledAllToast",
        "Save sync is on for the detected games.",
    ),
    ("gitSyncTitle", "Git sync"),
    (
        "gitSyncDescription",
        "If the sync folder is a clone of a private git repository, pull and push it with the git already installed and signed in on this PC.",
    ),
    ("gitPull", "Pull"),
    ("gitPush", "Push"),
    ("gitAbort", "Abort rebase"),
    ("gitRunning", "Running git…"),
    ("gitGameRunning", "Close the running game before using git."),
    ("gitStatusNoFolder", "Choose a sync folder first."),
    ("gitStatusChecking", "Checking git…"),
    ("gitStatusUnavailable", "Git can't be used here: {reason}"),
    ("gitStatusReady", "Ready on branch {branch}."),
    (
        "gitStatusCounts",
        "Branch {branch}: {ahead} to push, {behind} to pull.",
    ),
    ("gitStatusSyncOff", "Turn on Save sync first."),
    (
        "saveSyncTurnOnFirst",
        "Turn on Save sync to use the dimmed options.",
    ),
    ("saveSyncSavedToast", "Save sync settings saved."),
    ("saveSyncDialogTitle", "Save sync"),
    (
        "saveSyncNotEligible",
        "{title} uses its store's own cloud saves, so G-Spot leaves it alone.",
    ),
    (
        "saveSyncNeedsSetup",
        "Save sync is off. Turn it on in Settings and choose a sync folder first.",
    ),
    ("saveSyncGameOff", "Save sync is off for this game."),
    ("saveSyncTurnOn", "Turn on for this game"),
    ("saveSyncTurnOff", "Turn off for this game"),
    ("saveSyncLinkExisting", "Link to a game in the sync folder"),
    ("saveSyncLinkNone", "No synced games in the folder yet."),
    ("saveSyncLinkHeading", "Pick the game to link"),
    ("saveSyncSyncNow", "Sync now"),
    ("saveSyncPush", "Send this PC's saves"),
    ("saveSyncPull", "Get the other PC's saves"),
    ("saveSyncRestoreBackup", "Restore a backup"),
    ("saveSyncLocate", "Locate saves manually"),
    ("saveSyncBack", "Back"),
    ("saveSyncClose", "Close"),
    ("saveSyncBusy", "Working…"),
    ("saveSyncKeyLabel", "Synced as {key}"),
    ("saveSyncNoBackups", "No backups yet."),
    ("saveSyncBackupHeading", "Pick a backup to restore"),
    (
        "saveSyncPickSaveFolder",
        "Pick the folder where {title} keeps its saves",
    ),
    ("saveSyncChoiceFirstTitle", "Which saves should win?"),
    (
        "saveSyncChoiceConflictTitle",
        "Both PCs changed these saves",
    ),
    (
        "saveSyncChoiceBody",
        "This PC: {localFiles} files, {localSize}, changed {localTime}. {device}: {remoteFiles} files, {remoteSize}, saved {remoteTime}. Saves you don't keep are backed up first.",
    ),
    ("saveSyncKeepLocal", "Keep this PC's saves"),
    ("saveSyncUseRemote", "Use {device}'s saves"),
    ("saveSyncCancel", "Cancel"),
    ("saveSyncUpToDate", "Saves are already in sync."),
    ("saveSyncPushed", "Saves sent to the sync folder."),
    (
        "saveSyncPushedConflict",
        "Both PCs changed these saves. This PC's were newer, so they were kept.",
    ),
    ("saveSyncPulled", "Saves updated from the sync folder."),
    (
        "saveSyncPulledConflict",
        "Both PCs changed these saves. The other PC's were newer. Yours were backed up.",
    ),
    ("saveSyncRestored", "Backup restored."),
    (
        "saveSyncManualOnly",
        "This game was started through another program, so G-Spot can't tell when you finish. Use Save sync after playing.",
    ),
    ("saveSyncSkipped", "Nothing synced. {reason}"),
    (
        "saveSyncTooLarge",
        "These saves are {size}, over the {cap} limit, so they weren't synced.",
    ),
    (
        "saveSyncNeedsLocation",
        "G-Spot doesn't know where this game keeps its saves. Choose the folder.",
    ),
    (
        "saveSyncUnsupported",
        "This game keeps its saves in the registry, which Save sync can't handle yet.",
    ),
    (
        "saveSyncUnreachable",
        "Couldn't reach the sync folder. It will try again later. {message}",
    ),
    ("saveSyncToast", "{title}: {message}"),
    ("saveSyncBadgeSynced", "Synced"),
    ("saveSyncBadgeConflict", "Conflict"),
    ("saveSyncBadgeChoose", "Choose"),
    ("saveSyncBadgeOffline", "Offline"),
    ("saveSyncBadgeTooLarge", "Too large"),
    ("saveSyncBadgeLocation", "Set folder"),
    ("saveSyncBadgeUnsupported", "Unsupported"),
    ("saveSyncHint", "Save sync"),
    ("modeLocal", "Local"),
    ("modeDiscovery", "Discovery"),
    ("browse", "Browse"),
    ("discoveryEyebrow", "Could run on this PC"),
    ("discoveryMeetsRecommended", "Meets recommended specs"),
    ("discoveryMeetsMinimum", "Meets minimum specs"),
    ("discoveryPillRecommended", "Recommended"),
    ("discoveryPillMinimum", "Minimum"),
    (
        "discoveryEstimate",
        "An estimate from your detected hardware, not a guarantee.",
    ),
    ("discoveryCheckOs", "Windows"),
    ("discoveryCheckCpu", "Processor"),
    ("discoveryCheckGpu", "Graphics"),
    ("discoveryCheckRam", "Memory"),
    ("discoveryTierValue", "Tier {tier}"),
    ("discoveryRamValue", "{gb} GB"),
    ("discoveryWindowsValue", "Windows {version}"),
    ("discoveryRow", "Needs {need} · you have {have}"),
    ("discoveryRowRecommended", "Recommended {rec}"),
    ("discoveryRowEstimated", "estimated"),
    ("discoveryHardwareLine", "{cpu} · {gpu} · {ram} GB memory"),
    ("discoveryCount", "{count} games should run on this PC"),
    ("discoveryCountOne", "1 game should run on this PC"),
    ("discoveryPosition", "{position} of {count}"),
    ("discoveryLoading", "Reading this PC's hardware…"),
    ("discoveryLoadFailed", "Couldn't read this PC's hardware."),
    (
        "discoveryUnclassifiedTitle",
        "This PC's hardware isn't classified yet",
    ),
    (
        "discoveryUnclassifiedBody",
        "G-Spot can't tell how powerful this processor or graphics card is, so it won't guess.",
    ),
    (
        "discoveryNoMatchesTitle",
        "Nothing in the catalog fits this PC yet",
    ),
    (
        "discoveryNoMatchesBody",
        "{count} games need more than this PC has.",
    ),
    (
        "discoveryUnsupportedTitle",
        "Discovery isn't available on this system",
    ),
    (
        "discoveryUnsupportedBody",
        "Hardware detection currently works on Windows only.",
    ),
    ("discoverySetupTitle", "Set up Discovery"),
    (
        "discoverySetupIntro",
        "G-Spot compares this PC with a catalog of {count} games. Nothing about your PC leaves it.",
    ),
    ("discoverySetupSpec", "{name} · Tier {tier}"),
    ("discoverySetupSpecUnknown", "{name} · not classified"),
    ("discoverySetupGenres", "Which genres do you like?"),
    ("discoverySetupGenresHint", "Pick none to see every genre."),
    ("discoverySetupNoGenres", "The catalog has no genres yet."),
    ("discoverySetupMatch", "{count} games match"),
    ("discoverySetupMatchOne", "1 game matches"),
    ("discoverySetupConfirm", "Show my games"),
    ("discoverySetupBack", "Back"),
    ("discoverySetupHint", "Genres"),
    ("discoverySetupSelect", "Select"),
    ("discoveryNoFilterTitle", "No games match your choices"),
    ("discoveryNoFilterBody", "Press {key} to change them."),
    (
        "discoverySetupControllerOnly",
        "Only games with controller support",
    ),
    (
        "discoverySetupControllerHint",
        "From the store's controller-support tag. GOG doesn't say whether support is full or partial.",
    ),
    ("discoveryGenresButton", "Genres & help"),
    ("discoveryOpenStore", "Open store page"),
    ("discoverySearchAppnetica", "Search on Appnetica"),
    ("discoverySearchFitgirl", "Search on FitGirl Repack"),
    ("discoveryOpenLinks", "Open links"),
    (
        "discoveryOpenMenuKeyboard",
        "↑ / ↓: choose · Enter: open · Esc: back",
    ),
    (
        "discoveryOpenMenuGamepad",
        "D-pad: choose · {confirm}: open · {cancel}: back",
    ),
    ("discoveryHelpTitle", "How matching works"),
    (
        "discoveryHelpBody",
        "G-Spot rates your processor and graphics card on a scale of 1 to 6 and compares them with what each game asks for. A game is listed when your PC meets its minimum, and marked Recommended when you meet the recommended specs too. The scale is a rough guide, not a benchmark, so treat results as a good hint rather than a guarantee.",
    ),
    (
        "discoveryTierLegend1",
        "1 · Entry: Intel integrated graphics, GT 1030; Core 2 era and Pentium CPUs",
    ),
    (
        "discoveryTierLegend2",
        "2 · Basic: GTX 750 Ti to GTX 950; Core i5-2500 to i5-4690",
    ),
    (
        "discoveryTierLegend3",
        "3 · Mainstream: GTX 960 to GTX 1050 Ti; Core i5-6600, Ryzen 5 1600",
    ),
    (
        "discoveryTierLegend4",
        "4 · Strong: GTX 1060 to GTX 1660, RTX 3050; Core i5-8400, Ryzen 5 3600",
    ),
    (
        "discoveryTierLegend5",
        "5 · High: GTX 1070 to RTX 2070, RTX 3060; Core i5-12400, Ryzen 5 5600",
    ),
    (
        "discoveryTierLegend6",
        "6 · Enthusiast: RTX 3070 and above; Core i7-12700 and above, Ryzen 9",
    ),
    (
        "discoveryBarLegend",
        "Filled bar: your PC. Marks: the game's minimum and recommended.",
    ),
    ("saveSyncSyncing", "Syncing saves…"),
    ("discoveryDownload", "Download"),
    ("discoveryDownloadLabel", "Download {title}"),
    ("downloads", "Downloads"),
    ("downloadsOpen", "Open downloads"),
    ("downloadsClose", "Close downloads"),
    ("downloadsControls", "Download controls"),
    (
        "downloadsDescription",
        "FitGirl repacks from Discovery download here and install themselves.",
    ),
    ("downloadsActiveCount", "{count} downloads in progress"),
    (
        "downloadsEmpty",
        "No downloads yet. Open a game in Discovery and pick Download.",
    ),
    (
        "downloadsIntro",
        "Repacks download in the background. Finished games install themselves and land on your shelf.",
    ),
    ("downloadStateQueued", "Queued"),
    ("downloadStateFetchingMetadata", "Preparing"),
    ("downloadStateDownloading", "Downloading"),
    ("downloadStatePaused", "Paused"),
    ("downloadStateStalled", "Stalled"),
    ("downloadStateInstalling", "Installing"),
    ("downloadStateInstalled", "Installed"),
    ("downloadStateError", "Failed"),
    ("downloadProgress", "Download progress"),
    ("downloadBytesOf", "{done} of {total}"),
    ("downloadSpeed", "{speed}/s"),
    ("downloadUnknownSize", "Size unknown"),
    ("downloadPause", "Pause"),
    ("downloadResume", "Resume"),
    ("downloadCancel", "Cancel"),
    ("downloadRetry", "Retry"),
    ("downloadOpenFolder", "Open folder"),
    ("downloadRemoveFiles", "Delete repack files"),
    ("downloadRepick", "Choose another game file"),
    ("downloadRepickLabel", "Game files in the install folder"),
    ("downloadRepickLoading", "Looking for game files…"),
    (
        "downloadRepickNone",
        "No game files were found in the install folder.",
    ),
    ("downloadCurrentFile", "Current file"),
    ("downloadActivate", "Activate"),
    ("downloadSearchFitgirl", "Search on FitGirl"),
    ("menuTitle", "Game menu"),
    ("menuPlay", "Play"),
    ("menuMove", "Move"),
    ("menuRemove", "Remove from G-Spot"),
];

static VI: &[(&str, &str)] = &[
    ("settingsDisplay", "Hiển thị"),
    ("settingsAudio", "Âm thanh"),
    ("settingsControlsTab", "Điều khiển"),
    ("settingsLibrary", "Thư viện"),
    ("settingsGeneral", "Chung"),
    ("switchTab", "Chuyển thẻ"),
    ("browserPreview", "Bản xem trước trên trình duyệt"),
    ("keyboardMode", "Chế độ bàn phím"),
    ("controllerMode", "Chế độ tay cầm"),
    ("openSettings", "Mở cài đặt"),
    ("closeSettings", "Đóng cài đặt"),
    ("settings", "Cài đặt"),
    ("shelf", "Thư viện"),
    ("addGame", "Thêm trò chơi"),
    ("newGame", "Trò chơi mới"),
    ("add", "Thêm"),
    (
        "addBlurb",
        "Chọn tệp .exe hoặc lối tắt để thêm trò chơi vào danh sách.",
    ),
    ("fbEyebrowFolder", "Chọn thư mục"),
    ("fbEyebrowFile", "Chọn chương trình"),
    ("fbPlacesHint", "Chọn một ổ đĩa hoặc thư mục để bắt đầu."),
    ("fbUp", "Lên một cấp"),
    ("fbEmpty", "Không có gì để hiển thị ở đây."),
    ("fbTruncated", "Đang hiển thị {count} mục đầu tiên."),
    ("fbLoading", "Đang tải…"),
    ("fbChooseHere", "Chọn thư mục này"),
    ("fbPlaces", "Vị trí"),
    ("fbSystemDialog", "Hộp thoại hệ thống"),
    ("fbCancel", "Hủy"),
    ("fbCurrent", "Vị trí hiện tại: {path}"),
    (
        "fbHintKeys",
        "↑↓ Di chuyển · Enter Mở · ← hoặc Esc Quay lại · Space Chọn thư mục · P Vị trí · , Hủy",
    ),
    (
        "fbHintKeysFile",
        "↑↓ Di chuyển · Enter Mở hoặc chọn · ← hoặc Esc Quay lại · P Vị trí · , Hủy",
    ),
    (
        "fbHintPad",
        "{open} Mở · {back} Quay lại · {choose} Chọn thư mục · {places} Vị trí · {cancel} Hủy",
    ),
    (
        "fbHintPadFile",
        "{open} Mở hoặc chọn · {back} Quay lại · {places} Vị trí · {cancel} Hủy",
    ),
    ("pickProgram", "Chọn tệp .exe hoặc lối tắt"),
    ("onThisPc", "Có trên máy này"),
    ("programMissing", "Không tìm thấy chương trình"),
    ("notLinked", "Chưa liên kết"),
    ("installedDlc", "{count} DLC đã cài"),
    ("installedDlcs", "{count} DLC đã cài"),
    ("starting", "Đang khởi chạy"),
    ("play", "Chơi"),
    ("linkProgram", "Liên kết chương trình"),
    ("link", "Liên kết"),
    ("move", "Di chuyển"),
    ("choose", "Chọn"),
    ("back", "Quay lại"),
    ("coverArt", "Ảnh bìa"),
    ("cover", "Bìa"),
    ("uninstall", "Gỡ cài đặt"),
    ("exit", "Thoát"),
    ("exitToTray", "Thu nhỏ xuống khay"),
    ("trayOpen", "Mở G-Spot"),
    ("trayQuit", "Thoát G-Spot"),
    ("homeButton", "Nút Home"),
    (
        "homeButtonGameBar",
        "Xbox Game Bar đang mở khi nhấn nút Home. Bật để G-Spot nhận nút này, giúp Home đưa G-Spot trở lại từ khay.",
    ),
    (
        "homeButtonSteam",
        "Steam dùng nút Home cho lớp phủ của Steam. G-Spot vẫn có thể đưa mình trở lại bằng Home từ khay; lớp phủ của Steam chỉ đổi trong Steam.",
    ),
    (
        "homeButtonBoth",
        "Cả Xbox Game Bar và Steam đều dùng nút Home. Bật để G-Spot nhận phím tắt của Game Bar; lớp phủ của Steam chỉ đổi trong Steam.",
    ),
    (
        "homeButtonFailed",
        "Không thể đổi cài đặt nút Home. {error}",
    ),
    ("controllerInfo", "Thông tin tay cầm"),
    ("fullScreen", "Toàn màn hình"),
    ("settingsControls", "Điều khiển cài đặt"),
    ("shelfControls", "Điều khiển thư viện"),
    ("inputDevice", "Thiết bị nhập"),
    ("controllerDetails", "Thông tin tay cầm"),
    ("controllerDiagram", "Sơ đồ tay cầm: {buttons}"),
    (
        "psDiagramFaces",
        "dấu chéo, hình tròn, hình vuông, hình tam giác",
    ),
    (
        "sticksPaired",
        "Hai cần analog nằm phía dưới cụm phím hướng và cụm nút mặt.",
    ),
    (
        "sticksOffset",
        "Cần trái nằm phía trên cụm phím hướng; cần phải nằm phía dưới cụm nút mặt.",
    ),
    ("connection", "Kết nối"),
    ("connected", "Đã kết nối"),
    ("mapping", "Sơ đồ nút"),
    ("battery", "Pin"),
    (
        "batterySystemNote",
        "Chỉ hiển thị thông tin pin khi hệ thống cung cấp.",
    ),
    ("notAvailable", "Không có thông tin"),
    ("charging", "đang sạc"),
    ("standard", "Tiêu chuẩn"),
    ("unspecified", "Chưa xác định"),
    ("unknownController", "Tay cầm không xác định"),
    ("close", "Đóng"),
    ("closeControllerHint", "{confirm} / {cancel}: đóng"),
    ("closeKeyboardHint", "Enter / Esc: đóng"),
    ("exitQuestion", "Thoát G-Spot?"),
    (
        "exitDescription",
        "Bạn có chắc muốn đóng trình khởi chạy không?",
    ),
    ("cancel", "Hủy"),
    (
        "chooseConfirmCancelGamepad",
        "D-pad: chọn · {confirm}: xác nhận · {cancel}: hủy",
    ),
    (
        "chooseConfirmCancelKeyboard",
        "← / →: chọn · Enter: xác nhận · Esc: hủy",
    ),
    ("manageGame", "Quản lý trò chơi"),
    ("manageGameTitle", "Quản lý {title}"),
    ("removeFromGSpotConfirm", "Xóa {title} khỏi G-Spot?"),
    ("removeFromGSpot", "Xóa khỏi G-Spot"),
    (
        "removeFromShelfDescription",
        "Thao tác này chỉ xóa mục khỏi G-Spot. Trò chơi sẽ không bị gỡ cài đặt và các tệp của trò chơi sẽ không bị xóa.",
    ),
    (
        "removedFromShelfToast",
        "Đã xóa {title} khỏi G-Spot. Trò chơi chưa bị gỡ cài đặt.",
    ),
    ("removingFromShelf", "Đang xóa khỏi G-Spot…"),
    (
        "waitingRemoval",
        "Chỉ xóa mục khỏi kệ và hình bìa do ứng dụng quản lý.",
    ),
    ("uninstallEyebrow", "Gỡ cài đặt"),
    ("uninstallQuestion", "Gỡ cài đặt {title}?"),
    ("uninstallGameQuestion", "Gỡ cài đặt trò chơi?"),
    (
        "uninstalledToast",
        "Đã gỡ cài đặt {title} và xóa khỏi thư viện.",
    ),
    (
        "checkingUninstaller",
        "Đang tìm trình gỡ cài đặt trên máy này.",
    ),
    (
        "gogUninstallDetail",
        "G-Spot chỉ dùng tùy chọn gỡ cài đặt yên lặng được hỗ trợ. Hộp thoại riêng của trò chơi vẫn có thể xuất hiện; G-Spot không thay đổi lựa chọn dữ liệu lưu của trình gỡ cài đặt.",
    ),
    (
        "steamUninstallDetail",
        "Steam sẽ mở hộp thoại xác nhận gỡ cài đặt.",
    ),
    (
        "epicUninstallDetail",
        "Trình gỡ cài đặt Epic sẽ mở và có thể hiển thị lời nhắc.",
    ),
    (
        "quietUninstallDetail",
        "Chạy im lặng theo cài đặt gỡ cài đặt của chương trình.",
    ),
    (
        "interactiveUninstallDetail",
        "Trình gỡ cài đặt của chương trình có thể hiện các lời nhắc.",
    ),
    ("source", "Nguồn"),
    ("sourceSteam", "Steam"),
    ("sourceEpicGames", "Epic Games"),
    ("sourceGog", "GOG"),
    ("sourceCustom", "Tệp thực thi tùy chỉnh"),
    ("bgmMutedToast", "Đã tắt nhạc nền."),
    ("bgmEnabledToast", "Đã bật nhạc nền."),
    ("muteBgm", "Tắt nhạc nền"),
    ("unmuteBgm", "Bật nhạc nền"),
    ("muteBgmHint", "Tắt BGM"),
    ("unmuteBgmHint", "Bật BGM"),
    ("muteButton", "L3"),
    ("rearrange", "Di chuyển"),
    ("drop", "Đặt"),
    ("reorderStarted", "Đang sắp xếp {title}. Hãy chọn vị trí."),
    ("reorderPosition", "Vị trí {position} trên {count}"),
    ("reorderSaving", "Đang lưu thứ tự trò chơi…"),
    ("reorderCancelled", "Đã hủy sắp xếp."),
    ("reorderUnchanged", "Trò chơi vẫn ở vị trí ban đầu."),
    ("reorderSaved", "Đã lưu thứ tự trò chơi."),
    ("reorderSaveFailed", "Không thể lưu thứ tự trò chơi mới."),
    ("uninstaller", "Trình gỡ cài đặt"),
    ("mode", "Chế độ"),
    ("silent", "Không hiện hộp thoại"),
    ("interactive", "Có tương tác"),
    ("uninstalling", "Đang gỡ cài đặt…"),
    ("uninstallSilently", "Gỡ cài đặt im lặng"),
    ("waitingUninstaller", "Đang chờ trình gỡ cài đặt hoàn tất."),
    ("searching", "Đang tìm"),
    ("noPreview", "Không có bản xem trước"),
    ("coverArtChoices", "Các ảnh bìa"),
    ("lookingForArt", "Đang tìm ảnh bìa…"),
    ("noCoverArt", "Không tìm thấy ảnh bìa cho trò chơi này."),
    ("useThisArt", "Dùng ảnh này"),
    ("removeArt", "Xóa ảnh bìa"),
    ("removeKey", "Xóa khóa"),
    (
        "addKeyForMoreArt",
        "Thêm khóa SteamGridDB trong Cài đặt để tìm thêm ảnh.",
    ),
    (
        "pickerControllerHint",
        "D-pad / cần: duyệt · {confirm}: áp dụng · {remove}: xóa · {search}: tìm · {cancel}: quay lại",
    ),
    (
        "pickerKeyboardHint",
        "Phím mũi tên: duyệt · Enter: áp dụng · S: tìm · Delete: xóa · Esc: quay lại",
    ),
    ("searchByName", "Tìm theo tên"),
    ("searchCoverArt", "Tìm ảnh bìa"),
    ("oskSpace", "Dấu cách"),
    ("oskDelete", "Xóa"),
    ("oskClear", "Xóa hết"),
    ("oskSearch", "Tìm"),
    ("oskCancel", "Hủy"),
    (
        "searchControllerHint",
        "D-pad: chọn · {confirm}: nhập · {remove}: xóa · {search}: tìm · {cancel}: đóng",
    ),
    (
        "searchKeyboardHint",
        "Gõ tên · Enter: tìm · Backspace: xóa · Esc: đóng",
    ),
    ("artBy", "Ảnh của {author} · SteamGridDB"),
    ("artSaved", "Đã lưu ảnh bìa."),
    ("artRemoved", "Đã xóa ảnh bìa."),
    (
        "exitDesktopOnly",
        "Chỉ có thể thoát trong ứng dụng máy tính.",
    ),
    (
        "previewLinkLaunch",
        "Bản xem trước. Mở ứng dụng máy tính để liên kết và chạy trò chơi.",
    ),
    (
        "previewArtwork",
        "Tìm ảnh bìa cần chạy trong ứng dụng máy tính.",
    ),
    (
        "scanDesktopOnly",
        "Quét trình khởi chạy cần chạy trong ứng dụng máy tính.",
    ),
    (
        "noNewGames",
        "Không tìm thấy trò chơi Steam, Epic hoặc GOG mới.",
    ),
    ("addedOneGame", "Đã thêm một trò chơi từ trình khởi chạy."),
    (
        "addedManyGames",
        "Đã thêm {count} trò chơi từ các trình khởi chạy.",
    ),
    ("customGamesEyebrow", "Trò chơi tùy chỉnh"),
    ("customGamesTitle", "Trò chơi tìm thấy trong thư mục Games"),
    (
        "customGamesDescription",
        "Xem lại {count} trò chơi có thể thêm. Chỉ thêm sau khi bạn xác nhận lựa chọn.",
    ),
    ("customGamesCandidates", "Trò chơi tùy chỉnh được tìm thấy"),
    ("selectAllGames", "Chọn tất cả"),
    ("notNow", "Để sau"),
    ("addSelectedGames", "Thêm mục đã chọn ({count})"),
    ("addingGames", "Đang thêm…"),
    ("ignoreSelectedGames", "Bỏ qua mục đã chọn ({count})"),
    ("ignoredPrograms", "Chương trình đã bỏ qua"),
    (
        "ignoredProgramsDescription",
        "Các chương trình bạn đã ẩn khỏi quét trò chơi tùy chỉnh. Khôi phục để được gợi ý lại.",
    ),
    ("manageIgnored", "Quản lý ({count})"),
    ("ignoredEmpty", "Chưa bỏ qua chương trình nào."),
    (
        "ignoredRestored",
        "Đã khôi phục {title}. Có thể được gợi ý lại.",
    ),
    ("restore", "Khôi phục"),
    (
        "ignoredKeyboardHint",
        "Phím mũi tên: di chuyển · Enter: khôi phục · Esc: quay lại",
    ),
    (
        "ignoredGamepadHint",
        "D-pad / cần: di chuyển · {confirm}: khôi phục · {cancel}: quay lại",
    ),
    (
        "customGamesIgnored",
        "Đã bỏ qua {count}. Sẽ không gợi ý lại.",
    ),
    (
        "customGamesNoLongerAvailable",
        "Các trò chơi này đã có trong thư viện.",
    ),
    ("customGameAddedOne", "Đã thêm một trò chơi tùy chỉnh."),
    (
        "customGamesAddedMany",
        "Đã thêm {count} trò chơi tùy chỉnh.",
    ),
    (
        "customGamesKeyboardHint",
        "Phím mũi tên: di chuyển · Space: chọn · Enter: thêm · Esc: hủy",
    ),
    (
        "customGamesGamepadHint",
        "D-pad / cần: di chuyển · {confirm}: chọn/thêm · {cancel}: hủy",
    ),
    (
        "autoArtworkFailed",
        "Một số lần tìm ảnh tự động không thành công. Bạn có thể tự chọn ảnh bìa.",
    ),
    ("keySaved", "Đã lưu khóa SteamGridDB."),
    ("keyRemoved", "Đã xóa khóa SteamGridDB."),
    ("settingsTitle", "Cài đặt"),
    ("settingsEyebrow", "Thiết bị"),
    (
        "settingsIntro",
        "Tùy chỉnh thư viện và quản lý trò chơi đã cài.",
    ),
    ("settingCount", "Mười một cài đặt"),
    ("controllerLabelScheme", "Nhãn nút tay cầm"),
    (
        "controllerLabelSchemeDescription",
        "Hiển thị tên nút và sơ đồ theo kiểu tay cầm bạn dùng.",
    ),
    ("controllerPlayStation", "PlayStation"),
    ("controllerXbox", "Xbox"),
    ("controllerNintendo", "Nintendo"),
    ("appearance", "Giao diện"),
    ("night", "Đêm"),
    ("nightDetail", "Tối dịu mắt"),
    ("physical", "Cổ điển"),
    ("physicalDetail", "Gỗ, kim loại và CRT"),
    ("famicom", "Famicom"),
    ("famicomDetail", "Nhựa ấm màu cùng nút đỏ"),
    (
        "themeNightDescription",
        "Thư viện tối, dễ nhìn khi thư giãn trên ghế.",
    ),
    (
        "themePhysicalDescription",
        "Phong cách gỗ và kim loại với màn hình CRT phát sáng.",
    ),
    (
        "themeFamicomDescription",
        "Nhựa đúc ấm màu, nút đỏ và phong cách máy chơi game cổ điển.",
    ),
    ("selected", "Đã chọn"),
    ("language", "Ngôn ngữ"),
    (
        "languageDescription",
        "Chọn ngôn ngữ hiển thị trong G-Spot.",
    ),
    ("english", "English"),
    ("vietnamese", "Tiếng Việt"),
    ("steamGridDb", "SteamGridDB"),
    (
        "keySavedReady",
        "Khóa đã được lưu trên thiết bị. Có thể tìm ảnh bìa.",
    ),
    (
        "keyOptional",
        "Không bắt buộc: thêm khóa API cá nhân để tìm ảnh bìa trò chơi.",
    ),
    ("apiKey", "Khóa API SteamGridDB"),
    ("replaceSavedKey", "Dán khóa mới để thay khóa đã lưu"),
    ("pasteKey", "Dán khóa của bạn"),
    ("saving", "Đang lưu…"),
    ("replaceKey", "Thay khóa"),
    ("saveKey", "Lưu khóa"),
    (
        "storedLocallyKeyHelp",
        "Khóa được lưu cục bộ và không gửi lại giao diện. Lấy khóa tại steamgriddb.com/profile/preferences; sử dụng là tùy chọn và dành cho mục đích cá nhân, phi thương mại.",
    ),
    ("coverLabels", "Nhãn ảnh bìa"),
    (
        "coverLabelsDescription",
        "Ẩn tên và nhà phát triển trên thẻ có ảnh bìa.",
    ),
    ("labelsHidden", "Đã ẩn nhãn"),
    ("labelsVisible", "Đang hiện nhãn"),
    ("alwaysAnimate", "Luôn chạy hoạt ảnh"),
    (
        "alwaysAnimateDescription",
        "Luôn hiển thị chuyển thẻ và sắp xếp lại kệ, kể cả khi bật chế độ giảm chuyển động.",
    ),
    ("padMouse", "Con trỏ tay cầm khi thu nhỏ"),
    (
        "padMouseDescription",
        "Khi G-Spot đang thu nhỏ và không có trò chơi được theo dõi đang chạy: cần phải di chuyển con trỏ, A nhấp chuột, B nhấp chuột phải, cần trái cuộn, giữ Select để mở bộ chuyển cửa sổ Alt+Tab.",
    ),
    ("displayAwake", "Giữ màn hình luôn bật"),
    (
        "displayAwakeDescription",
        "Giữ màn hình bật khi G-Spot đang hiển thị. Máy tính vẫn có thể chuyển sang chế độ ngủ.",
    ),
    ("backgroundMusic", "Nhạc nền"),
    (
        "backgroundMusicDescription",
        "Phát các bản nhạc đã chọn theo giao diện hiện tại.",
    ),
    ("navigationSound", "Âm thanh chuyển trò chơi"),
    (
        "navigationSoundDescription",
        "Phát âm thanh theo giao diện khi chuyển giữa các trò chơi.",
    ),
    ("musicTracks", "Bản nhạc"),
    (
        "musicTracksDescription",
        "Chọn một hoặc nhiều bản nhạc cho giao diện hiện tại.",
    ),
    ("audioOn", "Bật"),
    ("audioOff", "Tắt"),
    ("installedLaunchers", "Trình khởi chạy đã cài"),
    (
        "launchersDescription",
        "Kiểm tra trò chơi mới trong Steam, Epic Games và GOG.",
    ),
    ("scanning", "Đang quét…"),
    ("scanNow", "Quét ngay"),
    ("scanningLaunchers", "Đang quét các trình khởi chạy…"),
    ("scanCompleteAddedOne", "Quét xong. Đã thêm một trò chơi."),
    (
        "scanCompleteAddedMany",
        "Quét xong. Đã thêm {count} trò chơi.",
    ),
    (
        "scanCompleteNone",
        "Quét xong. Không tìm thấy trò chơi mới.",
    ),
    (
        "scanFinishedNotification",
        "Đã quét xong. Xem thông báo để biết chi tiết.",
    ),
    ("changesSaved", "Các thay đổi được lưu trên thiết bị này."),
    ("done", "Xong"),
    ("languageSaveFailed", "Không thể lưu tùy chọn ngôn ngữ."),
    (
        "labelPreferenceSaveFailed",
        "Không thể lưu tùy chọn nhãn ảnh bìa.",
    ),
    ("themeSaveFailed", "Không thể lưu giao diện."),
    ("genericError", "Đã xảy ra lỗi."),
    ("settingsSaveSync", "Đồng bộ save"),
    ("saveSyncSettingsTitle", "Đồng bộ save"),
    (
        "saveSyncDescription",
        "Giữ save game của trò GOG và trò tùy chỉnh đồng bộ giữa các máy qua một thư mục chung. Tắt cho đến khi bạn bật.",
    ),
    (
        "saveSyncOnlyDesktop",
        "Đồng bộ save chỉ có trong ứng dụng máy tính.",
    ),
    (
        "saveSyncWindowsOnly",
        "Hiện đồng bộ save chỉ hỗ trợ Windows.",
    ),
    ("saveSyncOn", "Bật"),
    ("saveSyncOff", "Tắt"),
    ("saveSyncFolderTitle", "Thư mục đồng bộ"),
    (
        "saveSyncFolderDescription",
        "Thư mục cả hai máy đều truy cập được, như thư mục NAS hoặc thư mục ổ đĩa đám mây. G-Spot chỉ đọc và ghi tệp ở đó.",
    ),
    ("saveSyncChooseFolder", "Chọn thư mục"),
    ("saveSyncFolderNone", "Chưa chọn thư mục"),
    ("saveSyncDeviceTitle", "Tên máy này"),
    (
        "saveSyncDeviceDescription",
        "Hiện trên máy kia khi nó tìm thấy save từ máy này.",
    ),
    ("saveSyncDeviceLabel", "Tên máy này"),
    ("saveSyncCapTitle", "Giới hạn dung lượng mỗi trò"),
    (
        "saveSyncCapDescription",
        "Trò có dữ liệu save lớn hơn mức này sẽ bị bỏ qua và có cảnh báo. Nhấn để đổi.",
    ),
    ("saveSyncCapValue", "{count} MB"),
    ("saveSyncManifestTitle", "Vị trí save"),
    (
        "saveSyncManifestDescription",
        "G-Spot dùng danh sách Ludusavi của cộng đồng để biết trò lưu save ở đâu. Danh sách được tải sau khi bạn bật đồng bộ save, rồi lưu đệm.",
    ),
    ("saveSyncManifestStatus", "Biết {count} trò"),
    ("saveSyncManifestNever", "Chưa tải"),
    ("saveSyncManifestUpdate", "Cập nhật danh sách"),
    ("saveSyncManifestUpdating", "Đang cập nhật…"),
    ("saveSyncManifestUpdated", "Đã cập nhật vị trí save."),
    ("saveSyncEnableAllTitle", "Bật cho các trò đã nhận diện"),
    (
        "saveSyncEnableAllDescription",
        "Bật đồng bộ cho mọi trò GOG hoặc tùy chỉnh đã biết vị trí save.",
    ),
    ("saveSyncEnableAll", "Bật tất cả"),
    (
        "saveSyncEnabledAllToast",
        "Đã bật đồng bộ save cho các trò được nhận diện.",
    ),
    ("gitSyncTitle", "Đồng bộ qua Git"),
    (
        "gitSyncDescription",
        "Nếu thư mục đồng bộ là bản sao của một kho Git riêng tư, hãy kéo và đẩy bằng Git đã cài sẵn và đã đăng nhập trên máy này.",
    ),
    ("gitPull", "Kéo"),
    ("gitPush", "Đẩy"),
    ("gitAbort", "Hủy rebase"),
    ("gitRunning", "Đang chạy Git…"),
    (
        "gitGameRunning",
        "Hãy đóng trò đang chạy trước khi dùng Git.",
    ),
    ("gitStatusNoFolder", "Hãy chọn thư mục đồng bộ trước."),
    ("gitStatusChecking", "Đang kiểm tra Git…"),
    (
        "gitStatusUnavailable",
        "Không dùng được Git ở đây: {reason}",
    ),
    ("gitStatusReady", "Sẵn sàng trên nhánh {branch}."),
    (
        "gitStatusCounts",
        "Nhánh {branch}: {ahead} cần đẩy, {behind} cần kéo.",
    ),
    ("gitStatusSyncOff", "Hãy bật đồng bộ save trước."),
    (
        "saveSyncTurnOnFirst",
        "Bật đồng bộ save để dùng các tùy chọn bị mờ.",
    ),
    ("saveSyncSavedToast", "Đã lưu cài đặt đồng bộ save."),
    ("saveSyncDialogTitle", "Đồng bộ save"),
    (
        "saveSyncNotEligible",
        "{title} dùng save đám mây của cửa hàng, nên G-Spot không can thiệp.",
    ),
    (
        "saveSyncNeedsSetup",
        "Đồng bộ save đang tắt. Hãy bật trong Cài đặt và chọn thư mục đồng bộ trước.",
    ),
    ("saveSyncGameOff", "Đồng bộ save đang tắt cho trò này."),
    ("saveSyncTurnOn", "Bật cho trò này"),
    ("saveSyncTurnOff", "Tắt cho trò này"),
    (
        "saveSyncLinkExisting",
        "Liên kết với trò trong thư mục đồng bộ",
    ),
    (
        "saveSyncLinkNone",
        "Chưa có trò nào được đồng bộ trong thư mục.",
    ),
    ("saveSyncLinkHeading", "Chọn trò để liên kết"),
    ("saveSyncSyncNow", "Đồng bộ ngay"),
    ("saveSyncPush", "Gửi save của máy này"),
    ("saveSyncPull", "Lấy save của máy kia"),
    ("saveSyncRestoreBackup", "Khôi phục bản sao lưu"),
    ("saveSyncLocate", "Chọn thư mục save thủ công"),
    ("saveSyncBack", "Quay lại"),
    ("saveSyncClose", "Đóng"),
    ("saveSyncBusy", "Đang xử lý…"),
    ("saveSyncKeyLabel", "Đồng bộ với tên {key}"),
    ("saveSyncNoBackups", "Chưa có bản sao lưu."),
    ("saveSyncBackupHeading", "Chọn bản sao lưu để khôi phục"),
    ("saveSyncPickSaveFolder", "Chọn thư mục {title} lưu save"),
    ("saveSyncChoiceFirstTitle", "Giữ save nào?"),
    ("saveSyncChoiceConflictTitle", "Cả hai máy đều đã đổi save"),
    (
        "saveSyncChoiceBody",
        "Máy này: {localFiles} tệp, {localSize}, đổi lúc {localTime}. {device}: {remoteFiles} tệp, {remoteSize}, lưu lúc {remoteTime}. Save không được giữ sẽ được sao lưu trước.",
    ),
    ("saveSyncKeepLocal", "Giữ save của máy này"),
    ("saveSyncUseRemote", "Dùng save của {device}"),
    ("saveSyncCancel", "Hủy"),
    ("saveSyncUpToDate", "Save đã đồng bộ."),
    ("saveSyncPushed", "Đã gửi save lên thư mục đồng bộ."),
    (
        "saveSyncPushedConflict",
        "Cả hai máy đều đổi save. Save của máy này mới hơn nên được giữ lại.",
    ),
    ("saveSyncPulled", "Đã cập nhật save từ thư mục đồng bộ."),
    (
        "saveSyncPulledConflict",
        "Cả hai máy đều đổi save. Save của máy kia mới hơn. Save của bạn đã được sao lưu.",
    ),
    ("saveSyncRestored", "Đã khôi phục bản sao lưu."),
    (
        "saveSyncManualOnly",
        "Trò này được mở qua chương trình khác nên G-Spot không biết khi nào bạn chơi xong. Hãy dùng Đồng bộ save sau khi chơi.",
    ),
    ("saveSyncSkipped", "Chưa đồng bộ. {reason}"),
    (
        "saveSyncTooLarge",
        "Save nặng {size}, vượt giới hạn {cap} nên không được đồng bộ.",
    ),
    (
        "saveSyncNeedsLocation",
        "G-Spot chưa biết trò này lưu save ở đâu. Hãy chọn thư mục.",
    ),
    (
        "saveSyncUnsupported",
        "Trò này lưu save trong registry, Đồng bộ save chưa hỗ trợ.",
    ),
    (
        "saveSyncUnreachable",
        "Không truy cập được thư mục đồng bộ. Sẽ thử lại sau. {message}",
    ),
    ("saveSyncToast", "{title}: {message}"),
    ("saveSyncBadgeSynced", "Đã đồng bộ"),
    ("saveSyncBadgeConflict", "Xung đột"),
    ("saveSyncBadgeChoose", "Cần chọn"),
    ("saveSyncBadgeOffline", "Ngoại tuyến"),
    ("saveSyncBadgeTooLarge", "Quá lớn"),
    ("saveSyncBadgeLocation", "Chọn thư mục"),
    ("saveSyncBadgeUnsupported", "Không hỗ trợ"),
    ("saveSyncHint", "Đồng bộ save"),
    ("modeLocal", "Trên máy"),
    ("modeDiscovery", "Khám phá"),
    ("browse", "Duyệt"),
    ("discoveryEyebrow", "Có thể chạy trên máy này"),
    ("discoveryMeetsRecommended", "Đáp ứng cấu hình đề nghị"),
    ("discoveryMeetsMinimum", "Đáp ứng cấu hình tối thiểu"),
    ("discoveryPillRecommended", "Đề nghị"),
    ("discoveryPillMinimum", "Tối thiểu"),
    (
        "discoveryEstimate",
        "Ước tính dựa trên phần cứng đã phát hiện, không phải đảm bảo.",
    ),
    ("discoveryCheckOs", "Windows"),
    ("discoveryCheckCpu", "Bộ xử lý"),
    ("discoveryCheckGpu", "Đồ họa"),
    ("discoveryCheckRam", "Bộ nhớ"),
    ("discoveryTierValue", "Bậc {tier}"),
    ("discoveryRamValue", "{gb} GB"),
    ("discoveryWindowsValue", "Windows {version}"),
    ("discoveryRow", "Cần {need} · bạn có {have}"),
    ("discoveryRowRecommended", "Đề nghị {rec}"),
    ("discoveryRowEstimated", "ước tính"),
    ("discoveryHardwareLine", "{cpu} · {gpu} · bộ nhớ {ram} GB"),
    (
        "discoveryCount",
        "{count} trò chơi có thể chạy trên máy này",
    ),
    ("discoveryCountOne", "1 trò chơi có thể chạy trên máy này"),
    ("discoveryPosition", "{position} trên {count}"),
    ("discoveryLoading", "Đang đọc phần cứng của máy…"),
    ("discoveryLoadFailed", "Không thể đọc phần cứng của máy."),
    (
        "discoveryUnclassifiedTitle",
        "Phần cứng của máy chưa được phân loại",
    ),
    (
        "discoveryUnclassifiedBody",
        "G-Spot không thể đánh giá sức mạnh của bộ xử lý hoặc card đồ họa này nên sẽ không đoán.",
    ),
    (
        "discoveryNoMatchesTitle",
        "Chưa có trò chơi nào trong danh mục phù hợp với máy này",
    ),
    (
        "discoveryNoMatchesBody",
        "{count} trò chơi cần cấu hình cao hơn máy này.",
    ),
    (
        "discoveryUnsupportedTitle",
        "Chế độ Khám phá chưa khả dụng trên hệ thống này",
    ),
    (
        "discoveryUnsupportedBody",
        "Việc phát hiện phần cứng hiện chỉ hoạt động trên Windows.",
    ),
    ("discoverySetupTitle", "Thiết lập Khám phá"),
    (
        "discoverySetupIntro",
        "G-Spot so sánh máy này với danh mục {count} trò chơi. Không có thông tin nào về máy của bạn rời khỏi máy.",
    ),
    ("discoverySetupSpec", "{name} · Bậc {tier}"),
    ("discoverySetupSpecUnknown", "{name} · chưa phân loại"),
    ("discoverySetupGenres", "Bạn thích thể loại nào?"),
    (
        "discoverySetupGenresHint",
        "Không chọn thể loại nào để xem tất cả.",
    ),
    ("discoverySetupNoGenres", "Danh mục chưa có thể loại nào."),
    ("discoverySetupMatch", "{count} trò chơi phù hợp"),
    ("discoverySetupMatchOne", "1 trò chơi phù hợp"),
    ("discoverySetupConfirm", "Xem trò chơi của tôi"),
    ("discoverySetupBack", "Quay lại"),
    ("discoverySetupHint", "Thể loại"),
    ("discoverySetupSelect", "Chọn"),
    (
        "discoveryNoFilterTitle",
        "Không có trò chơi nào phù hợp lựa chọn của bạn",
    ),
    ("discoveryNoFilterBody", "Nhấn {key} để thay đổi."),
    (
        "discoverySetupControllerOnly",
        "Chỉ trò chơi có hỗ trợ tay cầm",
    ),
    (
        "discoverySetupControllerHint",
        "Theo thẻ hỗ trợ tay cầm của cửa hàng. GOG không nói rõ hỗ trợ đầy đủ hay một phần.",
    ),
    ("discoveryGenresButton", "Thể loại & trợ giúp"),
    ("discoveryOpenStore", "Mở trang cửa hàng"),
    ("discoverySearchAppnetica", "Tìm trên Appnetica"),
    ("discoverySearchFitgirl", "Tìm trên FitGirl Repack"),
    ("discoveryOpenLinks", "Mở liên kết"),
    (
        "discoveryOpenMenuKeyboard",
        "↑ / ↓: chọn · Enter: mở · Esc: quay lại",
    ),
    (
        "discoveryOpenMenuGamepad",
        "D-pad: chọn · {confirm}: mở · {cancel}: quay lại",
    ),
    ("discoveryHelpTitle", "Cách so khớp hoạt động"),
    (
        "discoveryHelpBody",
        "G-Spot đánh giá bộ xử lý và card đồ họa của bạn theo thang từ 1 đến 6 rồi so với yêu cầu của từng trò chơi. Một trò chơi được liệt kê khi máy đáp ứng cấu hình tối thiểu, và được đánh dấu Đề nghị khi bạn cũng đáp ứng cấu hình đề nghị. Thang này chỉ mang tính tham khảo, không phải bài đo hiệu năng, nên hãy xem kết quả là gợi ý chứ không phải đảm bảo.",
    ),
    (
        "discoveryTierLegend1",
        "1 · Nhập môn: đồ họa tích hợp Intel, GT 1030; CPU đời Core 2 và Pentium",
    ),
    (
        "discoveryTierLegend2",
        "2 · Cơ bản: GTX 750 Ti đến GTX 950; Core i5-2500 đến i5-4690",
    ),
    (
        "discoveryTierLegend3",
        "3 · Phổ thông: GTX 960 đến GTX 1050 Ti; Core i5-6600, Ryzen 5 1600",
    ),
    (
        "discoveryTierLegend4",
        "4 · Khá: GTX 1060 đến GTX 1660, RTX 3050; Core i5-8400, Ryzen 5 3600",
    ),
    (
        "discoveryTierLegend5",
        "5 · Cao: GTX 1070 đến RTX 2070, RTX 3060; Core i5-12400, Ryzen 5 5600",
    ),
    (
        "discoveryTierLegend6",
        "6 · Cao cấp: RTX 3070 trở lên; Core i7-12700 trở lên, Ryzen 9",
    ),
    (
        "discoveryBarLegend",
        "Thanh đầy: máy của bạn. Vạch đánh dấu: mức tối thiểu và đề nghị của trò chơi.",
    ),
    ("saveSyncSyncing", "Đang đồng bộ save…"),
    ("discoveryDownload", "Tải xuống"),
    ("discoveryDownloadLabel", "Tải {title} về"),
    ("downloads", "Tải xuống"),
    ("downloadsOpen", "Mở danh sách tải xuống"),
    ("downloadsClose", "Đóng danh sách tải xuống"),
    ("downloadsControls", "Điều khiển tải xuống"),
    (
        "downloadsDescription",
        "Bản repack FitGirl từ Discovery tải về đây và tự cài đặt.",
    ),
    ("downloadsActiveCount", "{count} lượt tải đang tiến hành"),
    (
        "downloadsEmpty",
        "Chưa có lượt tải nào. Hãy mở trò chơi trong Discovery và chọn Tải xuống.",
    ),
    (
        "downloadsIntro",
        "Bản repack tải nền phía sau. Trò chơi cài xong sẽ tự lên kệ của bạn.",
    ),
    ("downloadStateQueued", "Trong hàng đợi"),
    ("downloadStateFetchingMetadata", "Đang chuẩn bị"),
    ("downloadStateDownloading", "Đang tải"),
    ("downloadStatePaused", "Tạm dừng"),
    ("downloadStateStalled", "Bị nghẽn"),
    ("downloadStateInstalling", "Đang cài đặt"),
    ("downloadStateInstalled", "Đã cài đặt"),
    ("downloadStateError", "Thất bại"),
    ("downloadProgress", "Tiến trình tải xuống"),
    ("downloadBytesOf", "{done} / {total}"),
    ("downloadSpeed", "{speed}/s"),
    ("downloadUnknownSize", "Chưa rõ dung lượng"),
    ("downloadPause", "Tạm dừng"),
    ("downloadResume", "Tiếp tục"),
    ("downloadCancel", "Hủy"),
    ("downloadRetry", "Thử lại"),
    ("downloadOpenFolder", "Mở thư mục"),
    ("downloadRemoveFiles", "Xóa tệp repack"),
    ("downloadRepick", "Chọn tệp trò chơi khác"),
    ("downloadRepickLabel", "Tệp trò chơi trong thư mục cài đặt"),
    ("downloadRepickLoading", "Đang tìm tệp trò chơi…"),
    (
        "downloadRepickNone",
        "Không tìm thấy tệp trò chơi nào trong thư mục cài đặt.",
    ),
    ("downloadCurrentFile", "Tệp hiện tại"),
    ("downloadActivate", "Kích hoạt"),
    ("downloadSearchFitgirl", "Tìm trên FitGirl"),
    ("menuTitle", "Menu trò chơi"),
    ("menuPlay", "Chơi"),
    ("menuMove", "Di chuyển"),
    ("menuRemove", "Gỡ khỏi G-Spot"),
];

static ERRORS_VI: &[(&str, &str)] = &[
    (
        "That language is not supported.",
        "Ngôn ngữ này không được hỗ trợ.",
    ),
    (
        "This shelf was made by a newer G-Spot.",
        "Thư viện này được tạo bởi phiên bản G-Spot mới hơn.",
    ),
    (
        "The launcher scan could not complete.",
        "Không thể hoàn tất quá trình quét trình khởi chạy.",
    ),
    (
        "SteamGridDB sent an answer G-Spot couldn't read.",
        "SteamGridDB gửi dữ liệu mà G-Spot không thể đọc.",
    ),
    (
        "No portrait cover art found yet. Try adding a SteamGridDB key or another title.",
        "Chưa tìm thấy ảnh bìa dọc. Hãy thêm khóa SteamGridDB hoặc thử tên trò chơi khác.",
    ),
    (
        "No SteamGridDB match for that title. Check the game's name and try again.",
        "Không tìm thấy kết quả SteamGridDB cho tên này. Hãy kiểm tra tên trò chơi và thử lại.",
    ),
    (
        "Add a SteamGridDB API key in Settings to search for cover art.",
        "Thêm khóa API SteamGridDB trong Cài đặt để tìm ảnh bìa.",
    ),
    (
        "That link did not return a readable image.",
        "Liên kết không trả về ảnh có thể đọc được.",
    ),
    (
        "That image is invalid or exceeds G-Spot's image limits.",
        "Ảnh không hợp lệ hoặc vượt quá giới hạn của G-Spot.",
    ),
    (
        "That image could not be prepared.",
        "Không thể xử lý ảnh này.",
    ),
    (
        "That artwork link is not valid.",
        "Liên kết ảnh bìa không hợp lệ.",
    ),
    (
        "No uninstaller was found for this game. Manually linked shortcuts cannot be uninstalled here.",
        "Không tìm thấy trình gỡ cài đặt cho trò chơi này. Không thể gỡ các lối tắt được liên kết thủ công tại đây.",
    ),
    (
        "The uninstaller could not be monitored.",
        "Không thể theo dõi trình gỡ cài đặt.",
    ),
    ("The shelf is busy.", "Thư viện đang bận."),
    (
        "That game is not on the shelf.",
        "Trò chơi này không có trong thư viện.",
    ),
    (
        "That game is no longer on the shelf.",
        "Trò chơi này không còn trong thư viện.",
    ),
    ("A game id is not valid.", "Mã trò chơi không hợp lệ."),
    (
        "Give the game a title, up to 80 characters.",
        "Hãy đặt tên trò chơi, tối đa 80 ký tự.",
    ),
    (
        "The studio name is too long.",
        "Tên nhà phát triển quá dài.",
    ),
    ("The description is too long.", "Mô tả quá dài."),
    (
        "A shelf color needs to be a hex color like #E25B45.",
        "Màu giao diện phải có định dạng mã hex, ví dụ #E25B45.",
    ),
    (
        "That artwork does not belong to this game.",
        "Ảnh bìa này không thuộc trò chơi đó.",
    ),
    (
        "Link an .exe or a shortcut.",
        "Hãy liên kết tệp .exe hoặc lối tắt.",
    ),
    (
        "Two games share the same id.",
        "Hai trò chơi đang dùng cùng một mã.",
    ),
    (
        "That theme is not on this device.",
        "Giao diện này không có trên thiết bị.",
    ),
    (
        "That API key doesn't look right. Copy it from SteamGridDB preferences.",
        "Khóa API có vẻ không đúng. Hãy sao chép khóa từ phần tùy chọn SteamGridDB.",
    ),
    (
        "SteamGridDB rejected that API key. Check it in Settings.",
        "SteamGridDB từ chối khóa API này. Hãy kiểm tra trong Cài đặt.",
    ),
    (
        "SteamGridDB is rate limiting. Try again in a minute.",
        "SteamGridDB đang giới hạn yêu cầu. Hãy thử lại sau một phút.",
    ),
    (
        "That artwork link is not from a supported source.",
        "Liên kết ảnh bìa này không đến từ nguồn được hỗ trợ.",
    ),
    (
        "That artwork link redirected to an unsupported source.",
        "Liên kết ảnh bìa đã chuyển hướng đến nguồn không được hỗ trợ.",
    ),
    ("That artwork file is too large.", "Tệp ảnh bìa quá lớn."),
    (
        "That game's id is not valid for artwork storage.",
        "Mã trò chơi không hợp lệ để lưu ảnh bìa.",
    ),
    (
        "Link a program first.",
        "Trước tiên hãy liên kết một chương trình.",
    ),
    (
        "That program is not on this PC.",
        "Chương trình này không có trên máy tính.",
    ),
    (
        "Uninstalling games runs in the desktop app.",
        "Chỉ có thể gỡ trò chơi trong ứng dụng máy tính.",
    ),
    (
        "The artwork search needs a SteamGridDB key. Add one in Settings.",
        "Cần có khóa SteamGridDB để tìm ảnh. Hãy thêm khóa trong Cài đặt.",
    ),
    ("No artwork was selected.", "Chưa chọn ảnh bìa."),
    (
        "That game is still installed, so it was kept on your shelf. Confirm the uninstaller if it is still open.",
        "Trò chơi vẫn còn được cài đặt nên được giữ lại trong thư viện. Hãy xác nhận trình gỡ cài đặt nếu nó vẫn đang mở.",
    ),
    (
        "The game still appears installed, so it was kept on your shelf. The silent uninstall did not finish.",
        "Trò chơi có vẻ vẫn được cài đặt nên được giữ lại trong thư viện. Quá trình gỡ im lặng chưa hoàn tất.",
    ),
    (
        "The program's own uninstaller will open. Follow its prompts.",
        "Trình gỡ cài đặt của chương trình sẽ mở. Hãy làm theo hướng dẫn.",
    ),
    (
        "Runs without prompts using the program's quiet uninstall settings.",
        "Chạy im lặng theo cài đặt gỡ cài đặt của chương trình.",
    ),
    (
        "GOG's uninstaller will open and may show prompts.",
        "Trình gỡ cài đặt GOG sẽ mở và có thể hiển thị lời nhắc.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn no_dupes(t: &[(&str, &str)]) {
        let mut seen = HashSet::new();
        for (k, _) in t {
            assert!(seen.insert(*k), "duplicate key {k}");
        }
    }

    #[test]
    fn tables_have_matching_keys() {
        let en: HashSet<_> = EN.iter().map(|(k, _)| *k).collect();
        let vi: HashSet<_> = VI.iter().map(|(k, _)| *k).collect();
        assert_eq!(en.len(), 348 + 39 + 31 + 15 + 10 + 2 + 2 + 3);
        assert!(
            en.difference(&vi).next().is_none(),
            "missing in vi: {:?}",
            en.difference(&vi).collect::<Vec<_>>()
        );
        assert!(
            vi.difference(&en).next().is_none(),
            "missing in en: {:?}",
            vi.difference(&en).collect::<Vec<_>>()
        );
    }

    #[test]
    fn no_duplicate_keys() {
        no_dupes(EN);
        no_dupes(VI);
        no_dupes(ERRORS_VI);
    }

    #[test]
    fn interpolation_works() {
        let s = tf(Lang::En, "installedDlc", &[("count", "3".to_string())]);
        assert_eq!(s, "3 installed DLC");
        let s = tf(
            Lang::Vi,
            "manageGameTitle",
            &[("title", "Doom".to_string())],
        );
        assert_eq!(s, "Quản lý Doom");
        assert_eq!(t(Lang::En, "installedDlc"), " installed DLC");
    }

    #[test]
    fn fallback_works() {
        assert_eq!(t(Lang::Vi, "no.such.key"), "no.such.key");
        assert_eq!(t(Lang::En, "play"), "Play");
        assert_eq!(t(Lang::Vi, "play"), "Chơi");
    }

    #[test]
    fn lang_helpers() {
        assert_eq!(Lang::from_key("vi"), Lang::Vi);
        assert_eq!(Lang::from_key("xx"), Lang::En);
        assert_eq!(Lang::Vi.key(), "vi");
        assert_eq!(Lang::En.other(), Lang::Vi);
    }

    #[test]
    fn gog_copy_matches_old_tests() {
        let en = t(Lang::En, "gogUninstallDetail");
        assert!(en.contains("prompts may still appear"));
        assert!(en.contains("saved-games choice unchanged"));
        let vi = t(Lang::Vi, "gogUninstallDetail");
        assert!(vi.contains("vẫn có thể xuất hiện"));
        assert!(vi.contains("không thay đổi"));
    }

    #[test]
    fn error_localisation() {
        assert_eq!(
            localized_error(Lang::Vi, "The shelf is busy."),
            "Thư viện đang bận."
        );
        assert_eq!(
            localized_error(Lang::En, "The shelf is busy."),
            "The shelf is busy."
        );
        assert_eq!(localized_error(Lang::Vi, "unknown"), "unknown");
    }
}
