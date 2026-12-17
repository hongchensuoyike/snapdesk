//! 界面多语言：20 种主流语言的文案表与切换辅助。
//! 文案表按语言拆文件（每个文件一份 Key → 文案），无窗口快照默认简体中文，保证可复现。

use std::sync::OnceLock;

use crate::native;

mod ar;
mod de;
mod en;
mod es;
mod fr;
mod hi;
mod id;
mod it;
mod ja;
mod ko;
mod nl;
mod pl;
mod pt_br;
mod ru;
mod th;
mod tr;
mod uk;
mod vi;
mod zh_hans;
mod zh_hant;

/// 支持的界面语言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    ZhHans,
    ZhHant,
    Ja,
    Ko,
    Es,
    Fr,
    De,
    PtBr,
    Ru,
    It,
    Ar,
    Hi,
    Id,
    Tr,
    Vi,
    Th,
    Nl,
    Pl,
    Uk,
}

impl Default for Lang {
    fn default() -> Self { Self::ZhHans }
}

/// 语言选择器的顺序（也是「主流且使用人数多」的 20 种语言）。
pub const ALL_LANGS: &[Lang] = &[
    Lang::En, Lang::ZhHans, Lang::ZhHant, Lang::Ja, Lang::Ko,
    Lang::Es, Lang::Fr, Lang::De, Lang::PtBr, Lang::It,
    Lang::Ru, Lang::Ar, Lang::Hi, Lang::Id, Lang::Tr,
    Lang::Vi, Lang::Th, Lang::Nl, Lang::Pl, Lang::Uk,
];

impl Lang {
    /// 配置文件里保存的稳定语言 id。
    pub fn id(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::ZhHans => "zh-Hans",
            Self::ZhHant => "zh-Hant",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::De => "de",
            Self::PtBr => "pt-BR",
            Self::Ru => "ru",
            Self::It => "it",
            Self::Ar => "ar",
            Self::Hi => "hi",
            Self::Id => "id",
            Self::Tr => "tr",
            Self::Vi => "vi",
            Self::Th => "th",
            Self::Nl => "nl",
            Self::Pl => "pl",
            Self::Uk => "uk",
        }
    }

    /// 语言自己的名字（选择器里始终用母语展示，不随界面语言翻译）。
    pub fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Es => "Español",
            Self::Fr => "Français",
            Self::De => "Deutsch",
            Self::PtBr => "Português (Brasil)",
            Self::Ru => "Русский",
            Self::It => "Italiano",
            Self::Ar => "العربية",
            Self::Hi => "हिन्दी",
            Self::Id => "Bahasa Indonesia",
            Self::Tr => "Türkçe",
            Self::Vi => "Tiếng Việt",
            Self::Th => "ไทย",
            Self::Nl => "Nederlands",
            Self::Pl => "Polski",
            Self::Uk => "Українська",
        }
    }

    /// 解析系统或配置里的语言标签（支持 en-US、zh-Hans-CN、zh-TW、pt-BR 等）。
    pub fn from_tag(tag: &str) -> Option<Self> {
        let tag = tag.trim().replace('_', "-").to_ascii_lowercase();
        if tag.is_empty() { return None; }
        if tag == "zh" { return Some(Self::ZhHans); }
        if let Some(rest) = tag.strip_prefix("zh-") {
            let hant = ["hant", "tw", "hk", "mo"].iter().any(|part| {
                rest.split('-').any(|p| p == *part)
            });
            return Some(if hant { Self::ZhHant } else { Self::ZhHans });
        }
        let base = tag.split('-').next().unwrap_or("");
        Some(match base {
            "en" => Self::En,
            "zh" => Self::ZhHans,
            "ja" => Self::Ja,
            "ko" => Self::Ko,
            "es" => Self::Es,
            "fr" => Self::Fr,
            "de" => Self::De,
            "pt" => Self::PtBr,
            "ru" => Self::Ru,
            "it" => Self::It,
            "ar" => Self::Ar,
            "hi" => Self::Hi,
            "id" | "in" => Self::Id,
            "tr" => Self::Tr,
            "vi" => Self::Vi,
            "th" => Self::Th,
            "nl" => Self::Nl,
            "pl" => Self::Pl,
            "uk" => Self::Uk,
            _ => return None,
        })
    }

    /// 配置里的语言：空或 auto 时跟随 macOS 首选语言，未知标签退回系统语言。
    pub fn from_config(value: &str) -> Self {
        let value = value.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("auto") { return system_language(); }
        Self::from_tag(value).unwrap_or_else(system_language)
    }

    fn table(self) -> &'static [(Key, &'static str)] {
        match self {
            Self::En => en::TABLE,
            Self::ZhHans => zh_hans::TABLE,
            Self::ZhHant => zh_hant::TABLE,
            Self::Ja => ja::TABLE,
            Self::Ko => ko::TABLE,
            Self::Es => es::TABLE,
            Self::Fr => fr::TABLE,
            Self::De => de::TABLE,
            Self::PtBr => pt_br::TABLE,
            Self::Ru => ru::TABLE,
            Self::It => it::TABLE,
            Self::Ar => ar::TABLE,
            Self::Hi => hi::TABLE,
            Self::Id => id::TABLE,
            Self::Tr => tr::TABLE,
            Self::Vi => vi::TABLE,
            Self::Th => th::TABLE,
            Self::Nl => nl::TABLE,
            Self::Pl => pl::TABLE,
            Self::Uk => uk::TABLE,
        }
    }
}

