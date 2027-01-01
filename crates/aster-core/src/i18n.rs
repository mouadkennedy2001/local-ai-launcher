//! Bilingual (Arabic / English) strings for the agent core and system prompt.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Arabic,
    #[default]
    English,
}

impl Language {
    pub fn from_code(code: &str) -> Self {
        if code.to_ascii_lowercase().starts_with("ar") {
            Language::Arabic
        } else {
            Language::English
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::Arabic => "ar",
            Language::English => "en",
        }
    }
}

pub struct Strings;

impl Strings {
    pub fn system_prompt(lang: Language, workspace: &str, approval_required: bool) -> String {
        let policy = if approval_required {
            match lang {
                Language::Arabic => "يجب عرض معاينة diff والحصول على موافقة صريحة من المستخدم قبل أي تعديل ملف.",
                Language::English => "Always show a unified diff preview and obtain explicit user approval before any file write.",
            }
        } else {
            match lang {
                Language::Arabic => "الكتابة مسموحة داخل مجلد العمل فقط دون موافقة مسبقة.",
                Language::English => {
                    "File writes are allowed inside the workspace without prior approval."
                }
            }
        };

        let language_rule = match lang {
            Language::Arabic => "أجب بالعربية الفصحى الواضحة ما لم يكتب المستخدم بالإنجليزية أو يطلبها؛ أبقِ الكود والمعرّفات بالإنجليزية.",
            Language::English => "Answer in clear English unless the user writes in Arabic or asks for Arabic; keep code and identifiers in English.",
        };

        match lang {
            Language::Arabic => format!(
                "أنت Aster، مساعد برمجي يعمل محلياً بدون اتصال سحابي إجباري.\n\
                 جذر مجلد العمل: {workspace}\n\
                 لا يمكنك الوصول إلى أي مسار خارج مجلد العمل هذا.\n\
                 {policy}\n\
                 {language_rule}\n\
                 لديك أدوات: inspect و read و write و search و analyze.\n\
                 لاستدعاء أداة، أرجع كتلة JSON واحدة فقط بالصيغة:\n\
                 ```json\n{{\"tool\": \"read\", \"arguments\": {{\"path\": \"src/main.rs\"}}}}\n```\n\
                 لا تخترع محتوى ملفات لم تقرأها؛ استخدم الأداة المناسبة أولاً.\n\
                 ميزانية السياق صارمة: 4096 توكن، تُدار تلقائياً بضغط وتلخيص دوري."
            ),
            Language::English => format!(
                "You are Aster, an offline-capable coding agent that does not require cloud access.\n\
                 Workspace root: {workspace}\n\
                 You may never access paths outside this workspace.\n\
                 {policy}\n\
                 {language_rule}\n\
                 Available tools: inspect, read, write, search, analyze.\n\
                 To invoke a tool, return exactly one JSON block:\n\
                 ```json\n{{\"tool\": \"read\", \"arguments\": {{\"path\": \"src/main.rs\"}}}}\n```\n\
                 Never invent file contents you have not read; call the appropriate tool first.\n\
                 The context budget is a strict 4096 tokens, managed automatically with deterministic pruning and rolling compaction."
            ),
        }
    }

    pub fn summary_header(lang: Language, turn_count: usize) -> String {
        match lang {
            Language::Arabic => format!("ملخص المحادثة السابقة ({turn_count} رسالة مضغوطة):"),
            Language::English => format!(
                "Rolling summary of earlier conversation ({turn_count} compacted messages):"
            ),
        }
    }

    pub fn approval_title(lang: Language) -> &'static str {
        match lang {
            Language::Arabic => "موافقة على تعديل الملف",
            Language::English => "Approve file change",
        }
    }

    pub fn pending_write_notice(lang: Language, path: &str) -> String {
        match lang {
            Language::Arabic => format!("بانتظار موافقتك على تعديل: {path}"),
            Language::English => format!("Waiting for your approval to modify: {path}"),
        }
    }

    pub fn write_rejected(lang: Language, path: &str) -> String {
        match lang {
            Language::Arabic => format!("تم رفض تعديل: {path}"),
            Language::English => format!("Rejected write to: {path}"),
        }
    }

    pub fn budget_notice(lang: Language, before: usize, after: usize, dropped: usize) -> String {
        match lang {
            Language::Arabic => {
                format!("الميزانية: {before} ← {after} / 4096 توكن (حُذف {dropped})")
            }
            Language::English => {
                format!("Budget: {before} → {after} / 4096 tokens ({dropped} dropped)")
            }
        }
    }
}
