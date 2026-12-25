#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeText {
    pub show: String,
    pub pause_all: String,
    pub resume_all: String,
    pub quit: String,
    pub quit_confirm_title: String,
    pub quit_confirm_message: String,
    pub quit_confirm_ok: String,
    pub quit_confirm_cancel: String,
    pub download_complete: String,
}

pub fn for_language(language: &str) -> NativeText {
    match language.trim().to_ascii_lowercase().as_str() {
        "ar" => ar(),
        "ru" => ru(),
        "zh-cn" | "zh_cn" | "zh" | "zh-hans" => zh_cn(),
        "fr" => fr(),
        "hi" => hi(),
        _ => en(),
    }
}

pub fn active_downloads_message(text: &NativeText, count: u64) -> String {
    text.quit_confirm_message
        .replace("{count}", &count.to_string())
}

fn en() -> NativeText {
    NativeText {
        show: "Show Zylra".to_string(),
        pause_all: "Pause all".to_string(),
        resume_all: "Resume all".to_string(),
        quit: "Quit".to_string(),
        quit_confirm_title: "Quit Zylra".to_string(),
        quit_confirm_message: "There are {count} active downloads. Quit anyway?".to_string(),
        quit_confirm_ok: "Quit".to_string(),
        quit_confirm_cancel: "Cancel".to_string(),
        download_complete: "Download complete".to_string(),
    }
}

fn ar() -> NativeText {
    NativeText {
        show: "إظهار Zylra".to_string(),
        pause_all: "إيقاف الكل مؤقتًا".to_string(),
        resume_all: "استئناف الكل".to_string(),
        quit: "خروج".to_string(),
        quit_confirm_title: "الخروج من Zylra".to_string(),
        quit_confirm_message: "هناك {count} تنزيلات نشطة. هل تريد الخروج على أي حال؟".to_string(),
        quit_confirm_ok: "خروج".to_string(),
        quit_confirm_cancel: "إلغاء".to_string(),
        download_complete: "اكتمل التنزيل".to_string(),
    }
}

fn ru() -> NativeText {
    NativeText {
        show: "Показать Zylra".to_string(),
        pause_all: "Приостановить все".to_string(),
        resume_all: "Продолжить все".to_string(),
        quit: "Выйти".to_string(),
        quit_confirm_title: "Выйти из Zylra".to_string(),
        quit_confirm_message: "Активных загрузок: {count}. Выйти всё равно?".to_string(),
        quit_confirm_ok: "Выйти".to_string(),
        quit_confirm_cancel: "Отмена".to_string(),
        download_complete: "Загрузка завершена".to_string(),
    }
}

fn zh_cn() -> NativeText {
    NativeText {
        show: "显示 Zylra".to_string(),
        pause_all: "全部暂停".to_string(),
        resume_all: "全部继续".to_string(),
        quit: "退出".to_string(),
        quit_confirm_title: "退出 Zylra".to_string(),
        quit_confirm_message: "有 {count} 个正在进行的下载。仍要退出吗？".to_string(),
        quit_confirm_ok: "退出".to_string(),
        quit_confirm_cancel: "取消".to_string(),
        download_complete: "下载完成".to_string(),
    }
}

fn fr() -> NativeText {
    NativeText {
        show: "Afficher Zylra".to_string(),
        pause_all: "Tout mettre en pause".to_string(),
        resume_all: "Tout reprendre".to_string(),
        quit: "Quitter".to_string(),
        quit_confirm_title: "Quitter Zylra".to_string(),
        quit_confirm_message: "Il y a {count} téléchargements actifs. Quitter quand même ?"
            .to_string(),
        quit_confirm_ok: "Quitter".to_string(),
        quit_confirm_cancel: "Annuler".to_string(),
        download_complete: "Téléchargement terminé".to_string(),
    }
}

fn hi() -> NativeText {
    NativeText {
        show: "Zylra दिखाएँ".to_string(),
        pause_all: "सभी रोकें".to_string(),
        resume_all: "सभी जारी रखें".to_string(),
        quit: "बाहर निकलें".to_string(),
        quit_confirm_title: "Zylra से बाहर निकलें".to_string(),
        quit_confirm_message: "{count} डाउनलोड सक्रिय हैं। फिर भी बाहर निकलें?".to_string(),
        quit_confirm_ok: "बाहर निकलें".to_string(),
        quit_confirm_cancel: "रद्द करें".to_string(),
        download_complete: "डाउनलोड पूरा हुआ".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{active_downloads_message, for_language};
    use std::collections::HashSet;

    fn langs() -> [&'static str; 6] {
        ["en", "ar", "ru", "zh-CN", "fr", "hi"]
    }

    #[test]
    fn all_locales_have_non_empty_strings() {
        for lang in langs() {
            let text = for_language(lang);
            assert!(!text.show.is_empty(), "{lang} show");
            assert!(!text.pause_all.is_empty(), "{lang} pause_all");
            assert!(!text.resume_all.is_empty(), "{lang} resume_all");
            assert!(!text.quit.is_empty(), "{lang} quit");
            assert!(
                !text.quit_confirm_title.is_empty(),
                "{lang} quit_confirm_title"
            );
            assert!(
                !text.quit_confirm_message.is_empty(),
                "{lang} quit_confirm_message"
            );
            assert!(!text.quit_confirm_ok.is_empty(), "{lang} quit_confirm_ok");
            assert!(
                !text.quit_confirm_cancel.is_empty(),
                "{lang} quit_confirm_cancel"
            );
            assert!(
                !text.download_complete.is_empty(),
                "{lang} download_complete"
            );
        }
    }

    #[test]
    fn quit_labels_are_distinct_across_locales() {
        let quits: HashSet<String> = langs()
            .into_iter()
            .map(|lang| for_language(lang).quit)
            .collect();
        assert_eq!(quits.len(), 6);
    }

    #[test]
    fn count_placeholder_is_replaced_with_no_leftover() {
        for lang in langs() {
            let text = for_language(lang);
            let message = active_downloads_message(&text, 7);
            assert!(message.contains('7'), "{lang}: {message}");
            assert!(!message.contains("{count}"), "{lang}: {message}");
        }
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        assert_eq!(for_language("xx-unknown"), for_language("en"));
        assert_eq!(for_language(""), for_language("en"));
        assert_eq!(for_language("EN"), for_language("en"));
        assert_eq!(for_language("zh-cn"), for_language("zh-CN"));
    }

    #[test]
    fn show_labels_keep_zylra_brand() {
        for lang in langs() {
            let text = for_language(lang);
            assert!(text.show.contains("Zylra"), "{lang}: {}", text.show);
        }
    }
}