/// 跟随 macOS 首选语言（只读一次并缓存）。
pub fn system_language() -> Lang {
    static CACHE: OnceLock<Lang> = OnceLock::new();
    *CACHE.get_or_init(|| {
        let tag = native::system_language_tag();
        tag.split(',').next().and_then(Lang::from_tag).unwrap_or(Lang::En)
    })
}

/// 界面文案键。每个键在所有 20 种语言里都必须有译文（测试保证）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    PresetHalves, PresetFocus, PresetThirds, PresetQuad, PresetWork, PresetStack,
    CustomLayout, UntitledLayout, ZoneCount, ZoneN, ZoneLabel,
    LayoutName, DeleteLayout, Delete, EditOnDesktopLabel, EditOnDesktop, PausedHint, DragHint,
    NewLayout, Layouts, LayoutItemLabel, CurrentLayout, GuideStep1Title, GuideStep1Body, GuideStep2Title, GuideStep2Body, RecheckPermissionLabel, Recheck, PermissionOn, Grant,
    NeedPermission, PermissionBody, Language, LanguageSystem, LanguageLabel,
    SnapFailedNoWindow, SnapFailedFindScreen, CancelledNotDragged, CancelledZoneMissing,
    CancelledNoTarget, CancelledNotMovedIn, CancelledSameZone, Snapped, SnappedClamped, SnapFailed,
    NoticeDisabled, NoticeNoOverlay, NoticeNoDesktopOverlay, PermissionName,
    EnableSnap, EditCurrentLayout, OpenWindow, LoginNeedsApproval, LoginUnavailable, Login, Quit, TrayTooltip,
    OverlayReleaseHere, OverlayDragHere, OverlayPermission, OverlayHintDrag, OverlayHintSelect, OverlayHintArmed, OverlayWarningPermission,
    EditHint, EditDirectionH, EditDirectionV, EditMergeCount, Cancel, DoneSave,
    NativePermissionDenied, NativeNoWindow, NativeOnlyMacos, NativeAppElement, NativeWindowRead,
    NativeExitFullscreen, NativeAxDisabled, NativeWindowGone, NativeAppNotResponding, NativeUnsupportedAttr,
    NativeAxCallFailed, NativeInvalidArg, NativeAxTimeout, NativeAxError, NativeNoValue, Window,
    SaveMkdir, SaveSerialize, SaveFailed,
}

