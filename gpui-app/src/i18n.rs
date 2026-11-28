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
    ("holdLbForMute", "Hold LB · 1s"),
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
    ("ignoredRestored", "Restored {title}. It can be suggested again."),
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
    ("holdLbForMute", "Giữ LB · 1 giây"),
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
    ("ignoredRestored", "Đã khôi phục {title}. Có thể được gợi ý lại."),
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
        assert_eq!(en.len(), 229);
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