pub const ALL_KEYS: &[Key] = &[
    Key::PresetHalves, Key::PresetFocus, Key::PresetThirds, Key::PresetQuad, Key::PresetWork, Key::PresetStack,
    Key::CustomLayout, Key::UntitledLayout, Key::ZoneCount, Key::ZoneN, Key::ZoneLabel,
    Key::LayoutName, Key::DeleteLayout, Key::Delete, Key::EditOnDesktopLabel, Key::EditOnDesktop, Key::PausedHint, Key::DragHint,
    Key::NewLayout, Key::Layouts, Key::LayoutItemLabel, Key::CurrentLayout, Key::GuideStep1Title, Key::GuideStep1Body, Key::GuideStep2Title, Key::GuideStep2Body,
    Key::RecheckPermissionLabel, Key::Recheck, Key::PermissionOn, Key::Grant,
    Key::NeedPermission, Key::PermissionBody, Key::Language, Key::LanguageSystem, Key::LanguageLabel,
    Key::SnapFailedNoWindow, Key::SnapFailedFindScreen, Key::CancelledNotDragged, Key::CancelledZoneMissing,
    Key::CancelledNoTarget, Key::CancelledNotMovedIn, Key::CancelledSameZone, Key::Snapped, Key::SnappedClamped, Key::SnapFailed,
    Key::NoticeDisabled, Key::NoticeNoOverlay, Key::NoticeNoDesktopOverlay, Key::PermissionName,
    Key::EnableSnap, Key::EditCurrentLayout, Key::OpenWindow, Key::LoginNeedsApproval, Key::LoginUnavailable, Key::Login, Key::Quit, Key::TrayTooltip,
    Key::OverlayReleaseHere, Key::OverlayDragHere, Key::OverlayPermission, Key::OverlayHintDrag, Key::OverlayHintSelect, Key::OverlayHintArmed, Key::OverlayWarningPermission,
    Key::EditHint, Key::EditDirectionH, Key::EditDirectionV, Key::EditMergeCount, Key::Cancel, Key::DoneSave,
    Key::NativePermissionDenied, Key::NativeNoWindow, Key::NativeOnlyMacos, Key::NativeAppElement, Key::NativeWindowRead,
    Key::NativeExitFullscreen, Key::NativeAxDisabled, Key::NativeWindowGone, Key::NativeAppNotResponding, Key::NativeUnsupportedAttr,
    Key::NativeAxCallFailed, Key::NativeInvalidArg, Key::NativeAxTimeout, Key::NativeAxError, Key::NativeNoValue, Key::Window,
    Key::SaveMkdir, Key::SaveSerialize, Key::SaveFailed,
];

/// 取一条界面文案。
pub fn tr(lang: Lang, key: Key) -> &'static str {
    lang.table().iter().find(|(k, _)| *k == key).map(|(_, v)| *v).unwrap_or("")
}

/// 按顺序替换文案里的 `{}` 占位符。
pub fn tf(lang: Lang, key: Key, args: &[&str]) -> String {
    let mut out = tr(lang, key).to_string();
    for arg in args {
        let Some(pos) = out.find("{}") else { break };
        out.replace_range(pos..pos + 2, arg);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholder_count(s: &str) -> usize { s.matches("{}").count() }

    #[test]
    fn every_language_has_every_key_with_matching_placeholders() {
        let zh: Vec<_> = Lang::ZhHans.table().to_vec();
        for &lang in ALL_LANGS {
            let table = lang.table();
            assert_eq!(table.len(), ALL_KEYS.len(), "{:?} key count", lang);
            for key in ALL_KEYS {
                let entries: Vec<_> = table.iter().filter(|(k, _)| k == key).collect();
                assert_eq!(entries.len(), 1, "{:?} missing/duplicate {key:?}", lang);
                let text = entries[0].1;
                assert!(!text.trim().is_empty(), "{:?} empty {key:?}", lang);
                let expected = zh.iter().find(|(k, _)| k == key).unwrap().1;
                assert_eq!(placeholder_count(text), placeholder_count(expected), "{:?} {key:?}: {text}", lang);
            }
        }
    }

    #[test]
    fn language_tags_parse_from_system_locales() {
        assert_eq!(Lang::from_tag("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_tag("zh-Hans-CN"), Some(Lang::ZhHans));
        assert_eq!(Lang::from_tag("zh-TW"), Some(Lang::ZhHant));
        assert_eq!(Lang::from_tag("zh-Hant-HK"), Some(Lang::ZhHant));
        assert_eq!(Lang::from_tag("pt_BR"), Some(Lang::PtBr));
        assert_eq!(Lang::from_tag("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("xx-YY"), None);
        assert_eq!(ALL_LANGS.len(), 20);
        assert_eq!(ALL_LANGS.iter().map(|l| l.id()).collect::<std::collections::HashSet<_>>().len(), 20);
    }

    #[test]
    fn template_replacement_keeps_order() {
        let out = tf(Lang::En, Key::Snapped, &["Safari", "Left & Right", "2"]);
        assert_eq!(out, "Snapped “Safari” to “Left & Right” · Zone 2");
        let zh = tf(Lang::ZhHans, Key::SnappedClamped, &["Safari", "左右对半", "1", "1024", "975"]);
        assert!(zh.contains("1024×975"), "{zh}");
    }
}
